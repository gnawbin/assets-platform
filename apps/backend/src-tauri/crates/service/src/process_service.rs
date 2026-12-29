//! 流程管理 Service
//!
//! 提供资产领用、归还、调拨、维修、报废、采购的 CRUD 操作。
//! 遵循分层架构，所有业务逻辑在此实现。

use database;
use database::models::{
    AssetPurchase, AssetReceive, AssetRepair, AssetReturn, AssetScrap, AssetTransfer,
};
use utils::snowflake::next_id;
use serde::{Deserialize, Serialize};
use tracing::{error, info};

// ======================== 领用管理 ========================

#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct AssetReceiveInput {
    #[serde(deserialize_with = "database::models::i64_from_string")]
    pub asset_id: i64,
    #[serde(deserialize_with = "database::models::i64_from_string")]
    pub user_id: i64,
    #[serde(deserialize_with = "database::models::i64_from_string")]
    pub department_id: i64,
    pub receive_date: String,
    pub reason: String,
    /// 状态小码：对应 SMALLINT 列，必须用 i16（sqlx 把 i8 映射成 PG 的 "char"）
    pub status: Option<i16>,
}

#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct AssetReceiveUpdateInput {
    #[serde(deserialize_with = "database::models::i64_from_string")]
    pub asset_id: i64,
    #[serde(deserialize_with = "database::models::i64_from_string")]
    pub user_id: i64,
    #[serde(deserialize_with = "database::models::i64_from_string")]
    pub department_id: i64,
    pub receive_date: String,
    pub reason: String,
    pub status: Option<i16>,
}

/// 领用记录列表视图（列表展示用：雪花 ID 列替换为可读名称）
#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct AssetReceiveView {
    #[serde(serialize_with = "database::models::i64_to_string")]
    pub id: i64,
    pub receive_no: String,
    #[serde(serialize_with = "database::models::i64_to_string")]
    pub asset_id: i64,
    /// 资产名称（LEFT JOIN assets；缺失为空串）
    pub asset_name: String,
    #[serde(serialize_with = "database::models::i64_to_string")]
    pub user_id: i64,
    /// 领用人姓名（LEFT JOIN public.sys_user）
    pub user_name: String,
    #[serde(serialize_with = "database::models::i64_to_string")]
    pub department_id: i64,
    /// 领用部门名称（LEFT JOIN public.sys_department）
    pub department_name: String,
    pub receive_date: chrono::DateTime<chrono::Utc>,
    pub reason: String,
    pub status: i16,
    #[serde(serialize_with = "database::models::opt_i64_to_string")]
    pub approve_by: Option<i64>,
    pub approve_time: Option<chrono::DateTime<chrono::Utc>>,
    pub approve_remark: Option<String>,
    #[serde(serialize_with = "database::models::opt_i64_to_string")]
    pub created_by: Option<i64>,
    pub created_at: Option<chrono::DateTime<chrono::Utc>>,
    #[serde(serialize_with = "database::models::opt_i64_to_string")]
    pub updated_by: Option<i64>,
    pub updated_at: Option<chrono::DateTime<chrono::Utc>>,
    pub deleted: i16,
}

/// 领用记录列表 SQL（带 资产名称 / 领用人 / 领用部门 的 LEFT JOIN）
fn receives_view_sql(prefix: &str) -> String {
    format!(
        r#"
SELECT
    r.id, r.receive_no, r.asset_id,
    COALESCE(a.asset_name, '') AS asset_name,
    r.user_id,
    COALESCE(NULLIF(u.real_name, ''), u.username, '') AS user_name,
    r.department_id,
    COALESCE(d.department_name, '') AS department_name,
    r.receive_date, r.reason, r.status,
    r.approve_by, r.approve_time, r.approve_remark,
    r.created_by, r.created_at, r.updated_by, r.updated_at, r.deleted
FROM {}asset_receive r
LEFT JOIN {}assets a ON a.id = r.asset_id AND (a.deleted IS NULL OR a.deleted = 0)
LEFT JOIN public.sys_user u ON u.id = r.user_id AND (u.deleted IS NULL OR u.deleted = 0)
LEFT JOIN public.sys_department d ON d.id = r.department_id AND (d.deleted IS NULL OR d.deleted = 0)
WHERE r.deleted = 0
ORDER BY r.created_at DESC
"#,
        prefix, prefix
    )
}

/// 获取所有领用记录（带 资产名称 / 领用人 / 领用部门 可读字段）
pub async fn get_receives() -> Result<Vec<AssetReceiveView>, String> {
    let pool = database::get_read_pool().map_err(|e| format!("获取数据库连接失败: {}", e))?;

    let prefix = database::schema_prefix();
    let sql = receives_view_sql(&prefix);
    let rows = sqlx::query_as::<_, AssetReceiveView>(sqlx::AssertSqlSafe(sql))
        .fetch_all(&pool)
        .await
        .map_err(|e| {
            error!("查询领用记录失败: {}", e);
            format!("查询领用记录失败: {}", e)
        })?;

    let count = rows.len();
    info!("查询领用记录成功: 共 {} 条", count);
    Ok(rows)
}

/// 新增领用记录
pub async fn insert_receive(input: AssetReceiveInput) -> Result<AssetReceive, String> {
    let pool = database::get_write_pool().map_err(|e| format!("获取数据库连接失败: {}", e))?;
    let id = next_id() as i64;
    let receive_no = format!("RECV-{}", id);

    info!(
        "新增领用记录: asset_id={}, user_id={}",
        input.asset_id, input.user_id
    );

    let prefix = database::schema_prefix();
    let sql = format!(
        r#"
        INSERT INTO {}asset_receive (id, receive_no, asset_id, user_id, department_id, receive_date, reason, status, created_by, created_at, updated_by, updated_at, deleted)
        VALUES ($1, $2, $3, $4, $5, $6::timestamptz, $7, $8, $9, NOW(), $9, NOW(), 0)
        RETURNING id, receive_no, asset_id, user_id, department_id, receive_date, reason, status, approve_by, approve_time, approve_remark, created_by, created_at, updated_by, updated_at, deleted
        "#,
        prefix
    );
    let row = sqlx::query_as::<_, AssetReceive>(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind(&receive_no)
        .bind(input.asset_id)
        .bind(input.user_id)
        .bind(input.department_id)
        .bind(&input.receive_date)
        .bind(&input.reason)
        .bind(input.status.unwrap_or(0))
        .bind(1i64)
        .fetch_one(&pool)
        .await
        .map_err(|e| {
            error!("新增领用记录失败: {}", e);
            format!("新增领用记录失败: {}", e)
        })?;

    info!(
        "新增领用记录成功: id={}, receive_no={}",
        row.id, row.receive_no
    );
    Ok(row)
}

/// 更新领用记录
pub async fn update_receive(
    id: i64,
    input: AssetReceiveUpdateInput,
) -> Result<AssetReceive, String> {
    let pool = database::get_write_pool().map_err(|e| format!("获取数据库连接失败: {}", e))?;

    info!("更新领用记录: id={}", id);

    let prefix = database::schema_prefix();
    let sql = format!(
        r#"
        UPDATE {}asset_receive SET
            asset_id = $2, user_id = $3, department_id = $4,
            receive_date = $5::timestamptz, reason = $6, status = $7,
            updated_by = $8, updated_at = NOW()
        WHERE id = $1 AND deleted = 0
        RETURNING id, receive_no, asset_id, user_id, department_id, receive_date, reason, status, approve_by, approve_time, approve_remark, created_by, created_at, updated_by, updated_at, deleted
        "#,
        prefix
    );
    let row = sqlx::query_as::<_, AssetReceive>(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind(input.asset_id)
        .bind(input.user_id)
        .bind(input.department_id)
        .bind(&input.receive_date)
        .bind(&input.reason)
        .bind(input.status.unwrap_or(0))
        .bind(1i64)
        .fetch_one(&pool)
        .await
        .map_err(|e| {
            error!("更新领用记录失败: id={}, error={}", id, e);
            format!("更新领用记录失败: {}", e)
        })?;

    info!("更新领用记录成功: id={}", id);
    Ok(row)
}

/// 删除领用记录（软删除）
pub async fn delete_receive(id: i64) -> Result<(), String> {
    let pool = database::get_write_pool().map_err(|e| format!("获取数据库连接失败: {}", e))?;

    info!("删除领用记录: id={}", id);

    let prefix = database::schema_prefix();
    let sql = format!(
        "UPDATE {}asset_receive SET deleted = 1, updated_at = NOW() WHERE id = $1",
        prefix
    );
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .execute(&pool)
        .await
        .map_err(|e| {
            error!("删除领用记录失败: id={}, error={}", id, e);
            format!("删除领用记录失败: {}", e)
        })?;

    info!("删除领用记录成功: id={}", id);
    Ok(())
}

// ======================== 归还管理 ========================

#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct AssetReturnInput {
    /// 关联领用单 ID：前端不再手填；缺省时按「同资产 + 同归还人」自动匹配最近一条领用单，
    /// 匹配不到记 0（未关联，列 NOT NULL 不变更表结构）
    #[serde(
        default,
        deserialize_with = "database::models::opt_i64_from_string"
    )]
    pub receive_id: Option<i64>,
    #[serde(deserialize_with = "database::models::i64_from_string")]
    pub asset_id: i64,
    #[serde(deserialize_with = "database::models::i64_from_string")]
    pub user_id: i64,
    pub return_date: String,
    pub asset_status: Option<i16>,
    pub remark: Option<String>,
    #[serde(deserialize_with = "database::models::i64_from_string")]
    pub confirm_by: i64,
    pub confirm_time: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct AssetReturnUpdateInput {
    /// 不传（或 <= 0）时保留原有关联的领用单 ID
    #[serde(
        default,
        deserialize_with = "database::models::opt_i64_from_string"
    )]
    pub receive_id: Option<i64>,
    #[serde(deserialize_with = "database::models::i64_from_string")]
    pub asset_id: i64,
    #[serde(deserialize_with = "database::models::i64_from_string")]
    pub user_id: i64,
    pub return_date: String,
    pub asset_status: Option<i16>,
    pub remark: Option<String>,
    #[serde(deserialize_with = "database::models::i64_from_string")]
    pub confirm_by: i64,
    pub confirm_time: String,
}

/// 归还记录列表视图
///
/// 仅用于列表展示：在 `AssetReturn` 基础上由 LEFT JOIN 带出可读字段，
/// 避免前端直接暴露雪花 ID（领用ID / 资产ID / 用户ID）。
/// 新增/更新仍返回原始 `AssetReturn`（`RETURNING` 列与模型一一对应）。
#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct AssetReturnView {
    #[serde(serialize_with = "database::models::i64_to_string")]
    pub id: i64,
    pub return_no: String,
    #[serde(serialize_with = "database::models::i64_to_string")]
    pub receive_id: i64,
    /// 领用编号（LEFT JOIN asset_receive；关联缺失为空串）
    pub receive_no: String,
    #[serde(serialize_with = "database::models::i64_to_string")]
    pub asset_id: i64,
    /// 资产名称（LEFT JOIN assets；关联缺失为空串）
    pub asset_name: String,
    #[serde(serialize_with = "database::models::i64_to_string")]
    pub user_id: i64,
    /// 归还人姓名（LEFT JOIN public.sys_user：real_name 优先，退回 username）
    pub user_name: String,
    pub return_date: chrono::DateTime<chrono::Utc>,
    pub asset_status: i16,
    pub remark: Option<String>,
    #[serde(serialize_with = "database::models::i64_to_string")]
    pub confirm_by: i64,
    pub confirm_time: chrono::DateTime<chrono::Utc>,
    #[serde(serialize_with = "database::models::opt_i64_to_string")]
    pub created_by: Option<i64>,
    pub created_at: Option<chrono::DateTime<chrono::Utc>>,
    #[serde(serialize_with = "database::models::opt_i64_to_string")]
    pub updated_by: Option<i64>,
    pub updated_at: Option<chrono::DateTime<chrono::Utc>>,
    pub deleted: i16,
}

/// 归还记录列表 SQL（带 领用编号 / 资产名称 / 归还人 的 LEFT JOIN）
///
/// `prefix` 为租户 schema 前缀（如 `elco.`）；`public.sys_user` 为跨租户公共用户表。
fn returns_view_sql(prefix: &str) -> String {
    format!(
        r#"
SELECT
    r.id, r.return_no, r.receive_id,
    COALESCE(rc.receive_no, '') AS receive_no,
    r.asset_id,
    COALESCE(a.asset_name, '') AS asset_name,
    r.user_id,
    COALESCE(NULLIF(u.real_name, ''), u.username, '') AS user_name,
    r.return_date, r.asset_status, r.remark, r.confirm_by, r.confirm_time,
    r.created_by, r.created_at, r.updated_by, r.updated_at, r.deleted
FROM {}asset_return r
LEFT JOIN {}asset_receive rc ON rc.id = r.receive_id AND (rc.deleted IS NULL OR rc.deleted = 0)
LEFT JOIN {}assets a ON a.id = r.asset_id AND (a.deleted IS NULL OR a.deleted = 0)
LEFT JOIN public.sys_user u ON u.id = r.user_id AND (u.deleted IS NULL OR u.deleted = 0)
WHERE r.deleted = 0
ORDER BY r.created_at DESC
"#,
        prefix, prefix, prefix
    )
}

/// 自动匹配领用单：取该资产 + 该归还人最近一条未删除的领用记录；找不到返回 0（未关联）
async fn resolve_receive_id(
    pool: &sqlx::PgPool,
    asset_id: i64,
    user_id: i64,
) -> Result<i64, String> {
    let prefix = database::schema_prefix();
    let sql = format!(
        "SELECT id FROM {}asset_receive \
         WHERE asset_id = $1 AND user_id = $2 AND (deleted IS NULL OR deleted = 0) \
         ORDER BY created_at DESC NULLS LAST, id DESC LIMIT 1",
        prefix
    );
    let found = sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(sql))
        .bind(asset_id)
        .bind(user_id)
        .fetch_optional(pool)
        .await
        .map_err(|e| {
            error!(
                "匹配领用单失败: asset_id={}, user_id={}, error={}",
                asset_id, user_id, e
            );
            format!("匹配领用单失败: {}", e)
        })?;

    Ok(found.unwrap_or(0))
}

/// 获取所有归还记录（带 领用编号 / 资产名称 / 归还人姓名 可读字段）
pub async fn get_returns() -> Result<Vec<AssetReturnView>, String> {
    let pool = database::get_read_pool().map_err(|e| format!("获取数据库连接失败: {}", e))?;

    let prefix = database::schema_prefix();
    let sql = returns_view_sql(&prefix);
    let rows = sqlx::query_as::<_, AssetReturnView>(sqlx::AssertSqlSafe(sql))
        .fetch_all(&pool)
        .await
        .map_err(|e| {
            error!("查询归还记录失败: {}", e);
            format!("查询归还记录失败: {}", e)
        })?;

    let count = rows.len();
    info!("查询归还记录成功: 共 {} 条", count);
    Ok(rows)
}

/// 新增归还记录
pub async fn insert_return(input: AssetReturnInput) -> Result<AssetReturn, String> {
    let pool = database::get_write_pool().map_err(|e| format!("获取数据库连接失败: {}", e))?;
    let id = next_id() as i64;
    let return_no = format!("RET-{}", id);

    // 前端不再手填「领用ID」：未传/<=0 时按 同资产 + 同归还人 自动匹配最近一条领用单，匹配不到记 0
    let receive_id = match input.receive_id {
        Some(v) if v > 0 => v,
        _ => resolve_receive_id(&pool, input.asset_id, input.user_id).await?,
    };

    info!(
        "新增归还记录: asset_id={}, user_id={}, receive_id={}",
        input.asset_id, input.user_id, receive_id
    );

    let prefix = database::schema_prefix();
    let sql = format!(
        r#"
        INSERT INTO {}asset_return (id, return_no, receive_id, asset_id, user_id, return_date, asset_status, remark, confirm_by, confirm_time, created_by, created_at, updated_by, updated_at, deleted)
        VALUES ($1, $2, $3, $4, $5, $6::timestamptz, $7, $8, $9, $10::timestamptz, $11, NOW(), $11, NOW(), 0)
        RETURNING id, return_no, receive_id, asset_id, user_id, return_date, asset_status, remark, confirm_by, confirm_time, created_by, created_at, updated_by, updated_at, deleted
        "#,
        prefix
    );
    let row = sqlx::query_as::<_, AssetReturn>(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind(&return_no)
        .bind(receive_id)
        .bind(input.asset_id)
        .bind(input.user_id)
        .bind(&input.return_date)
        .bind(input.asset_status.unwrap_or(0))
        .bind(&input.remark)
        .bind(input.confirm_by)
        .bind(&input.confirm_time)
        .bind(1i64)
        .fetch_one(&pool)
        .await
        .map_err(|e| {
            error!("新增归还记录失败: {}", e);
            format!("新增归还记录失败: {}", e)
        })?;

    info!(
        "新增归还记录成功: id={}, return_no={}",
        row.id, row.return_no
    );
    Ok(row)
}

/// 更新归还记录
pub async fn update_return(id: i64, input: AssetReturnUpdateInput) -> Result<AssetReturn, String> {
    let pool = database::get_write_pool().map_err(|e| format!("获取数据库连接失败: {}", e))?;

    info!("更新归还记录: id={}", id);

    let prefix = database::schema_prefix();
    let sql = format!(
        r#"
        UPDATE {}asset_return SET
            receive_id = COALESCE(NULLIF($2, 0), receive_id), asset_id = $3, user_id = $4,
            return_date = $5::timestamptz, asset_status = $6, remark = $7,
            confirm_by = $8, confirm_time = $9::timestamptz,
            updated_by = $10, updated_at = NOW()
        WHERE id = $1 AND deleted = 0
        RETURNING id, return_no, receive_id, asset_id, user_id, return_date, asset_status, remark, confirm_by, confirm_time, created_by, created_at, updated_by, updated_at, deleted
        "#,
        prefix
    );
    let row = sqlx::query_as::<_, AssetReturn>(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind(input.receive_id)
        .bind(input.asset_id)
        .bind(input.user_id)
        .bind(&input.return_date)
        .bind(input.asset_status.unwrap_or(0))
        .bind(&input.remark)
        .bind(input.confirm_by)
        .bind(&input.confirm_time)
        .bind(1i64)
        .fetch_one(&pool)
        .await
        .map_err(|e| {
            error!("更新归还记录失败: id={}, error={}", id, e);
            format!("更新归还记录失败: {}", e)
        })?;

    info!("更新归还记录成功: id={}", id);
    Ok(row)
}

/// 删除归还记录（软删除）
pub async fn delete_return(id: i64) -> Result<(), String> {
    let pool = database::get_write_pool().map_err(|e| format!("获取数据库连接失败: {}", e))?;

    info!("删除归还记录: id={}", id);

    let prefix = database::schema_prefix();
    let sql = format!(
        "UPDATE {}asset_return SET deleted = 1, updated_at = NOW() WHERE id = $1",
        prefix
    );
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .execute(&pool)
        .await
        .map_err(|e| {
            error!("删除归还记录失败: id={}, error={}", id, e);
            format!("删除归还记录失败: {}", e)
        })?;

    info!("删除归还记录成功: id={}", id);
    Ok(())
}

// ======================== 调拨管理 ========================

#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct AssetTransferInput {
    #[serde(deserialize_with = "database::models::i64_from_string")]
    pub asset_id: i64,
    #[serde(deserialize_with = "database::models::i64_from_string")]
    pub out_dept_id: i64,
    #[serde(deserialize_with = "database::models::i64_from_string")]
    pub in_dept_id: i64,
    #[serde(deserialize_with = "database::models::i64_from_string")]
    pub out_user_id: i64,
    #[serde(deserialize_with = "database::models::i64_from_string")]
    pub in_user_id: i64,
    pub transfer_date: String,
    pub reason: String,
    pub status: Option<i16>,
}

#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct AssetTransferUpdateInput {
    #[serde(deserialize_with = "database::models::i64_from_string")]
    pub asset_id: i64,
    #[serde(deserialize_with = "database::models::i64_from_string")]
    pub out_dept_id: i64,
    #[serde(deserialize_with = "database::models::i64_from_string")]
    pub in_dept_id: i64,
    #[serde(deserialize_with = "database::models::i64_from_string")]
    pub out_user_id: i64,
    #[serde(deserialize_with = "database::models::i64_from_string")]
    pub in_user_id: i64,
    pub transfer_date: String,
    pub reason: String,
    pub status: Option<i16>,
}

/// 调拨记录列表视图（列表展示用：雪花 ID 列替换为可读名称）
#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct AssetTransferView {
    #[serde(serialize_with = "database::models::i64_to_string")]
    pub id: i64,
    pub transfer_no: String,
    #[serde(serialize_with = "database::models::i64_to_string")]
    pub asset_id: i64,
    /// 资产名称（LEFT JOIN assets）
    pub asset_name: String,
    #[serde(serialize_with = "database::models::i64_to_string")]
    pub out_dept_id: i64,
    /// 调出部门名称（LEFT JOIN public.sys_department）
    pub out_dept_name: String,
    #[serde(serialize_with = "database::models::i64_to_string")]
    pub in_dept_id: i64,
    /// 调入部门名称（LEFT JOIN public.sys_department）
    pub in_dept_name: String,
    #[serde(serialize_with = "database::models::i64_to_string")]
    pub out_user_id: i64,
    /// 调出人姓名（LEFT JOIN public.sys_user）
    pub out_user_name: String,
    #[serde(serialize_with = "database::models::i64_to_string")]
    pub in_user_id: i64,
    /// 调入人姓名（LEFT JOIN public.sys_user）
    pub in_user_name: String,
    pub transfer_date: chrono::DateTime<chrono::Utc>,
    pub reason: String,
    pub status: i16,
    #[serde(serialize_with = "database::models::opt_i64_to_string")]
    pub approve_by: Option<i64>,
    pub approve_time: Option<chrono::DateTime<chrono::Utc>>,
    #[serde(serialize_with = "database::models::opt_i64_to_string")]
    pub created_by: Option<i64>,
    pub created_at: Option<chrono::DateTime<chrono::Utc>>,
    #[serde(serialize_with = "database::models::opt_i64_to_string")]
    pub updated_by: Option<i64>,
    pub updated_at: Option<chrono::DateTime<chrono::Utc>>,
    pub deleted: i16,
}

/// 调拨记录列表 SQL（带 资产名称 / 调出调入部门 / 调出调入人 的 LEFT JOIN）
fn transfers_view_sql(prefix: &str) -> String {
    format!(
        r#"
SELECT
    t.id, t.transfer_no, t.asset_id,
    COALESCE(a.asset_name, '') AS asset_name,
    t.out_dept_id, COALESCE(d_out.department_name, '') AS out_dept_name,
    t.in_dept_id, COALESCE(d_in.department_name, '') AS in_dept_name,
    t.out_user_id, COALESCE(NULLIF(u_out.real_name, ''), u_out.username, '') AS out_user_name,
    t.in_user_id, COALESCE(NULLIF(u_in.real_name, ''), u_in.username, '') AS in_user_name,
    t.transfer_date, t.reason, t.status, t.approve_by, t.approve_time,
    t.created_by, t.created_at, t.updated_by, t.updated_at, t.deleted
FROM {}asset_transfer t
LEFT JOIN {}assets a ON a.id = t.asset_id AND (a.deleted IS NULL OR a.deleted = 0)
LEFT JOIN public.sys_department d_out ON d_out.id = t.out_dept_id AND (d_out.deleted IS NULL OR d_out.deleted = 0)
LEFT JOIN public.sys_department d_in ON d_in.id = t.in_dept_id AND (d_in.deleted IS NULL OR d_in.deleted = 0)
LEFT JOIN public.sys_user u_out ON u_out.id = t.out_user_id AND (u_out.deleted IS NULL OR u_out.deleted = 0)
LEFT JOIN public.sys_user u_in ON u_in.id = t.in_user_id AND (u_in.deleted IS NULL OR u_in.deleted = 0)
WHERE t.deleted = 0
ORDER BY t.created_at DESC
"#,
        prefix, prefix
    )
}

/// 获取所有调拨记录（带 资产名称 / 调出调入部门 / 调出调入人 可读字段）
pub async fn get_transfers() -> Result<Vec<AssetTransferView>, String> {
    let pool = database::get_read_pool().map_err(|e| format!("获取数据库连接失败: {}", e))?;

    let prefix = database::schema_prefix();
    let sql = transfers_view_sql(&prefix);
    let rows = sqlx::query_as::<_, AssetTransferView>(sqlx::AssertSqlSafe(sql))
        .fetch_all(&pool)
        .await
        .map_err(|e| {
            error!("查询调拨记录失败: {}", e);
            format!("查询调拨记录失败: {}", e)
        })?;

    let count = rows.len();
    info!("查询调拨记录成功: 共 {} 条", count);
    Ok(rows)
}

/// 新增调拨记录
pub async fn insert_transfer(input: AssetTransferInput) -> Result<AssetTransfer, String> {
    let pool = database::get_write_pool().map_err(|e| format!("获取数据库连接失败: {}", e))?;
    let id = next_id() as i64;
    let transfer_no = format!("TRSF-{}", id);

    info!("新增调拨记录: asset_id={}", input.asset_id);

    let prefix = database::schema_prefix();
    let sql = format!(
        r#"
        INSERT INTO {}asset_transfer (id, transfer_no, asset_id, out_dept_id, in_dept_id, out_user_id, in_user_id, transfer_date, reason, status, created_by, created_at, updated_by, updated_at, deleted)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8::timestamptz, $9, $10, $11, NOW(), $11, NOW(), 0)
        RETURNING id, transfer_no, asset_id, out_dept_id, in_dept_id, out_user_id, in_user_id, transfer_date, reason, status, approve_by, approve_time, created_by, created_at, updated_by, updated_at, deleted
        "#,
        prefix
    );
    let row = sqlx::query_as::<_, AssetTransfer>(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind(&transfer_no)
        .bind(input.asset_id)
        .bind(input.out_dept_id)
        .bind(input.in_dept_id)
        .bind(input.out_user_id)
        .bind(input.in_user_id)
        .bind(&input.transfer_date)
        .bind(&input.reason)
        .bind(input.status.unwrap_or(0))
        .bind(1i64)
        .fetch_one(&pool)
        .await
        .map_err(|e| {
            error!("新增调拨记录失败: {}", e);
            format!("新增调拨记录失败: {}", e)
        })?;

    info!(
        "新增调拨记录成功: id={}, transfer_no={}",
        row.id, row.transfer_no
    );
    Ok(row)
}

/// 更新调拨记录
pub async fn update_transfer(
    id: i64,
    input: AssetTransferUpdateInput,
) -> Result<AssetTransfer, String> {
    let pool = database::get_write_pool().map_err(|e| format!("获取数据库连接失败: {}", e))?;

    info!("更新调拨记录: id={}", id);

    let prefix = database::schema_prefix();
    let sql = format!(
        r#"
        UPDATE {}asset_transfer SET
            asset_id = $2, out_dept_id = $3, in_dept_id = $4,
            out_user_id = $5, in_user_id = $6,
            transfer_date = $7::timestamptz, reason = $8, status = $9,
            updated_by = $10, updated_at = NOW()
        WHERE id = $1 AND deleted = 0
        RETURNING id, transfer_no, asset_id, out_dept_id, in_dept_id, out_user_id, in_user_id, transfer_date, reason, status, approve_by, approve_time, created_by, created_at, updated_by, updated_at, deleted
        "#,
        prefix
    );
    let row = sqlx::query_as::<_, AssetTransfer>(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind(input.asset_id)
        .bind(input.out_dept_id)
        .bind(input.in_dept_id)
        .bind(input.out_user_id)
        .bind(input.in_user_id)
        .bind(&input.transfer_date)
        .bind(&input.reason)
        .bind(input.status.unwrap_or(0))
        .bind(1i64)
        .fetch_one(&pool)
        .await
        .map_err(|e| {
            error!("更新调拨记录失败: id={}, error={}", id, e);
            format!("更新调拨记录失败: {}", e)
        })?;

    info!("更新调拨记录成功: id={}", id);
    Ok(row)
}

/// 删除调拨记录（软删除）
pub async fn delete_transfer(id: i64) -> Result<(), String> {
    let pool = database::get_write_pool().map_err(|e| format!("获取数据库连接失败: {}", e))?;

    info!("删除调拨记录: id={}", id);

    let prefix = database::schema_prefix();
    let sql = format!(
        "UPDATE {}asset_transfer SET deleted = 1, updated_at = NOW() WHERE id = $1",
        prefix
    );
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .execute(&pool)
        .await
        .map_err(|e| {
            error!("删除调拨记录失败: id={}, error={}", id, e);
            format!("删除调拨记录失败: {}", e)
        })?;

    info!("删除调拨记录成功: id={}", id);
    Ok(())
}

// ======================== 维修管理 ========================

#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct AssetRepairInput {
    #[serde(deserialize_with = "database::models::i64_from_string")]
    pub asset_id: i64,
    pub fault_desc: String,
    pub repair_desc: Option<String>,
    #[serde(default, deserialize_with = "database::models::opt_i64_from_string")]
    pub repair_user_id: Option<i64>,
    #[serde(default, deserialize_with = "database::models::opt_i64_from_string")]
    pub repair_dept_id: Option<i64>,
    pub repair_file_url: Option<String>,
    pub repair_type: Option<i16>,
    pub vendor: Option<String>,
    pub cost: Option<f64>,
    pub apply_date: String,
    pub repair_date: Option<String>,
    pub finish_date: Option<String>,
    pub status: Option<i16>,
}

#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct AssetRepairUpdateInput {
    #[serde(deserialize_with = "database::models::i64_from_string")]
    pub asset_id: i64,
    pub fault_desc: String,
    pub repair_desc: Option<String>,
    #[serde(default, deserialize_with = "database::models::opt_i64_from_string")]
    pub repair_user_id: Option<i64>,
    #[serde(default, deserialize_with = "database::models::opt_i64_from_string")]
    pub repair_dept_id: Option<i64>,
    pub repair_file_url: Option<String>,
    pub repair_type: Option<i16>,
    pub vendor: Option<String>,
    pub cost: Option<f64>,
    pub apply_date: String,
    pub repair_date: Option<String>,
    pub finish_date: Option<String>,
    pub status: Option<i16>,
}

/// 维修记录列表视图（列表展示用：雪花 ID 列替换为可读名称）
#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct AssetRepairView {
    #[serde(serialize_with = "database::models::i64_to_string")]
    pub id: i64,
    pub repair_no: String,
    #[serde(serialize_with = "database::models::i64_to_string")]
    pub asset_id: i64,
    /// 资产名称（LEFT JOIN assets）
    pub asset_name: String,
    pub fault_desc: String,
    pub repair_desc: Option<String>,
    #[serde(serialize_with = "database::models::opt_i64_to_string")]
    pub repair_user_id: Option<i64>,
    /// 维修人姓名（LEFT JOIN public.sys_user）
    pub repair_user_name: String,
    #[serde(serialize_with = "database::models::opt_i64_to_string")]
    pub repair_dept_id: Option<i64>,
    /// 维修部门名称（LEFT JOIN public.sys_department）
    pub repair_dept_name: String,
    pub repair_file_url: Option<String>,
    pub repair_type: i16,
    pub vendor: Option<String>,
    pub cost: Option<f64>,
    pub apply_date: chrono::DateTime<chrono::Utc>,
    pub repair_date: Option<chrono::DateTime<chrono::Utc>>,
    pub finish_date: Option<chrono::DateTime<chrono::Utc>>,
    pub status: i16,
    #[serde(serialize_with = "database::models::opt_i64_to_string")]
    pub created_by: Option<i64>,
    pub created_at: Option<chrono::DateTime<chrono::Utc>>,
    #[serde(serialize_with = "database::models::opt_i64_to_string")]
    pub updated_by: Option<i64>,
    pub updated_at: Option<chrono::DateTime<chrono::Utc>>,
    pub deleted: i16,
}

/// 维修记录列表 SQL（带 资产名称 / 维修人 / 维修部门 的 LEFT JOIN；`cost` 为 NUMERIC，需 ::float8 投影）
fn repairs_view_sql(prefix: &str) -> String {
    format!(
        r#"
SELECT
    r.id, r.repair_no, r.asset_id,
    COALESCE(a.asset_name, '') AS asset_name,
    r.fault_desc, r.repair_desc,
    r.repair_user_id, COALESCE(NULLIF(u.real_name, ''), u.username, '') AS repair_user_name,
    r.repair_dept_id, COALESCE(d.department_name, '') AS repair_dept_name,
    r.repair_file_url, r.repair_type, r.vendor,
    r.cost::float8 AS cost,
    r.apply_date, r.repair_date, r.finish_date, r.status,
    r.created_by, r.created_at, r.updated_by, r.updated_at, r.deleted
FROM {}asset_repair r
LEFT JOIN {}assets a ON a.id = r.asset_id AND (a.deleted IS NULL OR a.deleted = 0)
LEFT JOIN public.sys_user u ON u.id = r.repair_user_id AND (u.deleted IS NULL OR u.deleted = 0)
LEFT JOIN public.sys_department d ON d.id = r.repair_dept_id AND (d.deleted IS NULL OR d.deleted = 0)
WHERE r.deleted = 0
ORDER BY r.created_at DESC
"#,
        prefix, prefix
    )
}

/// 获取所有维修记录（带 资产名称 / 维修人 / 维修部门 可读字段）
pub async fn get_repairs() -> Result<Vec<AssetRepairView>, String> {
    let pool = database::get_read_pool().map_err(|e| format!("获取数据库连接失败: {}", e))?;

    let prefix = database::schema_prefix();
    let sql = repairs_view_sql(&prefix);
    let rows = sqlx::query_as::<_, AssetRepairView>(sqlx::AssertSqlSafe(sql))
        .fetch_all(&pool)
        .await
        .map_err(|e| {
            error!("查询维修记录失败: {}", e);
            format!("查询维修记录失败: {}", e)
        })?;

    let count = rows.len();
    info!("查询维修记录成功: 共 {} 条", count);
    Ok(rows)
}

/// 新增维修记录
pub async fn insert_repair(input: AssetRepairInput) -> Result<AssetRepair, String> {
    let pool = database::get_write_pool().map_err(|e| format!("获取数据库连接失败: {}", e))?;
    let id = next_id() as i64;
    let repair_no = format!("REPR-{}", id);

    info!("新增维修记录: asset_id={}", input.asset_id);

    let prefix = database::schema_prefix();
    let sql = format!(
        r#"
        INSERT INTO {}asset_repair (id, repair_no, asset_id, fault_desc, repair_desc, repair_user_id, repair_dept_id, repair_file_url, repair_type, vendor, cost, apply_date, repair_date, finish_date, status, created_by, created_at, updated_by, updated_at, deleted)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11::numeric, $12::timestamptz, $13::timestamptz, $14::timestamptz, $15, $16, NOW(), $16, NOW(), 0)
        RETURNING id, repair_no, asset_id, fault_desc, repair_desc, repair_user_id, repair_dept_id, repair_file_url, repair_type, vendor, cost::float8 AS cost, apply_date, repair_date, finish_date, status, created_by, created_at, updated_by, updated_at, deleted
        "#,
        prefix
    );
    let row = sqlx::query_as::<_, AssetRepair>(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind(&repair_no)
        .bind(input.asset_id)
        .bind(&input.fault_desc)
        .bind(&input.repair_desc)
        .bind(input.repair_user_id)
        .bind(input.repair_dept_id)
        .bind(&input.repair_file_url)
        .bind(input.repair_type.unwrap_or(0))
        .bind(&input.vendor)
        .bind(input.cost)
        .bind(&input.apply_date)
        .bind(&input.repair_date)
        .bind(&input.finish_date)
        .bind(input.status.unwrap_or(0))
        .bind(1i64)
        .fetch_one(&pool)
        .await
        .map_err(|e| {
            error!("新增维修记录失败: {}", e);
            format!("新增维修记录失败: {}", e)
        })?;

    info!(
        "新增维修记录成功: id={}, repair_no={}",
        row.id, row.repair_no
    );
    Ok(row)
}

/// 更新维修记录
pub async fn update_repair(id: i64, input: AssetRepairUpdateInput) -> Result<AssetRepair, String> {
    let pool = database::get_write_pool().map_err(|e| format!("获取数据库连接失败: {}", e))?;

    info!("更新维修记录: id={}", id);

    let prefix = database::schema_prefix();
    let sql = format!(
        r#"
        UPDATE {}asset_repair SET
            asset_id = $2, fault_desc = $3, repair_desc = $4,
            repair_user_id = $5, repair_dept_id = $6, repair_file_url = $7,
            repair_type = $8, vendor = $9, cost = $10::numeric,
            apply_date = $11::timestamptz, repair_date = $12::timestamptz,
            finish_date = $13::timestamptz, status = $14,
            updated_by = $15, updated_at = NOW()
        WHERE id = $1 AND deleted = 0
        RETURNING id, repair_no, asset_id, fault_desc, repair_desc, repair_user_id, repair_dept_id, repair_file_url, repair_type, vendor, cost::float8 AS cost, apply_date, repair_date, finish_date, status, created_by, created_at, updated_by, updated_at, deleted
        "#,
        prefix
    );
    let row = sqlx::query_as::<_, AssetRepair>(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind(input.asset_id)
        .bind(&input.fault_desc)
        .bind(&input.repair_desc)
        .bind(input.repair_user_id)
        .bind(input.repair_dept_id)
        .bind(&input.repair_file_url)
        .bind(input.repair_type.unwrap_or(0))
        .bind(&input.vendor)
        .bind(input.cost)
        .bind(&input.apply_date)
        .bind(&input.repair_date)
        .bind(&input.finish_date)
        .bind(input.status.unwrap_or(0))
        .bind(1i64)
        .fetch_one(&pool)
        .await
        .map_err(|e| {
            error!("更新维修记录失败: id={}, error={}", id, e);
            format!("更新维修记录失败: {}", e)
        })?;

    info!("更新维修记录成功: id={}", id);
    Ok(row)
}

/// 删除维修记录（软删除）
pub async fn delete_repair(id: i64) -> Result<(), String> {
    let pool = database::get_write_pool().map_err(|e| format!("获取数据库连接失败: {}", e))?;

    info!("删除维修记录: id={}", id);

    let prefix = database::schema_prefix();
    let sql = format!(
        "UPDATE {}asset_repair SET deleted = 1, updated_at = NOW() WHERE id = $1",
        prefix
    );
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .execute(&pool)
        .await
        .map_err(|e| {
            error!("删除维修记录失败: id={}, error={}", id, e);
            format!("删除维修记录失败: {}", e)
        })?;

    info!("删除维修记录成功: id={}", id);
    Ok(())
}

// ======================== 报废管理 ========================

#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct AssetScrapInput {
    #[serde(deserialize_with = "database::models::i64_from_string")]
    pub asset_id: i64,
    pub reason: String,
    pub scrap_date: String,
    pub status: Option<i16>,
    #[serde(default, deserialize_with = "database::models::opt_i64_from_string")]
    pub handle_user: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct AssetScrapUpdateInput {
    #[serde(deserialize_with = "database::models::i64_from_string")]
    pub asset_id: i64,
    pub reason: String,
    pub scrap_date: String,
    pub status: Option<i16>,
    #[serde(default, deserialize_with = "database::models::opt_i64_from_string")]
    pub handle_user: Option<i64>,
}

/// 报废记录列表视图（列表展示用：雪花 ID 列替换为可读名称）
#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct AssetScrapView {
    #[serde(serialize_with = "database::models::i64_to_string")]
    pub id: i64,
    pub scrap_no: String,
    #[serde(serialize_with = "database::models::i64_to_string")]
    pub asset_id: i64,
    /// 资产名称（LEFT JOIN assets）
    pub asset_name: String,
    pub reason: String,
    pub scrap_date: chrono::DateTime<chrono::Utc>,
    pub status: i16,
    #[serde(serialize_with = "database::models::opt_i64_to_string")]
    pub approve_by: Option<i64>,
    pub approve_time: Option<chrono::DateTime<chrono::Utc>>,
    #[serde(serialize_with = "database::models::opt_i64_to_string")]
    pub handle_user: Option<i64>,
    /// 处理人姓名（LEFT JOIN public.sys_user）
    pub handle_user_name: String,
    #[serde(serialize_with = "database::models::opt_i64_to_string")]
    pub created_by: Option<i64>,
    pub created_at: Option<chrono::DateTime<chrono::Utc>>,
    #[serde(serialize_with = "database::models::opt_i64_to_string")]
    pub updated_by: Option<i64>,
    pub updated_at: Option<chrono::DateTime<chrono::Utc>>,
    pub deleted: i16,
}

/// 报废记录列表 SQL（带 资产名称 / 处理人姓名 的 LEFT JOIN）
fn scraps_view_sql(prefix: &str) -> String {
    format!(
        r#"
SELECT
    s.id, s.scrap_no, s.asset_id,
    COALESCE(a.asset_name, '') AS asset_name,
    s.reason, s.scrap_date, s.status, s.approve_by, s.approve_time,
    s.handle_user,
    COALESCE(NULLIF(u.real_name, ''), u.username, '') AS handle_user_name,
    s.created_by, s.created_at, s.updated_by, s.updated_at, s.deleted
FROM {}asset_scrap s
LEFT JOIN {}assets a ON a.id = s.asset_id AND (a.deleted IS NULL OR a.deleted = 0)
LEFT JOIN public.sys_user u ON u.id = s.handle_user AND (u.deleted IS NULL OR u.deleted = 0)
WHERE s.deleted = 0
ORDER BY s.created_at DESC
"#,
        prefix, prefix
    )
}

/// 获取所有报废记录（带 资产名称 / 处理人姓名 可读字段）
pub async fn get_scraps() -> Result<Vec<AssetScrapView>, String> {
    let pool = database::get_read_pool().map_err(|e| format!("获取数据库连接失败: {}", e))?;

    let prefix = database::schema_prefix();
    let sql = scraps_view_sql(&prefix);
    let rows = sqlx::query_as::<_, AssetScrapView>(sqlx::AssertSqlSafe(sql))
        .fetch_all(&pool)
        .await
        .map_err(|e| {
            error!("查询报废记录失败: {}", e);
            format!("查询报废记录失败: {}", e)
        })?;

    let count = rows.len();
    info!("查询报废记录成功: 共 {} 条", count);
    Ok(rows)
}

/// 新增报废记录
pub async fn insert_scrap(input: AssetScrapInput) -> Result<AssetScrap, String> {
    let pool = database::get_write_pool().map_err(|e| format!("获取数据库连接失败: {}", e))?;
    let id = next_id() as i64;
    let scrap_no = format!("SCRP-{}", id);

    info!("新增报废记录: asset_id={}", input.asset_id);

    let prefix = database::schema_prefix();
    let sql = format!(
        r#"
        INSERT INTO {}asset_scrap (id, scrap_no, asset_id, reason, scrap_date, status, handle_user, created_by, created_at, updated_by, updated_at, deleted)
        VALUES ($1, $2, $3, $4, $5::timestamptz, $6, $7, $8, NOW(), $8, NOW(), 0)
        RETURNING id, scrap_no, asset_id, reason, scrap_date, status, approve_by, approve_time, handle_user, created_by, created_at, updated_by, updated_at, deleted
        "#,
        prefix
    );
    let row = sqlx::query_as::<_, AssetScrap>(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind(&scrap_no)
        .bind(input.asset_id)
        .bind(&input.reason)
        .bind(&input.scrap_date)
        .bind(input.status.unwrap_or(0))
        .bind(input.handle_user)
        .bind(1i64)
        .fetch_one(&pool)
        .await
        .map_err(|e| {
            error!("新增报废记录失败: {}", e);
            format!("新增报废记录失败: {}", e)
        })?;

    info!("新增报废记录成功: id={}, scrap_no={}", row.id, row.scrap_no);
    Ok(row)
}

/// 更新报废记录
pub async fn update_scrap(id: i64, input: AssetScrapUpdateInput) -> Result<AssetScrap, String> {
    let pool = database::get_write_pool().map_err(|e| format!("获取数据库连接失败: {}", e))?;

    info!("更新报废记录: id={}", id);

    let prefix = database::schema_prefix();
    let sql = format!(
        r#"
        UPDATE {}asset_scrap SET
            asset_id = $2, reason = $3, scrap_date = $4::timestamptz,
            status = $5, handle_user = $6,
            updated_by = $7, updated_at = NOW()
        WHERE id = $1 AND deleted = 0
        RETURNING id, scrap_no, asset_id, reason, scrap_date, status, approve_by, approve_time, handle_user, created_by, created_at, updated_by, updated_at, deleted
        "#,
        prefix
    );
    let row = sqlx::query_as::<_, AssetScrap>(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind(input.asset_id)
        .bind(&input.reason)
        .bind(&input.scrap_date)
        .bind(input.status.unwrap_or(0))
        .bind(input.handle_user)
        .bind(1i64)
        .fetch_one(&pool)
        .await
        .map_err(|e| {
            error!("更新报废记录失败: id={}, error={}", id, e);
            format!("更新报废记录失败: {}", e)
        })?;

    info!("更新报废记录成功: id={}", id);
    Ok(row)
}

/// 删除报废记录（软删除）
pub async fn delete_scrap(id: i64) -> Result<(), String> {
    let pool = database::get_write_pool().map_err(|e| format!("获取数据库连接失败: {}", e))?;

    info!("删除报废记录: id={}", id);

    let prefix = database::schema_prefix();
    let sql = format!(
        "UPDATE {}asset_scrap SET deleted = 1, updated_at = NOW() WHERE id = $1",
        prefix
    );
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .execute(&pool)
        .await
        .map_err(|e| {
            error!("删除报废记录失败: id={}, error={}", id, e);
            format!("删除报废记录失败: {}", e)
        })?;

    info!("删除报废记录成功: id={}", id);
    Ok(())
}

// ======================== 采购管理 ========================

#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct AssetPurchaseInput {
    pub asset_name: String,
    #[serde(deserialize_with = "database::models::i64_from_string")]
    pub category_id: i64,
    pub model: Option<String>,
    pub manufacturer: Option<String>,
    pub quantity: i32,
    pub unit_price: Option<f64>,
    pub total_price: Option<f64>,
    #[serde(deserialize_with = "database::models::i64_from_string")]
    pub apply_user: i64,
    #[serde(deserialize_with = "database::models::i64_from_string")]
    pub dept_id: i64,
    pub reason: String,
    pub status: Option<i16>,
    pub supplier: Option<String>,
    pub purchase_date: Option<String>,
    pub arrive_date: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct AssetPurchaseUpdateInput {
    pub asset_name: String,
    #[serde(deserialize_with = "database::models::i64_from_string")]
    pub category_id: i64,
    pub model: Option<String>,
    pub manufacturer: Option<String>,
    pub quantity: i32,
    pub unit_price: Option<f64>,
    pub total_price: Option<f64>,
    #[serde(deserialize_with = "database::models::i64_from_string")]
    pub apply_user: i64,
    #[serde(deserialize_with = "database::models::i64_from_string")]
    pub dept_id: i64,
    pub reason: String,
    pub status: Option<i16>,
    pub supplier: Option<String>,
    pub purchase_date: Option<String>,
    pub arrive_date: Option<String>,
}

/// 采购记录列表视图（列表展示用：雪花 ID 列替换为可读名称）
#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct AssetPurchaseView {
    #[serde(serialize_with = "database::models::i64_to_string")]
    pub id: i64,
    pub purchase_no: String,
    pub asset_name: String,
    #[serde(serialize_with = "database::models::i64_to_string")]
    pub category_id: i64,
    /// 分类名称（LEFT JOIN asset_category）
    pub category_name: String,
    pub model: Option<String>,
    pub manufacturer: Option<String>,
    pub quantity: i32,
    pub unit_price: Option<f64>,
    pub total_price: Option<f64>,
    #[serde(serialize_with = "database::models::i64_to_string")]
    pub apply_user: i64,
    /// 申请人姓名（LEFT JOIN public.sys_user）
    pub apply_user_name: String,
    #[serde(serialize_with = "database::models::i64_to_string")]
    pub dept_id: i64,
    /// 申请部门名称（LEFT JOIN public.sys_department）
    pub dept_name: String,
    pub reason: String,
    pub status: i16,
    pub supplier: Option<String>,
    pub purchase_date: Option<chrono::DateTime<chrono::Utc>>,
    pub arrive_date: Option<chrono::DateTime<chrono::Utc>>,
    #[serde(serialize_with = "database::models::opt_i64_to_string")]
    pub created_by: Option<i64>,
    pub created_at: Option<chrono::DateTime<chrono::Utc>>,
    #[serde(serialize_with = "database::models::opt_i64_to_string")]
    pub updated_by: Option<i64>,
    pub updated_at: Option<chrono::DateTime<chrono::Utc>>,
    pub deleted: i16,
}

/// 采购记录列表 SQL（带 分类名称 / 申请人 / 申请部门 的 LEFT JOIN；金额为 NUMERIC，需 ::float8 投影）
fn purchases_view_sql(prefix: &str) -> String {
    format!(
        r#"
SELECT
    p.id, p.purchase_no, p.asset_name,
    p.category_id, COALESCE(c.category_name, '') AS category_name,
    p.model, p.manufacturer, p.quantity,
    p.unit_price::float8 AS unit_price, p.total_price::float8 AS total_price,
    p.apply_user, COALESCE(NULLIF(u.real_name, ''), u.username, '') AS apply_user_name,
    p.dept_id, COALESCE(d.department_name, '') AS dept_name,
    p.reason, p.status, p.supplier, p.purchase_date, p.arrive_date,
    p.created_by, p.created_at, p.updated_by, p.updated_at, p.deleted
FROM {}asset_purchase p
LEFT JOIN {}asset_category c ON c.id = p.category_id AND (c.deleted IS NULL OR c.deleted = 0)
LEFT JOIN public.sys_user u ON u.id = p.apply_user AND (u.deleted IS NULL OR u.deleted = 0)
LEFT JOIN public.sys_department d ON d.id = p.dept_id AND (d.deleted IS NULL OR d.deleted = 0)
WHERE p.deleted = 0
ORDER BY p.created_at DESC
"#,
        prefix, prefix
    )
}

/// 获取所有采购记录（带 分类名称 / 申请人 / 申请部门 可读字段）
pub async fn get_purchases() -> Result<Vec<AssetPurchaseView>, String> {
    let pool = database::get_read_pool().map_err(|e| format!("获取数据库连接失败: {}", e))?;

    let prefix = database::schema_prefix();
    let sql = purchases_view_sql(&prefix);
    let rows = sqlx::query_as::<_, AssetPurchaseView>(sqlx::AssertSqlSafe(sql))
        .fetch_all(&pool)
        .await
        .map_err(|e| {
            error!("查询采购记录失败: {}", e);
            format!("查询采购记录失败: {}", e)
        })?;

    let count = rows.len();
    info!("查询采购记录成功: 共 {} 条", count);
    Ok(rows)
}

/// 新增采购记录
pub async fn insert_purchase(input: AssetPurchaseInput) -> Result<AssetPurchase, String> {
    let pool = database::get_write_pool().map_err(|e| format!("获取数据库连接失败: {}", e))?;
    let id = next_id() as i64;
    let purchase_no = format!("PUR-{}", id);

    info!("新增采购记录: asset_name={}", input.asset_name);

    let prefix = database::schema_prefix();
    let sql = format!(
        r#"
        INSERT INTO {}asset_purchase (id, purchase_no, asset_name, category_id, model, manufacturer, quantity, unit_price, total_price, apply_user, dept_id, reason, status, supplier, purchase_date, arrive_date, created_by, created_at, updated_by, updated_at, deleted)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8::numeric, $9::numeric, $10, $11, $12, $13, $14, $15::timestamptz, $16::timestamptz, $17, NOW(), $17, NOW(), 0)
        RETURNING id, purchase_no, asset_name, category_id, model, manufacturer, quantity, unit_price::float8 AS unit_price, total_price::float8 AS total_price, apply_user, dept_id, reason, status, supplier, purchase_date, arrive_date, created_by, created_at, updated_by, updated_at, deleted
        "#,
        prefix
    );
    let row = sqlx::query_as::<_, AssetPurchase>(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind(&purchase_no)
        .bind(&input.asset_name)
        .bind(input.category_id)
        .bind(&input.model)
        .bind(&input.manufacturer)
        .bind(input.quantity)
        .bind(input.unit_price)
        .bind(input.total_price)
        .bind(input.apply_user)
        .bind(input.dept_id)
        .bind(&input.reason)
        .bind(input.status.unwrap_or(0))
        .bind(&input.supplier)
        .bind(&input.purchase_date)
        .bind(&input.arrive_date)
        .bind(1i64)
        .fetch_one(&pool)
        .await
        .map_err(|e| {
            error!("新增采购记录失败: {}", e);
            format!("新增采购记录失败: {}", e)
        })?;

    info!(
        "新增采购记录成功: id={}, purchase_no={}",
        row.id, row.purchase_no
    );
    Ok(row)
}

/// 更新采购记录
pub async fn update_purchase(
    id: i64,
    input: AssetPurchaseUpdateInput,
) -> Result<AssetPurchase, String> {
    let pool = database::get_write_pool().map_err(|e| format!("获取数据库连接失败: {}", e))?;

    info!("更新采购记录: id={}", id);

    let prefix = database::schema_prefix();
    let sql = format!(
        r#"
        UPDATE {}asset_purchase SET
            asset_name = $2, category_id = $3, model = $4, manufacturer = $5,
            quantity = $6, unit_price = $7::numeric, total_price = $8::numeric,
            apply_user = $9, dept_id = $10, reason = $11, status = $12,
            supplier = $13, purchase_date = $14::timestamptz,
            arrive_date = $15::timestamptz,
            updated_by = $16, updated_at = NOW()
        WHERE id = $1 AND deleted = 0
        RETURNING id, purchase_no, asset_name, category_id, model, manufacturer, quantity, unit_price::float8 AS unit_price, total_price::float8 AS total_price, apply_user, dept_id, reason, status, supplier, purchase_date, arrive_date, created_by, created_at, updated_by, updated_at, deleted
        "#,
        prefix
    );
    let row = sqlx::query_as::<_, AssetPurchase>(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind(&input.asset_name)
        .bind(input.category_id)
        .bind(&input.model)
        .bind(&input.manufacturer)
        .bind(input.quantity)
        .bind(input.unit_price)
        .bind(input.total_price)
        .bind(input.apply_user)
        .bind(input.dept_id)
        .bind(&input.reason)
        .bind(input.status.unwrap_or(0))
        .bind(&input.supplier)
        .bind(&input.purchase_date)
        .bind(&input.arrive_date)
        .bind(1i64)
        .fetch_one(&pool)
        .await
        .map_err(|e| {
            error!("更新采购记录失败: id={}, error={}", id, e);
            format!("更新采购记录失败: {}", e)
        })?;

    info!("更新采购记录成功: id={}", id);
    Ok(row)
}

/// 删除采购记录（软删除）
pub async fn delete_purchase(id: i64) -> Result<(), String> {
    let pool = database::get_write_pool().map_err(|e| format!("获取数据库连接失败: {}", e))?;

    info!("删除采购记录: id={}", id);

    let prefix = database::schema_prefix();
    let sql = format!(
        "UPDATE {}asset_purchase SET deleted = 1, updated_at = NOW() WHERE id = $1",
        prefix
    );
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .execute(&pool)
        .await
        .map_err(|e| {
            error!("删除采购记录失败: id={}, error={}", id, e);
            format!("删除采购记录失败: {}", e)
        })?;

    info!("删除采购记录成功: id={}", id);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 归还列表 SQL 必须 LEFT JOIN 出台账可读字段（领用编号 / 资产名称 / 归还人姓名），
    /// 否则列表页只能展示雪花 ID（前端已去掉 ID 列）。
    #[test]
    fn returns_view_sql_joins_readable_columns() {
        let sql = returns_view_sql("elco.");
        for expected in [
            "COALESCE(rc.receive_no, '') AS receive_no",
            "COALESCE(a.asset_name, '') AS asset_name",
            "COALESCE(NULLIF(u.real_name, ''), u.username, '') AS user_name",
            "FROM elco.asset_return r",
            "LEFT JOIN elco.asset_receive rc",
            "LEFT JOIN elco.assets a",
            "LEFT JOIN public.sys_user u",
            "WHERE r.deleted = 0",
        ] {
            assert!(
                sql.contains(expected),
                "归还列表 SQL 缺少 `{}`（列表页会取不到可读列）:\n{}",
                expected,
                sql
            );
        }
    }

    /// 归还列表 SQL 的每个 SELECT 列都必须有 `AS <列名>` 或与 `AssetReturnView` 字段同名，
    /// 否则 `sqlx::FromRow` 会因缺列直接报错。
    #[test]
    fn returns_view_sql_covers_view_columns() {
        let sql = returns_view_sql("elco.");
        for expected in [
            "r.id",
            "r.return_no",
            "r.receive_id",
            "AS receive_no",
            "r.asset_id",
            "AS asset_name",
            "r.user_id",
            "AS user_name",
            "r.return_date",
            "r.asset_status",
            "r.remark",
            "r.confirm_by",
            "r.confirm_time",
            "r.created_by",
            "r.created_at",
            "r.updated_by",
            "r.updated_at",
            "r.deleted",
        ] {
            assert!(
                sql.contains(expected),
                "归还列表 SQL 缺少列投影 `{}`:\n{}",
                expected,
                sql
            );
        }
    }

    /// 新增归还记录不再要求前端手填 receive_id（缺省应可反序列化为 None）
    #[test]
    fn return_input_accepts_missing_receive_id() {
        let json = r#"{
            "asset_id": "1001",
            "user_id": "2002",
            "return_date": "2026-12-16",
            "asset_status": 0,
            "remark": "",
            "confirm_by": "3003",
            "confirm_time": "2026-12-16"
        }"#;
        let input: AssetReturnInput =
            serde_json::from_str(json).expect("缺少 receive_id 时应可反序列化");
        assert!(input.receive_id.is_none());
        assert_eq!(input.asset_id, 1001);
        assert_eq!(input.confirm_by, 3003);
    }

    /// 传了 receive_id（字符串或空串）时按预期解析
    #[test]
    fn return_input_parses_optional_receive_id() {
        let with_value: AssetReturnInput = serde_json::from_str(
            r#"{"receive_id":"7788","asset_id":1,"user_id":2,"return_date":"2026-12-16","confirm_by":3,"confirm_time":"2026-12-16"}"#,
        )
        .expect("字符串 receive_id 应可反序列化");
        assert_eq!(with_value.receive_id, Some(7788));

        let with_empty: AssetReturnInput = serde_json::from_str(
            r#"{"receive_id":"","asset_id":1,"user_id":2,"return_date":"2026-12-16","confirm_by":3,"confirm_time":"2026-12-16"}"#,
        )
        .expect("空串 receive_id 应解析为 None");
        assert!(with_empty.receive_id.is_none());
    }

    /// 其余 5 个流程列表 SQL 同样必须 LEFT JOIN 出可读名称字段（列表页已去掉 ID / 原始 ID 列），
    /// 且表前缀必须被拼入（多租户 schema 分隔）。
    #[test]
    fn other_process_view_sqls_join_readable_columns() {
        let prefix = "elco.";
        let receives_sql = receives_view_sql(prefix);
        let transfers_sql = transfers_view_sql(prefix);
        let repairs_sql = repairs_view_sql(prefix);
        let scraps_sql = scraps_view_sql(prefix);
        let purchases_sql = purchases_view_sql(prefix);
        let cases: [(&str, &str, Vec<&str>); 5] = [
            (
                "领用",
                receives_sql.as_str(),
                vec![
                    "COALESCE(a.asset_name, '') AS asset_name",
                    "COALESCE(NULLIF(u.real_name, ''), u.username, '') AS user_name",
                    "COALESCE(d.department_name, '') AS department_name",
                    "FROM elco.asset_receive r",
                    "LEFT JOIN elco.assets a",
                    "LEFT JOIN public.sys_user u",
                    "LEFT JOIN public.sys_department d",
                    "WHERE r.deleted = 0",
                ],
            ),
            (
                "调拨",
                transfers_sql.as_str(),
                vec![
                    "COALESCE(a.asset_name, '') AS asset_name",
                    "COALESCE(d_out.department_name, '') AS out_dept_name",
                    "COALESCE(d_in.department_name, '') AS in_dept_name",
                    "AS out_user_name",
                    "AS in_user_name",
                    "FROM elco.asset_transfer t",
                    "LEFT JOIN elco.assets a",
                    "LEFT JOIN public.sys_department d_out",
                    "LEFT JOIN public.sys_department d_in",
                    "LEFT JOIN public.sys_user u_out",
                    "LEFT JOIN public.sys_user u_in",
                    "WHERE t.deleted = 0",
                ],
            ),
            (
                "维修",
                repairs_sql.as_str(),
                vec![
                    "COALESCE(a.asset_name, '') AS asset_name",
                    "AS repair_user_name",
                    "AS repair_dept_name",
                    "r.cost::float8 AS cost",
                    "FROM elco.asset_repair r",
                    "LEFT JOIN elco.assets a",
                    "LEFT JOIN public.sys_user u",
                    "LEFT JOIN public.sys_department d",
                    "WHERE r.deleted = 0",
                ],
            ),
            (
                "报废",
                scraps_sql.as_str(),
                vec![
                    "COALESCE(a.asset_name, '') AS asset_name",
                    "AS handle_user_name",
                    "FROM elco.asset_scrap s",
                    "LEFT JOIN elco.assets a",
                    "LEFT JOIN public.sys_user u",
                    "WHERE s.deleted = 0",
                ],
            ),
            (
                "采购",
                purchases_sql.as_str(),
                vec![
                    "COALESCE(c.category_name, '') AS category_name",
                    "COALESCE(NULLIF(u.real_name, ''), u.username, '') AS apply_user_name",
                    "COALESCE(d.department_name, '') AS dept_name",
                    "p.unit_price::float8 AS unit_price",
                    "p.total_price::float8 AS total_price",
                    "FROM elco.asset_purchase p",
                    "LEFT JOIN elco.asset_category c",
                    "LEFT JOIN public.sys_user u",
                    "LEFT JOIN public.sys_department d",
                    "WHERE p.deleted = 0",
                ],
            ),
        ];

        for (name, sql, expected_list) in cases {
            for expected in expected_list {
                assert!(
                    sql.contains(expected),
                    "{}列表 SQL 缺少 `{}`:\n{}",
                    name,
                    expected,
                    sql
                );
            }
            assert!(
                sql.contains("ORDER BY ") && sql.contains("DESC"),
                "{}列表 SQL 缺排序:\n{}",
                name,
                sql
            );
        }
    }

    /// 状态字段必须按 i16 反序列化（对应 PG SMALLINT）。
    ///
    /// sqlx 把 Rust `i8` 映射为 PG 的 `"char"`（`PgTypeInfo::CHAR`），
    /// 绑定到 SMALLINT 列会报 `column "status" is of type smallint but expression is of type "char"`。
    #[test]
    fn status_inputs_deserialize_as_i16() {
        let receive: AssetReceiveInput = serde_json::from_str(
            r#"{"asset_id":1,"user_id":2,"department_id":3,"receive_date":"2026-12-16","reason":"test"}"#,
        )
        .expect("缺少 status 应可反序列化");
        assert!(receive.status.is_none());

        let receive_with_status: AssetReceiveInput = serde_json::from_str(
            r#"{"asset_id":1,"user_id":2,"department_id":3,"receive_date":"2026-12-16","reason":"test","status":3}"#,
        )
        .expect("带 status 应可反序列化");
        assert_eq!(receive_with_status.status, Some(3i16));

        let repair: AssetRepairInput = serde_json::from_str(
            r#"{"asset_id":1,"fault_desc":"f","apply_date":"2026-12-16","repair_type":1,"status":2,"cost":12.5}"#,
        )
        .expect("维修输入应可反序列化");
        assert_eq!(repair.repair_type, Some(1i16));
        assert_eq!(repair.status, Some(2i16));
        assert_eq!(repair.cost, Some(12.5));
    }
}
