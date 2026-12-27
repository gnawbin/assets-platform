//! Devolutions Gateway 上游 WebSocket 客户端（RDP 拓扑 B）
//!
//! 归属：[`docs/运维终端/远程桌面（RDP+VNC）实施方案.md`](../../../../../docs/运维终端/远程桌面（RDP+VNC）实施方案.md)
//! §9.3.3（G1 / G2）
//!
//! 只做两件事：从 `DESKTOP_GATEWAY_URL` 建一条 WS 连到网关的 `/jet/rdp`，然后把这条流
//! 交给 `desktop_relay::pump_ws` 与浏览器那条 WS 对接。
//!
//! 两条实机结论（§9.3.3，勿凭直觉改）：
//! - 入口在网关 **HTTP 监听口**（`ws://<host>:7171/jet/rdp`），不是 8181（那是独立 TCP 监听）；
//! - 握手**不需要** `Sec-WebSocket-Protocol`，网关也不下发子协议；令牌也不在这里传
//!   （令牌由前端放进 RDCleanPath PDU 的 `proxy_auth`，网关解析 PDU 时才验签）。

use std::time::Duration;

use tokio::net::TcpStream;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async};
use tracing::{debug, warn};

use service::desktop_gateway as gateway_service;

/// 平台 → 网关的 WS 流（平台这一跳固定明文 `ws://`，因此只是 `Plain`）
pub type GatewayStream = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// 建连超时（秒）：网关是内网服务，10s 足够；端口不通时不要卡住浏览器侧的 WS 升级
const GATEWAY_CONNECT_TIMEOUT_SECS: u64 = 10;

/// 连到网关 `/jet/rdp`（失败返回可回给浏览器的简短原因，细节进服务端日志）
///
/// # Errors
///
/// 网关未配置、地址不是 `ws://`、连接失败或超时。
pub async fn connect() -> Result<GatewayStream, String> {
    let Some(raw_url) = gateway_service::gateway_url() else {
        return Err(gateway_service::UNCONFIGURED.to_string());
    };
    let url = normalize_ws_url(raw_url);
    if !url.starts_with("ws://") {
        // `wss://` 需要给 tokio-tungstenite 打开 TLS 特性（会多引一套 TLS 依赖）；
        // 当前口径是「平台→网关走内网明文 / 反向代理，对外那跳由平台自己出 TLS」。
        warn!(
            scheme = %url.split(':').next().unwrap_or("?"),
            "DESKTOP_GATEWAY_URL 的 scheme 不受支持（只支持 ws:// / http://）"
        );
        return Err(
            "DESKTOP_GATEWAY_URL 必须是 ws://（或 http://）入口；wss 请在网关前放反向代理，平台侧保持 ws://"
                .to_string(),
        );
    }
    let attempt = tokio::time::timeout(
        Duration::from_secs(GATEWAY_CONNECT_TIMEOUT_SECS),
        connect_async(url.as_str()),
    )
    .await;
    match attempt {
        Ok(Ok((stream, response))) => {
            debug!(
                status = response.status().as_u16(),
                "已连上 Devolutions Gateway 的 /jet/rdp"
            );
            Ok(stream)
        }
        Ok(Err(err)) => {
            // 地址不是密钥，但仍只落服务端日志：回给浏览器的文案保持可操作、不含 URL
            warn!(error = %err, "连接 Devolutions Gateway 失败（502）");
            Err(
                "连接 Devolutions Gateway 失败：网关未启动 / 端口不可达 / 地址不是 /jet/rdp 入口"
                    .to_string(),
            )
        }
        Err(_) => {
            warn!(
                timeout_secs = GATEWAY_CONNECT_TIMEOUT_SECS,
                "连接 Devolutions Gateway 超时（502）"
            );
            Err(format!(
                "连接 Devolutions Gateway 超时（{}s）",
                GATEWAY_CONNECT_TIMEOUT_SECS
            ))
        }
    }
}

/// 把 `http(s)://` 换成 `ws(s)://`（运维填环境变量时很容易顺手写 http）
fn normalize_ws_url(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix("http://") {
        return format!("ws://{rest}");
    }
    if let Some(rest) = trimmed.strip_prefix("https://") {
        return format!("wss://{rest}");
    }
    trimmed.to_string()
}

#[cfg(test)]
mod tests {
    use super::normalize_ws_url;

    #[test]
    fn http_is_rewritten_to_ws() {
        assert_eq!(
            normalize_ws_url("http://127.0.0.1:7171/jet/rdp"),
            "ws://127.0.0.1:7171/jet/rdp"
        );
        assert_eq!(
            normalize_ws_url("https://gw.internal:7171/jet/rdp"),
            "wss://gw.internal:7171/jet/rdp"
        );
    }

    #[test]
    fn ws_url_is_kept_and_trimmed() {
        assert_eq!(
            normalize_ws_url("  ws://127.0.0.1:7171/jet/rdp  "),
            "ws://127.0.0.1:7171/jet/rdp"
        );
    }
}
