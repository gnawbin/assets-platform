//! SCADA 编排 v1 HTTP API：定义 CRUD / 发布 / 版本 / 回滚 / 执行 / 记录。

use axum::extract::{Path, Query};
use axum::{Extension, Json};
use serde::Deserialize;

use service::scada_orchestration_service::{
    self, OrchestrationRollbackInput, ScadaOrchestrationExecuteInput, ScadaOrchestrationInput,
    ScadaOrchestrationPublishInput, ScadaOrchestrationRunDetail,
};

use super::auth::{AuthPrincipal, UserContext};
use super::response::{ApiError, ApiResponse};

fn parse_id(raw: &str, field: &str) -> Result<i64, ApiError> {
    raw.trim().parse::<i64>().map_err(|_| ApiError::bad_request(format!("无效的{}: {}", field, raw)))
}
fn parse_opt_id(raw: &Option<String>, field: &str) -> Result<Option<i64>, ApiError> {
    match raw {
        Some(s) if !s.trim().is_empty() => Ok(Some(parse_id(s, field)?)),
        _ => Ok(None),
    }
}
fn operator(user_ctx: &Option<Extension<UserContext>>) -> Option<i64> {
    user_ctx.as_ref().map(|Extension(ctx)| ctx.user_id)
}
fn can_write(principal: &AuthPrincipal) -> bool {
    principal.allows(&["scada:orchestration:write".to_string()])
}
fn map_err(err: String) -> ApiError {
    if err.contains("不存在") {
        ApiError::not_found(err)
    } else if err.contains("已被他人修改") {
        ApiError::conflict(err)
    } else if err.contains("权限") {
        ApiError::forbidden(err)
    } else {
        ApiError::bad_request(err)
    }
}

#[derive(Debug, Deserialize)]
pub struct EdgeFilterQuery {
    #[serde(default, rename = "edgeId", alias = "edge_id")]
    pub edge_id: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct RunFilterQuery {
    #[serde(default, rename = "edgeId", alias = "edge_id")]
    pub edge_id: Option<String>,
    #[serde(default, rename = "orchestrationId", alias = "orchestration_id")]
    pub orchestration_id: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub limit: Option<i64>,
}

pub async fn list_orchestrations(
    Query(q): Query<EdgeFilterQuery>,
) -> Result<Json<ApiResponse<Vec<database::models::ScadaOrchestration>>>, ApiError> {
    let edge_id = parse_opt_id(&q.edge_id, "edgeId")?;
    scada_orchestration_service::list_orchestrations(edge_id)
        .await
        .map(|v| Json(ApiResponse::success(v)))
        .map_err(ApiError::internal_error)
}

pub async fn get_orchestration(
    Path(id): Path<String>,
) -> Result<Json<ApiResponse<database::models::ScadaOrchestration>>, ApiError> {
    let id = parse_id(&id, "orchestrationId")?;
    scada_orchestration_service::get_orchestration(id)
        .await
        .map(|v| Json(ApiResponse::success(v)))
        .map_err(map_err)
}

pub async fn create_orchestration(
    user_ctx: Option<Extension<UserContext>>,
    Json(input): Json<ScadaOrchestrationInput>,
) -> Result<Json<ApiResponse<database::models::ScadaOrchestration>>, ApiError> {
    scada_orchestration_service::create_orchestration(&input, operator(&user_ctx))
        .await
        .map(|v| Json(ApiResponse::success(v)))
        .map_err(map_err)
}

pub async fn update_orchestration(
    Path(id): Path<String>,
    user_ctx: Option<Extension<UserContext>>,
    Json(input): Json<ScadaOrchestrationInput>,
) -> Result<Json<ApiResponse<database::models::ScadaOrchestration>>, ApiError> {
    let id = parse_id(&id, "orchestrationId")?;
    scada_orchestration_service::update_orchestration(id, &input, operator(&user_ctx))
        .await
        .map(|v| Json(ApiResponse::success(v)))
        .map_err(map_err)
}

pub async fn delete_orchestration(
    Path(id): Path<String>,
    user_ctx: Option<Extension<UserContext>>,
) -> Result<Json<ApiResponse<()>>, ApiError> {
    let id = parse_id(&id, "orchestrationId")?;
    scada_orchestration_service::delete_orchestration(id, operator(&user_ctx))
        .await
        .map(|_| Json(ApiResponse::success(())))
        .map_err(map_err)
}

pub async fn publish_orchestration(
    Path(id): Path<String>,
    Extension(principal): Extension<AuthPrincipal>,
    user_ctx: Option<Extension<UserContext>>,
    Json(input): Json<ScadaOrchestrationPublishInput>,
) -> Result<Json<ApiResponse<database::models::ScadaOrchestrationVersion>>, ApiError> {
    let id = parse_id(&id, "orchestrationId")?;
    scada_orchestration_service::publish_orchestration(id, &input, can_write(&principal), operator(&user_ctx))
        .await
        .map(|v| Json(ApiResponse::success(v)))
        .map_err(map_err)
}

pub async fn list_versions(
    Path(id): Path<String>,
) -> Result<Json<ApiResponse<Vec<database::models::ScadaOrchestrationVersion>>>, ApiError> {
    let id = parse_id(&id, "orchestrationId")?;
    scada_orchestration_service::list_versions(id)
        .await
        .map(|v| Json(ApiResponse::success(v)))
        .map_err(ApiError::internal_error)
}

pub async fn rollback_orchestration(
    Path(id): Path<String>,
    Extension(principal): Extension<AuthPrincipal>,
    user_ctx: Option<Extension<UserContext>>,
    Json(input): Json<OrchestrationRollbackInput>,
) -> Result<Json<ApiResponse<database::models::ScadaOrchestrationVersion>>, ApiError> {
    let id = parse_id(&id, "orchestrationId")?;
    scada_orchestration_service::rollback_orchestration(id, &input, can_write(&principal), operator(&user_ctx))
        .await
        .map(|v| Json(ApiResponse::success(v)))
        .map_err(map_err)
}
pub async fn execute_orchestration(
    Path(id): Path<String>,
    Extension(principal): Extension<AuthPrincipal>,
    user_ctx: Option<Extension<UserContext>>,
    Json(input): Json<ScadaOrchestrationExecuteInput>,
) -> Result<Json<ApiResponse<database::models::ScadaOrchestrationRun>>, ApiError> {
    let id = parse_id(&id, "orchestrationId")?;
    scada_orchestration_service::execute_orchestration(id, &input, can_write(&principal), operator(&user_ctx))
        .await
        .map(|v| Json(ApiResponse::success(v)))
        .map_err(map_err)
}

pub async fn list_runs(
    Query(q): Query<RunFilterQuery>,
) -> Result<Json<ApiResponse<Vec<database::models::ScadaOrchestrationRun>>>, ApiError> {
    let edge_id = parse_opt_id(&q.edge_id, "edgeId")?;
    let orchestration_id = parse_opt_id(&q.orchestration_id, "orchestrationId")?;
    scada_orchestration_service::list_runs(edge_id, orchestration_id, q.status, q.limit)
        .await
        .map(|v| Json(ApiResponse::success(v)))
        .map_err(ApiError::internal_error)
}

pub async fn get_run(
    Path(task_id): Path<String>,
) -> Result<Json<ApiResponse<ScadaOrchestrationRunDetail>>, ApiError> {
    scada_orchestration_service::get_run_detail(&task_id)
        .await
        .map(|v| Json(ApiResponse::success(v)))
        .map_err(map_err)
}

pub async fn cancel_run(
    Path(task_id): Path<String>,
) -> Result<Json<ApiResponse<database::models::ScadaOrchestrationRun>>, ApiError> {
    scada_orchestration_service::cancel_run(&task_id)
        .await
        .map(|v| Json(ApiResponse::success(v)))
        .map_err(map_err)
}