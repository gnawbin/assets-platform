//! SCADA 组态模块 HTTP API（Phase 1 基础数据：边缘节点/通道/设备/点位）。
//! 挂在 protected_routes（auth_middleware 注入 JWT + 租户 schema）。

use axum::extract::{Path, Query};
use axum::{Extension, Json};
use serde::Deserialize;

use service::scada_service::{
    self, ScadaChannelInput, ScadaDeviceInput, ScadaEdgeInput, ScadaEdgeTestResult, ScadaPointInput,
};

use super::auth::UserContext;
use super::response::{ApiError, ApiResponse};

fn parse_id(raw: &str, field: &str) -> Result<i64, ApiError> {
    raw.trim()
        .parse::<i64>()
        .map_err(|_| ApiError::bad_request(format!("无效的{}: {}", field, raw)))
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

fn map_err(err: String) -> ApiError {
    if err.contains("不存在") {
        ApiError::not_found(err)
    } else {
        ApiError::bad_request(err)
    }
}

#[derive(Debug, Deserialize)]
pub struct EdgeFilter {
    #[serde(default, rename = "edgeId", alias = "edge_id")]
    pub edge_id: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct DeviceFilter {
    #[serde(default, rename = "channelId", alias = "channel_id")]
    pub channel_id: Option<String>,
    #[serde(default, rename = "edgeId", alias = "edge_id")]
    pub edge_id: Option<String>,
}

// ===== 边缘节点 =====

pub async fn list_edges(
) -> Result<Json<ApiResponse<Vec<database::models::ScadaEdge>>>, ApiError> {
    scada_service::list_edges()
        .await
        .map(|v| Json(ApiResponse::success(v)))
        .map_err(ApiError::internal_error)
}

pub async fn get_edge(
    Path(id): Path<String>,
) -> Result<Json<ApiResponse<database::models::ScadaEdge>>, ApiError> {
    let id = parse_id(&id, "edgeId")?;
    scada_service::get_edge(id)
        .await
        .map(|v| Json(ApiResponse::success(v)))
        .map_err(map_err)
}

pub async fn create_edge(
    user_ctx: Option<Extension<UserContext>>,
    Json(input): Json<ScadaEdgeInput>,
) -> Result<Json<ApiResponse<database::models::ScadaEdge>>, ApiError> {
    scada_service::create_edge(&input, operator(&user_ctx))
        .await
        .map(|v| Json(ApiResponse::success(v)))
        .map_err(map_err)
}

pub async fn update_edge(
    Path(id): Path<String>,
    user_ctx: Option<Extension<UserContext>>,
    Json(input): Json<ScadaEdgeInput>,
) -> Result<Json<ApiResponse<database::models::ScadaEdge>>, ApiError> {
    let id = parse_id(&id, "edgeId")?;
    scada_service::update_edge(id, &input, operator(&user_ctx))
        .await
        .map(|v| Json(ApiResponse::success(v)))
        .map_err(map_err)
}

pub async fn delete_edge(
    Path(id): Path<String>,
    user_ctx: Option<Extension<UserContext>>,
) -> Result<Json<ApiResponse<()>>, ApiError> {
    let id = parse_id(&id, "edgeId")?;
    scada_service::delete_edge(id, operator(&user_ctx))
        .await
        .map(|_| Json(ApiResponse::success(())))
        .map_err(map_err)
}

pub async fn test_edge(
    Path(id): Path<String>,
) -> Result<Json<ApiResponse<ScadaEdgeTestResult>>, ApiError> {
    let id = parse_id(&id, "edgeId")?;
    scada_service::test_edge(id)
        .await
        .map(|v| Json(ApiResponse::success(v)))
        .map_err(map_err)
}
// ===== 通道 =====

pub async fn list_channels(
    Query(q): Query<EdgeFilter>,
) -> Result<Json<ApiResponse<Vec<database::models::ScadaChannel>>>, ApiError> {
    let edge_id = parse_opt_id(&q.edge_id, "edgeId")?;
    scada_service::list_channels(edge_id)
        .await
        .map(|v| Json(ApiResponse::success(v)))
        .map_err(ApiError::internal_error)
}

pub async fn get_channel(
    Path(id): Path<String>,
) -> Result<Json<ApiResponse<database::models::ScadaChannel>>, ApiError> {
    let id = parse_id(&id, "channelId")?;
    scada_service::get_channel(id)
        .await
        .map(|v| Json(ApiResponse::success(v)))
        .map_err(map_err)
}

pub async fn create_channel(
    user_ctx: Option<Extension<UserContext>>,
    Json(input): Json<ScadaChannelInput>,
) -> Result<Json<ApiResponse<database::models::ScadaChannel>>, ApiError> {
    scada_service::create_channel(&input, operator(&user_ctx))
        .await
        .map(|v| Json(ApiResponse::success(v)))
        .map_err(map_err)
}

pub async fn update_channel(
    Path(id): Path<String>,
    user_ctx: Option<Extension<UserContext>>,
    Json(input): Json<ScadaChannelInput>,
) -> Result<Json<ApiResponse<database::models::ScadaChannel>>, ApiError> {
    let id = parse_id(&id, "channelId")?;
    scada_service::update_channel(id, &input, operator(&user_ctx))
        .await
        .map(|v| Json(ApiResponse::success(v)))
        .map_err(map_err)
}

pub async fn delete_channel(
    Path(id): Path<String>,
    user_ctx: Option<Extension<UserContext>>,
) -> Result<Json<ApiResponse<()>>, ApiError> {
    let id = parse_id(&id, "channelId")?;
    scada_service::delete_channel(id, operator(&user_ctx))
        .await
        .map(|_| Json(ApiResponse::success(())))
        .map_err(map_err)
}

// ===== 设备 =====

pub async fn list_devices(
    Query(q): Query<DeviceFilter>,
) -> Result<Json<ApiResponse<Vec<database::models::ScadaDevice>>>, ApiError> {
    let channel_id = parse_opt_id(&q.channel_id, "channelId")?;
    let edge_id = parse_opt_id(&q.edge_id, "edgeId")?;
    scada_service::list_devices(channel_id, edge_id)
        .await
        .map(|v| Json(ApiResponse::success(v)))
        .map_err(ApiError::internal_error)
}

pub async fn get_device(
    Path(id): Path<String>,
) -> Result<Json<ApiResponse<database::models::ScadaDevice>>, ApiError> {
    let id = parse_id(&id, "deviceId")?;
    scada_service::get_device(id)
        .await
        .map(|v| Json(ApiResponse::success(v)))
        .map_err(map_err)
}

pub async fn create_device(
    user_ctx: Option<Extension<UserContext>>,
    Json(input): Json<ScadaDeviceInput>,
) -> Result<Json<ApiResponse<database::models::ScadaDevice>>, ApiError> {
    scada_service::create_device(&input, operator(&user_ctx))
        .await
        .map(|v| Json(ApiResponse::success(v)))
        .map_err(map_err)
}

pub async fn update_device(
    Path(id): Path<String>,
    user_ctx: Option<Extension<UserContext>>,
    Json(input): Json<ScadaDeviceInput>,
) -> Result<Json<ApiResponse<database::models::ScadaDevice>>, ApiError> {
    let id = parse_id(&id, "deviceId")?;
    scada_service::update_device(id, &input, operator(&user_ctx))
        .await
        .map(|v| Json(ApiResponse::success(v)))
        .map_err(map_err)
}

pub async fn delete_device(
    Path(id): Path<String>,
    user_ctx: Option<Extension<UserContext>>,
) -> Result<Json<ApiResponse<()>>, ApiError> {
    let id = parse_id(&id, "deviceId")?;
    scada_service::delete_device(id, operator(&user_ctx))
        .await
        .map(|_| Json(ApiResponse::success(())))
        .map_err(map_err)
}
// ===== 点位 =====

pub async fn list_points(
    Path(device_id): Path<String>,
) -> Result<Json<ApiResponse<Vec<database::models::ScadaPoint>>>, ApiError> {
    let device_id = parse_id(&device_id, "deviceId")?;
    scada_service::list_points(device_id)
        .await
        .map(|v| Json(ApiResponse::success(v)))
        .map_err(map_err)
}

pub async fn get_point(
    Path(id): Path<String>,
) -> Result<Json<ApiResponse<database::models::ScadaPoint>>, ApiError> {
    let id = parse_id(&id, "pointId")?;
    scada_service::get_point(id)
        .await
        .map(|v| Json(ApiResponse::success(v)))
        .map_err(map_err)
}

pub async fn create_point(
    user_ctx: Option<Extension<UserContext>>,
    Json(input): Json<ScadaPointInput>,
) -> Result<Json<ApiResponse<database::models::ScadaPoint>>, ApiError> {
    scada_service::create_point(&input, operator(&user_ctx))
        .await
        .map(|v| Json(ApiResponse::success(v)))
        .map_err(map_err)
}

pub async fn update_point(
    Path(id): Path<String>,
    user_ctx: Option<Extension<UserContext>>,
    Json(input): Json<ScadaPointInput>,
) -> Result<Json<ApiResponse<database::models::ScadaPoint>>, ApiError> {
    let id = parse_id(&id, "pointId")?;
    scada_service::update_point(id, &input, operator(&user_ctx))
        .await
        .map(|v| Json(ApiResponse::success(v)))
        .map_err(map_err)
}

pub async fn delete_point(
    Path(id): Path<String>,
    user_ctx: Option<Extension<UserContext>>,
) -> Result<Json<ApiResponse<()>>, ApiError> {
    let id = parse_id(&id, "pointId")?;
    scada_service::delete_point(id, operator(&user_ctx))
        .await
        .map(|_| Json(ApiResponse::success(())))
        .map_err(map_err)
}
// ===== EdgeCtrl 配置同步 =====

pub async fn sync_edge(
    Path(id): Path<String>,
    user_ctx: Option<Extension<UserContext>>,
) -> Result<Json<ApiResponse<service::scada_edge_sync::EdgeSyncResult>>, ApiError> {
    let id = parse_id(&id, "edgeId")?;
    service::scada_edge_sync::sync_edge(id, operator(&user_ctx))
        .await
        .map(|v| Json(ApiResponse::success(v)))
        .map_err(map_err)
}