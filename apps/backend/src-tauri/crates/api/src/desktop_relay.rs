//! WebSocket 与 TCP 的双向字节泵（远程桌面通道）
//!
//! 与 `ssh_routes::pump` 同构，但**不做任何协议解析**：字节进来就出去。
//!
//! 三条硬规则（实施方案 §1.3 / §5.2）：
//! 1. **零解析**：WS `Binary` 帧原样写 TCP；TCP 读到的字节原样包成 `Binary` 帧；
//! 2. **只认二进制**：收到 `Text` 帧视为协议违规，立即关闭（4400）；
//! 3. **空闲用 WS 帧判**：静屏时 TCP 本来没字节，不能拿「无字节」当空闲。

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use axum::body::Bytes;
use axum::extract::ws::{CloseFrame, Message, WebSocket};
use remote_desktop::RelayLimits;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::Notify;
use tokio::time;
use tracing::{debug, warn};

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

/// 发 Close 帧（失败也不影响收敛）
async fn close_with(socket: &mut WebSocket, code: u16, reason: &str) {
    let frame = CloseFrame {
        code,
        reason: reason.to_string().into(),
    };
    let _ = socket.send(Message::Close(Some(frame))).await;
}
