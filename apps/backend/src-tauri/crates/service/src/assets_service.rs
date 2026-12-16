use database;
use utils::snowflake::next_id;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use tracing::{error, info, warn};

// ======================== 固定资产（JOIN 视图） ========================

/// 固定资产视图（HTTP 文档 schema 由 crates/apidoc 汇总）
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct HardwareAssetView {
    // assets 主表字段
    #[serde(
        serialize_with = "database::models::i64_to_string",
        deserialize_with = "database::models::i64_from_string"
    )]
    pub id: i64,
    pub asset_no: String,
    pub asset_type: String,
    #[serde(
        serialize_with = "database::models::i64_to_string",
        deserialize_with = "database::models::i64_from_string"
    )]
    pub category_id: i64,
    pub asset_name: String,
    pub manufacturer: Option<String>,
    pub model: Option<String>,
    /// 使用部门 ID 集合（BIGINT[]，序列化为字符串数组，避免前端 JS 精度丢失）
    #[serde(
        serialize_with = "database::models::opt_vec_i64_to_string",
        deserialize_with = "database::models::opt_vec_i64_from_string"
    )]
    pub department_ids: Option<Vec<i64>>,
    /// 使用人 ID 集合（同上）
    #[serde(
        serialize_with = "database::models::opt_vec_i64_to_string",
        deserialize_with = "database::models::opt_vec_i64_from_string"
    )]
    pub user_ids: Option<Vec<i64>>,
    pub status: i16,
    pub purchase_date: Option<String>,
    pub purchase_price: Option<f64>,
    pub quantity: Option<i32>,
    pub used_quantity: Option<i32>,
    pub expire_date: Option<String>,
    pub description: Option<String>,
    #[serde(
        default,
        serialize_with = "database::models::opt_i64_to_string",
        deserialize_with = "database::models::opt_i64_from_string"
    )]
    pub created_by: Option<i64>,
    pub created_at: Option<String>,
    #[serde(
        default,
        serialize_with = "database::models::opt_i64_to_string",
        deserialize_with = "database::models::opt_i64_from_string"
    )]
    pub updated_by: Option<i64>,
    pub updated_at: Option<String>,
    pub deleted: Option<i16>,
    // hard_assets 扩展字段
    #[serde(
        default,
        serialize_with = "database::models::opt_i64_to_string",
        deserialize_with = "database::models::opt_i64_from_string"
    )]
    pub hard_id: Option<i64>,
    pub sn: Option<String>,
    pub mac_address: Option<String>,
    pub location: Option<String>,
    pub hardware_config: Option<String>,
    pub use_start_date: Option<String>,
    pub maintenance_vendor: Option<String>,
    pub maintenance_type: Option<String>,
    pub maintenance_expire_date: Option<String>,
    pub fault_desc: Option<String>,
}

// ======================== 无形资产（JOIN 视图） ========================

/// 无形资产视图
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct IntangibleAssetView {
    // assets 主表字段
    #[serde(
        serialize_with = "database::models::i64_to_string",
        deserialize_with = "database::models::i64_from_string"
    )]
    pub id: i64,
    pub asset_no: String,
    pub asset_type: String,
    #[serde(
        serialize_with = "database::models::i64_to_string",
        deserialize_with = "database::models::i64_from_string"
    )]
    pub category_id: i64,
    pub asset_name: String,
    pub manufacturer: Option<String>,
    pub model: Option<String>,
    /// 使用部门 ID 集合（BIGINT[]，序列化为字符串数组，避免前端 JS 精度丢失）
    #[serde(
        serialize_with = "database::models::opt_vec_i64_to_string",
        deserialize_with = "database::models::opt_vec_i64_from_string"
    )]
    pub department_ids: Option<Vec<i64>>,
    /// 使用人 ID 集合（同上）
    #[serde(
        serialize_with = "database::models::opt_vec_i64_to_string",
        deserialize_with = "database::models::opt_vec_i64_from_string"
    )]
    pub user_ids: Option<Vec<i64>>,
    pub status: i16,
    pub purchase_date: Option<String>,
    pub purchase_price: Option<f64>,
    pub quantity: Option<i32>,
    pub used_quantity: Option<i32>,
    pub expire_date: Option<String>,
    pub description: Option<String>,
    #[serde(
        default,
        serialize_with = "database::models::opt_i64_to_string",
        deserialize_with = "database::models::opt_i64_from_string"
    )]
    pub created_by: Option<i64>,
    pub created_at: Option<String>,
    #[serde(
        default,
        serialize_with = "database::models::opt_i64_to_string",
        deserialize_with = "database::models::opt_i64_from_string"
    )]
    pub updated_by: Option<i64>,
    pub updated_at: Option<String>,
    pub deleted: Option<i16>,
    // intangible_assets 扩展字段
    #[serde(
        default,
        serialize_with = "database::models::opt_i64_to_string",
        deserialize_with = "database::models::opt_i64_from_string"
    )]
    pub intangible_id: Option<i64>,
   
    pub register_no: Option<String>,
    pub register_owner: Option<String>,
    pub register_date: Option<String>,
    pub valid_start_date: Option<String>,
    pub valid_end_date: Option<String>,
    pub right_status: Option<String>,
    pub license_key: Option<String>,
    pub license_type: Option<String>,
    pub authorized_scope: Option<String>,
    pub bind_type: Option<String>,
    pub bind_info: Option<String>,
    pub version: Option<String>,
    pub download_link: Option<String>,
    pub amortization_method: Option<String>,
    pub useful_life: Option<i32>,
    pub amortization_amount: Option<f64>,
    pub residual_rate: Option<f64>,
}

// ======================== 新增/修改请求体 ========================

/// 新增/更新固定资产请求
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct HardwareAssetInput {
    // assets 主表字段
    #[serde(deserialize_with = "database::models::i64_from_string")]
    pub category_id: i64,
    pub asset_name: String,
    pub manufacturer: Option<String>,
    pub model: Option<String>,
    /// 使用部门 ID 集合（接受字符串数组 / 数字数组 / null）
    #[serde(deserialize_with = "database::models::opt_vec_i64_from_string")]
    pub department_ids: Option<Vec<i64>>,
    /// 使用人 ID 集合（同上）
    #[serde(deserialize_with = "database::models::opt_vec_i64_from_string")]
    pub user_ids: Option<Vec<i64>>,
    pub status: Option<i16>,
    pub purchase_date: Option<String>,
    pub purchase_price: Option<f64>,
    pub quantity: Option<i32>,
    pub used_quantity: Option<i32>,
    pub expire_date: Option<String>,
    pub description: Option<String>,
    // hard_assets 扩展字段
    pub sn: Option<String>,
    pub mac_address: Option<String>,
    pub location: Option<String>,
    pub hardware_config: Option<String>,
    pub use_start_date: Option<String>,
    pub maintenance_vendor: Option<String>,
    pub maintenance_type: Option<String>,
    pub maintenance_expire_date: Option<String>,
    pub fault_desc: Option<String>,
}

/// 新增/更新无形资产请求
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct IntangibleAssetInput {
    // assets 主表字段
    #[serde(deserialize_with = "database::models::i64_from_string")]
    pub category_id: i64,
    pub asset_name: String,
    pub manufacturer: Option<String>,
    pub model: Option<String>,
    /// 使用部门 ID 集合（接受字符串数组 / 数字数组 / null）
    #[serde(deserialize_with = "database::models::opt_vec_i64_from_string")]
    pub department_ids: Option<Vec<i64>>,
    /// 使用人 ID 集合（同上）
    #[serde(deserialize_with = "database::models::opt_vec_i64_from_string")]
    pub user_ids: Option<Vec<i64>>,
    pub status: Option<i16>,
    pub purchase_date: Option<String>,
    pub purchase_price: Option<f64>,
    pub quantity: Option<i32>,
    pub used_quantity: Option<i32>,
    pub expire_date: Option<String>,
    pub description: Option<String>,
    // intangible_assets 扩展字段
    
    pub register_no: Option<String>,
    pub register_owner: Option<String>,
    pub register_date: Option<String>,
    pub valid_start_date: Option<String>,
    pub valid_end_date: Option<String>,
    pub right_status: Option<String>,
    pub license_key: Option<String>,
    pub license_type: Option<String>,
    pub authorized_scope: Option<String>,
    pub bind_type: Option<String>,
    pub bind_info: Option<String>,
    pub version: Option<String>,
    pub download_link: Option<String>,
    pub amortization_method: Option<String>,
    pub useful_life: Option<i32>,
    pub amortization_amount: Option<f64>,
    pub residual_rate: Option<f64>,
}

// ======================== 辅助函数：从行映射到 HardwareAssetView ========================

/// 解码可空的 `NUMERIC` 货币/比率列。
///
/// sqlx 对 `Option<f64>` 只认 `FLOAT8`，而建表用的是 `NUMERIC(12,2)`：
/// 若 SELECT 里漏了 `::float8`，`row.get()` 会 panic，panic 发生在 hyper 的连接任务里，
/// 结果是连接被直接掐断（客户端看到 `curl: (52) Empty reply from server`）而不是 500。
/// 这里统一走 `try_get` + 告警降级为 `None`，保证单列类型漂移不会拖垮整个接口。
fn get_opt_f64(row: &sqlx::postgres::PgRow, column: &str) -> Option<f64> {
    match row.try_get::<Option<f64>, _>(column) {
        Ok(value) => value,
        Err(err) => {
            warn!(
                "列 {} 解码为 f64 失败（NUMERIC 列需在 SQL 中 ::float8 投影）: {}",
                column, err
            );
            None
        }
    }
}

fn row_to_hardware_view(row: &sqlx::postgres::PgRow) -> HardwareAssetView {
    HardwareAssetView {
        id: row.get("id"),
        asset_no: row.get("asset_no"),
        asset_type: row.get("asset_type"),
        category_id: row.get("category_id"),
        asset_name: row.get("asset_name"),
        manufacturer: row.get("manufacturer"),
        model: row.get("model"),
        department_ids: row.get("department_ids"),
        user_ids: row.get("user_ids"),
        status: row.get("status"),
        purchase_date: row.get("purchase_date"),
        purchase_price: get_opt_f64(row, "purchase_price"),
        quantity: row.get("quantity"),
        used_quantity: row.get("used_quantity"),
        expire_date: row.get("expire_date"),
        description: row.get("description"),
        created_by: row.get("created_by"),
        created_at: row.get("created_at"),
        updated_by: row.get("updated_by"),
        updated_at: row.get("updated_at"),
        deleted: row.get("deleted"),
        hard_id: row.get("hard_id"),
        sn: row.get("sn"),
        mac_address: row.get("mac_address"),
        location: row.get("location"),
        hardware_config: row.get("hardware_config"),
        use_start_date: row.get("use_start_date"),
        maintenance_vendor: row.get("maintenance_vendor"),
        maintenance_type: row.get("maintenance_type"),
        maintenance_expire_date: row.get("maintenance_expire_date"),
        fault_desc: row.get("fault_desc"),
    }
}

fn row_to_intangible_view(row: &sqlx::postgres::PgRow) -> IntangibleAssetView {
    IntangibleAssetView {
        id: row.get("id"),
        asset_no: row.get("asset_no"),
        asset_type: row.get("asset_type"),
        category_id: row.get("category_id"),
        asset_name: row.get("asset_name"),
        manufacturer: row.get("manufacturer"),
        model: row.get("model"),
        department_ids: row.get("department_ids"),
        user_ids: row.get("user_ids"),
        status: row.get("status"),
        purchase_date: row.get("purchase_date"),
        purchase_price: get_opt_f64(row, "purchase_price"),
        quantity: row.get("quantity"),
        used_quantity: row.get("used_quantity"),
        expire_date: row.get("expire_date"),
        description: row.get("description"),
        created_by: row.get("created_by"),
        created_at: row.get("created_at"),
        updated_by: row.get("updated_by"),
        updated_at: row.get("updated_at"),
        deleted: row.get("deleted"),
        intangible_id: row.get("intangible_id"),
      
        register_no: row.get("register_no"),
        register_owner: row.get("register_owner"),
        register_date: row.get("register_date"),
        valid_start_date: row.get("valid_start_date"),
        valid_end_date: row.get("valid_end_date"),
        right_status: row.get("right_status"),
        license_key: row.get("license_key"),
        license_type: row.get("license_type"),
        authorized_scope: row.get("authorized_scope"),
        bind_type: row.get("bind_type"),
        bind_info: row.get("bind_info"),
        version: row.get("version"),
        download_link: row.get("download_link"),
        amortization_method: row.get("amortization_method"),
        useful_life: row.get("useful_life"),
        amortization_amount: get_opt_f64(row, "amortization_amount"),
        residual_rate: get_opt_f64(row, "residual_rate"),
    }
}

// ======================== 固定资产 CRUD ========================

fn hardware_select_sql(prefix: &str) -> String {
    format!(
        r#"
SELECT
    a.id, a.asset_no, a.asset_type, a.category_id, a.asset_name,
    a.manufacturer, a.model, a.department_ids, a.user_ids, a.status,
    a.purchase_date::text as purchase_date, a.purchase_price::float8 as purchase_price, a.quantity, a.used_quantity,
    a.expire_date::text as expire_date, a.description,
    a.created_by, a.created_at::text as created_at, a.updated_by, a.updated_at::text as updated_at, a.deleted,
    h.id as hard_id, h.sn, h.mac_address, h.location, h.hardware_config,
    h.use_start_date::text as use_start_date, h.maintenance_vendor,
    h.maintenance_type, h.maintenance_expire_date::text as maintenance_expire_date, h.fault_desc
FROM {}assets a
LEFT JOIN {}hard_assets h ON h.asset_id = a.id AND (h.deleted IS NULL OR h.deleted = 0)
WHERE a.asset_type = 'fixed' AND (a.deleted IS NULL OR a.deleted = 0)
"#,
        prefix, prefix
    )
}

/// 获取所有固定资产列表（JOIN assets + hard_assets）
pub async fn get_hardware_assets() -> Result<Vec<HardwareAssetView>, String> {
    let pool = database::get_read_pool().map_err(|e| format!("获取数据库连接失败: {}", e))?;
    let prefix = database::schema_prefix();

    let sql = format!(
        "{} ORDER BY a.created_at DESC",
        hardware_select_sql(&prefix)
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
        .fetch_all(&pool)
        .await
        .map_err(|e| {
            error!("查询固定资产列表失败: {}", e);
            format!("查询固定资产失败: {}", e)
        })?;

    let result: Vec<HardwareAssetView> = rows.iter().map(|r| row_to_hardware_view(r)).collect();
    let count = result.len();
    info!("查询固定资产列表成功: 共 {} 条记录", count);
    Ok(result)
}

/// 新增固定资产
pub async fn insert_hardware_asset(
    input: HardwareAssetInput,
    current_user_id: i64,
) -> Result<HardwareAssetView, String> {
    let pool = database::get_write_pool().map_err(|e| format!("获取数据库连接失败: {}", e))?;
    let asset_id = next_id() as i64;
    let hard_id = next_id() as i64;
    // 资产编号按 doc_numbering_rule（biz_type = 'asset'）的规则生成：
    // 前缀 / 日期格式 / 日期位置 / 流水号位数 / 分隔符 / 重置方式全部取自规则表，此处不硬编码
    let asset_no = crate::numbering_service::generate_number("asset")
        .await
        .map_err(|e| format!("生成资产编号失败: {}", e))?;
    let prefix = database::schema_prefix();

    info!(
        "新增固定资产: name={}, category_id={}",
        input.asset_name, input.category_id
    );

    // 插入 assets 主表
    let sql = format!(
        r#"
        INSERT INTO {}assets (id, asset_no, asset_type, category_id, asset_name, manufacturer, model,
            department_ids, user_ids, status, purchase_date, purchase_price, quantity, used_quantity,
            expire_date, description, created_by, created_at, updated_by, updated_at, deleted)
        VALUES ($1, $2, 'fixed', $3, $4, $5, $6, $7, $8, $9,
            $10::timestamp, $11, $12, $13, $14::timestamp, $15,
            $16, NOW(), $16, NOW(), 0)
        "#,
        prefix
    );
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(asset_id)
        .bind(&asset_no)
        .bind(input.category_id)
        .bind(&input.asset_name)
        .bind(&input.manufacturer)
        .bind(&input.model)
        .bind(&input.department_ids)
        .bind(&input.user_ids)
        .bind(input.status.unwrap_or(0))
        .bind(&input.purchase_date)
        .bind(input.purchase_price)
        .bind(input.quantity)
        .bind(input.used_quantity)
        .bind(&input.expire_date)
        .bind(&input.description)
        .bind(current_user_id)
        .execute(&pool)
        .await
        .map_err(|e| format!("插入资产主表失败: {}", e))?;

    // 插入 hard_assets 扩展表
    let sql = format!(
        r#"
        INSERT INTO {}hard_assets (id, asset_id, sn, mac_address, location, hardware_config,
            use_start_date, maintenance_vendor, maintenance_type,
            maintenance_expire_date, fault_desc, created_by, created_at, updated_by, updated_at, deleted)
        VALUES ($1, $2, $3, $4, $5, $6, $7::timestamp, $8, $9,
            $10::timestamp, $11, $12, NOW(), $12, NOW(), 0)
        "#,
        prefix
    );
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(hard_id)
        .bind(asset_id)
        .bind(&input.sn)
        .bind(&input.mac_address)
        .bind(&input.location)
        .bind(&input.hardware_config)
        .bind(&input.use_start_date)
        .bind(&input.maintenance_vendor)
        .bind(&input.maintenance_type)
        .bind(&input.maintenance_expire_date)
        .bind(&input.fault_desc)
        .bind(current_user_id)
        .execute(&pool)
        .await
        .map_err(|e| format!("插入硬件扩展表失败: {}", e))?;

    // 返回刚插入的数据
    let result = get_hardware_asset_by_id(asset_id).await;
    if let Ok(ref asset) = result {
        info!(
            "新增固定资产成功: id={}, name={}, asset_no={}",
            asset.id, asset.asset_name, asset.asset_no
        );
    }
    result
}

/// 根据ID查询单个固定资产
async fn get_hardware_asset_by_id(asset_id: i64) -> Result<HardwareAssetView, String> {
    let pool = database::get_read_pool().map_err(|e| format!("获取数据库连接失败: {}", e))?;
    let prefix = database::schema_prefix();

    let sql = format!("{} AND a.id = $1", hardware_select_sql(&prefix));
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(asset_id)
        .fetch_optional(&pool)
        .await
        .map_err(|e| {
            error!("查询固定资产失败: id={}, error={}", asset_id, e);
            format!("查询固定资产失败: {}", e)
        })?
        .ok_or_else(|| {
            warn!("固定资产不存在: id={}", asset_id);
            "固定资产不存在".to_string()
        })?;

    Ok(row_to_hardware_view(&row))
}

/// 修改固定资产
pub async fn update_hardware_asset(
    id: i64,
    input: HardwareAssetInput,
    current_user_id: i64,
) -> Result<HardwareAssetView, String> {
    let pool = database::get_write_pool().map_err(|e| format!("获取数据库连接失败: {}", e))?;
    let prefix = database::schema_prefix();

    info!("更新固定资产: id={}, name={}", id, input.asset_name);

    // 更新 assets 主表
    let sql = format!(
        r#"
        UPDATE {}assets SET
            category_id = $2, asset_name = $3, manufacturer = $4, model = $5,
            department_ids = $6, user_ids = $7, status = $8,
            purchase_date = $9::timestamp, purchase_price = $10,
            quantity = $11, used_quantity = $12,
            expire_date = $13::timestamp, description = $14,
            updated_by = $15, updated_at = NOW()
        WHERE id = $1 AND asset_type = 'fixed' AND (deleted IS NULL OR deleted = 0)
        "#,
        prefix
    );
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind(input.category_id)
        .bind(&input.asset_name)
        .bind(&input.manufacturer)
        .bind(&input.model)
        .bind(&input.department_ids)
        .bind(&input.user_ids)
        .bind(input.status.unwrap_or(0))
        .bind(&input.purchase_date)
        .bind(input.purchase_price)
        .bind(input.quantity)
        .bind(input.used_quantity)
        .bind(&input.expire_date)
        .bind(&input.description)
        .bind(current_user_id)
        .execute(&pool)
        .await
        .map_err(|e| format!("更新资产主表失败: {}", e))?;

    // 检查 hard_assets 是否存在，存在则更新，不存在则插入
    let existing = sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(format!(
        "SELECT id FROM {}hard_assets WHERE asset_id = $1 AND (deleted IS NULL OR deleted = 0)",
        prefix
    )))
    .bind(id)
    .fetch_optional(&pool)
    .await
    .map_err(|e| format!("查询硬件扩展表失败: {}", e))?;

    if let Some(hard_id) = existing {
        let sql = format!(
            r#"
            UPDATE {}hard_assets SET
                sn = $2, mac_address = $3, location = $4, hardware_config = $5,
                use_start_date = $6::timestamp,
                maintenance_vendor = $7, maintenance_type = $8,
                maintenance_expire_date = $9::timestamp, fault_desc = $10,
                updated_by = $11, updated_at = NOW()
            WHERE id = $1
            "#,
            prefix
        );
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(hard_id)
            .bind(&input.sn)
            .bind(&input.mac_address)
            .bind(&input.location)
            .bind(&input.hardware_config)
            .bind(&input.use_start_date)
            .bind(&input.maintenance_vendor)
            .bind(&input.maintenance_type)
            .bind(&input.maintenance_expire_date)
            .bind(&input.fault_desc)
            .bind(current_user_id)
            .execute(&pool)
            .await
            .map_err(|e| format!("更新硬件扩展表失败: {}", e))?;
    } else {
        let new_hard_id = next_id() as i64;
        let sql = format!(
            r#"
            INSERT INTO {}hard_assets (id, asset_id, sn, mac_address, location, hardware_config,
                use_start_date, maintenance_vendor, maintenance_type,
                maintenance_expire_date, fault_desc, created_by, created_at, updated_by, updated_at, deleted)
            VALUES ($1, $2, $3, $4, $5, $6, $7::timestamp, $8, $9,
                $10::timestamp, $11, $12, NOW(), $12, NOW(), 0)
            "#,
            prefix
        );
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(new_hard_id)
            .bind(id)
            .bind(&input.sn)
            .bind(&input.mac_address)
            .bind(&input.location)
            .bind(&input.hardware_config)
            .bind(&input.use_start_date)
            .bind(&input.maintenance_vendor)
            .bind(&input.maintenance_type)
            .bind(&input.maintenance_expire_date)
            .bind(&input.fault_desc)
            .bind(current_user_id)
            .execute(&pool)
            .await
            .map_err(|e| format!("插入硬件扩展表失败: {}", e))?;
    }

    let result = get_hardware_asset_by_id(id).await;
    if let Ok(ref asset) = result {
        info!("更新固定资产成功: id={}, name={}", id, asset.asset_name);
    }
    result
}

/// 删除固定资产（软删除）
pub async fn delete_hardware_asset(id: i64) -> Result<(), String> {
    let pool = database::get_write_pool().map_err(|e| format!("获取数据库连接失败: {}", e))?;
    let prefix = database::schema_prefix();

    info!("删除固定资产: id={}", id);

    let sql = format!(
        "UPDATE {}assets SET deleted = 1, updated_at = NOW() WHERE id = $1 AND asset_type = 'fixed'",
        prefix
    );
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .execute(&pool)
        .await
        .map_err(|e| {
            error!("删除固定资产失败: id={}, error={}", id, e);
            format!("删除固定资产失败: {}", e)
        })?;

    info!("删除固定资产成功: id={}", id);
    Ok(())
}

// ======================== 无形资产 CRUD ========================

fn intangible_select_sql(prefix: &str) -> String {
    format!(
        r#"
SELECT
    a.id, a.asset_no, a.asset_type, a.category_id, a.asset_name,
    a.manufacturer, a.model, a.department_ids, a.user_ids, a.status,
    a.purchase_date::text as purchase_date, a.purchase_price::float8 as purchase_price, a.quantity, a.used_quantity,
    a.expire_date::text as expire_date, a.description,
    a.created_by, a.created_at::text as created_at, a.updated_by, a.updated_at::text as updated_at, a.deleted,
    i.id as intangible_id,  i.register_no, i.register_owner,
    i.register_date::text as register_date, i.valid_start_date::text as valid_start_date,
    i.valid_end_date::text as valid_end_date, i.right_status,
    i.license_key, i.license_type, i.authorized_scope,
    i.bind_type, i.bind_info, i.version, i.download_link,
    i.amortization_method, i.useful_life,
    i.amortization_amount::float8 as amortization_amount, i.residual_rate::float8 as residual_rate
FROM {}assets a
LEFT JOIN {}intangible_assets i ON i.asset_id = a.id AND (i.deleted IS NULL OR i.deleted = 0)
WHERE a.asset_type = 'intangible' AND (a.deleted IS NULL OR a.deleted = 0)
"#,
        prefix, prefix
    )
}

/// 获取所有无形资产列表（JOIN assets + intangible_assets）
pub async fn get_intangible_assets() -> Result<Vec<IntangibleAssetView>, String> {
    let pool = database::get_read_pool().map_err(|e| format!("获取数据库连接失败: {}", e))?;
    let prefix = database::schema_prefix();

    let sql = format!(
        "{} ORDER BY a.created_at DESC",
        intangible_select_sql(&prefix)
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
        .fetch_all(&pool)
        .await
        .map_err(|e| {
            error!("查询无形资产列表失败: {}", e);
            format!("查询无形资产失败: {}", e)
        })?;

    let result: Vec<IntangibleAssetView> = rows.iter().map(|r| row_to_intangible_view(r)).collect();
    let count = result.len();
    info!("查询无形资产列表成功: 共 {} 条记录", count);
    Ok(result)
}

/// 新增无形资产
pub async fn insert_intangible_asset(
    input: IntangibleAssetInput,
    current_user_id: i64,
) -> Result<IntangibleAssetView, String> {
    let pool = database::get_write_pool().map_err(|e| format!("获取数据库连接失败: {}", e))?;
    let asset_id = next_id() as i64;
    let intangible_id = next_id() as i64;
    // 资产编号按 doc_numbering_rule（biz_type = 'asset'）的规则生成（与固定资产共用同一条流水序列）
    let asset_no = crate::numbering_service::generate_number("asset")
        .await
        .map_err(|e| format!("生成资产编号失败: {}", e))?;
    let prefix = database::schema_prefix();

    info!(
        "新增无形资产: name={}, category_id={}",
        input.asset_name, input.category_id
    );

    // 插入 assets 主表
    let sql = format!(
        r#"
        INSERT INTO {}assets (id, asset_no, asset_type, category_id, asset_name, manufacturer, model,
            department_ids, user_ids, status, purchase_date, purchase_price, quantity, used_quantity,
            expire_date, description, created_by, created_at, updated_by, updated_at, deleted)
        VALUES ($1, $2, 'intangible', $3, $4, $5, $6, $7, $8, $9,
            $10::timestamp, $11, $12, $13, $14::timestamp, $15,
            $16, NOW(), $16, NOW(), 0)
        "#,
        prefix
    );
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(asset_id)
        .bind(&asset_no)
        .bind(input.category_id)
        .bind(&input.asset_name)
        .bind(&input.manufacturer)
        .bind(&input.model)
        .bind(&input.department_ids)
        .bind(&input.user_ids)
        .bind(input.status.unwrap_or(0))
        .bind(&input.purchase_date)
        .bind(input.purchase_price)
        .bind(input.quantity)
        .bind(input.used_quantity)
        .bind(&input.expire_date)
        .bind(&input.description)
        .bind(current_user_id)
        .execute(&pool)
        .await
        .map_err(|e| format!("插入资产主表失败: {}", e))?;

    // 插入 intangible_assets 扩展表
    let sql = format!(
        r#"
        INSERT INTO {}intangible_assets (
            id, asset_id, register_no, register_owner, register_date,
            valid_start_date, valid_end_date, right_status,
            license_key, license_type, authorized_scope,
            bind_type, bind_info, version, download_link,
            amortization_method, useful_life, amortization_amount, residual_rate,
            created_by, created_at, updated_by, updated_at, deleted)
        VALUES ($1, $2, $3, $4, $5::timestamp,
            $6::timestamp, $7::timestamp, $8,
            $9, $10, $11,
            $12, $13, $14, $15,
            $16, $17, $18, $19,
            $20, NOW(), $20, NOW(), 0)
        "#,
        prefix
    );
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(intangible_id)
        .bind(asset_id)
       
        .bind(&input.register_no)
        .bind(&input.register_owner)
        .bind(&input.register_date)
        .bind(&input.valid_start_date)
        .bind(&input.valid_end_date)
        .bind(&input.right_status)
        .bind(&input.license_key)
        .bind(&input.license_type)
        .bind(&input.authorized_scope)
        .bind(&input.bind_type)
        .bind(&input.bind_info)
        .bind(&input.version)
        .bind(&input.download_link)
        .bind(&input.amortization_method)
        .bind(input.useful_life)
        .bind(input.amortization_amount)
        .bind(input.residual_rate)
        .bind(current_user_id)
        .execute(&pool)
        .await
        .map_err(|e| format!("插入无形资产扩展表失败: {}", e))?;

    let result = get_intangible_asset_by_id(asset_id).await;
    if let Ok(ref asset) = result {
        info!(
            "新增无形资产成功: id={}, name={}, asset_no={}",
            asset.id, asset.asset_name, asset.asset_no
        );
    }
    result
}

/// 根据ID查询单个无形资产
async fn get_intangible_asset_by_id(asset_id: i64) -> Result<IntangibleAssetView, String> {
    let pool = database::get_read_pool().map_err(|e| format!("获取数据库连接失败: {}", e))?;
    let prefix = database::schema_prefix();

    let sql = format!("{} AND a.id = $1", intangible_select_sql(&prefix));
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(asset_id)
        .fetch_optional(&pool)
        .await
        .map_err(|e| {
            error!("查询无形资产失败: id={}, error={}", asset_id, e);
            format!("查询无形资产失败: {}", e)
        })?
        .ok_or_else(|| {
            warn!("无形资产不存在: id={}", asset_id);
            "无形资产不存在".to_string()
        })?;

    Ok(row_to_intangible_view(&row))
}

/// 修改无形资产
pub async fn update_intangible_asset(
    id: i64,
    input: IntangibleAssetInput,
    current_user_id: i64,
) -> Result<IntangibleAssetView, String> {
    let pool = database::get_write_pool().map_err(|e| format!("获取数据库连接失败: {}", e))?;
    let prefix = database::schema_prefix();

    info!("更新无形资产: id={}, name={}", id, input.asset_name);

    // 更新 assets 主表
    let sql = format!(
        r#"
        UPDATE {}assets SET
            category_id = $2, asset_name = $3, manufacturer = $4, model = $5,
            department_ids = $6, user_ids = $7, status = $8,
            purchase_date = $9::timestamp, purchase_price = $10,
            quantity = $11, used_quantity = $12,
            expire_date = $13::timestamp, description = $14,
            updated_by = $15, updated_at = NOW()
        WHERE id = $1 AND asset_type = 'intangible' AND (deleted IS NULL OR deleted = 0)
        "#,
        prefix
    );
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind(input.category_id)
        .bind(&input.asset_name)
        .bind(&input.manufacturer)
        .bind(&input.model)
        .bind(&input.department_ids)
        .bind(&input.user_ids)
        .bind(input.status.unwrap_or(0))
        .bind(&input.purchase_date)
        .bind(input.purchase_price)
        .bind(input.quantity)
        .bind(input.used_quantity)
        .bind(&input.expire_date)
        .bind(&input.description)
        .bind(current_user_id)
        .execute(&pool)
        .await
        .map_err(|e| format!("更新资产主表失败: {}", e))?;

    // 检查 intangible_assets 是否存在
    let existing = sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(format!(
        "SELECT id FROM {}intangible_assets WHERE asset_id = $1 AND deleted = 0",
        prefix
    )))
    .bind(id)
    .fetch_optional(&pool)
    .await
    .map_err(|e| format!("查询无形资产扩展表失败: {}", e))?;

    if let Some(intangible_id) = existing {
        let sql = format!(
            r#"
            UPDATE {}intangible_assets SET
                register_no = $2, register_owner = $3,
                register_date = $4::timestamp, valid_start_date = $5::timestamp,
                valid_end_date = $6::timestamp, right_status = $7,
                license_key = $8, license_type = $9, authorized_scope = $10,
                bind_type = $11, bind_info = $12,
                version = $13, download_link = $14,
                amortization_method = $15, useful_life = $16,
                amortization_amount = $17, residual_rate = $18,
                updated_by = $19, updated_at = NOW()
            WHERE id = $1
            "#,
            prefix
        );
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(intangible_id)
          
            .bind(&input.register_no)
            .bind(&input.register_owner)
            .bind(&input.register_date)
            .bind(&input.valid_start_date)
            .bind(&input.valid_end_date)
            .bind(&input.right_status)
            .bind(&input.license_key)
            .bind(&input.license_type)
            .bind(&input.authorized_scope)
            .bind(&input.bind_type)
            .bind(&input.bind_info)
            .bind(&input.version)
            .bind(&input.download_link)
            .bind(&input.amortization_method)
            .bind(input.useful_life)
            .bind(input.amortization_amount)
            .bind(input.residual_rate)
            .bind(current_user_id)
            .execute(&pool)
            .await
            .map_err(|e| format!("更新无形资产扩展表失败: {}", e))?;
    } else {
        let new_intangible_id = next_id() as i64;
        let sql = format!(
            r#"
            INSERT INTO {}intangible_assets (
                id, asset_id,  register_no, register_owner, register_date,
                valid_start_date, valid_end_date, right_status,
                license_key, license_type, authorized_scope,
                bind_type, bind_info, version, download_link,
                amortization_method, useful_life, amortization_amount, residual_rate,
                created_by, created_at, updated_by, updated_at, deleted)
            VALUES ($1, $2, $3, $4, $5::timestamp,
                $6::timestamp, $7::timestamp, $8,
                $9, $10, $11,
                $12, $13, $14, $15,
                $16, $17, $18, $19,
                $20, NOW(), $20, NOW(), 0)
            "#,
            prefix
        );
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(new_intangible_id)
            .bind(id)
            .bind(&input.register_no)
            .bind(&input.register_owner)
            .bind(&input.register_date)
            .bind(&input.valid_start_date)
            .bind(&input.valid_end_date)
            .bind(&input.right_status)
            .bind(&input.license_key)
            .bind(&input.license_type)
            .bind(&input.authorized_scope)
            .bind(&input.bind_type)
            .bind(&input.bind_info)
            .bind(&input.version)
            .bind(&input.download_link)
            .bind(&input.amortization_method)
            .bind(input.useful_life)
            .bind(input.amortization_amount)
            .bind(input.residual_rate)
            .bind(current_user_id)
            .execute(&pool)
            .await
            .map_err(|e| format!("插入无形资产扩展表失败: {}", e))?;
    }

    let result = get_intangible_asset_by_id(id).await;
    if let Ok(ref asset) = result {
        info!("更新无形资产成功: id={}, name={}", id, asset.asset_name);
    }
    result
}

/// 删除无形资产（软删除）
pub async fn delete_intangible_asset(id: i64) -> Result<(), String> {
    let pool = database::get_write_pool().map_err(|e| format!("获取数据库连接失败: {}", e))?;
    let prefix = database::schema_prefix();

    info!("删除无形资产: id={}", id);

    let sql = format!(
        "UPDATE {}assets SET deleted = 1, updated_at = NOW() WHERE id = $1 AND asset_type = 'intangible'",
        prefix
    );
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .execute(&pool)
        .await
        .map_err(|e| {
            error!("删除无形资产失败: id={}, error={}", id, e);
            format!("删除无形资产失败: {}", e)
        })?;

    info!("删除无形资产成功: id={}", id);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 解析 SELECT 投影出的列名：忽略表别名前缀、`::type` 转换，优先取 `as` 别名。
    ///
    /// `a.purchase_price::float8 as purchase_price` -> `purchase_price`
    /// `a.purchase_date::text as purchase_date`      -> `purchase_date`
    /// `h.id as hard_id`                             -> `hard_id`
    /// `a.asset_no`                                  -> `asset_no`
    fn projected_columns(sql: &str) -> Vec<String> {
        let select_part = match sql.split_once("FROM") {
            Some((head, _)) => head,
            None => sql,
        };
        let projection = match select_part.split_once("SELECT") {
            Some((_, tail)) => tail,
            None => select_part,
        };
        projection
            .split(',')
            .map(|item| item.trim())
            .filter(|item| !item.is_empty())
            .map(|item| {
                let without_cast = match item.rsplit_once(" as ") {
                    Some((_, alias)) => alias.trim(),
                    None => item.rsplit('.').next().unwrap_or(item).trim(),
                };
                without_cast
                    .split("::")
                    .next()
                    .unwrap_or(without_cast)
                    .trim()
                    .to_string()
            })
            .collect()
    }

    /// `HardwareAssetView` 中所有由行映射读取的列名
    const HARDWARE_VIEW_COLUMNS: [&str; 31] = [
        "id",
        "asset_no",
        "asset_type",
        "category_id",
        "asset_name",
        "manufacturer",
        "model",
        "department_ids",
        "user_ids",
        "status",
        "purchase_date",
        "purchase_price",
        "quantity",
        "used_quantity",
        "expire_date",
        "description",
        "created_by",
        "created_at",
        "updated_by",
        "updated_at",
        "deleted",
        "hard_id",
        "sn",
        "mac_address",
        "location",
        "hardware_config",
        "use_start_date",
        "maintenance_vendor",
        "maintenance_type",
        "maintenance_expire_date",
        "fault_desc",
    ];

    /// `IntangibleAssetView` 中所有由行映射读取的列名
    const INTANGIBLE_VIEW_COLUMNS: [&str; 37] = [
        "id",
        "asset_no",
        "asset_type",
        "category_id",
        "asset_name",
        "manufacturer",
        "model",
        "department_ids",
        "user_ids",
        "status",
        "purchase_date",
        "purchase_price",
        "quantity",
        "used_quantity",
        "expire_date",
        "description",
        "created_by",
        "created_at",
        "updated_by",
        "updated_at",
        "deleted",
        "intangible_id",
        "register_no",
        "register_owner",
        "register_date",
        "valid_start_date",
        "valid_end_date",
        "right_status",
        "license_key",
        "license_type",
        "authorized_scope",
        "bind_type",
        "bind_info",
        "version",
        "download_link",
        "amortization_method",
        "useful_life",
        // amortization_amount / residual_rate 由下方 NUMERIC 用例单独覆盖
    ];

    /// NUMERIC 列必须以 `::float8` 投影后再映射到 `Option<f64>`。
    ///
    /// sqlx 只认 `FLOAT8`，`NUMERIC` 会让 `row.get::<Option<f64>>()` panic；
    /// panic 发生在 hyper 连接任务里、又没有 CatchPanicLayer，
    /// 于是客户端看到的是 `curl: (52) Empty reply from server` 而不是 500。
    #[test]
    fn hardware_select_casts_numeric_to_float8() {
        let sql = hardware_select_sql("elco.");
        assert!(
            sql.contains("a.purchase_price::float8 as purchase_price"),
            "固定资产查询遗漏 purchase_price 的 ::float8 投影（会导致 /api/assets/hardware 断连）:\n{}",
            sql
        );
    }

    /// 无形资产查询的 NUMERIC 列（含历史遗漏的 asset_type 投影）
    #[test]
    fn intangible_select_casts_numeric_to_float8() {
        let sql = intangible_select_sql("elco.");
        for expected in [
            "a.purchase_price::float8 as purchase_price",
            "i.amortization_amount::float8 as amortization_amount",
            "i.residual_rate::float8 as residual_rate",
        ] {
            assert!(
                sql.contains(expected),
                "无形资产查询缺少 `{}`（NUMERIC 未投影，row.get 会 panic）:\n{}",
                expected,
                sql
            );
        }
    }

    /// 行映射按列名取值，SELECT 结果必须包含全部列，否则 `row.get` panic
    #[test]
    fn hardware_select_covers_view_columns() {
        let sql = hardware_select_sql("elco.");
        let columns = projected_columns(&sql);
        for expected in HARDWARE_VIEW_COLUMNS {
            assert!(
                columns.iter().any(|column| column == expected),
                "固定资产查询缺少列 `{}`（row.get 会 panic），实际投影: {:?}",
                expected,
                columns
            );
        }
    }

    /// 无形资产查询曾漏掉 `a.asset_type`，映射时取不到列直接 panic
    #[test]
    fn intangible_select_covers_view_columns() {
        let sql = intangible_select_sql("elco.");
        let columns = projected_columns(&sql);
        for expected in INTANGIBLE_VIEW_COLUMNS
            .iter()
            .chain(["amortization_amount", "residual_rate"].iter())
        {
            assert!(
                columns.iter().any(|column| column == expected),
                "无形资产查询缺少列 `{}`（row.get 会 panic），实际投影: {:?}",
                expected,
                columns
            );
        }
    }

    /// 表前缀必须被拼进 SQL（多租户 schema 分隔）
    #[test]
    fn select_sql_uses_schema_prefix() {
        for sql in [
            hardware_select_sql("elco."),
            intangible_select_sql("elco."),
        ] {
            assert!(sql.contains("FROM elco.assets a"), "缺少 schema 前缀: {}", sql);
        }
    }
}
