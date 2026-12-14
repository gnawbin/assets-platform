//! MCP 资产治理 HTTP 路由（P1 + P2 版本 / 运行）
//!
//! | 路由 | 作用 |
//! |---|---|
//! | `GET    /api/mcp/services` | 服务列表 |
//! | `POST   /api/mcp/services` | 手动注册（远程 streamable_http） |
//! | `GET    /api/mcp/services/{serviceId}` | 服务详情 |
//! | `PUT    /api/mcp/services/{serviceId}` | 更新服务 |
//! | `DELETE /api/mcp/services/{serviceId}` | 软删服务 |
//! | `POST   /api/mcp/services/{serviceId}/test` | 测试连接（不可达返回 ok=false） |
//! | `POST   /api/mcp/services/{serviceId}/discover` | `tools/list` 回写工具 |
//! | `GET    /api/mcp/services/{serviceId}/tools` | 工具列表 |
//! | `POST   /api/mcp/services/{serviceId}/tools/{toolName}/execute` | 执行工具 |
//! | `GET    /api/mcp/services/{serviceId}/vars` | 变量列表（掩码） |
//! | `PUT    /api/mcp/services/{serviceId}/vars` | 保存变量（空值=删除） |
//! | `GET    /api/mcp/services/{serviceId}/versions` | 版本列表 |
//! | `POST   /api/mcp/services/{serviceId}/versions` | 归档新版本（标准三文件） |
//! | `POST   /api/mcp/services/{serviceId}/versions/{versionId}/rollback` | 回滚默认版本 |
//! | `DELETE /api/mcp/versions/{versionId}` | 删除版本 |
//! | `POST   /api/mcp/services/{serviceId}/start` | 启动本机 MCP |
//! | `POST   /api/mcp/services/{serviceId}/stop` | 停止本机 MCP |
//! | `GET    /api/mcp/services/{serviceId}/logs` | 启动日志 |
//!
//! 约定与 `task_routes` 一致：租户 schema 只从鉴权上下文取；`serviceId` 为字符串；
//! 参数错误 → 400，连接失败按 `ok=false` 返回 200（测试）或 400（发现 / 执行）。

use axum::extract::{Path, Query};
use axum::{Extension, Json};
use serde::Deserialize;
use serde_json::Value;

use service::mcp_service::{
    self, McpHealthView, McpLogsView, McpServiceInput, McpServiceView, McpStartView,
    McpToolCallView, McpToolView, McpVarInput, McpVarView, McpVersionInput, McpVersionView,
};

use super::auth::UserContext;
use super::response::{ApiError, ApiResponse};

/// 版本列表。
#[utoipa::path(
    get,
    path = "/api/mcp/services/{serviceId}/versions",
    tag = "MCP 资产治理",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "版本列表（按版本号倒序）", body = ApiResponse<Vec<service::mcp_service::McpVersionView>>),
        (status = 401, description = "未认证", body = ApiError),
        (status = 500, description = "服务端错误", body = ApiError),
    )
)]
pub async fn list_versions(
    Path(serviceId): Path<String>,
) -> Result<Json<ApiResponse<Vec<McpVersionView>>>, ApiError> {
    let id = parse_id(&serviceId)?;
    mcp_service::list_versions(id)
        .await
        .map(ApiResponse::success)
        .map(Json)
        .map_err(ApiError::internal_error)
}

/// 归档新版本（标准三文件）。
#[utoipa::path(
    post,
    path = "/api/mcp/services/{serviceId}/versions",
    tag = "MCP 资产治理",
    security(("bearer_auth" = [])),
    request_body = service::mcp_service::McpVersionInput,
    responses(
        (status = 200, description = "归档成功", body = ApiResponse<service::mcp_service::McpVersionView>),
        (status = 400, description = "参数错误", body = ApiError),
        (status = 401, description = "未认证", body = ApiError),
    )
)]
pub async fn create_version(
    Extension(user): Extension<UserContext>,
    Path(serviceId): Path<String>,
    Json(input): Json<McpVersionInput>,
) -> Result<Json<ApiResponse<McpVersionView>>, ApiError> {
    let id = parse_id(&serviceId)?;
    mcp_service::create_version(id, input, Some(user.user_id))
        .await
        .map(ApiResponse::success)
        .map(Json)
        .map_err(ApiError::bad_request)
}

/// 回滚到指定版本（切换默认版本并停止进程）。
#[utoipa::path(
    post,
    path = "/api/mcp/services/{serviceId}/versions/{versionId}/rollback",
    tag = "MCP 资产治理",
    security(("bearer_auth" = [])),
    params(
        ("serviceId" = String, Path, description = "服务 ID"),
        ("versionId" = String, Path, description = "版本 ID"),
    ),
    responses(
        (status = 200, description = "回滚成功", body = ApiResponse<service::mcp_service::McpVersionView>),
        (status = 400, description = "参数错误", body = ApiError),
        (status = 401, description = "未认证", body = ApiError),
    )
)]
pub async fn rollback_version(
    Path((serviceId, versionId)): Path<(String, String)>,
) -> Result<Json<ApiResponse<McpVersionView>>, ApiError> {
    let service_id = parse_id(&serviceId)?;
    let version_id = parse_id(&versionId)?;
    mcp_service::rollback_version(service_id, version_id)
        .await
        .map(ApiResponse::success)
        .map(Json)
        .map_err(ApiError::bad_request)
}

/// 删除版本（默认版本禁止删除）。
#[utoipa::path(
    delete,
    path = "/api/mcp/versions/{versionId}",
    tag = "MCP 资产治理",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "删除成功（data 为 null）"),
        (status = 400, description = "参数错误或默认版本不可删除", body = ApiError),
        (status = 401, description = "未认证", body = ApiError),
    )
)]
pub async fn delete_version(Path(versionId): Path<String>) -> Result<Json<ApiResponse<()>>, ApiError> {
    let id = parse_id(&versionId)?;
    mcp_service::delete_version(id)
        .await
        .map(|()| ApiResponse::success(()))
        .map(Json)
        .map_err(ApiError::bad_request)
}

/// 启动本机 MCP（物化默认版本 + 拉进程 + 等待 tools/list）。
#[utoipa::path(
    post,
    path = "/api/mcp/services/{serviceId}/start",
    tag = "MCP 资产治理",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "启动成功", body = ApiResponse<service::mcp_service::McpStartView>),
        (status = 400, description = "启动失败", body = ApiError),
        (status = 401, description = "未认证", body = ApiError),
    )
)]
pub async fn start_service(
    Path(serviceId): Path<String>,
) -> Result<Json<ApiResponse<McpStartView>>, ApiError> {
    let id = parse_id(&serviceId)?;
    mcp_service::start_service(id)
        .await
        .map(ApiResponse::success)
        .map(Json)
        .map_err(ApiError::bad_request)
}

/// 停止本机 MCP（幂等）。
#[utoipa::path(
    post,
    path = "/api/mcp/services/{serviceId}/stop",
    tag = "MCP 资产治理",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "停止结果（`true` 表示确实有进程被停止）", body = ApiResponse<bool>),
        (status = 400, description = "参数错误", body = ApiError),
        (status = 401, description = "未认证", body = ApiError),
    )
)]
pub async fn stop_service(
    Path(serviceId): Path<String>,
) -> Result<Json<ApiResponse<bool>>, ApiError> {
    let id = parse_id(&serviceId)?;
    mcp_service::stop_service(id)
        .await
        .map(ApiResponse::success)
        .map(Json)
        .map_err(ApiError::bad_request)
}

/// 启动日志（内存缓冲 + 最近一次运行记录兜底）。
#[utoipa::path(
    get,
    path = "/api/mcp/services/{serviceId}/logs",
    tag = "MCP 资产治理",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "启动日志", body = ApiResponse<service::mcp_service::McpLogsView>),
        (status = 401, description = "未认证", body = ApiError),
        (status = 500, description = "服务端错误", body = ApiError),
    )
)]
pub async fn get_logs(
    Path(serviceId): Path<String>,
) -> Result<Json<ApiResponse<McpLogsView>>, ApiError> {
    let id = parse_id(&serviceId)?;
    mcp_service::service_logs(id)
        .await
        .map(ApiResponse::success)
        .map(Json)
        .map_err(ApiError::internal_error)
}

// ======================== 生成器 / 队列（P3） ========================

/// 生成请求（字段名与前端参数保持一致）。
#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct GenerateRequest {
    /// 服务名（租户内唯一）
    #[serde(rename = "serviceName")]
    pub service_name: String,
    /// 展示名
    #[serde(rename = "displayName", default)]
    pub display_name: String,
    /// 本机端口（0 = 自动）
    #[serde(default)]
    pub port: u16,
    /// 业务需求
    pub requirement: String,
    /// 基础版本（修改现有服务时）
    #[serde(rename = "baseVersionId", default)]
    pub base_version_id: Option<String>,
    /// 指定模型
    #[serde(default)]
    pub model: Option<String>,
    /// 调用链追踪 id
    #[serde(rename = "traceId", default)]
    pub trace_id: Option<String>,
}

/// 队列查询参数。
#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct McpTaskQuery {
    /// 状态筛选：pending / running / completed / failed
    #[serde(default)]
    pub status: Option<String>,
    /// 条数（1~200）
    #[serde(default)]
    pub limit: Option<i64>,
}

/// 生成任务视图。
#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct McpTaskView {
    /// 任务 id
    #[serde(rename = "taskId")]
    pub task_id: String,
    /// 状态
    pub status: String,
    /// 阶段：llm / validate / archive / start / done
    pub stage: Option<String>,
    /// 进度 0~100
    pub progress: i16,
    /// 已尝试次数
    pub attempts: i32,
    /// 失败原因
    pub error: Option<String>,
    /// 关联服务 id（字符串）
    #[serde(rename = "refId")]
    pub ref_id: Option<String>,
    /// 入队时间（RFC3339）
    #[serde(rename = "createdAt")]
    pub created_at: String,
    /// 结束时间
    #[serde(rename = "finishedAt")]
    pub finished_at: Option<String>,
}

impl From<task_queue::ticket::TaskTicket> for McpTaskView {
    fn from(ticket: task_queue::ticket::TaskTicket) -> Self {
        Self {
            task_id: ticket.id,
            status: ticket.status,
            stage: ticket.stage,
            progress: ticket.progress,
            attempts: ticket.attempts,
            error: ticket.error,
            ref_id: ticket.ref_id.map(|id| id.to_string()),
            created_at: ticket.created_at.to_rfc3339(),
            finished_at: ticket.finished_at.map(|time| time.to_rfc3339()),
        }
    }
}

/// 票据里保存的生成请求（重试用）。
#[derive(Debug, Deserialize)]
struct StoredGeneratePayload {
    service_name: String,
    #[serde(default)]
    display_name: String,
    #[serde(default)]
    port: u16,
    requirement: String,
    #[serde(default)]
    base_version_id: Option<i64>,
    #[serde(default)]
    model: Option<String>,
}

fn parse_optional_id(raw: Option<&String>) -> Result<Option<i64>, ApiError> {
    match raw
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
    {
        None => Ok(None),
        Some(value) => value
            .parse::<i64>()
            .map(Some)
            .map_err(|_| ApiError::bad_request(format!("无效的ID：{value}"))),
    }
}

fn map_task_error(err: task_queue::TaskError) -> ApiError {
    match err {
        task_queue::TaskError::Invalid(message) => ApiError::bad_request(message),
        task_queue::TaskError::Transient(message) => ApiError::service_unavailable(message),
        task_queue::TaskError::Fatal(message) => ApiError::internal_error(message),
    }
}

fn enqueue_generate(tenant: String, payload: StoredGeneratePayload) -> task_queue::McpGenerateTask {
    task_queue::McpGenerateTask {
        tenant,
        service_name: payload.service_name,
        display_name: payload.display_name,
        port: payload.port,
        requirement: payload.requirement,
        base_version_id: payload.base_version_id,
        model: payload.model,
        task_id: None,
        ref_id: None,
        trace_id: None,
        version: task_queue::CONTRACT_VERSION,
    }
}

/// 入队 MCP 生成任务（202）。
#[utoipa::path(
    post,
    path = "/api/mcp/generate",
    tag = "MCP 资产治理",
    security(("bearer_auth" = [])),
    request_body = GenerateRequest,
    responses(
        (status = 202, description = "已入队，返回 `{ taskId, status }`", body = ApiResponse<serde_json::Value>),
        (status = 400, description = "参数错误", body = ApiError),
        (status = 401, description = "未认证", body = ApiError),
        (status = 503, description = "任务队列未开启 / 不可用", body = ApiError),
    )
)]
pub async fn generate_mcp_service(
    Extension(user): Extension<UserContext>,
    Json(request): Json<GenerateRequest>,
) -> Result<
    (
        axum::http::StatusCode,
        Json<ApiResponse<serde_json::Value>>,
    ),
    ApiError,
> {
    let base_version_id = parse_optional_id(request.base_version_id.as_ref())?;
    let task = task_queue::McpGenerateTask {
        tenant: database::current_schema_name(),
        service_name: request.service_name,
        display_name: request.display_name,
        port: request.port,
        requirement: request.requirement,
        base_version_id,
        model: request.model,
        task_id: None,
        ref_id: None,
        trace_id: request.trace_id,
        version: task_queue::CONTRACT_VERSION,
    };
    let cfg = task_queue::TaskQueueConfig::from_env();
    let pool = database::get_write_pool()
        .map_err(|err| ApiError::internal_error(format!("数据库连接失败: {err}")))?;
    let task_id = task_queue::push_mcp_generate(&pool, task, &cfg, Some(user.user_id))
        .await
        .map_err(map_task_error)?;
    Ok((
        axum::http::StatusCode::ACCEPTED,
        Json(ApiResponse::success(serde_json::json!({
            "taskId": task_id,
            "status": "pending"
        }))),
    ))
}

/// 生成任务列表（按创建时间倒序）。
#[utoipa::path(
    get,
    path = "/api/mcp/tasks",
    tag = "MCP 资产治理",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "生成任务列表", body = ApiResponse<Vec<McpTaskView>>),
        (status = 401, description = "未认证", body = ApiError),
        (status = 500, description = "服务端错误", body = ApiError),
    )
)]
pub async fn list_mcp_tasks(
    Query(query): Query<McpTaskQuery>,
) -> Result<Json<ApiResponse<Vec<McpTaskView>>>, ApiError> {
    let schema = database::current_schema_name();
    let pool = database::get_write_pool()
        .map_err(|err| ApiError::internal_error(format!("数据库连接失败: {err}")))?;
    let tickets = task_queue::ticket::list_by_type(
        &pool,
        &schema,
        "mcp_generate",
        query.status.as_deref(),
        query.limit.unwrap_or(50),
    )
    .await
    .map_err(|err| ApiError::internal_error(err.to_string()))?;
    Ok(Json(ApiResponse::success(
        tickets.into_iter().map(McpTaskView::from).collect(),
    )))
}

/// 按原参数重试已结束任务（202）。
#[utoipa::path(
    post,
    path = "/api/mcp/tasks/{taskId}/retry",
    tag = "MCP 资产治理",
    security(("bearer_auth" = [])),
    responses(
        (status = 202, description = "已按原参数重新入队，返回 `{ taskId, status }`", body = ApiResponse<serde_json::Value>),
        (status = 400, description = "任务尚未结束或参数缺失", body = ApiError),
        (status = 401, description = "未认证", body = ApiError),
        (status = 404, description = "任务不存在", body = ApiError),
        (status = 500, description = "服务端错误", body = ApiError),
    )
)]
pub async fn retry_mcp_task(
    Extension(user): Extension<UserContext>,
    Path(taskId): Path<String>,
) -> Result<
    (
        axum::http::StatusCode,
        Json<ApiResponse<serde_json::Value>>,
    ),
    ApiError,
> {
    let schema = database::current_schema_name();
    let pool = database::get_write_pool()
        .map_err(|err| ApiError::internal_error(format!("数据库连接失败: {err}")))?;
    let ticket = task_queue::ticket::get(&pool, &schema, &taskId)
        .await
        .map_err(|err| ApiError::internal_error(err.to_string()))?
        .ok_or_else(|| ApiError::not_found("任务不存在".to_string()))?;
    if ticket.task_type != "mcp_generate" {
        return Err(ApiError::bad_request(
            "仅支持重试 MCP 生成任务".to_string(),
        ));
    }
    if ticket.status != "failed" && ticket.status != "completed" {
        return Err(ApiError::bad_request("任务尚未结束，不能重试".to_string()));
    }
    let payload = ticket
        .payload
        .as_deref()
        .ok_or_else(|| ApiError::bad_request("任务缺少原始参数，无法重试".to_string()))?;
    let stored: StoredGeneratePayload = serde_json::from_str(payload)
        .map_err(|err| ApiError::bad_request(format!("解析任务参数失败: {err}")))?;

    let mut task = enqueue_generate(database::current_schema_name(), stored);
    task.trace_id = Some(taskId.clone());

    let cfg = task_queue::TaskQueueConfig::from_env();
    let new_id = task_queue::push_mcp_generate(&pool, task, &cfg, Some(user.user_id))
        .await
        .map_err(map_task_error)?;
    Ok((
        axum::http::StatusCode::ACCEPTED,
        Json(ApiResponse::success(serde_json::json!({
            "taskId": new_id,
            "status": "pending"
        }))),
    ))
}

/// 删除已结束的生成任务（pending / running 拒绝）。
#[utoipa::path(
    delete,
    path = "/api/mcp/tasks/{taskId}",
    tag = "MCP 资产治理",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "删除成功（data 为 null）"),
        (status = 400, description = "任务不存在或尚未结束", body = ApiError),
        (status = 401, description = "未认证", body = ApiError),
        (status = 500, description = "服务端错误", body = ApiError),
    )
)]
pub async fn delete_mcp_task(
    Path(taskId): Path<String>,
) -> Result<Json<ApiResponse<()>>, ApiError> {
    let schema = database::current_schema_name();
    let pool = database::get_write_pool()
        .map_err(|err| ApiError::internal_error(format!("数据库连接失败: {err}")))?;
    let deleted = task_queue::ticket::delete_finished(&pool, &schema, &taskId, "mcp_generate")
        .await
        .map_err(|err| ApiError::internal_error(err.to_string()))?;
    if !deleted {
        return Err(ApiError::bad_request(
            "任务不存在或尚未结束（生成中禁止删除）".to_string(),
        ));
    }
    Ok(Json(ApiResponse::success(())))
}



/// 执行工具请求体。
#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct ExecuteToolRequest {
    /// 工具入参（JSON 对象）。
    #[serde(default)]
    pub arguments: Value,
    /// 写操作二次确认。
    #[serde(default)]
    pub confirm: bool,
    /// 调用链追踪 id。
    #[serde(rename = "traceId", default)]
    pub trace_id: Option<String>,
}

/// 保存变量请求体。
#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct SaveVarsRequest {
    /// 全量变量集（空值 = 删除该变量）。
    #[serde(default)]
    pub vars: Vec<McpVarInput>,
}

fn parse_id(raw: &str) -> Result<i64, ApiError> {
    raw.parse::<i64>()
        .map_err(|_| ApiError::bad_request(format!("无效的ID：{raw}")))
}

/// 服务列表。
#[utoipa::path(
    get,
    path = "/api/mcp/services",
    tag = "MCP 资产治理",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "服务列表", body = ApiResponse<Vec<service::mcp_service::McpServiceView>>),
        (status = 401, description = "未认证", body = ApiError),
        (status = 500, description = "服务端错误", body = ApiError),
    )
)]
pub async fn list_services() -> Result<Json<ApiResponse<Vec<McpServiceView>>>, ApiError> {
    mcp_service::list_services()
        .await
        .map(ApiResponse::success)
        .map(Json)
        .map_err(ApiError::internal_error)
}

/// 服务详情。
#[utoipa::path(
    get,
    path = "/api/mcp/services/{serviceId}",
    tag = "MCP 资产治理",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "服务详情", body = ApiResponse<service::mcp_service::McpServiceView>),
        (status = 400, description = "参数错误", body = ApiError),
        (status = 401, description = "未认证", body = ApiError),
        (status = 404, description = "服务不存在", body = ApiError),
    )
)]
pub async fn get_service(
    Path(serviceId): Path<String>,
) -> Result<Json<ApiResponse<McpServiceView>>, ApiError> {
    let id = parse_id(&serviceId)?;
    mcp_service::get_service(id)
        .await
        .map(ApiResponse::success)
        .map(Json)
        .map_err(ApiError::not_found)
}

/// 手动注册服务。
#[utoipa::path(
    post,
    path = "/api/mcp/services",
    tag = "MCP 资产治理",
    security(("bearer_auth" = [])),
    request_body = service::mcp_service::McpServiceInput,
    responses(
        (status = 200, description = "注册成功", body = ApiResponse<service::mcp_service::McpServiceView>),
        (status = 400, description = "参数错误", body = ApiError),
        (status = 401, description = "未认证", body = ApiError),
    )
)]
pub async fn create_service(
    Extension(user): Extension<UserContext>,
    Json(input): Json<McpServiceInput>,
) -> Result<Json<ApiResponse<McpServiceView>>, ApiError> {
    mcp_service::create_service(input, Some(user.user_id))
        .await
        .map(ApiResponse::success)
        .map(Json)
        .map_err(ApiError::bad_request)
}

/// 更新服务。
#[utoipa::path(
    put,
    path = "/api/mcp/services/{serviceId}",
    tag = "MCP 资产治理",
    security(("bearer_auth" = [])),
    request_body = service::mcp_service::McpServiceInput,
    responses(
        (status = 200, description = "更新成功", body = ApiResponse<service::mcp_service::McpServiceView>),
        (status = 400, description = "参数错误", body = ApiError),
        (status = 401, description = "未认证", body = ApiError),
    )
)]
pub async fn update_service(
    Extension(user): Extension<UserContext>,
    Path(serviceId): Path<String>,
    Json(input): Json<McpServiceInput>,
) -> Result<Json<ApiResponse<McpServiceView>>, ApiError> {
    let id = parse_id(&serviceId)?;
    mcp_service::update_service(id, input, Some(user.user_id))
        .await
        .map(ApiResponse::success)
        .map(Json)
        .map_err(ApiError::bad_request)
}

/// 删除服务（软删）。
#[utoipa::path(
    delete,
    path = "/api/mcp/services/{serviceId}",
    tag = "MCP 资产治理",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "删除成功（data 为 null）"),
        (status = 400, description = "参数错误", body = ApiError),
        (status = 401, description = "未认证", body = ApiError),
    )
)]
pub async fn delete_service(
    Path(serviceId): Path<String>,
) -> Result<Json<ApiResponse<()>>, ApiError> {
    let id = parse_id(&serviceId)?;
    mcp_service::delete_service(id)
        .await
        .map(|()| ApiResponse::success(()))
        .map(Json)
        .map_err(ApiError::bad_request)
}

/// 测试连接（不可达返回 `ok=false`，仍为 200）。
#[utoipa::path(
    post,
    path = "/api/mcp/services/{serviceId}/test",
    tag = "MCP 资产治理",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "测试结果（`ok=false` 表示不可达，仍返回 200）", body = ApiResponse<service::mcp_service::McpHealthView>),
        (status = 400, description = "参数错误", body = ApiError),
        (status = 401, description = "未认证", body = ApiError),
    )
)]
pub async fn test_service(
    Path(serviceId): Path<String>,
) -> Result<Json<ApiResponse<McpHealthView>>, ApiError> {
    let id = parse_id(&serviceId)?;
    mcp_service::test_connection(id)
        .await
        .map(ApiResponse::success)
        .map(Json)
        .map_err(ApiError::bad_request)
}

/// 发现工具。
#[utoipa::path(
    post,
    path = "/api/mcp/services/{serviceId}/discover",
    tag = "MCP 资产治理",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "发现到的工具列表", body = ApiResponse<Vec<service::mcp_service::McpToolView>>),
        (status = 400, description = "参数或连接错误", body = ApiError),
        (status = 401, description = "未认证", body = ApiError),
    )
)]
pub async fn discover_service(
    Path(serviceId): Path<String>,
) -> Result<Json<ApiResponse<Vec<McpToolView>>>, ApiError> {
    let id = parse_id(&serviceId)?;
    mcp_service::discover_tools(id)
        .await
        .map(ApiResponse::success)
        .map(Json)
        .map_err(ApiError::bad_request)
}

/// 工具列表。
#[utoipa::path(
    get,
    path = "/api/mcp/services/{serviceId}/tools",
    tag = "MCP 资产治理",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "已发现工具列表", body = ApiResponse<Vec<service::mcp_service::McpToolView>>),
        (status = 401, description = "未认证", body = ApiError),
        (status = 500, description = "服务端错误", body = ApiError),
    )
)]
pub async fn list_tools(
    Path(serviceId): Path<String>,
) -> Result<Json<ApiResponse<Vec<McpToolView>>>, ApiError> {
    let id = parse_id(&serviceId)?;
    mcp_service::list_tools(id)
        .await
        .map(ApiResponse::success)
        .map(Json)
        .map_err(ApiError::internal_error)
}

/// 变量列表（掩码）。
#[utoipa::path(
    get,
    path = "/api/mcp/services/{serviceId}/vars",
    tag = "MCP 资产治理",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "变量列表（值固定掩码）", body = ApiResponse<Vec<service::mcp_service::McpVarView>>),
        (status = 401, description = "未认证", body = ApiError),
        (status = 500, description = "服务端错误", body = ApiError),
    )
)]
pub async fn list_vars(
    Path(serviceId): Path<String>,
) -> Result<Json<ApiResponse<Vec<McpVarView>>>, ApiError> {
    let id = parse_id(&serviceId)?;
    mcp_service::list_vars(id)
        .await
        .map(ApiResponse::success)
        .map(Json)
        .map_err(ApiError::internal_error)
}

/// 保存变量（全量替换；空值 = 删除）。
#[utoipa::path(
    put,
    path = "/api/mcp/services/{serviceId}/vars",
    tag = "MCP 资产治理",
    security(("bearer_auth" = [])),
    request_body = SaveVarsRequest,
    responses(
        (status = 200, description = "保存后的变量列表（值固定掩码）", body = ApiResponse<Vec<service::mcp_service::McpVarView>>),
        (status = 400, description = "参数错误", body = ApiError),
        (status = 401, description = "未认证", body = ApiError),
    )
)]
pub async fn save_vars(
    Path(serviceId): Path<String>,
    Json(request): Json<SaveVarsRequest>,
) -> Result<Json<ApiResponse<Vec<McpVarView>>>, ApiError> {
    let id = parse_id(&serviceId)?;
    mcp_service::save_vars(id, request.vars)
        .await
        .map(ApiResponse::success)
        .map(Json)
        .map_err(ApiError::bad_request)
}

/// 执行工具。
#[utoipa::path(
    post,
    path = "/api/mcp/services/{serviceId}/tools/{toolName}/execute",
    tag = "MCP 资产治理",
    security(("bearer_auth" = [])),
    params(
        ("serviceId" = String, Path, description = "服务 ID"),
        ("toolName" = String, Path, description = "工具名"),
    ),
    request_body = ExecuteToolRequest,
    responses(
        (status = 200, description = "执行结果", body = ApiResponse<service::mcp_service::McpToolCallView>),
        (status = 400, description = "参数错误 / 未确认 / 执行失败", body = ApiError),
        (status = 401, description = "未认证", body = ApiError),
    )
)]
pub async fn execute_tool(
    Extension(user): Extension<UserContext>,
    Path((serviceId, toolName)): Path<(String, String)>,
    Json(request): Json<ExecuteToolRequest>,
) -> Result<Json<ApiResponse<McpToolCallView>>, ApiError> {
    let id = parse_id(&serviceId)?;
    mcp_service::execute_tool(
        id,
        &toolName,
        request.arguments,
        request.confirm,
        Some(user.user_id),
        request.trace_id.as_deref(),
    )
    .await
    .map(ApiResponse::success)
    .map(Json)
    .map_err(ApiError::bad_request)
}
