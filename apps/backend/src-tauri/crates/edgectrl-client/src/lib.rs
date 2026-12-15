//! EdgeCtrl HTTP `/api/v1` 契约客户端。
//!
//! 约定见 docs/SCADA组态模块/EdgeCtrl对接/数据库表结构对齐与同步契约.md：
//! - 配置同步：`POST /api/v1/config/validate`、`POST /api/v1/config/apply`、`GET /api/v1/runtime/status`
//! - 实时/控制：`POST /api/v1/points/write`、`GET /api/v1/points/live`
//! - 编排：`POST /api/v1/tasks`、`GET /api/v1/tasks/{taskId}`、`POST /api/v1/tasks/{taskId}/cancel`
//! - OPC UA 代理：`/api/v1/opcua/tree|nodes|mappings|browse|export|import`
//!
//! 本 crate 零数据库、零业务状态；token 加解密与租户 schema 由 service 层处理。

pub mod client;
pub mod error;
pub mod mapping;
pub mod types;

pub use client::EdgeCtrlClient;
pub use error::EdgeCtrlError;