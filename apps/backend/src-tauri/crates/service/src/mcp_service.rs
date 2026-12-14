//! MCP 资产治理 Service（P1：手动注册 / 测试 / 发现 / 执行 / 审计）。
//!
//! 分层约束（见 `docs/MCP资产治理/MCP资产化治理平台设计方案.md` §3）：
//! - 本层是唯一业务入口：`api` 只做参数解析，不直接连库，也不直接构造 `McpClient`；
//! - 协议细节在 `mcp` crate；本层负责租户 schema、加密、审计与状态机；
//! - **凭证只进不出**：认证头与变量只以密文落库，视图只返回 `has_headers` / 掩码。
//!
//! P1 能力边界：
//! - 支持 `remote + streamable_http` 的测试 / 发现 / 执行；
//! - `sse` / `stdio` 需要长连接或进程托管，随 P2 的 `runtime` 落地（调用时返回明确错误）；
//! - 版本 / 生成队列在 P2 / P3。

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use database;
use mcp::runtime::{self, RuntimeSpec};
use mcp::{McpClient, McpClientConfig, McpError, McpTransport, VersionFile};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use tracing::{error, info, warn};
use utils::crypto::{decrypt_api_key, encrypt_api_key};
use utils::snowflake::next_id;

/// 工具结果摘要写入审计表时的截断长度。
const RESULT_EXCERPT_CHARS: usize = 4000;
/// `last_error` 落库截断长度。
const ERROR_EXCERPT_CHARS: usize = 1024;
/// 工具名最大长度（与表结构一致）。
const MAX_TOOL_NAME_LEN: usize = 128;
/// 服务名最大长度（与表结构一致）。
const MAX_SERVICE_NAME_LEN: usize = 128;

// ======================== 入参 DTO ========================

/// 认证头（明文只在请求体内出现，落库前立即加密）。
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct McpHeaderInput {
    /// 头名（如 `Authorization`）。
    pub name: String,
    /// 头值（明文）。
    pub value: String,
}

/// 新建 / 更新服务的入参。
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct McpServiceInput {
    /// 服务名（租户内唯一，作为 OSS 目录与包名）。
    pub name: String,
    /// 展示名。
    #[serde(default)]
    pub display_name: Option<String>,
    /// 说明。
    #[serde(default)]
    pub description: Option<String>,
    /// 传输方式：`streamable_http`（缺省）/ `sse` / `stdio`。
    #[serde(default)]
    pub transport: Option<String>,
    /// 连接模式：`remote`（缺省）/ `local`。
    #[serde(default)]
    pub connection_mode: Option<String>,
    /// 远程端点（`http(s)://...`）。
    #[serde(default)]
    pub endpoint_url: Option<String>,
    /// 认证头；更新时传 `null` 表示沿用已保存的头，传 `[]` 表示清空。
    #[serde(default)]
    pub headers: Option<Vec<McpHeaderInput>>,
}

/// 服务变量（改动属于 RESTART REQUIRED）。
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct McpVarInput {
    /// 变量名（环境变量风格，如 `TOWER_TOKEN`）。
    pub key: String,
    /// 变量值（明文，落库前加密）。
    pub value: String,
    /// 是否敏感（仅用于展示提示，落库一律加密）。
    #[serde(default = "default_true")]
    pub is_secret: bool,
}

const fn default_true() -> bool {
    true
}

// ======================== 视图 DTO ========================

/// 服务视图（不含任何凭证明文）。
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct McpServiceView {
    /// 雪花 ID（字符串，避免前端丢精度）。
    pub id: String,
    /// 服务名。
    pub name: String,
    /// 展示名。
    pub display_name: Option<String>,
    /// 说明。
    pub description: Option<String>,
    /// 传输方式。
    pub transport: String,
    /// 连接模式。
    pub connection_mode: String,
    /// 远程端点。
    pub endpoint_url: Option<String>,
    /// 是否保存了认证头。
    pub has_headers: bool,
    /// 运行状态：draft / starting / online / offline / error。
    pub status: String,
    /// 已发现工具数。
    pub tool_count: i64,
    /// 最近一次错误。
    pub last_error: Option<String>,
    /// 创建时间（RFC3339）。
    pub created_at: String,
    /// 更新时间（RFC3339）。
    pub updated_at: String,
}

/// 变量视图（只回掩码）。
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct McpVarView {
    /// 变量名。
    pub key: String,
    /// 是否敏感。
    pub is_secret: bool,
    /// 固定掩码（有值）/ 空串（无值）。
    pub masked: String,
}

/// 工具视图。
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct McpToolView {
    /// 工具名。
    pub name: String,
    /// 工具说明。
    pub description: Option<String>,
    /// 参数 schema。
    pub input_schema: Value,
    /// 是否只读。
    pub read_only: bool,
    /// 是否需要二次确认。
    pub requires_confirm: bool,
}

/// 连通性 / 发现结果。
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct McpHealthView {
    /// 是否成功。
    pub ok: bool,
    /// 传输方式。
    pub transport: String,
    /// 端点。
    pub endpoint: Option<String>,
    /// 耗时（毫秒）。
    pub latency_ms: u64,
    /// 工具数。
    pub tool_count: usize,
    /// 错误信息（脱敏）。
    pub error: Option<String>,
}

/// 工具执行结果。
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct McpToolCallView {
    /// 工具名。
    pub tool_name: String,
    /// 执行状态：success / failed。
    pub status: String,
    /// 耗时（毫秒）。
    pub duration_ms: u64,
    /// 结果（JSON）。
    pub result: Option<Value>,
    /// 错误信息。
    pub error: Option<String>,
}

// ======================== 版本 / 运行视图 ========================

/// 归档文件（路径必须是包内相对路径）。
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct McpVersionFileInput {
    /// 相对路径（如 `main.py`）。
    pub path: String,
    /// 文件内容（文本）。
    pub content: String,
}

/// 归档请求。
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct McpVersionInput {
    /// 标准三文件（`pyproject.toml` / `main.py` / `README.md`）。
    #[serde(default)]
    pub files: Vec<McpVersionFileInput>,
    /// 变更说明。
    #[serde(default)]
    pub change_note: Option<String>,
}

/// 版本视图。
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct McpVersionView {
    /// 雪花 ID（字符串）。
    pub id: String,
    /// 版本号（V1 / V2…）。
    pub version_no: i32,
    /// 来源：manual / generated / edit。
    pub source: String,
    /// OSS 目录前缀。
    pub oss_prefix: Option<String>,
    /// 文件数。
    pub file_count: i32,
    /// 总字节数。
    pub size_bytes: i64,
    /// 状态。
    pub status: String,
    /// 变更说明。
    pub change_note: Option<String>,
    /// 是否是当前默认版本。
    pub is_default: bool,
    /// 创建时间（RFC3339）。
    pub created_at: String,
}

/// 启动结果。
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct McpStartView {
    /// 进程 PID。
    pub pid: u32,
    /// 监听端口。
    pub port: u16,
    /// 启动后发现的工具数。
    pub tool_count: usize,
}

/// 日志视图。
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct McpLogsView {
    /// 进程是否在运行。
    pub running: bool,
    /// 进程 PID。
    pub pid: Option<u32>,
    /// 日志行（已脱敏）。
    pub lines: Vec<String>,
}

// ======================== 行模型 ========================

#[derive(Debug, sqlx::FromRow)]
struct ServiceRow {
    id: i64,
    name: String,
    display_name: Option<String>,
    description: Option<String>,
    transport: String,
    connection_mode: String,
    endpoint_url: Option<String>,
    headers_enc: Option<String>,
    port: Option<i32>,
    start_command: Option<String>,
    package_name: Option<String>,
    default_version_id: Option<i64>,
    status: String,
    last_error: Option<String>,
    created_at: chrono::DateTime<chrono::Utc>,
    updated_at: chrono::DateTime<chrono::Utc>,
    tool_count: i64,
}

#[derive(Debug, sqlx::FromRow)]
struct ToolRow {
    tool_name: String,
    description: Option<String>,
    /// 以 TEXT 读取（工作区 sqlx 未启用 `json` feature），映射时再解析。
    input_schema: String,
    read_only: i16,
    requires_confirm: i16,
}

#[derive(Debug, sqlx::FromRow)]
struct VersionRow {
    id: i64,
    service_id: i64,
    version_no: i32,
    source: String,
    oss_bucket: Option<String>,
    oss_prefix: Option<String>,
    /// 以 TEXT 读取（`manifest::text`），映射时再解析。
    manifest: String,
    file_count: i32,
    size_bytes: i64,
    status: String,
    change_note: Option<String>,
    created_at: chrono::DateTime<chrono::Utc>,
}

// ======================== 辅助函数 ========================

fn service_columns(prefix: &str) -> String {
    format!(
        "s.id, s.name, s.display_name, s.description, s.transport, s.connection_mode, \
         s.endpoint_url, s.headers_enc, s.port, s.start_command, s.package_name, \
         s.default_version_id, s.status, s.last_error, s.created_at, s.updated_at, \
         (SELECT COUNT(*) FROM {prefix}mcp_tool t WHERE t.service_id = s.id AND t.deleted = 0) AS tool_count"
    )
}

fn row_to_view(row: &ServiceRow) -> McpServiceView {
    McpServiceView {
        id: row.id.to_string(),
        name: row.name.clone(),
        display_name: row.display_name.clone(),
        description: row.description.clone(),
        transport: row.transport.clone(),
        connection_mode: row.connection_mode.clone(),
        endpoint_url: row.endpoint_url.clone(),
        has_headers: row
            .headers_enc
            .as_deref()
            .is_some_and(|value| !value.trim().is_empty()),
        status: row.status.clone(),
        tool_count: row.tool_count,
        last_error: row.last_error.clone(),
        created_at: row.created_at.to_rfc3339(),
        updated_at: row.updated_at.to_rfc3339(),
    }
}

fn normalize_name(raw: &str) -> Result<String, String> {
    let name = raw.trim();
    if name.is_empty() {
        return Err("服务名不能为空".to_string());
    }
    if name.chars().count() > MAX_SERVICE_NAME_LEN {
        return Err(format!("服务名不能超过 {MAX_SERVICE_NAME_LEN} 个字符"));
    }
    if !name
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.'))
    {
        return Err("服务名只允许字母、数字、`-`、`_`、`.`".to_string());
    }
    Ok(name.to_string())
}

fn transport_of(raw: Option<&str>) -> Result<McpTransport, String> {
    match raw.map(str::trim).filter(|value| !value.is_empty()) {
        None => Ok(McpTransport::StreamableHttp),
        Some(value) => {
            McpTransport::parse(value).ok_or_else(|| format!("不支持的传输方式：{value}"))
        }
    }
}

fn connection_mode_of(raw: Option<&str>) -> Result<&'static str, String> {
    match raw.map(str::trim).filter(|value| !value.is_empty()) {
        None | Some("remote") => Ok("remote"),
        Some("local") => Ok("local"),
        Some(value) => Err(format!("不支持的连接模式：{value}")),
    }
}

/// 认证头加密（空头名忽略；全空视为「无认证头」）。
fn encrypt_headers(headers: &[McpHeaderInput]) -> Result<Option<String>, String> {
    let mut map = BTreeMap::new();
    for header in headers {
        let name = header.name.trim();
        if name.is_empty() {
            continue;
        }
        map.insert(name.to_string(), header.value.clone());
    }
    if map.is_empty() {
        return Ok(None);
    }
    let json =
        serde_json::to_string(&map).map_err(|err| format!("序列化认证头失败：{err}"))?;
    encrypt_api_key(&json)
        .map(Some)
        .map_err(|err| format!("加密认证头失败：{err}"))
}

/// 认证头解密（仅用于出站请求，绝不回显）。
fn decrypt_headers(encrypted: Option<&str>) -> Result<Vec<(String, String)>, String> {
    let Some(encrypted) = encrypted.filter(|value| !value.trim().is_empty()) else {
        return Ok(Vec::new());
    };
    let json = decrypt_api_key(encrypted).map_err(|err| format!("解密认证头失败：{err}"))?;
    let map: BTreeMap<String, String> =
        serde_json::from_str(&json).map_err(|err| format!("解析认证头失败：{err}"))?;
    Ok(map.into_iter().collect())
}

/// 构造 HTTP 客户端（P1 只支持 `streamable_http` + `remote`）。
fn build_client(row: &ServiceRow) -> Result<McpClient, String> {
    if row.connection_mode != "remote" {
        return Err(
            "本机进程托管（connection_mode=local）随 P2 runtime 落地，当前仅支持远程 MCP"
                .to_string(),
        );
    }
    let transport = McpTransport::parse(&row.transport)
        .ok_or_else(|| format!("不支持的传输方式：{}", row.transport))?;
    if transport != McpTransport::StreamableHttp {
        return Err(format!(
            "{} 传输随 P2 runtime 落地，当前仅支持 streamable_http",
            transport.as_str()
        ));
    }
    let endpoint = row
        .endpoint_url
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "远程 MCP 缺少端点".to_string())?;
    let headers = decrypt_headers(row.headers_enc.as_deref())?;

    let timeout_secs = std::env::var("MCP_DISCOVER_TIMEOUT_SECS")
        .ok()
        .and_then(|value| value.trim().parse::<u64>().ok())
        .filter(|value| *value > 0)
        .unwrap_or(mcp::DEFAULT_DISCOVER_TIMEOUT_SECS);

    let config = McpClientConfig::new(endpoint)
        .with_headers(headers)
        .with_timeout(std::time::Duration::from_secs(timeout_secs));
    McpClient::new(config).map_err(|err| format!("构造 MCP 客户端失败：{}", err.message()))
}

/// 客户端错误 → 用户可读文案（不带任何头值）。
fn client_error(err: McpError) -> String {
    format!("[{}] {}", err.kind(), err.message())
}

fn truncate_chars(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_string();
    }
    let mut result: String = text.chars().take(limit).collect();
    result.push('…');
    result
}

/// 入参脱敏：token / password / secret / key / authorization 一律替换。
fn redacted_args(args: &Value) -> Value {
    let Value::Object(map) = args else {
        return args.clone();
    };
    let mut redacted = serde_json::Map::new();
    for (key, value) in map {
        let lower = key.to_ascii_lowercase();
        let sensitive = ["token", "password", "secret", "key", "authorization"]
            .iter()
            .any(|needle| lower.contains(needle));
        redacted.insert(
            key.clone(),
            if sensitive {
                Value::String("******".to_string())
            } else {
                value.clone()
            },
        );
    }
    Value::Object(redacted)
}

async fn ensure_name_unique(
    pool: &sqlx::PgPool,
    name: &str,
    exclude_id: Option<i64>,
) -> Result<(), String> {
    let p = database::schema_prefix();
    let sql = format!(
        "SELECT id FROM {p}mcp_service WHERE name = $1 AND deleted = 0 \
         AND ($2::BIGINT IS NULL OR id <> $2)"
    );
    let existing: Option<i64> = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .bind(name)
        .bind(exclude_id)
        .fetch_optional(pool)
        .await
        .map_err(|err| format!("校验服务名失败: {err}"))?;
    if existing.is_some() {
        return Err(format!("服务名已存在：{name}"));
    }
    Ok(())
}

async fn load_row(id: i64) -> Result<ServiceRow, String> {
    let pool = database::get_read_pool().map_err(|err| format!("数据库连接失败: {err}"))?;
    let p = database::schema_prefix();
    let sql = format!(
        "SELECT {} FROM {p}mcp_service s WHERE s.id = $1 AND s.deleted = 0",
        service_columns(&p)
    );
    sqlx::query_as::<_, ServiceRow>(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .fetch_optional(&pool)
        .await
        .map_err(|err| format!("查询 MCP 服务失败: {err}"))?
        .ok_or_else(|| format!("MCP 服务不存在：{id}"))
}

/// 更新运行状态（只影响调度展示，不影响已保存配置）。
async fn update_status(
    pool: &sqlx::PgPool,
    id: i64,
    status: &str,
    last_error: Option<&str>,
) -> Result<(), String> {
    let p = database::schema_prefix();
    let sql = format!(
        "UPDATE {p}mcp_service SET status = $2, last_error = $3, updated_at = NOW() \
         WHERE id = $1 AND deleted = 0"
    );
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind(status)
        .bind(last_error)
        .execute(pool)
        .await
        .map_err(|err| format!("更新 MCP 服务状态失败: {err}"))?;
    Ok(())
}

// ======================== 服务 CRUD ========================

/// 服务列表（按 id 升序）。
pub async fn list_services() -> Result<Vec<McpServiceView>, String> {
    let pool = database::get_read_pool().map_err(|err| format!("数据库连接失败: {err}"))?;
    let p = database::schema_prefix();
    let sql = format!(
        "SELECT {} FROM {p}mcp_service s WHERE s.deleted = 0 ORDER BY s.id ASC",
        service_columns(&p)
    );
    let rows = sqlx::query_as::<_, ServiceRow>(sqlx::AssertSqlSafe(sql))
        .fetch_all(&pool)
        .await
        .map_err(|err| {
            error!("查询 MCP 服务列表失败: {err}");
            format!("查询 MCP 服务列表失败: {err}")
        })?;
    Ok(rows.iter().map(row_to_view).collect())
}

/// 服务详情。
pub async fn get_service(id: i64) -> Result<McpServiceView, String> {
    Ok(row_to_view(&load_row(id).await?))
}

/// 新建服务（P1：远程注册；本地进程托管在 P2）。
pub async fn create_service(
    input: McpServiceInput,
    created_by: Option<i64>,
) -> Result<McpServiceView, String> {
    let name = normalize_name(&input.name)?;
    let transport = transport_of(input.transport.as_deref())?;
    let mode = connection_mode_of(input.connection_mode.as_deref())?;
    let endpoint = input
        .endpoint_url
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);

    if mode == "remote" {
        let Some(endpoint) = endpoint.as_deref() else {
            return Err("远程 MCP 必须填写端点".to_string());
        };
        mcp::client::validate_endpoint(endpoint).map_err(|err| err.message().to_string())?;
    }

    let headers_enc = match input.headers.as_deref() {
        Some(headers) => encrypt_headers(headers)?,
        None => None,
    };

    let pool = database::get_write_pool().map_err(|err| format!("数据库连接失败: {err}"))?;
    ensure_name_unique(&pool, &name, None).await?;

    let id = next_id() as i64;
    let p = database::schema_prefix();
    let sql = format!(
        "INSERT INTO {p}mcp_service \
         (id, name, display_name, description, transport, connection_mode, endpoint_url, \
          headers_enc, status, created_by, created_at, updated_by, updated_at, deleted) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'draft', $9, NOW(), $9, NOW(), 0)"
    );
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind(&name)
        .bind(input.display_name.as_deref())
        .bind(input.description.as_deref())
        .bind(transport.as_str())
        .bind(mode)
        .bind(endpoint.as_deref())
        .bind(headers_enc.as_deref())
        .bind(created_by)
        .execute(&pool)
        .await
        .map_err(|err| format!("创建 MCP 服务失败: {err}"))?;

    info!(mcp_id = id, name = %name, "MCP 服务已注册");
    get_service(id).await
}

/// 更新服务（不改变量；变量走 [`save_vars`]）。
///
/// `headers = None` 表示沿用已保存的认证头，`Some([])` 表示清空。
pub async fn update_service(
    id: i64,
    input: McpServiceInput,
    updated_by: Option<i64>,
) -> Result<McpServiceView, String> {
    let current = load_row(id).await?;
    let name = normalize_name(&input.name)?;
    let transport = match input
        .transport
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(value) => {
            McpTransport::parse(value).ok_or_else(|| format!("不支持的传输方式：{value}"))?
        }
        None => McpTransport::parse(&current.transport).unwrap_or_default(),
    };
    let mode = match input.connection_mode.as_deref() {
        Some(value) => connection_mode_of(Some(value))?,
        None => current.connection_mode.as_str(),
    };

    let endpoint = input
        .endpoint_url
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .or_else(|| current.endpoint_url.clone());
    if mode == "remote" {
        let Some(endpoint) = endpoint.as_deref() else {
            return Err("远程 MCP 必须填写端点".to_string());
        };
        mcp::client::validate_endpoint(endpoint).map_err(|err| err.message().to_string())?;
    }

    let headers_enc = match input.headers.as_deref() {
        None => current.headers_enc.clone(),
        Some(headers) => encrypt_headers(headers)?,
    };

    let connection_changed = transport.as_str() != current.transport
        || endpoint != current.endpoint_url
        || headers_enc != current.headers_enc;

    let pool = database::get_write_pool().map_err(|err| format!("数据库连接失败: {err}"))?;
    ensure_name_unique(&pool, &name, Some(id)).await?;

    let p = database::schema_prefix();
    let sql = format!(
        "UPDATE {p}mcp_service SET name = $2, display_name = $3, description = $4, \
         transport = $5, connection_mode = $6, endpoint_url = $7, headers_enc = $8, \
         status = CASE WHEN $9 THEN 'offline' ELSE status END, \
         last_error = CASE WHEN $9 THEN NULL ELSE last_error END, \
         updated_by = $10, updated_at = NOW() \
         WHERE id = $1 AND deleted = 0"
    );
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind(&name)
        .bind(input.display_name.as_deref())
        .bind(input.description.as_deref())
        .bind(transport.as_str())
        .bind(mode)
        .bind(endpoint.as_deref())
        .bind(headers_enc.as_deref())
        .bind(connection_changed)
        .bind(updated_by)
        .execute(&pool)
        .await
        .map_err(|err| format!("更新 MCP 服务失败: {err}"))?;

    info!(mcp_id = id, name = %name, "MCP 服务已更新");
    get_service(id).await
}

/// 删除服务（软删 + 停进程 + 尽力清理本机缓存目录）。
pub async fn delete_service(id: i64) -> Result<(), String> {
    let current = load_row(id).await?;
    // 先停掉托管进程，避免删除后仍占用缓存目录 / 端口
    let _ = runtime::stop(id).await;

    let pool = database::get_write_pool().map_err(|err| format!("数据库连接失败: {err}"))?;
    let p = database::schema_prefix();
    let sql = format!(
        "UPDATE {p}mcp_service SET deleted = 1, status = 'offline', pid = NULL, updated_at = NOW() \
         WHERE id = $1 AND deleted = 0"
    );
    let affected = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .execute(&pool)
        .await
        .map_err(|err| format!("删除 MCP 服务失败: {err}"))?
        .rows_affected();
    if affected == 0 {
        return Err(format!("MCP 服务不存在：{id}"));
    }

    // 本机缓存目录（所有版本物化文件）尽力删除；失败只告警
    if let Ok(dir) = runtime::service_dir(&current.name)
        && dir.exists()
    {
        match tokio::fs::remove_dir_all(&dir).await {
            Ok(()) => info!(mcp_id = id, path = %dir.display(), "已清理服务本机缓存"),
            Err(err) => {
                warn!(mcp_id = id, path = %dir.display(), error = %err, "清理服务本机缓存失败（忽略）");
            }
        }
    }

    info!(mcp_id = id, "MCP 服务已删除（软删）");
    Ok(())
}

// ======================== 版本管理（P2） ========================

/// 单次归档文件数上限。
const MAX_VERSION_FILES: usize = 20;
/// 单文件体积上限（1 MiB）。
const MAX_VERSION_FILE_BYTES: usize = 1024 * 1024;
/// 单版本总体积上限（4 MiB）。
const MAX_VERSION_TOTAL_BYTES: usize = 4 * 1024 * 1024;

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn oss_prefix_root() -> String {
    std::env::var("MCP_OSS_PREFIX")
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "mcp".to_string())
}

fn content_type_for(path: &str) -> Option<&'static str> {
    match path.rsplit('.').next() {
        Some("py") => Some("text/x-python"),
        Some("toml") => Some("text/plain; charset=utf-8"),
        Some("md") => Some("text/markdown; charset=utf-8"),
        Some("json") => Some("application/json"),
        _ => Some("text/plain; charset=utf-8"),
    }
}

fn version_columns() -> &'static str {
    "id, service_id, version_no, source, oss_bucket, oss_prefix, \
     manifest::text AS manifest, file_count, size_bytes, status, change_note, created_at"
}

async fn load_version_row(id: i64) -> Result<VersionRow, String> {
    let pool = database::get_read_pool().map_err(|err| format!("数据库连接失败: {err}"))?;
    let p = database::schema_prefix();
    let sql = format!(
        "SELECT {} FROM {p}mcp_version WHERE id = $1 AND deleted = 0",
        version_columns()
    );
    sqlx::query_as::<_, VersionRow>(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .fetch_optional(&pool)
        .await
        .map_err(|err| format!("查询版本失败: {err}"))?
        .ok_or_else(|| format!("版本不存在：{id}"))
}

fn version_to_view(row: &VersionRow, default_version_id: Option<i64>) -> McpVersionView {
    McpVersionView {
        id: row.id.to_string(),
        version_no: row.version_no,
        source: row.source.clone(),
        oss_prefix: row.oss_prefix.clone(),
        file_count: row.file_count,
        size_bytes: row.size_bytes,
        status: row.status.clone(),
        change_note: row.change_note.clone(),
        is_default: default_version_id == Some(row.id),
        created_at: row.created_at.to_rfc3339(),
    }
}

fn parse_manifest(row: &VersionRow) -> Result<Vec<VersionFile>, String> {
    serde_json::from_str(&row.manifest).map_err(|err| format!("解析版本清单失败: {err}"))
}

/// 版本列表（按版本号倒序）。
pub async fn list_versions(service_id: i64) -> Result<Vec<McpVersionView>, String> {
    let service = load_row(service_id).await?;
    let pool = database::get_read_pool().map_err(|err| format!("数据库连接失败: {err}"))?;
    let p = database::schema_prefix();
    let sql = format!(
        "SELECT {} FROM {p}mcp_version WHERE service_id = $1 AND deleted = 0 \
         ORDER BY version_no DESC",
        version_columns()
    );
    let rows = sqlx::query_as::<_, VersionRow>(sqlx::AssertSqlSafe(sql))
        .bind(service_id)
        .fetch_all(&pool)
        .await
        .map_err(|err| format!("查询版本列表失败: {err}"))?;
    Ok(rows
        .iter()
        .map(|row| version_to_view(row, service.default_version_id))
        .collect())
}

fn validate_version_files(
    input: &[McpVersionFileInput],
) -> Result<Vec<(String, Vec<u8>)>, String> {
    if input.is_empty() {
        return Err("至少提供一个文件（pyproject.toml / main.py / README.md）".to_string());
    }
    if input.len() > MAX_VERSION_FILES {
        return Err(format!("单次最多归档 {MAX_VERSION_FILES} 个文件"));
    }

    let mut files: Vec<(String, Vec<u8>)> = Vec::with_capacity(input.len());
    let mut seen = std::collections::HashSet::new();
    let mut total = 0usize;

    for file in input {
        let path = mcp::runtime::safe_relative_path(&file.path)
            .map_err(|err| err.message().to_string())?;
        let key = path.to_string_lossy().replace('\\', "/");
        if !seen.insert(key.clone()) {
            return Err(format!("重复的文件路径：{key}"));
        }
        let bytes = file.content.as_bytes().to_vec();
        if bytes.is_empty() {
            return Err(format!("文件内容为空：{key}"));
        }
        if bytes.len() > MAX_VERSION_FILE_BYTES {
            return Err(format!(
                "文件 {key} 超过单文件上限（{} MiB）",
                MAX_VERSION_FILE_BYTES / 1024 / 1024
            ));
        }
        total += bytes.len();
        if total > MAX_VERSION_TOTAL_BYTES {
            return Err(format!(
                "版本总体积超过上限（{} MiB）",
                MAX_VERSION_TOTAL_BYTES / 1024 / 1024
            ));
        }
        files.push((key, bytes));
    }

    Ok(files)
}

async fn next_version_no(service_id: i64) -> Result<i32, String> {
    let pool = database::get_write_pool().map_err(|err| format!("数据库连接失败: {err}"))?;
    let p = database::schema_prefix();
    let sql = format!(
        "SELECT COALESCE(MAX(version_no), 0) + 1 FROM {p}mcp_version WHERE service_id = $1"
    );
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .bind(service_id)
        .fetch_one(&pool)
        .await
        .map_err(|err| format!("计算版本号失败: {err}"))
}

/// 归档新版本：文件写入 OSS `{MCP_OSS_PREFIX}/{service}/v{n}/` 并记录 manifest。
///
/// 首个版本会自动成为默认版本；后续版本需显式回滚切换（先版本后修改）。
pub async fn create_version(
    service_id: i64,
    input: McpVersionInput,
    created_by: Option<i64>,
) -> Result<McpVersionView, String> {
    create_version_with_source(service_id, input, created_by, "manual").await
}

/// 归档新版本（指定来源：`manual` / `generated` / `edit`）。
pub async fn create_version_with_source(
    service_id: i64,
    input: McpVersionInput,
    created_by: Option<i64>,
    source: &str,
) -> Result<McpVersionView, String> {
    let source = match source.trim() {
        "manual" | "generated" | "edit" => source.trim().to_string(),
        other => return Err(format!("不支持的版本来源：{other}")),
    };
    let service = load_row(service_id).await?;
    let files = validate_version_files(&input.files)?;
    let version_no = next_version_no(service_id).await?;
    let prefix = format!("{}/{}/v{version_no}", oss_prefix_root(), service.name);

    let s3 = storage::s3::S3Client::from_env()
        .await
        .map_err(|err| format!("对象存储不可用：{}", err.full_message()))?;
    let bucket = s3.config().bucket.clone();

    let mut manifest: Vec<VersionFile> = Vec::with_capacity(files.len());
    let mut size_bytes: i64 = 0;
    for (path, bytes) in &files {
        let key = format!("{prefix}/{path}");
        s3.put_object(&bucket, &key, bytes.clone(), content_type_for(path))
            .await
            .map_err(|err| format!("上传版本文件失败（{path}）：{}", err.full_message()))?;
        size_bytes += i64::try_from(bytes.len()).unwrap_or(i64::MAX);
        manifest.push(VersionFile {
            path: path.clone(),
            sha256: sha256_hex(bytes),
            size: u64::try_from(bytes.len()).unwrap_or(u64::MAX),
        });
    }

    let manifest_json = serde_json::to_string(&manifest)
        .map_err(|err| format!("序列化版本清单失败: {err}"))?;
    let pool = database::get_write_pool().map_err(|err| format!("数据库连接失败: {err}"))?;
    let p = database::schema_prefix();
    let id = next_id() as i64;
    let sql = format!(
        "INSERT INTO {p}mcp_version \
         (id, service_id, version_no, source, oss_bucket, oss_prefix, manifest, \
          file_count, size_bytes, status, change_note, created_by, created_at, deleted) \
         VALUES ($1, $2, $3, $4, $5, $6, $7::jsonb, $8, $9, 'archived', $10, $11, NOW(), 0)"
    );
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind(service_id)
        .bind(version_no)
        .bind(&source)
        .bind(&bucket)
        .bind(&prefix)
        .bind(manifest_json)
        .bind(i32::try_from(manifest.len()).unwrap_or(i32::MAX))
        .bind(size_bytes)
        .bind(input.change_note.as_deref())
        .bind(created_by)
        .execute(&pool)
        .await
        .map_err(|err| format!("写入版本记录失败: {err}"))?;

    if service.default_version_id.is_none() {
        let sql = format!(
            "UPDATE {p}mcp_service SET default_version_id = $2, updated_at = NOW() \
             WHERE id = $1 AND default_version_id IS NULL"
        );
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(service_id)
            .bind(id)
            .execute(&pool)
            .await
            .map_err(|err| format!("设置默认版本失败: {err}"))?;
    }

    info!(mcp_id = service_id, version_no, "MCP 版本已归档");
    let row = load_version_row(id).await?;
    let default_version_id = if service.default_version_id.is_none() {
        Some(id)
    } else {
        service.default_version_id
    };
    Ok(version_to_view(&row, default_version_id))
}

/// 回滚：把指定版本设为默认版本，并停止当前进程（下次启动生效）。
///
/// 只改 `default_version_id`，不改启动命令 —— 这是「版本切换只改默认版本」的关键。
pub async fn rollback_version(service_id: i64, version_id: i64) -> Result<McpVersionView, String> {
    let version = load_version_row(version_id).await?;
    if version.service_id != service_id {
        return Err("版本不属于该服务".to_string());
    }

    // 先停进程，避免旧版本继续对外提供工具（用户随后点击「启动」即用新默认版本）
    let _ = runtime::stop(service_id).await;

    let pool = database::get_write_pool().map_err(|err| format!("数据库连接失败: {err}"))?;
    let p = database::schema_prefix();
    let sql = format!(
        "UPDATE {p}mcp_service SET default_version_id = $2, status = 'offline', pid = NULL, \
         last_error = NULL, updated_at = NOW() WHERE id = $1 AND deleted = 0"
    );
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(service_id)
        .bind(version_id)
        .execute(&pool)
        .await
        .map_err(|err| format!("切换默认版本失败: {err}"))?;

    info!(
        mcp_id = service_id,
        version_no = version.version_no,
        "MCP 默认版本已切换"
    );
    Ok(version_to_view(&version, Some(version_id)))
}

/// 删除版本（软删 + 尽力清理 OSS 对象）；默认版本禁止删除。
pub async fn delete_version(version_id: i64) -> Result<(), String> {
    let version = load_version_row(version_id).await?;
    let service = load_row(version.service_id).await?;
    if service.default_version_id == Some(version_id) {
        return Err("默认版本不能删除，请先切换到其它版本".to_string());
    }

    let pool = database::get_write_pool().map_err(|err| format!("数据库连接失败: {err}"))?;
    let p = database::schema_prefix();
    let sql = format!(
        "UPDATE {p}mcp_version SET deleted = 1 WHERE id = $1 AND deleted = 0"
    );
    let affected = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(version_id)
        .execute(&pool)
        .await
        .map_err(|err| format!("删除版本失败: {err}"))?
        .rows_affected();
    if affected == 0 {
        return Err(format!("版本不存在：{version_id}"));
    }

    // 尽力删除 OSS 对象（失败只告警，不回滚数据库）
    if let (Some(bucket), Some(prefix)) = (
        version.oss_bucket.as_deref(),
        version.oss_prefix.as_deref(),
    ) {
        match (parse_manifest(&version), storage::s3::S3Client::from_env().await) {
            (Ok(files), Ok(s3)) => {
                for file in files {
                    let key = format!("{prefix}/{}", file.path);
                    if let Err(err) = s3.delete_object(bucket, &key).await {
                        warn!(
                            mcp_version = version_id,
                            key = %key,
                            error = %err.full_message(),
                            "删除版本文件失败（忽略）"
                        );
                    }
                }
            }
            (Err(err), _) => warn!(mcp_version = version_id, error = %err, "解析版本清单失败（跳过 OSS 清理）"),
            (_, Err(err)) => warn!(mcp_version = version_id, error = %err.full_message(), "对象存储不可用（跳过 OSS 清理）"),
        }
    }

    // 本地版本缓存目录同步清理（尽力而为；进程只运行默认版本，被删版本不会在用）
    if let Ok(dir) = runtime::version_dir(&service.name, version.version_no)
        && dir.exists()
    {
        match tokio::fs::remove_dir_all(&dir).await {
            Ok(()) => info!(
                mcp_version = version_id,
                path = %dir.display(),
                "已清理版本本机缓存"
            ),
            Err(err) => warn!(
                mcp_version = version_id,
                path = %dir.display(),
                error = %err,
                "清理版本本机缓存失败（忽略）"
            ),
        }
    }

    info!(mcp_version = version_id, "MCP 版本已删除");
    Ok(())
}

/// 清理本机 MCP 缓存：删除每个本地服务下**非默认版本**的 `v{n}` 目录。
///
/// - 运行中的服务跳过（避免删掉正在使用的物化文件）；
/// - 无默认版本（默认版本已删除 / 未设置）视为无可保留版本；
/// - 返回本次删除的目录数，由任务队列维护 cron 按租户 schema 调用。
pub async fn cleanup_version_cache() -> Result<u64, String> {
    let pool = database::get_read_pool().map_err(|err| format!("数据库连接失败: {err}"))?;
    let p = database::schema_prefix();
    let sql = format!(
        "SELECT s.id, s.name, COALESCE(v.version_no, 0) \
         FROM {p}mcp_service s \
         LEFT JOIN {p}mcp_version v ON v.id = s.default_version_id AND v.deleted = 0 \
         WHERE s.deleted = 0 AND s.connection_mode = 'local' ORDER BY s.id ASC"
    );
    let rows: Vec<(i64, String, i32)> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .fetch_all(&pool)
        .await
        .map_err(|err| format!("查询本地 MCP 服务失败: {err}"))?;

    let mut removed = 0u64;
    for (id, name, default_version_no) in rows {
        if runtime::is_running(id).await {
            continue;
        }
        let Ok(dir) = runtime::service_dir(&name) else {
            continue;
        };
        let Ok(mut entries) = tokio::fs::read_dir(&dir).await else {
            continue;
        };
        loop {
            let entry = match entries.next_entry().await {
                Ok(Some(entry)) => entry,
                Ok(None) => break,
                Err(err) => {
                    warn!(mcp_id = id, path = %dir.display(), error = %err, "读取服务缓存目录失败");
                    break;
                }
            };
            let is_dir = entry
                .file_type()
                .await
                .map(|kind| kind.is_dir())
                .unwrap_or(false);
            if !is_dir {
                continue;
            }
            let file_name = entry.file_name();
            let Some(dir_name) = file_name.to_str() else {
                continue;
            };
            let Some(version_no) = runtime::parse_version_dir_name(dir_name) else {
                continue;
            };
            if version_no == default_version_no {
                continue;
            }
            let path = entry.path();
            match tokio::fs::remove_dir_all(&path).await {
                Ok(()) => {
                    removed += 1;
                    info!(
                        mcp_id = id,
                        version_no,
                        path = %path.display(),
                        "已清理非默认版本缓存"
                    );
                }
                Err(err) => warn!(
                    mcp_id = id,
                    version_no,
                    path = %path.display(),
                    error = %err,
                    "清理非默认版本缓存失败（忽略）"
                ),
            }
        }
    }
    Ok(removed)
}

// ======================== 服务变量 ========================



/// 变量列表（只回掩码）。
pub async fn list_vars(service_id: i64) -> Result<Vec<McpVarView>, String> {
    let _ = load_row(service_id).await?;
    let pool = database::get_read_pool().map_err(|err| format!("数据库连接失败: {err}"))?;
    let p = database::schema_prefix();
    let sql = format!(
        "SELECT var_key, is_secret FROM {p}mcp_service_var WHERE service_id = $1 \
         ORDER BY var_key ASC"
    );
    let rows: Vec<(String, i16)> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(service_id)
        .fetch_all(&pool)
        .await
        .map_err(|err| format!("查询服务变量失败: {err}"))?;
    Ok(rows
        .into_iter()
        .map(|(key, is_secret)| McpVarView {
            key,
            is_secret: is_secret != 0,
            masked: "******".to_string(),
        })
        .collect())
}

/// 全量替换变量集：空值等于删除（防覆盖代码默认值，见设计文档 §9.4 坑 01）。
pub async fn save_vars(
    service_id: i64,
    vars: Vec<McpVarInput>,
) -> Result<Vec<McpVarView>, String> {
    let _ = load_row(service_id).await?;
    let pool = database::get_write_pool().map_err(|err| format!("数据库连接失败: {err}"))?;
    let p = database::schema_prefix();

    let mut tx = pool
        .begin()
        .await
        .map_err(|err| format!("开启事务失败: {err}"))?;

    // 已有的密文：值为 `******`（前端掩码占位）时复用，避免「编辑一个变量、
    // 其它变量被清空」的误删。
    let select_sql = format!(
        "SELECT var_key, value_enc FROM {p}mcp_service_var WHERE service_id = $1"
    );
    let existing_rows: Vec<(String, String)> = sqlx::query_as(sqlx::AssertSqlSafe(select_sql))
        .bind(service_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(|err| format!("读取已有变量失败: {err}"))?;
    let existing: HashMap<String, String> = existing_rows.into_iter().collect();

    let delete_sql = format!("DELETE FROM {p}mcp_service_var WHERE service_id = $1");
    sqlx::query(sqlx::AssertSqlSafe(delete_sql))
        .bind(service_id)
        .execute(&mut *tx)
        .await
        .map_err(|err| format!("清理旧变量失败: {err}"))?;

    let insert_sql = format!(
        "INSERT INTO {p}mcp_service_var \
         (id, service_id, var_key, value_enc, is_secret, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, NOW(), NOW())"
    );
    for var in &vars {
        let key = var.key.trim();
        if key.is_empty() {
            continue;
        }
        if key.chars().count() > 128 {
            return Err(format!("变量名过长：{key}"));
        }
        // 空值 = 删除该变量（不得把空串注入进程）；`******` = 沿用已有密文
        if var.value.trim().is_empty() {
            continue;
        }
        let encrypted = if var.value == "******" {
            existing
                .get(key)
                .cloned()
                .ok_or_else(|| format!("变量 {key} 没有已保存的值，请填写新值"))?
        } else {
            encrypt_api_key(&var.value)
                .map_err(|err| format!("加密变量 {key} 失败：{err}"))?
        };
        let id = next_id() as i64;
        sqlx::query(sqlx::AssertSqlSafe(insert_sql.clone()))
            .bind(id)
            .bind(service_id)
            .bind(key)
            .bind(encrypted)
            .bind(if var.is_secret { 1i16 } else { 0i16 })
            .execute(&mut *tx)
            .await
            .map_err(|err| format!("保存变量 {key} 失败: {err}"))?;
    }

    tx.commit()
        .await
        .map_err(|err| format!("提交变量事务失败: {err}"))?;
    info!(mcp_id = service_id, count = vars.len(), "服务变量已保存");
    list_vars(service_id).await
}

/// 工具参数签名（FNV-1a 64 位，写入 `schema_hash` 供发现时比对）。
fn signature_hash(text: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

async fn load_tool(service_id: i64, tool_name: &str) -> Result<Option<ToolRow>, String> {
    let pool = database::get_read_pool().map_err(|err| format!("数据库连接失败: {err}"))?;
    let p = database::schema_prefix();
    let sql = format!(
        "SELECT tool_name, description, input_schema, read_only, requires_confirm \
         FROM {p}mcp_tool WHERE service_id = $1 AND tool_name = $2 AND deleted = 0"
    );
    sqlx::query_as::<_, ToolRow>(sqlx::AssertSqlSafe(sql))
        .bind(service_id)
        .bind(tool_name)
        .fetch_optional(&pool)
        .await
        .map_err(|err| format!("查询工具失败: {err}"))
}

/// 已发现工具列表。
pub async fn list_tools(service_id: i64) -> Result<Vec<McpToolView>, String> {
    let _ = load_row(service_id).await?;
    let pool = database::get_read_pool().map_err(|err| format!("数据库连接失败: {err}"))?;
    let p = database::schema_prefix();
    let sql = format!(
        "SELECT tool_name, description, input_schema, read_only, requires_confirm \
         FROM {p}mcp_tool WHERE service_id = $1 AND deleted = 0 AND enabled = 1 \
         ORDER BY tool_name ASC"
    );
    let rows = sqlx::query_as::<_, ToolRow>(sqlx::AssertSqlSafe(sql))
        .bind(service_id)
        .fetch_all(&pool)
        .await
        .map_err(|err| format!("查询工具列表失败: {err}"))?;
    Ok(rows
        .into_iter()
        .map(|row| McpToolView {
            name: row.tool_name,
            description: row.description,
            input_schema: serde_json::from_str(&row.input_schema)
                .unwrap_or(serde_json::Value::Object(serde_json::Map::new())),
            read_only: row.read_only != 0,
            requires_confirm: row.requires_confirm != 0,
        })
        .collect())
}

/// 测试连接。
///
/// 与 `ops_service::test_connection` 一致：**不可达不返回 5xx**，而是 `ok=false`，
/// 同时把状态与错误摘要写回 `mcp_service`。
pub async fn test_connection(id: i64) -> Result<McpHealthView, String> {
    let row = load_row(id).await?;
    let transport = row.transport.clone();
    let endpoint = row.endpoint_url.clone();
    let started = Instant::now();

    let outcome = match build_client(&row) {
        Ok(client) => client.list_tools().await.map_err(client_error),
        Err(message) => Err(message),
    };

    let latency_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    let pool = database::get_write_pool().map_err(|err| format!("数据库连接失败: {err}"))?;

    match outcome {
        Ok(tools) => {
            update_status(&pool, id, "online", None).await?;
            info!(mcp_id = id, tool_count = tools.len(), "MCP 测试连接成功");
            Ok(McpHealthView {
                ok: true,
                transport,
                endpoint,
                latency_ms,
                tool_count: tools.len(),
                error: None,
            })
        }
        Err(message) => {
            let excerpt = truncate_chars(&message, ERROR_EXCERPT_CHARS);
            warn!(mcp_id = id, error = %excerpt, "MCP 测试连接失败");
            update_status(&pool, id, "error", Some(&excerpt)).await?;
            Ok(McpHealthView {
                ok: false,
                transport,
                endpoint,
                latency_ms,
                tool_count: 0,
                error: Some(excerpt),
            })
        }
    }
}

/// 发现工具：`tools/list` → upsert `mcp_tool`，远端已移除的工具软删。
pub async fn discover_tools(id: i64) -> Result<Vec<McpToolView>, String> {
    let row = load_row(id).await?;
    let client = build_client(&row)?;
    let tools = client.list_tools().await.map_err(client_error)?;

    let pool = database::get_write_pool().map_err(|err| format!("数据库连接失败: {err}"))?;
    let p = database::schema_prefix();
    let mut names: Vec<String> = Vec::with_capacity(tools.len());

    for tool in &tools {
        let tool_name = tool.name.trim();
        if tool_name.is_empty() {
            continue;
        }
        if tool_name.chars().count() > MAX_TOOL_NAME_LEN {
            warn!(mcp_id = id, tool = %tool_name, "工具名过长，已跳过");
            continue;
        }
        names.push(tool_name.to_string());

        let schema_hash = signature_hash(&tool.schema_signature());
        let sql = format!(
            "INSERT INTO {p}mcp_tool \
             (id, service_id, tool_name, description, input_schema, output_schema, \
              read_only, requires_confirm, schema_hash, enabled, discovered_at, deleted) \
             VALUES ($1, $2, $3, $4, $5::jsonb, NULL, $6, $7, $8, 1, NOW(), 0) \
             ON CONFLICT (service_id, tool_name) WHERE deleted = 0 DO UPDATE SET \
              description = EXCLUDED.description, input_schema = EXCLUDED.input_schema, \
              read_only = EXCLUDED.read_only, requires_confirm = EXCLUDED.requires_confirm, \
              schema_hash = EXCLUDED.schema_hash, enabled = 1, \
              discovered_at = NOW(), deleted = 0"
        );
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(next_id() as i64)
            .bind(id)
            .bind(tool_name)
            .bind(tool.description.as_deref())
            .bind(serde_json::to_string(&tool.input_schema).unwrap_or_else(|_| "{}".to_string()))
            .bind(if tool.read_only { 1i16 } else { 0i16 })
            .bind(if tool.requires_confirm { 1i16 } else { 0i16 })
            .bind(schema_hash)
            .execute(&pool)
            .await
            .map_err(|err| format!("保存工具 {tool_name} 失败: {err}"))?;
    }

    // 远端已移除的工具：软删（同步解绑，避免 Agent 继续调用不存在的工具）
    if !names.is_empty() {
        let sql = format!(
            "UPDATE {p}mcp_tool SET deleted = 1 \
             WHERE service_id = $1 AND deleted = 0 AND tool_name <> ALL($2::text[])"
        );
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(id)
            .bind(&names)
            .execute(&pool)
            .await
            .map_err(|err| format!("清理失效工具失败: {err}"))?;
    }

    update_status(&pool, id, "online", None).await?;
    info!(mcp_id = id, tool_count = names.len(), "MCP 工具发现完成");
    list_tools(id).await
}

// ======================== 生成器（P3） ========================

/// 生成器专用：按名字复用或创建 `local` 服务（transport=streamable_http）。
pub async fn ensure_generated_service(
    name: &str,
    display_name: &str,
    port: i32,
) -> Result<i64, String> {
    let name = normalize_name(name)?;
    let display = display_name.trim();
    let pool = database::get_write_pool().map_err(|err| format!("数据库连接失败: {err}"))?;
    let p = database::schema_prefix();

    let existing_sql = format!("SELECT id FROM {p}mcp_service WHERE name = $1 AND deleted = 0");
    if let Some(id) = sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(existing_sql))
        .bind(&name)
        .fetch_optional(&pool)
        .await
        .map_err(|err| format!("查询服务失败: {err}"))?
    {
        return Ok(id);
    }

    let id = next_id() as i64;
    let sql = format!(
        "INSERT INTO {p}mcp_service \
         (id, name, display_name, description, transport, connection_mode, port, package_name, \
          status, created_at, updated_at, deleted) \
         VALUES ($1, $2, $3, '生成器创建', 'streamable_http', 'local', $4, $2, 'draft', NOW(), NOW(), 0) \
         ON CONFLICT (name) WHERE deleted = 0 DO NOTHING"
    );
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind(&name)
        .bind(if display.is_empty() { None } else { Some(display) })
        .bind(port)
        .execute(&pool)
        .await
        .map_err(|err| format!("创建生成服务失败: {err}"))?;

    // 并发插入时以先到者为准
    let id_sql = format!("SELECT id FROM {p}mcp_service WHERE name = $1 AND deleted = 0");
    sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(id_sql))
        .bind(&name)
        .fetch_one(&pool)
        .await
        .map_err(|err| format!("读取生成服务失败: {err}"))
}

async fn chat_with_prompt(
    system: &str,
    user: &str,
    model: Option<&str>,
) -> Result<String, String> {
    use database::models::{ChatMessage, LLMChatRequest};

    let router = crate::llm_gateway_service::LLMRouter::new();
    router.refresh_providers().await?;
    let request = LLMChatRequest {
        messages: vec![
            ChatMessage {
                role: "system".to_string(),
                content: system.to_string(),
                content_parts: None,
            },
            ChatMessage {
                role: "user".to_string(),
                content: user.to_string(),
                content_parts: None,
            },
        ],
        model: model.map(str::to_string),
        temperature: Some(0.2),
        max_tokens: Some(8000),
        stream: Some(false),
        user_id: None,
        conv_id: None,
    };
    router.chat(request).await.map(|response| response.content)
}

/// 调模型生成 MCP 源码（输出为 `=== FILE: <path> ===` 分隔的三文件）。
pub async fn generate_source(
    service_name: &str,
    port: u16,
    requirement: &str,
    model: Option<&str>,
) -> Result<String, String> {
    let system = mcp::spec::build_generate_prompt(service_name, port, requirement);
    let user = format!(
        "请生成服务 {service_name}，监听端口 {port}。业务需求：\n{requirement}"
    );
    chat_with_prompt(&system, &user, model).await
}

/// 校验失败后带错误修复一次（仍输出完整三文件）。
pub async fn repair_source(
    previous_output: &str,
    errors: &[String],
    service_name: &str,
    port: u16,
    requirement: &str,
    model: Option<&str>,
) -> Result<String, String> {
    let system = format!(
        "{}\n\n上一次输出未通过平台校验。请修复所有错误后，重新输出**完整的三文件**（不要只输出片段）。",
        mcp::spec::build_generate_prompt(service_name, port, requirement)
    );
    let previous: String = previous_output.chars().take(20_000).collect();
    let error_list = errors
        .iter()
        .map(|error| format!("- {error}"))
        .collect::<Vec<_>>()
        .join("\n");
    let user = format!("校验错误：\n{error_list}\n\n上一次输出：\n{previous}");
    chat_with_prompt(&system, &user, model).await
}

// ======================== 本机运行（P2） ========================

fn start_timeout_secs() -> u64 {
    std::env::var("MCP_START_TIMEOUT_SECS")
        .ok()
        .and_then(|value| value.trim().parse::<u64>().ok())
        .filter(|value| *value > 0)
        .unwrap_or(30)
}

/// 解密全部服务变量（仅用于注入子进程；绝不回显）。
async fn load_vars_plain(service_id: i64) -> Result<Vec<(String, String)>, String> {
    let pool = database::get_read_pool().map_err(|err| format!("数据库连接失败: {err}"))?;
    let p = database::schema_prefix();
    let sql = format!(
        "SELECT var_key, value_enc FROM {p}mcp_service_var WHERE service_id = $1 \
         ORDER BY var_key ASC"
    );
    let rows: Vec<(String, String)> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(service_id)
        .fetch_all(&pool)
        .await
        .map_err(|err| format!("查询服务变量失败: {err}"))?;
    let mut vars = Vec::with_capacity(rows.len());
    for (key, encrypted) in rows {
        let value =
            decrypt_api_key(&encrypted).map_err(|err| format!("解密变量 {key} 失败：{err}"))?;
        vars.push((key, value));
    }
    Ok(vars)
}

/// 从 OSS 物化默认版本到本机缓存目录，并逐文件校验 sha256。
async fn materialize_version(
    service: &ServiceRow,
    version: &VersionRow,
) -> Result<PathBuf, String> {
    let dir = runtime::version_dir(&service.name, version.version_no)
        .map_err(|err| err.message().to_string())?;
    let files = parse_manifest(version)?;
    if files.is_empty() {
        return Err("版本清单为空，无法物化".to_string());
    }
    let bucket = version
        .oss_bucket
        .clone()
        .ok_or_else(|| "版本缺少 OSS bucket".to_string())?;
    let prefix = version
        .oss_prefix
        .clone()
        .ok_or_else(|| "版本缺少 OSS 前缀".to_string())?;
    let s3 = storage::s3::S3Client::from_env()
        .await
        .map_err(|err| format!("对象存储不可用：{}", err.full_message()))?;

    if dir.exists() {
        tokio::fs::remove_dir_all(&dir)
            .await
            .map_err(|err| format!("清理旧缓存失败: {err}"))?;
    }
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(|err| format!("创建缓存目录失败: {err}"))?;

    for file in &files {
        let relative = runtime::safe_relative_path(&file.path)
            .map_err(|err| err.message().to_string())?;
        let key = format!("{prefix}/{}", file.path);
        let bytes = s3.get_object_bytes(&bucket, &key).await.map_err(|err| {
            format!("下载版本文件失败（{}）：{}", file.path, err.full_message())
        })?;
        if !file.sha256.is_empty() && sha256_hex(&bytes) != file.sha256 {
            return Err(format!("版本文件校验失败（sha256 不一致）：{}", file.path));
        }
        let target = dir.join(&relative);
        if let Some(parent) = target.parent() {
            tokio::fs::create_dir_all(parent)
                .await
                .map_err(|err| format!("创建目录失败: {err}"))?;
        }
        tokio::fs::write(&target, &bytes)
            .await
            .map_err(|err| format!("写入版本文件失败（{}）：{err}", file.path))?;
    }

    Ok(dir)
}

async fn update_runtime_state(
    pool: &sqlx::PgPool,
    id: i64,
    status: &str,
    pid: Option<i32>,
    port: Option<i32>,
    last_error: Option<&str>,
) -> Result<(), String> {
    let p = database::schema_prefix();
    let sql = format!(
        "UPDATE {p}mcp_service SET status = $2, pid = $3, port = COALESCE($4, port), \
         last_error = $5, updated_at = NOW() WHERE id = $1 AND deleted = 0"
    );
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind(status)
        .bind(pid)
        .bind(port)
        .bind(last_error)
        .execute(pool)
        .await
        .map_err(|err| format!("更新运行状态失败: {err}"))?;
    Ok(())
}

async fn insert_runtime_session(
    pool: &sqlx::PgPool,
    service_id: i64,
    version_id: i64,
    pid: i32,
    port: i32,
    status: &str,
    log_excerpt: &str,
) -> Result<(), String> {
    let p = database::schema_prefix();
    let sql = format!(
        "INSERT INTO {p}mcp_runtime_session \
         (id, service_id, version_id, pid, port, status, log_excerpt, started_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, NOW())"
    );
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(next_id() as i64)
        .bind(service_id)
        .bind(version_id)
        .bind(pid)
        .bind(port)
        .bind(status)
        .bind(log_excerpt)
        .execute(pool)
        .await
        .map_err(|err| format!("写入运行记录失败: {err}"))?;
    Ok(())
}

/// 启动本机 MCP：物化默认版本 → 注入变量 → 拉进程 → 等待 `tools/list` 就绪 → 自动发现工具。
pub async fn start_service(id: i64) -> Result<McpStartView, String> {
    let service = load_row(id).await?;
    if service.connection_mode != "local" {
        return Err("远程 MCP 无需本地启动；请直接使用「测试连接」".to_string());
    }
    let Some(version_id) = service.default_version_id else {
        return Err("尚无默认版本：请先归档版本".to_string());
    };
    let version = load_version_row(version_id).await?;
    let dir = materialize_version(&service, &version).await?;

    let vars = load_vars_plain(id).await?;
    let (range_start, range_end) = runtime::port_range();
    let configured_port = service
        .port
        .and_then(|port| u16::try_from(port).ok())
        .filter(|port| *port > 0);
    let port = match configured_port {
        Some(port) => port,
        None => runtime::pick_free_port(range_start, range_end)
            .ok_or_else(|| format!("端口区间 {range_start}-{range_end} 已用尽"))?,
    };

    let (command, mut args) = match service
        .start_command
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(line) => {
            runtime::split_command_line(line).map_err(|err| err.message().to_string())?
        }
        None => {
            let target = service
                .package_name
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .unwrap_or(service.name.as_str());
            (
                "uvx".to_string(),
                vec![
                    "--from".to_string(),
                    dir.to_string_lossy().to_string(),
                    target.to_string(),
                ],
            )
        }
    };
    if !args.iter().any(|arg| arg == "--transport") {
        args.push("--transport".to_string());
        args.push("streamable-http".to_string());
    }
    if !args.iter().any(|arg| arg == "--port") {
        args.push("--port".to_string());
        args.push(port.to_string());
    }

    let secret_values: Vec<String> = vars.iter().map(|(_, value)| value.clone()).collect();
    let started = runtime::start(RuntimeSpec {
        service_id: id,
        command,
        args,
        cwd: dir,
        env: vars,
        secret_values,
    })
    .await
    .map_err(|err| err.message().to_string())?;

    let endpoint = format!("http://127.0.0.1:{port}/mcp");
    let client = McpClient::new(
        McpClientConfig::new(&endpoint).with_timeout(Duration::from_secs(5)),
    )
    .map_err(|err| err.message().to_string())?;

    let timeout_secs = start_timeout_secs();
    let deadline = Instant::now() + Duration::from_secs(timeout_secs);
    let mut tool_count: Option<usize> = None;
    let mut last_error = String::new();

    loop {
        match client.list_tools().await {
            Ok(tools) => {
                tool_count = Some(tools.len());
                break;
            }
            Err(err) => {
                last_error = client_error(err);
                if Instant::now() >= deadline {
                    break;
                }
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
        }
    }

    let pool = database::get_write_pool().map_err(|err| format!("数据库连接失败: {err}"))?;
    let log_excerpt = truncate_chars(&runtime::logs(id).join("\n"), 64 * 1024);

    if let Some(count) = tool_count {
        let pid = i32::try_from(started.pid).unwrap_or(i32::MAX);
        update_runtime_state(&pool, id, "online", Some(pid), Some(i32::from(port)), None).await?;
        insert_runtime_session(
            &pool,
            id,
            version_id,
            pid,
            i32::from(port),
            "online",
            &log_excerpt,
        )
        .await?;
        if let Err(err) = discover_tools(id).await {
            warn!(mcp_id = id, error = %err, "启动后自动发现工具失败（可手动重试）");
        }
        info!(
            mcp_id = id,
            pid = started.pid,
            port,
            tool_count = count,
            "本机 MCP 已启动"
        );
        return Ok(McpStartView {
            pid: started.pid,
            port,
            tool_count: count,
        });
    }

    let _ = runtime::stop(id).await;
    let detail = truncate_chars(
        &format!("启动超时（{timeout_secs}s）：{last_error}"),
        ERROR_EXCERPT_CHARS,
    );
    update_runtime_state(
        &pool,
        id,
        "error",
        None,
        Some(i32::from(port)),
        Some(&detail),
    )
    .await?;
    let pid = i32::try_from(started.pid).unwrap_or(i32::MAX);
    let _ = insert_runtime_session(
        &pool,
        id,
        version_id,
        pid,
        i32::from(port),
        "failed",
        &truncate_chars(&runtime::logs(id).join("\n"), 64 * 1024),
    )
    .await;
    warn!(mcp_id = id, error = %detail, "本机 MCP 启动失败");
    Err(detail)
}

/// 停止本机 MCP（幂等）。
pub async fn stop_service(id: i64) -> Result<bool, String> {
    let _ = load_row(id).await?;
    let stopped = runtime::stop(id)
        .await
        .map_err(|err| err.message().to_string())?;

    let pool = database::get_write_pool().map_err(|err| format!("数据库连接失败: {err}"))?;
    update_runtime_state(&pool, id, "offline", None, None, None).await?;

    let p = database::schema_prefix();
    let sql = format!(
        "UPDATE {p}mcp_runtime_session SET status = 'stopped', stopped_at = NOW() \
         WHERE service_id = $1 AND stopped_at IS NULL"
    );
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .execute(&pool)
        .await
        .map_err(|err| format!("更新运行记录失败: {err}"))?;

    info!(mcp_id = id, stopped, "本机 MCP 已停止");
    Ok(stopped)
}

/// 启动日志：优先内存缓冲，进程未运行时回退到最近一次运行记录。
pub async fn service_logs(id: i64) -> Result<McpLogsView, String> {
    let _ = load_row(id).await?;
    let running = runtime::is_running(id).await;
    let mut lines = runtime::logs(id);
    if lines.is_empty() {
        let pool = database::get_read_pool().map_err(|err| format!("数据库连接失败: {err}"))?;
        let p = database::schema_prefix();
        let sql = format!(
            "SELECT log_excerpt FROM {p}mcp_runtime_session \
             WHERE service_id = $1 AND log_excerpt IS NOT NULL \
             ORDER BY started_at DESC LIMIT 1"
        );
        if let Ok(Some(excerpt)) = sqlx::query_scalar::<_, String>(sqlx::AssertSqlSafe(sql))
            .bind(id)
            .fetch_optional(&pool)
            .await
        {
            lines = excerpt.lines().map(str::to_string).collect();
        }
    }
    Ok(McpLogsView {
        running,
        pid: runtime::pid_of(id),
        lines,
    })
}

/// 进程退出时关闭所有托管进程（由 bootstrap 调用）。
pub async fn shutdown_runtime() {
    runtime::stop_all().await;
}

/// 执行工具（写操作需 `confirm = true`；结果与耗时写入审计表）。



pub async fn execute_tool(
    service_id: i64,
    tool_name: &str,
    arguments: Value,
    confirm: bool,
    user_id: Option<i64>,
    trace_id: Option<&str>,
) -> Result<McpToolCallView, String> {
    let name = tool_name.trim();
    if name.is_empty() {
        return Err("工具名不能为空".to_string());
    }
    if !arguments.is_object() {
        return Err("工具入参必须是 JSON 对象".to_string());
    }

    let row = load_row(service_id).await?;
    let tool = load_tool(service_id, name)
        .await?
        .ok_or_else(|| format!("工具不存在：{name}"))?;
    if tool.read_only == 0 && !confirm {
        return Err(format!("工具 {name} 会修改远端状态，请确认后执行"));
    }
    if tool.requires_confirm != 0 && !confirm {
        return Err(format!("工具 {name} 需要二次确认"));
    }

    let client = build_client(&row)?;
    let started = Instant::now();
    let outcome = client.call_tool(name, arguments.clone()).await;
    let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);

    let (status, result, error_text) = match outcome {
        Ok(value) => ("success".to_string(), Some(value), None),
        Err(err) => ("failed".to_string(), None, Some(client_error(err))),
    };

    // 审计：入参脱敏、结果截断；审计写入失败只告警，不影响调用结果返回
    let pool = database::get_write_pool().map_err(|err| format!("数据库连接失败: {err}"))?;
    let p = database::schema_prefix();
    let excerpt = result
        .as_ref()
        .map(|value| truncate_chars(&value.to_string(), RESULT_EXCERPT_CHARS));
    let args_json = serde_json::to_string(&redacted_args(&arguments))
        .unwrap_or_else(|_| "{}".to_string());
    let sql = format!(
        "INSERT INTO {p}mcp_tool_call \
         (id, service_id, tool_name, args_redacted, status, duration_ms, error, \
          result_excerpt, user_id, trace_id, created_at) \
         VALUES ($1, $2, $3, $4::jsonb, $5, $6, $7, $8, $9, $10, NOW())"
    );
    if let Err(err) = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(next_id() as i64)
        .bind(service_id)
        .bind(name)
        .bind(args_json)
        .bind(&status)
        .bind(i64::try_from(duration_ms).unwrap_or(i64::MAX))
        .bind(error_text.as_deref())
        .bind(excerpt.as_deref())
        .bind(user_id)
        .bind(trace_id)
        .execute(&pool)
        .await
    {
        warn!(mcp_id = service_id, tool = %name, error = %err, "写入工具调用审计失败");
    }

    if status == "success" {
        info!(mcp_id = service_id, tool = %name, duration_ms, "MCP 工具执行成功");
    } else {
        warn!(mcp_id = service_id, tool = %name, duration_ms, "MCP 工具执行失败");
    }

    Ok(McpToolCallView {
        tool_name: name.to_string(),
        status,
        duration_ms,
        result,
        error: error_text,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn service_name_is_restricted_to_safe_chars() {
        assert_eq!(normalize_name(" tower-mcp ").unwrap(), "tower-mcp");
        assert!(normalize_name("").is_err());
        assert!(normalize_name("bad name").is_err());
        assert!(normalize_name("bad/name").is_err());
        assert!(normalize_name("tenant_a.mcp").is_ok());
    }

    #[test]
    fn transport_defaults_to_streamable_http() {
        assert_eq!(
            transport_of(None).unwrap(),
            McpTransport::StreamableHttp
        );
        assert_eq!(
            transport_of(Some("streamable-http")).unwrap(),
            McpTransport::StreamableHttp
        );
        assert!(transport_of(Some("grpc")).is_err());
    }

    #[test]
    fn connection_mode_defaults_to_remote() {
        assert_eq!(connection_mode_of(None).unwrap(), "remote");
        assert_eq!(connection_mode_of(Some("local")).unwrap(), "local");
        assert!(connection_mode_of(Some("cluster")).is_err());
    }

    #[test]
    fn redaction_covers_common_secret_keys() {
        let value = json!({
            "host": "tower.example.com",
            "token": "abc",
            "password": "p",
            "clientSecret": "s",
            "api_key": "k",
            "job_id": "j-1"
        });
        let redacted = redacted_args(&value);
        assert_eq!(redacted["host"], "tower.example.com");
        assert_eq!(redacted["job_id"], "j-1");
        assert_eq!(redacted["token"], "******");
        assert_eq!(redacted["password"], "******");
        assert_eq!(redacted["clientSecret"], "******");
        assert_eq!(redacted["api_key"], "******");
    }

    #[test]
    fn redaction_keeps_non_object_input() {
        assert_eq!(redacted_args(&json!("plain")), json!("plain"));
    }

    #[test]
    fn signature_hash_is_stable_and_16_chars() {
        let first = signature_hash("{\"a\":1}");
        let second = signature_hash("{\"a\":1}");
        assert_eq!(first, second);
        assert_eq!(first.len(), 16);
        assert_ne!(first, signature_hash("{\"a\":2}"));
    }

    #[test]
    fn truncate_respects_char_boundaries() {
        assert_eq!(truncate_chars("一二三四五", 3), "一二三…");
        assert_eq!(truncate_chars("abc", 10), "abc");
    }
}







