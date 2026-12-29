//! MCP HTTP 传输（`streamable_http`）。
//!
//! P1 只实现 HTTP 传输：手动注册的远程 MCP 用它做测试 / 发现 / 执行。
//! - `sse` 与 `stdio` 依赖进程托管与长连接事件流，随 P2 的 `runtime` 一并落地；
//!   在 P1 调用会返回明确的 [`McpError::Fatal`]，而不是静默失败。
//!
//! 安全约束：
//! - 端点只允许 `http(s)://`，并拒绝云元数据地址；
//! - 认证头由调用方解密后传入，本模块**不打印**任何头值；
//! - 响应正文只截取前 300 字符进入错误信息（避免密钥 / 大对象入日志）。

use std::sync::Mutex;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;

use serde::Serialize;
use serde_json::{Value, json};

use crate::error::McpError;
use crate::jsonrpc::{JSONRPC_VERSION, JsonRpcRequest, JsonRpcResponse, RequestId};
use crate::model::ToolDefinition;

/// 单次请求缺省超时（秒）。
pub const DEFAULT_TIMEOUT_SECS: u64 = 20;

/// 错误正文最多保留的字符数。
const MAX_ERROR_BODY_CHARS: usize = 300;

/// MCP 客户端配置。
#[derive(Debug, Clone)]
pub struct McpClientConfig {
    /// 端点（必须 `http://` 或 `https://`）。
    pub endpoint: String,
    /// 认证头（`Authorization` / 自定义头），值为明文。
    pub headers: Vec<(String, String)>,
    /// 单次请求超时。
    pub timeout: Duration,
    /// `initialize` 上报的客户端名称。
    pub client_name: String,
    /// `initialize` 上报的客户端版本。
    pub client_version: String,
}

impl McpClientConfig {
    /// 以端点构造缺省配置。
    #[must_use]
    pub fn new(endpoint: impl Into<String>) -> Self {
        Self {
            endpoint: endpoint.into(),
            headers: Vec::new(),
            timeout: Duration::from_secs(DEFAULT_TIMEOUT_SECS),
            client_name: "assets-platform".to_string(),
            client_version: env!("CARGO_PKG_VERSION").to_string(),
        }
    }

    /// 追加认证头。
    #[must_use]
    pub fn with_headers(mut self, headers: Vec<(String, String)>) -> Self {
        self.headers = headers;
        self
    }

    /// 覆盖超时。
    #[must_use]
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }
}

/// MCP HTTP 客户端（每次操作内部完成 `initialize` 握手）。
pub struct McpClient {
    http: reqwest::Client,
    config: McpClientConfig,
    /// `Mcp-Session-Id`（服务端在 initialize 响应头里下发）
    session: Mutex<Option<String>>,
    next_id: AtomicI64,
}

impl McpClient {
    /// 构造客户端（校验端点 + 安装 rustls provider）。
    pub fn new(config: McpClientConfig) -> Result<Self, McpError> {
        validate_endpoint(&config.endpoint)?;
        utils::tls::install_rustls_crypto_provider();
        let http = reqwest::Client::builder()
            .timeout(config.timeout)
            .build()
            .map_err(|error| McpError::Fatal(format!("创建 HTTP 客户端失败: {error}")))?;
        Ok(Self {
            http,
            config,
            session: Mutex::new(None),
            next_id: AtomicI64::new(1),
        })
    }

    /// 端点（供日志 / 视图使用，不含认证头）。
    #[must_use]
    pub fn endpoint(&self) -> &str {
        &self.config.endpoint
    }
}

/// 端点校验：仅 http(s)，拒绝云元数据地址。
pub fn validate_endpoint(endpoint: &str) -> Result<(), McpError> {
    let trimmed = endpoint.trim();
    if trimmed.is_empty() {
        return Err(McpError::Invalid("MCP 端点不能为空".to_string()));
    }
    let lower = trimmed.to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://")) {
        return Err(McpError::Invalid(
            "MCP 端点必须是 http:// 或 https:// 地址".to_string(),
        ));
    }
    if lower.contains("169.254.169.254") || lower.contains("metadata.google.internal") {
        return Err(McpError::Invalid(
            "禁止访问云元数据地址".to_string(),
        ));
    }
    Ok(())
}

impl McpClient {
    /// `initialize` + `tools/list`。
    pub async fn list_tools(&self) -> Result<Vec<ToolDefinition>, McpError> {
        self.initialize().await?;
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let response = self.send(&JsonRpcRequest::tools_list(id)).await?;
        response.into_tools()
    }

    /// `initialize` + `tools/call`。
    pub async fn call_tool(&self, tool_name: &str, arguments: Value) -> Result<Value, McpError> {
        if tool_name.trim().is_empty() {
            return Err(McpError::Invalid("工具名不能为空".to_string()));
        }
        self.initialize().await?;
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let response = self
            .send(&JsonRpcRequest::tools_call(id, tool_name, arguments))
            .await?;
        response.into_result()
    }

    /// 握手：`initialize` 成功后再发 `notifications/initialized`（尽力而为）。
    async fn initialize(&self) -> Result<(), McpError> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let request = JsonRpcRequest::initialize(
            id,
            &self.config.client_name,
            &self.config.client_version,
        );
        self.send(&request).await?.into_result()?;

        // 规范要求客户端在 initialize 后发送该通知；部分实现返回 202/204，
        // 失败不回滚握手（工具调用本身仍可能成功）。
        let notification = json!({
            "jsonrpc": JSONRPC_VERSION,
            "method": "notifications/initialized",
        });
        let _ = self.post_value(&notification).await;
        Ok(())
    }

    async fn send(&self, request: &JsonRpcRequest) -> Result<JsonRpcResponse, McpError> {
        let expected_id = match request.id {
            RequestId::Number(value) => value,
            RequestId::Text(_) => -1,
        };
        let text = self.post_value(request).await?;
        parse_payload(&text, expected_id)
    }

    /// 发送 JSON-RPC 载荷，处理状态码与会话头。
    async fn post_value<T: Serialize>(&self, payload: &T) -> Result<String, McpError> {
        let body = serde_json::to_string(payload)?;
        let mut builder = self
            .http
            .post(self.config.endpoint.trim())
            .header(
                reqwest::header::ACCEPT,
                "application/json, text/event-stream",
            )
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .body(body);

        for (name, value) in &self.config.headers {
            builder = builder.header(name.as_str(), value.as_str());
        }
        // 会话头：只在服务端下发过之后携带
        if let Some(session) = self.session.lock().ok().and_then(|guard| guard.clone()) {
            builder = builder.header("Mcp-Session-Id", session);
        }

        let response = builder.send().await.map_err(map_request_error)?;

        if let Some(session) = response
            .headers()
            .get("mcp-session-id")
            .and_then(|value| value.to_str().ok())
        {
            if let Ok(mut guard) = self.session.lock() {
                *guard = Some(session.to_string());
            }
        }

        let status = response.status();
        let text = response
            .text()
            .await
            .map_err(|error| McpError::Transient(format!("读取 MCP 响应失败: {error}")))?;

        if status.is_success() {
            return Ok(text);
        }

        let excerpt = truncate(text.trim(), MAX_ERROR_BODY_CHARS);
        if status.as_u16() == 401 || status.as_u16() == 403 {
            return Err(McpError::Fatal(format!(
                "MCP 端点鉴权失败（HTTP {}）：{excerpt}",
                status.as_u16()
            )));
        }
        if status.is_server_error() {
            return Err(McpError::Transient(format!(
                "MCP 端点返回 HTTP {}：{excerpt}",
                status.as_u16()
            )));
        }
        Err(McpError::Fatal(format!(
            "MCP 端点返回 HTTP {}：{excerpt}",
            status.as_u16()
        )))
    }
}

/// 解析响应正文：兼容纯 JSON 与 `text/event-stream`（逐行 `data:`）。
fn parse_payload(text: &str, expected_id: i64) -> Result<JsonRpcResponse, McpError> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(McpError::Transient("MCP 端点返回空响应".to_string()));
    }
    if trimmed.starts_with('{') {
        return JsonRpcResponse::parse(trimmed);
    }

    let mut fallback: Option<JsonRpcResponse> = None;
    for line in trimmed.lines() {
        let line = line.trim();
        let Some(data) = line.strip_prefix("data:") else {
            continue;
        };
        let data = data.trim();
        if data.is_empty() || data == "[DONE]" {
            continue;
        }
        let Ok(response) = JsonRpcResponse::parse(data) else {
            continue;
        };
        if response.id == Some(RequestId::Number(expected_id)) {
            return Ok(response);
        }
        if fallback.is_none() {
            fallback = Some(response);
        }
    }
    fallback.ok_or_else(|| {
        McpError::Transient("SSE 响应中没有可解析的 JSON-RPC 消息".to_string())
    })
}

/// 网络错误分类：超时 / 连接失败可重试，其余按不可恢复处理。
fn map_request_error(error: reqwest::Error) -> McpError {
    if error.is_timeout() {
        McpError::Transient(format!("连接 MCP 端点超时: {error}"))
    } else if error.is_connect() {
        McpError::Transient(format!("无法连接 MCP 端点: {error}"))
    } else {
        McpError::Fatal(format!("MCP 请求失败: {error}"))
    }
}

/// 按字符截断（避免在多字节字符中间切断）。
fn truncate(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_string();
    }
    let mut result: String = text.chars().take(limit).collect();
    result.push('…');
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoint_must_be_http() {
        assert!(validate_endpoint("http://127.0.0.1:8100/mcp").is_ok());
        assert!(validate_endpoint("https://example.com/mcp").is_ok());
        assert!(matches!(
            validate_endpoint("tcp://1.2.3.4"),
            Err(McpError::Invalid(_))
        ));
        assert!(matches!(validate_endpoint("   "), Err(McpError::Invalid(_))));
    }

    #[test]
    fn metadata_address_is_rejected() {
        assert!(matches!(
            validate_endpoint("http://169.254.169.254/latest"),
            Err(McpError::Invalid(_))
        ));
        assert!(matches!(
            validate_endpoint("http://metadata.google.internal"),
            Err(McpError::Invalid(_))
        ));
    }

    #[test]
    fn parses_plain_json_payload() {
        let response = parse_payload(
            r#"{"jsonrpc":"2.0","id":3,"result":{"tools":[]}}"#,
            3,
        )
        .expect("纯 JSON 响应必须可解析");
        assert_eq!(response.id, Some(RequestId::Number(3)));
    }

    #[test]
    fn parses_sse_payload_and_picks_matching_id() {
        let body = "event: message\ndata: {\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{}}\n\nevent: message\ndata: {\"jsonrpc\":\"2.0\",\"id\":2,\"result\":{\"tools\":[]}}\n";
        let response = parse_payload(body, 2).expect("SSE 响应必须可解析");
        assert_eq!(response.id, Some(RequestId::Number(2)));
    }

    #[test]
    fn sse_payload_without_data_is_transient() {
        assert!(matches!(
            parse_payload("event: ping\n\n", 1),
            Err(McpError::Transient(_))
        ));
    }

    #[test]
    fn truncate_keeps_chars_not_bytes() {
        assert_eq!(truncate("中文中文中文", 2), "中文…");
        assert_eq!(truncate("short", 10), "short");
    }

    #[test]
    fn config_builder_sets_headers_and_timeout() {
        let config = McpClientConfig::new("http://127.0.0.1:8100/mcp")
            .with_headers(vec![(
                "Authorization".to_string(),
                "Bearer test".to_string(),
            )])
            .with_timeout(Duration::from_secs(5));
        assert_eq!(config.headers.len(), 1);
        assert_eq!(config.timeout, Duration::from_secs(5));
    }
}


