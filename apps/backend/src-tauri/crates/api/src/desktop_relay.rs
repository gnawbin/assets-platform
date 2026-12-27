//! WebSocket 双向字节泵（远程桌面通道）
//!
//! 两种上游形态（同一条浏览器侧 WS 语义，泵的规则完全一致）：
//! - **VNC**：`pump()` —— 上游是目标机 TCP（`505` 字节透明）；
//! - **RDP（拓扑 B，§9.3.3）**：`pump_ws()` —— 上游是 Devolutions Gateway 的 `/jet/rdp` WS，
//!   浏览器那侧的 RDCleanPath 帧照样原样转发给网关，网关负责验签与连目标 3389。
//!
//! 与 `ssh_routes::pump` 同构，但**不做任何协议解析**：帧进来就出去。
//!
//! 三条硬规则（实施方案 §1.3 / §5.2）：
//! 1. **零解析**：WS `Binary` 帧原样写上游；上游读到的字节原样包成 `Binary` 帧；
//! 2. **只认二进制**：浏览器发 `Text` 帧视为协议违规，立即关闭（4400）；
//! 3. **空闲用 WS 帧判**：静屏时上游本来没字节，不能拿「无字节」当空闲。

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use axum::body::Bytes;
use axum::extract::ws::{CloseFrame, Message, WebSocket};
use futures::{SinkExt, StreamExt};
use remote_desktop::RelayLimits;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::Notify;
use tokio::time;
use tokio_tungstenite::tungstenite::Message as WsMessage;
use tracing::{debug, warn};

use super::desktop_gateway::GatewayStream;

/// 心跳间隔：比空闲超时短得多，保证空闲判定不会被误触发
const PING_INTERVAL_SECS: u64 = 30;
/// 单次 TCP 读取上限
const READ_BUF: usize = 32 * 1024;
/// 关闭原因：客户端正常关闭
pub const REASON_CLIENT_CLOSED: &str = "client_closed";
/// 关闭原因：目标机关闭 / 连接重置
pub const REASON_TARGET_CLOSED: &str = "target_closed";
/// 关闭原因：协议违规（收到文本帧）
pub const REASON_PROTOCOL_VIOLATION: &str = "protocol_violation";
/// 关闭原因：空闲超时
pub const REASON_IDLE_TIMEOUT: &str = "idle_timeout";
/// 关闭原因：服务端强制关闭（`DELETE /sessions/{id}`）
pub const REASON_FORCED: &str = "forced";

/// 双向泵：返回关闭原因（由调用方写审计）
pub async fn pump(
    mut socket: WebSocket,
    stream: TcpStream,
    limits: RelayLimits,
    bytes_in: Arc<AtomicU64>,
    bytes_out: Arc<AtomicU64>,
    cancel: Arc<Notify>,
) -> &'static str {
    let _ = stream.set_nodelay(true);
    let (mut reader, mut writer) = stream.into_split();
    let mut buf = vec![0u8; READ_BUF];
    let idle_timeout = Duration::from_secs(limits.idle_timeout_secs.max(30));
    let mut last_frame_at = Instant::now();
    let mut ticker = time::interval(Duration::from_secs(PING_INTERVAL_SECS));
    ticker.tick().await; // 第一次 tick 立即就绪

    let reason = loop {
        tokio::select! {
            // 目标机 → 浏览器
            read = reader.read(&mut buf) => {
                match read {
                    Ok(0) => break REASON_TARGET_CLOSED,
                    Ok(n) => {
                        bytes_out.fetch_add(n as u64, Ordering::Relaxed);
                        if socket
                            .send(Message::Binary(Bytes::copy_from_slice(&buf[..n])))
                            .await
                            .is_err()
                        {
                            break REASON_CLIENT_CLOSED;
                        }
                    }
                    Err(err) => {
                        debug!(error = %err, "读取目标机失败");
                        break REASON_TARGET_CLOSED;
                    }
                }
            }
            // 浏览器 → 目标机
            incoming = socket.recv() => {
                match incoming {
                    Some(Ok(Message::Binary(data))) => {
                        last_frame_at = Instant::now();
                        bytes_in.fetch_add(data.len() as u64, Ordering::Relaxed);
                        if writer.write_all(&data).await.is_err() {
                            break REASON_TARGET_CLOSED;
                        }
                    }
                    Some(Ok(Message::Text(_))) => {
                        // 字节透明通道不接受文本帧（方案 §5.2）
                        close_with(&mut socket, 4400, "text frame").await;
                        break REASON_PROTOCOL_VIOLATION;
                    }
                    Some(Ok(Message::Ping(_) | Message::Pong(_))) => {
                        last_frame_at = Instant::now();
                    }
                    Some(Ok(Message::Close(_))) | None => break REASON_CLIENT_CLOSED,
                    Some(Err(err)) => {
                        debug!(error = %err, "WS 收帧失败");
                        break REASON_CLIENT_CLOSED;
                    }
                }
            }
            // 服务端强制关闭（DELETE /sessions/{id}）
            () = cancel.notified() => {
                close_with(&mut socket, 1000, "closed by user").await;
                break REASON_FORCED;
            }
            // 心跳 + 空闲判定
            _ = ticker.tick() => {
                if last_frame_at.elapsed() > idle_timeout {
                    close_with(&mut socket, 4408, "idle").await;
                    break REASON_IDLE_TIMEOUT;
                }
                if socket.send(Message::Ping(Bytes::new())).await.is_err() {
                    break REASON_CLIENT_CLOSED;
                }
            }
        }
    };

    let _ = writer.shutdown().await;
    debug!(
        reason,
        bytes_in = bytes_in.load(Ordering::Relaxed),
        bytes_out = bytes_out.load(Ordering::Relaxed),
        "远程桌面中继结束"
    );
    if let Err(err) = socket.send(Message::Close(None)).await {
        warn!(error = %err, "关闭 WS 失败");
    }
    reason
}

/// 收尾时给网关发 Close 帧的最长等待（毫秒）：不能让「给上游道别」拖住浏览器侧的关闭
const UPSTREAM_CLOSE_TIMEOUT_MS: u64 = 500;

/// 双向泵（RDP 拓扑 B，§9.3.3）：浏览器那条 WS ↔ 网关 `/jet/rdp` 那条 WS
///
/// 与 `pump` 的区别只有「上游是 WS 而不是 TCP」，规则逐条对齐：
/// 只认二进制、文本帧 4400、空闲用 WS 帧判、`DELETE` 走 `cancel` → 1000。
/// 关闭原因沿用同一套枚举（审计口径不变，`target_closed` = 网关侧结束）。
pub async fn pump_ws(
    mut socket: WebSocket,
    mut upstream: GatewayStream,
    limits: RelayLimits,
    bytes_in: Arc<AtomicU64>,
    bytes_out: Arc<AtomicU64>,
    cancel: Arc<Notify>,
) -> &'static str {
    let idle_timeout = Duration::from_secs(limits.idle_timeout_secs.max(30));
    let mut last_frame_at = Instant::now();
    let mut ticker = time::interval(Duration::from_secs(PING_INTERVAL_SECS));
    ticker.tick().await; // 第一次 tick 立即就绪

    let reason = loop {
        tokio::select! {
            // 网关 → 浏览器
            incoming = upstream.next() => {
                match incoming {
                    Some(Ok(WsMessage::Binary(data))) => {
                        bytes_out.fetch_add(data.len() as u64, Ordering::Relaxed);
                        if socket.send(Message::Binary(Bytes::from(data))).await.is_err() {
                            break REASON_CLIENT_CLOSED;
                        }
                    }
                    Some(Ok(WsMessage::Ping(_) | WsMessage::Pong(_))) => {
                        // tungstenite 自己排 pong，这里把待发帧刷出去（否则静默期 pong 会滞留）
                        if let Err(err) = upstream.flush().await {
                            debug!(error = %err, "刷新网关 WS 失败");
                            break REASON_TARGET_CLOSED;
                        }
                    }
                    Some(Ok(WsMessage::Text(_) | WsMessage::Frame(_))) => {
                        // 网关是可信上游：文本帧 / 内部 Frame 都不该出现在 /jet/rdp 上，
                        // 忽略即可（不像浏览器那样按协议违规断开）
                        debug!("网关下发了非二进制帧（/jet/rdp 应为二进制），已忽略");
                    }
                    Some(Ok(WsMessage::Close(_))) | None => break REASON_TARGET_CLOSED,
                    Some(Err(err)) => {
                        debug!(error = %err, "网关 WS 收帧失败");
                        break REASON_TARGET_CLOSED;
                    }
                }
            }
            // 浏览器 → 网关
            incoming = socket.recv() => {
                match incoming {
                    Some(Ok(Message::Binary(data))) => {
                        last_frame_at = Instant::now();
                        bytes_in.fetch_add(data.len() as u64, Ordering::Relaxed);
                        if upstream.send(WsMessage::Binary(data)).await.is_err() {
                            break REASON_TARGET_CLOSED;
                        }
                    }
                    Some(Ok(Message::Text(_))) => {
                        // 字节透明通道不接受文本帧（方案 §5.2）
                        close_with(&mut socket, 4400, "text frame").await;
                        break REASON_PROTOCOL_VIOLATION;
                    }
                    Some(Ok(Message::Ping(_) | Message::Pong(_))) => {
                        last_frame_at = Instant::now();
                    }
                    Some(Ok(Message::Close(_))) | None => break REASON_CLIENT_CLOSED,
                    Some(Err(err)) => {
                        debug!(error = %err, "WS 收帧失败");
                        break REASON_CLIENT_CLOSED;
                    }
                }
            }
            // 服务端强制关闭（DELETE /sessions/{id}）
            () = cancel.notified() => {
                close_with(&mut socket, 1000, "closed by user").await;
                break REASON_FORCED;
            }
            // 心跳 + 空闲判定
            _ = ticker.tick() => {
                if last_frame_at.elapsed() > idle_timeout {
                    close_with(&mut socket, 4408, "idle").await;
                    break REASON_IDLE_TIMEOUT;
                }
                if socket.send(Message::Ping(Bytes::new())).await.is_err() {
                    break REASON_CLIENT_CLOSED;
                }
            }
        }
    };

    // 尽力给网关一个正常的 Close 帧；超时或失败都无所谓（随后 drop 流即断开 TCP）
    let _ = time::timeout(
        Duration::from_millis(UPSTREAM_CLOSE_TIMEOUT_MS),
        upstream.close(None),
    )
    .await;
    debug!(
        reason,
        bytes_in = bytes_in.load(Ordering::Relaxed),
        bytes_out = bytes_out.load(Ordering::Relaxed),
        "远程桌面中继结束（RDP 经 Devolutions Gateway）"
    );
    if let Err(err) = socket.send(Message::Close(None)).await {
        warn!(error = %err, "关闭 WS 失败");
    }
    reason
}

/// 发 Close 帧（失败也不影响收敛）
async fn close_with(socket: &mut WebSocket, code: u16, reason: &str) {
    let frame = CloseFrame {
        code,
        reason: reason.to_string().into(),
    };
    let _ = socket.send(Message::Close(Some(frame))).await;
}
