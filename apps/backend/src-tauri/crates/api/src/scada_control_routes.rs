//! SCADA 反向控制接口：`POST /api/scada/actions`、`GET /api/scada/actions`。

use axum::extract::Query;
use axum::{Extension, Json};
use serde::Deserialize;

use service::scada_control_service::{self, ScadaActionInput, ScadaActionResult};

use super::auth::{AuthPrincipal, UserContext};
use super::response::{ApiError, ApiResponse};

fn parse_opt_id(raw: &Option<String>, field: &str) -> Result<Option<i64>, ApiError> {
    match raw {
        Some(s) if !s.trim().is_empty() => s.trim().parse::<i64>().map(Some).map_err(|_| ApiError::bad_request(format!("无效的{}: {}", field, s))),
        _ => Ok(None),
    }
}

fn map_err(err: String) -> ApiError {
    if err.contains("频繁") {
        ApiError::too_many_requests(err)
    } else if err.contains("不存在") {
        ApiError::not_found(err)
    } else if err.contains("权限") || err.contains("不允许") || err.contains("未开启") || err.contains("未绑定") {
        ApiError::forbidden(err)
    } else {
        ApiError::bad_request(err)
    }
}

pub async fn create_action(
    Extension(principal): Extension<AuthPrincipal>,
    user_ctx: Option<Extension<UserContext>>,
    Json(input): Json<ScadaActionInput>,
) -> Result<Json<ApiResponse<ScadaActionResult>>, ApiError> {
    let (operator_id, operator_name) = match &user_ctx {
        Some(Extension(ctx)) => (Some(ctx.user_id), Some(ctx.username.clone())),
        None => (None, Some(format!("api_key:{}", principal.subject))),
    };
    scada_control_service::write_point_action(&input, operator_id, operator_name)
        .await
        .map(|v| Json(ApiResponse::success(v)))
        .map_err(map_err)
}

#[derive(Debug, Deserialize)]
pub struct ActionLogQuery {
    #[serde(default, rename = "deviceId", alias = "device_id")]
    pub device_id: Option<String>,
    #[serde(default, rename = "screenId", alias = "screen_id")]
    pub screen_id: Option<String>,
    #[serde(default)]
    pub result: Option<String>,
    #[serde(default)]
    pub limit: Option<i64>,
}

pub async fn list_actions(
    Query(q): Query<ActionLogQuery>,
) -> Result<Json<ApiResponse<Vec<database::models::ScadaCommandLog>>>, ApiError> {
    let device_id = parse_opt_id(&q.device_id, "deviceId")?;
    let screen_id = parse_opt_id(&q.screen_id, "screenId")?;
    scada_control_service::list_action_logs(device_id, screen_id, q.result, q.limit)
        .await
        .map(|v| Json(ApiResponse::success(v)))
        .map_err(ApiError::internal_error)
}