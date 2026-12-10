//! WS 与 TCP 之间的字节泵（spike 版，~与实施方案 §4.4 的 `desktop_relay::pump` 同构）。
//!
//! 三条硬规则（照方案 §1.3 / §5.2）：
//! 1. **零解析**：WS `Binary` 帧的字节原样写进 TCP，TCP 读到的字节原样包成 `Binary` 帧；
//! 2. **只认二进制**：收到 `Text` 帧视为协议违规，立刻关闭（close code 4400）；
//! 3. **空闲用 WS 帧判**：静屏时 TCP 本来就没有字节，不能拿「无字节」当空闲；
//!    这里每 15s 发一次 Ping，60s 内没有任何帧（含 Pong）才算空闲。

use std::time::{Duration, Instant};

use axum::body::Bytes;
use axum::extract::ws::{CloseFrame, Message, WebSocket};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::{self, timeout};

/// TCP 建连超时
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
/// 心跳间隔
const PING_INTERVAL: Duration = Duration::from_secs(15);
/// 空闲上限（超过则关闭）
const IDLE_TIMEOUT: Duration = Duration::from_secs(60);
/// 单次 TCP 读取上限
const READ_BUF: usize = 32 * 1024;

/// 关闭原因（同时用于日志与前端提示）
pub mod reason {
    /// 客户端正常关闭
    pub const CLIENT_CLOSED: &str = "client_closed";
    /// 目标机关闭 / 连接被重置
    pub const TARGET_CLOSED: &str = "target_closed";
    /// 目标机连不上
    pub const TARGET_UNREACHABLE: &str = "target_unreachable";
    /// 收到文本帧（协议违规）
    pub const PROTOCOL_VIOLATION: &str = "protocol_violation";
    /// 空闲超时
    pub const IDLE_TIMEOUT: &str = "idle_timeout";
}

/// 双向泵：返回关闭原因
pub async fn relay(mut socket: WebSocket, dst: String) -> &'static str {
    let connected = timeout(CONNECT_TIMEOUT, TcpStream::connect(&dst)).await;
    let stream = match connected {
        Err(_) => {
            close_with(&mut socket, 4502, "connect timeout").await;
            return reason::TARGET_UNREACHABLE;
        }
        Ok(Err(err)) => {
            eprintln!("[spike] 连接目标失败 {dst}: {err}");
            close_with(&mut socket, 4502, "connect failed").await;
            return reason::TARGET_UNREACHABLE;
        }
        Ok(Ok(stream)) => stream,
    };
    let _ = stream.set_nodelay(true);

    let (mut reader, mut writer) = stream.into_split();
    let mut buf = vec![0u8; READ_BUF];
    let mut bytes_in: u64 = 0;
    let mut bytes_out: u64 = 0;
    let mut last_frame_at = Instant::now();
    let mut ticker = time::interval(PING_INTERVAL);
    ticker.tick().await; // 第一次 tick 立即就绪，先吃掉

    let close_reason = loop {
        tokio::select! {
            // 目标机 → 浏览器
            read = reader.read(&mut buf) => {
                match read {
                    Ok(0) => break reason::TARGET_CLOSED,
                    Ok(n) => {
                        bytes_out += n as u64;
                        if socket
                            .send(Message::Binary(Bytes::copy_from_slice(&buf[..n])))
                            .await
                            .is_err()
                        {
                            break reason::CLIENT_CLOSED;
                        }
                    }
                    Err(err) => {
                        eprintln!("[spike] 读目标失败 {dst}: {err}");
                        break reason::TARGET_CLOSED;
                    }
                }
            }
            // 浏览器 → 目标机
            incoming = socket.recv() => {
                match incoming {
                    Some(Ok(Message::Binary(data))) => {
                        last_frame_at = Instant::now();
                        bytes_in += data.len() as u64;
                        if writer.write_all(&data).await.is_err() {
                            break reason::TARGET_CLOSED;
                        }
                    }
                    Some(Ok(Message::Text(_))) => {
                        // 字节透明通道不接受文本帧（方案 §5.2）
                        close_with(&mut socket, 4400, "text frame").await;
                        break reason::PROTOCOL_VIOLATION;
                    }
                    Some(Ok(Message::Pong(_))) => last_frame_at = Instant::now(),
                    Some(Ok(Message::Ping(_))) => last_frame_at = Instant::now(),
                    Some(Ok(Message::Close(_))) | None => break reason::CLIENT_CLOSED,
                    Some(Err(err)) => {
                        eprintln!("[spike] WS 收帧失败 {dst}: {err}");
                        break reason::CLIENT_CLOSED;
                    }
                }
            }
            // 心跳 / 空闲判定
            _ = ticker.tick() => {
                if last_frame_at.elapsed() > IDLE_TIMEOUT {
                    close_with(&mut socket, 4408, "idle").await;
                    break reason::IDLE_TIMEOUT;
                }
                if socket.send(Message::Ping(Bytes::new())).await.is_err() {
                    break reason::CLIENT_CLOSED;
                }
            }
        }
    };

    let _ = writer.shutdown().await;
    close_with(&mut socket, 1000, "bye").await;
    println!(
        "[spike] 会话结束 dst={dst} reason={close_reason} bytes_in={bytes_in} bytes_out={bytes_out}"
    );
    close_reason
}

/// 发 Close 帧（失败也不影响收敛）
async fn close_with(socket: &mut WebSocket, code: u16, reason: &str) {
    let frame = CloseFrame {
        code,
        reason: reason.to_string().into(),
    };
    let _ = socket.send(Message::Close(Some(frame))).await;
}
