//! SCADA 组态模块基础数据服务（通道 / 设备 / 点位 / 边缘节点）。
//! 依据：docs/SCADA组态模块/EdgeCtrl对接/数据库表结构对齐与同步契约.md

use std::time::Duration;

use database::models::{ScadaChannel, ScadaDevice, ScadaEdge, ScadaPoint};
use edgectrl_client::EdgeCtrlClient;
use edgectrl_client::mapping::{
    convert_address, is_valid_access, is_valid_data_type, is_valid_protocol, quantity_for_data_type,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tracing::{error, info};
use utils::snowflake::next_id;

fn wr_pool() -> Result<sqlx::PgPool, String> {
    database::get_write_pool().map_err(|e| format!("获取数据库连接失败: {}", e))
}

fn rd_pool() -> Result<sqlx::PgPool, String> {
    database::get_read_pool().map_err(|e| format!("获取数据库连接失败: {}", e))
}

fn ensure_non_empty(value: &str, field: &str) -> Result<(), String> {
    if value.trim().is_empty() {
        return Err(format!("{} 不能为空", field));
    }
    Ok(())
}

/// 加密凭证输入：Some(非空) 加密；Some(空串) 表示清空；None 表示沿用旧值
fn resolve_secret(
    input: &Option<String>,
    existing: Option<String>,
    field: &str,
) -> Result<Option<String>, String> {
    match input {
        Some(raw) if !raw.trim().is_empty() => {
            let enc = utils::crypto::encrypt_api_key(raw)
                .map_err(|e| format!("{} 加密失败: {}", field, e))?;
            Ok(Some(enc))
        }
        Some(_) => Ok(None),
        None => Ok(existing),
    }
}

// ============================================================================
// 边缘节点（EdgeCtrl）
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScadaEdgeInput {
    pub edge_code: String,
    pub edge_name: String,
    pub base_url: String,
    /// 明文 token（仅创建/更新时提交；服务端加密存 edge_token_enc；None=沿用）
    #[serde(default)]
    pub edge_token: Option<String>,
    #[serde(default)]
    pub tls_verify: Option<i16>,
    #[serde(default)]
    pub enabled: Option<i16>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScadaEdgeTestResult {
    pub ok: bool,
    pub message: String,
    #[serde(default)]
    pub active_version: Option<i64>,
    #[serde(default)]
    pub runtime_status: Option<String>,
}

pub async fn list_edges() -> Result<Vec<ScadaEdge>, String> {
    let pool = rd_pool()?;
    let prefix = database::schema_prefix();
    let sql = format!(
        "SELECT * FROM {}scada_edge WHERE deleted = 0 ORDER BY created_at DESC",
        prefix
    );
    sqlx::query_as::<_, ScadaEdge>(sqlx::AssertSqlSafe(sql))
        .fetch_all(&pool)
        .await
        .map_err(|e| {
            error!("查询 SCADA 边缘节点失败: {}", e);
            format!("查询边缘节点失败: {}", e)
        })
}

pub async fn get_edge(id: i64) -> Result<ScadaEdge, String> {
    let pool = rd_pool()?;
    let prefix = database::schema_prefix();
    let sql = format!(
        "SELECT * FROM {}scada_edge WHERE id = $1 AND deleted = 0",
        prefix
    );
    sqlx::query_as::<_, ScadaEdge>(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .fetch_optional(&pool)
        .await
        .map_err(|e| format!("查询边缘节点失败: {}", e))?
        .ok_or_else(|| format!("边缘节点不存在: {}", id))
}

pub async fn create_edge(
    input: &ScadaEdgeInput,
    operator: Option<i64>,
) -> Result<ScadaEdge, String> {
    ensure_non_empty(&input.edge_code, "edge_code")?;
    ensure_non_empty(&input.edge_name, "edge_name")?;
    let base_url = input.base_url.trim();
    if !(base_url.starts_with("http://") || base_url.starts_with("https://")) {
        return Err("base_url 必须以 http:// 或 https:// 开头".to_string());
    }
    let token_enc = resolve_secret(&input.edge_token, None, "edge_token")?;
    let pool = wr_pool()?;
    let prefix = database::schema_prefix();
    let sql = format!(
        r#"INSERT INTO {}scada_edge
        (id, edge_code, edge_name, base_url, edge_token_enc, tls_verify, enabled,
         active_version, runtime_status, last_seq, created_by, updated_by)
        VALUES ($1,$2,$3,$4,$5,$6,$7,0,'unknown',0,$8,$8)
        RETURNING *"#,
        prefix
    );
    let edge = sqlx::query_as::<_, ScadaEdge>(sqlx::AssertSqlSafe(sql))
        .bind(next_id() as i64)
        .bind(input.edge_code.trim())
        .bind(input.edge_name.trim())
        .bind(base_url)
        .bind(token_enc)
        .bind(input.tls_verify.unwrap_or(1))
        .bind(input.enabled.unwrap_or(1))
        .bind(operator)
        .fetch_one(&pool)
        .await
        .map_err(|e| {
            error!("创建 SCADA 边缘节点失败: {}", e);
            format!("创建边缘节点失败: {}", e)
        })?;
    info!("创建 SCADA 边缘节点成功: id={}, code={}", edge.id, edge.edge_code);
    Ok(edge)
}

pub async fn update_edge(
    id: i64,
    input: &ScadaEdgeInput,
    operator: Option<i64>,
) -> Result<ScadaEdge, String> {
    ensure_non_empty(&input.edge_code, "edge_code")?;
    ensure_non_empty(&input.edge_name, "edge_name")?;
    let base_url = input.base_url.trim();
    if !(base_url.starts_with("http://") || base_url.starts_with("https://")) {
        return Err("base_url 必须以 http:// 或 https:// 开头".to_string());
    }
    let existing = get_edge(id).await?;
    let token_enc = resolve_secret(&input.edge_token, existing.edge_token_enc, "edge_token")?;
    let pool = wr_pool()?;
    let prefix = database::schema_prefix();
    let sql = format!(
        r#"UPDATE {}scada_edge SET
            edge_code = $2, edge_name = $3, base_url = $4, edge_token_enc = $5,
            tls_verify = $6, enabled = $7, updated_by = $8, updated_at = NOW()
        WHERE id = $1 AND deleted = 0
        RETURNING *"#,
        prefix
    );
    sqlx::query_as::<_, ScadaEdge>(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind(input.edge_code.trim())
        .bind(input.edge_name.trim())
        .bind(base_url)
        .bind(token_enc)
        .bind(input.tls_verify.unwrap_or(1))
        .bind(input.enabled.unwrap_or(1))
        .bind(operator)
        .fetch_optional(&pool)
        .await
        .map_err(|e| format!("更新边缘节点失败: {}", e))?
        .ok_or_else(|| format!("边缘节点不存在: {}", id))
}

pub async fn delete_edge(id: i64, operator: Option<i64>) -> Result<(), String> {
    let _ = get_edge(id).await?;
    let pool = wr_pool()?;
    let prefix = database::schema_prefix();
    let device_count: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT COUNT(*) FROM {}scada_device WHERE edge_id = $1 AND deleted = 0",
        prefix
    )))
    .bind(id)
    .fetch_one(&pool)
    .await
    .map_err(|e| format!("检查边缘节点关联设备失败: {}", e))?;
    if device_count > 0 {
        return Err("请先删除该边缘节点下的设备/点位".to_string());
    }
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "UPDATE {}scada_edge SET deleted = 1, updated_by = $2, updated_at = NOW() WHERE id = $1",
        prefix
    )))
    .bind(id)
    .bind(operator)
    .execute(&pool)
    .await
    .map_err(|e| format!("删除边缘节点失败: {}", e))?;
    Ok(())
}

pub async fn test_edge(id: i64) -> Result<ScadaEdgeTestResult, String> {
    let edge = get_edge(id).await?;
    let token = match edge.edge_token_enc.as_deref() {
        Some(enc) => utils::crypto::decrypt_api_key(enc)
            .map_err(|e| format!("解密 Edge token 失败: {}", e))?,
        None => String::new(),
    };
    let client = match EdgeCtrlClient::new(edge.base_url.clone(), token, Duration::from_secs(5)) {
        Ok(c) => c,
        Err(e) => {
            return Ok(ScadaEdgeTestResult {
                ok: false,
                message: format!("构造客户端失败: {}", e),
                active_version: None,
                runtime_status: None,
            });
        }
    };
    match client.runtime_status().await {
        Ok(status) => Ok(ScadaEdgeTestResult {
            ok: true,
            message: "EdgeCtrl 连接正常".to_string(),
            active_version: Some(status.active_version),
            runtime_status: status.runtime_status,
        }),
        Err(e) => Ok(ScadaEdgeTestResult {
            ok: false,
            message: format!("EdgeCtrl 连接失败: {}", e),
            active_version: None,
            runtime_status: None,
        }),
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScadaChannelInput {
    pub channel_code: String,
    pub channel_name: String,
    #[serde(deserialize_with = "database::models::i64_from_string")]
    pub edge_id: i64,
    pub bus_type: String,
    pub hardware_path: String,
    #[serde(default)]
    pub baudrate: Option<i32>,
    #[serde(default)]
    pub data_bits: Option<i16>,
    #[serde(default)]
    pub parity: Option<String>,
    #[serde(default)]
    pub stop_bits: Option<i16>,
    #[serde(default)]
    pub cycle_us: Option<i32>,
    #[serde(default)]
    pub terminal_resistor: Option<i16>,
    #[serde(default)]
    pub protocol_config: Option<Value>,
    #[serde(default)]
    pub auth_type: Option<String>,
    #[serde(default)]
    pub auth_config: Option<String>,
    #[serde(default)]
    pub credential_hint: Option<String>,
    #[serde(default)]
    pub enabled: Option<i16>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScadaDeviceInput {
    pub device_code: String,
    pub device_name: String,
    pub device_type: String,
    #[serde(deserialize_with = "database::models::i64_from_string")]
    pub edge_id: i64,
    #[serde(deserialize_with = "database::models::i64_from_string")]
    pub channel_id: i64,
    #[serde(default)]
    pub protocol_config: Option<Value>,
    #[serde(default)]
    pub poll_interval_ms: Option<i32>,
    #[serde(default)]
    pub timeout_ms: Option<i32>,
    #[serde(default)]
    pub retry_count: Option<i16>,
    #[serde(default)]
    pub write_enabled: Option<i16>,
    #[serde(default)]
    pub enabled: Option<i16>,
    #[serde(default, deserialize_with = "opt_i64_from_str")]
    pub asset_id: Option<i64>,
}

fn opt_i64_from_str<'de, D>(deserializer: D) -> Result<Option<i64>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let raw: Option<Value> = Option::deserialize(deserializer)?;
    match raw {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if s.trim().is_empty() => Ok(None),
        Some(Value::String(s)) => s.parse::<i64>().map(Some).map_err(serde::de::Error::custom),
        Some(Value::Number(n)) => n
            .as_i64()
            .map(Some)
            .ok_or_else(|| serde::de::Error::custom("asset_id 非法")),
        _ => Err(serde::de::Error::custom("asset_id 应为字符串或数字")),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScadaPointInput {
    #[serde(deserialize_with = "database::models::i64_from_string")]
    pub device_id: i64,
    pub point_key: String,
    pub point_name: String,
    pub address: String,
    #[serde(default)]
    pub address_meta: Option<Value>,
    pub data_type: String,
    #[serde(default)]
    pub quantity: Option<i16>,
    #[serde(default)]
    pub access: Option<String>,
    #[serde(default)]
    pub scale: Option<rust_decimal::Decimal>,
    #[serde(default)]
    pub offset: Option<rust_decimal::Decimal>,
    #[serde(default)]
    pub min_value: Option<rust_decimal::Decimal>,
    #[serde(default)]
    pub max_value: Option<rust_decimal::Decimal>,
    #[serde(default)]
    pub deadband: Option<rust_decimal::Decimal>,
    #[serde(default)]
    pub unit: Option<String>,
    #[serde(default)]
    pub precision: Option<i16>,
    #[serde(default)]
    pub poll_interval_ms: Option<i32>,
    #[serde(default)]
    pub enabled: Option<i16>,
    #[serde(default)]
    pub description: Option<String>,
}
async fn ensure_edge_exists(pool: &sqlx::PgPool, prefix: &str, edge_id: i64) -> Result<(), String> {
    if edge_id == 0 {
        return Ok(());
    }
    let sql = format!(
        "SELECT COUNT(*) FROM {}scada_edge WHERE id = $1 AND deleted = 0",
        prefix
    );
    let count: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .bind(edge_id)
        .fetch_one(pool)
        .await
        .map_err(|e| format!("校验边缘节点失败: {}", e))?;
    if count == 0 {
        return Err(format!("边缘节点不存在: {}", edge_id));
    }
    Ok(())
}

pub async fn list_channels(edge_id: Option<i64>) -> Result<Vec<ScadaChannel>, String> {
    let pool = rd_pool()?;
    let prefix = database::schema_prefix();
    let sql = format!(
        "SELECT * FROM {}scada_channel WHERE deleted = 0 AND ($1::BIGINT IS NULL OR edge_id = $1) ORDER BY created_at DESC",
        prefix
    );
    sqlx::query_as::<_, ScadaChannel>(sqlx::AssertSqlSafe(sql))
        .bind(edge_id)
        .fetch_all(&pool)
        .await
        .map_err(|e| {
            error!("查询 SCADA 通道失败: {}", e);
            format!("查询通道失败: {}", e)
        })
}

pub async fn get_channel(id: i64) -> Result<ScadaChannel, String> {
    let pool = rd_pool()?;
    let prefix = database::schema_prefix();
    let sql = format!(
        "SELECT * FROM {}scada_channel WHERE id = $1 AND deleted = 0",
        prefix
    );
    sqlx::query_as::<_, ScadaChannel>(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .fetch_optional(&pool)
        .await
        .map_err(|e| format!("查询通道失败: {}", e))?
        .ok_or_else(|| format!("通道不存在: {}", id))
}

pub async fn create_channel(
    input: &ScadaChannelInput,
    operator: Option<i64>,
) -> Result<ScadaChannel, String> {
    ensure_non_empty(&input.channel_code, "channel_code")?;
    ensure_non_empty(&input.channel_name, "channel_name")?;
    ensure_non_empty(&input.hardware_path, "hardware_path")?;
    if !is_valid_protocol(&input.bus_type) {
        return Err(format!("不支持的协议类型: {}", input.bus_type));
    }
    let pool = wr_pool()?;
    ensure_edge_exists(&pool, &database::schema_prefix(), input.edge_id).await?;
    let auth_enc = resolve_secret(&input.auth_config, None, "auth_config")?;
    let prefix = database::schema_prefix();
    let sql = format!(
        r#"INSERT INTO {}scada_channel
        (id, channel_code, channel_name, edge_id, bus_type, hardware_path, baudrate, data_bits,
         parity, stop_bits, cycle_us, terminal_resistor, protocol_config, auth_type,
         auth_config_enc, credential_hint, enabled, revision, deleted, created_by, updated_by)
        VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,1,0,$18,$18)
        RETURNING *"#,
        prefix
    );
    sqlx::query_as::<_, ScadaChannel>(sqlx::AssertSqlSafe(sql))
        .bind(next_id() as i64)
        .bind(input.channel_code.trim())
        .bind(input.channel_name.trim())
        .bind(input.edge_id)
        .bind(&input.bus_type)
        .bind(input.hardware_path.trim())
        .bind(input.baudrate.unwrap_or(0))
        .bind(input.data_bits)
        .bind(&input.parity)
        .bind(input.stop_bits)
        .bind(input.cycle_us.unwrap_or(0))
        .bind(input.terminal_resistor.unwrap_or(0))
        .bind(input.protocol_config.clone())
        .bind(input.auth_type.clone().unwrap_or_else(|| "none".to_string()))
        .bind(auth_enc)
        .bind(&input.credential_hint)
        .bind(input.enabled.unwrap_or(1))
        .bind(operator)
        .fetch_one(&pool)
        .await
        .map_err(|e| {
            error!("创建 SCADA 通道失败: {}", e);
            format!("创建通道失败: {}", e)
        })
}
pub async fn update_channel(
    id: i64,
    input: &ScadaChannelInput,
    operator: Option<i64>,
) -> Result<ScadaChannel, String> {
    ensure_non_empty(&input.channel_code, "channel_code")?;
    ensure_non_empty(&input.channel_name, "channel_name")?;
    ensure_non_empty(&input.hardware_path, "hardware_path")?;
    if !is_valid_protocol(&input.bus_type) {
        return Err(format!("不支持的协议类型: {}", input.bus_type));
    }
    let existing = get_channel(id).await?;
    let pool = wr_pool()?;
    ensure_edge_exists(&pool, &database::schema_prefix(), input.edge_id).await?;
    let auth_enc = resolve_secret(&input.auth_config, existing.auth_config_enc, "auth_config")?;
    let prefix = database::schema_prefix();
    let sql = format!(
        r#"UPDATE {}scada_channel SET
            channel_code = $2, channel_name = $3, edge_id = $4, bus_type = $5, hardware_path = $6,
            baudrate = $7, data_bits = $8, parity = $9, stop_bits = $10, cycle_us = $11,
            terminal_resistor = $12, protocol_config = $13, auth_type = $14, auth_config_enc = $15,
            credential_hint = $16, enabled = $17, revision = revision + 1,
            updated_by = $18, updated_at = NOW()
        WHERE id = $1 AND deleted = 0
        RETURNING *"#,
        prefix
    );
    sqlx::query_as::<_, ScadaChannel>(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind(input.channel_code.trim())
        .bind(input.channel_name.trim())
        .bind(input.edge_id)
        .bind(&input.bus_type)
        .bind(input.hardware_path.trim())
        .bind(input.baudrate.unwrap_or(0))
        .bind(input.data_bits)
        .bind(&input.parity)
        .bind(input.stop_bits)
        .bind(input.cycle_us.unwrap_or(0))
        .bind(input.terminal_resistor.unwrap_or(0))
        .bind(input.protocol_config.clone())
        .bind(input.auth_type.clone().unwrap_or_else(|| "none".to_string()))
        .bind(auth_enc)
        .bind(&input.credential_hint)
        .bind(input.enabled.unwrap_or(1))
        .bind(operator)
        .fetch_optional(&pool)
        .await
        .map_err(|e| format!("更新通道失败: {}", e))?
        .ok_or_else(|| format!("通道不存在: {}", id))
}

pub async fn delete_channel(id: i64, operator: Option<i64>) -> Result<(), String> {
    let _ = get_channel(id).await?;
    let pool = wr_pool()?;
    let prefix = database::schema_prefix();
    let device_count: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT COUNT(*) FROM {}scada_device WHERE channel_id = $1 AND deleted = 0",
        prefix
    )))
    .bind(id)
    .fetch_one(&pool)
    .await
    .map_err(|e| format!("检查通道关联设备失败: {}", e))?;
    if device_count > 0 {
        return Err("请先删除该通道下的设备/点位".to_string());
    }
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "UPDATE {}scada_channel SET deleted = 1, deleted_at = NOW(), revision = revision + 1, updated_by = $2, updated_at = NOW() WHERE id = $1",
        prefix
    )))
    .bind(id)
    .bind(operator)
    .execute(&pool)
    .await
    .map_err(|e| format!("删除通道失败: {}", e))?;
    Ok(())
}
async fn channel_edge_id(pool: &sqlx::PgPool, prefix: &str, channel_id: i64) -> Result<i64, String> {
    let sql = format!(
        "SELECT edge_id FROM {}scada_channel WHERE id = $1 AND deleted = 0",
        prefix
    );
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .bind(channel_id)
        .fetch_optional(pool)
        .await
        .map_err(|e| format!("查询通道失败: {}", e))?
        .ok_or_else(|| format!("通道不存在: {}", channel_id))
}

pub async fn list_devices(
    channel_id: Option<i64>,
    edge_id: Option<i64>,
) -> Result<Vec<ScadaDevice>, String> {
    let pool = rd_pool()?;
    let prefix = database::schema_prefix();
    let sql = format!(
        "SELECT * FROM {}scada_device WHERE deleted = 0\n         AND ($1::BIGINT IS NULL OR channel_id = $1)\n         AND ($2::BIGINT IS NULL OR edge_id = $2)\n         ORDER BY created_at DESC",
        prefix
    );
    sqlx::query_as::<_, ScadaDevice>(sqlx::AssertSqlSafe(sql))
        .bind(channel_id)
        .bind(edge_id)
        .fetch_all(&pool)
        .await
        .map_err(|e| format!("查询设备失败: {}", e))
}

pub async fn get_device(id: i64) -> Result<ScadaDevice, String> {
    let pool = rd_pool()?;
    let prefix = database::schema_prefix();
    let sql = format!(
        "SELECT * FROM {}scada_device WHERE id = $1 AND deleted = 0",
        prefix
    );
    sqlx::query_as::<_, ScadaDevice>(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .fetch_optional(&pool)
        .await
        .map_err(|e| format!("查询设备失败: {}", e))?
        .ok_or_else(|| format!("设备不存在: {}", id))
}

pub async fn create_device(
    input: &ScadaDeviceInput,
    operator: Option<i64>,
) -> Result<ScadaDevice, String> {
    ensure_non_empty(&input.device_code, "device_code")?;
    ensure_non_empty(&input.device_name, "device_name")?;
    ensure_non_empty(&input.device_type, "device_type")?;
    let pool = wr_pool()?;
    let prefix = database::schema_prefix();
    ensure_edge_exists(&pool, &prefix, input.edge_id).await?;
    let ch_edge = channel_edge_id(&pool, &prefix, input.channel_id).await?;
    if ch_edge != input.edge_id {
        return Err("设备 edge_id 必须与所属通道的 edge_id 一致".to_string());
    }
    let sql = format!(
        r#"INSERT INTO {}scada_device
        (id, device_code, device_name, device_type, edge_id, channel_id, protocol_config,
         poll_interval_ms, timeout_ms, retry_count, write_enabled, enabled, status,
         revision, deleted, created_by, updated_by)
        VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,'unknown',1,0,$13,$13)
        RETURNING *"#,
        prefix
    );
    sqlx::query_as::<_, ScadaDevice>(sqlx::AssertSqlSafe(sql))
        .bind(next_id() as i64)
        .bind(input.device_code.trim())
        .bind(input.device_name.trim())
        .bind(input.device_type.trim())
        .bind(input.edge_id)
        .bind(input.channel_id)
        .bind(input.protocol_config.clone())
        .bind(input.poll_interval_ms.unwrap_or(1000))
        .bind(input.timeout_ms.unwrap_or(1000))
        .bind(input.retry_count.unwrap_or(1))
        .bind(input.write_enabled.unwrap_or(0))
        .bind(input.enabled.unwrap_or(1))
        .bind(operator)
        .fetch_one(&pool)
        .await
        .map_err(|e| format!("创建设备失败: {}", e))
}

pub async fn update_device(
    id: i64,
    input: &ScadaDeviceInput,
    operator: Option<i64>,
) -> Result<ScadaDevice, String> {
    ensure_non_empty(&input.device_code, "device_code")?;
    ensure_non_empty(&input.device_name, "device_name")?;
    ensure_non_empty(&input.device_type, "device_type")?;
    let _existing = get_device(id).await?;
    let pool = wr_pool()?;
    let prefix = database::schema_prefix();
    ensure_edge_exists(&pool, &prefix, input.edge_id).await?;
    let ch_edge = channel_edge_id(&pool, &prefix, input.channel_id).await?;
    if ch_edge != input.edge_id {
        return Err("设备 edge_id 必须与所属通道的 edge_id 一致".to_string());
    }
    let sql = format!(
        r#"UPDATE {}scada_device SET
            device_code = $2, device_name = $3, device_type = $4, edge_id = $5, channel_id = $6,
            protocol_config = $7, poll_interval_ms = $8, timeout_ms = $9, retry_count = $10,
            write_enabled = $11, enabled = $12, asset_id = $13, revision = revision + 1,
            updated_by = $14, updated_at = NOW()
        WHERE id = $1 AND deleted = 0
        RETURNING *"#,
        prefix
    );
    sqlx::query_as::<_, ScadaDevice>(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind(input.device_code.trim())
        .bind(input.device_name.trim())
        .bind(input.device_type.trim())
        .bind(input.edge_id)
        .bind(input.channel_id)
        .bind(input.protocol_config.clone())
        .bind(input.poll_interval_ms.unwrap_or(1000))
        .bind(input.timeout_ms.unwrap_or(1000))
        .bind(input.retry_count.unwrap_or(1))
        .bind(input.write_enabled.unwrap_or(0))
        .bind(input.enabled.unwrap_or(1))
        .bind(input.asset_id)
        .bind(operator)
        .fetch_optional(&pool)
        .await
        .map_err(|e| format!("更新设备失败: {}", e))?
        .ok_or_else(|| format!("设备不存在: {}", id))
}

pub async fn delete_device(id: i64, operator: Option<i64>) -> Result<(), String> {
    let _ = get_device(id).await?;
    let pool = wr_pool()?;
    let prefix = database::schema_prefix();
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "UPDATE {}scada_device SET deleted = 1, deleted_at = NOW(), revision = revision + 1, updated_by = $2, updated_at = NOW() WHERE id = $1",
        prefix
    )))
    .bind(id)
    .bind(operator)
    .execute(&pool)
    .await
    .map_err(|e| format!("删除设备失败: {}", e))?;
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "UPDATE {}scada_point SET deleted = 1, deleted_at = NOW(), revision = revision + 1, updated_by = $2, updated_at = NOW() WHERE device_id = $1 AND deleted = 0",
        prefix
    )))
    .bind(id)
    .bind(operator)
    .execute(&pool)
    .await
    .map_err(|e| format!("级联删除点位失败: {}", e))?;
    Ok(())
}
async fn device_channel_bus_type(
    pool: &sqlx::PgPool,
    prefix: &str,
    device_id: i64,
) -> Result<String, String> {
    let sql = format!(
        "SELECT c.bus_type FROM {}scada_device d JOIN {}scada_channel c ON c.id = d.channel_id\n         WHERE d.id = $1 AND d.deleted = 0 AND c.deleted = 0",
        prefix, prefix
    );
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .bind(device_id)
        .fetch_optional(pool)
        .await
        .map_err(|e| format!("查询设备通道协议失败: {}", e))?
        .ok_or_else(|| format!("设备不存在或通道不可用: {}", device_id))
}

pub async fn list_points(device_id: i64) -> Result<Vec<ScadaPoint>, String> {
    let pool = rd_pool()?;
    let prefix = database::schema_prefix();
    let sql = format!(
        "SELECT * FROM {}scada_point WHERE device_id = $1 AND deleted = 0 ORDER BY point_key ASC",
        prefix
    );
    sqlx::query_as::<_, ScadaPoint>(sqlx::AssertSqlSafe(sql))
        .bind(device_id)
        .fetch_all(&pool)
        .await
        .map_err(|e| format!("查询点位失败: {}", e))
}

pub async fn get_point(id: i64) -> Result<ScadaPoint, String> {
    let pool = rd_pool()?;
    let prefix = database::schema_prefix();
    let sql = format!(
        "SELECT * FROM {}scada_point WHERE id = $1 AND deleted = 0",
        prefix
    );
    sqlx::query_as::<_, ScadaPoint>(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .fetch_optional(&pool)
        .await
        .map_err(|e| format!("查询点位失败: {}", e))?
        .ok_or_else(|| format!("点位不存在: {}", id))
}

fn validate_point_input(input: &ScadaPointInput, bus_type: &str) -> Result<(String, i16), String> {
    ensure_non_empty(&input.point_key, "point_key")?;
    ensure_non_empty(&input.point_name, "point_name")?;
    ensure_non_empty(&input.address, "address")?;
    if !is_valid_data_type(&input.data_type) {
        return Err(format!("不支持的数据类型: {}", input.data_type));
    }
    let access = input.access.clone().unwrap_or_else(|| "r".to_string());
    if !is_valid_access(&access) {
        return Err(format!("不支持的 access: {}", access));
    }
    convert_address(bus_type, &input.address)?;
    let quantity = match input.quantity {
        Some(q) if q > 0 => q,
        Some(_) => return Err("quantity 必须大于 0".to_string()),
        None => quantity_for_data_type(&input.data_type, None, None)?,
    };
    Ok((access, quantity))
}

pub async fn create_point(
    input: &ScadaPointInput,
    operator: Option<i64>,
) -> Result<ScadaPoint, String> {
    let pool = wr_pool()?;
    let prefix = database::schema_prefix();
    let bus_type = device_channel_bus_type(&pool, &prefix, input.device_id).await?;
    let (access, quantity) = validate_point_input(input, &bus_type)?;
    let sql = format!(
        r#"INSERT INTO {}scada_point
        (id, device_id, point_key, point_name, address, address_meta, data_type, quantity, access,
         scale, "offset", min_value, max_value, deadband, unit, precision, poll_interval_ms,
         enabled, description, revision, deleted, created_by, updated_by)
        VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19,1,0,$20,$20)
        RETURNING *"#,
        prefix
    );
    sqlx::query_as::<_, ScadaPoint>(sqlx::AssertSqlSafe(sql))
        .bind(next_id() as i64)
        .bind(input.device_id)
        .bind(input.point_key.trim())
        .bind(input.point_name.trim())
        .bind(input.address.trim())
        .bind(input.address_meta.clone())
        .bind(&input.data_type)
        .bind(quantity)
        .bind(&access)
        .bind(input.scale.unwrap_or_else(|| rust_decimal::Decimal::new(1, 0)))
        .bind(input.offset.unwrap_or_else(|| rust_decimal::Decimal::new(0, 0)))
        .bind(input.min_value)
        .bind(input.max_value)
        .bind(input.deadband.unwrap_or_else(|| rust_decimal::Decimal::new(0, 0)))
        .bind(&input.unit)
        .bind(input.precision.unwrap_or(2))
        .bind(input.poll_interval_ms)
        .bind(input.enabled.unwrap_or(1))
        .bind(&input.description)
        .bind(operator)
        .fetch_one(&pool)
        .await
        .map_err(|e| format!("创建点位失败: {}", e))
}
pub async fn update_point(
    id: i64,
    input: &ScadaPointInput,
    operator: Option<i64>,
) -> Result<ScadaPoint, String> {
    let _existing = get_point(id).await?;
    let pool = wr_pool()?;
    let prefix = database::schema_prefix();
    let bus_type = device_channel_bus_type(&pool, &prefix, input.device_id).await?;
    let (access, quantity) = validate_point_input(input, &bus_type)?;
    let sql = format!(
        r#"UPDATE {}scada_point SET
            device_id = $2, point_key = $3, point_name = $4, address = $5, address_meta = $6,
            data_type = $7, quantity = $8, access = $9, scale = $10, "offset" = $11,
            min_value = $12, max_value = $13, deadband = $14, unit = $15, precision = $16,
            poll_interval_ms = $17, enabled = $18, description = $19, revision = revision + 1,
            updated_by = $20, updated_at = NOW()
        WHERE id = $1 AND deleted = 0
        RETURNING *"#,
        prefix
    );
    sqlx::query_as::<_, ScadaPoint>(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind(input.device_id)
        .bind(input.point_key.trim())
        .bind(input.point_name.trim())
        .bind(input.address.trim())
        .bind(input.address_meta.clone())
        .bind(&input.data_type)
        .bind(quantity)
        .bind(&access)
        .bind(input.scale.unwrap_or_else(|| rust_decimal::Decimal::new(1, 0)))
        .bind(input.offset.unwrap_or_else(|| rust_decimal::Decimal::new(0, 0)))
        .bind(input.min_value)
        .bind(input.max_value)
        .bind(input.deadband.unwrap_or_else(|| rust_decimal::Decimal::new(0, 0)))
        .bind(&input.unit)
        .bind(input.precision.unwrap_or(2))
        .bind(input.poll_interval_ms)
        .bind(input.enabled.unwrap_or(1))
        .bind(&input.description)
        .bind(operator)
        .fetch_optional(&pool)
        .await
        .map_err(|e| format!("更新点位失败: {}", e))?
        .ok_or_else(|| format!("点位不存在: {}", id))
}

pub async fn delete_point(id: i64, operator: Option<i64>) -> Result<(), String> {
    let _ = get_point(id).await?;
    let pool = wr_pool()?;
    let prefix = database::schema_prefix();
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "UPDATE {}scada_point SET deleted = 1, deleted_at = NOW(), revision = revision + 1, updated_by = $2, updated_at = NOW() WHERE id = $1",
        prefix
    )))
    .bind(id)
    .bind(operator)
    .execute(&pool)
    .await
    .map_err(|e| format!("删除点位失败: {}", e))?;
    Ok(())
}