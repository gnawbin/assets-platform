//! SCADA 数据推送接收（EdgeCtrl → 平台 `POST /api/scada/edges/ingest/batch`）。
//! 依据：docs/SCADA组态模块/EdgeCtrl对接/数据库表结构对齐与同步契约.md §8

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tracing::{error, info};
use utils::snowflake::next_id;

use crate::scada_runtime::{self, PointCacheEntry};

fn wr_pool() -> Result<sqlx::PgPool, String> {
    database::get_write_pool().map_err(|e| format!("获取数据库连接失败: {}", e))
}
fn rd_pool() -> Result<sqlx::PgPool, String> {
    database::get_read_pool().map_err(|e| format!("获取数据库连接失败: {}", e))
}

#[derive(Debug, Clone, Deserialize)]
pub struct IngestBatchRequest {
    pub batch_id: String,
    #[serde(default)]
    pub edge_code: Option<String>,
    #[serde(default)]
    pub seq: Option<i64>,
    #[serde(default)]
    pub sent_at: Option<String>,
    #[serde(default)]
    pub items: Vec<Value>,
}

#[derive(Debug, Clone, Serialize)]
pub struct IngestRejected {
    #[serde(rename = "type")]
    pub item_type: String,
    pub index: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub external_id: Option<String>,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct IngestBatchResponse {
    pub accepted: usize,
    pub rejected: Vec<IngestRejected>,
    pub server_ts: String,
    #[serde(default)]
    pub duplicate: bool,
}

fn parse_dt(ts: Option<&str>) -> DateTime<Utc> {
    ts.and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|d| d.with_timezone(&Utc))
        .unwrap_or_else(Utc::now)
}

fn ext_id(value: Option<&Value>) -> Option<String> {
    match value {
        Some(Value::String(s)) if !s.trim().is_empty() => Some(s.trim().to_string()),
        Some(Value::Number(n)) => Some(n.to_string()),
        _ => None,
    }
}

fn ext_i64(value: Option<&Value>) -> Option<i64> {
    ext_id(value).and_then(|s| s.parse::<i64>().ok())
}

fn now_rfc3339() -> String {
    Utc::now().to_rfc3339()
}
async fn load_edge_points(
    pool: &sqlx::PgPool,
    prefix: &str,
    edge_id: i64,
    ids: &[i64],
) -> Result<HashMap<i64, i64>, String> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let sql = format!(
        "SELECT p.id, p.device_id FROM {}scada_point p JOIN {}scada_device d ON d.id = p.device_id WHERE d.edge_id = $1 AND d.deleted = 0 AND p.deleted = 0 AND p.id = ANY($2)",
        prefix, prefix
    );
    let rows: Vec<(i64, i64)> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(edge_id)
        .bind(ids.to_vec())
        .fetch_all(pool)
        .await
        .map_err(|e| format!("查询边缘节点点位失败: {}", e))?;
    Ok(rows.into_iter().collect())
}

pub async fn ingest_batch(
    api_key_id: i64,
    req: IngestBatchRequest,
) -> Result<IngestBatchResponse, String> {
    if req.batch_id.trim().is_empty() {
        return Err("batch_id 不能为空".to_string());
    }
    let pool = wr_pool()?;
    let prefix = database::schema_prefix();
    let edge: Option<(i64, String)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT id, edge_code FROM {}scada_edge WHERE api_key_id = $1 AND deleted = 0 AND enabled = 1 LIMIT 1",
        prefix
    )))
    .bind(api_key_id)
    .fetch_optional(&pool)
    .await
    .map_err(|e| format!("查询 Edge 绑定失败: {}", e))?;
    let Some((edge_id, edge_code)) = edge else {
        return Err("API Key 未绑定有效边缘节点".to_string());
    };
    if let Some(req_code) = req.edge_code.as_deref() {
        if !req_code.trim().is_empty() && req_code != edge_code {
            return Err("edge_code 与 API Key 绑定的边缘节点不一致".to_string());
        }
    }

    let total_items = req.items.len();
    let inserted = sqlx::query(sqlx::AssertSqlSafe(format!(
        "INSERT INTO {}scada_edge_ingest_batch (id, edge_id, batch_id, seq, item_count) VALUES ($1,$2,$3,$4,$5) ON CONFLICT (edge_id, batch_id) DO NOTHING",
        prefix
    )))
    .bind(next_id() as i64)
    .bind(edge_id)
    .bind(&req.batch_id)
    .bind(req.seq)
    .bind(total_items as i32)
    .execute(&pool)
    .await
    .map_err(|e| format!("写入推送批次失败: {}", e))?;
    if inserted.rows_affected() == 0 {
        let count: Option<i32> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT item_count FROM {}scada_edge_ingest_batch WHERE edge_id = $1 AND batch_id = $2",
            prefix
        )))
        .bind(edge_id)
        .bind(&req.batch_id)
        .fetch_optional(&pool)
        .await
        .map_err(|e| format!("查询推送批次失败: {}", e))?;
        return Ok(IngestBatchResponse {
            accepted: count.unwrap_or(0) as usize,
            rejected: Vec::new(),
            server_ts: now_rfc3339(),
            duplicate: true,
        });
    }

    let mut accepted = 0usize;
    let mut rejected: Vec<IngestRejected> = Vec::new();
    for (item_idx, item) in req.items.iter().enumerate() {
        let item_type = item.get("type").and_then(|v| v.as_str()).unwrap_or("");
        match item_type {
            "heartbeat" => {
                let active_version = item.get("active_version").and_then(|v| v.as_i64());
                let checksum = item.get("checksum").and_then(|v| v.as_str());
                let runtime_status = item.get("runtime_status").and_then(|v| v.as_str());
                let last_error = item.get("last_error").and_then(|v| v.as_str());
                sqlx::query(sqlx::AssertSqlSafe(format!(
                    "UPDATE {}scada_edge SET last_heartbeat_at = NOW(), last_seq = GREATEST(last_seq, $2), active_version = COALESCE($3, active_version), checksum = COALESCE($4, checksum), runtime_status = COALESCE($5, runtime_status), last_error = COALESCE($6, last_error), updated_at = NOW() WHERE id = $1",
                    prefix
                )))
                .bind(edge_id)
                .bind(req.seq.unwrap_or(0))
                .bind(active_version)
                .bind(checksum)
                .bind(runtime_status)
                .bind(last_error)
                .execute(&pool)
                .await
                .map_err(|e| format!("更新 Edge 心跳失败: {}", e))?;
                if let Some(devices) = item.get("devices").and_then(|v| v.as_array()) {
                    for dev in devices {
                        let Some(did) = ext_i64(dev.get("external_id")) else { continue };
                        let status = dev.get("status").and_then(|v| v.as_str()).map(|s| s.to_string());
                        let dev_err = dev.get("last_error").and_then(|v| v.as_str()).map(|s| s.to_string());
                        let _ = sqlx::query(sqlx::AssertSqlSafe(format!(
                            "UPDATE {}scada_device SET status = COALESCE($3::VARCHAR, status), last_error = $4, last_collect_at = CASE WHEN $3 = 'online' THEN NOW() ELSE last_collect_at END, updated_at = NOW() WHERE id = $1 AND edge_id = $2",
                            prefix
                        )))
                        .bind(did)
                        .bind(edge_id)
                        .bind(status)
                        .bind(dev_err)
                        .execute(&pool)
                        .await;
                    }
                }
                accepted += 1;
            }
            "points" => {
                let values = item.get("items").and_then(|v| v.as_array()).cloned().unwrap_or_default();
                let ids: Vec<i64> = values.iter().filter_map(|p| ext_i64(p.get("external_id"))).collect();
                let allowed = load_edge_points(&pool, &prefix, edge_id, &ids).await?;
                for (p_idx, p) in values.iter().enumerate() {
                    let ext = ext_id(p.get("external_id"));
                    let Some(pid) = ext.as_deref().and_then(|s| s.parse::<i64>().ok()) else {
                        rejected.push(IngestRejected { item_type: "points".to_string(), index: p_idx, external_id: ext, reason: "external_id 非法".to_string() });
                        continue;
                    };
                    let Some(device_id) = allowed.get(&pid).copied() else {
                        rejected.push(IngestRejected { item_type: "points".to_string(), index: p_idx, external_id: ext, reason: "未知点位或不属于该边缘节点".to_string() });
                        continue;
                    };
                    let value = p.get("value").cloned().unwrap_or(Value::Null);
                    let raw = p.get("raw").and_then(|v| v.as_str()).map(|s| s.to_string());
                    let quality = p.get("quality").and_then(|v| v.as_str()).unwrap_or("unknown").to_string();
                    let ts_str = p.get("ts").and_then(|v| v.as_str()).map(|s| s.to_string());
                    let ts_dt = parse_dt(ts_str.as_deref());
                    scada_runtime::upsert_point(pid, PointCacheEntry {
                        point_id: pid.to_string(),
                        value: value.clone(),
                        raw: raw.clone(),
                        quality: quality.clone(),
                        ts: ts_str,
                    });
                    let value_text = match &value {
                        Value::Null => None,
                        Value::String(s) => Some(s.clone()),
                        other => Some(other.to_string()),
                    };
                    let value_num = value.as_f64();
                    let value_bool = value.as_bool();
                    sqlx::query(sqlx::AssertSqlSafe(format!(
                        r#"INSERT INTO {}scada_point_snapshot
                        (point_id, device_id, value_text, value_num, value_bool, raw_value, quality, collected_at, updated_at)
                        VALUES ($1,$2,$3,$4,$5,$6,$7,$8,NOW())
                        ON CONFLICT (point_id) DO UPDATE SET
                            device_id = EXCLUDED.device_id, value_text = EXCLUDED.value_text,
                            value_num = EXCLUDED.value_num, value_bool = EXCLUDED.value_bool,
                            raw_value = EXCLUDED.raw_value, quality = EXCLUDED.quality,
                            collected_at = EXCLUDED.collected_at, updated_at = NOW()"#,
                        prefix
                    )))
                    .bind(pid)
                    .bind(device_id)
                    .bind(value_text)
                    .bind(value_num)
                    .bind(value_bool)
                    .bind(raw)
                    .bind(&quality)
                    .bind(ts_dt)
                    .execute(&pool)
                    .await
                    .map_err(|e| format!("写入点位快照失败: {}", e))?;
                    accepted += 1;
                }
            }            "alarms" => {
                let alarms = item.get("items").and_then(|v| v.as_array()).cloned().unwrap_or_default();
                for (a_idx, a) in alarms.iter().enumerate() {
                    let Some(event_id) = ext_id(a.get("event_id")) else {
                        rejected.push(IngestRejected { item_type: "alarms".to_string(), index: a_idx, external_id: None, reason: "event_id 不能为空".to_string() });
                        continue;
                    };
                    let device_id = ext_i64(a.get("device_external_id"));
                    let point_id = ext_i64(a.get("point_external_id"));
                    let level = a.get("level").and_then(|v| v.as_str()).unwrap_or("info").to_string();
                    let message = a.get("message").and_then(|v| v.as_str()).map(|s| s.to_string());
                    let state = a.get("state").and_then(|v| v.as_str()).unwrap_or("active").to_string();
                    let occurred_at = parse_dt(a.get("ts").and_then(|v| v.as_str()));
                    sqlx::query(sqlx::AssertSqlSafe(format!(
                        r#"INSERT INTO {}scada_edge_alarm
                        (id, edge_id, event_id, device_id, point_id, level, message, state, occurred_at, recovered_at)
                        VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9, CASE WHEN $8 = 'recovered' THEN NOW() ELSE NULL END)
                        ON CONFLICT (edge_id, event_id) DO UPDATE SET
                            device_id = COALESCE(EXCLUDED.device_id, scada_edge_alarm.device_id),
                            point_id = COALESCE(EXCLUDED.point_id, scada_edge_alarm.point_id),
                            level = EXCLUDED.level, message = EXCLUDED.message, state = EXCLUDED.state,
                            occurred_at = EXCLUDED.occurred_at,
                            recovered_at = CASE WHEN EXCLUDED.state = 'recovered' THEN COALESCE(scada_edge_alarm.recovered_at, NOW()) ELSE scada_edge_alarm.recovered_at END"#,
                        prefix
                    )))
                    .bind(next_id() as i64)
                    .bind(edge_id)
                    .bind(&event_id)
                    .bind(device_id)
                    .bind(point_id)
                    .bind(&level)
                    .bind(&message)
                    .bind(&state)
                    .bind(occurred_at)
                    .execute(&pool)
                    .await
                    .map_err(|e| format!("写入告警记录失败: {}", e))?;
                    accepted += 1;
                }
            }
            "orchestration_tasks" => {
                let tasks = item.get("items").and_then(|v| v.as_array()).cloned().unwrap_or_default();
                for t in tasks {
                    let tid = t.get("task_id").and_then(|v| v.as_str()).map(|s| s.to_string());
                    match upsert_orchestration_task(&pool, &prefix, edge_id, &t).await {
                        Ok(_) => accepted += 1,
                        Err(err) => rejected.push(IngestRejected {
                            item_type: "orchestration_tasks".to_string(),
                            index: item_idx,
                            external_id: tid,
                            reason: err,
                        }),
                    }
                }
            }
            other => {
                rejected.push(IngestRejected {
                    item_type: if other.is_empty() { "unknown".to_string() } else { other.to_string() },
                    index: item_idx,
                    external_id: None,
                    reason: "不支持的 item 类型".to_string(),
                });
            }
        }
    }

    if let Some(seq) = req.seq {
        let _ = sqlx::query(sqlx::AssertSqlSafe(format!(
            "UPDATE {}scada_edge SET last_seq = GREATEST(last_seq, $2), updated_at = NOW() WHERE id = $1",
            prefix
        )))
        .bind(edge_id)
        .bind(seq)
        .execute(&pool)
        .await;
    }
    info!("SCADA ingest 批次处理完成: edge_id={}, batch_id={}, accepted={}, rejected={}", edge_id, req.batch_id, accepted, rejected.len());
    Ok(IngestBatchResponse {
        accepted,
        rejected,
        server_ts: now_rfc3339(),
        duplicate: false,
    })
}
async fn upsert_orchestration_task(
    pool: &sqlx::PgPool,
    prefix: &str,
    edge_id: i64,
    task: &Value,
) -> Result<(), String> {
    let Some(task_id) = task.get("task_id").and_then(|v| v.as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) else {
        return Err("task_id 不能为空".to_string());
    };
    let code = task.get("orchestration_code").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let def_ver = task.get("definition_version").and_then(|v| v.as_i64()).map(|v| v as i32);
    let def_hash = task.get("definition_hash").and_then(|v| v.as_str()).map(|s| s.to_string());
    let status = task.get("status").and_then(|v| v.as_str()).unwrap_or("running").to_string();
    let trigger_type = task.get("trigger_type").and_then(|v| v.as_str()).map(|s| s.to_string());
    let error = task.get("error").and_then(|v| v.as_str()).map(|s| s.to_string());
    let started_at = task.get("started_at").and_then(|v| v.as_str()).map(|s| Some(parse_dt(Some(s)))).unwrap_or(None);
    let finished_at = task.get("finished_at").and_then(|v| v.as_str()).map(|s| Some(parse_dt(Some(s)))).unwrap_or(None);
    let orch_id: Option<i64> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT id FROM {}scada_orchestration WHERE edge_id = $1 AND orch_code = $2 ORDER BY id DESC LIMIT 1",
        prefix
    )))
    .bind(edge_id)
    .bind(&code)
    .fetch_optional(pool)
    .await
    .map_err(|e| format!("查询编排定义失败: {}", e))?;
    let run_id: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        r#"INSERT INTO {}scada_orchestration_run
        (id, edge_id, task_id, orchestration_id, orchestration_code, definition_version, definition_hash,
         status, trigger_type, started_at, finished_at, error, updated_at)
        VALUES ($1,$2,$3,$4,$5,$6,$7,$8, COALESCE($9, 'auto'), $10,$11,$12,NOW())
        ON CONFLICT (edge_id, task_id) DO UPDATE SET
            definition_version = COALESCE(EXCLUDED.definition_version, scada_orchestration_run.definition_version),
            definition_hash = COALESCE(EXCLUDED.definition_hash, scada_orchestration_run.definition_hash),
            status = CASE WHEN scada_orchestration_run.status IN ('success','failed','cancelled','timeout')
                          THEN scada_orchestration_run.status ELSE EXCLUDED.status END,
            started_at = COALESCE(scada_orchestration_run.started_at, EXCLUDED.started_at),
            finished_at = CASE WHEN EXCLUDED.status IN ('success','failed','cancelled','timeout')
                               THEN COALESCE(EXCLUDED.finished_at, NOW()) ELSE scada_orchestration_run.finished_at END,
            error = COALESCE(EXCLUDED.error, scada_orchestration_run.error),
            updated_at = NOW()
        RETURNING id"#,
        prefix
    )))
    .bind(next_id() as i64)
    .bind(edge_id)
    .bind(&task_id)
    .bind(orch_id)
    .bind(&code)
    .bind(def_ver)
    .bind(&def_hash)
    .bind(&status)
    .bind(&trigger_type)
    .bind(started_at)
    .bind(finished_at)
    .bind(&error)
    .fetch_one(pool)
    .await
    .map_err(|e| format!("写入编排执行镜像失败: {}", e))?;
    if let Some(steps) = task.get("steps").and_then(|v| v.as_array()) {
        for (idx, step) in steps.iter().enumerate() {
            let Some(step_id) = step.get("step_id").and_then(|v| v.as_str()) else { continue };
            let st_status = step.get("status").and_then(|v| v.as_str()).unwrap_or("unknown");
            let st_type = step.get("type").or_else(|| step.get("step_type")).and_then(|v| v.as_str()).unwrap_or("");
            let output = step.get("output").or_else(|| step.get("output_json")).cloned();
            let input = step.get("input").or_else(|| step.get("input_json")).cloned();
            let st_err = step.get("error").and_then(|v| v.as_str()).map(|s| s.to_string());
            let st_started = step.get("started_at").and_then(|v| v.as_str()).map(|s| Some(parse_dt(Some(s)))).unwrap_or(None);
            let st_finished = step.get("finished_at").or_else(|| step.get("ts")).and_then(|v| v.as_str()).map(|s| Some(parse_dt(Some(s)))).unwrap_or(None);
            sqlx::query(sqlx::AssertSqlSafe(format!(
                r#"INSERT INTO {}scada_orchestration_run_step
                (id, run_id, step_id, step_index, step_type, status, input_json, output_json, started_at, finished_at, error)
                VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)
                ON CONFLICT (run_id, step_id) DO UPDATE SET
                    step_index = EXCLUDED.step_index, step_type = EXCLUDED.step_type, status = EXCLUDED.status,
                    input_json = COALESCE(EXCLUDED.input_json, scada_orchestration_run_step.input_json),
                    output_json = COALESCE(EXCLUDED.output_json, scada_orchestration_run_step.output_json),
                    started_at = COALESCE(scada_orchestration_run_step.started_at, EXCLUDED.started_at),
                    finished_at = COALESCE(EXCLUDED.finished_at, scada_orchestration_run_step.finished_at),
                    error = COALESCE(EXCLUDED.error, scada_orchestration_run_step.error)"#,
                prefix
            )))
            .bind(next_id() as i64)
            .bind(run_id)
            .bind(step_id)
            .bind(idx as i32)
            .bind(st_type)
            .bind(st_status)
            .bind(&input)
            .bind(&output)
            .bind(st_started)
            .bind(st_finished)
            .bind(&st_err)
            .execute(pool)
            .await
            .map_err(|e| format!("写入执行步骤镜像失败: {}", e))?;
        }
    }
    if let Some(events) = task.get("events").and_then(|v| v.as_array()) {
        for (idx, ev) in events.iter().enumerate() {
            let event_id = ev.get("event_id").and_then(|v| v.as_str()).map(|s| s.to_string())
                .unwrap_or_else(|| format!("{}-ev-{}", task_id, idx));
            let seq = ev.get("seq").and_then(|v| v.as_i64()).unwrap_or(idx as i64);
            let evt_type = ev.get("event_type").and_then(|v| v.as_str()).unwrap_or("event");
            let payload = ev.get("payload").or_else(|| ev.get("payload_json")).cloned();
            let ts = parse_dt(ev.get("ts").and_then(|v| v.as_str()));
            sqlx::query(sqlx::AssertSqlSafe(format!(
                r#"INSERT INTO {}scada_orchestration_run_event (id, run_id, event_id, seq, event_type, payload, ts)
                VALUES ($1,$2,$3,$4,$5,$6,$7) ON CONFLICT (run_id, event_id) DO NOTHING"#,
                prefix
            )))
            .bind(next_id() as i64)
            .bind(run_id)
            .bind(&event_id)
            .bind(seq)
            .bind(evt_type)
            .bind(&payload)
            .bind(ts)
            .execute(pool)
            .await
            .map_err(|e| format!("写入执行事件镜像失败: {}", e))?;
            if evt_type == "write_result" {
                if let Err(e) = insert_orchestration_write_audit(pool, prefix, edge_id, &task_id, &code, ev, &event_id).await {
                    error!("写入编排写步骤审计失败: task_id={}, event_id={}, error={}", task_id, event_id, e);
                }
            }
        }
    }
    Ok(())
}

async fn insert_orchestration_write_audit(
    pool: &sqlx::PgPool,
    prefix: &str,
    edge_id: i64,
    task_id: &str,
    code: &str,
    ev: &Value,
    event_id: &str,
) -> Result<(), String> {
    let payload = ev.get("payload").cloned().unwrap_or(Value::Null);
    let Some(pid) = ext_i64(payload.get("point_external_id")).or_else(|| ext_i64(payload.get("point_id"))) else {
        return Ok(());
    };
    let row: Option<(i64, Option<String>)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT p.device_id, p.point_key FROM {}scada_point p JOIN {}scada_device d ON d.id = p.device_id WHERE p.id = $1 AND d.edge_id = $2",
        prefix, prefix
    )))
    .bind(pid)
    .bind(edge_id)
    .fetch_optional(pool)
    .await
    .map_err(|e| format!("查询写步骤点位失败: {}", e))?;
    let Some((device_id, point_key)) = row else { return Ok(()) };
    let value = payload.get("value").cloned().unwrap_or(Value::Null);
    let value_text = match &value {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    };
    let raw_result = payload.get("result").and_then(|v| v.as_str()).unwrap_or("success");
    let norm_result = if raw_result == "success" { "success" } else { "failed" };
    let err_msg = payload.get("error").and_then(|v| v.as_str()).map(|s| s.chars().take(500).collect::<String>());
    let client_request_id = format!("orch:{}:{}", task_id, event_id);
    let operator_name = if code.trim().is_empty() {
        format!("orchestration:{}", task_id)
    } else {
        format!("orchestration:{}", code)
    };
    sqlx::query(sqlx::AssertSqlSafe(format!(
        r#"INSERT INTO {}scada_command_log
        (id, device_id, point_id, point_key, action, request_value, request_value_text, result, error_message,
         operator_name, client_request_id, requested_at, completed_at, source, edge_task_id)
        VALUES ($1,$2,$3,$4,'orchestration_write',$5,$6,$7,$8,$9,$10,NOW(),NOW(),'orchestration',$11)
        ON CONFLICT (client_request_id) WHERE client_request_id IS NOT NULL DO NOTHING"#,
        prefix
    )))
    .bind(next_id() as i64)
    .bind(device_id)
    .bind(pid)
    .bind(&point_key)
    .bind(&value)
    .bind(value_text.chars().take(255).collect::<String>())
    .bind(norm_result)
    .bind(&err_msg)
    .bind(&operator_name)
    .bind(&client_request_id)
    .bind(task_id)
    .execute(pool)
    .await
    .map_err(|e| format!("写入编排写步骤审计失败: {}", e))?;
    Ok(())
}