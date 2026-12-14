//! 协议枚举与目标描述

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::error::{DesktopError, Result};

/// 图形远程桌面协议
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DesktopProtocol {
    /// VNC（RFB，浏览器端用 noVNC 渲染）
    Vnc,
    /// RDP（浏览器端用 IronRDP WASM 渲染）
    Rdp,
}

impl DesktopProtocol {
    /// 协议默认端口
    #[must_use]
    pub const fn default_port(self) -> u16 {
        match self {
            Self::Vnc => 5900,
            Self::Rdp => 3389,
        }
    }

    /// 稳定编码（落库 / 审计 / 权限点口径）
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Vnc => "vnc",
            Self::Rdp => "rdp",
        }
    }

    /// 解析（大小写不敏感，容忍首尾空白）
    pub fn parse(raw: &str) -> Result<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "vnc" => Ok(Self::Vnc),
            "rdp" => Ok(Self::Rdp),
            other => Err(DesktopError::UnknownProtocol(other.to_string())),
        }
    }
}

impl fmt::Display for DesktopProtocol {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// 目标描述（service 层组装，crate 只负责校验 + 连接）
#[derive(Debug, Clone)]
pub struct DesktopTargetSpec {
    /// 目标 IP 或主机名（不含 scheme / 端口）
    pub host: String,
    /// 目标端口（vnc 默认 5900 / rdp 默认 3389）
    pub port: u16,
    /// 协议
    pub protocol: DesktopProtocol,
    /// 建连超时（秒）
    pub timeout_secs: u64,
}

impl DesktopTargetSpec {
    /// 构造
    #[must_use]
    pub fn new(host: impl Into<String>, port: u16, protocol: DesktopProtocol) -> Self {
        Self {
            host: host.into(),
            port,
            protocol,
            timeout_secs: 10,
        }
    }

    /// `host:port` 展示串（错误信息 / 审计用，不含凭证）
    #[must_use]
    pub fn addr_label(&self) -> String {
        format!("{}:{}", self.host, self.port)
    }

    /// 静态校验：host 不能为空、port 不能为 0
    pub fn validate(&self) -> Result<()> {
        if self.host.trim().is_empty() {
            return Err(DesktopError::EmptyHost);
        }
        if self.port == 0 {
            return Err(DesktopError::InvalidPort(self.port));
        }
        Ok(())
    }
}

impl Default for DesktopTargetSpec {
    fn default() -> Self {
        Self::new("", 0, DesktopProtocol::Vnc)
    }
}

/// 中继限制（由 api 层的泵读取；crate 只承载类型，方便 service 与 api 共用）
#[derive(Debug, Clone, Copy)]
pub struct RelayLimits {
    /// 空闲超时（秒）：按「最后一次 WS 帧」计，不能按「TCP 无字节」计
    pub idle_timeout_secs: u64,
    /// 单会话累计字节上限（0 = 不限）
    pub max_bytes: u64,
}

impl Default for RelayLimits {
    fn default() -> Self {
        Self {
            idle_timeout_secs: 900,
            max_bytes: 0,
        }
    }
}

/// 探活结果
#[derive(Debug, Clone, Serialize)]
pub struct ProbeReport {
    /// 期望协议（来自目标配置）
    pub expected: DesktopProtocol,
    /// 实际探测到的协议（`None` = 没认出来）
    pub detected: Option<DesktopProtocol>,
    /// 探活用的首包（VNC banner 文本 / RDP 响应十六进制）
    pub banner: Option<String>,
    /// 解析后的地址
    pub addr: String,
    /// 建连 + 探测耗时（毫秒）
    pub rtt_ms: u128,
}

#[cfg(test)]
mod tests {
    use super::{DesktopProtocol, DesktopTargetSpec};
    use crate::error::DesktopError;

    #[test]
    fn parse_is_case_insensitive_and_trimmed() {
        assert_eq!(DesktopProtocol::parse(" VNC ").unwrap(), DesktopProtocol::Vnc);
        assert_eq!(DesktopProtocol::parse("Rdp").unwrap(), DesktopProtocol::Rdp);
        assert!(DesktopProtocol::parse("ssh").is_err());
        assert!(matches!(
            DesktopProtocol::parse("ssh"),
            Err(DesktopError::UnknownProtocol(_))
        ));
    }

    #[test]
    fn default_ports_match_protocol() {
        assert_eq!(DesktopProtocol::Vnc.default_port(), 5900);
        assert_eq!(DesktopProtocol::Rdp.default_port(), 3389);
        assert_eq!(DesktopProtocol::Vnc.as_str(), "vnc");
    }

    #[test]
    fn validate_rejects_empty_host_and_zero_port() {
        let spec = DesktopTargetSpec::default();
        assert!(matches!(spec.validate(), Err(DesktopError::EmptyHost)));

        let mut spec = DesktopTargetSpec::new("10.0.0.1", 0, DesktopProtocol::Vnc);
        assert!(matches!(spec.validate(), Err(DesktopError::InvalidPort(0))));

        spec.port = 5900;
        assert!(spec.validate().is_ok());
        assert_eq!(spec.addr_label(), "10.0.0.1:5900");
    }
}
