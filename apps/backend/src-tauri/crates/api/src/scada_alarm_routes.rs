//! SCADA 告警查询接口：`GET /api/scada/alarms`。

use axum::extract::Query;
use axum::Json;
use serde::Deserialize;

use service::scada_alarm_service;

use super::response::{ApiError, ApiResponse};

fn parse_opt_id(raw: &Option<String>, field: &str) -> Result<Option<i64>, ApiError> {
    match raw {
        Some(s) if !s.trim().is_empty() => s.trim().parse::<i64>().map(Some).map_err(|_| ApiError::bad_request(format!("无效的{}: {}", field, s))),
        _ => Ok(None),
    }
}

#[derive(Debug, Deserialize)]
pub struct AlarmQuery {
    #[serde(default, rename = "edgeId", alias = "edge_id")]
    pub edge_id: Option<String>,
    #[serde(default, rename = "deviceId", alias = "device_id")]
    pub device_id: Option<String>,
    #[serde(default)]
    pub state: Option<String>,
    #[serde(default)]
    pub level: Option<String>,
    #[serde(default)]
    pub limit: Option<i64>,
}

pub async fn list_alarms(
    Query(q): Query<AlarmQuery>,
) -> Result<Json<ApiResponse<Vec<database::models::ScadaEdgeAlarm>>>, ApiError> {
    let edge_id = parse_opt_id(&q.edge_id, "edgeId")?;
    let device_id = parse_opt_id(&q.device_id, "deviceId")?;
    scada_alarm_service::list_alarms(edge_id, device_id, q.state, q.level, q.limit)
        .await
        .map(|v| Json(ApiResponse::success(v)))
        .map_err(ApiError::internal_error)
}