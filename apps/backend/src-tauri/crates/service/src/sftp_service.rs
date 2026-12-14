//! SFTP 文件传输 Service
//!
//! 与 `ssh_service`（终端）同构的编排层，差异只在连接模型：
//! 终端是「长连接 + hub」，SFTP 是「一请求一连接 + 并发闸门」（方案 §2 D1）。
//!
//! 四条硬约束：
//! 1. **凭证 / 指纹口径与终端完全同源**：直接复用
//!    [`crate::ssh_service::load_target_row`] / `auth_from_row` / `spec_from_row`；
//! 2. **一请求一连接**：每个入口自建连接，出口 `close()`（失败也必须关）；
//! 3. **审计不落空**：上传 / 下载 / 目录 / 重命名 / 删除都写 `ops_ssh_file_op`，
//!    下载被客户端中断时由 `Drop` 兜底记 `aborted`；
//! 4. **路径统一规整**：所有入口先过 [`normalize_path`]，拦截 NUL / 控制字符 / `..`。

use std::collections::HashMap;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::task::{Context, Poll};
use std::time::Duration;

use remote_shell::{
    SftpEntry, SftpFailure, SftpListing, SshError, SftpClient, SftpWriteStream, open_sftp,
    sftp_enabled,
};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncWriteExt, ReadBuf};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tracing::{debug, info, warn};
use utils::snowflake::next_id;

use crate::ssh_service;

/// 进程级并发出站连接默认上限
const DEFAULT_MAX_CONCURRENT: usize = 8;
/// 单用户并发默认上限
const DEFAULT_MAX_PER_USER: usize = 2;
/// 单块读写默认超时（秒）
const DEFAULT_IDLE_TIMEOUT_SECS: u64 = 120;
/// 单文件上传默认上限（5 GiB）
const DEFAULT_MAX_UPLOAD_BYTES: u64 = 5 * 1024 * 1024 * 1024;
/// 审计列表默认条数
const DEFAULT_FILE_OP_LIMIT: i64 = 50;
/// 打开连接时在传输层超时之上追加的冗余（秒）
const OPEN_TIMEOUT_MARGIN_SECS: u64 = 15;

/// 运行时配置（首次读取后缓存；改环境变量需重启，与 ssh_service 一致）
struct SftpConfig {
    max_concurrent: usize,
    max_per_user: usize,
    idle_timeout: Duration,
    max_upload_bytes: u64,
    max_list_entries: usize,
}

fn env_usize(name: &str, fallback: usize) -> usize {
    std::env::var(name)
        .ok()
        .and_then(|value| value.trim().parse::<usize>().ok())
        .filter(|value| *value > 0)
        .unwrap_or(fallback)
}

fn config() -> &'static SftpConfig {
    static CONFIG: OnceLock<SftpConfig> = OnceLock::new();
    static IDLE_SECS: OnceLock<u64> = OnceLock::new();
    let idle = *IDLE_SECS.get_or_init(|| {
        std::env::var("SSH_SFTP_IDLE_TIMEOUT_SECS")
            .ok()
            .and_then(|value| value.trim().parse::<u64>().ok())
            .filter(|value| *value > 0)
            .unwrap_or(DEFAULT_IDLE_TIMEOUT_SECS)
    });
    CONFIG.get_or_init(|| SftpConfig {
        max_concurrent: env_usize("SSH_SFTP_MAX_CONCURRENT", DEFAULT_MAX_CONCURRENT),
        max_per_user: env_usize("SSH_SFTP_MAX_PER_USER", DEFAULT_MAX_PER_USER),
        idle_timeout: Duration::from_secs(idle),
        max_upload_bytes: std::env::var("SSH_SFTP_MAX_UPLOAD_BYTES")
            .ok()
            .and_then(|value| value.trim().parse::<u64>().ok())
            .filter(|value| *value > 0)
            .unwrap_or(DEFAULT_MAX_UPLOAD_BYTES),
        max_list_entries: env_usize(
            "SSH_SFTP_MAX_LIST_ENTRIES",
            remote_shell::MAX_LIST_ENTRIES,
        ),
    })
}

// ======================== 错误 ========================

/// SFTP 业务错误（service 层唯一错误出口，api 只做状态码映射）
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SftpServiceError {
    /// 400：路径非法 / 名称为空 / 含 `..` 或控制字符
    InvalidInput(String),
    /// 404：主机不存在或已软删
    HostNotFound(String),
    /// 400：主机已停用 / 未固定指纹但要求严格校验
    HostDisabled(String),
    /// 404：远端路径不存在
    PathNotFound(String),
    /// 403：远端拒绝访问
    PermissionDenied(String),
    /// 409：目标已存在 / 目录非空
    Conflict(String),
    /// 413：超过单文件上限
    TooLarge(String),
    /// 429：并发超限（全局或单用户）
    Busy(String),
    /// 503：sftp feature 未编译 / 环境开关关闭
    Disabled(String),
    /// 504：连接或单块读写超时
    Timeout(String),
    /// 502：远端 IO / 协议错误 / 未启用 sftp 子系统
    Transfer(String),
    /// 500：数据库 / 审计失败
    Internal(String),
}

impl SftpServiceError {
    /// HTTP 状态码
    #[must_use]
    pub fn http_status(&self) -> u16 {
        match self {
            Self::InvalidInput(_) | Self::HostDisabled(_) => 400,
            Self::PermissionDenied(_) => 403,
            Self::HostNotFound(_) | Self::PathNotFound(_) => 404,
            Self::Conflict(_) => 409,
            Self::TooLarge(_) => 413,
            Self::Busy(_) => 429,
            Self::Internal(_) => 500,
            Self::Transfer(_) => 502,
            Self::Disabled(_) => 503,
            Self::Timeout(_) => 504,
        }
    }

    /// 取出可展示的消息（消费 self）
    #[must_use]
    pub fn into_message(self) -> String {
        match self {
            Self::InvalidInput(message)
            | Self::HostNotFound(message)
            | Self::HostDisabled(message)
            | Self::PathNotFound(message)
            | Self::PermissionDenied(message)
            | Self::Conflict(message)
            | Self::TooLarge(message)
            | Self::Busy(message)
            | Self::Disabled(message)
            | Self::Timeout(message)
            | Self::Transfer(message)
            | Self::Internal(message) => message,
        }
    }
}

impl std::fmt::Display for SftpServiceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let message = match self {
            Self::InvalidInput(message)
            | Self::HostNotFound(message)
            | Self::HostDisabled(message)
            | Self::PathNotFound(message)
            | Self::PermissionDenied(message)
            | Self::Conflict(message)
            | Self::TooLarge(message)
            | Self::Busy(message)
            | Self::Disabled(message)
            | Self::Timeout(message)
            | Self::Transfer(message)
            | Self::Internal(message) => message,
        };
        f.write_str(message)
    }
}

impl From<SftpServiceError> for String {
    fn from(error: SftpServiceError) -> Self {
        error.into_message()
    }
}

// ======================== DTO ========================

/// 单个文件 / 目录（前端直接消费）
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct SftpEntryView {
    /// 名称（不含父目录）
    pub name: String,
    /// 绝对路径（前端操作时原样回传）
    pub path: String,
    /// 类型：file / dir / symlink / other
    pub kind: String,
    /// 大小（字节）
    pub size: u64,
    /// 权限位（数字，如 0o644）
    pub mode: Option<u32>,
    /// 权限位（文本，如 `rw-r--r--`）
    pub mode_text: Option<String>,
    /// 属主 / 属组
    pub uid: Option<u32>,
    pub gid: Option<u32>,
    pub owner: Option<String>,
    pub group: Option<String>,
    /// 修改时间（epoch 毫秒）
    pub modified_ms: Option<i64>,
    /// 是否目录 / 是否符号链接（前端免解析 `kind`）
    pub is_dir: bool,
    pub is_symlink: bool,
}

/// 远端文件系统容量
#[derive(Debug, Clone, Copy, Serialize, Deserialize, utoipa::ToSchema)]
pub struct SftpFsView {
    /// 总容量（字节）
    pub total_bytes: u64,
    /// 已用（字节）
    pub used_bytes: u64,
    /// 可用（字节）
    pub available_bytes: u64,
}

/// 目录列表结果
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct SftpListResult {
    /// 规范化后的目录绝对路径
    pub path: String,
    /// 父目录（根目录为 null）
    pub parent: Option<String>,
    /// 条目（目录优先 + 名称不区分大小写）
    pub entries: Vec<SftpEntryView>,
    /// 是否因条目上限被截断
    pub truncated: bool,
    /// 容量信息（远端不支持 statvfs 时为 null）
    pub fs: Option<SftpFsView>,
    /// 非致命提示（如容量读取失败）
    pub warnings: Vec<String>,
}

/// 删除结果（逐条成败，前端可按条提示）
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct SftpDeleteResult {
    /// 成功删除的路径
    pub deleted: Vec<String>,
    /// 失败项
    pub failed: Vec<SftpDeleteFailure>,
}

/// 删除失败项
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct SftpDeleteFailure {
    /// 路径
    pub path: String,
    /// 失败原因（不含凭证 / 不含内容）
    pub message: String,
}

/// 上传结果
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct SftpUploadResult {
    /// 目标绝对路径
    pub path: String,
    /// 已写入字节数
    pub bytes: u64,
    /// 是否覆盖了已存在文件
    pub overwritten: bool,
    /// 审计行 id（字符串，便于前端跳查）
    pub op_id: String,
}

/// 文件操作审计视图
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct SftpFileOpView {
    /// 审计行 id
    pub id: String,
    /// 主机 id
    pub target_id: String,
    /// 主机别名
    pub target_name: Option<String>,
    /// 操作：mkdir / rename / delete / upload / download
    pub op: String,
    /// 路径
    pub path: String,
    /// rename 的目标路径
    pub new_path: Option<String>,
    /// 字节数
    pub bytes: i64,
    /// 状态：running / success / failed / aborted
    pub state: String,
    /// 失败原因
    pub error: Option<String>,
    /// 客户端 IP
    pub client_ip: Option<String>,
    /// 开始 / 结束时间（RFC3339）
    pub started_at: Option<String>,
    pub ended_at: Option<String>,
}

/// 新建目录入参
#[derive(Debug, Clone, Default, Deserialize, utoipa::ToSchema)]
pub struct SftpCreateDirInput {
    /// 父目录绝对路径（缺省 `/`）
    #[serde(default)]
    pub parent: Option<String>,
    /// 新目录名（不含 `/`）
    pub name: String,
}

/// 重命名入参
#[derive(Debug, Clone, Default, Deserialize, utoipa::ToSchema)]
pub struct SftpRenameInput {
    /// 源路径（绝对路径）
    pub path: String,
    /// 新名称（同目录改名，不含 `/`）
    #[serde(default, alias = "newName")]
    pub new_name: String,
}

/// 批量删除入参
#[derive(Debug, Clone, Default, Deserialize, utoipa::ToSchema)]
pub struct SftpDeleteInput {
    /// 待删除路径（绝对路径，最多 200 条）
    #[serde(default)]
    pub paths: Vec<String>,
    /// 是否允许删除「空目录」
    #[serde(default, alias = "allowDir")]
    pub allow_dir: bool,
}

/// 下载票据入参
#[derive(Debug, Clone, Default, Deserialize, utoipa::ToSchema)]
pub struct SftpDownloadInput {
    /// 文件绝对路径
    pub path: String,
}

// ======================== 路径规整 ========================

/// 规整远端路径：拦截控制字符 / `..`，折叠重复 `/`
///
/// 说明：远端 `sshd` 的 OS 权限才是越权边界，这里只做「非法输入 / 误删」防护。
///
/// # Errors
///
/// 空串 / 超长 / 含 NUL 或控制字符 / 含 `..` 段 / 需要绝对路径但给了相对路径。
pub fn normalize_path(raw: &str) -> Result<String, SftpServiceError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(SftpServiceError::InvalidInput("路径不能为空".to_string()));
    }
    if trimmed.len() > remote_shell::MAX_PATH_BYTES {
        return Err(SftpServiceError::InvalidInput(format!(
            "路径过长（上限 {} 字节）",
            remote_shell::MAX_PATH_BYTES
        )));
    }
    if trimmed
        .chars()
        .any(|ch| ch == '\0' || (ch as u32) < 0x20 || (ch as u32) == 0x7f)
    {
        return Err(SftpServiceError::InvalidInput(
            "路径不能包含 NUL 或控制字符".to_string(),
        ));
    }
    let absolute = trimmed.starts_with('/');
    let mut segments: Vec<&str> = Vec::new();
    for segment in trimmed.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                return Err(SftpServiceError::InvalidInput(
                    "路径不能包含 `..`（请使用列表里返回的绝对路径）".to_string(),
                ));
            }
            other => segments.push(other),
        }
    }
    let joined = format!("/{}", segments.join("/"));
    if !absolute {
        // 相对路径（如 `.` 表示家目录）留给 realpath 解析，但写操作必须绝对路径
        return Ok(if joined == "/" {
            ".".to_string()
        } else {
            joined.trim_start_matches('/').to_string()
        });
    }
    Ok(if joined.is_empty() {
        "/".to_string()
    } else {
        joined
    })
}

/// 规整「名称」（目录名 / 新文件名）：不能含 `/`，不能是 `.` / `..`
///
/// # Errors
///
/// 空 / 含 `/` / 为 `.` 或 `..` / 含控制字符。
pub fn normalize_name(raw: &str) -> Result<String, SftpServiceError> {
    let name = raw.trim();
    if name.is_empty() {
        return Err(SftpServiceError::InvalidInput("名称不能为空".to_string()));
    }
    if name.contains('/') {
        return Err(SftpServiceError::InvalidInput(
            "名称不能包含 `/`".to_string(),
        ));
    }
    if name == "." || name == ".." {
        return Err(SftpServiceError::InvalidInput("名称非法".to_string()));
    }
    if name.chars().count() > 255 {
        return Err(SftpServiceError::InvalidInput(
            "名称不能超过 255 个字符".to_string(),
        ));
    }
    if name
        .chars()
        .any(|ch| ch == '\0' || (ch as u32) < 0x20 || (ch as u32) == 0x7f)
    {
        return Err(SftpServiceError::InvalidInput(
            "名称不能包含 NUL 或控制字符".to_string(),
        ));
    }
    Ok(name.to_string())
}

/// 权限位 → `rw-r--r--` 文本（含 setuid / setgid / sticky 的 s/t 标记）
#[must_use]
pub fn format_mode(mode: u32) -> String {
    const CHARS: [[char; 3]; 3] = [['r', 'w', 'x'], ['r', 'w', 'x'], ['r', 'w', 'x']];
    let mut text = String::with_capacity(9);
    for (index, bits) in CHARS.iter().enumerate() {
        let shift = 6 - index * 3;
        let value = (mode >> shift) & 0o7;
        for (bit, ch) in bits.iter().enumerate() {
            let set = value & (1 << (2 - bit)) != 0;
            text.push(if set { *ch } else { '-' });
        }
    }
    // setuid / setgid / sticky 覆盖对应位
    if mode & 0o4000 != 0 {
        text.replace_range(2..3, if mode & 0o100 != 0 { "s" } else { "S" });
    }
    if mode & 0o2000 != 0 {
        text.replace_range(5..6, if mode & 0o010 != 0 { "s" } else { "S" });
    }
    if mode & 0o1000 != 0 {
        text.replace_range(8..9, if mode & 0o001 != 0 { "t" } else { "T" });
    }
    text
}

// ======================== 连接与审计 ========================

/// 取写连接池
fn write_pool() -> Result<sqlx::PgPool, SftpServiceError> {
    database::get_write_pool()
        .map_err(|err| SftpServiceError::Internal(format!("数据库连接失败: {err}")))
}

/// `SshError` → 业务错误（不解析字符串，只按变体映射）
fn map_ssh_error(error: SshError) -> SftpServiceError {
    match error {
        SshError::Disabled => SftpServiceError::Disabled(
            "SFTP 传输未编译进来（请为 remote-shell 开启 sftp feature）".to_string(),
        ),
        SshError::Sftp(failure) => match failure {
            SftpFailure::NotFound(message) => SftpServiceError::PathNotFound(message),
            SftpFailure::PermissionDenied(message) => SftpServiceError::PermissionDenied(message),
            SftpFailure::Timeout(message) => SftpServiceError::Timeout(message),
            SftpFailure::Unsupported(message)
            | SftpFailure::ConnectionLost(message)
            | SftpFailure::Other(message) => SftpServiceError::Transfer(message),
        },
        SshError::InvalidSpec(message)
        | SshError::Credential(message)
        | SshError::AuthFailed(message) => SftpServiceError::InvalidInput(message),
        SshError::HostKeyMismatch(message) => SftpServiceError::InvalidInput(message),
        SshError::Connect(message)
        | SshError::Handshake(message)
        | SshError::Rejected(message)
        | SshError::Closed(message)
        | SshError::Other(message) => SftpServiceError::Transfer(message),
    }
}

/// 打开一条 SFTP 连接（校验主机可用性 + 严格指纹 + 并发闸门）
///
/// 返回的 `ConcurrencyGuard` 必须与 client 同寿：drop 即归还并发配额。
async fn open_client(
    user_id: i64,
    target_id: i64,
) -> Result<(Arc<SftpClient>, ConcurrencyGuard), SftpServiceError> {
    if !sftp_enabled() {
        return Err(SftpServiceError::Disabled(
            "SFTP 传输未编译进来（请为 remote-shell 开启 sftp feature）".to_string(),
        ));
    }
    let row = ssh_service::load_target_row(target_id)
        .await
        .map_err(|err| {
            if err.contains("不存在") {
                SftpServiceError::HostNotFound(err)
            } else {
                SftpServiceError::Internal(err)
            }
        })?;
    if row.enabled == 0 {
        return Err(SftpServiceError::HostDisabled(format!(
            "主机「{}」已停用",
            row.target_name
        )));
    }
    let strict = row.strict_host_key_check != 0;
    let known_fingerprint = row
        .host_key_fingerprint
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    if strict && known_fingerprint.is_none() {
        return Err(SftpServiceError::HostDisabled(format!(
            "主机「{}」未记录主机指纹，请先在终端页扫描指纹并确认后再传文件",
            row.target_name
        )));
    }

    let auth = ssh_service::auth_from_row(&row).map_err(SftpServiceError::InvalidInput)?;
    let spec = ssh_service::spec_from_row(&row, auth, strict && known_fingerprint.is_some())
        .map_err(SftpServiceError::InvalidInput)?;

    let guard = acquire(user_id).await?;
    let timeout = spec.timeout() + Duration::from_secs(OPEN_TIMEOUT_MARGIN_SECS);
    let outcome = tokio::time::timeout(timeout, open_sftp(&spec)).await;
    match outcome {
        Err(_) => Err(SftpServiceError::Timeout(format!(
            "连接主机「{}」超时（{} 秒）",
            row.target_name,
            timeout.as_secs()
        ))),
        Ok(Err(error)) => Err(map_ssh_error(error)),
        Ok(Ok(client)) => Ok((Arc::new(client), guard)),
    }
}

/// 插入审计行（state = running），返回审计 id
async fn insert_file_op(
    target_id: i64,
    user_id: i64,
    op: &str,
    path: &str,
    new_path: Option<&str>,
    client_ip: Option<&str>,
) -> Result<i64, SftpServiceError> {
    let pool = write_pool()?;
    let p = database::schema_prefix();
    let sql = format!(
        "INSERT INTO {p}ops_ssh_file_op \
         (id, target_id, user_id, op, path, new_path, bytes, state, client_ip, started_at) \
         VALUES ($1, $2, $3, $4, $5, $6, 0, 'running', $7, NOW()) RETURNING id"
    );
    sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(sql))
        .bind(next_id() as i64)
        .bind(target_id)
        .bind(user_id)
        .bind(op)
        .bind(path)
        .bind(new_path)
        .bind(client_ip)
        .fetch_one(&pool)
        .await
        .map_err(|err| SftpServiceError::Internal(format!("写入文件操作审计失败: {err}")))
}

/// 收尾审计行（`success` / `failed` / `aborted`）
///
/// `schema` 必须由调用方显式传入：下载路由没有 auth 中间件，
/// task-local 里没有租户上下文，`schema_prefix()` 会回落 `public`。
async fn finalize_file_op(
    schema: &str,
    op_id: i64,
    state: &str,
    bytes: u64,
    error: Option<&str>,
) -> Result<(), String> {
    let schema = schema.to_string();
    let state = state.to_string();
    let error = error.map(ToString::to_string);
    let bytes = i64::try_from(bytes).unwrap_or(i64::MAX);
    database::with_schema(schema, async move {
        let pool = database::get_write_pool().map_err(|err| err.to_string())?;
        let p = database::schema_prefix();
        let sql = format!(
            "UPDATE {p}ops_ssh_file_op SET state = $2, ended_at = NOW(), bytes = $3, error = $4 \
             WHERE id = $1"
        );
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(op_id)
            .bind(state)
            .bind(bytes)
            .bind(error)
            .execute(&pool)
            .await
            .map(|_| ())
            .map_err(|err| err.to_string())
    })
    .await
}

/// 异步收尾（失败只记日志，绝不 panic：可能发生在 Drop 里）
fn spawn_finalize(
    schema: String,
    op_id: i64,
    state: &'static str,
    bytes: u64,
    error: Option<String>,
) {
    tokio::spawn(async move {
        if let Err(err) = finalize_file_op(&schema, op_id, state, bytes, error.as_deref()).await {
            warn!(op_id, error = %err, "更新文件操作审计状态失败");
        }
    });
}

/// 传输层条目 → 视图（`mode_text` 顺手补齐，前端不用再算）
fn entry_view(entry: SftpEntry) -> SftpEntryView {
    let is_dir = entry.kind.as_str() == "dir";
    let is_symlink = entry.kind.as_str() == "symlink";
    SftpEntryView {
        name: entry.name,
        path: entry.path,
        kind: entry.kind.as_str().to_string(),
        size: entry.size,
        mode: entry.mode,
        mode_text: entry.mode.map(format_mode),
        uid: entry.uid,
        gid: entry.gid,
        owner: entry.owner,
        group: entry.group,
        modified_ms: entry.modified_ms,
        is_dir,
        is_symlink,
    }
}

fn listing_view(listing: SftpListing, show_hidden: bool) -> SftpListResult {
    let warnings = Vec::new();
    let entries = listing
        .entries
        .into_iter()
        .filter(|entry| show_hidden || !remote_shell::is_hidden_name(&entry.name))
        .map(entry_view)
        .collect::<Vec<_>>();
    SftpListResult {
        path: listing.path,
        parent: listing.parent,
        entries,
        truncated: listing.truncated,
        fs: listing.fs.map(|fs| SftpFsView {
            total_bytes: fs.total_bytes,
            used_bytes: fs.used_bytes,
            available_bytes: fs.available_bytes,
        }),
        warnings,
    }
}

// ======================== 写操作：新建 / 重命名 / 删除 ========================

/// 新建目录
///
/// # Errors
///
/// 名称非法、父目录不存在、目标已存在（409）、权限不足。
pub async fn create_dir(
    user_id: i64,
    target_id: i64,
    input: SftpCreateDirInput,
    client_ip: Option<String>,
) -> Result<SftpEntryView, SftpServiceError> {
    let name = normalize_name(&input.name)?;
    let parent = normalize_path(input.parent.as_deref().unwrap_or("/"))?;
    if !parent.starts_with('/') {
        return Err(SftpServiceError::InvalidInput(
            "父目录必须是绝对路径".to_string(),
        ));
    }
    let path = remote_shell::join_path(&parent, &name);

    let (client, _guard) = open_client(user_id, target_id).await?;
    let result = async {
        if client.stat(&path, false).await.is_ok() {
            return Err(SftpServiceError::Conflict(format!("「{path}」已存在")));
        }
        client.create_dir(&path).await.map_err(map_ssh_error)?;
        client.stat(&path, false).await.map_err(map_ssh_error)
    }
    .await;
    client.close().await;

    match result {
        Ok(entry) => {
            audit_one(
                target_id,
                user_id,
                "mkdir",
                &path,
                None,
                client_ip.as_deref(),
                "success",
                0,
                None,
            );
            Ok(entry_view(entry))
        }
        Err(error) => {
            let message = error.to_string();
            audit_one(
                target_id,
                user_id,
                "mkdir",
                &path,
                None,
                client_ip.as_deref(),
                "failed",
                0,
                Some(&message),
            );
            Err(error)
        }
    }
}

/// 重命名（同目录改名）
///
/// # Errors
///
/// 名称非法、源不存在、目标已存在（409）、权限不足。
pub async fn rename(
    user_id: i64,
    target_id: i64,
    input: SftpRenameInput,
    client_ip: Option<String>,
) -> Result<SftpEntryView, SftpServiceError> {
    let path = normalize_path(&input.path)?;
    if !path.starts_with('/') {
        return Err(SftpServiceError::InvalidInput(
            "源路径必须是绝对路径".to_string(),
        ));
    }
    let new_name = normalize_name(&input.new_name)?;
    let parent = remote_shell::parent_path(&path)
        .ok_or_else(|| SftpServiceError::InvalidInput("不能重命名根目录".to_string()))?;
    let target_path = remote_shell::join_path(&parent, &new_name);
    if target_path == path {
        return Err(SftpServiceError::InvalidInput(
            "新旧名称相同，无需重命名".to_string(),
        ));
    }

    let (client, _guard) = open_client(user_id, target_id).await?;
    let result = async {
        if client.stat(&target_path, false).await.is_ok() {
            return Err(SftpServiceError::Conflict(format!(
                "「{target_path}」已存在，请换一个名称"
            )));
        }
        client
            .rename(&path, &target_path)
            .await
            .map_err(map_ssh_error)?;
        client.stat(&target_path, false).await.map_err(map_ssh_error)
    }
    .await;
    client.close().await;

    match result {
        Ok(entry) => {
            audit_one(
                target_id,
                user_id,
                "rename",
                &path,
                Some(&target_path),
                client_ip.as_deref(),
                "success",
                0,
                None,
            );
            Ok(entry_view(entry))
        }
        Err(error) => {
            let message = error.to_string();
            audit_one(
                target_id,
                user_id,
                "rename",
                &path,
                Some(&target_path),
                client_ip.as_deref(),
                "failed",
                0,
                Some(&message),
            );
            Err(error)
        }
    }
}


/// 批量删除（单文件 / 空目录；P1 不做递归）
///
/// 语义：逐条尝试并全部落审计；全部失败时直接返回第一条错误（状态码更准确），
/// 部分失败则返回 [`SftpDeleteResult`] 由 api 层决定呈现方式。
///
/// # Errors
///
/// 路径非法、空列表、超过 200 条、主机不可用。
pub async fn delete(
    user_id: i64,
    target_id: i64,
    input: SftpDeleteInput,
    client_ip: Option<String>,
) -> Result<SftpDeleteResult, SftpServiceError> {
    if input.paths.is_empty() {
        return Err(SftpServiceError::InvalidInput(
            "请选择要删除的文件".to_string(),
        ));
    }
    if input.paths.len() > 200 {
        return Err(SftpServiceError::InvalidInput(
            "单次最多删除 200 个文件".to_string(),
        ));
    }
    let mut paths = Vec::with_capacity(input.paths.len());
    for raw in &input.paths {
        let path = normalize_path(raw)?;
        if !path.starts_with('/') {
            return Err(SftpServiceError::InvalidInput(
                "删除路径必须是绝对路径".to_string(),
            ));
        }
        if path == "/" {
            return Err(SftpServiceError::InvalidInput("不能删除根目录".to_string()));
        }
        paths.push(path);
    }

    let (client, _guard) = open_client(user_id, target_id).await?;
    let mut deleted = Vec::new();
    let mut failed = Vec::new();
    for path in paths {
        match remove_one(&client, &path, input.allow_dir).await {
            Ok(()) => {
                audit_one(
                    target_id,
                    user_id,
                    "delete",
                    &path,
                    None,
                    client_ip.as_deref(),
                    "success",
                    0,
                    None,
                );
                deleted.push(path);
            }
            Err(error) => {
                let message = error.to_string();
                audit_one(
                    target_id,
                    user_id,
                    "delete",
                    &path,
                    None,
                    client_ip.as_deref(),
                    "failed",
                    0,
                    Some(&message),
                );
                failed.push(SftpDeleteFailure {
                    path,
                    message,
                });
            }
        }
    }
    client.close().await;

    if deleted.is_empty() && !failed.is_empty() {
        let first = failed
            .first()
            .map(|item| item.message.clone())
            .unwrap_or_default();
        return Err(if first.contains("非空") {
            SftpServiceError::Conflict(first)
        } else {
            SftpServiceError::Transfer(first)
        });
    }
    Ok(SftpDeleteResult { deleted, failed })
}

/// 删单条：先看属性（文件 → `remove_file`；目录 → 仅空目录且 `allow_dir` 才删）
async fn remove_one(
    client: &Arc<SftpClient>,
    path: &str,
    allow_dir: bool,
) -> Result<(), SftpServiceError> {
    let entry = client.stat(path, false).await.map_err(map_ssh_error)?;
    if !entry.kind.is_dir() {
        return client.remove_file(path).await.map_err(map_ssh_error);
    }
    if !allow_dir {
        return Err(SftpServiceError::Conflict(format!(
            "「{path}」是目录，请勾选「允许删除空目录」后再试"
        )));
    }
    match client.remove_dir(path).await {
        Ok(()) => Ok(()),
        Err(error) => {
            // 非空目录：远端只回 Failure，这里再探一次以给出准确原因（409）
            if let Ok(listing) = client.list_dir(path, 5).await {
                if !listing.entries.is_empty() {
                    return Err(SftpServiceError::Conflict(format!(
                        "目录「{path}」非空，当前版本不支持递归删除"
                    )));
                }
            }
            Err(map_ssh_error(error))
        }
    }
}

/// 写一条审计（一次写操作一条行；失败不影响主流程）
fn audit_one(
    target_id: i64,
    user_id: i64,
    op: &'static str,
    path: &str,
    new_path: Option<&str>,
    client_ip: Option<&str>,
    state: &'static str,
    bytes: u64,
    error: Option<&str>,
) {
    let schema = database::current_schema_name();
    let path = path.to_string();
    let new_path = new_path.map(ToString::to_string);
    let client_ip = client_ip.map(ToString::to_string);
    let error = error.map(ToString::to_string);
    tokio::spawn(async move {
        let op_id = match insert_file_op(
            target_id,
            user_id,
            op,
            &path,
            new_path.as_deref(),
            client_ip.as_deref(),
        )
        .await
        {
            Ok(id) => id,
            Err(err) => {
                warn!(error = %err, "写入文件操作审计失败（忽略）");
                return;
            }
        };
        if let Err(err) = finalize_file_op(&schema, op_id, state, bytes, error.as_deref()).await {
            warn!(op_id, error = %err, "收尾文件操作审计失败（忽略）");
        }
    });
}

// ======================== 上传 ========================

/// 上传会话（流式写入；`write_chunk` → `finish` / `abort`）
pub struct SftpUploader {
    inner: Option<UploadInner>,
    _guard: ConcurrencyGuard,
}

struct UploadInner {
    client: Arc<SftpClient>,
    stream: Option<SftpWriteStream>,
    temp_path: String,
    target_path: String,
    op_id: i64,
    schema: String,
    written: u64,
    max_bytes: u64,
    overwritten: bool,
}

impl SftpUploader {
    /// 已写入字节数
    #[must_use]
    pub fn written(&self) -> u64 {
        self.inner.as_ref().map_or(0, |inner| inner.written)
    }

    /// 写一块数据（单块超时受 `SSH_SFTP_IDLE_TIMEOUT_SECS` 约束）
    ///
    /// # Errors
    ///
    /// 超过单文件上限（413）、单块写入超时（504）、远端写入失败（502）。
    pub async fn write_chunk(&mut self, chunk: &[u8]) -> Result<(), SftpServiceError> {
        let inner = self
            .inner
            .as_mut()
            .ok_or_else(|| SftpServiceError::Internal("上传会话已结束".to_string()))?;
        let length = u64::try_from(chunk.len()).unwrap_or(u64::MAX);
        if inner.written.saturating_add(length) > inner.max_bytes {
            return Err(SftpServiceError::TooLarge(format!(
                "文件超过单次上传上限（{} 字节）",
                inner.max_bytes
            )));
        }
        let timeout = config().idle_timeout;
        let stream = inner
            .stream
            .as_mut()
            .ok_or_else(|| SftpServiceError::Internal("上传流已关闭".to_string()))?;
        match tokio::time::timeout(timeout, stream.write_all(chunk)).await {
            Err(_) => Err(SftpServiceError::Timeout(format!(
                "写入远端超时（{} 秒无进展）",
                timeout.as_secs()
            ))),
            Ok(Err(error)) => Err(SftpServiceError::Transfer(format!(
                "写入远端失败：{error}"
            ))),
            Ok(Ok(())) => {
                inner.written = inner.written.saturating_add(length);
                Ok(())
            }
        }
    }

    /// 收尾：`fsync` + 关闭 → 临时文件原子替换目标 → 审计 success
    ///
    /// # Errors
    ///
    /// 关闭失败 / 替换失败（失败时临时文件会被清理）。
    pub async fn finish(mut self) -> Result<SftpUploadResult, SftpServiceError> {
        let Some(inner) = self.inner.take() else {
            return Err(SftpServiceError::Internal("上传会话已结束".to_string()));
        };
        let UploadInner {
            client,
            stream,
            temp_path,
            target_path,
            op_id,
            schema,
            written,
            overwritten,
            ..
        } = inner;
        let result = async {
            let stream =
                stream.ok_or_else(|| SftpServiceError::Internal("上传流已关闭".to_string()))?;
            stream.finish().await.map_err(map_ssh_error)?;
            client
                .rename(&temp_path, &target_path)
                .await
                .map_err(map_ssh_error)
        }
        .await;

        match result {
            Ok(()) => {
                client.close().await;
                if let Err(err) = finalize_file_op(&schema, op_id, "success", written, None).await {
                    warn!(op_id, error = %err, "收尾上传审计失败（忽略）");
                }
                info!(path = %target_path, bytes = written, "SFTP 上传完成");
                Ok(SftpUploadResult {
                    path: target_path,
                    bytes: written,
                    overwritten,
                    op_id: op_id.to_string(),
                })
            }
            Err(error) => {
                // 清理临时文件；连接已坏时忽略二次错误
                let _ = client.remove_file(&temp_path).await;
                client.close().await;
                let message = error.to_string();
                if let Err(err) =
                    finalize_file_op(&schema, op_id, "failed", written, Some(&message)).await
                {
                    warn!(op_id, error = %err, "收尾上传审计失败（忽略）");
                }
                Err(error)
            }
        }
    }

    /// 放弃上传（清理临时文件 + 审计 failed）
    pub async fn abort(mut self, reason: &str) {
        let Some(inner) = self.inner.take() else {
            return;
        };
        if let Some(stream) = inner.stream {
            stream.abort();
        }
        let _ = inner.client.remove_file(&inner.temp_path).await;
        inner.client.close().await;
        if let Err(err) = finalize_file_op(
            &inner.schema,
            inner.op_id,
            "failed",
            inner.written,
            Some(reason),
        )
        .await
        {
            warn!(op_id = inner.op_id, error = %err, "收尾上传审计失败（忽略）");
        }
        debug!(path = %inner.target_path, reason, "SFTP 上传已放弃");
    }
}

/// 开始上传：校验目标 → 探测同名 → 建临时文件 → 写审计 running
///
/// # Errors
///
/// 目标路径非法 / 主机不可用 / 已存在且 `overwrite = false`（409）/ 审计写库失败。
pub async fn upload_start(
    user_id: i64,
    target_id: i64,
    raw_path: String,
    overwrite: bool,
    client_ip: Option<String>,
) -> Result<SftpUploader, SftpServiceError> {
    let path = normalize_path(&raw_path)?;
    if !path.starts_with('/') {
        return Err(SftpServiceError::InvalidInput(
            "上传目标必须是绝对路径".to_string(),
        ));
    }
    let name = remote_shell::file_name_of(&path);
    normalize_name(&name)?;
    let parent = remote_shell::parent_path(&path)
        .ok_or_else(|| SftpServiceError::InvalidInput("不能上传到根目录".to_string()))?;

    let (client, guard) = open_client(user_id, target_id).await?;
    let existing = client.stat(&path, false).await.ok();
    if let Some(entry) = existing.as_ref() {
        if entry.kind.is_dir() {
            client.close().await;
            return Err(SftpServiceError::Conflict(format!(
                "「{path}」是同名目录，不能上传同名文件"
            )));
        }
        if !overwrite {
            client.close().await;
            return Err(SftpServiceError::Conflict(format!(
                "「{name}」已存在，请确认是否覆盖"
            )));
        }
    }

    let op_id =
        match insert_file_op(target_id, user_id, "upload", &path, None, client_ip.as_deref()).await {
            Ok(id) => id,
            Err(error) => {
                client.close().await;
                return Err(error);
            }
        };
    let temp_path = remote_shell::join_path(&parent, &format!(".{name}.sftptmp-{op_id}"));
    let stream = match client.open_write(&temp_path, 0, true).await {
        Ok(stream) => stream,
        Err(error) => {
            client.close().await;
            let message = error.to_string();
            if let Err(err) = finalize_file_op(
                &database::current_schema_name(),
                op_id,
                "failed",
                0,
                Some(&message),
            )
            .await
            {
                warn!(op_id, error = %err, "收尾上传审计失败（忽略）");
            }
            return Err(map_ssh_error(error));
        }
    };

    Ok(SftpUploader {
        inner: Some(UploadInner {
            client,
            stream: Some(stream),
            temp_path,
            target_path: path,
            op_id,
            schema: database::current_schema_name(),
            written: 0,
            max_bytes: config().max_upload_bytes,
            overwritten: existing.is_some(),
        }),
        _guard: guard,
    })
}

// ======================== 下载 ========================

/// 下载结果：流式 reader + 元信息（`reader` 被 drop 时审计自动收尾）
pub struct SftpDownload {
    /// 文件名（用于 `Content-Disposition`）
    pub file_name: String,
    /// 文件大小（字节，用于 `Content-Length`）
    pub size: u64,
    /// 主机 id
    pub target_id: i64,
    /// 规范化后的绝对路径
    pub path: String,
    /// 已接入字节计数与审计收尾的只读流
    pub reader: Box<dyn AsyncRead + Send + Unpin>,
}

/// 开始下载：校验是普通文件 → 开只读流 + 写审计 running
///
/// # Errors
///
/// 路径非法 / 目录不可下载（409）/ 主机不可用 / 路径不存在。
pub async fn download_open(
    user_id: i64,
    target_id: i64,
    raw_path: String,
    client_ip: Option<String>,
) -> Result<SftpDownload, SftpServiceError> {
    let path = normalize_path(&raw_path)?;
    if !path.starts_with('/') {
        return Err(SftpServiceError::InvalidInput(
            "下载路径必须是绝对路径".to_string(),
        ));
    }
    let (client, guard) = open_client(user_id, target_id).await?;
    let entry = match client.stat(&path, true).await {
        Ok(entry) => entry,
        Err(error) => {
            client.close().await;
            return Err(map_ssh_error(error));
        }
    };
    if entry.kind.is_dir() {
        client.close().await;
        return Err(SftpServiceError::Conflict(
            "目录不支持直接下载（请先打包，见 P4）".to_string(),
        ));
    }
    let file_name = if entry.name.is_empty() {
        remote_shell::file_name_of(&path)
    } else {
        entry.name.clone()
    };
    let op_id =
        match insert_file_op(target_id, user_id, "download", &path, None, client_ip.as_deref()).await
        {
            Ok(id) => id,
            Err(error) => {
                client.close().await;
                return Err(error);
            }
        };
    let stream = match client.open_read(&path, 0).await {
        Ok(stream) => stream,
        Err(error) => {
            client.close().await;
            let message = error.to_string();
            if let Err(err) = finalize_file_op(
                &database::current_schema_name(),
                op_id,
                "failed",
                0,
                Some(&message),
            )
            .await
            {
                warn!(op_id, error = %err, "收尾下载审计失败（忽略）");
            }
            return Err(map_ssh_error(error));
        }
    };

    let reader = CountingReader {
        inner: Box::new(stream),
        client,
        _guard: guard,
        schema: database::current_schema_name(),
        op_id,
        bytes: AtomicU64::new(0),
        finished: AtomicBool::new(false),
    };
    Ok(SftpDownload {
        file_name,
        size: entry.size,
        target_id,
        path,
        reader: Box::new(reader),
    })
}

/// 统计字节数并在流结束时收尾审计的只读流
///
/// - 读到 EOF → 审计 `success`（字节数 = 实际发出的字节数）
/// - 读到错误 / 被提前 drop（客户端取消下载）→ 审计 `aborted`
struct CountingReader {
    inner: Box<dyn AsyncRead + Send + Unpin>,
    /// 持有连接，保证读完后由本结构负责关闭
    client: Arc<SftpClient>,
    _guard: ConcurrencyGuard,
    schema: String,
    op_id: i64,
    bytes: AtomicU64,
    finished: AtomicBool,
}

impl CountingReader {
    fn finish(&self, state: &'static str, error: Option<String>) {
        if self.finished.swap(true, Ordering::SeqCst) {
            return;
        }
        let bytes = self.bytes.load(Ordering::Relaxed);
        spawn_finalize(self.schema.clone(), self.op_id, state, bytes, error);
    }
}

impl AsyncRead for CountingReader {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        let before = buf.filled().len();
        let this = self.get_mut();
        let outcome = Pin::new(&mut this.inner).poll_read(cx, buf);
        match outcome {
            Poll::Pending => Poll::Pending,
            Poll::Ready(Ok(())) => {
                let read = buf.filled().len().saturating_sub(before);
                if read == 0 {
                    this.finish("success", None);
                } else {
                    this.bytes
                        .fetch_add(u64::try_from(read).unwrap_or(u64::MAX), Ordering::Relaxed);
                }
                Poll::Ready(Ok(()))
            }
            Poll::Ready(Err(error)) => {
                // 流已发出 header，无法再改状态码：只能断流 + 落审计 + 告警（方案 §7.3）
                warn!(op_id = this.op_id, error = %error, "SFTP 下载中断：读取远端失败");
                this.finish("aborted", Some(format!("读取远端数据失败：{error}")));
                Poll::Ready(Err(error))
            }
        }
    }
}

impl Drop for CountingReader {
    fn drop(&mut self) {
        // 未读到 EOF 就被丢弃 = 客户端取消 / 连接中断
        self.finish("aborted", Some("客户端中断下载".to_string()));
        let client = Arc::clone(&self.client);
        tokio::spawn(async move { client.close().await });
    }
}

/// 列目录（`path` 缺省为登录用户家目录）
///
/// # Errors
///
/// 主机不可用、路径不存在 / 非目录、权限不足、连接超时。
pub async fn list_dir(
    user_id: i64,
    target_id: i64,
    path: Option<String>,
    show_hidden: bool,
    limit: Option<usize>,
) -> Result<SftpListResult, SftpServiceError> {
    let raw = path.unwrap_or_else(|| ".".to_string());
    let path = normalize_path(&raw)?;
    let limit = limit.unwrap_or(config().max_list_entries);
    let (client, _guard) = open_client(user_id, target_id).await?;
    let listing = client
        .list_dir(&path, limit)
        .await
        .map_err(map_ssh_error);
    client.close().await;
    listing.map(|listing| listing_view(listing, show_hidden))
}

/// 取单条属性（`follow = true` 跟随符号链接）
///
/// # Errors
///
/// 主机不可用、路径不存在、权限不足、连接超时。
pub async fn stat(
    user_id: i64,
    target_id: i64,
    path: String,
    follow: bool,
) -> Result<SftpEntryView, SftpServiceError> {
    let path = normalize_path(&path)?;
    let (client, _guard) = open_client(user_id, target_id).await?;
    let entry = client.stat(&path, follow).await.map_err(map_ssh_error);
    client.close().await;
    entry.map(entry_view)
}

// ======================== 审计查询 ========================

/// 查询文件操作审计（`target_id` 为空表示全部主机）
///
/// # Errors
///
/// 数据库不可用。
pub async fn list_file_ops(
    target_id: Option<i64>,
    limit: Option<i64>,
) -> Result<Vec<SftpFileOpView>, SftpServiceError> {
    let limit = limit
        .filter(|value| *value > 0)
        .unwrap_or(DEFAULT_FILE_OP_LIMIT)
        .min(500);
    let pool = write_pool()?;
    let p = database::schema_prefix();
    let sql = format!(
        "SELECT o.id, o.target_id, t.target_name, o.op, o.path, o.new_path, o.bytes, o.state, \
                o.error, o.client_ip, o.started_at, o.ended_at \
         FROM {p}ops_ssh_file_op o \
         LEFT JOIN {p}ops_ssh_target t ON t.id = o.target_id \
         WHERE ($1::BIGINT IS NULL OR o.target_id = $1) \
         ORDER BY o.started_at DESC LIMIT $2"
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(target_id)
        .bind(limit)
        .fetch_all(&pool)
        .await
        .map_err(|err| SftpServiceError::Internal(format!("查询文件操作审计失败: {err}")))?;
    use sqlx::Row;
    let mut views = Vec::with_capacity(rows.len());
    for row in rows {
        let started: Option<chrono::DateTime<chrono::Utc>> = row.try_get("started_at").ok();
        let ended: Option<chrono::DateTime<chrono::Utc>> = row.try_get("ended_at").ok();
        views.push(SftpFileOpView {
            id: row.try_get::<i64, _>("id").unwrap_or_default().to_string(),
            target_id: row
                .try_get::<i64, _>("target_id")
                .unwrap_or_default()
                .to_string(),
            target_name: row.try_get("target_name").ok(),
            op: row.try_get("op").unwrap_or_default(),
            path: row.try_get("path").unwrap_or_default(),
            new_path: row.try_get("new_path").ok(),
            bytes: row.try_get("bytes").unwrap_or_default(),
            state: row.try_get("state").unwrap_or_default(),
            error: row.try_get("error").ok(),
            client_ip: row.try_get("client_ip").ok(),
            started_at: started.map(|value| value.to_rfc3339()),
            ended_at: ended.map(|value| value.to_rfc3339()),
        });
    }
    Ok(views)
}

/// 进程级信号量（全局并发上限）
fn global_semaphore() -> &'static Arc<Semaphore> {
    static SEM: OnceLock<Arc<Semaphore>> = OnceLock::new();
    SEM.get_or_init(|| Arc::new(Semaphore::new(config().max_concurrent)))
}

/// 单用户当前在途连接数
fn user_counts() -> &'static Mutex<HashMap<i64, usize>> {
    static COUNTS: OnceLock<Mutex<HashMap<i64, usize>>> = OnceLock::new();
    COUNTS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// 并发许可：drop 时归还全局许可并递减用户计数（断流也不会泄漏）
struct ConcurrencyGuard {
    _permit: OwnedSemaphorePermit,
    user_id: i64,
}

impl Drop for ConcurrencyGuard {
    fn drop(&mut self) {
        let mut counts = user_counts()
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(value) = counts.get_mut(&self.user_id) {
            *value = value.saturating_sub(1);
            if *value == 0 {
                counts.remove(&self.user_id);
            }
        }
    }
}

/// 申请并发许可（全局 + 单用户双层）
async fn acquire(user_id: i64) -> Result<ConcurrencyGuard, SftpServiceError> {
    {
        let mut counts = user_counts()
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let current = counts.get(&user_id).copied().unwrap_or(0);
        if current >= config().max_per_user {
            return Err(SftpServiceError::Busy(format!(
                "当前已有 {current} 个文件传输任务，单用户上限 {}，请稍后再试",
                config().max_per_user
            )));
        }
        counts.insert(user_id, current + 1);
    }
    let semaphore = Arc::clone(global_semaphore());
    match semaphore.try_acquire_owned() {
        Ok(permit) => Ok(ConcurrencyGuard {
            _permit: permit,
            user_id,
        }),
        Err(_) => {
            // 全局已满：立刻归还刚加上的用户计数
            let mut counts = user_counts()
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if let Some(value) = counts.get_mut(&user_id) {
                *value = value.saturating_sub(1);
                if *value == 0 {
                    counts.remove(&user_id);
                }
            }
            Err(SftpServiceError::Busy(
                "文件传输并发已达上限，请稍后再试".to_string(),
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_path_keeps_absolute_and_collapses_slashes() {
        assert_eq!(normalize_path("/opt//app/").expect("ok"), "/opt/app");
        assert_eq!(normalize_path("/").expect("ok"), "/");
        assert_eq!(normalize_path("/a/./b").expect("ok"), "/a/b");
    }

    #[test]
    fn normalize_path_rejects_parent_segments() {
        let error = normalize_path("/opt/../etc/passwd").unwrap_err();
        assert!(error.to_string().contains(".."), "{error}");
        assert_eq!(error.http_status(), 400);
    }

    #[test]
    fn normalize_path_rejects_control_chars_and_empty() {
        assert!(normalize_path("   ").is_err());
        assert!(normalize_path("/a\0b").is_err());
        assert!(normalize_path("/a\tb").is_err());
        assert!(normalize_path("/a\u{7f}b").is_err());
    }

    #[test]
    fn normalize_path_rejects_overlong_input() {
        let long = format!("/{}", "a".repeat(remote_shell::MAX_PATH_BYTES));
        assert!(normalize_path(&long).is_err());
    }

    #[test]
    fn normalize_path_keeps_relative_dot() {
        // `.`（家目录）保留，交给远端 realpath 解析
        assert_eq!(normalize_path(".").expect("ok"), ".");
        assert_eq!(normalize_path("logs/app.log").expect("ok"), "logs/app.log");
    }

    #[test]
    fn normalize_name_rejects_slash_and_dots() {
        assert!(normalize_name("a/b").is_err());
        assert!(normalize_name("..").is_err());
        assert!(normalize_name(" ").is_err());
        assert!(normalize_name("正常名称.txt").is_ok());
    }

    #[test]
    fn format_mode_renders_rwx() {
        assert_eq!(format_mode(0o644), "rw-r--r--");
        assert_eq!(format_mode(0o755), "rwxr-xr-x");
        assert_eq!(format_mode(0o000), "---------");
        assert_eq!(format_mode(0o4755), "rwsr-xr-x");
        assert_eq!(format_mode(0o1777), "rwxrwxrwt");
    }

    #[test]
    fn error_status_mapping_is_documented() {
        assert_eq!(
            SftpServiceError::InvalidInput(String::new()).http_status(),
            400
        );
        assert_eq!(
            SftpServiceError::HostNotFound(String::new()).http_status(),
            404
        );
        assert_eq!(
            SftpServiceError::PermissionDenied(String::new()).http_status(),
            403
        );
        assert_eq!(SftpServiceError::Conflict(String::new()).http_status(), 409);
        assert_eq!(SftpServiceError::TooLarge(String::new()).http_status(), 413);
        assert_eq!(SftpServiceError::Busy(String::new()).http_status(), 429);
        assert_eq!(SftpServiceError::Internal(String::new()).http_status(), 500);
        assert_eq!(SftpServiceError::Transfer(String::new()).http_status(), 502);
        assert_eq!(SftpServiceError::Disabled(String::new()).http_status(), 503);
        assert_eq!(SftpServiceError::Timeout(String::new()).http_status(), 504);
    }

    #[test]
    fn ssh_error_maps_to_expected_buckets() {
        let mapped = map_ssh_error(SshError::Sftp(SftpFailure::NotFound("x".into())));
        assert_eq!(mapped.http_status(), 404);
        let mapped = map_ssh_error(SshError::Sftp(SftpFailure::PermissionDenied("x".into())));
        assert_eq!(mapped.http_status(), 403);
        let mapped = map_ssh_error(SshError::Sftp(SftpFailure::Timeout("x".into())));
        assert_eq!(mapped.http_status(), 504);
        let mapped = map_ssh_error(SshError::Disabled);
        assert_eq!(mapped.http_status(), 503);
        let mapped = map_ssh_error(SshError::AuthFailed("x".into()));
        assert_eq!(mapped.http_status(), 400);
    }
}
