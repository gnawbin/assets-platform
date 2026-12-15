//! SCADA ↔ EdgeCtrl 配置同步：生成快照、调用 config/apply、写同步日志。
//! 依据：docs/SCADA组态模块/EdgeCtrl对接/数据库表结构对齐与同步契约.md §6

use std::collections::HashMap;
use std::time::Duration;

use database::models::{
    ScadaChannel, ScadaDevice, ScadaOrchestration, ScadaOrchestrationVersion, ScadaPoint,
};
use edgectrl_client::mapping::convert_address;
use edgectrl_client::EdgeCtrlClient;
use edgectrl_client::types::ConfigApplyRequest;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tracing::{error, info};
use utils::snowflake::next_id;

use crate::scada_service;

fn wr_pool() -> Result<sqlx::PgPool, String> {
    database::get_write_pool().map_err(|e| format!("获取数据库连接失败: {}", e))
}
fn rd_pool() -> Result<sqlx::PgPool, String> {
    database::get_read_pool().map_err(|e| format!("获取数据库连接失败: {}", e))
}

fn sha256_hex(text: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(text.as_bytes());
    let out = hasher.finalize();
    format!("sha256:{}", out.iter().map(|b| format!("{:02x}", b)).collect::<String>())
}

/// serde_json 默认 Map 为有序（BTreeMap）时递归序列化即稳定；显式递归保证对象键排序。
fn canonical_json(value: &Value) -> String {
    fn sort(value: &Value) -> Value {
        match value {
            Value::Object(map) => {
                let mut keys: Vec<&String> = map.keys().collect();
                keys.sort();
                let mut out = serde_json::Map::new();
                for k in keys {
                    if let Some(v) = map.get(k) {
                        out.insert(k.clone(), sort(v));
                    }
                }
                Value::Object(out)
            }
            Value::Array(items) => Value::Array(items.iter().map(sort).collect()),
            other => other.clone(),
        }
    }
    serde_json::to_string(&sort(value)).unwrap_or_else(|_| "{}".to_string())
}

fn dec_to_f64(value: Option<rust_decimal::Decimal>, default: f64) -> f64 {
    value
        .and_then(|d| d.to_string().parse::<f64>().ok())
        .unwrap_or(default)
}

fn definition_has_write_step(definition: &Value) -> bool {
    let check_array = |arr: Option<&Vec<Value>>| -> bool {
        arr.map(|items| {
            items.iter().any(|item| {
                item.get("type").and_then(|v| v.as_str()) == Some("write_point")
            })
        })
        .unwrap_or(false)
    };
    if check_array(definition.get("steps").and_then(|v| v.as_array())) {
        return true;
    }
    check_array(definition.get("nodes").and_then(|v| v.as_array()))
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Snapshot {
    pub channels: Vec<Value>,
    pub devices: Vec<Value>,
    pub points: Vec<Value>,
    pub orchestrations: Vec<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SectionChecksums {
    pub channels: String,
    pub devices: String,
    pub points: String,
    pub orchestrations: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EdgeSyncResult {
    pub edge_id: String,
    pub request_id: String,
    pub base_version: i64,
    #[serde(default)]
    pub applied_version: Option<i64>,
    pub checksum: String,
    #[serde(default)]
    pub runtime_status: Option<String>,
    #[serde(default)]
    pub warnings: Vec<String>,
}
/// 生成某 Edge 的全量规范化快照 + 分段/整体 checksum。
pub async fn build_snapshot(
    edge_id: i64,
) -> Result<(Value, SectionChecksums, String), String> {
    let pool = rd_pool()?;
    let prefix = database::schema_prefix();

    let chs: Vec<ScadaChannel> = sqlx::query_as::<_, ScadaChannel>(sqlx::AssertSqlSafe(format!(
        "SELECT * FROM {}scada_channel WHERE edge_id = $1 AND deleted = 0 AND enabled = 1 ORDER BY id",
        prefix
    )))
    .bind(edge_id)
    .fetch_all(&pool)
    .await
    .map_err(|e| format!("查询通道快照失败: {}", e))?;

    let mut channel_map: HashMap<i64, ScadaChannel> = HashMap::new();
    let mut channels: Vec<Value> = Vec::new();
    for c in chs {
        let auth = match c.auth_config_enc.as_deref() {
            Some(enc) if !enc.is_empty() => Some(
                utils::crypto::decrypt_api_key(enc)
                    .map_err(|e| format!("解密通道认证凭据失败（channel_id={}）: {}", c.id, e))?,
            ),
            _ => None,
        };
        channels.push(json!({
            "external_id": c.id.to_string(),
            "name": c.channel_name,
            "bus_type": c.bus_type,
            "hardware_path": c.hardware_path,
            "baudrate": c.baudrate.unwrap_or(0),
            "data_bits": c.data_bits,
            "parity": c.parity,
            "stop_bits": c.stop_bits,
            "cycle_us": c.cycle_us.unwrap_or(0),
            "terminal_resistor": c.terminal_resistor.unwrap_or(0) != 0,
            "enable": true,
            "auth_type": c.auth_type.clone().unwrap_or_else(|| "none".to_string()),
            "auth": auth,
        }));
        channel_map.insert(c.id, c);
    }

    let devs: Vec<ScadaDevice> = sqlx::query_as::<_, ScadaDevice>(sqlx::AssertSqlSafe(format!(
        "SELECT * FROM {}scada_device WHERE edge_id = $1 AND deleted = 0 AND enabled = 1 ORDER BY id",
        prefix
    )))
    .bind(edge_id)
    .fetch_all(&pool)
    .await
    .map_err(|e| format!("查询设备快照失败: {}", e))?;

    let mut device_map: HashMap<i64, ScadaDevice> = HashMap::new();
    let mut devices: Vec<Value> = Vec::new();
    for d in devs {
        let ch = channel_map
            .get(&d.channel_id)
            .ok_or_else(|| format!("设备 {} 引用的通道 {} 不在快照内", d.id, d.channel_id))?;
        let mut config = match d.protocol_config.clone() {
            Some(Value::Object(m)) => m,
            _ => serde_json::Map::new(),
        };
        config.insert("device_code".to_string(), json!(d.device_code));
        config.insert("timeout_ms".to_string(), json!(d.timeout_ms.unwrap_or(1000)));
        config.insert("retry_count".to_string(), json!(d.retry_count.unwrap_or(1)));
        config.insert("poll_interval_ms".to_string(), json!(d.poll_interval_ms.unwrap_or(1000)));
        config.insert("write_enabled".to_string(), json!(d.write_enabled.unwrap_or(0) != 0));
        if let Some(ch_name) = Some(ch.channel_name.clone()) {
            config.insert("channel_name".to_string(), json!(ch_name));
        }
        devices.push(json!({
            "external_id": d.id.to_string(),
            "channel_external_id": d.channel_id.to_string(),
            "name": d.device_name,
            "type": ch.bus_type,
            "enabled": true,
            "config": Value::Object(config),
        }));
        device_map.insert(d.id, d);
    }
    let pts: Vec<ScadaPoint> = sqlx::query_as::<_, ScadaPoint>(sqlx::AssertSqlSafe(format!(
        "SELECT p.* FROM {}scada_point p JOIN {}scada_device d ON d.id = p.device_id WHERE d.edge_id = $1 AND d.deleted = 0 AND d.enabled = 1 AND p.deleted = 0 AND p.enabled = 1 ORDER BY p.id",
        prefix, prefix
    )))
    .bind(edge_id)
    .fetch_all(&pool)
    .await
    .map_err(|e| format!("查询点位快照失败: {}", e))?;

    let mut points: Vec<Value> = Vec::new();
    for p in pts {
        let dev = device_map
            .get(&p.device_id)
            .ok_or_else(|| format!("点位 {} 引用的设备 {} 不在快照内", p.id, p.device_id))?;
        let ch = channel_map
            .get(&dev.channel_id)
            .ok_or_else(|| format!("设备 {} 引用的通道 {} 不在快照内", dev.id, dev.channel_id))?;
        let edge_address = convert_address(&ch.bus_type, &p.address)?;
        let period_ms = p.poll_interval_ms.unwrap_or(dev.poll_interval_ms.unwrap_or(1000));
        points.push(json!({
            "external_id": p.id.to_string(),
            "device_external_id": p.device_id.to_string(),
            "name": p.point_name,
            "point_key": p.point_key,
            "address": edge_address,
            "address_meta": p.address_meta,
            "data_type": p.data_type,
            "quantity": p.quantity.unwrap_or(1),
            "access": p.access.clone().unwrap_or_else(|| "r".to_string()),
            "scale": dec_to_f64(p.scale, 1.0),
            "offset": dec_to_f64(p.offset, 0.0),
            "min_value": p.min_value.and_then(|d| d.to_string().parse::<f64>().ok()),
            "max_value": p.max_value.and_then(|d| d.to_string().parse::<f64>().ok()),
            "deadband": dec_to_f64(p.deadband, 0.0),
            "period_ms": period_ms,
            "enabled": true,
            "note": p.description.clone().unwrap_or_default(),
        }));
    }

    let orch_rows: Vec<ScadaOrchestration> = sqlx::query_as::<_, ScadaOrchestration>(
        sqlx::AssertSqlSafe(format!(
            "SELECT * FROM {}scada_orchestration WHERE edge_id = $1 AND deleted = 0 AND enabled = 1 AND status = 'published' ORDER BY id",
            prefix
        )),
    )
    .bind(edge_id)
    .fetch_all(&pool)
    .await
    .map_err(|e| format!("查询编排定义快照失败: {}", e))?;

    let mut orchestrations: Vec<Value> = Vec::new();
    for o in orch_rows {
        let Some(version_no) = o.published_version else { continue };
        let ver: Option<ScadaOrchestrationVersion> = sqlx::query_as::<_, ScadaOrchestrationVersion>(
            sqlx::AssertSqlSafe(format!(
                "SELECT * FROM {}scada_orchestration_version WHERE orchestration_id = $1 AND version_no = $2",
                prefix
            )),
        )
        .bind(o.id)
        .bind(version_no)
        .fetch_optional(&pool)
        .await
        .map_err(|e| format!("查询编排版本失败（id={}）: {}", o.id, e))?;
        let Some(v) = ver else {
            return Err(format!("编排 {} 的发布版本 {} 不存在", o.id, version_no));
        };
        let allow_write = definition_has_write_step(&v.definition_json);
        orchestrations.push(json!({
            "external_id": o.id.to_string(),
            "code": o.orch_code,
            "name": o.orch_name,
            "version_no": v.version_no,
            "definition_hash": v.definition_hash,
            "enabled": true,
            "allow_write": allow_write,
            "definition": v.definition_json,
        }));
    }

    let channels_val = Value::Array(channels);
    let devices_val = Value::Array(devices);
    let points_val = Value::Array(points);
    let orchs_val = Value::Array(orchestrations);
    let section_checksums = SectionChecksums {
        channels: sha256_hex(&canonical_json(&channels_val)),
        devices: sha256_hex(&canonical_json(&devices_val)),
        points: sha256_hex(&canonical_json(&points_val)),
        orchestrations: sha256_hex(&canonical_json(&orchs_val)),
    };
    let config = json!({
        "channels": channels_val,
        "devices": devices_val,
        "points": points_val,
        "orchestrations": orchs_val,
    });
    let checksum = sha256_hex(&canonical_json(&config));
    Ok((config, section_checksums, checksum))
}
/// 执行一次配置同步：生成快照 → 读取 Edge 运行态 → config/apply → 写日志/回写 Edge 状态。
pub async fn sync_edge(edge_id: i64, operator: Option<i64>) -> Result<EdgeSyncResult, String> {
    let edge = scada_service::get_edge(edge_id).await?;
    let token = match edge.edge_token_enc.as_deref() {
        Some(enc) if !enc.is_empty() => utils::crypto::decrypt_api_key(enc)
            .map_err(|e| format!("解密 Edge token 失败: {}", e))?,
        _ => String::new(),
    };
    let client = EdgeCtrlClient::new(edge.base_url.clone(), token, Duration::from_secs(30))
        .map_err(|e| format!("构造 EdgeCtrl 客户端失败: {}", e))?;
    let runtime = client.runtime_status().await
        .map_err(|e| format!("获取 EdgeCtrl 运行态失败: {}", e))?;
    let base_version = runtime.active_version;
    let (config, section_checksums, checksum) = build_snapshot(edge_id).await?;
    let short = checksum.trim_start_matches("sha256:").chars().take(16).collect::<String>();
    let request_id = format!("cfg-{}-{}-{}", edge_id, base_version, short);
    let section_json = serde_json::to_value(&section_checksums).map_err(|e| format!("序列化分段校验和失败: {}", e))?;
    let req = ConfigApplyRequest {
        base_version,
        source: "asset-management".to_string(),
        section_checksums: Some(section_json.clone()),
        config: config.clone(),
    };
    let result = client.apply_config(&req, Some(&request_id)).await;
    let (status, applied_version, runtime_status, error_msg, warnings) = match &result {
        Ok(resp) => (
            "success".to_string(),
            resp.applied_version.or(resp.version),
            resp.runtime_status.clone().or_else(|| Some("ok".to_string())),
            None,
            resp.warnings.clone(),
        ),
        Err(e) => ("failed".to_string(), None, None, Some(e.to_string()), Vec::new()),
    };
    let pool = wr_pool()?;
    let prefix = database::schema_prefix();
    let log_id = next_id() as i64;
    sqlx::query(sqlx::AssertSqlSafe(format!(
        r#"INSERT INTO {}scada_edge_sync_log
        (id, edge_id, request_id, base_version, applied_version, checksum, section_checksums,
         runtime_status, snapshot_json, status, error)
        VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)"#,
        prefix
    )))
    .bind(log_id)
    .bind(edge_id)
    .bind(&request_id)
    .bind(base_version)
    .bind(applied_version)
    .bind(&checksum)
    .bind(&section_json)
    .bind(&runtime_status)
    .bind(&config)
    .bind(&status)
    .bind(&error_msg)
    .execute(&pool)
    .await
    .map_err(|e| {
        error!("写 SCADA 同步日志失败: {}", e);
        format!("写同步日志失败: {}", e)
    })?;

    if result.is_ok() {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "UPDATE {}scada_edge SET active_version = $2, checksum = $3, runtime_status = $4, last_error = NULL, updated_by = $5, updated_at = NOW() WHERE id = $1",
            prefix
        )))
        .bind(edge_id)
        .bind(applied_version)
        .bind(&checksum)
        .bind(runtime_status.as_deref().unwrap_or("ok"))
        .bind(operator)
        .execute(&pool)
        .await
        .map_err(|e| format!("回写 Edge 同步状态失败: {}", e))?;
        info!("SCADA 配置同步成功: edge_id={}, request_id={}, applied_version={:?}", edge_id, request_id, applied_version);
        Ok(EdgeSyncResult {
            edge_id: edge_id.to_string(),
            request_id,
            base_version,
            applied_version,
            checksum,
            runtime_status,
            warnings,
        })
    } else {
        let err_text = error_msg.clone().unwrap_or_else(|| "同步失败".to_string());
        let _ = sqlx::query(sqlx::AssertSqlSafe(format!(
            "UPDATE {}scada_edge SET last_error = $2, updated_at = NOW() WHERE id = $1",
            prefix
        )))
        .bind(edge_id)
        .bind(&err_text)
        .execute(&pool)
        .await;
        error!("SCADA 配置同步失败: edge_id={}, request_id={}, error={}", edge_id, request_id, err_text);
        Err(err_text)
    }
}