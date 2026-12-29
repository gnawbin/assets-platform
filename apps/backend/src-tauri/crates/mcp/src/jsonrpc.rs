//! JSON-RPC 2.0 信封：`initialize` / `tools/list` / `tools/call`。
//!
//! 只做序列化与解析，不做 IO；请求由 P1 的 transport 发送，响应回到这里解析。
//! 错误码映射见 [`map_error`]：`-32602` → 参数非法，`-32000..=-32099` → 可重试，
//! `-32601` 等 → 不可恢复。

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::error::McpError;
use crate::model::ToolDefinition;

/// JSON-RPC 协议版本（固定 `2.0`）。
pub const JSONRPC_VERSION: &str = "2.0";
/// `initialize` 方法名。
pub const METHOD_INITIALIZE: &str = "initialize";
/// `tools/list` 方法名。
pub const METHOD_TOOLS_LIST: &str = "tools/list";
/// `tools/call` 方法名。
pub const METHOD_TOOLS_CALL: &str = "tools/call";
/// 平台声明的 MCP 协议版本（与主流实现兼容的稳定值）。
pub const MCP_PROTOCOL_VERSION: &str = "2024-11-05";

/// 请求 id：MCP 允许数字或字符串。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum RequestId {
    /// 数字 id。
    Number(i64),
    /// 字符串 id。
    Text(String),
}

impl From<i64> for RequestId {
    fn from(value: i64) -> Self {
        Self::Number(value)
    }
}

impl From<&str> for RequestId {
    fn from(value: &str) -> Self {
        Self::Text(value.to_string())
    }
}

/// JSON-RPC 请求信封。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JsonRpcRequest {
    /// 固定 `"2.0"`。
    pub jsonrpc: String,
    /// 请求 id。
    pub id: RequestId,
    /// 方法名。
    pub method: String,
    /// 参数（无参数时省略）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub params: Option<Value>,
}

impl JsonRpcRequest {
    /// 构造任意请求。
    #[must_use]
    pub fn new(id: impl Into<RequestId>, method: impl Into<String>, params: Option<Value>) -> Self {
        Self {
            jsonrpc: JSONRPC_VERSION.to_string(),
            id: id.into(),
            method: method.into(),
            params,
        }
    }

    /// `initialize`：握手并声明客户端信息。
    #[must_use]
    pub fn initialize(id: impl Into<RequestId>, client_name: &str, client_version: &str) -> Self {
        Self::new(
            id,
            METHOD_INITIALIZE,
            Some(json!({
                "protocolVersion": MCP_PROTOCOL_VERSION,
                "capabilities": {},
                "clientInfo": {"name": client_name, "version": client_version},
            })),
        )
    }

    /// `tools/list`：拉取工具清单。
    #[must_use]
    pub fn tools_list(id: impl Into<RequestId>) -> Self {
        Self::new(id, METHOD_TOOLS_LIST, None)
    }

    /// `tools/call`：执行工具。
    #[must_use]
    pub fn tools_call(id: impl Into<RequestId>, tool_name: &str, arguments: Value) -> Self {
        Self::new(
            id,
            METHOD_TOOLS_CALL,
            Some(json!({"name": tool_name, "arguments": arguments})),
        )
    }

    /// 解析请求文本（transport 收到对端请求时使用，当前仅测试与 P1 需要）。
    pub fn parse(raw: &str) -> Result<Self, McpError> {
        serde_json::from_str(raw)
            .map_err(|error| McpError::Invalid(format!("JSON-RPC 请求解析失败: {error}")))
    }
}

/// JSON-RPC 错误对象。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JsonRpcError {
    /// 错误码。
    pub code: i64,
    /// 错误信息。
    pub message: String,
    /// 附加数据（可为空）。
    #[serde(default)]
    pub data: Option<Value>,
}

/// JSON-RPC 响应信封。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JsonRpcResponse {
    /// 协议版本（部分实现会省略，故给 `default`）。
    #[serde(default)]
    pub jsonrpc: String,
    /// 对应请求 id。
    #[serde(default)]
    pub id: Option<RequestId>,
    /// 成功结果。
    #[serde(default)]
    pub result: Option<Value>,
    /// 错误对象。
    #[serde(default)]
    pub error: Option<JsonRpcError>,
}

impl JsonRpcResponse {
    /// 解析响应文本。
    pub fn parse(raw: &str) -> Result<Self, McpError> {
        serde_json::from_str(raw)
            .map_err(|error| McpError::Fatal(format!("JSON-RPC 响应解析失败: {error}")))
    }

    /// 取出 `result`；有 `error` 时按错误码分类。
    pub fn into_result(self) -> Result<Value, McpError> {
        if let Some(error) = self.error {
            return Err(map_error(&error));
        }
        self.result
            .ok_or_else(|| McpError::Fatal("JSON-RPC 响应缺少 result".to_string()))
    }

    /// 解析 `tools/list` 结果。
    pub fn into_tools(self) -> Result<Vec<ToolDefinition>, McpError> {
        let result = self.into_result()?;
        let tools = result
            .get("tools")
            .ok_or_else(|| McpError::Fatal("tools/list 响应缺少 tools 字段".to_string()))?;
        serde_json::from_value(tools.clone())
            .map_err(|error| McpError::Fatal(format!("工具清单解析失败: {error}")))
    }
}

/// 错误码 → [`McpError`]。
///
/// - `-32602` 参数非法 → [`McpError::Invalid`]
/// - `-32000..=-32099` 服务端错误 → [`McpError::Transient`]（可重试）
/// - 其余（含 `-32601` 方法不存在）→ [`McpError::Fatal`]
#[must_use]
pub fn map_error(error: &JsonRpcError) -> McpError {
    match error.code {
        -32602 => McpError::Invalid(format!("参数非法: {}", error.message)),
        -32099..=-32000 => {
            McpError::Transient(format!("服务端错误 {}: {}", error.code, error.message))
        }
        -32601 => McpError::Fatal(format!("方法不存在: {}", error.message)),
        code => McpError::Fatal(format!("JSON-RPC 错误 {code}: {}", error.message)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn tools_call_serializes_expected_shape() {
        let request = JsonRpcRequest::tools_call(7, "get_job", json!({"job_id": "abc"}));
        let value = serde_json::to_value(&request).expect("请求必须可序列化");

        assert_eq!(value["jsonrpc"], "2.0");
        assert_eq!(value["id"], 7);
        assert_eq!(value["method"], "tools/call");
        assert_eq!(value["params"]["name"], "get_job");
        assert_eq!(value["params"]["arguments"]["job_id"], "abc");
    }

    #[test]
    fn tools_list_omits_params() {
        let request = JsonRpcRequest::tools_list("req-1");
        let value = serde_json::to_value(&request).expect("请求必须可序列化");
        assert_eq!(value["id"], "req-1");
        assert!(
            value.get("params").is_none(),
            "无参数时不得输出 params 字段"
        );
    }

    #[test]
    fn initialize_declares_protocol_and_client_info() {
        let request = JsonRpcRequest::initialize(1, "assets-platform", "0.1.0");
        let value = serde_json::to_value(&request).expect("请求必须可序列化");
        assert_eq!(value["method"], "initialize");
        assert_eq!(value["params"]["protocolVersion"], MCP_PROTOCOL_VERSION);
        assert_eq!(value["params"]["clientInfo"]["name"], "assets-platform");
    }

    #[test]
    fn response_extracts_result_or_maps_error() {
        let ok = JsonRpcResponse::parse(r#"{"jsonrpc":"2.0","id":1,"result":{"ok":true}}"#)
            .expect("响应必须可解析");
        assert_eq!(ok.into_result().expect("应取到 result")["ok"], true);

        let bad_params = JsonRpcResponse::parse(
            r#"{"jsonrpc":"2.0","id":1,"error":{"code":-32602,"message":"bad"}}"#,
        )
        .expect("响应必须可解析");
        assert!(matches!(bad_params.into_result(), Err(McpError::Invalid(_))));

        let server_error = JsonRpcResponse::parse(
            r#"{"jsonrpc":"2.0","id":1,"error":{"code":-32010,"message":"busy"}}"#,
        )
        .expect("响应必须可解析");
        assert!(matches!(
            server_error.into_result(),
            Err(McpError::Transient(_))
        ));
    }

    #[test]
    fn into_tools_parses_wire_payload() {
        let raw = r#"{
            "jsonrpc": "2.0",
            "id": 1,
            "result": {"tools": [
                {"name": "get_job", "description": "查询作业", "inputSchema": {"type": "object"}},
                {"name": "list_hosts", "inputSchema": {"type": "object"}, "readOnly": false}
            ]}
        }"#;
        let tools = JsonRpcResponse::parse(raw)
            .expect("响应必须可解析")
            .into_tools()
            .expect("工具清单必须可解析");

        assert_eq!(tools.len(), 2);
        assert_eq!(tools[0].name, "get_job");
        assert!(tools[0].read_only);
        assert!(!tools[1].read_only);
    }

    #[test]
    fn response_without_result_is_fatal() {
        let response =
            JsonRpcResponse::parse(r#"{"jsonrpc":"2.0","id":1}"#).expect("响应必须可解析");
        assert!(matches!(response.into_result(), Err(McpError::Fatal(_))));
    }
}


