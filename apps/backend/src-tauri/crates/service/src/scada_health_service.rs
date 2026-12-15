//! SCADA 心跳超时离线判定后台任务。
//!
//! 仅对 `scada_edge.last_heartbeat_at` 超时且当前非 offline 的边缘节点做离线标记，
//! 并级联标记其下设备 offline；使用事务级 advisory lock 保证多实例只有首个执行。

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tracing::{info, warn};

const WATCHDOG_LOCK_KEY: i64 = 7712001;

pub fn heartbeat_timeout_secs() -> i64 {
    std::env::var("SCADA_HEARTBEAT_TIMEOUT_SECS")
        .ok()
        .or_else(|| std::env::var("EDGE_HEARTBEAT_TIMEOUT_SECS").ok())
        .and_then(|s| s.trim().parse::<i64>().ok())
        .unwrap_or(90)
        .clamp(10, 86_400)
}

fn sweep_interval_secs() -> u64 {
    std::env::var("SCADA_HEARTBEAT_SWEEP_SECS")
        .ok()
        .and_then(|s| s.trim().parse::<u64>().ok())
        .unwrap_or(30)
        .clamp(5, 3_600)
}

/// 启动心跳超时离线判定后台任务（进程内只启动一次）。
pub fn spawn_heartbeat_watchdog() {
    static STARTED: AtomicBool = AtomicBool::new(false);
    if STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    tokio::spawn(async move {
        let period = Duration::from_secs(sweep_interval_secs());
        let mut ticker = tokio::time::interval(period);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            ticker.tick().await;
            if let Err(err) = sweep_all_tenants().await {
                warn!(error = %err, "SCADA 心跳离线判定失败");
            }
        }
    });
}

async fn sweep_all_tenants() -> Result<(), String> {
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
            if let Err(err) = sweep_tenant_once().await {
                warn!(schema = %label, error = %err, "租户 SCADA 心跳离线判定失败");
            }
        })
        .await;
    }
    Ok(())
}

/// 在单个租户 schema 内执行一次离线判定，返回 (离线边缘数, 离线设备数)。
pub async fn sweep_tenant_once() -> Result<(u64, u64), String> {
    let pool = database::get_write_pool().map_err(|err| format!("数据库连接失败: {}", err))?;
    let prefix = database::schema_prefix();
    let timeout_secs = heartbeat_timeout_secs() as f64;
    let mut tx = pool
        .begin()
        .await
        .map_err(|err| format!("开启事务失败: {}", err))?;
    let got_lock: bool = sqlx::query_scalar("SELECT pg_try_advisory_xact_lock($1)")
        .bind(WATCHDOG_LOCK_KEY)
        .fetch_one(&mut *tx)
        .await
        .map_err(|err| format!("获取离线判定锁失败: {}", err))?;
    if !got_lock {
        let _ = tx.rollback().await;
        return Ok((0, 0));
    }
    let offline_edges: Vec<i64> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        r#"UPDATE {}scada_edge
        SET runtime_status = 'offline',
            last_error = CASE WHEN last_error IS NULL OR last_error = '' THEN '心跳超时' ELSE last_error END,
            updated_at = NOW()
        WHERE deleted = 0 AND enabled = 1 AND last_heartbeat_at IS NOT NULL
          AND last_heartbeat_at < NOW() - make_interval(secs => $1)
          AND COALESCE(runtime_status, 'unknown') <> 'offline'
        RETURNING id"#,
        prefix
    )))
    .bind(timeout_secs)
    .fetch_all(&mut *tx)
    .await
    .map_err(|err| format!("标记离线边缘失败: {}", err))?;
    let mut offline_devices: u64 = 0;
    if !offline_edges.is_empty() {
        let ids: Vec<i64> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            r#"UPDATE {}scada_device
            SET status = 'offline', last_offline_at = NOW(),
                last_error = CASE WHEN last_error IS NULL OR last_error = '' THEN '所属边缘节点心跳超时' ELSE last_error END,
                updated_at = NOW()
            WHERE deleted = 0 AND edge_id = ANY($1) AND COALESCE(status, 'unknown') <> 'offline'
            RETURNING id"#,
            prefix
        )))
        .bind(&offline_edges)
        .fetch_all(&mut *tx)
        .await
        .map_err(|err| format!("标记离线设备失败: {}", err))?;
        offline_devices = ids.len() as u64;
    }
    tx.commit().await.map_err(|err| format!("提交离线判定事务失败: {}", err))?;
    if !offline_edges.is_empty() {
        info!(edges = offline_edges.len(), devices = offline_devices, "SCADA 心跳超时离线判定完成");
    }
    Ok((offline_edges.len() as u64, offline_devices))
}