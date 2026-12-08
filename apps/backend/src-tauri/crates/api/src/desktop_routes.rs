//! 图形远程桌面（VNC / RDP）HTTP + WebSocket 路由
//!
//! 与 `ssh_routes` 同构的两支装配（见 `api/src/lib.rs`）：
//! - `desktop_open_router`：开会话（REST），叠 auth + authz，响应里带一次性票据；
//! - `desktop_ws_router`：WS 中继，**不叠 auth 中间件**，靠一次票据鉴权
//!   （浏览器 WebSocket 带不了 `Authorization` 头）。
//!
//! 其余 8 条 REST 挂在主 protected router 上，命名与 `authz::ROUTE_PERMS` 逐字一致。

use std::net::SocketAddr;
use std::sync::Arc;

use axum::extract::ws::WebSocketUpgrade;
use axum::extract::{ConnectInfo, Path, Query, State};
use axum::response::Response;
use axum::{Extension, Json};
use serde::{Deserialize, Serialize};
use tracing::debug;

use service::desktop_service::{
    self, DesktopProbeView, DesktopSessionView, DesktopTargetInput, DesktopTargetView,
};

use super::auth::{AuthPrincipal, UserContext};
use super::desktop_ticket::TicketStore;
use super::response::{ApiError, ApiResponse};

/// WS 子路由的共享状态（只有票据存储）
#[derive(Clone)]
pub struct DesktopRouterState {
    /// 一次性票据存储（进程级单例）
    pub tickets: &'static TicketStore,
}

/// 开会话请求
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct OpenDesktopSessionRequest {
    /// 目标 id（雪花 ID，字符串或数字均可）
    #[serde(alias = "targetId", deserialize_with = "database::models::i64_from_string")]
    pub target_id: i64,
}

/// 开会话响应（含一次性票据与前端渲染所需的目标信息）
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct OpenDesktopSessionResponse {
    /// 会话 id（字符串）
    pub session_id: String,
    /// 一次性 WS 票据
    pub ticket: String,
    /// 票据有效期（秒）
    pub expires_in: u64,
    /// 协议：vnc / rdp
    pub protocol: String,
    /// 前端是否只读
    pub view_only: bool,
    /// 目标 id
    pub target_id: String,
    /// 目标别名
    pub target_name: String,
    /// 目标主机
    pub host: String,
    /// 目标端口
    pub port: u16,
    /// VNC 密码（仅当平台代管凭证时返回；只回给会话发起人）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vnc_password: Option<String>,
}

/// 会话列表查询参数
#[derive(Debug, Clone, Default, Deserialize, utoipa::IntoParams)]
pub struct DesktopSessionQuery {
    /// 是否包含其他用户的会话（仅超级管理员有效）
    #[serde(default)]
    pub all: Option<bool>,
}

/// WS 升级查询参数
#[derive(Debug, Clone, Deserialize)]
pub struct DesktopWsQuery {
    /// 一次性票据
    pub ticket: String,
}

/// 路径 id 解析
fn parse_id(raw: &str) -> Result<i64, ApiError> {
    raw.parse::<i64>()
        .map_err(|_| ApiError::bad_request(format!("无效的ID：{raw}")))
}

/// service 文本错误 → HTTP 错误
fn map_service_error(err: String) -> ApiError {
    if err.contains("不存在") {
        ApiError::not_found(err)
    } else if err.contains("未启用") {
        // 功能开关关闭：语义上是「暂时不可用」，不是参数错误
        ApiError::new(503, err)
    } else {
        ApiError::bad_request(err)
    }
}

// ======================== 目标 CRUD ========================

/// 目标列表（不含凭证）
#[utoipa::path(
    get,
    path = "/api/ops/desktop/targets",
    tag = "远程桌面",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "远程桌面目标列表", body = ApiResponse<Vec<service::desktop_service::DesktopTargetView>>),
        (status = 401, description = "未认证", body = ApiError),
        (status = 403, description = "权限不足", body = ApiError),
    )
)]
pub async fn list_targets() -> Result<Json<ApiResponse<Vec<DesktopTargetView>>>, ApiError> {
    desktop_service::list_targets()
        .await
        .map(|list| Json(ApiResponse::success(list)))
        .map_err(ApiError::internal_error)
}

/// 目标详情（不含凭证）
#[utoipa::path(
    get,
    path = "/api/ops/desktop/targets/{id}",
    tag = "远程桌面",
    security(("bearer_auth" = [])),
    params(("id" = String, Path, description = "目标 ID")),
    responses(
        (status = 200, description = "目标详情", body = ApiResponse<service::desktop_service::DesktopTargetView>),
        (status = 404, description = "目标不存在", body = ApiError),
    )
)]
pub async fn get_target(Path(id): Path<String>) -> Result<Json<ApiResponse<DesktopTargetView>>, ApiError> {
    let id = parse_id(&id)?;
    desktop_service::get_target(id)
        .await
        .map(|view| Json(ApiResponse::success(view)))
        .map_err(map_service_error)
}

/// 新建目标
#[utoipa::path(
    post,
    path = "/api/ops/desktop/targets",
    tag = "远程桌面",
    security(("bearer_auth" = [])),
    request_body = service::desktop_service::DesktopTargetInput,
    responses(
        (status = 200, description = "创建成功", body = ApiResponse<service::desktop_service::DesktopTargetView>),
        (status = 400, description = "参数非法 / 名称重复", body = ApiError),
        (status = 403, description = "权限不足", body = ApiError),
    )
)]
pub async fn create_target(
    Extension(ctx): Extension<UserContext>,
    Json(input): Json<DesktopTargetInput>,
) -> Result<Json<ApiResponse<DesktopTargetView>>, ApiError> {
    desktop_service::create_target(&input, Some(ctx.user_id))
        .await
        .map(|view| Json(ApiResponse::success(view)))
        .map_err(map_service_error)
}
/// 编辑目标（`password` 缺省 = 保留原凭证）
#[utoipa::path(
    put,
    path = "/api/ops/desktop/targets/{id}",
    tag = "远程桌面",
    security(("bearer_auth" = [])),
    params(("id" = String, Path, description = "目标 ID")),
    request_body = service::desktop_service::DesktopTargetInput,
    responses(
        (status = 200, description = "更新成功", body = ApiResponse<service::desktop_service::DesktopTargetView>),
        (status = 400, description = "参数非法 / 名称重复", body = ApiError),
        (status = 404, description = "目标不存在", body = ApiError),
    )
)]
pub async fn update_target(
    Extension(ctx): Extension<UserContext>,
    Path(id): Path<String>,
    Json(input): Json<DesktopTargetInput>,
) -> Result<Json<ApiResponse<DesktopTargetView>>, ApiError> {
    let id = parse_id(&id)?;
    desktop_service::update_target(id, &input, Some(ctx.user_id))
        .await
        .map(|view| Json(ApiResponse::success(view)))
        .map_err(map_service_error)
}

/// 删除目标（软删）
#[utoipa::path(
    delete,
    path = "/api/ops/desktop/targets/{id}",
    tag = "远程桌面",
    security(("bearer_auth" = [])),
    params(("id" = String, Path, description = "目标 ID")),
    responses(
        (status = 200, description = "删除成功"),
        (status = 404, description = "目标不存在", body = ApiError),
    )
)]
pub async fn delete_target(
    Extension(ctx): Extension<UserContext>,
    Path(id): Path<String>,
) -> Result<Json<ApiResponse<()>>, ApiError> {
    let id = parse_id(&id)?;
    desktop_service::delete_target(id, Some(ctx.user_id))
        .await
        .map(|()| Json(ApiResponse::success_empty()))
        .map_err(map_service_error)
}

/// 草稿探活（表单未保存也能测）
#[utoipa::path(
    post,
    path = "/api/ops/desktop/targets/test",
    tag = "远程桌面",
    security(("bearer_auth" = [])),
    request_body = service::desktop_service::DesktopTargetInput,
    responses(
        (status = 200, description = "探活结果", body = ApiResponse<service::desktop_service::DesktopProbeView>),
        (status = 400, description = "参数非法 / 不可达 / 被准入规则拒绝", body = ApiError),
    )
)]
pub async fn probe_draft(
    Json(input): Json<DesktopTargetInput>,
) -> Result<Json<ApiResponse<DesktopProbeView>>, ApiError> {
    desktop_service::probe_draft(&input)
        .await
        .map(|view| Json(ApiResponse::success(view)))
        .map_err(map_service_error)
}

/// 已存目标探活
#[utoipa::path(
    post,
    path = "/api/ops/desktop/targets/{id}/probe",
    tag = "远程桌面",
    security(("bearer_auth" = [])),
    params(("id" = String, Path, description = "目标 ID")),
    responses(
        (status = 200, description = "探活结果", body = ApiResponse<service::desktop_service::DesktopProbeView>),
        (status = 400, description = "不可达 / 被准入规则拒绝", body = ApiError),
        (status = 404, description = "目标不存在", body = ApiError),
    )
)]
pub async fn probe_target(Path(id): Path<String>) -> Result<Json<ApiResponse<DesktopProbeView>>, ApiError> {
    let id = parse_id(&id)?;
    desktop_service::probe_target(id)
        .await
        .map(|view| Json(ApiResponse::success(view)))
        .map_err(map_service_error)
}

/// 会话审计列表
#[utoipa::path(
    get,
    path = "/api/ops/desktop/sessions",
    tag = "远程桌面",
    security(("bearer_auth" = [])),
    params(("all" = Option<bool>, Query, description = "是否包含他人会话（仅超管）")),
    responses(
        (status = 200, description = "会话列表", body = ApiResponse<Vec<service::desktop_service::DesktopSessionView>>),
        (status = 401, description = "未认证", body = ApiError),
    )
)]
pub async fn list_sessions(
    Extension(ctx): Extension<UserContext>,
    principal: Option<Extension<AuthPrincipal>>,
    Query(query): Query<DesktopSessionQuery>,
) -> Result<Json<ApiResponse<Vec<DesktopSessionView>>>, ApiError> {
    let is_super = principal.is_some_and(|Extension(principal)| principal.is_super_admin);
    let include_all = query.all.unwrap_or(false) && is_super;
    desktop_service::list_sessions(ctx.user_id, include_all)
        .await
        .map(|list| Json(ApiResponse::success(list)))
        .map_err(ApiError::internal_error)
}
/// 打开会话，返回 `sessionId + ticket`（票据用于随后的 WS 升级）
#[utoipa::path(
    post,
    path = "/api/ops/desktop/sessions",
    tag = "远程桌面",
    security(("bearer_auth" = [])),
    request_body = OpenDesktopSessionRequest,
    responses(
        (status = 200, description = "会话与一次性票据", body = ApiResponse<OpenDesktopSessionResponse>),
        (status = 400, description = "目标不可达 / 超出并发上限 / 被准入规则拒绝", body = ApiError),
        (status = 404, description = "目标不存在", body = ApiError),
        (status = 503, description = "远程桌面功能未启用", body = ApiError),
    )
)]
pub async fn open_session(
    State(state): State<Arc<DesktopRouterState>>,
    Extension(ctx): Extension<UserContext>,
    connect_info: Option<Extension<ConnectInfo<SocketAddr>>>,
    Json(request): Json<OpenDesktopSessionRequest>,
) -> Result<Json<ApiResponse<OpenDesktopSessionResponse>>, ApiError> {
    let client_ip = connect_info.map(|Extension(ConnectInfo(addr))| addr.ip().to_string());
    let opened = desktop_service::open_session(ctx.user_id, request.target_id, client_ip)
        .await
        .map_err(map_service_error)?;
    let session_id = opened.session_id.parse::<i64>().unwrap_or_default();
    let (ticket, expires_in) = state.tickets.issue(
        ctx.user_id,
        session_id,
        request.target_id,
        &opened.protocol,
    );
    debug!(
        session_id,
        user_id = ctx.user_id,
        protocol = %opened.protocol,
        "远程桌面会话票据已签发"
    );
    Ok(Json(ApiResponse::success(OpenDesktopSessionResponse {
        session_id: opened.session_id,
        ticket,
        expires_in,
        protocol: opened.protocol,
        view_only: opened.view_only,
        target_id: request.target_id.to_string(),
        target_name: opened.target_name,
        host: opened.host,
        port: opened.port,
        vnc_password: opened.vnc_password,
    })))
}

/// 主动关闭会话（幂等）
#[utoipa::path(
    delete,
    path = "/api/ops/desktop/sessions/{sessionId}",
    tag = "远程桌面",
    security(("bearer_auth" = [])),
    params(("sessionId" = String, Path, description = "会话 ID")),
    responses(
        (status = 200, description = "关闭成功（重复调用同样 200）"),
        (status = 400, description = "会话不属于当前用户", body = ApiError),
    )
)]
pub async fn close_session(
    Extension(ctx): Extension<UserContext>,
    Path(session_id): Path<String>,
) -> Result<Json<ApiResponse<()>>, ApiError> {
    let session_id = parse_id(&session_id)?;
    desktop_service::close_session(session_id, ctx.user_id, "client requested close")
        .await
        .map(|()| Json(ApiResponse::success_empty()))
        .map_err(map_service_error)
}

// ======================== WebSocket ========================

/// 远程桌面中继通道（票据鉴权，不经过 auth 中间件）
#[utoipa::path(
    get,
    path = "/api/ops/desktop/sessions/{sessionId}/ws",
    tag = "远程桌面",
    params(
        ("sessionId" = String, Path, description = "会话 ID"),
        ("ticket" = String, Query, description = "一次性票据"),
    ),
    responses(
        (status = 101, description = "协议切换成功"),
        (status = 401, description = "票据无效或已过期", body = ApiError),
        (status = 404, description = "会话不存在", body = ApiError),
        (status = 409, description = "票据与会话不匹配", body = ApiError),
    )
)]
pub async fn session_ws(
    State(state): State<Arc<DesktopRouterState>>,
    Path(session_id): Path<String>,
    Query(query): Query<DesktopWsQuery>,
    ws: WebSocketUpgrade,
) -> Result<Response, ApiError> {
    let session_id = parse_id(&session_id)?;
    let claim = state
        .tickets
        .consume(&query.ticket, session_id)
        .ok_or_else(|| ApiError::unauthorized("会话票据无效或已过期"))?;
    let handle = desktop_service::attach_session(
        session_id,
        claim.user_id,
        claim.target_id,
        &claim.protocol,
    )
    .await
    .map_err(map_service_error)?;
    // 建连放在升级之前：目标连不上时可以直接返回 502，而不是先切协议再断
    let stream = desktop_service::open_stream(session_id)
        .await
        .map_err(|err| ApiError::new(502, err))?;
    debug!(session_id, protocol = %claim.protocol, "远程桌面中继开始");
    // 关键：必须回显 binary 子协议，否则 noVNC 拿不到 ArrayBuffer 帧
    Ok(ws.protocols(["binary"]).on_upgrade(move |socket| async move {
        let reason = super::desktop_relay::pump(
            socket,
            stream,
            handle.limits,
            handle.bytes_in,
            handle.bytes_out,
            handle.cancel,
        )
        .await;
        desktop_service::finish_session(session_id, reason, None).await;
    }))
}

#[cfg(test)]
mod tests {
    use super::{DesktopWsQuery, parse_id};

    #[test]
    fn parse_id_accepts_snowflake_string() {
        assert_eq!(parse_id("1846723456789012").unwrap(), 1_846_723_456_789_012);
    }

    #[test]
    fn parse_id_rejects_garbage() {
        assert!(parse_id("abc").is_err());
        assert!(parse_id("").is_err());
    }

    #[test]
    fn ws_query_requires_ticket() {
        assert!(serde_json::from_str::<DesktopWsQuery>("{}").is_err());
        let query: DesktopWsQuery = serde_json::from_str(r#"{"ticket":"t-1"}"#).unwrap();
        assert_eq!(query.ticket, "t-1");
    }
}
