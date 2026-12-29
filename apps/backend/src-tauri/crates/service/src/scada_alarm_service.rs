//! SCADA 告警查询（由 EdgeCtrl ingest 推送落 `scada_edge_alarm`）。

use database::models::ScadaEdgeAlarm;

pub async fn list_alarms(
    edge_id: Option<i64>,
    device_id: Option<i64>,
    state: Option<String>,
    level: Option<String>,
    limit: Option<i64>,
) -> Result<Vec<ScadaEdgeAlarm>, String> {
    let pool = database::get_read_pool().map_err(|e| format!("获取数据库连接失败: {}", e))?;
    let prefix = database::schema_prefix();
    let sql = format!(
        "SELECT * FROM {}scada_edge_alarm WHERE ($1::BIGINT IS NULL OR edge_id = $1) AND ($2::BIGINT IS NULL OR device_id = $2) AND ($3::VARCHAR IS NULL OR state = $3) AND ($4::VARCHAR IS NULL OR level = $4) ORDER BY occurred_at DESC LIMIT $5",
        prefix
    );
    sqlx::query_as::<_, ScadaEdgeAlarm>(sqlx::AssertSqlSafe(sql))
        .bind(edge_id)
        .bind(device_id)
        .bind(state)
        .bind(level)
        .bind(limit.unwrap_or(100).clamp(1, 500))
        .fetch_all(&pool)
        .await
        .map_err(|e| format!("查询告警失败: {}", e))
}