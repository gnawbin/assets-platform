//! 错误分类：参数非法 / 可重试 / 不可恢复。
//!
//! 与 `task_queue::TaskError` 语义一致，便于服务层把错误直接映射为 HTTP 语义：
//! - [`McpError::Invalid`] → 400（调用方参数问题，重试无意义）；
//! - [`McpError::Transient`] → 503（网络抖动 / 进程尚未就绪，可重试）；
//! - [`McpError::Fatal`] → 500 / 失败终态（协议不支持、校验不通过）。

/// MCP 模块统一错误。
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum McpError {
    /// 调用方参数非法（不可重试）。
    #[error("{0}")]
    Invalid(String),
    /// 临时故障（可重试）。
    #[error("{0}")]
    Transient(String),
    /// 不可恢复（协议 / 校验 / 配置问题）。
    #[error("{0}")]
    Fatal(String),
}

impl McpError {
    /// 是否应进入重试路径（只有 [`McpError::Transient`] 为真）。
    #[must_use]
    pub const fn is_retryable(&self) -> bool {
        matches!(self, Self::Transient(_))
    }

    /// 稳定字符串标识，供日志 / 指标打点使用（不随文案变化）。
    #[must_use]
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Invalid(_) => "invalid",
            Self::Transient(_) => "transient",
            Self::Fatal(_) => "fatal",
        }
    }

    /// 错误正文（不含分类前缀）。
    #[must_use]
    pub fn message(&self) -> &str {
        match self {
            Self::Invalid(message) | Self::Transient(message) | Self::Fatal(message) => message,
        }
    }
}

impl From<serde_json::Error> for McpError {
    fn from(error: serde_json::Error) -> Self {
        Self::Fatal(format!("JSON 解析失败: {error}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_transient_is_retryable() {
        assert!(McpError::Transient("网络抖动".to_string()).is_retryable());
        assert!(!McpError::Invalid("参数缺失".to_string()).is_retryable());
        assert!(!McpError::Fatal("协议不支持".to_string()).is_retryable());
    }

    #[test]
    fn kind_is_stable_and_message_is_plain() {
        let error = McpError::Invalid("缺少 name".to_string());
        assert_eq!(error.kind(), "invalid");
        assert_eq!(error.message(), "缺少 name");
        assert_eq!(error.to_string(), "缺少 name");
    }

    #[test]
    fn serde_error_maps_to_fatal() {
        let error: McpError = serde_json::from_str::<serde_json::Value>("{bad")
            .expect_err("非法 JSON 必须失败")
            .into();
        assert!(matches!(error, McpError::Fatal(_)));
        assert!(error.message().contains("JSON 解析失败"));
    }
}
