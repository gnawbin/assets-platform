//! SCADA 编排 v1：定义 CRUD、发布/版本/回滚、执行/取消、执行记录查询。
//! 定义由平台维护并随 config/apply 下发；EdgeCtrl 解析执行；平台保存执行镜像。

use std::time::Duration;

use database::models::{
    ScadaOrchestration, ScadaOrchestrationRun, ScadaOrchestrationRunEvent,
    ScadaOrchestrationRunStep, ScadaOrchestrationVersion,
};
use edgectrl_client::types::CreateTaskRequest;
use edgectrl_client::EdgeCtrlClient;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use tracing::info;
use utils::snowflake::next_id;

fn wr_pool() -> Result<sqlx::PgPool, String> {
    database::get_write_pool().map_err(|e| format!("获取数据库连接失败: {}", e))
}
fn rd_pool() -> Result<sqlx::PgPool, String> {
    database::get_read_pool().map_err(|e| format!("获取数据库连接失败: {}", e))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScadaOrchestrationInput {
    pub orch_code: String,
    pub orch_name: String,
    #[serde(deserialize_with = "database::models::i64_from_string")]
    pub edge_id: i64,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub graph_json: Option<Value>,
    #[serde(default)]
    pub definition_json: Option<Value>,
    #[serde(default)]
    pub enabled: Option<i16>,
    #[serde(default)]
    pub expected_revision: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScadaOrchestrationPublishInput {
    pub definition_json: Value,
    #[serde(default)]
    pub graph_json: Option<Value>,
    #[serde(default)]
    pub change_note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ScadaOrchestrationExecuteInput {
    #[serde(default)]
    pub params: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScadaOrchestrationRunDetail {
    pub run: ScadaOrchestrationRun,
    pub steps: Vec<ScadaOrchestrationRunStep>,
    pub events: Vec<ScadaOrchestrationRunEvent>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrchestrationRollbackInput {
    pub version_no: i32,
    #[serde(default)]
    pub change_note: Option<String>,
}

fn canonical_json(value: &Value) -> String {
    fn sort(value: &Value) -> Value {
        match value {
            Value::Object(map) => {
                let mut keys: Vec<&String> = map.keys().collect();
                keys.sort();
                let mut out = serde_json::Map::new();
                for k in keys {
                    if let Some(v) = map.get(k) { out.insert(k.clone(), sort(v)); }
                }
                Value::Object(out)
            }
            Value::Array(items) => Value::Array(items.iter().map(sort).collect()),
            other => other.clone(),
        }
    }
    serde_json::to_string(&sort(value)).unwrap_or_else(|_| "{}".to_string())
}

fn sha256_hex(text: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(text.as_bytes());
    let out = hasher.finalize();
    format!("sha256:{}", out.iter().map(|b| format!("{:02x}", b)).collect::<String>())
}

pub fn definition_has_write_step(definition: &Value) -> bool {
    let check = |arr: Option<&Vec<Value>>| -> bool {
        arr.map(|items| items.iter().any(|item| item.get("type").and_then(|v| v.as_str()) == Some("write_point"))).unwrap_or(false)
    };
    check(definition.get("steps").and_then(|v| v.as_array()))
        || check(definition.get("nodes").and_then(|v| v.as_array()))
}

fn validate_definition(definition: &Value) -> Result<(), String> {
    let Some(obj) = definition.as_object() else {
        return Err("definition_json 必须是 JSON 对象".to_string());
    };
    if let Some(schema) = obj.get("schema").and_then(|v| v.as_str()) {
        if !schema.starts_with("edgectrl.orchestration/") {
            return Err(format!("不支持的编排 schema: {}", schema));
        }
    }
    let steps = obj.get("steps").and_then(|v| v.as_array())
        .or_else(|| obj.get("nodes").and_then(|v| v.as_array()))
        .ok_or_else(|| "definition_json 必须包含 steps 或 nodes 数组".to_string())?;
    if steps.is_empty() {
        return Err("编排步骤不能为空".to_string());
    }
    let allowed = ["read_point", "write_point", "wait", "condition", "notify", "start", "end", "join"];
    for (idx, step) in steps.iter().enumerate() {
        let Some(s) = step.as_object() else { return Err(format!("第 {} 个步骤不是对象", idx + 1)); };
        if s.get("id").and_then(|v| v.as_str()).map(|v| v.trim().is_empty()).unwrap_or(true) {
            return Err(format!("第 {} 个步骤缺少 id", idx + 1));
        }
        let t = s.get("type").and_then(|v| v.as_str()).ok_or_else(|| format!("第 {} 个步骤缺少 type", idx + 1))?;
        if !allowed.contains(&t) {
            return Err(format!("第 {} 个步骤类型不支持: {}", idx + 1, t));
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
pub async fn list_orchestrations(edge_id: Option<i64>) -> Result<Vec<ScadaOrchestration>, String> {
    let pool = rd_pool()?;
    let prefix = database::schema_prefix();
    let sql = format!(
        "SELECT * FROM {}scada_orchestration WHERE deleted = 0 AND ($1::BIGINT IS NULL OR edge_id = $1) ORDER BY created_at DESC",
        prefix
    );
    sqlx::query_as::<_, ScadaOrchestration>(sqlx::AssertSqlSafe(sql))
        .bind(edge_id)
        .fetch_all(&pool)
        .await
        .map_err(|e| format!("查询编排定义失败: {}", e))
}

pub async fn get_orchestration(id: i64) -> Result<ScadaOrchestration, String> {
    let pool = rd_pool()?;
    let prefix = database::schema_prefix();
    let sql = format!("SELECT * FROM {}scada_orchestration WHERE id = $1 AND deleted = 0", prefix);
    sqlx::query_as::<_, ScadaOrchestration>(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .fetch_optional(&pool)
        .await
        .map_err(|e| format!("查询编排定义失败: {}", e))?
        .ok_or_else(|| format!("编排定义不存在: {}", id))
}

pub async fn create_orchestration(
    input: &ScadaOrchestrationInput,
    operator: Option<i64>,
) -> Result<ScadaOrchestration, String> {
    if input.orch_code.trim().is_empty() || input.orch_name.trim().is_empty() {
        return Err("orch_code 和 orch_name 不能为空".to_string());
    }
    let _ = crate::scada_service::get_edge(input.edge_id).await?;
    if let Some(def) = &input.definition_json {
        validate_definition(def)?;
    }
    let pool = wr_pool()?;
    let prefix = database::schema_prefix();
    let sql = format!(
        r#"INSERT INTO {}scada_orchestration
        (id, orch_code, orch_name, edge_id, description, graph_json, draft_definition_json,
         status, current_version, enabled, revision, deleted, created_by, updated_by)
        VALUES ($1,$2,$3,$4,$5,$6,$7,'draft',0,$8,1,0,$9,$9)
        RETURNING *"#,
        prefix
    );
    sqlx::query_as::<_, ScadaOrchestration>(sqlx::AssertSqlSafe(sql))
        .bind(next_id() as i64)
        .bind(input.orch_code.trim())
        .bind(input.orch_name.trim())
        .bind(input.edge_id)
        .bind(&input.description)
        .bind(&input.graph_json)
        .bind(&input.definition_json)
        .bind(input.enabled.unwrap_or(1))
        .bind(operator)
        .fetch_one(&pool)
        .await
        .map_err(|e| format!("创建编排定义失败: {}", e))
}

pub async fn update_orchestration(
    id: i64,
    input: &ScadaOrchestrationInput,
    operator: Option<i64>,
) -> Result<ScadaOrchestration, String> {
    if input.orch_code.trim().is_empty() || input.orch_name.trim().is_empty() {
        return Err("orch_code 和 orch_name 不能为空".to_string());
    }
    let existing = get_orchestration(id).await?;
    if let Some(expected) = input.expected_revision {
        if existing.revision.unwrap_or(1) != expected {
            return Err(format!("编排定义已被他人修改（当前 revision={}）", existing.revision.unwrap_or(1)));
        }
    }
    let _ = crate::scada_service::get_edge(input.edge_id).await?;
    if let Some(def) = &input.definition_json {
        validate_definition(def)?;
    }
    let pool = wr_pool()?;
    let prefix = database::schema_prefix();
    let sql = format!(
        r#"UPDATE {}scada_orchestration SET
            orch_code = $2, orch_name = $3, edge_id = $4, description = $5,
            graph_json = COALESCE($6, graph_json),
            draft_definition_json = COALESCE($7, draft_definition_json),
            enabled = $8, revision = revision + 1, updated_by = $9, updated_at = NOW()
        WHERE id = $1 AND deleted = 0
        RETURNING *"#,
        prefix
    );
    sqlx::query_as::<_, ScadaOrchestration>(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind(input.orch_code.trim())
        .bind(input.orch_name.trim())
        .bind(input.edge_id)
        .bind(&input.description)
        .bind(&input.graph_json)
        .bind(&input.definition_json)
        .bind(input.enabled.unwrap_or(1))
        .bind(operator)
        .fetch_optional(&pool)
        .await
        .map_err(|e| format!("更新编排定义失败: {}", e))?
        .ok_or_else(|| format!("编排定义不存在: {}", id))
}

pub async fn delete_orchestration(id: i64, operator: Option<i64>) -> Result<(), String> {
    let _ = get_orchestration(id).await?;
    let pool = wr_pool()?;
    let prefix = database::schema_prefix();
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "UPDATE {}scada_orchestration SET deleted = 1, deleted_at = NOW(), revision = revision + 1, updated_by = $2, updated_at = NOW() WHERE id = $1",
        prefix
    )))
    .bind(id)
    .bind(operator)
    .execute(&pool)
    .await
    .map_err(|e| format!("删除编排定义失败: {}", e))?;
    Ok(())
}

pub async fn publish_orchestration(
    id: i64,
    input: &ScadaOrchestrationPublishInput,
    allow_write: bool,
    operator: Option<i64>,
) -> Result<ScadaOrchestrationVersion, String> {
    validate_definition(&input.definition_json)?;
    if definition_has_write_step(&input.definition_json) && !allow_write {
        return Err("发布含 write_point 步骤的编排需要 scada:orchestration:write 权限".to_string());
    }
    let existing = get_orchestration(id).await?;
    let version_no = existing.current_version.unwrap_or(0) + 1;
    let definition_hash = sha256_hex(&canonical_json(&input.definition_json));
    let graph_json = input.graph_json.clone()
        .or_else(|| existing.graph_json.clone())
        .unwrap_or_else(|| serde_json::json!({}));
    let pool = wr_pool()?;
    let prefix = database::schema_prefix();
    let version = sqlx::query_as::<_, ScadaOrchestrationVersion>(sqlx::AssertSqlSafe(format!(
        r#"INSERT INTO {}scada_orchestration_version
        (id, orchestration_id, version_no, ir_version, graph_json, definition_json, definition_hash, change_note, published_by)
        VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)
        RETURNING *"#,
        prefix
    )))
    .bind(next_id() as i64)
    .bind(id)
    .bind(version_no)
    .bind("v1")
    .bind(&graph_json)
    .bind(&input.definition_json)
    .bind(&definition_hash)
    .bind(&input.change_note)
    .bind(operator)
    .fetch_one(&pool)
    .await
    .map_err(|e| format!("写入编排版本失败: {}", e))?;
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "UPDATE {}scada_orchestration SET graph_json = $2, draft_definition_json = $3, status = 'published', current_version = $4, published_version = $4, published_at = NOW(), revision = revision + 1, updated_by = $5, updated_at = NOW() WHERE id = $1",
        prefix
    )))
    .bind(id)
    .bind(&version.graph_json)
    .bind(&input.definition_json)
    .bind(version_no)
    .bind(operator)
    .execute(&pool)
    .await
    .map_err(|e| format!("更新编排发布状态失败: {}", e))?;
    info!("SCADA 编排发布成功: id={}, version={}, hash={}", id, version_no, definition_hash);
    Ok(version)
}
pub async fn list_versions(orchestration_id: i64) -> Result<Vec<ScadaOrchestrationVersion>, String> {
    let pool = rd_pool()?;
    let prefix = database::schema_prefix();
    let sql = format!(
        "SELECT * FROM {}scada_orchestration_version WHERE orchestration_id = $1 ORDER BY version_no DESC",
        prefix
    );
    sqlx::query_as::<_, ScadaOrchestrationVersion>(sqlx::AssertSqlSafe(sql))
        .bind(orchestration_id)
        .fetch_all(&pool)
        .await
        .map_err(|e| format!("查询编排版本失败: {}", e))
}

pub async fn rollback_orchestration(
    id: i64,
    input: &OrchestrationRollbackInput,
    allow_write: bool,
    operator: Option<i64>,
) -> Result<ScadaOrchestrationVersion, String> {
    let existing = get_orchestration(id).await?;
    let pool = wr_pool()?;
    let prefix = database::schema_prefix();
    let old: Option<ScadaOrchestrationVersion> = sqlx::query_as::<_, ScadaOrchestrationVersion>(
        sqlx::AssertSqlSafe(format!(
            "SELECT * FROM {}scada_orchestration_version WHERE orchestration_id = $1 AND version_no = $2",
            prefix
        )),
    )
    .bind(id)
    .bind(input.version_no)
    .fetch_optional(&pool)
    .await
    .map_err(|e| format!("查询编排版本失败: {}", e))?;
    let old = old.ok_or_else(|| format!("编排版本不存在: v{}", input.version_no))?;
    if definition_has_write_step(&old.definition_json) && !allow_write {
        return Err("回滚到含 write_point 步骤的版本需要 scada:orchestration:write 权限".to_string());
    }
    let version_no = existing.current_version.unwrap_or(0) + 1;
    let change_note = input.change_note.clone().unwrap_or_else(|| format!("rollback to v{}", old.version_no));
    let version = sqlx::query_as::<_, ScadaOrchestrationVersion>(sqlx::AssertSqlSafe(format!(
        r#"INSERT INTO {}scada_orchestration_version
        (id, orchestration_id, version_no, ir_version, graph_json, definition_json, definition_hash, change_note, published_by)
        VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)
        RETURNING *"#,
        prefix
    )))
    .bind(next_id() as i64)
    .bind(id)
    .bind(version_no)
    .bind(old.ir_version.clone().unwrap_or_else(|| "v1".to_string()))
    .bind(old.graph_json.clone().unwrap_or_else(|| serde_json::json!({})))
    .bind(&old.definition_json)
    .bind(&old.definition_hash)
    .bind(&change_note)
    .bind(operator)
    .fetch_one(&pool)
    .await
    .map_err(|e| format!("写入回滚版本失败: {}", e))?;
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "UPDATE {}scada_orchestration SET graph_json = $2, draft_definition_json = $3, status = 'published', current_version = $4, published_version = $4, published_at = NOW(), revision = revision + 1, updated_by = $5, updated_at = NOW() WHERE id = $1",
        prefix
    )))
    .bind(id)
    .bind(&version.graph_json)
    .bind(&old.definition_json)
    .bind(version_no)
    .bind(operator)
    .execute(&pool)
    .await
    .map_err(|e| format!("更新编排回滚状态失败: {}", e))?;
    Ok(version)
}

pub async fn execute_orchestration(
    id: i64,
    input: &ScadaOrchestrationExecuteInput,
    allow_write: bool,
    operator: Option<i64>,
) -> Result<ScadaOrchestrationRun, String> {
    let orch = get_orchestration(id).await?;
    let published_version = orch.published_version.ok_or_else(|| "编排尚未发布，不能执行".to_string())?;
    let pool = wr_pool()?;
    let prefix = database::schema_prefix();
    let ver: Option<ScadaOrchestrationVersion> = sqlx::query_as::<_, ScadaOrchestrationVersion>(
        sqlx::AssertSqlSafe(format!(
            "SELECT * FROM {}scada_orchestration_version WHERE orchestration_id = $1 AND version_no = $2",
            prefix
        )),
    )
    .bind(id)
    .bind(published_version)
    .fetch_optional(&pool)
    .await
    .map_err(|e| format!("查询编排版本失败: {}", e))?;
    let ver = ver.ok_or_else(|| "编排发布版本不存在".to_string())?;
    if definition_has_write_step(&ver.definition_json) && !allow_write {
        return Err("执行含 write_point 步骤的编排需要 scada:orchestration:write 权限".to_string());
    }
    let task_id = format!("task-{}", next_id());
    let client = edge_client(orch.edge_id).await?;
    let req = CreateTaskRequest {
        task_id: task_id.clone(),
        orchestration_code: orch.orch_code.clone(),
        definition_version: Some(ver.version_no),
        definition_hash: Some(ver.definition_hash.clone()),
        params: input.params.clone(),
        trigger_type: Some("manual".to_string()),
        triggered_by: operator.map(|v| v.to_string()),
    };
    let response = client.create_task(&req).await;
    let (status, error_msg) = match &response {
        Ok(resp) => (resp.status.clone().unwrap_or_else(|| "queued".to_string()), None),
        Err(e) => ("failed".to_string(), Some(e.to_string())),
    };
    let run = sqlx::query_as::<_, ScadaOrchestrationRun>(sqlx::AssertSqlSafe(format!(
        r#"INSERT INTO {}scada_orchestration_run
        (id, edge_id, task_id, orchestration_id, orchestration_code, definition_version, definition_hash,
         status, params_json, trigger_type, triggered_by, started_at, finished_at, error)
        VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,'manual',$10,
                CASE WHEN $8 = 'running' THEN NOW() ELSE NULL END,
                CASE WHEN $8 IN ('success','failed','cancelled','timeout') THEN NOW() ELSE NULL END,
                $11)
        RETURNING *"#,
        prefix
    )))
    .bind(next_id() as i64)
    .bind(orch.edge_id)
    .bind(&task_id)
    .bind(orch.id)
    .bind(&orch.orch_code)
    .bind(ver.version_no)
    .bind(&ver.definition_hash)
    .bind(&status)
    .bind(&input.params)
    .bind(operator)
    .bind(&error_msg)
    .fetch_one(&pool)
    .await
    .map_err(|e| format!("写入执行记录失败: {}", e))?;
    if let Some(err) = error_msg {
        return Err(format!("EdgeCtrl 创建任务失败: {}", err));
    }
    Ok(run)
}
pub async fn list_runs(
    edge_id: Option<i64>,
    orchestration_id: Option<i64>,
    status: Option<String>,
    limit: Option<i64>,
) -> Result<Vec<ScadaOrchestrationRun>, String> {
    let pool = rd_pool()?;
    let prefix = database::schema_prefix();
    let sql = format!(
        "SELECT * FROM {}scada_orchestration_run WHERE ($1::BIGINT IS NULL OR edge_id = $1) AND ($2::BIGINT IS NULL OR orchestration_id = $2) AND ($3::VARCHAR IS NULL OR status = $3) ORDER BY created_at DESC LIMIT $4",
        prefix
    );
    sqlx::query_as::<_, ScadaOrchestrationRun>(sqlx::AssertSqlSafe(sql))
        .bind(edge_id)
        .bind(orchestration_id)
        .bind(status)
        .bind(limit.unwrap_or(50).clamp(1, 200))
        .fetch_all(&pool)
        .await
        .map_err(|e| format!("查询编排执行记录失败: {}", e))
}

pub async fn get_run_detail(task_id: &str) -> Result<ScadaOrchestrationRunDetail, String> {
    let pool = rd_pool()?;
    let prefix = database::schema_prefix();
    let run: Option<ScadaOrchestrationRun> = sqlx::query_as::<_, ScadaOrchestrationRun>(
        sqlx::AssertSqlSafe(format!(
            "SELECT * FROM {}scada_orchestration_run WHERE task_id = $1 ORDER BY created_at DESC LIMIT 1",
            prefix
        )),
    )
    .bind(task_id)
    .fetch_optional(&pool)
    .await
    .map_err(|e| format!("查询执行记录失败: {}", e))?;
    let run = run.ok_or_else(|| format!("执行记录不存在: {}", task_id))?;
    let steps: Vec<ScadaOrchestrationRunStep> = sqlx::query_as::<_, ScadaOrchestrationRunStep>(
        sqlx::AssertSqlSafe(format!(
            "SELECT * FROM {}scada_orchestration_run_step WHERE run_id = $1 ORDER BY step_index ASC, id ASC",
            prefix
        )),
    )
    .bind(run.id)
    .fetch_all(&pool)
    .await
    .map_err(|e| format!("查询执行步骤失败: {}", e))?;
    let events: Vec<ScadaOrchestrationRunEvent> = sqlx::query_as::<_, ScadaOrchestrationRunEvent>(
        sqlx::AssertSqlSafe(format!(
            "SELECT * FROM {}scada_orchestration_run_event WHERE run_id = $1 ORDER BY seq ASC, id ASC",
            prefix
        )),
    )
    .bind(run.id)
    .fetch_all(&pool)
    .await
    .map_err(|e| format!("查询执行事件失败: {}", e))?;
    Ok(ScadaOrchestrationRunDetail { run, steps, events })
}

pub async fn cancel_run(task_id: &str) -> Result<ScadaOrchestrationRun, String> {
    let detail = get_run_detail(task_id).await?;
    let run = detail.run;
    let client = edge_client(run.edge_id).await?;
    let resp = client.cancel_task(task_id).await
        .map_err(|e| format!("EdgeCtrl 取消任务失败: {}", e))?;
    let status = resp.status.unwrap_or_else(|| "cancelled".to_string());
    let pool = wr_pool()?;
    let prefix = database::schema_prefix();
    sqlx::query_as::<_, ScadaOrchestrationRun>(sqlx::AssertSqlSafe(format!(
        r#"UPDATE {}scada_orchestration_run SET
            status = $2,
            finished_at = CASE WHEN $2 IN ('success','failed','cancelled','timeout') THEN NOW() ELSE finished_at END,
            updated_at = NOW()
        WHERE edge_id = $1 AND task_id = $3
        RETURNING *"#,
        prefix
    )))
    .bind(run.edge_id)
    .bind(&status)
    .bind(task_id)
    .fetch_optional(&pool)
    .await
    .map_err(|e| format!("更新取消状态失败: {}", e))?
    .ok_or_else(|| format!("执行记录不存在: {}", task_id))
}