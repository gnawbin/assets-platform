//! MCP 资产治理：协议契约与静态校验。
//!
//! 设计文档：[`DESIGN_DOC`]（仓库根目录
//! `docs/MCP资产治理/MCP资产化治理平台设计方案.md`）。
//!
//! # 本 crate 的边界
//!
//! - **只做协议与纯逻辑**：数据类型、JSON-RPC 2.0 信封、固定规范、生成结果的结构 /
//!   依赖校验；不含任何 HTTP 客户端、数据库或进程管理；
//! - 传输实现（`streamable_http` / `sse` / `stdio`）在 P1 引入（届时才需要 `reqwest` 与
//!   `tokio::process`）；
//! - 进程托管（缓存物化 / 命令白名单 / 日志脱敏）在 P2 引入，落在 `runtime` 模块；
//! - 本 crate **不读数据库**：租户 schema 由调用方在 `database::with_schema` 内提供。
//!
//! # 依赖方向（硬约束）
//!
//! ```text
//! api → service → mcp → llm / storage / database / utils
//! 禁止：mcp → api / gateway / bootstrap
//! ```
//!
//! ```bash
//! cargo test -p mcp
//! ```

pub mod client;
pub mod error;
pub mod jsonrpc;
pub mod model;
pub mod runtime;
pub mod spec;
pub mod validate;

pub use client::{McpClient, McpClientConfig};
pub use error::McpError;
pub use runtime::{RuntimeSpec, StartedProcess};
pub use jsonrpc::{JsonRpcError, JsonRpcRequest, JsonRpcResponse, RequestId};
pub use model::{
    McpConnectionMode, McpTransport, ToolDefinition, VersionFile, VersionManifest,
};
pub use validate::{
    McpSourceFile, parse_generated_files, validate_all, validate_dependencies, validate_structure,
};

/// 设计文档在仓库根目录下的相对路径。
///
/// 保留为常量而不是 `include_str!`：文档会持续更新，且不希望改文档触发重编译。
pub const DESIGN_DOC: &str = "docs/MCP资产治理/MCP资产化治理平台设计方案.md";

/// 生成任务契约版本（`McpGenerateTask.version` 的当前值）。
///
/// 演进规则与 apalis 任务契约一致：**只增不改**，新增字段一律 `#[serde(default)]`。
pub const CONTRACT_VERSION: u8 = 1;

/// `tools/list` 发现超时缺省值（秒）。
pub const DEFAULT_DISCOVER_TIMEOUT_SECS: u64 = 20;

/// 工具执行超时缺省值（秒）。
pub const DEFAULT_TOOL_CALL_TIMEOUT_SECS: u64 = 60;
