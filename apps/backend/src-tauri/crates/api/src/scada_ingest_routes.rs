//! SCADA 数据推送接收与实时缓存查询接口。
//! - `POST /api/scada/edges/ingest/batch`：仅服务身份 API Key 可调用（scope `scada:edge:ingest`）
//! - `GET /api/scada/points/live`：从平台运行时 PointCache 读取最新值（可选 ids）

use axum::extract::{Query, Extension};
use axum::Json;
use serde::Deserialize;

use service::scada_ingest_service::{self, IngestBatchRequest, IngestBatchResponse};

use super::auth::{AuthPrincipal, PrincipalKind};
use super::response::{ApiError, ApiResponse};

pub async fn ingest_batch(
    Extension(principal): Extension<AuthPrincipal>,
    Json(req): Json<IngestBatchRequest>,
) -> Result<Json<ApiResponse<IngestBatchResponse>>, ApiError> {
    if principal.kind != PrincipalKind::Service {
        return Err(ApiError::forbidden("仅服务身份 API Key 可调用推送接口"));
    }
    let Some(api_key_id) = principal.api_key_id else {
        return Err(ApiError::forbidden("缺少 API Key 主体"));
    };
    match scada_ingest_service::ingest_batch(api_key_id, req).await {
        Ok(resp) => Ok(Json(ApiResponse::success(resp))),
        Err(err) => {
            if err.contains("未绑定") || err.contains("不一致") {
                Err(ApiError::forbidden(err))
            } else {
                Err(ApiError::bad_request(err))
            }
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct LiveQuery {
    #[serde(default, rename = "ids", alias = "point_ids")]
    pub ids: Option<String>,
}

pub async fn point_live(
    Query(q): Query<LiveQuery>,
) -> Result<Json<ApiResponse<Vec<service::scada_runtime::PointCacheEntry>>>, ApiError> {
    let ids: Vec<i64> = q
        .ids
        .unwrap_or_default()
        .split(',')
        .filter_map(|s| s.trim().parse::<i64>().ok())
        .collect();
    Ok(Json(ApiResponse::success(service::scada_runtime::query_points(&ids))))
}