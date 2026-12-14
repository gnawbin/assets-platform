//! 建连与探活（命令行即可验证，不需要浏览器）
//!
//! 探活判定顺序与实施方案 §4.2 一致：
//! 1. VNC 服务端连上就主动发 banner（`RFB 003.008\n`）⇒ 先静读一小段时间；
//! 2. 读不到再发 RDP 的 TPKT + X.224 Connection Request（固定 19 字节），
//!    回包首字节为 `0x03`（TPKT version）即判定 RDP。

use std::time::{Duration, Instant};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;

use crate::allowlist::HostAllowlist;
use crate::error::{DesktopError, Result};
use crate::spec::{DesktopProtocol, DesktopTargetSpec, ProbeReport};

/// RDP 的 TPKT + X.224 Connection Request（19 字节固定报文）
pub const RDP_CONNECT_REQUEST: [u8; 19] = [
    0x03, 0x00, 0x00, 0x13, 0x0e, 0xe0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x08, 0x00, 0x03,
    0x00, 0x00, 0x00,
];

/// 静读等 VNC banner 的窗口（VNC 是服务端先说话，正常几毫秒就到）
const VNC_BANNER_WAIT: Duration = Duration::from_millis(800);
/// 发给 RDP 之后等响应的窗口
const RDP_REPLY_WAIT: Duration = Duration::from_secs(3);

/// 校验 + 解析 + 建连。
///
/// **校验与连接绑死**：连接用的是 `HostAllowlist::resolve()` 返回的 `SocketAddr`，
/// 不做二次 DNS 解析（消除 rebinding 窗口）。
pub async fn connect(
    spec: &DesktopTargetSpec,
    allow: &HostAllowlist,
) -> Result<TcpStream> {
    spec.validate()?;
    let addr = allow.resolve(&spec.host, spec.port).await?;
    let secs = spec.timeout_secs.max(1);
    let connected = timeout(Duration::from_secs(secs), TcpStream::connect(addr)).await;
    let stream = match connected {
        Err(_) => {
            return Err(DesktopError::ConnectTimeout {
                addr: addr.to_string(),
                secs,
            });
        }
        Ok(Err(source)) => {
            return Err(DesktopError::Connect {
                addr: addr.to_string(),
                source,
            });
        }
        Ok(Ok(stream)) => stream,
    };
    let _ = stream.set_nodelay(true);
    tracing::debug!(addr = %addr, protocol = %spec.protocol, "远程桌面目标已连接");
    Ok(stream)
}

/// 探活：判定「这个 host:port 到底是 VNC 还是 RDP」
pub async fn probe(spec: &DesktopTargetSpec, allow: &HostAllowlist) -> Result<ProbeReport> {
    let started = Instant::now();
    let mut stream = connect(spec, allow).await?;
    let addr = stream
        .peer_addr()
        .map_or_else(|_| spec.addr_label(), |value| value.to_string());

    // 1) 先静读：VNC 服务端会主动发 banner
    let mut head = [0u8; 12];
    if let Ok(Ok(n)) = timeout(VNC_BANNER_WAIT, stream.read(&mut head)).await {
        if n == 0 {
            return Err(DesktopError::Probe("对端在发送任何数据前关闭了连接".to_string()));
        }
        let text = String::from_utf8_lossy(&head[..n]).to_string();
        let detected = if text.starts_with("RFB ") {
            Some(DesktopProtocol::Vnc)
        } else {
            None
        };
        return Ok(ProbeReport {
            expected: spec.protocol,
            detected,
            banner: Some(escape(&text)),
            addr,
            rtt_ms: started.elapsed().as_millis(),
        });
    }

    // 2) 发 RDP 连接请求，看首字节是否 TPKT
    stream
        .write_all(&RDP_CONNECT_REQUEST)
        .await
        .map_err(|err| DesktopError::Probe(format!("写 RDP 连接请求失败：{err}")))?;
    let mut reply = [0u8; 64];
    match timeout(RDP_REPLY_WAIT, stream.read(&mut reply)).await {
        Ok(Ok(n)) if n > 0 => {
            let detected = if reply[0] == 0x03 {
                Some(DesktopProtocol::Rdp)
            } else {
                None
            };
            Ok(ProbeReport {
                expected: spec.protocol,
                detected,
                banner: Some(hex(&reply[..n.min(16)])),
                addr,
                rtt_ms: started.elapsed().as_millis(),
            })
        }
        Ok(Ok(_)) => Err(DesktopError::Probe(
            "对端未返回任何字节（端口开了但不是 VNC / RDP？）".to_string(),
        )),
        Ok(Err(err)) => Err(DesktopError::Probe(format!("读响应失败：{err}"))),
        Err(_) => Err(DesktopError::Probe(format!(
            "等待响应超时（{}s）：端口可能不是 VNC / RDP",
            RDP_REPLY_WAIT.as_secs()
        ))),
    }
}

/// 把控制字符转成 `\n` 这类可读形式（VNC banner 带换行）
fn escape(text: &str) -> String {
    text.replace('\r', "").replace('\n', "\\n")
}

/// 取前 N 字节的十六进制表示
fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::{escape, hex, RDP_CONNECT_REQUEST};

    #[test]
    fn rdp_request_is_19_bytes_tpkt() {
        assert_eq!(RDP_CONNECT_REQUEST.len(), 19);
        assert_eq!(RDP_CONNECT_REQUEST[0], 0x03, "TPKT version 必须是 3");
        assert_eq!(
            u16::from_be_bytes([RDP_CONNECT_REQUEST[2], RDP_CONNECT_REQUEST[3]]),
            0x13,
            "TPKT 长度字段必须是 19"
        );
    }

    #[test]
    fn vnc_banner_is_escaped() {
        assert_eq!(escape("RFB 003.008\n"), "RFB 003.008\\n");
    }

    #[test]
    fn hex_is_lowercase_with_spaces() {
        assert_eq!(hex(&[0x03, 0x00, 0xff]), "03 00 ff");
    }
}
