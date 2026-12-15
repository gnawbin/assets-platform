//! SCADA OPC UA 代理接口：平台后端代理调用 EdgeCtrl `/api/v1/opcua/*`。

use axum::extract::{Path, Query};
use axum::{Extension, Json};
use serde::Deserialize;
use serde_json::Value;

use edgectrl_client::types::{
    OpcUaBrowseRequest, OpcUaMappingInput, OpcUaNodeInput, OpcUaNodeView, OpcUaTreeResponse,
};
use service::scada_opcua_proxy_service as proxy;

use super::auth::UserContext;
use super::response::{ApiError, ApiResponse};

fn parse_id(raw: &str, field: &str) -> Result<i64, ApiError> {
    raw.trim().parse::<i64>().map_err(|_| ApiError::bad_request(format!("无效的{}: {}", field, raw)))
}
fn operator(user_ctx: &Option<Extension<UserContext>>) -> Option<i64> {
    user_ctx.as_ref().map(|Extension(ctx)| ctx.user_id)
}
fn map_err(err: String) -> ApiError {
    if err.contains("不存在") { ApiError::not_found(err) } else { ApiError::bad_request(err) }
}

#[derive(Debug, Deserialize)]
pub struct TreeQuery {
    #[serde(default, rename = "parent_id", alias = "parentId")]
    pub parent_id: Option<String>,
    #[serde(default)]
    pub depth: Option<i32>,
    #[serde(default)]
    pub refresh: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct MappingQuery {
    #[serde(default, rename = "node_id", alias = "nodeId")]
    pub node_id: Option<String>,
    #[serde(default, rename = "point_external_id", alias = "pointExternalId")]
    pub point_external_id: Option<String>,
}

pub async fn get_tree(
    Path(edge_id): Path<String>,
    Query(q): Query<TreeQuery>,
) -> Result<Json<ApiResponse<OpcUaTreeResponse>>, ApiError> {
    let edge_id = parse_id(&edge_id, "edgeId")?;
    proxy::get_tree(edge_id, q.parent_id.as_deref(), q.depth, q.refresh.unwrap_or(false))
        .await
        .map(|v| Json(ApiResponse::success(v)))
        .map_err(map_err)
}

pub async fn create_node(
    Path(edge_id): Path<String>,
    Json(input): Json<OpcUaNodeInput>,
) -> Result<Json<ApiResponse<OpcUaNodeView>>, ApiError> {
    let edge_id = parse_id(&edge_id, "edgeId")?;
    proxy::create_node(edge_id, &input)
        .await
        .map(|v| Json(ApiResponse::success(v)))
        .map_err(map_err)
}

pub async fn update_node(
    Path((edge_id, node_id)): Path<(String, String)>,
    Json(input): Json<OpcUaNodeInput>,
) -> Result<Json<ApiResponse<OpcUaNodeView>>, ApiError> {
    let edge_id = parse_id(&edge_id, "edgeId")?;
    proxy::update_node(edge_id, &node_id, &input)
        .await
        .map(|v| Json(ApiResponse::success(v)))
        .map_err(map_err)
}

pub async fn delete_node(
    Path((edge_id, node_id)): Path<(String, String)>,
) -> Result<Json<ApiResponse<Value>>, ApiError> {
    let edge_id = parse_id(&edge_id, "edgeId")?;
    proxy::delete_node(edge_id, &node_id)
        .await
        .map(|v| Json(ApiResponse::success(v)))
        .map_err(map_err)
}

pub async fn list_mappings(
    Path(edge_id): Path<String>,
    Query(q): Query<MappingQuery>,
) -> Result<Json<ApiResponse<Value>>, ApiError> {
    let edge_id = parse_id(&edge_id, "edgeId")?;
    proxy::list_mappings(edge_id, q.node_id.as_deref(), q.point_external_id.as_deref())
        .await
        .map(|v| Json(ApiResponse::success(v)))
        .map_err(map_err)
}

pub async fn create_mapping(
    Path(edge_id): Path<String>,
    Json(input): Json<OpcUaMappingInput>,
) -> Result<Json<ApiResponse<Value>>, ApiError> {
    let edge_id = parse_id(&edge_id, "edgeId")?;
    proxy::create_mapping(edge_id, &input)
        .await
        .map(|v| Json(ApiResponse::success(v)))
        .map_err(map_err)
}

pub async fn update_mapping(
    Path((edge_id, mapping_id)): Path<(String, String)>,
    Json(input): Json<OpcUaMappingInput>,
) -> Result<Json<ApiResponse<Value>>, ApiError> {
    let edge_id = parse_id(&edge_id, "edgeId")?;
    proxy::update_mapping(edge_id, &mapping_id, &input)
        .await
        .map(|v| Json(ApiResponse::success(v)))
        .map_err(map_err)
}

pub async fn delete_mapping(
    Path((edge_id, mapping_id)): Path<(String, String)>,
) -> Result<Json<ApiResponse<Value>>, ApiError> {
    let edge_id = parse_id(&edge_id, "edgeId")?;
    proxy::delete_mapping(edge_id, &mapping_id)
        .await
        .map(|v| Json(ApiResponse::success(v)))
        .map_err(map_err)
}

pub async fn browse_remote(
    Path(edge_id): Path<String>,
    Json(req): Json<OpcUaBrowseRequest>,
) -> Result<Json<ApiResponse<Value>>, ApiError> {
    let edge_id = parse_id(&edge_id, "edgeId")?;
    proxy::browse_remote(edge_id, &req)
        .await
        .map(|v| Json(ApiResponse::success(v)))
        .map_err(map_err)
}

pub async fn export_backup(
    Path(edge_id): Path<String>,
    user_ctx: Option<Extension<UserContext>>,
) -> Result<Json<ApiResponse<Value>>, ApiError> {
    let edge_id = parse_id(&edge_id, "edgeId")?;
    proxy::export_backup(edge_id, operator(&user_ctx))
        .await
        .map(|v| Json(ApiResponse::success(v)))
        .map_err(map_err)
}

pub async fn import_tree(
    Path(edge_id): Path<String>,
    Json(tree): Json<Value>,
) -> Result<Json<ApiResponse<Value>>, ApiError> {
    let edge_id = parse_id(&edge_id, "edgeId")?;
    proxy::import_tree(edge_id, tree)
        .await
        .map(|v| Json(ApiResponse::success(v)))
        .map_err(map_err)
}