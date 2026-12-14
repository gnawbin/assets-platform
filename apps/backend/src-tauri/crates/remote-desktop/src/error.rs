//! 远程桌面通道侧错误类型
//!
//! 全部错误都带中文 `Display`：service 层直接 `err.to_string()` 交给 api 层映射，
//! 与 `ssh_service` / `sftp_service` 的 `Result<_, String>` 口径保持一致。

use std::io;

/// 通道侧错误
#[derive(Debug, thiserror::Error)]
pub enum DesktopError {
    /// 协议不在枚举内
    #[error("协议不支持：{0}（仅支持 vnc / rdp）")]
    UnknownProtocol(String),
    /// 目标主机为空
    #[error("目标地址为空")]
    EmptyHost,
    /// 端口为 0
    #[error("目标端口不合法：{0}")]
    InvalidPort(u16),
    /// 允许网段列表解析失败
    #[error("网段配置不合法：{0}")]
    InvalidCidr(String),
    /// 端口白名单配置失败
    #[error("端口白名单配置不合法：{0}")]
    InvalidPortList(String),
    /// DNS 解析失败
    #[error("目标地址解析失败：{host}：{source}")]
    Resolve {
        /// 原始主机名
        host: String,
        /// 底层错误
        #[source]
        source: io::Error,
    },
    /// 解析结果为空
    #[error("目标地址解析结果为空：{0}")]
    NoAddress(String),
    /// 命中白名单 / 私网 / 回环等拒绝规则
    #[error("目标地址不被允许：{0}")]
    Denied(String),
    /// 建连超时
    #[error("连接目标超时（{secs}s）：{addr}")]
    ConnectTimeout {
        /// `host:port`
        addr: String,
        /// 超时秒数
        secs: u64,
    },
    /// 建连失败
    #[error("连接目标失败：{addr}：{source}")]
    Connect {
        /// `host:port`
        addr: String,
        /// 底层错误
        #[source]
        source: io::Error,
    },
    /// 探活失败
    #[error("探活失败：{0}")]
    Probe(String),
}

/// 本 crate 的结果别名
pub type Result<T> = std::result::Result<T, DesktopError>;
