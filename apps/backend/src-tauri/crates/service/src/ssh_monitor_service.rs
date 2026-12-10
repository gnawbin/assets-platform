//! SSH 主机监控 Service（内存 / 磁盘 / 系统 / 进程 + 历史趋势）
//!
//! 编排链路：主机行 → 凭证解密 → 复用 [`crate::ssh_service`] 的 `spec_from_row`
//! → [`remote_shell::exec`] 执行一条**固定只读采集脚本** → 分节解析 → 视图 / 落库。
//!
//! 纪律：
//! - 采集命令是**常量**，不拼接任何用户输入（防注入）；
//! - 日志正文、凭证不进 tracing、不出本层；
//! - 采样明细（挂载点 / 进程）以 JSON 文本落 `ops_ssh_monitor_sample`，趋势只读标量列。

use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use remote_shell::SshError;
use serde::{Deserialize, Serialize};
use tracing::{debug, info, warn};

use crate::ssh_service;

/// 采集超时在传输层超时之上追加的冗余（秒）
const COLLECT_TIMEOUT_MARGIN_SECS: u64 = 10;
/// 默认后台采集间隔（秒）
const DEFAULT_COLLECT_INTERVAL_SECS: u64 = 300;
/// 默认样本保留天数
const DEFAULT_RETENTION_DAYS: i64 = 7;
/// 趋势查询默认区间（分钟）
const DEFAULT_HISTORY_MINUTES: i64 = 60;
/// 趋势查询默认上限
const DEFAULT_HISTORY_LIMIT: i64 = 500;
/// 前台轮询落库的最小间隔（秒）：避免 GET 被高频刷新时灌满样本表
const MIN_SAMPLE_INTERVAL_SECS: u64 = 30;
/// Top 进程条数
const TOP_PROCESS_LIMIT: usize = 15;

/// 固定只读采集脚本（严禁拼接用户输入）。
///
/// 每条命令前 `echo` 一个分节标记，Rust 侧按标记切段；某段命令缺失只影响该段。
const COLLECT_COMMAND: &str = "\
echo '@@@SYS@@@'; uname -s 2>/dev/null; uname -r 2>/dev/null; uname -m 2>/dev/null; uname -n 2>/dev/null; \
echo '@@@OS@@@'; (cat /etc/os-release 2>/dev/null || cat /usr/lib/os-release 2>/dev/null); \
echo '@@@UPTIME@@@'; cat /proc/uptime 2>/dev/null; \
echo '@@@LOAD@@@'; cat /proc/loadavg 2>/dev/null; \
echo '@@@MEM@@@'; (cat /proc/meminfo 2>/dev/null || free -k 2>/dev/null); \
echo '@@@DISK@@@'; df -kP 2>/dev/null; \
echo '@@@PROC@@@'; ps -eo pid,ppid,user:16,pcpu,pmem,rss,stat,comm --sort=-pcpu 2>/dev/null | head -n 31; \
echo '@@@NETADDR@@@'; (ip -o addr 2>/dev/null || ifconfig 2>/dev/null); \
echo '@@@NETDEV@@@'; cat /proc/net/dev 2>/dev/null; \
echo '@@@NETCONN@@@'; (ss -tunap 2>/dev/null || netstat -tunap 2>/dev/null) | head -n 41; \
echo '@@@NETSNMP@@@'; cat /proc/net/snmp 2>/dev/null; \
echo '@@@END@@@'";

/// 运行时配置（首次读取后缓存；改环境变量需重启）
struct MonitorConfig {
    /// 后台采集间隔（秒，0 = 关闭后台采集，仅前台轮询落库）
    interval_secs: u64,
    /// 样本保留天数
    retention_days: i64,
}

fn config() -> &'static MonitorConfig {
    static CONFIG: OnceLock<MonitorConfig> = OnceLock::new();
    CONFIG.get_or_init(|| MonitorConfig {
        interval_secs: std::env::var("SSH_MONITOR_COLLECT_INTERVAL_SECS")
            .ok()
            .and_then(|value| value.trim().parse::<u64>().ok())
            .unwrap_or(DEFAULT_COLLECT_INTERVAL_SECS),
        retention_days: std::env::var("SSH_MONITOR_RETENTION_DAYS")
            .ok()
            .and_then(|value| value.trim().parse::<i64>().ok())
            .filter(|value| *value > 0)
            .unwrap_or(DEFAULT_RETENTION_DAYS),
    })
}

/// 监控采集错误（供 HTTP 层映射状态码）
#[derive(Debug, Clone)]
pub enum SshMonitorError {
    /// 主机不存在 / 已删除
    NotFound(String),
    /// 参数 / 配置 / 连接 / 认证类错误
    BadRequest(String),
    /// 采集超时
    Timeout(String),
    /// 上游协议错误
    Upstream(String),
    /// 服务端内部错误（数据库等）
    Internal(String),
}

impl std::fmt::Display for SshMonitorError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotFound(message)
            | Self::BadRequest(message)
            | Self::Timeout(message)
            | Self::Upstream(message)
            | Self::Internal(message) => f.write_str(message),
        }
    }
}

impl SshMonitorError {
    /// 转成通用字符串
    #[must_use]
    pub fn into_message(self) -> String {
        self.to_string()
    }

    /// 建议的 HTTP 状态码
    #[must_use]
    pub fn http_status(&self) -> u16 {
        match self {
            Self::NotFound(_) => 404,
            Self::BadRequest(_) => 400,
            Self::Timeout(_) => 504,
            Self::Upstream(_) => 502,
            Self::Internal(_) => 500,
        }
    }
}

/// 传输层错误 → 监控错误
fn map_ssh_error(err: SshError) -> SshMonitorError {
    match err {
        SshError::Disabled => SshMonitorError::BadRequest(
            "SSH 传输未编译启用（需 remote-shell ssh feature）".to_string(),
        ),
        SshError::InvalidSpec(message)
        | SshError::Connect(message)
        | SshError::Handshake(message)
        | SshError::HostKeyMismatch(message)
        | SshError::AuthFailed(message)
        | SshError::Rejected(message)
        | SshError::Credential(message) => SshMonitorError::BadRequest(message),
        SshError::Closed(message) | SshError::Other(message) => SshMonitorError::Upstream(message),
        // SFTP 通道错误不该出现在监控链路上；到来时按上游故障处理，避免漏映射
        SshError::Sftp(failure) => SshMonitorError::Upstream(failure.to_string()),
    }
}

/// 系统信息
#[derive(Debug, Clone, Default, Serialize, Deserialize, utoipa::ToSchema)]
pub struct SshSystemInfo {
    /// 主机名
    pub hostname: Option<String>,
    /// 发行版名称
    pub os_name: Option<String>,
    /// 发行版版本
    pub os_version: Option<String>,
    /// 发行版完整名称（PRETTY_NAME）
    pub pretty_name: Option<String>,
    /// 内核版本
    pub kernel: Option<String>,
    /// CPU 架构
    pub arch: Option<String>,
    /// 运行时长（秒）
    pub uptime_secs: Option<i64>,
    /// 1 分钟负载
    pub load1: Option<f64>,
    /// 5 分钟负载
    pub load5: Option<f64>,
    /// 15 分钟负载
    pub load15: Option<f64>,
}

/// 内存 / Swap 信息（字节）
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct SshMemoryInfo {
    /// 总内存（字节）
    pub total_bytes: i64,
    /// 已用内存（字节，= total - available）
    pub used_bytes: i64,
    /// 空闲内存（字节）
    pub free_bytes: i64,
    /// 可用内存（字节）
    pub available_bytes: i64,
    /// buffers（字节）
    pub buffers_bytes: i64,
    /// cached（字节）
    pub cached_bytes: i64,
    /// 使用率（%）
    pub used_percent: f64,
    /// Swap 总量（字节）
    pub swap_total_bytes: i64,
    /// Swap 已用（字节）
    pub swap_used_bytes: i64,
}

/// 单个磁盘挂载点
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct SshDiskMount {
    /// 文件系统（设备 / 伪文件系统名）
    pub filesystem: String,
    /// 挂载点
    pub mount: String,
    /// 总量（字节）
    pub total_bytes: i64,
    /// 已用（字节）
    pub used_bytes: i64,
    /// 可用（字节）
    pub available_bytes: i64,
    /// 使用率（%）
    pub used_percent: f64,
}

/// 单条进程信息
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct SshProcessRow {
    /// PID
    pub pid: i64,
    /// 父 PID
    pub ppid: Option<i64>,
    /// 运行用户
    pub user: String,
    /// CPU 占用（%）
    pub cpu_percent: f64,
    /// 内存占用（%）
    pub mem_percent: f64,
    /// 常驻内存（字节）
    pub rss_bytes: i64,
    /// 进程状态
    pub stat: Option<String>,
    /// 进程命令
    pub command: String,
}

/// 网卡地址信息
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct SshNetInterface {
    /// 网卡名
    pub name: String,
    /// 是否 UP
    pub up: bool,
    /// IP 地址（多个以空格分隔）
    pub ip: String,
    /// MAC 地址
    pub mac: Option<String>,
    /// MTU
    pub mtu: Option<u32>,
}

/// 网卡流量（累计字节 / 包）
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct SshNetTraffic {
    /// 网卡名
    pub name: String,
    /// 累计接收字节
    pub rx_bytes: u64,
    /// 累计发送字节
    pub tx_bytes: u64,
    /// 累计接收包
    pub rx_pkts: u64,
    /// 累计发送包
    pub tx_pkts: u64,
    /// 接收错误
    pub rx_errs: u64,
    /// 发送错误
    pub tx_errs: u64,
}

/// 单条连接 / 监听
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct SshNetConn {
    /// tcp / udp
    pub proto: String,
    /// 本地地址:端口
    pub local: String,
    /// 远端地址:端口（LISTEN 时为空）
    pub remote: Option<String>,
    /// 状态（LISTEN / ESTAB / TIME-WAIT ...）
    pub state: String,
    /// 关联进程 pid（需权限，可能为空）
    pub pid: Option<u32>,
    /// 关联进程名
    pub process: Option<String>,
}

/// 网络汇总
#[derive(Debug, Clone, Default, Serialize, Deserialize, utoipa::ToSchema)]
pub struct SshNetInfo {
    /// 网卡地址
    pub interfaces: Vec<SshNetInterface>,
    /// 网卡流量
    pub traffic: Vec<SshNetTraffic>,
    /// Top 连接 / 监听
    pub conns: Vec<SshNetConn>,
    /// 监听端口数
    pub listen_count: u32,
    /// TCP 重传数（/proc/net/snmp）
    pub tcp_retrans: Option<u64>,
}

/// 一次实时采集的完整视图
#[derive(Debug, Clone, Default, Serialize, Deserialize, utoipa::ToSchema)]
pub struct SshMonitorOverview {
    /// 主机 id
    pub target_id: String,
    /// 采集时间（epoch 毫秒）
    pub collected_at_ms: i64,
    /// 采集耗时（毫秒）
    pub latency_ms: u64,
    /// 系统信息
    pub system: SshSystemInfo,
    /// 内存信息
    pub memory: SshMemoryInfo,
    /// 磁盘挂载点
    pub disks: Vec<SshDiskMount>,
    /// Top 进程
    pub processes: Vec<SshProcessRow>,
    /// 进程总数（取自 /proc/loadavg 的 total；不可用时为空）
    pub process_count: Option<i64>,
    /// 网络信息
    pub network: SshNetInfo,
    /// 采集过程中的降级提示（某段命令缺失等）
    pub warnings: Vec<String>,
}

/// 趋势采样点（只读标量列）
#[derive(Debug, Clone, Default, Serialize, Deserialize, utoipa::ToSchema)]
pub struct SshMonitorSamplePoint {
    /// 采样时间（epoch 毫秒）
    pub collected_at_ms: i64,
    /// 是否采集成功
    pub ok: bool,
    /// 内存使用率（%）
    pub mem_used_percent: Option<f64>,
    /// 内存已用（字节）
    pub mem_used_bytes: Option<i64>,
    /// 磁盘使用率（%）
    pub disk_used_percent: Option<f64>,
    /// 磁盘已用（字节）
    pub disk_used_bytes: Option<i64>,
    /// 1 分钟负载
    pub load1: Option<f64>,
    /// 网卡累计接收字节（所有网卡求和）
    pub net_rx_bytes: Option<i64>,
    /// 网卡累计发送字节（所有网卡求和）
    pub net_tx_bytes: Option<i64>,
}

/// 按 `@@@NAME@@@` 标记把输出切成段（标记行本身不入段内容）
fn split_sections(text: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let mut current: Option<String> = None;
    let mut buffer = String::new();
    for line in text.lines() {
        if let Some(name) = line
            .strip_prefix("@@@")
            .and_then(|rest| rest.strip_suffix("@@@"))
        {
            if let Some(key) = current.take() {
                map.insert(key, std::mem::take(&mut buffer));
            }
            buffer.clear();
            current = Some(name.to_string());
        } else if current.is_some() {
            buffer.push_str(line);
            buffer.push('\n');
        }
    }
    if let Some(key) = current.take() {
        map.insert(key, buffer);
    }
    map
}

/// 解析 `/etc/os-release`：返回（NAME, VERSION, PRETTY_NAME）
fn parse_os_release(text: &str) -> (Option<String>, Option<String>, Option<String>) {
    let mut name = None;
    let mut version = None;
    let mut version_id = None;
    let mut pretty = None;
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim().trim_matches('"').to_string();
        if value.is_empty() {
            continue;
        }
        match key.trim() {
            "NAME" => name = Some(value),
            "VERSION" => version = Some(value),
            "VERSION_ID" => version_id = Some(value),
            "PRETTY_NAME" => pretty = Some(value),
            _ => {}
        }
    }
    (name, version.or(version_id), pretty)
}

/// 解析 `uname` 四行：返回（kernel = -r, arch = -m, hostname = -n）
fn parse_uname(text: &str) -> (Option<String>, Option<String>, Option<String>) {
    let lines: Vec<String> = text
        .lines()
        .map(|line| line.trim().to_string())
        .filter(|line| !line.is_empty())
        .collect();
    let get = |index: usize| lines.get(index).cloned();
    (get(1), get(2), get(3))
}

/// 解析 `/proc/uptime` 首字段（秒）
fn parse_uptime(text: &str) -> Option<i64> {
    text.split_whitespace()
        .next()
        .and_then(|value| value.parse::<f64>().ok())
        .map(|value| value as i64)
}

/// 解析 `/proc/loadavg`：返回（1m, 5m, 15m, 进程总数）
fn parse_loadavg(text: &str) -> (Option<f64>, Option<f64>, Option<f64>, Option<i64>) {
    let fields: Vec<&str> = text.split_whitespace().collect();
    let load1 = fields.first().and_then(|value| value.parse::<f64>().ok());
    let load5 = fields.get(1).and_then(|value| value.parse::<f64>().ok());
    let load15 = fields.get(2).and_then(|value| value.parse::<f64>().ok());
    let total = fields
        .get(3)
        .and_then(|value| value.split_once('/'))
        .and_then(|(_, total)| total.trim().parse::<i64>().ok());
    (load1, load5, load15, total)
}

/// 解析内存段：优先 `/proc/meminfo`，缺失时回退 `free -k`
fn parse_meminfo(text: &str) -> Option<SshMemoryInfo> {
    if text.contains("MemTotal:") {
        parse_proc_meminfo(text)
    } else if text.contains("Mem:") {
        parse_free_output(text)
    } else {
        None
    }
}

/// `/proc/meminfo`（字段单位 kB）
fn parse_proc_meminfo(text: &str) -> Option<SshMemoryInfo> {
    let mut values: HashMap<&str, i64> = HashMap::new();
    for line in text.lines() {
        let Some((key, rest)) = line.split_once(':') else {
            continue;
        };
        let kb = rest
            .split_whitespace()
            .next()
            .and_then(|value| value.parse::<i64>().ok())
            .unwrap_or(0);
        values.insert(key.trim(), kb);
    }
    let total = *values.get("MemTotal")?;
    if total <= 0 {
        return None;
    }
    let free = values.get("MemFree").copied().unwrap_or(0);
    let buffers = values.get("Buffers").copied().unwrap_or(0);
    let cached = values.get("Cached").copied().unwrap_or(0);
    let available = values
        .get("MemAvailable")
        .copied()
        .unwrap_or(free + buffers + cached);
    let swap_total = values.get("SwapTotal").copied().unwrap_or(0);
    let swap_free = values.get("SwapFree").copied().unwrap_or(0);
    Some(build_memory(
        total,
        free,
        available,
        buffers,
        cached,
        swap_total,
        swap_free,
    ))
}

/// `free -k` 兜底（列：total used free shared buff/cache available，单位 kB）
fn parse_free_output(text: &str) -> Option<SshMemoryInfo> {
    let mut total: i64 = 0;
    let mut used: i64 = 0;
    let mut free: i64 = 0;
    let mut available: i64 = 0;
    let mut buff_cache: i64 = 0;
    let mut swap_total: i64 = 0;
    let mut swap_used: i64 = 0;
    let mut found = false;
    for line in text.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.first().is_some_and(|value| *value == "Mem:") && fields.len() >= 6 {
            total = fields[1].parse().unwrap_or(0);
            used = fields[2].parse().unwrap_or(0);
            free = fields[3].parse().unwrap_or(0);
            buff_cache = fields[5].parse().unwrap_or(0);
            available = fields
                .get(6)
                .and_then(|value| value.parse().ok())
                .unwrap_or(total.saturating_sub(used));
            found = true;
        } else if fields.first().is_some_and(|value| *value == "Swap:") && fields.len() >= 3 {
            swap_total = fields[1].parse().unwrap_or(0);
            swap_used = fields[2].parse().unwrap_or(0);
        }
    }
    if !found {
        return None;
    }
    let kb = |value: i64| value.saturating_mul(1024);
    let total_bytes = kb(total);
    let used_bytes = kb(used);
    let used_percent = if total_bytes > 0 {
        used_bytes as f64 / total_bytes as f64 * 100.0
    } else {
        0.0
    };
    Some(SshMemoryInfo {
        total_bytes,
        used_bytes,
        free_bytes: kb(free),
        available_bytes: kb(available),
        buffers_bytes: 0,
        cached_bytes: kb(buff_cache),
        used_percent,
        swap_total_bytes: kb(swap_total),
        swap_used_bytes: kb(swap_used),
    })
}

/// 由 kB 值构造内存视图（换算成字节）
fn build_memory(
    total_kb: i64,
    free_kb: i64,
    available_kb: i64,
    buffers_kb: i64,
    cached_kb: i64,
    swap_total_kb: i64,
    swap_free_kb: i64,
) -> SshMemoryInfo {
    let kb = |value: i64| value.saturating_mul(1024);
    let total_bytes = kb(total_kb);
    let available_bytes = kb(available_kb);
    let used_bytes = total_bytes.saturating_sub(available_bytes).max(0);
    let used_percent = if total_bytes > 0 {
        used_bytes as f64 / total_bytes as f64 * 100.0
    } else {
        0.0
    };
    SshMemoryInfo {
        total_bytes,
        used_bytes,
        free_bytes: kb(free_kb),
        available_bytes,
        buffers_bytes: kb(buffers_kb),
        cached_bytes: kb(cached_kb),
        used_percent,
        swap_total_bytes: kb(swap_total_kb),
        swap_used_bytes: kb(swap_total_kb.saturating_sub(swap_free_kb)).max(0),
    }
}

/// 解析 `df -kP`（1K-blocks），过滤 tmpfs / overlay 等伪文件系统，按使用率降序
fn parse_df(text: &str) -> Vec<SshDiskMount> {
    const PSEUDO: &[&str] = &[
        "tmpfs",
        "devtmpfs",
        "udev",
        "devfs",
        "overlay",
        "squashfs",
        "proc",
        "sysfs",
        "cgroup",
        "cgroup2",
        "devpts",
        "mqueue",
        "hugetlbfs",
        "debugfs",
        "tracefs",
        "securityfs",
        "pstore",
        "bpf",
        "configfs",
        "fusectl",
        "nsfs",
        "none",
        "shm",
        "ramfs",
        "autofs",
    ];
    let mut out = Vec::new();
    for line in text.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() < 6 || fields[0].eq_ignore_ascii_case("filesystem") {
            continue;
        }
        let fs = fields[0];
        let lower = fs.to_ascii_lowercase();
        if PSEUDO.contains(&lower.as_str()) || lower.starts_with("/dev/loop") {
            continue;
        }
        let (Some(total_kb), Some(used_kb), Some(avail_kb)) = (
            fields[1].parse::<i64>().ok(),
            fields[2].parse::<i64>().ok(),
            fields[3].parse::<i64>().ok(),
        ) else {
            continue;
        };
        let capacity = fields[4].trim_end_matches('%').parse::<f64>().ok();
        let mount = fields[5..].join(" ");
        let kb = |value: i64| value.saturating_mul(1024);
        let used_percent = capacity.unwrap_or_else(|| {
            if total_kb > 0 {
                used_kb as f64 / total_kb as f64 * 100.0
            } else {
                0.0
            }
        });
        out.push(SshDiskMount {
            filesystem: fs.to_string(),
            mount,
            total_bytes: kb(total_kb),
            used_bytes: kb(used_kb),
            available_bytes: kb(avail_kb),
            used_percent,
        });
    }
    out.sort_by(|a, b| {
        b.used_percent
            .partial_cmp(&a.used_percent)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    out
}

/// 解析 `ps -eo pid,ppid,user:16,pcpu,pmem,rss,stat,comm`（rss 单位 KB）
fn parse_ps(text: &str, limit: usize) -> Vec<SshProcessRow> {
    let mut out = Vec::new();
    for line in text.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() < 8 {
            continue;
        }
        let Ok(pid) = fields[0].parse::<i64>() else {
            // 表头行（PID ...）会走到这里被跳过
            continue;
        };
        let ppid = fields[1].parse::<i64>().ok();
        let user = fields[2].to_string();
        let cpu_percent = fields[3].parse::<f64>().unwrap_or(0.0);
        let mem_percent = fields[4].parse::<f64>().unwrap_or(0.0);
        let rss_kb = fields[5].parse::<i64>().unwrap_or(0);
        let stat = Some(fields[6].to_string()).filter(|value| !value.is_empty());
        let command = fields[7..].join(" ");
        out.push(SshProcessRow {
            pid,
            ppid,
            user,
            cpu_percent,
            mem_percent,
            rss_bytes: rss_kb.saturating_mul(1024),
            stat,
            command,
        });
        if out.len() >= limit {
            break;
        }
    }
    out
}

/// 解析 `/proc/net/dev`（网卡流量，累计字节/包）
fn parse_net_dev(text: &str) -> Vec<SshNetTraffic> {
    let mut out = Vec::new();
    for line in text.lines() {
        if line.contains('|') {
            continue;
        }
        let Some((name, rest)) = line.split_once(':') else {
            continue;
        };
        let name = name.trim();
        if name.is_empty() {
            continue;
        }
        let fields: Vec<&str> = rest.split_whitespace().collect();
        if fields.len() < 16 {
            continue;
        }
        let pick = |index: usize| {
            fields
                .get(index)
                .and_then(|value| value.parse::<u64>().ok())
                .unwrap_or(0)
        };
        out.push(SshNetTraffic {
            name: name.to_string(),
            rx_bytes: pick(0),
            rx_pkts: pick(1),
            rx_errs: pick(2),
            tx_bytes: pick(8),
            tx_pkts: pick(9),
            tx_errs: pick(10),
        });
    }
    out
}

/// 解析 `/proc/net/snmp` 的 TCP `RetransSegs`
fn parse_net_snmp(text: &str) -> Option<u64> {
    let mut index: Option<usize> = None;
    for line in text.lines() {
        let Some(rest) = line.strip_prefix("Tcp:") else {
            continue;
        };
        let cols: Vec<&str> = rest.split_whitespace().collect();
        match index {
            None => {
                index = cols.iter().position(|col| *col == "RetransSegs");
            }
            Some(idx) => {
                if let Some(value) = cols.get(idx).and_then(|v| v.parse::<u64>().ok()) {
                    return Some(value);
                }
            }
        }
    }
    None
}

/// 从 `users:(("name",pid=123,fd=4))` 提取 (pid, name)
fn parse_ss_process(tokens: &[&str]) -> (Option<u32>, Option<String>) {
    let joined = tokens.join(" ");
    let pid = joined
        .split("pid=")
        .nth(1)
        .and_then(|rest| {
            rest.chars()
                .take_while(char::is_ascii_digit)
                .collect::<String>()
                .parse::<u32>()
                .ok()
        });
    let name = joined
        .split("((\"")
        .nth(1)
        .and_then(|rest| rest.split('"').next())
        .map(ToString::to_string);
    (pid, name)
}

/// 解析 `ss -tunap` / `netstat -tunap` 的连接与监听
fn parse_net_conn(text: &str) -> Vec<SshNetConn> {
    let mut out = Vec::new();
    let is_ss = text.lines().any(|line| line.contains("Netid"));
    for line in text.lines() {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.is_empty() {
            continue;
        }
        let head = cols[0];
        if head.eq_ignore_ascii_case("netid")
            || head.eq_ignore_ascii_case("proto")
            || head.eq_ignore_ascii_case("active")
        {
            continue;
        }
        let proto0 = head.to_ascii_lowercase();
        if !(proto0.starts_with("tcp") || proto0.starts_with("udp")) {
            continue;
        }
        let proto = if proto0.starts_with("udp") {
            "udp".to_string()
        } else {
            "tcp".to_string()
        };
        let conn = if is_ss {
            if cols.len() < 6 {
                continue;
            }
            let state = cols[1].to_string();
            let local = cols[4].to_string();
            let peer = cols[5];
            let remote = if peer.contains(":*") || peer == "*:*" {
                None
            } else {
                Some(peer.to_string())
            };
            let (pid, process) = parse_ss_process(&cols[6..]);
            SshNetConn {
                proto,
                local,
                remote,
                state,
                pid,
                process,
            }
        } else {
            if cols.len() < 6 {
                continue;
            }
            let local = cols[3].to_string();
            let foreign = cols[4];
            let remote = if foreign.contains(":*") || foreign == "*:*" {
                None
            } else {
                Some(foreign.to_string())
            };
            let state = cols[5].to_string();
            let (pid, process) = cols
                .get(6)
                .and_then(|item| item.split_once('/'))
                .map_or((None, None), |(pid, name)| {
                    (pid.parse::<u32>().ok(), Some(name.to_string()))
                });
            SshNetConn {
                proto,
                local,
                remote,
                state,
                pid,
                process,
            }
        };
        out.push(conn);
        if out.len() >= 40 {
            break;
        }
    }
    out
}

/// 解析 `ip -o addr`（best effort；失败返回空，靠 `/proc/net/dev` 兜底网卡名）
fn parse_net_addrs(text: &str) -> Vec<SshNetInterface> {
    use std::collections::BTreeMap;
    let mut map: BTreeMap<String, SshNetInterface> = BTreeMap::new();
    for line in text.lines() {
        let line = line.trim();
        let Some((_, after)) = line.split_once(':') else {
            continue;
        };
        let raw_name = after.split_whitespace().next().unwrap_or("");
        let name = raw_name.trim_end_matches(':').to_string();
        if name.is_empty() {
            continue;
        }
        let tokens: Vec<&str> = after.split_whitespace().skip(1).collect();
        let entry = map.entry(name.clone()).or_insert_with(|| SshNetInterface {
            name: name.clone(),
            up: false,
            ip: String::new(),
            mac: None,
            mtu: None,
        });
        if let Some(flags) = line
            .split('<')
            .nth(1)
            .and_then(|rest| rest.split('>').next())
            && flags.split(',').any(|flag| flag == "UP")
        {
            entry.up = true;
        }
        if let Some(pos) = tokens.iter().position(|token| *token == "mtu") {
            entry.mtu = tokens.get(pos + 1).and_then(|v| v.parse::<u32>().ok());
        }
        if let Some(pos) = tokens.iter().position(|token| *token == "link/ether") {
            entry.mac = tokens.get(pos + 1).map(|v| (*v).to_string());
        }
        if let Some(pos) = tokens
            .iter()
            .position(|token| *token == "inet" || *token == "inet6")
            && let Some(addr) = tokens.get(pos + 1)
        {
            let addr = addr.split('/').next().unwrap_or(addr);
            if !entry.ip.is_empty() {
                entry.ip.push(' ');
            }
            entry.ip.push_str(addr);
        }
    }
    map.into_values().collect()
}

/// 由分节结果构建网络视图
fn build_network(sections: &HashMap<String, String>) -> SshNetInfo {
    let traffic = sections
        .get("NETDEV")
        .map(|section| parse_net_dev(section))
        .unwrap_or_default();
    let conns = sections
        .get("NETCONN")
        .map(|section| parse_net_conn(section))
        .unwrap_or_default();
    let mut interfaces = sections
        .get("NETADDR")
        .map(|section| parse_net_addrs(section))
        .unwrap_or_default();
    for item in &traffic {
        if !interfaces.iter().any(|iface| iface.name == item.name) {
            interfaces.push(SshNetInterface {
                name: item.name.clone(),
                up: true,
                ip: String::new(),
                mac: None,
                mtu: None,
            });
        }
    }
    let listen_count = u32::try_from(
        conns
            .iter()
            .filter(|conn| conn.state.eq_ignore_ascii_case("LISTEN"))
            .count(),
    )
    .unwrap_or(0);
    let tcp_retrans = sections
        .get("NETSNMP")
        .and_then(|section| parse_net_snmp(section));
    SshNetInfo {
        interfaces,
        traffic,
        conns,
        listen_count,
        tcp_retrans,
    }
}

/// 当前时间（epoch 毫秒）
fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX))
}

/// 由分节结果装配实时视图（各段独立解析，缺失仅告警）
fn assemble_overview(
    target_id: i64,
    sections: &HashMap<String, String>,
    latency_ms: u64,
    truncated: bool,
) -> SshMonitorOverview {
    let mut warnings = Vec::new();
    if truncated {
        warnings.push("采集输出超过上限，已截断".to_string());
    }

    let mut system = SshSystemInfo::default();
    if let Some(section) = sections.get("SYS") {
        let (kernel, arch, hostname) = parse_uname(section);
        system.kernel = kernel;
        system.arch = arch;
        system.hostname = hostname;
    } else {
        warnings.push("系统信息（uname）不可用".to_string());
    }
    if let Some(section) = sections.get("OS") {
        let (name, version, pretty) = parse_os_release(section);
        system.os_name = name;
        system.os_version = version;
        system.pretty_name = pretty;
    }
    if let Some(section) = sections.get("UPTIME") {
        system.uptime_secs = parse_uptime(section);
    }
    let mut process_count = None;
    if let Some(section) = sections.get("LOAD") {
        let (load1, load5, load15, total) = parse_loadavg(section);
        system.load1 = load1;
        system.load5 = load5;
        system.load15 = load15;
        process_count = total;
    }

    let memory = sections
        .get("MEM")
        .and_then(|section| parse_meminfo(section))
        .unwrap_or_default();
    if memory.total_bytes == 0 {
        warnings.push("内存信息不可用".to_string());
    }

    let disks = sections
        .get("DISK")
        .map(|section| parse_df(section))
        .unwrap_or_default();
    if disks.is_empty() {
        warnings.push("磁盘信息不可用".to_string());
    }

    let processes = sections
        .get("PROC")
        .map(|section| parse_ps(section, TOP_PROCESS_LIMIT))
        .unwrap_or_default();

    let network = build_network(sections);

    SshMonitorOverview {
        target_id: target_id.to_string(),
        collected_at_ms: now_millis(),
        latency_ms,
        system,
        memory,
        disks,
        processes,
        process_count,
        network,
        warnings,
    }
}

/// 采集指定主机的一次实时监控快照（不落库）
///
/// # Errors
///
/// 主机不存在 / 已停用 / 未记录指纹、凭证不可用、连接或认证失败、采集超时。
pub async fn collect_overview(target_id: i64) -> Result<SshMonitorOverview, SshMonitorError> {
    let row = ssh_service::load_target_row(target_id)
        .await
        .map_err(|message| {
            if message.contains("不存在") {
                SshMonitorError::NotFound(message)
            } else {
                SshMonitorError::Internal(message)
            }
        })?;
    if row.enabled == 0 {
        return Err(SshMonitorError::BadRequest(format!(
            "主机「{}」已停用",
            row.target_name
        )));
    }
    let strict = row.strict_host_key_check != 0;
    let has_fingerprint = row
        .host_key_fingerprint
        .as_deref()
        .map(str::trim)
        .is_some_and(|value| !value.is_empty());
    if strict && !has_fingerprint {
        return Err(SshMonitorError::BadRequest(format!(
            "主机「{}」未记录主机指纹，请先扫描指纹并确认后再监控",
            row.target_name
        )));
    }
    let auth = ssh_service::auth_from_row(&row).map_err(SshMonitorError::BadRequest)?;
    let spec = ssh_service::spec_from_row(&row, auth, strict && has_fingerprint)
        .map_err(SshMonitorError::BadRequest)?;

    let timeout = spec.timeout() + Duration::from_secs(COLLECT_TIMEOUT_MARGIN_SECS);
    let started = Instant::now();
    let executed = tokio::time::timeout(timeout, remote_shell::exec(&spec, COLLECT_COMMAND)).await;
    let output = match executed {
        Err(_) => {
            return Err(SshMonitorError::Timeout(format!(
                "采集超时（{} 秒）",
                timeout.as_secs()
            )));
        }
        Ok(Err(err)) => return Err(map_ssh_error(err)),
        Ok(Ok(output)) => output,
    };
    let latency_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    let text = String::from_utf8_lossy(&output.stdout);
    let sections = split_sections(&text);
    debug!(
        target_id,
        sections = sections.len(),
        truncated = output.truncated,
        "ssh monitor collected"
    );
    Ok(assemble_overview(
        target_id,
        &sections,
        latency_ms,
        output.truncated,
    ))
}

/// 进程内「每目标上次落库时间」，用于前台轮询落库节流
fn last_sample_map() -> &'static std::sync::Mutex<HashMap<i64, Instant>> {
    static MAP: OnceLock<std::sync::Mutex<HashMap<i64, Instant>>> = OnceLock::new();
    MAP.get_or_init(|| std::sync::Mutex::new(HashMap::new()))
}

/// 距上次落库是否已超过最小间隔
fn should_sample_now(target_id: i64) -> bool {
    let map = last_sample_map()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    match map.get(&target_id) {
        Some(instant) => instant.elapsed() >= Duration::from_secs(MIN_SAMPLE_INTERVAL_SECS),
        None => true,
    }
}

/// 记录一次落库时间
fn mark_sampled(target_id: i64) {
    let mut map = last_sample_map()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    map.insert(target_id, Instant::now());
}

/// 把一次快照写入 `ops_ssh_monitor_sample`（标量列 + 明细 JSON 文本）
async fn store_sample(
    target_id: i64,
    overview: &SshMonitorOverview,
) -> Result<(), SshMonitorError> {
    let pool = database::get_write_pool()
        .map_err(|err| SshMonitorError::Internal(format!("数据库连接失败: {err}")))?;
    let prefix = database::schema_prefix();
    let disks_json = serde_json::to_string(&overview.disks).unwrap_or_else(|_| "[]".to_string());
    let procs_json = serde_json::to_string(&overview.processes).unwrap_or_else(|_| "[]".to_string());
    let disk_total: i64 = overview.disks.iter().map(|item| item.total_bytes).sum();
    let disk_used: i64 = overview.disks.iter().map(|item| item.used_bytes).sum();
    let disk_percent = if disk_total > 0 {
        disk_used as f64 / disk_total as f64 * 100.0
    } else {
        0.0
    };
    let net_rx: i64 = overview
        .network
        .traffic
        .iter()
        .map(|item| i64::try_from(item.rx_bytes).unwrap_or(i64::MAX))
        .sum();
    let net_tx: i64 = overview
        .network
        .traffic
        .iter()
        .map(|item| i64::try_from(item.tx_bytes).unwrap_or(i64::MAX))
        .sum();
    let net_conn = i32::try_from(overview.network.conns.len()).unwrap_or(i32::MAX);
    let net_listen = i32::try_from(overview.network.listen_count).unwrap_or(i32::MAX);
    let net_json = serde_json::to_string(&overview.network).unwrap_or_else(|_| "{}".to_string());
    let sql = format!(
        "INSERT INTO {prefix}ops_ssh_monitor_sample \
         (id, target_id, ok, error, hostname, os_name, os_version, kernel, arch, uptime_secs, \
          load1, load5, load15, mem_total_bytes, mem_used_bytes, mem_available_bytes, mem_used_percent, \
          swap_total_bytes, swap_used_bytes, disk_total_bytes, disk_used_bytes, disk_used_percent, \
          disk_mounts, process_count, top_processes, latency_ms, \
          net_rx_bytes, net_tx_bytes, net_conn_count, net_listen_count, net_json) \
         VALUES ($1,$2,1,NULL,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19,$20,$21,$22,$23,$24,$25,$26,$27,$28,$29)"
    );
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(utils::snowflake::next_id() as i64)
        .bind(target_id)
        .bind(&overview.system.hostname)
        .bind(&overview.system.os_name)
        .bind(&overview.system.os_version)
        .bind(&overview.system.kernel)
        .bind(&overview.system.arch)
        .bind(overview.system.uptime_secs)
        .bind(overview.system.load1.map(|value| value as f32))
        .bind(overview.system.load5.map(|value| value as f32))
        .bind(overview.system.load15.map(|value| value as f32))
        .bind(overview.memory.total_bytes)
        .bind(overview.memory.used_bytes)
        .bind(overview.memory.available_bytes)
        .bind(overview.memory.used_percent as f32)
        .bind(overview.memory.swap_total_bytes)
        .bind(overview.memory.swap_used_bytes)
        .bind(disk_total)
        .bind(disk_used)
        .bind(disk_percent as f32)
        .bind(disks_json)
        .bind(overview.process_count.map(|value| value as i32))
        .bind(procs_json)
        .bind(i32::try_from(overview.latency_ms).unwrap_or(i32::MAX))
        .bind(net_rx)
        .bind(net_tx)
        .bind(net_conn)
        .bind(net_listen)
        .bind(net_json)
        .execute(&pool)
        .await
        .map_err(|err| SshMonitorError::Internal(format!("写入监控样本失败: {err}")))?;
    Ok(())
}

/// 采集一次并强制落库（「立即采集」按钮 / 后台 worker 用）
///
/// # Errors
///
/// 同 [`collect_overview`]。
pub async fn collect_and_store(target_id: i64) -> Result<SshMonitorOverview, SshMonitorError> {
    let overview = collect_overview(target_id).await?;
    match store_sample(target_id, &overview).await {
        Ok(()) => mark_sampled(target_id),
        Err(err) => warn!(target_id, error = %err, "写入监控样本失败"),
    }
    Ok(overview)
}

/// 采集一次并按最小间隔节流落库（前台轮询用）
///
/// # Errors
///
/// 同 [`collect_overview`]。
pub async fn collect_throttled(target_id: i64) -> Result<SshMonitorOverview, SshMonitorError> {
    let overview = collect_overview(target_id).await?;
    if should_sample_now(target_id) {
        match store_sample(target_id, &overview).await {
            Ok(()) => mark_sampled(target_id),
            Err(err) => warn!(target_id, error = %err, "写入监控样本失败"),
        }
    }
    Ok(overview)
}

/// 查询某主机的历史采样（趋势用，按时间升序）
///
/// `minutes` 为回看区间（默认 60，夹到 1..=43200），`limit` 为最大点数（默认 500，夹到 1..=5000）。
///
/// # Errors
///
/// 数据库读取失败。
pub async fn history(
    target_id: i64,
    minutes: Option<i64>,
    limit: Option<i64>,
) -> Result<Vec<SshMonitorSamplePoint>, SshMonitorError> {
    let pool = database::get_read_pool()
        .map_err(|err| SshMonitorError::Internal(format!("数据库连接失败: {err}")))?;
    let prefix = database::schema_prefix();
    let minutes = minutes
        .unwrap_or(DEFAULT_HISTORY_MINUTES)
        .clamp(1, 60 * 24 * 30);
    let limit = limit.unwrap_or(DEFAULT_HISTORY_LIMIT).clamp(1, 5000);
    let sql = format!(
        "SELECT collected_at, ok, mem_used_percent, mem_used_bytes, disk_used_percent, \
         disk_used_bytes, load1, net_rx_bytes, net_tx_bytes FROM {prefix}ops_ssh_monitor_sample \
         WHERE target_id = $1 AND collected_at >= NOW() - make_interval(mins => $2) \
         ORDER BY collected_at DESC LIMIT $3"
    );
    type Row = (
        chrono::DateTime<chrono::Utc>,
        i16,
        Option<f32>,
        Option<i64>,
        Option<f32>,
        Option<i64>,
        Option<f32>,
        Option<i64>,
        Option<i64>,
    );
    let rows = sqlx::query_as::<_, Row>(sqlx::AssertSqlSafe(sql))
        .bind(target_id)
        .bind(i32::try_from(minutes).unwrap_or(60))
        .bind(limit)
        .fetch_all(&pool)
        .await
        .map_err(|err| SshMonitorError::Internal(format!("读取监控样本失败: {err}")))?;
    let mut points: Vec<SshMonitorSamplePoint> = rows
        .into_iter()
        .map(
            |(
                at,
                ok,
                mem_percent,
                mem_used,
                disk_percent,
                disk_used,
                load1,
                net_rx,
                net_tx,
            )| SshMonitorSamplePoint {
                collected_at_ms: at.timestamp_millis(),
                ok: ok != 0,
                mem_used_percent: mem_percent.map(f64::from),
                mem_used_bytes: mem_used,
                disk_used_percent: disk_percent.map(f64::from),
                disk_used_bytes: disk_used,
                load1: load1.map(f64::from),
                net_rx_bytes: net_rx,
                net_tx_bytes: net_tx,
            },
        )
        .collect();
    // DESC 取最近 N 条，反转为升序供折线图直接使用
    points.reverse();
    Ok(points)
}

/// 启动后台采集 worker（进程内只启动一次；`SSH_MONITOR_COLLECT_INTERVAL_SECS=0` 时关闭）
///
/// 与 SSH 会话同受「单实例」约束（多实例会重复采集），部署侧按 `SSH终端实施方案.md §10.1` 处理。
pub fn spawn_monitor_worker() {
    static STARTED: AtomicBool = AtomicBool::new(false);
    if !remote_shell::ssh_enabled() {
        return;
    }
    let interval_secs = config().interval_secs;
    if interval_secs == 0 {
        debug!("SSH 监控后台采集已关闭（SSH_MONITOR_COLLECT_INTERVAL_SECS=0）");
        return;
    }
    if STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    tokio::spawn(async move {
        let period = Duration::from_secs(interval_secs.max(30));
        let mut ticker = tokio::time::interval(period);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            ticker.tick().await;
            if let Err(err) = collect_all_tenants_once().await {
                warn!(error = %err, "SSH 监控后台采集失败");
            }
        }
    });
}

/// 遍历所有启用租户，各自采集一次
async fn collect_all_tenants_once() -> Result<(), String> {
    let pool = database::get_write_pool().map_err(|err| format!("数据库连接失败: {err}"))?;
    let schemas: Vec<String> = sqlx::query_scalar(
        "SELECT schema_name FROM public.sys_tenant WHERE enable = true AND schema_name IS NOT NULL",
    )
    .fetch_all(&pool)
    .await
    .map_err(|err| format!("读取租户列表失败: {err}"))?;
    for schema in schemas {
        let label = schema.clone();
        database::with_schema(schema, async move {
            if let Err(err) = collect_tenant_once().await {
                warn!(schema = %label, error = %err, "租户 SSH 监控采集失败");
            }
        })
        .await;
    }
    Ok(())
}

/// 采集当前 schema（租户）下全部启用主机，并清理过期样本
async fn collect_tenant_once() -> Result<(), String> {
    let pool = database::get_write_pool().map_err(|err| format!("数据库连接失败: {err}"))?;
    let prefix = database::schema_prefix();
    let sql = format!("SELECT id FROM {prefix}ops_ssh_target WHERE deleted = 0 AND enabled = 1");
    let ids: Vec<i64> = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .fetch_all(&pool)
        .await
        .map_err(|err| format!("读取 SSH 主机失败: {err}"))?;
    for id in ids {
        if let Err(err) = collect_and_store(id).await {
            debug!(target_id = id, error = %err, "SSH 监控采集跳过");
        }
    }
    if let Err(err) = cleanup_tenant_samples(&pool).await {
        warn!(error = %err, "清理 SSH 监控旧样本失败");
    }
    Ok(())
}

/// 删除超过保留期（`SSH_MONITOR_RETENTION_DAYS`）的样本
async fn cleanup_tenant_samples(pool: &sqlx::PgPool) -> Result<(), String> {
    let prefix = database::schema_prefix();
    let days = i32::try_from(config().retention_days).unwrap_or(7).max(1);
    let sql = format!(
        "DELETE FROM {prefix}ops_ssh_monitor_sample WHERE collected_at < NOW() - make_interval(days => $1)"
    );
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(days)
        .execute(pool)
        .await
        .map_err(|err| format!("清理失败: {err}"))?;
    Ok(())
}

// ======================== 远程 kill 进程（写操作，默认关闭） ========================

/// 默认保护进程黑名单（按 comm 关键词匹配）
const DEFAULT_KILL_DENYLIST: &[&str] = &[
    "systemd",
    "init",
    "sshd",
    "kthreadd",
    "systemd-journald",
    "systemd-logind",
    "dbus-daemon",
];

fn env_flag(name: &str) -> bool {
    std::env::var(name).ok().is_some_and(|value| {
        matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "1" | "true" | "yes" | "on"
        )
    })
}

/// 是否启用远程 kill（全局环境开关，默认关闭）
fn kill_enabled() -> bool {
    env_flag("SSH_PROCESS_KILL_ENABLED")
}

/// 是否允许 `-9` 强杀（默认关闭）
fn kill_allow_kill9() -> bool {
    env_flag("SSH_PROCESS_KILL_ALLOW_KILL9")
}

/// 保护进程黑名单（`SSH_PROCESS_KILL_DENYLIST` 逗号分隔；留空用内置默认）
fn kill_denylist() -> Vec<String> {
    let raw = std::env::var("SSH_PROCESS_KILL_DENYLIST").unwrap_or_default();
    if raw.trim().is_empty() {
        DEFAULT_KILL_DENYLIST
            .iter()
            .map(|item| (*item).to_string())
            .collect()
    } else {
        raw.split(',')
            .map(|item| item.trim().to_string())
            .filter(|item| !item.is_empty())
            .collect()
    }
}

/// 远程 kill 结果
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct SshKillResult {
    /// 目标 pid
    pub pid: u32,
    /// 实际信号：TERM / KILL
    pub signal: String,
    /// 是否成功（kill 退出码为 0）
    pub ok: bool,
    /// 远端退出码
    pub exit_status: Option<u32>,
    /// 输出 / 错误
    pub output: String,
}

/// 执行单条受控命令并收集输出（timeout 包裹）
async fn run_exec(
    spec: &remote_shell::SshTargetSpec,
    command: &str,
    timeout: Duration,
) -> Result<remote_shell::ExecOutput, SshMonitorError> {
    let executed = tokio::time::timeout(timeout, remote_shell::exec(spec, command)).await;
    match executed {
        Err(_) => Err(SshMonitorError::Timeout(format!(
            "命令执行超时（{} 秒）",
            timeout.as_secs()
        ))),
        Ok(Err(err)) => Err(map_ssh_error(err)),
        Ok(Ok(output)) => Ok(output),
    }
}

/// 远程结束指定进程（高危写操作：默认关闭 + 黑名单 + 信号白名单 + 数字 pid）
///
/// # Errors
///
/// 未启用、受保护进程、pid 非法、连接/认证失败、执行超时。
pub async fn kill_process(
    target_id: i64,
    pid: u32,
    signal: &str,
    confirm: bool,
) -> Result<SshKillResult, SshMonitorError> {
    if !kill_enabled() {
        return Err(SshMonitorError::BadRequest(
            "远程 kill 未启用（需环境变量 SSH_PROCESS_KILL_ENABLED=true）".to_string(),
        ));
    }
    if pid <= 1 {
        return Err(SshMonitorError::BadRequest(
            "禁止结束系统关键进程（pid<=1）".to_string(),
        ));
    }
    let sig = match signal.trim().to_ascii_uppercase().as_str() {
        "TERM" | "SIGTERM" | "15" => "TERM",
        "KILL" | "SIGKILL" | "9" => {
            if !kill_allow_kill9() {
                return Err(SshMonitorError::BadRequest(
                    "未启用强杀（需环境变量 SSH_PROCESS_KILL_ALLOW_KILL9=true）".to_string(),
                ));
            }
            if !confirm {
                return Err(SshMonitorError::BadRequest("强杀需 confirm=true 二次确认".to_string()));
            }
            "KILL"
        }
        other => {
            return Err(SshMonitorError::BadRequest(format!(
                "不支持的信号：{other}（仅 TERM / KILL）"
            )));
        }
    };

    let row = ssh_service::load_target_row(target_id)
        .await
        .map_err(|message| {
            if message.contains("不存在") {
                SshMonitorError::NotFound(message)
            } else {
                SshMonitorError::Internal(message)
            }
        })?;
    if row.enabled == 0 {
        return Err(SshMonitorError::BadRequest(format!(
            "主机「{}」已停用",
            row.target_name
        )));
    }
    let strict = row.strict_host_key_check != 0;
    let has_fingerprint = row
        .host_key_fingerprint
        .as_deref()
        .map(str::trim)
        .is_some_and(|value| !value.is_empty());
    if strict && !has_fingerprint {
        return Err(SshMonitorError::BadRequest(format!(
            "主机「{}」未记录主机指纹，请先扫描指纹并确认",
            row.target_name
        )));
    }
    let auth = ssh_service::auth_from_row(&row).map_err(SshMonitorError::BadRequest)?;
    let spec = ssh_service::spec_from_row(&row, auth, strict && has_fingerprint)
        .map_err(SshMonitorError::BadRequest)?;
    let timeout = spec.timeout() + Duration::from_secs(COLLECT_TIMEOUT_MARGIN_SECS);

    // 1) 取 comm 做黑名单校验（pid 为 u32，无注入面）
    let comm_cmd = format!("ps -o comm= -p {pid}");
    let comm_out = run_exec(&spec, &comm_cmd, timeout).await?;
    let comm = String::from_utf8_lossy(&comm_out.stdout).trim().to_string();
    if comm.is_empty() {
        return Err(SshMonitorError::BadRequest(format!(
            "进程 {pid} 不存在或已退出"
        )));
    }
    let denylist = kill_denylist();
    if denylist
        .iter()
        .any(|name| comm == *name || comm.contains(name.as_str()))
    {
        return Err(SshMonitorError::BadRequest(format!(
            "进程 {comm}({pid}) 受保护，拒绝 kill"
        )));
    }

    // 2) 执行 kill（固定模板 + 数字 pid + 白名单信号）
    let kill_cmd = format!("kill -{sig} {pid}");
    let out = run_exec(&spec, &kill_cmd, timeout).await?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    let mut output = stdout.trim().to_string();
    if !stderr.trim().is_empty() {
        if !output.is_empty() {
            output.push('\n');
        }
        output.push_str(stderr.trim());
    }
    let ok = out.exit_status == Some(0);
    info!(target_id, pid, comm = %comm, signal = sig, ok, "ssh kill process");
    Ok(SshKillResult {
        pid,
        signal: sig.to_string(),
        ok,
        exit_status: out.exit_status,
        output,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_sections_by_marker() {
        let text =
            "@@@SYS@@@\nLinux\n6.1.0\nx86_64\nhost\n@@@LOAD@@@\n0.00 0.01 0.05 1/100 5\n@@@END@@@\n";
        let map = split_sections(text);
        assert!(map.get("SYS").unwrap().contains("Linux"));
        assert!(map.get("LOAD").unwrap().contains("0.00"));
        assert!(map.get("END").unwrap().trim().is_empty());
    }

    #[test]
    fn parses_os_release() {
        let text = "NAME=\"Ubuntu\"\nVERSION=\"22.04.3 LTS (Jammy)\"\nVERSION_ID=\"22.04\"\nPRETTY_NAME=\"Ubuntu 22.04.3 LTS\"\n";
        let (name, version, pretty) = parse_os_release(text);
        assert_eq!(name.as_deref(), Some("Ubuntu"));
        assert_eq!(version.as_deref(), Some("22.04.3 LTS (Jammy)"));
        assert_eq!(pretty.as_deref(), Some("Ubuntu 22.04.3 LTS"));
    }

    #[test]
    fn parses_os_release_falls_back_to_version_id() {
        let (_, version, _) = parse_os_release("NAME=\"Debian\"\nVERSION_ID=\"12\"\n");
        assert_eq!(version.as_deref(), Some("12"));
    }

    #[test]
    fn parses_uname_four_lines() {
        let text = "Linux\n6.1.0-13-amd64\nx86_64\nweb-01\n";
        let (kernel, arch, hostname) = parse_uname(text);
        assert_eq!(kernel.as_deref(), Some("6.1.0-13-amd64"));
        assert_eq!(arch.as_deref(), Some("x86_64"));
        assert_eq!(hostname.as_deref(), Some("web-01"));
    }

    #[test]
    fn parses_uptime_and_load() {
        assert_eq!(parse_uptime("12345.67 23456.78\n"), Some(12345));
        let (l1, l5, l15, total) = parse_loadavg("0.52 0.58 0.59 2/345 6789\n");
        assert_eq!(l1, Some(0.52));
        assert_eq!(l5, Some(0.58));
        assert_eq!(l15, Some(0.59));
        assert_eq!(total, Some(345));
    }

    #[test]
    fn parses_proc_meminfo() {
        let text = "MemTotal:       16000000 kB\nMemFree:         2000000 kB\nMemAvailable:    9000000 kB\nBuffers:          100000 kB\nCached:          3000000 kB\nSwapTotal:       2000000 kB\nSwapFree:        1500000 kB\n";
        let mem = parse_proc_meminfo(text).expect("meminfo");
        assert_eq!(mem.total_bytes, 16_000_000 * 1024);
        assert_eq!(mem.available_bytes, 9_000_000 * 1024);
        assert_eq!(mem.used_bytes, (16_000_000 - 9_000_000) * 1024);
        assert_eq!(mem.swap_total_bytes, 2_000_000 * 1024);
        assert_eq!(mem.swap_used_bytes, 500_000 * 1024);
        assert!((mem.used_percent - 43.75).abs() < 1e-6);
    }

    #[test]
    fn parses_free_fallback() {
        let text = "              total        used        free      shared  buff/cache   available\nMem:       16000000     6000000     2000000      100000     8000000     9000000\nSwap:       2000000     1500000      500000\n";
        let mem = parse_free_output(text).expect("free");
        assert_eq!(mem.total_bytes, 16_000_000 * 1024);
        assert_eq!(mem.available_bytes, 9_000_000 * 1024);
        assert_eq!(mem.cached_bytes, 8_000_000 * 1024);
        assert_eq!(mem.swap_used_bytes, 1_500_000 * 1024);
    }

    #[test]
    fn parses_df_and_filters_pseudo() {
        let text = "Filesystem     1024-blocks     Used Available Capacity Mounted on\n/dev/mapper/root 10000000 3000000 7000000 30% /\ntmpfs 100000 0 100000 0% /dev\n/dev/sda1 50000000 45000000 5000000 90% /data\n";
        let disks = parse_df(text);
        assert_eq!(disks.len(), 2);
        // 按使用率降序：/data(90%) 在前，/(30%) 在后，tmpfs 被过滤
        assert_eq!(disks[0].mount, "/data");
        assert_eq!(disks[0].total_bytes, 50_000_000 * 1024);
        assert!((disks[0].used_percent - 90.0).abs() < 1e-6);
        assert_eq!(disks[1].mount, "/");
    }

    #[test]
    fn parses_ps_rows() {
        let text = "    PID    PPID USER             %CPU %MEM   RSS STAT COMMAND\n      1       0 root              0.0  0.1  1024 Ss   systemd\n    123       1 www-data          5.5  2.0 20480 S    nginx\n";
        let procs = parse_ps(text, 15);
        assert_eq!(procs.len(), 2);
        assert_eq!(procs[1].pid, 123);
        assert_eq!(procs[1].ppid, Some(1));
        assert_eq!(procs[1].user, "www-data");
        assert!((procs[1].cpu_percent - 5.5).abs() < 1e-6);
        assert_eq!(procs[1].rss_bytes, 20480 * 1024);
        assert_eq!(procs[1].command, "nginx");
    }

    #[test]
    fn parses_ps_respects_limit() {
        let mut text = String::from("PID PPID USER %CPU %MEM RSS STAT COMMAND\n");
        for pid in 1..=40 {
            text.push_str(&format!("{pid} 0 root 0.0 0.0 1 S proc\n"));
        }
        assert_eq!(parse_ps(&text, 15).len(), 15);
    }

    #[test]
    fn assemble_overview_reads_all_sections() {
        let text = "@@@SYS@@@\nLinux\n6.1.0\nx86_64\nweb-01\n@@@OS@@@\nNAME=\"Debian\"\nVERSION=\"12\"\n@@@UPTIME@@@\n100.5 200.0\n@@@LOAD@@@\n0.10 0.20 0.30 3/200 1234\n@@@MEM@@@\nMemTotal: 1000000 kB\nMemFree: 100000 kB\nMemAvailable: 500000 kB\n@@@DISK@@@\nFilesystem 1024-blocks Used Available Capacity Mounted on\n/dev/sda1 1000000 400000 600000 40% /\n@@@PROC@@@\nPID PPID USER %CPU %MEM RSS STAT COMMAND\n1 0 root 1.0 0.5 2048 S init\n@@@END@@@\n";
        let sections = split_sections(text);
        let overview = assemble_overview(7, &sections, 123, false);
        assert_eq!(overview.target_id, "7");
        assert_eq!(overview.system.hostname.as_deref(), Some("web-01"));
        assert_eq!(overview.system.kernel.as_deref(), Some("6.1.0"));
        assert!((overview.system.load1.unwrap() - 0.10).abs() < 1e-9);
        assert_eq!(overview.process_count, Some(200));
        assert_eq!(overview.memory.total_bytes, 1_000_000 * 1024);
        assert_eq!(overview.disks.len(), 1);
        assert_eq!(overview.processes.len(), 1);
        assert!(overview.warnings.is_empty());
    }

    #[test]
    fn assemble_overview_warns_on_missing_sections() {
        let sections = split_sections("@@@END@@@\n");
        let overview = assemble_overview(1, &sections, 10, false);
        assert!(overview.warnings.len() >= 3);
    }
}












