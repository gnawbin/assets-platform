//! 图形远程桌面（VNC / RDP）Service
//!
//! 归属：[`docs/运维终端/远程桌面（RDP+VNC）实施方案.md`](../../../../../docs/运维终端/远程桌面（RDP+VNC）实施方案.md) §4.3
//!
//! 分层与 `ssh_service` / `sftp_service` 一致：本层是唯一业务入口，不认识 HTTP / Tauri：
//! - 目标配置 CRUD（`ops_desktop_target`，VNC 密码只以 AES-256-GCM 密文落库）
//! - 探活（`probe`：只建连不握手，判定是 VNC 还是 RDP）
//! - 会话 hub（进程内 `DashMap` + `Notify` 取消信号）+ 审计行（`ops_desktop_session`）
//!
//! 四条硬约束：
//! 1. **凭证只进不出**：视图只有 `credential_hint`，密文列 `#[serde(skip)]`；
//! 2. **准入先于连接**：`allowlist.resolve()` 在建会话时就跑一遍（提前失败，不是连上再断）；
//! 3. **审计不依赖 task-local schema**：WS 路由没有 auth 中间件，收尾时用
//!    `database::with_schema(entry.schema, ...)` 显式还原租户上下文；
//! 4. **只读不是服务端强制**：`view_only` 只回传给前端（字节透明，服务端无法区分方向）。

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use dashmap::DashMap;
use database::models::OpsDesktopTarget;
use remote_desktop::{DesktopProtocol, DesktopTargetSpec, HostAllowlist, ProbeReport, RelayLimits};
use serde::{Deserialize, Serialize};
use tokio::sync::Notify;
use tracing::{info, warn};
use utils::crypto::{decrypt_api_key, encrypt_api_key};
use utils::snowflake::next_id;

/// `ops_desktop_target` 全列（`RETURNING` / `SELECT` 共用，保证 `FromRow` 字段对齐）
const TARGET_COLUMNS: &str = "id, target_name, protocol, host, port, asset_id, credential_hint, \
     auth_config_enc, view_only, max_sessions, connect_timeout_secs, description, enabled, \
     last_connected_at, last_error, created_by, created_at, updated_by, updated_at, deleted";

/// 单用户默认并发会话上限
const DEFAULT_MAX_SESSIONS_PER_USER: usize = 2;
/// 默认空闲超时（秒）：按「最后一次 WS 帧」计
const DEFAULT_IDLE_TIMEOUT_SECS: u64 = 900;
/// 默认连接超时（秒）
const DEFAULT_CONNECT_TIMEOUT_SECS: u32 = 10;
/// 默认一次性票据有效期（秒）；`DESKTOP_TICKET_TTL_SECS` 可覆盖（与 api 层 `desktop_ticket` 同键）
const DEFAULT_TICKET_TTL_SECS: u64 = 60;
/// 陈旧「未连上」会话的回收宽限期下限（秒）
const STALE_OPEN_GRACE_SECS: u64 = 120;
/// 陈旧会话回收任务扫描间隔（秒），与 ssh / sandbox 的空闲回收同频
const REAPER_INTERVAL_SECS: u64 = 30;
/// 关闭原因：票据过期仍未连上（打开会话后浏览器没建 WS / 建 WS 前就关了页签）
pub const REASON_TICKET_EXPIRED: &str = "ticket_expired";
/// 关闭原因：WS 升级前上游建连失败（目标机 / Devolutions Gateway 连不上，HTTP 502）
///
/// 取值对齐表注释里的枚举（`client_closed / target_closed / idle_timeout / forced / error`）；
/// 有 `error` 字段时 `finalize_session_row` 会把 `state` 写成 `failed`。
pub const REASON_UPSTREAM_FAILED: &str = "error";

// ======================== 配置 ========================

/// 运行时配置（首次读取后缓存；改了环境变量需重启，与 `ssh_service` 一致）
struct DesktopConfig {
    enabled: bool,
    max_sessions_per_user: usize,
    idle_timeout_secs: u64,
    allowlist: HostAllowlist,
}

fn config() -> &'static DesktopConfig {
    static CONFIG: OnceLock<DesktopConfig> = OnceLock::new();
    CONFIG.get_or_init(|| {
        let allowlist = HostAllowlist::from_env().unwrap_or_else(|err| {
            // 配置错就全拒（安全优先），不要静默放行
            warn!(error = %err, "DESKTOP_ALLOWED_CIDRS / DESKTOP_ALLOWED_PORTS 解析失败，远程桌面目标将全部被拒绝");
            HostAllowlist::new(Vec::new(), Vec::new())
        });
        DesktopConfig {
            enabled: env_bool("OPS_DESKTOP_ENABLED", false),
            max_sessions_per_user: env_parse("DESKTOP_MAX_SESSIONS_PER_USER")
                .unwrap_or(DEFAULT_MAX_SESSIONS_PER_USER),
            idle_timeout_secs: env_parse("DESKTOP_IDLE_TIMEOUT_SECS")
                .unwrap_or(DEFAULT_IDLE_TIMEOUT_SECS),
            allowlist,
        }
    })
}

/// 功能总开关（默认关闭）
#[must_use]
pub fn is_enabled() -> bool {
    config().enabled
}

/// 中继限制（api 层泵读取）
#[must_use]
pub fn relay_limits() -> RelayLimits {
    RelayLimits {
        idle_timeout_secs: config().idle_timeout_secs,
        max_bytes: 0,
    }
}

/// 准入规则（建连时用；**不要在别处重新解析环境变量**）
#[must_use]
pub fn allowlist() -> &'static HostAllowlist {
    &config().allowlist
}

fn env_bool(key: &str, default: bool) -> bool {
    std::env::var(key).ok().map_or(default, |value| {
        let value = value.trim().to_ascii_lowercase();
        value == "1" || value == "true" || value == "yes"
    })
}

fn env_parse<T: std::str::FromStr>(key: &str) -> Option<T> {
    std::env::var(key)
        .ok()
        .and_then(|value| value.trim().parse::<T>().ok())
}
// ======================== 入参 / 视图 DTO ========================

/// 新建 / 编辑目标的入参
///
/// 编辑时 `password` 缺省 = **保留原凭证**（与 SSH 的「凭证缺省即保留」口径一致）。
#[derive(Debug, Clone, Default, Serialize, Deserialize, utoipa::ToSchema)]
pub struct DesktopTargetInput {
    /// 目标别名（同租户内唯一）
    #[serde(alias = "targetName")]
    pub name: String,
    /// 协议：vnc / rdp
    pub protocol: String,
    /// 目标 IP 或主机名（不含 scheme）
    pub host: String,
    /// 端口，缺省按协议取 5900 / 3389
    #[serde(default)]
    pub port: Option<u16>,
    /// 绑定的资产台账 id（软引用）
    #[serde(default, alias = "assetId")]
    pub asset_id: Option<i64>,
    /// VNC 密码（可选；平台代管时才填，密文落库）
    #[serde(default)]
    pub password: Option<String>,
    /// 前端强制只读
    #[serde(default, alias = "viewOnly")]
    pub view_only: Option<bool>,
    /// 单目标并发上限
    #[serde(default, alias = "maxSessions")]
    pub max_sessions: Option<i32>,
    /// 备注
    #[serde(default)]
    pub description: Option<String>,
    /// 连接超时（秒）
    #[serde(default, alias = "connectTimeoutSecs")]
    pub connect_timeout_secs: Option<u32>,
    /// 是否启用
    #[serde(default)]
    pub enabled: Option<bool>,
}

/// 目标视图（**不含任何凭证字段**）
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct DesktopTargetView {
    /// 目标 id（字符串，避免前端大整数精度丢失）
    pub id: String,
    /// 别名
    pub name: String,
    /// 协议：vnc / rdp
    pub protocol: String,
    /// 目标主机
    pub host: String,
    /// 端口
    pub port: u16,
    /// 是否已配置凭证
    pub has_credential: bool,
    /// 凭证提示（绝不含明文）
    pub credential_hint: Option<String>,
    /// 前端强制只读
    pub view_only: bool,
    /// 单目标并发上限
    pub max_sessions: i32,
    /// 绑定的资产 id
    pub asset_id: Option<String>,
    /// 备注
    pub description: Option<String>,
    /// 连接超时（秒）
    pub connect_timeout_secs: u32,
    /// 是否启用
    pub enabled: bool,
    /// 最近一次成功连接时间（RFC3339）
    pub last_connected_at: Option<String>,
    /// 最近一次失败原因
    pub last_error: Option<String>,
    /// 创建时间（RFC3339）
    pub created_at: Option<String>,
    /// 更新时间（RFC3339）
    pub updated_at: Option<String>,
}

/// 探活视图
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct DesktopProbeView {
    /// 期望协议（来自目标配置）
    pub expected: String,
    /// 实际探测到的协议（`None` = 没认出来）
    pub detected: Option<String>,
    /// 首包（VNC banner 文本 / RDP 响应十六进制）
    pub banner: Option<String>,
    /// 解析后的地址
    pub addr: String,
    /// 耗时（毫秒）
    pub latency_ms: u64,
}

/// 会话视图（审计口径）
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct DesktopSessionView {
    /// 会话 id
    pub id: String,
    /// 目标 id
    pub target_id: String,
    /// 目标别名
    pub target_name: String,
    /// 发起用户 id
    pub user_id: String,
    /// 协议
    pub protocol: String,
    /// 状态：opening / active / closed / failed
    pub state: String,
    /// 客户端 IP
    pub client_ip: Option<String>,
    /// 开始时间（RFC3339）
    pub started_at: Option<String>,
    /// 结束时间（RFC3339）
    pub ended_at: Option<String>,
    /// 客户端 → 目标机 字节数
    pub bytes_in: i64,
    /// 目标机 → 客户端 字节数
    pub bytes_out: i64,
    /// 关闭原因
    pub close_reason: Option<String>,
    /// 失败原因
    pub error: Option<String>,
}

/// 开会话的结果（api 层据此签一次性票据）
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct OpenDesktopSession {
    /// 会话 id（字符串）
    pub session_id: String,
    /// 协议
    pub protocol: String,
    /// 前端是否只读
    pub view_only: bool,
    /// 目标别名
    pub target_name: String,
    /// 目标主机
    pub host: String,
    /// 目标端口
    pub port: u16,
    /// VNC 密码（仅当平台代管凭证时返回；只回给会话发起人，前端据此完成 RFB 认证）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vnc_password: Option<String>,
}

/// WS 升级成功后交给 api 层的会话句柄
#[derive(Debug, Clone)]
pub struct DesktopSessionHandle {
    /// 取消信号（`DELETE /sessions/{id}` 触发）
    pub cancel: Arc<Notify>,
    /// 客户端 → 目标机 字节计数
    pub bytes_in: Arc<AtomicU64>,
    /// 目标机 → 客户端 字节计数
    pub bytes_out: Arc<AtomicU64>,
    /// 中继限制
    pub limits: RelayLimits,
}

/// 目标行 → 视图（凭证不出本层）
#[must_use]
pub fn target_to_view(row: &OpsDesktopTarget) -> DesktopTargetView {
    DesktopTargetView {
        id: row.id.to_string(),
        name: row.target_name.clone(),
        protocol: row.protocol.clone(),
        host: row.host.clone(),
        port: u16::try_from(row.port).unwrap_or(0),
        has_credential: row
            .auth_config_enc
            .as_deref()
            .is_some_and(|value| !value.trim().is_empty()),
        credential_hint: row.credential_hint.clone(),
        view_only: row.view_only != 0,
        max_sessions: row.max_sessions,
        asset_id: row.asset_id.map(|id| id.to_string()),
        description: row.description.clone(),
        connect_timeout_secs: u32::try_from(row.connect_timeout_secs.max(1))
            .unwrap_or(DEFAULT_CONNECT_TIMEOUT_SECS),
        enabled: row.enabled != 0,
        last_connected_at: row.last_connected_at.map(|time| time.to_rfc3339()),
        last_error: row.last_error.clone(),
        created_at: row.created_at.map(|time| time.to_rfc3339()),
        updated_at: row.updated_at.map(|time| time.to_rfc3339()),
    }
}
// ======================== 凭证（VNC 密码，可选） ========================
//
// ⚠️ 必须说清楚的边界：VNC 的认证发生在**浏览器与目标机之间**（RFB 握手），
// 平台只转发字节，所以密码**必然**要到达前端。落库加密防的是「拖库」，
// 不是「防发起会话的用户看到自己的密码」。RDP 侧不需要平台存密码（NLA 由前端回调提供）。

/// 明文凭证载荷（序列化后整体加密进 `auth_config_enc`）
#[derive(Debug, Default, Serialize, Deserialize)]
struct DesktopSecret {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    password: Option<String>,
}

/// 解析本次提交要落库的凭证：
/// - 传了非空 `password` ⇒ 重新加密并更新提示；
/// - 没传 ⇒ 保留原凭证（编辑场景）；
/// - 新目标且没传 ⇒ 无凭证（前端自己输）。
fn resolve_secret(
    input: &DesktopTargetInput,
    existing: Option<&OpsDesktopTarget>,
) -> Result<(Option<String>, Option<String>), String> {
    let password = input
        .password
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    match password {
        Some(password) => {
            let payload =
                serde_json::to_string(&DesktopSecret { password: Some(password.to_string()) })
                    .map_err(|err| format!("凭证序列化失败：{err}"))?;
            let cipher = encrypt_api_key(&payload).map_err(|err| format!("凭证加密失败：{err}"))?;
            Ok((Some(cipher), Some("VNC 密码（已配置）".to_string())))
        }
        None => match existing {
            Some(row) => Ok((row.auth_config_enc.clone(), row.credential_hint.clone())),
            None => Ok((None, None)),
        },
    }
}

/// 解密 VNC 密码（只在 `open_session` 里调用，值一次性回给会话发起人）
fn decrypt_password(row: &OpsDesktopTarget) -> Option<String> {
    let cipher = row
        .auth_config_enc
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())?;
    let plain = decrypt_api_key(cipher).ok()?;
    let secret: DesktopSecret = serde_json::from_str(&plain).ok()?;
    secret.password.filter(|value| !value.is_empty())
}

// ======================== 输入规整与校验 ========================

fn normalize_target_input(input: &mut DesktopTargetInput) {
    input.name = input.name.trim().to_string();
    input.host = input.host.trim().to_string();
    input.protocol = input.protocol.trim().to_ascii_lowercase();
    input.description = input
        .description
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToString::to_string);
}

fn validate_target_input(input: &DesktopTargetInput) -> Result<DesktopProtocol, String> {
    // 用 trim 后的值判定：`normalize_target_input` 只清首尾空白，而"纯空白"必须
    // 在这里就判空（否则 `"  "` 会跳过空值检查一路落到连接阶段才失败）
    let name = input.name.trim();
    let host = input.host.trim();
    if name.is_empty() {
        return Err("目标别名不能为空".to_string());
    }
    if name.chars().count() > 100 {
        return Err("目标别名不能超过 100 个字符".to_string());
    }
    let protocol = DesktopProtocol::parse(&input.protocol).map_err(|err| err.to_string())?;
    if host.is_empty() {
        return Err("目标地址不能为空".to_string());
    }
    if host.contains("://") || host.contains('/') {
        return Err("目标地址只填主机名或 IP，不要带 scheme 或路径".to_string());
    }
    let port = input.port.unwrap_or_else(|| protocol.default_port());
    if port == 0 {
        return Err("目标端口不能为 0".to_string());
    }
    if !allowlist().allows_port(port) {
        return Err(format!(
            "端口 {port} 不在允许端口白名单内（DESKTOP_ALLOWED_PORTS）"
        ));
    }
    if let Some(limit) = input.max_sessions {
        if !(1..=50).contains(&limit) {
            return Err("单目标并发上限必须在 1–50 之间".to_string());
        }
    }
    Ok(protocol)
}

fn clamp_timeout_secs(value: Option<u32>) -> i32 {
    let secs = value.unwrap_or(DEFAULT_CONNECT_TIMEOUT_SECS);
    i32::try_from(secs.clamp(1, 120)).unwrap_or(10)
}

// ======================== 数据库小工具 ========================

fn write_pool() -> Result<sqlx::PgPool, String> {
    database::get_write_pool().map_err(|err| format!("数据库连接失败: {err}"))
}

async fn load_target_row(id: i64) -> Result<OpsDesktopTarget, String> {
    let pool = write_pool()?;
    let p = database::schema_prefix();
    let sql = format!(
        "SELECT {TARGET_COLUMNS} FROM {p}ops_desktop_target WHERE id = $1 AND deleted = 0"
    );
    sqlx::query_as::<_, OpsDesktopTarget>(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .fetch_optional(&pool)
        .await
        .map_err(|err| format!("读取远程桌面目标失败: {err}"))?
        .ok_or_else(|| "远程桌面目标不存在或已删除".to_string())
}

async fn ensure_name_unique(
    pool: &sqlx::PgPool,
    name: &str,
    exclude_id: Option<i64>,
) -> Result<(), String> {
    let p = database::schema_prefix();
    let sql = format!(
        "SELECT COUNT(*) FROM {p}ops_desktop_target \
         WHERE target_name = $1 AND deleted = 0 AND ($2::BIGINT IS NULL OR id <> $2)"
    );
    let count: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .bind(name)
        .bind(exclude_id)
        .fetch_one(pool)
        .await
        .map_err(|err| format!("校验目标名称唯一性失败: {err}"))?;
    if count > 0 {
        return Err(format!("目标别名「{name}」已存在"));
    }
    Ok(())
}
// ======================== 目标 CRUD ========================

/// 目标列表（按名称排序，不含凭证）
///
/// # Errors
///
/// 数据库不可用时返回错误文本。
pub async fn list_targets() -> Result<Vec<DesktopTargetView>, String> {
    let pool = write_pool()?;
    let p = database::schema_prefix();
    let sql = format!(
        "SELECT {TARGET_COLUMNS} FROM {p}ops_desktop_target WHERE deleted = 0 ORDER BY target_name"
    );
    let rows = sqlx::query_as::<_, OpsDesktopTarget>(sqlx::AssertSqlSafe(sql))
        .fetch_all(&pool)
        .await
        .map_err(|err| format!("读取远程桌面目标列表失败: {err}"))?;
    Ok(rows.iter().map(target_to_view).collect())
}

/// 目标详情（不含凭证）
///
/// # Errors
///
/// 目标不存在 / 已删除，或数据库不可用。
pub async fn get_target(id: i64) -> Result<DesktopTargetView, String> {
    let row = load_target_row(id).await?;
    Ok(target_to_view(&row))
}

/// 新建目标
///
/// # Errors
///
/// 参数非法、名称重复、缺少加密密钥或数据库不可用。
pub async fn create_target(
    input: &DesktopTargetInput,
    user_id: Option<i64>,
) -> Result<DesktopTargetView, String> {
    let mut input = input.clone();
    normalize_target_input(&mut input);
    let protocol = validate_target_input(&input)?;
    let (auth_config_enc, credential_hint) = resolve_secret(&input, None)?;

    let pool = write_pool()?;
    ensure_name_unique(&pool, &input.name, None).await?;

    let p = database::schema_prefix();
    let sql = format!(
        "INSERT INTO {p}ops_desktop_target \
         (id, target_name, protocol, host, port, asset_id, credential_hint, auth_config_enc, \
          view_only, max_sessions, connect_timeout_secs, description, enabled, \
          created_by, created_at, updated_at, deleted) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, NOW(), NOW(), 0) \
         RETURNING {TARGET_COLUMNS}"
    );
    let row = sqlx::query_as::<_, OpsDesktopTarget>(sqlx::AssertSqlSafe(sql))
        .bind(next_id() as i64)
        .bind(&input.name)
        .bind(protocol.as_str())
        .bind(&input.host)
        .bind(i32::from(input.port.unwrap_or_else(|| protocol.default_port())))
        .bind(input.asset_id)
        .bind(&credential_hint)
        .bind(&auth_config_enc)
        .bind(i16::from(input.view_only.unwrap_or(false)))
        .bind(input.max_sessions.unwrap_or(3).clamp(1, 50))
        .bind(clamp_timeout_secs(input.connect_timeout_secs))
        .bind(input.description.as_deref())
        .bind(i16::from(input.enabled.unwrap_or(true)))
        .bind(user_id)
        .fetch_one(&pool)
        .await
        .map_err(|err| format!("创建远程桌面目标失败: {err}"))?;
    info!(id = row.id, name = %row.target_name, protocol = %row.protocol, "创建远程桌面目标成功");
    Ok(target_to_view(&row))
}
/// 编辑目标（`password` 缺省 = 保留原凭证）
///
/// # Errors
///
/// 目标不存在、名称重复、参数非法或数据库不可用。
pub async fn update_target(
    id: i64,
    input: &DesktopTargetInput,
    user_id: Option<i64>,
) -> Result<DesktopTargetView, String> {
    let existing = load_target_row(id).await?;
    let mut input = input.clone();
    normalize_target_input(&mut input);
    let protocol = validate_target_input(&input)?;
    let (auth_config_enc, credential_hint) = resolve_secret(&input, Some(&existing))?;

    let pool = write_pool()?;
    ensure_name_unique(&pool, &input.name, Some(id)).await?;

    let p = database::schema_prefix();
    let sql = format!(
        "UPDATE {p}ops_desktop_target SET \
         target_name = $2, protocol = $3, host = $4, port = $5, asset_id = $6, \
         credential_hint = $7, auth_config_enc = $8, view_only = $9, max_sessions = $10, \
         connect_timeout_secs = $11, description = $12, enabled = $13, \
         updated_by = $14, updated_at = NOW() \
         WHERE id = $1 AND deleted = 0 \
         RETURNING {TARGET_COLUMNS}"
    );
    let row = sqlx::query_as::<_, OpsDesktopTarget>(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind(&input.name)
        .bind(protocol.as_str())
        .bind(&input.host)
        .bind(i32::from(input.port.unwrap_or_else(|| protocol.default_port())))
        .bind(input.asset_id)
        .bind(&credential_hint)
        .bind(&auth_config_enc)
        .bind(i16::from(input.view_only.unwrap_or(false)))
        .bind(input.max_sessions.unwrap_or(3).clamp(1, 50))
        .bind(clamp_timeout_secs(input.connect_timeout_secs))
        .bind(input.description.as_deref())
        .bind(i16::from(input.enabled.unwrap_or(true)))
        .bind(user_id)
        .fetch_optional(&pool)
        .await
        .map_err(|err| format!("更新远程桌面目标失败: {err}"))?
        .ok_or_else(|| "远程桌面目标不存在或已删除".to_string())?;
    info!(id = row.id, name = %row.target_name, "更新远程桌面目标成功");
    Ok(target_to_view(&row))
}

/// 删除目标（软删）
///
/// # Errors
///
/// 目标不存在 / 已删除，或数据库不可用。
pub async fn delete_target(id: i64, user_id: Option<i64>) -> Result<(), String> {
    let pool = write_pool()?;
    let p = database::schema_prefix();
    let sql = format!(
        "UPDATE {p}ops_desktop_target SET deleted = 1, updated_by = $2, updated_at = NOW() \
         WHERE id = $1 AND deleted = 0"
    );
    let affected = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind(user_id)
        .execute(&pool)
        .await
        .map_err(|err| format!("删除远程桌面目标失败: {err}"))?
        .rows_affected();
    if affected == 0 {
        return Err("远程桌面目标不存在或已删除".to_string());
    }
    info!(id, "删除远程桌面目标成功");
    Ok(())
}
// ======================== 探活 ========================

/// 已存目标探活
///
/// # Errors
///
/// 目标不存在、被准入规则拒绝或建连失败。
pub async fn probe_target(id: i64) -> Result<DesktopProbeView, String> {
    let row = load_target_row(id).await?;
    let spec = spec_from_row(&row)?;
    let report = remote_desktop::probe(&spec, allowlist())
        .await
        .map_err(|err| err.to_string())?;
    Ok(probe_view(report))
}

/// 草稿探活（表单未保存也能测）
///
/// # Errors
///
/// 参数非法、被准入规则拒绝或建连失败。
pub async fn probe_draft(input: &DesktopTargetInput) -> Result<DesktopProbeView, String> {
    let mut input = input.clone();
    normalize_target_input(&mut input);
    let protocol = validate_target_input(&input)?;
    let spec = DesktopTargetSpec {
        host: input.host.clone(),
        port: input.port.unwrap_or_else(|| protocol.default_port()),
        protocol,
        timeout_secs: u64::from(
            input
                .connect_timeout_secs
                .unwrap_or(DEFAULT_CONNECT_TIMEOUT_SECS)
                .clamp(1, 120),
        ),
    };
    let report = remote_desktop::probe(&spec, allowlist())
        .await
        .map_err(|err| err.to_string())?;
    Ok(probe_view(report))
}

fn probe_view(report: ProbeReport) -> DesktopProbeView {
    DesktopProbeView {
        expected: report.expected.to_string(),
        detected: report.detected.map(|value| value.to_string()),
        banner: report.banner,
        addr: report.addr,
        latency_ms: u64::try_from(report.rtt_ms).unwrap_or(u64::MAX),
    }
}

/// 目标行 → 连接规格
fn spec_from_row(row: &OpsDesktopTarget) -> Result<DesktopTargetSpec, String> {
    let protocol = DesktopProtocol::parse(&row.protocol).map_err(|err| err.to_string())?;
    Ok(DesktopTargetSpec {
        host: row.host.trim().to_string(),
        port: u16::try_from(row.port).map_err(|_| format!("目标端口不合法：{}", row.port))?,
        protocol,
        timeout_secs: u64::try_from(row.connect_timeout_secs.max(1)).unwrap_or(10),
    })
}

/// 记录最近一次失败（不阻塞主流程）
fn record_last_error(target_id: i64, message: &str) {
    let Ok(pool) = database::get_write_pool() else {
        return;
    };
    let p = database::schema_prefix();
    let sql = format!(
        "UPDATE {p}ops_desktop_target SET last_error = $1, updated_at = NOW() WHERE id = $2"
    );
    let message = message.to_string();
    tokio::spawn(async move {
        if let Err(err) = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(&message)
            .bind(target_id)
            .execute(&pool)
            .await
        {
            warn!(target_id, error = %err, "更新远程桌面目标 last_error 失败");
        }
    });
}

/// 记录最近一次成功连接（不阻塞主流程）
fn mark_target_connected(target_id: i64) {
    let Ok(pool) = database::get_write_pool() else {
        return;
    };
    let p = database::schema_prefix();
    let sql = format!(
        "UPDATE {p}ops_desktop_target SET last_connected_at = NOW(), last_error = NULL \
         WHERE id = $1"
    );
    tokio::spawn(async move {
        if let Err(err) = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(target_id)
            .execute(&pool)
            .await
        {
            warn!(target_id, error = %err, "更新远程桌面目标 last_connected_at 失败");
        }
    });
}
// ======================== 会话 hub ========================

/// 一个活跃会话的进程内状态（真正的 TCP 连接在 api 层的泵里，生命周期与 WS 绑定）
struct SessionEntry {
    user_id: i64,
    target_id: i64,
    protocol: DesktopProtocol,
    /// 开会话时的租户 schema 快照（WS 路由没有 auth 中间件，收尾时要用它还原上下文）
    schema: String,
    /// 取消信号（`DELETE /sessions/{id}` 触发）
    cancel: Arc<Notify>,
    /// 客户端 → 目标机 字节计数
    bytes_in: Arc<AtomicU64>,
    /// 目标机 → 客户端 字节计数
    bytes_out: Arc<AtomicU64>,
    /// 是否已有 WS 连上来（`attach_session` 置真）。
    ///
    /// 只有 `attached == false` 的条目才可能被「票据过期回收」摘掉：一旦连上，
    /// 生命周期就交给泵里的空闲计时器（`desktop_relay::pump`），这里不再插手。
    attached: AtomicBool,
    /// 开会话时刻（陈旧判定用；与 DB 的 `started_at` 同源但不依赖数据库时钟）
    opened_at: Instant,
}

fn hub() -> &'static DashMap<i64, Arc<SessionEntry>> {
    static HUB: OnceLock<DashMap<i64, Arc<SessionEntry>>> = OnceLock::new();
    HUB.get_or_init(DashMap::new)
}

fn session_count_for_user(user_id: i64) -> usize {
    hub()
        .iter()
        .filter(|entry| entry.value().user_id == user_id)
        .count()
}

fn session_count_for_target(target_id: i64) -> usize {
    hub()
        .iter()
        .filter(|entry| entry.value().target_id == target_id)
        .count()
}

/// 打开会话：开关 → 目标状态 → 配额 → **目标准入** → 审计行 → 注册句柄
///
/// 返回的 `vnc_password` 只在平台代管凭证时出现（见本节顶部关于 VNC 认证的说明）。
///
/// # Errors
///
/// 功能未启用、目标停用 / 不存在、并发超限、准入被拒或数据库不可用。
pub async fn open_session(
    user_id: i64,
    target_id: i64,
    client_ip: Option<String>,
) -> Result<OpenDesktopSession, String> {
    if !is_enabled() {
        return Err("远程桌面功能未启用（OPS_DESKTOP_ENABLED=false）".to_string());
    }
    // 先把「票据过期仍未连上」的陈旧会话回收掉，避免它们白占并发配额（配额按 hub 条目数算）
    reap_stale_sessions().await;
    let row = load_target_row(target_id).await?;
    if row.enabled == 0 {
        return Err(format!("目标「{}」已停用", row.target_name));
    }
    let protocol = DesktopProtocol::parse(&row.protocol).map_err(|err| err.to_string())?;
    // RDP 必须挂 Devolutions Gateway（拓扑 B，§9.3.3）：网关没配就别建会话，
    // 否则浏览器会先拿到票据、连上 WS，再撞「代理连接失败」白等一次握手（§9.3.2 E）。
    // VNC 不受影响：它本来就是平台里的裸 TCP 字节泵，不需要网关。
    if protocol == DesktopProtocol::Rdp && !super::desktop_gateway::is_configured() {
        return Err(super::desktop_gateway::UNCONFIGURED.to_string());
    }

    let user_limit = config().max_sessions_per_user;
    let active = session_count_for_user(user_id);
    if active >= user_limit {
        return Err(format!(
            "当前已有 {active} 个远程桌面会话，已达上限 {user_limit}，请先关闭不用的会话"
        ));
    }
    let target_limit = usize::try_from(row.max_sessions.clamp(1, 50)).unwrap_or(3);
    let active_target = session_count_for_target(target_id);
    if active_target >= target_limit {
        return Err(format!(
            "目标「{}」并发会话已达上限 {target_limit}",
            row.target_name
        ));
    }

    // 准入先于连接：DNS + 网段 + 端口 在这里就跑一次，失败即返回（不是连上再断）
    let spec = spec_from_row(&row)?;
    let addr = allowlist()
        .resolve(&spec.host, spec.port)
        .await
        .map_err(|err| err.to_string())?;
    tracing::debug!(addr = %addr, target = %row.target_name, "远程桌面目标准入通过");

    let session_id =
        insert_session_row(target_id, user_id, protocol, client_ip.as_deref()).await?;
    let entry = Arc::new(SessionEntry {
        user_id,
        target_id,
        protocol,
        schema: database::current_schema_name(),
        cancel: Arc::new(Notify::new()),
        bytes_in: Arc::new(AtomicU64::new(0)),
        bytes_out: Arc::new(AtomicU64::new(0)),
        attached: AtomicBool::new(false),
        opened_at: Instant::now(),
    });
    hub().insert(session_id, entry);
    info!(session_id, target_id, protocol = protocol.as_str(), "远程桌面会话已创建");

    Ok(OpenDesktopSession {
        session_id: session_id.to_string(),
        protocol: protocol.as_str().to_string(),
        view_only: row.view_only != 0,
        target_name: row.target_name.clone(),
        host: row.host.clone(),
        port: spec.port,
        vnc_password: decrypt_password(&row),
    })
}

/// WS 升级时取会话句柄（并逐字校验票据绑定的三项：用户 / 目标 / 协议）
///
/// # Errors
///
/// 会话不存在 / 已关闭、票据绑定与会话不一致。
pub async fn attach_session(
    session_id: i64,
    user_id: i64,
    target_id: i64,
    protocol: &str,
) -> Result<DesktopSessionHandle, String> {
    let Some(entry) = hub().get(&session_id).map(|item| Arc::clone(item.value())) else {
        return Err("会话不存在或已关闭，请重新打开".to_string());
    };
    if entry.user_id != user_id {
        return Err("会话不属于当前用户".to_string());
    }
    if entry.target_id != target_id {
        return Err("会话与票据绑定的目标不一致".to_string());
    }
    if entry.protocol.as_str() != protocol {
        return Err("会话与票据绑定的协议不一致".to_string());
    }
    entry.attached.store(true, Ordering::Relaxed);
    mark_session_active(session_id).await;
    mark_target_connected(entry.target_id);
    Ok(DesktopSessionHandle {
        cancel: Arc::clone(&entry.cancel),
        bytes_in: Arc::clone(&entry.bytes_in),
        bytes_out: Arc::clone(&entry.bytes_out),
        limits: relay_limits(),
    })
}
/// 强制关闭会话（幂等）：只发取消信号，审计收尾由泵在退出时调用 `finish_session`
///
/// # Errors
///
/// 会话属于其他用户时返回错误。
pub async fn close_session(session_id: i64, user_id: i64, _reason: &str) -> Result<(), String> {
    let entry = hub().get(&session_id).map(|item| Arc::clone(item.value()));
    match entry {
        Some(entry) => {
            if entry.user_id != user_id {
                return Err("会话不属于当前用户".to_string());
            }
            entry.cancel.notify_waiters();
            Ok(())
        }
        // 幂等：已经关闭 / 从未连上，直接视为成功
        None => Ok(()),
    }
}

/// 陈旧阈值：票据有效期 ×2，且不低于 [`STALE_OPEN_GRACE_SECS`]
///
/// 为什么按票据算：`open_session` 之后浏览器只有票据有效期内才可能连上 WS；
/// 过了这个窗口还没连上，这条 `opening` 会话永远不会被 attach，留着只会白占
/// 「单用户 / 单目标并发配额」（配额就是按 hub 条目数的）。
fn stale_after() -> Duration {
    let ttl = env_parse::<u64>("DESKTOP_TICKET_TTL_SECS")
        .filter(|value| *value > 0)
        .unwrap_or(DEFAULT_TICKET_TTL_SECS);
    Duration::from_secs(ttl.saturating_mul(2).max(STALE_OPEN_GRACE_SECS))
}

/// 是否属于「票据过期仍未连上」的陈旧会话
fn is_stale_opening(attached: bool, opened_for: Duration, stale_after: Duration) -> bool {
    !attached && opened_for >= stale_after
}

/// 回收一轮：摘掉票据过期仍未连上的会话条目，并把审计行收尾（`ticket_expired`）
///
/// 已连上的会话（`attached`）一律不碰：它们的空闲回收在 `desktop_relay::pump` 里按
/// 「最后一次 WS 帧」判定，两处职责不重叠。
pub async fn reap_stale_sessions() {
    let stale_after = stale_after();
    let candidates: Vec<(i64, String)> = hub()
        .iter()
        .filter(|entry| {
            is_stale_opening(
                entry.attached.load(Ordering::Relaxed),
                entry.opened_at.elapsed(),
                stale_after,
            )
        })
        .map(|entry| (*entry.key(), entry.schema.clone()))
        .collect();

    for (session_id, schema) in candidates {
        // 先摘条目（幂等：并发回收时只有一个 remove 会拿到 Some）
        if hub().remove(&session_id).is_none() {
            continue;
        }
        let audit = database::with_schema(schema, async move {
            finalize_session_row(session_id, 0, 0, REASON_TICKET_EXPIRED, None).await
        })
        .await;
        match audit {
            Ok(()) => info!(session_id, "远程桌面会话票据过期仍未连上，已回收配额"),
            Err(err) => warn!(session_id, error = %err, "远程桌面陈旧会话写审计失败"),
        }
    }
}

/// 启动陈旧会话回收任务（进程内只启动一次，与 ssh / sandbox 的装配方式一致）
pub fn spawn_idle_reaper() {
    static STARTED: AtomicBool = AtomicBool::new(false);
    if STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    tokio::spawn(async move {
        let interval = Duration::from_secs(REAPER_INTERVAL_SECS);
        loop {
            tokio::time::sleep(interval).await;
            reap_stale_sessions().await;
        }
    });
    info!(
        interval_secs = REAPER_INTERVAL_SECS,
        "远程桌面陈旧会话回收任务已启动"
    );
}

/// 为已打开的会话建立到目标机的 TCP 连接（api 层升级 WS 后调用一次）
///
/// 为什么放在 service：`spec_from_row` + `allowlist()` 都在本层，
/// api 层不应该重复拼访问规则（否则两处规则容易漂移）。
///
/// # Errors
///
/// 会话不存在 / 已关闭、目标被删除 / 停用、准入被拒或建连失败。
pub async fn open_stream(session_id: i64) -> Result<tokio::net::TcpStream, String> {
    let Some(entry) = hub().get(&session_id).map(|item| Arc::clone(item.value())) else {
        return Err("会话不存在或已关闭，请重新打开".to_string());
    };
    let row = load_target_row(entry.target_id).await?;
    if row.enabled == 0 {
        return Err(format!("目标「{}」已停用", row.target_name));
    }
    let spec = spec_from_row(&row)?;
    match remote_desktop::connect(&spec, allowlist()).await {
        Ok(stream) => Ok(stream),
        Err(err) => {
            let message = err.to_string();
            record_last_error(entry.target_id, &message);
            Err(message)
        }
    }
}

/// 会话收尾：写审计 + 摘除句柄（泵退出时必须调用一次）
///
/// 用 `database::with_schema` 还原租户上下文 —— WS 路由没有 auth 中间件，
/// 线程本地 schema 不可靠（与 `ssh_service::close_session` 同一处理）。
pub async fn finish_session(session_id: i64, reason: &str, error: Option<String>) {
    let entry = hub().remove(&session_id).map(|(_, value)| value);
    let (bytes_in, bytes_out, schema) = match entry {
        Some(entry) => (
            entry.bytes_in.load(Ordering::Relaxed),
            entry.bytes_out.load(Ordering::Relaxed),
            entry.schema.clone(),
        ),
        None => (0, 0, database::current_schema_name()),
    };
    let bytes_in = i64::try_from(bytes_in).unwrap_or(i64::MAX);
    let bytes_out = i64::try_from(bytes_out).unwrap_or(i64::MAX);
    let reason_owned = reason.to_string();
    let audit = database::with_schema(schema.clone(), async move {
        finalize_session_row(
            session_id,
            bytes_in,
            bytes_out,
            &reason_owned,
            error.as_deref(),
        )
        .await
    })
    .await;
    if let Err(err) = audit {
        warn!(session_id, error = %err, "写远程桌面会话审计失败");
    }
}

/// WS 升级前上游建连失败（目标机连不上 / Devolutions Gateway 连不上）时的收尾
///
/// 为什么必须在 502 之前调用：`attach_session` 已把 hub 条目置 `attached=true`、把审计行
/// 写成 `active`。若就这么返回 502，条目会一直留在 hub 里**永久占用并发配额**
/// （`reap_stale_sessions` 只回收「未 attach 的 `opening`」，已 attach 的不碰），审计行也停在
/// `active` 永不收尾 —— 2026-12-26 实机 e2e 抓到过：网关停掉后那次 502 留下一行
/// `rdp / active / bytes 0`。
///
/// 收尾动作：目标 `last_error` 记下原因（与 `open_stream` 同口径）+ `finish_session`
/// （摘条目 + `state=failed` / `close_reason=error`）。
pub async fn fail_before_upgrade(session_id: i64, error: String) {
    let entry = hub()
        .get(&session_id)
        .map(|item| (item.target_id, item.schema.clone()));
    if let Some((target_id, schema)) = entry {
        // 与 `finish_session` 同理：WS 路由没有 auth 中间件，线程本地 schema 不可靠，
        // 必须用开会话时快照下来的租户 schema 还原上下文再写 last_error
        let message = error.clone();
        let _ = database::with_schema(schema, async move {
            let Ok(pool) = database::get_write_pool() else {
                return Ok::<(), String>(());
            };
            let p = database::schema_prefix();
            let sql = format!(
                "UPDATE {p}ops_desktop_target SET last_error = $1, updated_at = NOW() WHERE id = $2"
            );
            if let Err(err) = sqlx::query(sqlx::AssertSqlSafe(sql))
                .bind(&message)
                .bind(target_id)
                .execute(&pool)
                .await
            {
                warn!(target_id, error = %err, "更新远程桌面目标 last_error 失败");
            }
            Ok(())
        })
        .await;
    }
    finish_session(session_id, REASON_UPSTREAM_FAILED, Some(error)).await;
}

/// 会话列表（`include_all=false` 只看自己的）
///
/// # Errors
///
/// 数据库不可用时返回错误文本。
pub async fn list_sessions(
    user_id: i64,
    include_all: bool,
) -> Result<Vec<DesktopSessionView>, String> {
    let pool = write_pool()?;
    let p = database::schema_prefix();
    let sql = format!(
        "SELECT s.id, s.target_id, s.user_id, s.protocol, s.state, s.client_ip, s.started_at, \
                s.ended_at, s.bytes_in, s.bytes_out, s.close_reason, s.error, \
                COALESCE(t.target_name, '') AS target_name \
         FROM {p}ops_desktop_session s \
         LEFT JOIN {p}ops_desktop_target t ON t.id = s.target_id \
         WHERE ($1::BIGINT IS NULL OR s.user_id = $1) \
         ORDER BY s.started_at DESC LIMIT 200"
    );
    let filter = if include_all { None } else { Some(user_id) };
    let rows = sqlx::query_as::<_, SessionRow>(sqlx::AssertSqlSafe(sql))
        .bind(filter)
        .fetch_all(&pool)
        .await
        .map_err(|err| format!("读取远程桌面会话列表失败: {err}"))?;
    Ok(rows.iter().map(session_to_view).collect())
}

/// 会话行（额外带一个 join 出来的目标别名）
#[derive(sqlx::FromRow)]
struct SessionRow {
    id: i64,
    target_id: i64,
    user_id: i64,
    protocol: String,
    state: String,
    client_ip: Option<String>,
    started_at: Option<chrono::DateTime<chrono::Utc>>,
    ended_at: Option<chrono::DateTime<chrono::Utc>>,
    bytes_in: i64,
    bytes_out: i64,
    close_reason: Option<String>,
    error: Option<String>,
    target_name: String,
}

fn session_to_view(row: &SessionRow) -> DesktopSessionView {
    DesktopSessionView {
        id: row.id.to_string(),
        target_id: row.target_id.to_string(),
        target_name: row.target_name.clone(),
        user_id: row.user_id.to_string(),
        protocol: row.protocol.clone(),
        state: row.state.clone(),
        client_ip: row.client_ip.clone(),
        started_at: row.started_at.map(|time| time.to_rfc3339()),
        ended_at: row.ended_at.map(|time| time.to_rfc3339()),
        bytes_in: row.bytes_in,
        bytes_out: row.bytes_out,
        close_reason: row.close_reason.clone(),
        error: row.error.clone(),
    }
}

async fn insert_session_row(
    target_id: i64,
    user_id: i64,
    protocol: DesktopProtocol,
    client_ip: Option<&str>,
) -> Result<i64, String> {
    let pool = write_pool()?;
    let p = database::schema_prefix();
    let id = next_id() as i64;
    let sql = format!(
        "INSERT INTO {p}ops_desktop_session \
         (id, target_id, user_id, protocol, state, client_ip, started_at, bytes_in, bytes_out) \
         VALUES ($1, $2, $3, $4, 'opening', $5, NOW(), 0, 0)"
    );
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind(target_id)
        .bind(user_id)
        .bind(protocol.as_str())
        .bind(client_ip)
        .execute(&pool)
        .await
        .map_err(|err| format!("写入远程桌面会话审计失败: {err}"))?;
    Ok(id)
}

async fn mark_session_active(session_id: i64) {
    let Ok(pool) = database::get_write_pool() else {
        return;
    };
    let p = database::schema_prefix();
    let sql = format!(
        "UPDATE {p}ops_desktop_session SET state = 'active' WHERE id = $1 AND state = 'opening'"
    );
    if let Err(err) = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(session_id)
        .execute(&pool)
        .await
    {
        warn!(session_id, error = %err, "更新远程桌面会话状态失败");
    }
}

async fn finalize_session_row(
    session_id: i64,
    bytes_in: i64,
    bytes_out: i64,
    reason: &str,
    error: Option<&str>,
) -> Result<(), String> {
    let pool = write_pool()?;
    let p = database::schema_prefix();
    let state = if error.is_some() { "failed" } else { "closed" };
    let sql = format!(
        "UPDATE {p}ops_desktop_session SET state = $2, ended_at = NOW(), bytes_in = $3, \
         bytes_out = $4, close_reason = $5, error = $6 WHERE id = $1"
    );
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(session_id)
        .bind(state)
        .bind(bytes_in)
        .bind(bytes_out)
        .bind(reason)
        .bind(error)
        .execute(&pool)
        .await
        .map_err(|err| format!("更新远程桌面会话审计失败: {err}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use database::models::OpsDesktopTarget;

    use super::{
        DesktopTargetInput, clamp_timeout_secs, decrypt_password, is_stale_opening,
        normalize_target_input, probe_view, stale_after, target_to_view, validate_target_input,
    };
    use remote_desktop::DesktopProtocol;

    fn sample_row() -> OpsDesktopTarget {
        OpsDesktopTarget {
            id: 1846723456789012,
            target_name: "测试机-桌面".to_string(),
            protocol: "vnc".to_string(),
            host: "10.20.1.31".to_string(),
            port: 5900,
            auth_config_enc: Some("cipher-text".to_string()),
            credential_hint: Some("VNC 密码（已配置）".to_string()),
            view_only: 0,
            max_sessions: 3,
            connect_timeout_secs: 10,
            asset_id: None,
            description: None,
            enabled: 1,
            last_connected_at: None,
            last_error: None,
            created_by: None,
            created_at: Some(Utc::now()),
            updated_by: None,
            updated_at: None,
            deleted: Some(0),
        }
    }

    fn input(name: &str, protocol: &str, host: &str, port: Option<u16>) -> DesktopTargetInput {
        DesktopTargetInput {
            name: name.to_string(),
            protocol: protocol.to_string(),
            host: host.to_string(),
            port,
            ..DesktopTargetInput::default()
        }
    }

    #[test]
    fn normalize_trims_and_lowercases_protocol() {
        let mut value = input("  测试机  ", "  VNC ", " 10.20.1.31 ", None);
        value.description = Some("   ".to_string());
        normalize_target_input(&mut value);
        assert_eq!(value.name, "测试机");
        assert_eq!(value.protocol, "vnc");
        assert_eq!(value.host, "10.20.1.31");
        assert!(value.description.is_none(), "纯空白备注应被清成 None");
    }

    #[test]
    fn validate_rejects_bad_input() {
        // 空别名
        let err = validate_target_input(&input("", "vnc", "10.20.1.31", None)).unwrap_err();
        assert!(err.contains("别名"), "{err}");

        // 协议不认识
        let err = validate_target_input(&input("a", "ssh", "10.20.1.31", None)).unwrap_err();
        assert!(err.contains("协议"), "{err}");

        // 空主机
        let err = validate_target_input(&input("a", "vnc", "  ", None)).unwrap_err();
        assert!(err.contains("地址"), "{err}");

        // 带 scheme
        let err =
            validate_target_input(&input("a", "vnc", "vnc://10.20.1.31", None)).unwrap_err();
        assert!(err.contains("scheme"), "{err}");

        // 端口不在白名单（默认 5900/5901/3389）
        let err = validate_target_input(&input("a", "vnc", "10.20.1.31", Some(22))).unwrap_err();
        assert!(err.contains("端口 22"), "{err}");

        // 并发上限越界
        let mut value = input("a", "vnc", "10.20.1.31", None);
        value.max_sessions = Some(0);
        let err = validate_target_input(&value).unwrap_err();
        assert!(err.contains("1–50"), "{err}");
    }

    #[test]
    fn validate_accepts_good_input_and_returns_protocol() {
        let protocol = validate_target_input(&input("测试机", "RDP", "10.20.1.31", Some(3389)))
            .expect("合法输入应通过");
        assert_eq!(protocol, DesktopProtocol::Rdp);
        assert_eq!(protocol.default_port(), 3389);
    }

    #[test]
    fn clamp_timeout_bounds() {
        assert_eq!(clamp_timeout_secs(None), 10);
        assert_eq!(clamp_timeout_secs(Some(0)), 1);
        assert_eq!(clamp_timeout_secs(Some(999)), 120);
        assert_eq!(clamp_timeout_secs(Some(30)), 30);
    }

    #[test]
    fn target_view_never_exposes_cipher() {
        let view = target_to_view(&sample_row());
        let json = serde_json::to_string(&view).expect("视图必须可序列化");
        assert!(!json.contains("cipher-text"), "视图不得包含密文：{json}");
        assert!(view.has_credential);
        assert_eq!(view.credential_hint.as_deref(), Some("VNC 密码（已配置）"));
        assert_eq!(view.port, 5900);
        assert!(view.enabled);
    }

    #[test]
    fn decrypt_password_returns_none_without_cipher() {
        let mut row = sample_row();
        row.auth_config_enc = None;
        assert!(decrypt_password(&row).is_none());

        row.auth_config_enc = Some("   ".to_string());
        assert!(decrypt_password(&row).is_none());

        // 有密文但没有密钥 / 密文非法时也不 panic（只是 None）
        row.auth_config_enc = Some("not-a-valid-cipher".to_string());
        assert!(decrypt_password(&row).is_none());
    }

    #[test]
    fn probe_view_maps_report() {
        let report = remote_desktop::ProbeReport {
            expected: DesktopProtocol::Vnc,
            detected: Some(DesktopProtocol::Vnc),
            banner: Some("RFB 003.008\\n".to_string()),
            addr: "10.20.1.31:5900".to_string(),
            rtt_ms: 12,
        };
        let view = probe_view(report);
        assert_eq!(view.expected, "vnc");
        assert_eq!(view.detected.as_deref(), Some("vnc"));
        assert_eq!(view.latency_ms, 12);
        assert_eq!(view.addr, "10.20.1.31:5900");
    }

    #[test]
    fn stale_opening_needs_no_attach_and_elapsed_grace() {
        let stale = std::time::Duration::from_secs(120);
        // 已连上：再久也不算陈旧（空闲回收交给 `desktop_relay::pump`）
        assert!(!is_stale_opening(true, std::time::Duration::from_secs(10_000), stale));
        // 未连上但仍在宽限期内：不动
        assert!(!is_stale_opening(false, std::time::Duration::from_secs(119), stale));
        // 未连上且正好到阈值：回收
        assert!(is_stale_opening(false, std::time::Duration::from_secs(120), stale));
    }

    #[test]
    fn stale_after_keeps_grace_floor() {
        // 票据 TTL 默认 60s ⇒ 2×60 = 120s，不低于宽限期下限
        assert!(stale_after() >= std::time::Duration::from_secs(120));
    }
}
// __TAIL__
