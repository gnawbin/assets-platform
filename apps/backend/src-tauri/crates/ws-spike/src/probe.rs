//! 目标机探活：判定「这个 host:port 到底是 VNC 还是 RDP，端口通不通」。
//!
//! 纯命令行即可验证（不需要浏览器）：
//! `curl 'http://127.0.0.1:17001/spike/probe?dst=127.0.0.1:3389'`
//!
//! 判定顺序与实施方案 §4.2 一致：
//! 1. VNC 服务端连上就主动发 banner（`RFB 003.008\n`）⇒ 先静读一小段时间；
//! 2. 读不到再发 RDP 的 TPKT + X.224 Connection Request（固定 19 字节），
//!    回包首字节为 0x03（TPKT version）即判定 RDP。

use std::net::ToSocketAddrs;
use std::time::{Duration, Instant};

use serde::Serialize;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;

/// RDP 的 TPKT + X.224 Connection Request（19 字节，固定报文）
const RDP_CONNECT_REQUEST: [u8; 19] = [
    0x03, 0x00, 0x00, 0x13, 0x0e, 0xe0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x08, 0x00, 0x03,
    0x00, 0x00, 0x00,
];

/// 静读等 VNC banner 的窗口（VNC 是服务端先说话，正常几毫秒就到）
const VNC_BANNER_WAIT: Duration = Duration::from_millis(800);
/// 发给 RDP 之后等响应的窗口
const RDP_REPLY_WAIT: Duration = Duration::from_secs(3);
/// TCP 建连超时
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// 探活结果（直接作为 JSON 返回）
#[derive(Debug, Serialize)]
pub struct ProbeView {
    /// 目标 `host:port`
    pub dst: String,
    /// 解析后的地址（证明「校验即连接」用的是解析结果）
    pub addr: Option<String>,
    /// 判定出的协议：vnc / rdp / unknown
    pub protocol: &'static str,
    /// 原始首包的可读文本（VNC banner 或 RDP 响应十六进制）
    pub banner: Option<String>,
    /// 建连 + 探测耗时（毫秒）
    pub rtt_ms: u128,
    /// 失败原因（成功时为 None）
    pub error: Option<String>,
}

impl ProbeView {
    fn failed(dst: &str, error: impl Into<String>) -> Self {
        Self {
            dst: dst.to_string(),
            addr: None,
            protocol: "unknown",
            banner: None,
            rtt_ms: 0,
            error: Some(error.into()),
        }
    }
}

/// 探活入口
pub async fn probe(dst: &str) -> ProbeView {
    let started = Instant::now();

    let addrs = match dst.to_socket_addrs() {
        Ok(addrs) => addrs.collect::<Vec<_>>(),
        Err(err) => return ProbeView::failed(dst, format!("地址解析失败：{err}")),
    };
    let Some(addr) = addrs.first().copied() else {
        return ProbeView::failed(dst, "地址解析结果为空");
    };

    let connected = timeout(CONNECT_TIMEOUT, TcpStream::connect(addr)).await;
    let mut stream = match connected {
        Err(_) => {
            return ProbeView::failed(dst, format!("连接超时（{}s）", CONNECT_TIMEOUT.as_secs()));
        }
        Ok(Err(err)) => return ProbeView::failed(dst, format!("连接失败：{err}")),
        Ok(Ok(stream)) => stream,
    };

    // 1) 先静读：VNC 服务端会主动发 banner
    let mut head = [0u8; 12];
    if let Ok(Ok(n)) = timeout(VNC_BANNER_WAIT, stream.read(&mut head)).await {
        if n > 0 {
            let text = String::from_utf8_lossy(&head[..n]).to_string();
            let protocol = if text.starts_with("RFB ") { "vnc" } else { "unknown" };
            return ProbeView {
                dst: dst.to_string(),
                addr: Some(addr.to_string()),
                protocol,
                banner: Some(escape(&text)),
                rtt_ms: started.elapsed().as_millis(),
                error: None,
            };
        }
        // n == 0：对端直接关闭
        return ProbeView::failed(dst, "对端在发送任何数据前关闭了连接");
    }

    // 2) 发 RDP 连接请求，看首字节是否 TPKT
    if let Err(err) = stream.write_all(&RDP_CONNECT_REQUEST).await {
        return ProbeView::failed(dst, format!("写 RDP 连接请求失败：{err}"));
    }
    let mut reply = [0u8; 64];
    match timeout(RDP_REPLY_WAIT, stream.read(&mut reply)).await {
        Ok(Ok(n)) if n > 0 => {
            let is_rdp = reply[0] == 0x03;
            ProbeView {
                dst: dst.to_string(),
                addr: Some(addr.to_string()),
                protocol: if is_rdp { "rdp" } else { "unknown" },
                banner: Some(hex(&reply[..n.min(16)])),
                rtt_ms: started.elapsed().as_millis(),
                error: None,
            }
        }
        Ok(Ok(_)) => ProbeView::failed(dst, "对端未返回任何字节（端口开了但不是 VNC/RDP？）"),
        Ok(Err(err)) => ProbeView::failed(dst, format!("读响应失败：{err}")),
        Err(_) => ProbeView::failed(
            dst,
            format!(
                "等待响应超时（{}s）：端口可能不是 VNC / RDP",
                RDP_REPLY_WAIT.as_secs()
            ),
        ),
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
        assert_eq!(hex(&[0x03, 0x00, 0xFF]), "03 00 ff");
    }
}
