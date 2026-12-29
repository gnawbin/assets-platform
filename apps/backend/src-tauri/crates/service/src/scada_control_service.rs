//! SCADA 反向控制：四道闸门 + 幂等/频控 + 调用 EdgeCtrl points/write + 审计落库。

use std::sync::OnceLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use dashmap::DashMap;
use database::models::{ScadaCommandLog, ScadaDevice, ScadaPoint};
use edgectrl_client::types::PointWriteRequest;
use edgectrl_client::EdgeCtrlClient;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tracing::{error, info};
use utils::snowflake::next_id;

fn wr_pool() -> Result<sqlx::PgPool, String> {
    database::get_write_pool().map_err(|e| format!("获取数据库连接失败: {}", e))
}
fn rd_pool() -> Result<sqlx::PgPool, String> {
    database::get_read_pool().map_err(|e| format!("获取数据库连接失败: {}", e))
}

#[derive(Debug, Clone, Deserialize)]
pub struct ScadaActionInput {
    #[serde(default, alias = "screenId", deserialize_with = "database::models::opt_i64_from_string")]
    pub screen_id: Option<i64>,
    #[serde(deserialize_with = "database::models::i64_from_string")]
    pub point_id: i64,
    pub value: Value,
    #[serde(default, alias = "clientRequestId")]
    pub client_request_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScadaActionResult {
    pub log_id: String,
    pub result: String,
    pub message: Option<String>,
    pub client_request_id: Option<String>,
    pub point_id: String,
    pub device_id: String,
}

fn now_window() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() / 60).unwrap_or(0)
}

fn rate_counters() -> &'static DashMap<i64, (u64, u32)> {
    static COUNTERS: OnceLock<DashMap<i64, (u64, u32)>> = OnceLock::new();
    COUNTERS.get_or_init(DashMap::new)
}

fn rate_limit_per_min() -> u32 {
    std::env::var("SCADA_CONTROL_RATE_PER_MIN")
        .ok().and_then(|s| s.parse::<u32>().ok()).unwrap_or(30)
}

fn within_rate_limit(operator_id: Option<i64>) -> bool {
    let limit = rate_limit_per_min();
    if limit == 0 {
        return true;
    }
    let key = operator_id.unwrap_or(0);
    let window = now_window();
    let mut entry = rate_counters().entry(key).or_insert((window, 0));
    if entry.0 != window {
        *entry = (window, 0);
    }
    if entry.1 >= limit {
        return false;
    }
    entry.1 += 1;
    true
}

fn control_enabled() -> bool {
    matches!(
        std::env::var("SCADA_CONTROL_ENABLED").ok().as_deref(),
        Some(v) if v.eq_ignore_ascii_case("true") || v == "1" || v.eq_ignore_ascii_case("yes")
    )
}

fn dec_f64(value: Option<rust_decimal::Decimal>) -> Option<f64> {
    value.and_then(|d| d.to_string().parse::<f64>().ok())
}

fn value_text(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn validate_range(point: &ScadaPoint, value: &Value) -> Result<(), String> {
    let Some(num) = value.as_f64() else { return Ok(()) };
    if let Some(min) = dec_f64(point.min_value) {
        if num < min {
            return Err(format!("写入值 {} 小于允许下限 {}", num, min));
        }
    }
    if let Some(max) = dec_f64(point.max_value) {
        if num > max {
            return Err(format!("写入值 {} 大于允许上限 {}", num, max));
        }
    }
    Ok(())
}

async fn edge_client(edge_id: i64) -> Result<EdgeCtrlClient, String> {
    let edge = crate::scada_service::get_edge(edge_id).await?;
    let token = match edge.edge_token_enc.as_deref() {
        Some(enc) if !enc.is_empty() => utils::crypto::decrypt_api_key(enc)
            .map_err(|e| format!("解密 Edge token 失败: {}", e))?,
        _ => String::new(),
    };
    EdgeCtrlClient::new(edge.base_url.clone(), token, Duration::from_secs(30))
        .map_err(|e| format!("构造 EdgeCtrl 客户端失败: {}", e))
}

async fn insert_rejected_log(
    pool: &sqlx::PgPool,
    prefix: &str,
    input: &ScadaActionInput,
    point: &ScadaPoint,
    device: &ScadaDevice,
    operator_id: Option<i64>,
    operator_name: Option<&str>,
    reason: &str,
) -> Result<ScadaCommandLog, String> {
    let sql = format!(
        r#"INSERT INTO {}scada_command_log
        (id, screen_id, device_id, point_id, point_key, action, request_value, request_value_text,
         result, error_message, operator_id, operator_name, client_request_id, requested_at, completed_at, source)
        VALUES ($1,$2,$3,$4,$5,'write_point',$6,$7,'rejected',$8,$9,$10,$11,NOW(),NOW(),'screen')
        RETURNING *"#,
        prefix
    );
    sqlx::query_as::<_, ScadaCommandLog>(sqlx::AssertSqlSafe(sql))
        .bind(next_id() as i64)
        .bind(input.screen_id)
        .bind(device.id)
        .bind(point.id)
        .bind(&point.point_key)
        .bind(&input.value)
        .bind(value_text(&input.value).chars().take(255).collect::<String>())
        .bind(reason)
        .bind(operator_id)
        .bind(operator_name)
        .bind(&input.client_request_id)
        .fetch_one(pool)
        .await
        .map_err(|e| format!("写入控制拒绝审计失败: {}", e))
}
pub async fn write_point_action(
    input: &ScadaActionInput,
    operator_id: Option<i64>,
    operator_name: Option<String>,
) -> Result<ScadaActionResult, String> {
    let pool = wr_pool()?;
    let prefix = database::schema_prefix();
    let point = crate::scada_service::get_point(input.point_id).await?;
    let device = crate::scada_service::get_device(point.device_id).await?;

    // 幂等：重复 client_request_id 直接返回已有日志结果
    if let Some(req_id) = input.client_request_id.as_deref() {
        if !req_id.trim().is_empty() {
            let existing: Option<ScadaCommandLog> = sqlx::query_as::<_, ScadaCommandLog>(
                sqlx::AssertSqlSafe(format!(
                    "SELECT * FROM {}scada_command_log WHERE client_request_id = $1 LIMIT 1",
                    prefix
                )),
            )
            .bind(req_id)
            .fetch_optional(&pool)
            .await
            .map_err(|e| format!("查询控制幂等记录失败: {}", e))?;
            if let Some(log) = existing {
                return Ok(ScadaActionResult {
                    log_id: log.id.to_string(),
                    result: log.result.unwrap_or_else(|| "pending".to_string()),
                    message: log.error_message,
                    client_request_id: log.client_request_id,
                    point_id: log.point_id.to_string(),
                    device_id: log.device_id.to_string(),
                });
            }
        }
    }

    // 闸门 1：总开关
    if !control_enabled() {
        let reason = "后台控制总开关未开启（SCADA_CONTROL_ENABLED=false）".to_string();
        let _ = insert_rejected_log(&pool, &prefix, input, &point, &device, operator_id, operator_name.as_deref(), &reason).await;
        return Err(reason);
    }

    // 闸门 2：点位可写 + 设备 write_enabled + 范围
    let access = point.access.clone().unwrap_or_else(|| "r".to_string());
    if access != "rw" && access != "w" {
        let reason = format!("点位不允许写（access={}）", access);
        let _ = insert_rejected_log(&pool, &prefix, input, &point, &device, operator_id, operator_name.as_deref(), &reason).await;
        return Err(reason);
    }
    if device.write_enabled.unwrap_or(0) != 1 {
        let reason = "设备未开启写点位（write_enabled=0）".to_string();
        let _ = insert_rejected_log(&pool, &prefix, input, &point, &device, operator_id, operator_name.as_deref(), &reason).await;
        return Err(reason);
    }
    if let Err(reason) = validate_range(&point, &input.value) {
        let _ = insert_rejected_log(&pool, &prefix, input, &point, &device, operator_id, operator_name.as_deref(), &reason).await;
        return Err(reason);
    }
    if device.edge_id == 0 {
        let reason = "设备未绑定 EdgeCtrl（平台不做本地写点）".to_string();
        let _ = insert_rejected_log(&pool, &prefix, input, &point, &device, operator_id, operator_name.as_deref(), &reason).await;
        return Err(reason);
    }
    if !within_rate_limit(operator_id) {
        let reason = "操作过于频繁，请稍后再试".to_string();
        let _ = insert_rejected_log(&pool, &prefix, input, &point, &device, operator_id, operator_name.as_deref(), &reason).await;
        return Err(reason);
    }

    let log_id = next_id() as i64;
    let pending = sqlx::query_as::<_, ScadaCommandLog>(sqlx::AssertSqlSafe(format!(
        r#"INSERT INTO {}scada_command_log
        (id, screen_id, device_id, point_id, point_key, action, request_value, request_value_text,
         result, operator_id, operator_name, client_request_id, requested_at, source)
        VALUES ($1,$2,$3,$4,$5,'write_point',$6,$7,'pending',$8,$9,$10,NOW(),'screen')
        RETURNING *"#,
        prefix
    )))
    .bind(log_id)
    .bind(input.screen_id)
    .bind(device.id)
    .bind(point.id)
    .bind(&point.point_key)
    .bind(&input.value)
    .bind(value_text(&input.value).chars().take(255).collect::<String>())
    .bind(operator_id)
    .bind(&operator_name)
    .bind(&input.client_request_id)
    .fetch_one(&pool)
    .await
    .map_err(|e| format!("写入控制审计失败: {}", e))?;

    let client = match edge_client(device.edge_id).await {
        Ok(c) => c,
        Err(e) => {
            let _ = sqlx::query(sqlx::AssertSqlSafe(format!(
                "UPDATE {}scada_command_log SET result = 'failed', error_message = $2, completed_at = NOW() WHERE id = $1",
                prefix
            ))).bind(pending.id).bind(e.chars().take(500).collect::<String>()).execute(&pool).await;
            error!("SCADA 控制构造 EdgeCtrl 客户端失败: log_id={}, error={}", pending.id, e);
            return Ok(ScadaActionResult {
                log_id: pending.id.to_string(),
                result: "failed".to_string(),
                message: Some(e),
                client_request_id: pending.client_request_id,
                point_id: pending.point_id.to_string(),
                device_id: pending.device_id.to_string(),
            });
        }
    };
    let request_id = input.client_request_id.clone().filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| pending.id.to_string());
    let req = PointWriteRequest {
        point_external_id: Some(point.id.to_string()),
        point_id: None,
        value: input.value.clone(),
    };
    let (result, message) = match client.write_point(&req, Some(&request_id)).await {
        Ok(resp) => {
            let failed = resp.error.as_deref().map(|s| !s.is_empty()).unwrap_or(false)
                || resp.result.as_deref() == Some("failed");
            if failed {
                ("failed".to_string(), resp.error.or(resp.result))
            } else {
                ("success".to_string(), None)
            }
        }
        Err(e) => ("failed".to_string(), Some(e.to_string())),
    };
    let truncated = message.as_ref().map(|s| s.chars().take(500).collect::<String>());
    let updated: Option<ScadaCommandLog> = sqlx::query_as::<_, ScadaCommandLog>(
        sqlx::AssertSqlSafe(format!(
            "UPDATE {}scada_command_log SET result = $2, error_message = $3, completed_at = NOW() WHERE id = $1 RETURNING *",
            prefix
        )),
    )
    .bind(pending.id)
    .bind(&result)
    .bind(&truncated)
    .fetch_optional(&pool)
    .await
    .map_err(|e| format!("更新控制审计失败: {}", e))?;
    info!("SCADA 控制执行完成: log_id={}, point_id={}, result={}", pending.id, point.id, result);
    let log = updated.unwrap_or(pending);
    Ok(ScadaActionResult {
        log_id: log.id.to_string(),
        result: log.result.unwrap_or(result),
        message: log.error_message.or(message),
        client_request_id: log.client_request_id,
        point_id: log.point_id.to_string(),
        device_id: log.device_id.to_string(),
    })
}

pub async fn list_action_logs(
    device_id: Option<i64>,
    screen_id: Option<i64>,
    result: Option<String>,
    limit: Option<i64>,
) -> Result<Vec<ScadaCommandLog>, String> {
    let pool = rd_pool()?;
    let prefix = database::schema_prefix();
    let sql = format!(
        "SELECT * FROM {}scada_command_log WHERE ($1::BIGINT IS NULL OR device_id = $1) AND ($2::BIGINT IS NULL OR screen_id = $2) AND ($3::VARCHAR IS NULL OR result = $3) ORDER BY requested_at DESC LIMIT $4",
        prefix
    );
    sqlx::query_as::<_, ScadaCommandLog>(sqlx::AssertSqlSafe(sql))
        .bind(device_id)
        .bind(screen_id)
        .bind(result)
        .bind(limit.unwrap_or(100).clamp(1, 500))
        .fetch_all(&pool)
        .await
        .map_err(|e| format!("查询控制审计日志失败: {}", e))
}