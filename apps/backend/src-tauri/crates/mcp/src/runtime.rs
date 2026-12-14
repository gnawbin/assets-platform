//! 本机 MCP 进程托管（P2）：缓存目录、命令白名单、环境变量过滤、端口分配、启停与日志。
//!
//! 安全边界（设计文档 §10）：
//! - **命令白名单**：默认 `uvx` / `python` / `python3` / `node` / `npx`，可用
//!   `MCP_COMMAND_ALLOWLIST` 覆盖（逗号分隔）；
//! - **环境变量过滤**：空值 / 非法变量名直接丢弃（防止空串覆盖代码默认值）；
//! - **路径约束**：工作目录与版本目录都必须在缓存根内，禁止绝对路径与 `..`；
//! - **日志脱敏**：调用方传入的敏感值（变量 / 认证头）在写入缓冲区前替换为 `******`。

use std::collections::{HashMap, VecDeque};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};
use tokio::process::{Child, Command};

use crate::error::McpError;

/// 日志缓冲区保留的最大行数。
pub const MAX_LOG_LINES: usize = 500;

/// 默认命令白名单。
pub const DEFAULT_COMMAND_ALLOWLIST: [&str; 5] = ["uvx", "python", "python3", "node", "npx"];

/// 缺省端口区间。
pub const DEFAULT_PORT_RANGE: (u16, u16) = (8100, 8199);

/// 缓存根目录。
///
/// 优先级：`MCP_CACHE_DIR` > Windows `%LOCALAPPDATA%\aliops\mcp` >
/// `~/.cache/aliops/mcp` > 系统临时目录。
#[must_use]
pub fn cache_root() -> PathBuf {
    if let Ok(dir) = std::env::var("MCP_CACHE_DIR") {
        let trimmed = dir.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }

    #[cfg(windows)]
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        return PathBuf::from(local).join("aliops").join("mcp");
    }

    #[cfg(not(windows))]
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home).join(".cache").join("aliops").join("mcp");
    }

    std::env::temp_dir().join("aliops-mcp")
}

/// 服务名 / 版本目录的单段安全校验（禁止 `.` / `..` / 分隔符）。
fn safe_segment(value: &str) -> Result<&str, McpError> {
    let value = value.trim();
    if value.is_empty() || value == "." || value == ".." {
        return Err(McpError::Invalid(format!("非法的目录名：{value}")));
    }
    if !value
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.'))
    {
        return Err(McpError::Invalid(format!(
            "目录名只允许字母、数字、`-`、`_`、`.`：{value}"
        )));
    }
    Ok(value)
}

/// 服务缓存目录：`{cache_root}/{service}`。
pub fn service_dir(service_name: &str) -> Result<PathBuf, McpError> {
    let service = safe_segment(service_name)?;
    Ok(cache_root().join(service))
}

/// 版本工作目录：`{cache_root}/{service}/v{version}`。
pub fn version_dir(service_name: &str, version_no: i32) -> Result<PathBuf, McpError> {
    if version_no <= 0 {
        return Err(McpError::Invalid(format!("版本号必须为正数：{version_no}")));
    }
    Ok(service_dir(service_name)?.join(format!("v{version_no}")))
}

/// 解析缓存子目录名 `v{n}`（非版本目录返回 `None`）。
///
/// 只认 `v` 前缀 + 正整数，供非默认版本缓存清理筛选目录。
#[must_use]
pub fn parse_version_dir_name(raw: &str) -> Option<i32> {
    let digits = raw.strip_prefix('v')?;
    let version_no = digits.parse::<i32>().ok()?;
    (version_no > 0).then_some(version_no)
}

/// 版本文件相对路径校验（拒绝绝对路径、`..`、`.`）。
pub fn safe_relative_path(raw: &str) -> Result<PathBuf, McpError> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err(McpError::Invalid("版本文件路径不能为空".to_string()));
    }
    let path = Path::new(raw);
    if path.is_absolute() {
        return Err(McpError::Invalid(format!(
            "版本文件路径必须是相对路径：{raw}"
        )));
    }
    for component in path.components() {
        if !matches!(component, Component::Normal(_)) {
            return Err(McpError::Invalid(format!(
                "版本文件路径包含非法片段：{raw}"
            )));
        }
    }
    Ok(path.to_path_buf())
}

/// 启动命令拆分（支持单 / 双引号；不经过 shell）。
pub fn split_command_line(line: &str) -> Result<(String, Vec<String>), McpError> {
    let mut tokens: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut has_token = false;

    for ch in line.trim().chars() {
        match quote {
            Some(quote_char) => {
                if ch == quote_char {
                    quote = None;
                } else {
                    current.push(ch);
                }
                has_token = true;
            }
            None => match ch {
                '\'' | '"' => {
                    quote = Some(ch);
                    has_token = true;
                }
                ' ' | '\t' => {
                    if has_token {
                        tokens.push(std::mem::take(&mut current));
                        has_token = false;
                    }
                }
                _ => {
                    current.push(ch);
                    has_token = true;
                }
            },
        }
    }

    if quote.is_some() {
        return Err(McpError::Invalid("启动命令的引号未闭合".to_string()));
    }
    if has_token {
        tokens.push(current);
    }

    let Some(command) = tokens.first().cloned() else {
        return Err(McpError::Invalid("启动命令不能为空".to_string()));
    };
    Ok((command, tokens.into_iter().skip(1).collect()))
}

/// 命令白名单（`MCP_COMMAND_ALLOWLIST` 逗号分隔，小写比较）。
#[must_use]
pub fn command_allowlist() -> Vec<String> {
    match std::env::var("MCP_COMMAND_ALLOWLIST") {
        Ok(raw) if !raw.trim().is_empty() => raw
            .split(',')
            .map(|item| item.trim().to_ascii_lowercase())
            .filter(|item| !item.is_empty())
            .collect(),
        _ => DEFAULT_COMMAND_ALLOWLIST
            .iter()
            .map(|item| (*item).to_string())
            .collect(),
    }
}

/// 命令是否在白名单内（按文件名主干比较，允许 `.exe` 与绝对路径）。
#[must_use]
pub fn is_command_allowed(command: &str) -> bool {
    let name = Path::new(command.trim())
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or(command)
        .to_ascii_lowercase();
    command_allowlist().iter().any(|item| item == &name)
}

/// 环境变量过滤：空值 / 空名 / 非法变量名直接丢弃（空值不得覆盖代码默认值）。
#[must_use]
pub fn filtered_env(vars: &[(String, String)]) -> Vec<(String, String)> {
    vars.iter()
        .filter_map(|(key, value)| {
            let key = key.trim();
            let value = value.trim();
            if key.is_empty() || value.is_empty() {
                return None;
            }
            let mut chars = key.chars();
            let first = chars.next()?;
            if !(first.is_ascii_alphabetic() || first == '_') {
                return None;
            }
            if !chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_') {
                return None;
            }
            Some((key.to_string(), value.to_string()))
        })
        .collect()
}

/// 端口区间（`MCP_PORT_RANGE=8100-8199`）。
#[must_use]
pub fn port_range() -> (u16, u16) {
    let Ok(raw) = std::env::var("MCP_PORT_RANGE") else {
        return DEFAULT_PORT_RANGE;
    };
    let mut parts = raw.split('-');
    let start = parts.next().and_then(|value| value.trim().parse().ok());
    let end = parts.next().and_then(|value| value.trim().parse().ok());
    match (start, end) {
        (Some(start), Some(end)) if start > 0 && end >= start => (start, end),
        _ => DEFAULT_PORT_RANGE,
    }
}

/// 区间内挑一个可绑定的本机端口。
#[must_use]
pub fn pick_free_port(start: u16, end: u16) -> Option<u16> {
    if start == 0 || end < start {
        return None;
    }
    (start..=end).find(|port| std::net::TcpListener::bind(("127.0.0.1", *port)).is_ok())
}

/// 日志脱敏：把已知敏感值替换为 `******`。
#[must_use]
pub fn mask_line(line: &str, secrets: &[String]) -> String {
    let mut masked = line.to_string();
    for secret in secrets {
        if secret.is_empty() {
            continue;
        }
        masked = masked.replace(secret.as_str(), "******");
    }
    masked
}

/// 启动参数。
#[derive(Debug, Clone)]
pub struct RuntimeSpec {
    /// 业务主键（mcp_service.id），用于进程注册表。
    pub service_id: i64,
    /// 可执行文件（必须命中白名单）。
    pub command: String,
    /// 命令行参数（已拆分，不经过 shell）。
    pub args: Vec<String>,
    /// 工作目录（必须是缓存根下的版本目录）。
    pub cwd: PathBuf,
    /// 环境变量（会再过滤一次空值 / 非法名）。
    pub env: Vec<(String, String)>,
    /// 需要在日志里脱敏的值。
    pub secret_values: Vec<String>,
}

/// 启动结果。
#[derive(Debug, Clone, Copy)]
pub struct StartedProcess {
    /// 进程 PID。
    pub pid: u32,
}

struct ManagedProcess {
    child: Child,
    pid: u32,
    logs: Arc<Mutex<VecDeque<String>>>,
}

static PROCESSES: LazyLock<Mutex<HashMap<i64, ManagedProcess>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// 拉起本机 MCP 进程（stdout / stderr 写入内存日志缓冲）。
pub async fn start(spec: RuntimeSpec) -> Result<StartedProcess, McpError> {
    if !is_command_allowed(&spec.command) {
        return Err(McpError::Fatal(format!(
            "启动命令不在白名单：{}（可用 MCP_COMMAND_ALLOWLIST 调整）",
            spec.command
        )));
    }
    if !spec.cwd.is_dir() {
        return Err(McpError::Invalid(format!(
            "工作目录不存在：{}（请先归档并物化版本）",
            spec.cwd.display()
        )));
    }
    if is_running(spec.service_id).await {
        return Err(McpError::Fatal("服务已在运行".to_string()));
    }

    let mut command = Command::new(&spec.command);
    command
        .args(&spec.args)
        .current_dir(&spec.cwd)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(false);
    for (key, value) in filtered_env(&spec.env) {
        command.env(key, value);
    }

    let mut child = command
        .spawn()
        .map_err(|error| McpError::Transient(format!("拉起 MCP 进程失败: {error}")))?;
    let pid = child.id().unwrap_or_default();
    let logs = Arc::new(Mutex::new(VecDeque::with_capacity(MAX_LOG_LINES)));

    if let Some(stdout) = child.stdout.take() {
        spawn_reader(stdout, logs.clone(), spec.secret_values.clone());
    }
    if let Some(stderr) = child.stderr.take() {
        spawn_reader(stderr, logs.clone(), spec.secret_values.clone());
    }

    let mut guard = PROCESSES
        .lock()
        .map_err(|_| McpError::Fatal("进程注册表锁不可用".to_string()))?;
    guard.insert(
        spec.service_id,
        ManagedProcess {
            child,
            pid,
            logs,
        },
    );
    Ok(StartedProcess { pid })
}

/// 停止进程；返回是否确实有进程被停止。
pub async fn stop(service_id: i64) -> Result<bool, McpError> {
    let process = PROCESSES
        .lock()
        .ok()
        .and_then(|mut guard| guard.remove(&service_id));
    let Some(mut process) = process else {
        return Ok(false);
    };

    let _ = process.child.start_kill();
    let _ = tokio::time::timeout(Duration::from_secs(5), process.child.wait()).await;
    Ok(true)
}

/// 进程是否仍在运行（已退出则顺手清理注册表）。
pub async fn is_running(service_id: i64) -> bool {
    let Ok(mut guard) = PROCESSES.lock() else {
        return false;
    };
    let Some(process) = guard.get_mut(&service_id) else {
        return false;
    };
    let running = matches!(process.child.try_wait(), Ok(None));
    if !running {
        guard.remove(&service_id);
    }
    running
}

/// 当前进程 PID（未运行返回 `None`）。
#[must_use]
pub fn pid_of(service_id: i64) -> Option<u32> {
    PROCESSES
        .lock()
        .ok()
        .and_then(|guard| guard.get(&service_id).map(|process| process.pid))
}

/// 内存日志快照（最多 [`MAX_LOG_LINES`] 行）。
#[must_use]
pub fn logs(service_id: i64) -> Vec<String> {
    PROCESSES
        .lock()
        .ok()
        .and_then(|guard| {
            guard.get(&service_id).map(|process| {
                process
                    .logs
                    .lock()
                    .map(|lines| lines.iter().cloned().collect())
                    .unwrap_or_default()
            })
        })
        .unwrap_or_default()
}

/// 关闭所有托管进程（服务退出时调用）。
pub async fn stop_all() {
    let ids: Vec<i64> = PROCESSES
        .lock()
        .map(|guard| guard.keys().copied().collect())
        .unwrap_or_default();
    for id in ids {
        let _ = stop(id).await;
    }
}

fn spawn_reader<R>(reader: R, logs: Arc<Mutex<VecDeque<String>>>, secrets: Vec<String>)
where
    R: AsyncRead + Unpin + Send + 'static,
{
    tokio::spawn(async move {
        let mut lines = BufReader::new(reader).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            let masked = mask_line(&line, &secrets);
            if let Ok(mut guard) = logs.lock() {
                if guard.len() >= MAX_LOG_LINES {
                    guard.pop_front();
                }
                guard.push_back(masked);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_paths_reject_traversal_and_absolute() {
        assert!(safe_relative_path("main.py").is_ok());
        assert!(safe_relative_path("src/main.py").is_ok());
        assert!(safe_relative_path("../etc/passwd").is_err());
        assert!(safe_relative_path("a/../../b").is_err());
        assert!(safe_relative_path("").is_err());
        assert!(safe_relative_path("C:\\Windows\\system.ini").is_err());
        assert!(safe_relative_path("./main.py").is_err());
    }

    #[test]
    fn command_split_handles_quotes_and_rejects_unclosed() {
        let (command, args) =
            split_command_line(r#"uvx --from "C:\repo path" tower-mcp"#).expect("必须可解析");
        assert_eq!(command, "uvx");
        assert_eq!(args, vec!["--from", "C:\\repo path", "tower-mcp"]);

        assert!(split_command_line("python 'unclosed").is_err());
        assert!(split_command_line("   ").is_err());
    }

    #[test]
    fn allowlist_accepts_default_binaries() {
        assert!(is_command_allowed("uvx"));
        assert!(is_command_allowed("python3"));
        assert!(is_command_allowed("C:\\Python311\\python.exe"));
        assert!(is_command_allowed("/usr/bin/node"));
        assert!(!is_command_allowed("bash"));
        assert!(!is_command_allowed(""));
    }

    #[test]
    fn env_filtering_drops_empty_and_invalid() {
        let vars = vec![
            ("TOWER_URL".to_string(), "http://tower".to_string()),
            ("EMPTY".to_string(), "   ".to_string()),
            ("1BAD".to_string(), "x".to_string()),
            ("BAD-NAME".to_string(), "x".to_string()),
            ("_OK".to_string(), "v".to_string()),
        ];
        let filtered = filtered_env(&vars);
        assert_eq!(
            filtered,
            vec![
                ("TOWER_URL".to_string(), "http://tower".to_string()),
                ("_OK".to_string(), "v".to_string()),
            ]
        );
    }

    #[test]
    fn masking_replaces_every_secret() {
        let secrets = vec!["s3cr3t".to_string(), "token-1".to_string()];
        assert_eq!(
            mask_line("connect token-1 with s3cr3t", &secrets),
            "connect ****** with ******"
        );
        assert_eq!(mask_line("no secrets", &[]), "no secrets");
    }

    #[test]
    fn version_dir_rejects_bad_names_and_versions() {
        assert!(version_dir("../etc", 1).is_err());
        assert!(version_dir("tower-mcp", 0).is_err());
        assert!(version_dir("tower-mcp", 2).is_ok());
    }

    #[test]
    fn version_dir_name_parses_only_positive_versions() {
        assert_eq!(parse_version_dir_name("v1"), Some(1));
        assert_eq!(parse_version_dir_name("v12"), Some(12));
        assert_eq!(parse_version_dir_name("v0"), None);
        assert_eq!(parse_version_dir_name("v-1"), None);
        assert_eq!(parse_version_dir_name("1"), None);
        assert_eq!(parse_version_dir_name("tmp"), None);
    }

    #[test]
    fn picked_port_is_within_range_and_bindable() {
        let (start, end) = port_range();
        if let Some(port) = pick_free_port(start, end) {
            assert!(port >= start && port <= end);
            // 端口可再次绑定（挑端口时只探测后立即释放）
            assert!(std::net::TcpListener::bind(("127.0.0.1", port)).is_ok());
        }
    }
}



