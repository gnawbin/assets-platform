use serde::{Deserialize, Serialize};
use serde_json::Value;

/// EdgeCtrl 统一响应信封：{ code, message, request_id, data }
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EdgeEnvelope<T> {
    pub code: i64,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub request_id: Option<String>,
    #[serde(default)]
    pub data: Option<T>,
}

/// `config/validate` 与 `config/apply` 公共请求
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConfigApplyRequest {
    pub base_version: i64,
    #[serde(default = "default_source")]
    pub source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section_checksums: Option<Value>,
    pub config: Value,
}
fn default_source() -> String {
    "asset-management".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PluginStatus {
    pub name: String,
    #[serde(default)]
    pub loaded_version: Option<i64>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DeviceRuntimeStatus {
    pub external_id: String,
    pub status: String,
    #[serde(default)]
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ConfigApplyResponse {
    #[serde(default)]
    pub version: Option<i64>,
    #[serde(default)]
    pub applied_version: Option<i64>,
    #[serde(default)]
    pub checksum: Option<String>,
    #[serde(default)]
    pub runtime_status: Option<String>,
    #[serde(default)]
    pub plugins: Vec<PluginStatus>,
    #[serde(default)]
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RuntimeStatusResponse {
    #[serde(default)]
    pub active_version: i64,
    #[serde(default)]
    pub active_checksum: Option<String>,
    #[serde(default)]
    pub runtime_status: Option<String>,
    #[serde(default)]
    pub section_checksums: Option<Value>,
    #[serde(default)]
    pub plugins: Vec<PluginStatus>,
    #[serde(default)]
    pub devices: Vec<DeviceRuntimeStatus>,
    #[serde(default)]
    pub last_error: Option<String>,
}

/// 点位写请求（平台 → EdgeCtrl `POST /api/v1/points/write`）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PointWriteRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub point_external_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub point_id: Option<String>,
    pub value: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PointWriteResponse {
    #[serde(default)]
    pub result: Option<String>,
    #[serde(default)]
    pub value: Option<Value>,
    #[serde(default)]
    pub ts: Option<String>,
    #[serde(default)]
    pub error: Option<String>,
}

/// 实时值条目（`GET /api/v1/points/live`）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PointLiveItem {
    pub external_id: String,
    #[serde(default)]
    pub value: Option<Value>,
    #[serde(default)]
    pub raw: Option<String>,
    #[serde(default)]
    pub quality: Option<String>,
    #[serde(default)]
    pub ts: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PointLiveResponse {
    #[serde(default)]
    pub items: Vec<PointLiveItem>,
    #[serde(default)]
    pub rejected: Vec<Value>,
}

/// 创建编排任务请求（平台生成 task_id）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateTaskRequest {
    pub task_id: String,
    pub orchestration_code: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub definition_version: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub definition_hash: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub params: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trigger_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub triggered_by: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct EdgeTaskStep {
    pub step_id: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub output_json: Option<Value>,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct EdgeTaskResponse {
    pub task_id: String,
    #[serde(default)]
    pub orchestration_code: Option<String>,
    #[serde(default)]
    pub definition_version: Option<i32>,
    #[serde(default)]
    pub definition_hash: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub steps: Vec<EdgeTaskStep>,
    #[serde(default)]
    pub error: Option<String>,
}

/// OPC UA 节点树节点（展示/代理）
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct OpcUaNodeView {
    pub id: String,
    #[serde(default)]
    pub parent_id: Option<String>,
    #[serde(default)]
    pub browse_name: Option<String>,
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default)]
    pub node_class: Option<String>,
    #[serde(default)]
    pub data_type: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub mapped_point_external_id: Option<String>,
    #[serde(default)]
    pub mapping_id: Option<String>,
    #[serde(default)]
    pub direction: Option<String>,
    #[serde(default)]
    pub revision: Option<i64>,
    #[serde(default)]
    pub mapping_invalidated: Option<bool>,
    #[serde(default)]
    pub children: Vec<OpcUaNodeView>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct OpcUaTreeResponse {
    #[serde(default)]
    pub nodes: Vec<OpcUaNodeView>,
    #[serde(default)]
    pub checksum: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpcUaNodeInput {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    pub browse_name: String,
    pub display_name: String,
    #[serde(default = "default_node_class")]
    pub node_class: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sort_order: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<i64>,
}
fn default_node_class() -> String {
    "Object".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpcUaMappingInput {
    pub point_external_id: String,
    pub node_id: String,
    #[serde(default = "default_direction")]
    pub direction: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<i64>,
}
fn default_direction() -> String {
    "to_ua".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct OpcUaBrowseRequest {
    pub endpoint: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_node_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_depth: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
}