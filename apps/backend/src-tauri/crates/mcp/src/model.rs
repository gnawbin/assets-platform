//! 协议无关的数据模型（传输方式 / 连接模式 / 工具定义 / 版本清单）。
//!
//! 字段命名与 MCP `tools/list` 的返回保持一致（`inputSchema` / `readOnly`），
//! 同时接受 Rust 侧下划线形式（`input_schema` / `read_only`），避免上层写两套 DTO。

use serde::{Deserialize, Serialize};

/// 传输方式。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpTransport {
    /// 常驻 HTTP：`POST` + `Mcp-Session-Id`。
    #[default]
    StreamableHttp,
    /// 旧版 SSE：`GET` 建立事件流 + `POST` 发消息。
    Sse,
    /// 本机子进程：按行收发 JSON-RPC。
    Stdio,
}

impl McpTransport {
    /// 数据库 / 日志使用的稳定字符串。
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::StreamableHttp => "streamable_http",
            Self::Sse => "sse",
            Self::Stdio => "stdio",
        }
    }

    /// 宽松解析：兼容 `streamable-http` / `http` / 大小写差异。
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        let normalized = raw.trim().to_ascii_lowercase().replace('-', "_");
        match normalized.as_str() {
            "streamable_http" | "streamablehttp" | "http" => Some(Self::StreamableHttp),
            "sse" => Some(Self::Sse),
            "stdio" => Some(Self::Stdio),
            _ => None,
        }
    }

    /// 是否常驻进程（`stdio` 每次调用临时拉起）。
    #[must_use]
    pub const fn is_long_running(self) -> bool {
        !matches!(self, Self::Stdio)
    }
}

/// 连接模式：远程端点 / 本机进程。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpConnectionMode {
    /// 远程 MCP：只保存地址与认证头，测试时直连远端。
    #[default]
    Remote,
    /// 本机 MCP：从 OSS 物化默认版本后拉起进程。
    Local,
}

/// `tools/list` 返回的单个工具定义。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolDefinition {
    /// 工具名（唯一，等于服务端函数名）。
    pub name: String,
    /// 工具说明（服务端 docstring）。
    #[serde(default)]
    pub description: Option<String>,
    /// 输入参数 JSON Schema（表单动态渲染依据）。
    #[serde(rename = "inputSchema", alias = "input_schema", default)]
    pub input_schema: serde_json::Value,
    /// 是否只读（缺省 `true`：平台默认只读）。
    #[serde(rename = "readOnly", alias = "read_only", default = "default_true")]
    pub read_only: bool,
    /// 是否执行前需要二次确认（写操作）。
    #[serde(
        rename = "requiresConfirm",
        alias = "requires_confirm",
        default
    )]
    pub requires_confirm: bool,
}

const fn default_true() -> bool {
    true
}

impl ToolDefinition {
    /// 构造工具定义（缺省只读、无需确认）。
    #[must_use]
    pub fn new(name: impl Into<String>, input_schema: serde_json::Value) -> Self {
        Self {
            name: name.into(),
            description: None,
            input_schema,
            read_only: true,
            requires_confirm: false,
        }
    }

    /// 参数 schema 的规范化签名。
    ///
    /// `serde_json::Map` 在未开启 `preserve_order` 时按 `BTreeMap` 排序，
    /// 因此同一份 schema 无论键的书写顺序如何，签名都稳定；发现工具时用它
    /// 判断 schema 是否变更（对应 `mcp_tool.schema_hash`）。
    #[must_use]
    pub fn schema_signature(&self) -> String {
        serde_json::to_string(&self.input_schema).unwrap_or_default()
    }
}

/// 版本清单中的单个文件。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VersionFile {
    /// 包内相对路径（如 `main.py`），禁止绝对路径与 `..`。
    pub path: String,
    /// 文件内容的 sha256（十六进制小写）。
    pub sha256: String,
    /// 文件字节数。
    pub size: u64,
}

/// 版本清单（写入 `mcp_version.manifest`）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VersionManifest {
    /// 文件列表。
    #[serde(default)]
    pub files: Vec<VersionFile>,
}

impl VersionManifest {
    /// 文件总数。
    #[must_use]
    pub fn file_count(&self) -> u32 {
        u32::try_from(self.files.len()).unwrap_or(u32::MAX)
    }

    /// 总字节数。
    #[must_use]
    pub fn total_bytes(&self) -> u64 {
        self.files.iter().map(|file| file.size).sum()
    }

    /// 是否为空清单。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn transport_parse_accepts_common_spellings() {
        assert_eq!(
            McpTransport::parse("streamable-http"),
            Some(McpTransport::StreamableHttp)
        );
        assert_eq!(
            McpTransport::parse("HTTP"),
            Some(McpTransport::StreamableHttp)
        );
        assert_eq!(McpTransport::parse(" sse "), Some(McpTransport::Sse));
        assert_eq!(McpTransport::parse("stdio"), Some(McpTransport::Stdio));
        assert_eq!(McpTransport::parse("grpc"), None);
    }

    #[test]
    fn stdio_is_not_long_running() {
        assert!(McpTransport::StreamableHttp.is_long_running());
        assert!(McpTransport::Sse.is_long_running());
        assert!(!McpTransport::Stdio.is_long_running());
    }

    #[test]
    fn tool_definition_deserializes_mcp_wire_shape() {
        let tool: ToolDefinition = serde_json::from_value(json!({
            "name": "get_job",
            "description": "查询作业状态",
            "inputSchema": {"type": "object", "properties": {"job_id": {"type": "string"}}}
        }))
        .expect("MCP tools/list 的工具定义必须可反序列化");

        assert_eq!(tool.name, "get_job");
        assert!(tool.read_only, "缺省必须只读");
        assert!(!tool.requires_confirm);
        assert_eq!(tool.input_schema["type"], "object");
    }

    #[test]
    fn schema_signature_is_stable_regardless_of_key_order() {
        let first = ToolDefinition::new(
            "t",
            json!({"type": "object", "properties": {"a": {"type": "string"}, "b": {"type": "number"}}}),
        );
        let second = ToolDefinition::new(
            "t",
            json!({"properties": {"b": {"type": "number"}, "a": {"type": "string"}}, "type": "object"}),
        );
        assert_eq!(first.schema_signature(), second.schema_signature());
    }

    #[test]
    fn manifest_aggregates_counts_and_bytes() {
        let manifest = VersionManifest {
            files: vec![
                VersionFile {
                    path: "main.py".to_string(),
                    sha256: "a".repeat(64),
                    size: 10,
                },
                VersionFile {
                    path: "pyproject.toml".to_string(),
                    sha256: "b".repeat(64),
                    size: 5,
                },
            ],
        };
        assert_eq!(manifest.file_count(), 2);
        assert_eq!(manifest.total_bytes(), 15);
        assert!(!manifest.is_empty());
        assert!(VersionManifest::default().is_empty());
    }
}

