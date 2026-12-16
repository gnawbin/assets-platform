//! SCADA 后台维护：按保留期清理 ingest 批次、同步日志、已恢复告警。
//!
//! 使用事务级 advisory lock 保证多实例只有一个实例执行清理。

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tracing::{info, warn};

const MAINTENANCE_LOCK_KEY: i64 = 7712002;

fn env_days(name: &str, default: i64) -> i64 {
    std::env::var(name)
        .ok()
        .and_then(|s| s.trim().parse::<i64>().ok())
        .unwrap_or(default)
        .clamp(1, 3650)
}

fn maintenance_interval_secs() -> u64 {
    std::env::var("SCADA_MAINTENANCE_INTERVAL_SECS")
        .ok()
        .and_then(|s| s.trim().parse::<u64>().ok())
        .unwrap_or(3600)
        .clamp(60, 86_400)
}

/// 启动 SCADA 后台维护任务（进程内只启动一次）。
pub fn spawn_maintenance_worker() {
    static STARTED: AtomicBool = AtomicBool::new(false);
    if STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    tokio::spawn(async move {
        let period = Duration::from_secs(maintenance_interval_secs());
        let mut ticker = tokio::time::interval(period);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            ticker.tick().await;
            if let Err(err) = cleanup_all_tenants().await {
                warn!(error = %err, "SCADA 后台维护清理失败");
            }
        }
    });
}

async fn cleanup_all_tenants() -> Result<(), String> {
    let pool = database::get_write_pool().map_err(|err| format!("数据库连接失败: {}", err))?;
    let schemas: Vec<String> = sqlx::query_scalar(
        "SELECT schema_name FROM public.sys_tenant WHERE enable = true AND schema_name IS NOT NULL",
    )
    .fetch_all(&pool)
    .await
    .map_err(|err| format!("读取租户列表失败: {}", err))?;
    for schema in schemas {
        let label = schema.clone();
        database::with_schema(schema, async move {
            if let Err(err) = cleanup_tenant_once().await {
                warn!(schema = %label, error = %err, "租户 SCADA 后台维护清理失败");
            }
        })
        .await;
    }
    Ok(())
}

/// 在单个租户 schema 内执行一次清理，返回 (批次, 同步日志, 告警) 删除行数。
pub async fn cleanup_tenant_once() -> Result<(u64, u64, u64), String> {
    let pool = database::get_write_pool().map_err(|err| format!("数据库连接失败: {}", err))?;
    let prefix = database::schema_prefix();
    // make_interval(days => int) 的 days 是 int4，不能绑 f64（double precision 没有到 int 的隐式转换，
    // 会报 `function make_interval(days => double precision) does not exist`）；
    // env_days 已 clamp 到 1..=3650，转 i32 安全。
    let batch_days = env_days("SCADA_RETENTION_INGEST_BATCH_DAYS", 7) as i32;
    let sync_days = env_days("SCADA_RETENTION_SYNC_LOG_DAYS", 90) as i32;
    let alarm_days = env_days("SCADA_RETENTION_ALARM_DAYS", 180) as i32;
    let mut tx = pool
        .begin()
        .await
        .map_err(|err| format!("开启事务失败: {}", err))?;
    let got_lock: bool = sqlx::query_scalar("SELECT pg_try_advisory_xact_lock($1)")
        .bind(MAINTENANCE_LOCK_KEY)
        .fetch_one(&mut *tx)
        .await
        .map_err(|err| format!("获取维护清理锁失败: {}", err))?;
    if !got_lock {
        let _ = tx.rollback().await;
        return Ok((0, 0, 0));
    }
    let batches = sqlx::query(sqlx::AssertSqlSafe(format!(
        "DELETE FROM {}scada_edge_ingest_batch WHERE received_at < NOW() - make_interval(days => $1)",
        prefix
    )))
    .bind(batch_days)
    .execute(&mut *tx)
    .await
    .map_err(|err| format!("清理 ingest 批次失败: {}", err))?
    .rows_affected();
    let sync_logs = sqlx::query(sqlx::AssertSqlSafe(format!(
        "DELETE FROM {}scada_edge_sync_log WHERE created_at < NOW() - make_interval(days => $1)",
        prefix
    )))
    .bind(sync_days)
    .execute(&mut *tx)
    .await
    .map_err(|err| format!("清理同步日志失败: {}", err))?
    .rows_affected();
    let alarms = sqlx::query(sqlx::AssertSqlSafe(format!(
        "DELETE FROM {}scada_edge_alarm WHERE state = 'recovered' AND COALESCE(recovered_at, occurred_at) < NOW() - make_interval(days => $1)",
        prefix
    )))
    .bind(alarm_days)
    .execute(&mut *tx)
    .await
    .map_err(|err| format!("清理已恢复告警失败: {}", err))?
    .rows_affected();
    tx.commit().await.map_err(|err| format!("提交维护清理事务失败: {}", err))?;
    if batches > 0 || sync_logs > 0 || alarms > 0 {
        info!(batches, sync_logs, alarms, "SCADA 后台维护清理完成");
    }
    Ok((batches, sync_logs, alarms))
}