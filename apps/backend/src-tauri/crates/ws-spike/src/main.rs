//! P0 spike（实施方案 §9.3）：在不改任何业务代码的前提下，验证
//! 「纯 Rust 的 WS 与 TCP 字节桥 + 现成浏览器端组件（noVNC / IronRDP WASM）」是否成立。
//!
//! 端点（同源提供测试页，因此没有 CORS 问题）：
//! - `GET  /spike/probe?dst=host:port`  探活（VNC banner / RDP TPKT），**纯命令行可验**
//! - `GET  /spike/ticket?dst=host:port` 签发一次性票据（60s、单次消费、绑定 dst）
//! - `GET  /spike/ws?ticket=...`        字节桥（回显 `binary` 子协议）
//! - `POST /spike/log`                  页面自报结果 → 追加 `script/spike/spike-log.txt`
//! - `GET  /`、`GET /rdp`、`GET /vendor/*` 测试页与静态资源
//!
//! 刻意不做的事：鉴权、数据库、白名单、审计 —— 只验证链路本身。跑通即删。

mod probe;
mod relay;

use std::collections::HashMap;
use std::path::{Path as FsPath, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::body::Bytes;
use axum::extract::ws::WebSocketUpgrade;
use axum::extract::{Path, Query, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};

use probe::ProbeView;

/// 票据有效期
const TICKET_TTL: Duration = Duration::from_secs(60);
/// 默认监听地址（只绑本机，绝不对外）
const DEFAULT_ADDR: &str = "127.0.0.1:17001";

/// 票据
struct Ticket {
    dst: String,
    expires_at: Instant,
}

/// 共享状态
#[derive(Clone)]
struct AppState {
    root: Arc<PathBuf>,
    tickets: Arc<Mutex<HashMap<String, Ticket>>>,
}

/// `?dst=` 查询参数
#[derive(Debug, Deserialize)]
struct DstQuery {
    dst: String,
}

/// `?ticket=` 查询参数
#[derive(Debug, Deserialize)]
struct TicketQuery {
    ticket: String,
}

/// 票据响应
#[derive(Debug, Serialize)]
struct TicketView {
    ticket: String,
    dst: String,
    ttl_secs: u64,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = resolve_root();
    println!("[spike] 静态资源根目录：{}", root.display());

    let state = AppState {
        root: Arc::new(root),
        tickets: Arc::new(Mutex::new(HashMap::new())),
    };

    let app = Router::new()
        .route("/spike/probe", get(probe_handler))
        .route("/spike/ticket", get(ticket_handler))
        .route("/spike/ws", get(ws_handler))
        .route("/spike/log", post(log_handler))
        .route("/", get(page_index))
        .route("/rdp", get(page_rdp))
        .route("/vendor/{*path}", get(static_file))
        .with_state(state);

    let addr = std::env::var("SPIKE_ADDR").unwrap_or_else(|_| DEFAULT_ADDR.to_string());
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    println!("[spike] 已启动：http://{addr}/");
    println!("[spike] 探活：curl \"http://{addr}/spike/probe?dst=127.0.0.1:3389\"");
    println!("[spike] VNC 页：http://{addr}/?dst=127.0.0.1:5901    RDP 页：http://{addr}/rdp?dst=127.0.0.1:3389");
    axum::serve(listener, app).await?;
    Ok(())
}

/// 解析静态资源目录：`SPIKE_ROOT` → CWD 下的 `script/spike` → manifest 相对路径
fn resolve_root() -> PathBuf {
    if let Ok(value) = std::env::var("SPIKE_ROOT") {
        return PathBuf::from(value);
    }
    let cwd = PathBuf::from("script/spike");
    if cwd.is_dir() {
        return cwd;
    }
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../../../script/spike");
    manifest.canonicalize().unwrap_or(manifest)
}

/// 探活
async fn probe_handler(Query(query): Query<DstQuery>) -> Json<ProbeView> {
    let view = probe::probe(&query.dst).await;
    println!(
        "[spike] probe dst={} protocol={} rtt={}ms err={:?}",
        view.dst, view.protocol, view.rtt_ms, view.error
    );
    Json(view)
}

/// 签发一次性票据
async fn ticket_handler(State(state): State<AppState>, Query(query): Query<DstQuery>) -> Response {
    let ticket = uuid::Uuid::new_v4().to_string();
    if let Ok(mut guard) = state.tickets.lock() {
        // 顺带清理过期票据，避免长期跑内存堆积
        guard.retain(|_, item| item.expires_at > Instant::now());
        guard.insert(
            ticket.clone(),
            Ticket {
                dst: query.dst.clone(),
                expires_at: Instant::now() + TICKET_TTL,
            },
        );
    }
    println!("[spike] 签发票据 dst={} ticket={ticket}", query.dst);
    Json(TicketView {
        ticket,
        dst: query.dst,
        ttl_secs: TICKET_TTL.as_secs(),
    })
    .into_response()
}

/// 升级为 WS 并桥到目标 TCP
async fn ws_handler(
    State(state): State<AppState>,
    Query(query): Query<TicketQuery>,
    ws: WebSocketUpgrade,
) -> Response {
    let consumed = state
        .tickets
        .lock()
        .ok()
        .and_then(|mut guard| guard.remove(&query.ticket))
        .filter(|ticket| ticket.expires_at > Instant::now());
    let Some(ticket) = consumed else {
        println!("[spike] 票据无效或已过期：{}", query.ticket);
        return (StatusCode::CONFLICT, "ticket invalid or expired").into_response();
    };
    println!("[spike] WS 升级 dst={}", ticket.dst);
    // 关键：必须回显 binary 子协议，否则 noVNC 拿不到 ArrayBuffer 帧
    ws.protocols(["binary"]).on_upgrade(move |socket| async move {
        // on_upgrade 要求返回 ()，泵的返回值只用于日志（已在 relay 内部打印）
        relay::relay(socket, ticket.dst).await;
    })
}

/// 页面自报日志（浏览器 console 我读不到，所以让页面 POST 回来）
async fn log_handler(State(state): State<AppState>, body: Bytes) -> Response {
    let text = String::from_utf8_lossy(&body).to_string();
    println!("[page] {text}");
    let path = state.root.join("spike-log.txt");
    if let Ok(mut file) = tokio::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .await
    {
        use tokio::io::AsyncWriteExt;
        let _ = file.write_all(format!("{text}\n").as_bytes()).await;
    }
    StatusCode::NO_CONTENT.into_response()
}

/// 首页 = VNC 测试页
async fn page_index(State(state): State<AppState>) -> Response {
    serve_file(&state.root, "vnc.html").await
}

/// RDP 测试页
async fn page_rdp(State(state): State<AppState>) -> Response {
    serve_file(&state.root, "rdp.html").await
}

/// `/vendor/*` 静态文件
async fn static_file(State(state): State<AppState>, Path(path): Path<String>) -> Response {
    if path.contains("..") {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let vendor = state.root.join("vendor");
    serve_file(&vendor, &path).await
}

/// 读文件并给出 MIME（wasm 必须是 `application/wasm`，否则 WebAssembly 实例化会失败）
async fn serve_file(root: &FsPath, rel: &str) -> Response {
    let path = root.join(rel);
    match tokio::fs::read(&path).await {
        Ok(bytes) => {
            let mime = match path.extension().and_then(|ext| ext.to_str()) {
                Some("html") => "text/html; charset=utf-8",
                Some("js" | "mjs") => "text/javascript; charset=utf-8",
                Some("wasm") => "application/wasm",
                Some("css") => "text/css; charset=utf-8",
                Some("json") => "application/json",
                _ => "application/octet-stream",
            };
            ([(header::CONTENT_TYPE, mime)], bytes).into_response()
        }
        Err(err) => {
            eprintln!("[spike] 读静态文件失败 {}: {err}", path.display());
            (StatusCode::NOT_FOUND, format!("not found: {}", path.display())).into_response()
        }
    }
}

