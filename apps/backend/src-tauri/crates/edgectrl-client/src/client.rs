use std::time::Duration;

use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::error::EdgeCtrlError;
use crate::types::*;

/// EdgeCtrl HTTP `/api/v1` 客户端（每台 Edge 一个实例或按需构造；token 由 service 解密传入）
pub struct EdgeCtrlClient {
    http: reqwest::Client,
    base_url: String,
    token: String,
}

impl EdgeCtrlClient {
    pub fn new(
        base_url: impl Into<String>,
        token: impl Into<String>,
        timeout: Duration,
    ) -> Result<Self, EdgeCtrlError> {
        utils::tls::install_rustls_crypto_provider();
        let http = reqwest::Client::builder()
            .timeout(timeout)
            .user_agent("assets-platform/edgectrl-client")
            .build()
            .map_err(|e| EdgeCtrlError::Transport(format!("构造 HTTP 客户端失败: {}", e)))?;
        Ok(Self {
            http,
            base_url: base_url.into().trim_end_matches('/').to_string(),
            token: token.into(),
        })
    }

    async fn send_json<T: DeserializeOwned>(
        &self,
        method: reqwest::Method,
        path: &str,
        request_id: Option<&str>,
        body: Option<Value>,
    ) -> Result<T, EdgeCtrlError> {
        let url = format!("{}{}", self.base_url, path);
        let mut req = self
            .http
            .request(method, url)
            .bearer_auth(&self.token)
            .header(reqwest::header::ACCEPT, "application/json");
        if let Some(rid) = request_id {
            req = req.header("X-Request-Id", rid);
        }
        if let Some(b) = body {
            req = req.json(&b);
        }
        let resp = req
            .send()
            .await
            .map_err(|e| EdgeCtrlError::Transport(format!("请求失败: {}", e)))?;
        let status = resp.status().as_u16();
        let text = resp
            .text()
            .await
            .map_err(|e| EdgeCtrlError::Transport(format!("读取响应失败: {}", e)))?;
        let env: EdgeEnvelope<Value> = serde_json::from_str(&text).map_err(|e| {
            EdgeCtrlError::Decode(format!("非信封响应（status={}）: {}", status, e))
        })?;
        if status >= 400 || env.code != 0 {
            return Err(EdgeCtrlError::Api {
                status,
                code: env.code,
                message: env.message.unwrap_or_default(),
                request_id: env.request_id,
            });
        }
        let data = env.data.unwrap_or(Value::Null);
        if data.is_null() {
            // 允许 data 为 null 的接口用 () 或默认值反序列化
            return serde_json::from_value(Value::Null)
                .map_err(|e| EdgeCtrlError::Decode(format!("响应 data 解析失败: {}", e)));
        }
        serde_json::from_value(data)
            .map_err(|e| EdgeCtrlError::Decode(format!("响应 data 解析失败: {}", e)))
    }

    /// `POST /api/v1/config/validate`
    pub async fn validate_config(
        &self,
        req: &ConfigApplyRequest,
        request_id: Option<&str>,
    ) -> Result<ConfigApplyResponse, EdgeCtrlError> {
        let body = serde_json::to_value(req).map_err(|e| EdgeCtrlError::InvalidInput(e.to_string()))?;
        self.send_json(reqwest::Method::POST, "/api/v1/config/validate", request_id, Some(body))
            .await
    }

    /// `POST /api/v1/config/apply`
    pub async fn apply_config(
        &self,
        req: &ConfigApplyRequest,
        request_id: Option<&str>,
    ) -> Result<ConfigApplyResponse, EdgeCtrlError> {
        let body = serde_json::to_value(req).map_err(|e| EdgeCtrlError::InvalidInput(e.to_string()))?;
        self.send_json(reqwest::Method::POST, "/api/v1/config/apply", request_id, Some(body))
            .await
    }

    /// `GET /api/v1/runtime/status`
    pub async fn runtime_status(&self) -> Result<RuntimeStatusResponse, EdgeCtrlError> {
        self.send_json(reqwest::Method::GET, "/api/v1/runtime/status", None, None)
            .await
    }

    /// `POST /api/v1/points/write`
    pub async fn write_point(
        &self,
        req: &PointWriteRequest,
        request_id: Option<&str>,
    ) -> Result<PointWriteResponse, EdgeCtrlError> {
        let body = serde_json::to_value(req).map_err(|e| EdgeCtrlError::InvalidInput(e.to_string()))?;
        self.send_json(reqwest::Method::POST, "/api/v1/points/write", request_id, Some(body))
            .await
    }

    /// `POST /api/v1/tasks`（任务创建幂等，task_id 由平台生成）
    pub async fn create_task(&self, req: &CreateTaskRequest) -> Result<EdgeTaskResponse, EdgeCtrlError> {
        let body = serde_json::to_value(req).map_err(|e| EdgeCtrlError::InvalidInput(e.to_string()))?;
        self.send_json(
            reqwest::Method::POST,
            "/api/v1/tasks",
            Some(req.task_id.as_str()),
            Some(body),
        )
        .await
    }

    /// `POST /api/v1/tasks/{taskId}/cancel`
    pub async fn cancel_task(&self, task_id: &str) -> Result<EdgeTaskResponse, EdgeCtrlError> {
        let path = format!("/api/v1/tasks/{}/cancel", task_id);
        self.send_json(reqwest::Method::POST, &path, Some(task_id), Some(Value::Null))
            .await
    }

    /// `GET /api/v1/opcua/tree`
    pub async fn opcua_tree(
        &self,
        parent_id: Option<&str>,
        depth: Option<i32>,
    ) -> Result<OpcUaTreeResponse, EdgeCtrlError> {
        let mut path = String::from("/api/v1/opcua/tree");
        let mut qs: Vec<String> = Vec::new();
        if let Some(p) = parent_id {
            qs.push(format!("parent_id={}", p));
        }
        if let Some(d) = depth {
            qs.push(format!("depth={}", d));
        }
        if !qs.is_empty() {
            path.push('?');
            path.push_str(&qs.join("&"));
        }
        self.send_json(reqwest::Method::GET, &path, None, None).await
    }

    /// `POST /api/v1/opcua/nodes`
    pub async fn create_opcua_node(
        &self,
        input: &OpcUaNodeInput,
        request_id: Option<&str>,
    ) -> Result<OpcUaNodeView, EdgeCtrlError> {
        let body = serde_json::to_value(input).map_err(|e| EdgeCtrlError::InvalidInput(e.to_string()))?;
        self.send_json(reqwest::Method::POST, "/api/v1/opcua/nodes", request_id, Some(body))
            .await
    }

    /// `POST /api/v1/opcua/mappings`
    pub async fn create_opcua_mapping(
        &self,
        input: &OpcUaMappingInput,
        request_id: Option<&str>,
    ) -> Result<Value, EdgeCtrlError> {
        let body = serde_json::to_value(input).map_err(|e| EdgeCtrlError::InvalidInput(e.to_string()))?;
        self.send_json(reqwest::Method::POST, "/api/v1/opcua/mappings", request_id, Some(body))
            .await
    }

    /// `POST /api/v1/opcua/browse`（远程 OPC UA 浏览，HTTP 分页基线）
    pub async fn browse_remote(&self, req: &OpcUaBrowseRequest) -> Result<Value, EdgeCtrlError> {
        let body = serde_json::to_value(req).map_err(|e| EdgeCtrlError::InvalidInput(e.to_string()))?;
        self.send_json(reqwest::Method::POST, "/api/v1/opcua/browse", None, Some(body))
            .await
    }

    /// `PUT /api/v1/opcua/nodes/{id}`
    pub async fn update_opcua_node(
        &self,
        id: &str,
        input: &OpcUaNodeInput,
        request_id: Option<&str>,
    ) -> Result<OpcUaNodeView, EdgeCtrlError> {
        let body = serde_json::to_value(input).map_err(|e| EdgeCtrlError::InvalidInput(e.to_string()))?;
        let path = format!("/api/v1/opcua/nodes/{}", id);
        self.send_json(reqwest::Method::PUT, &path, request_id, Some(body)).await
    }

    /// `DELETE /api/v1/opcua/nodes/{id}`
    pub async fn delete_opcua_node(
        &self,
        id: &str,
        request_id: Option<&str>,
    ) -> Result<Value, EdgeCtrlError> {
        let path = format!("/api/v1/opcua/nodes/{}", id);
        self.send_json(reqwest::Method::DELETE, &path, request_id, None).await
    }

    /// `GET /api/v1/opcua/mappings`
    pub async fn list_opcua_mappings(
        &self,
        node_id: Option<&str>,
        point_external_id: Option<&str>,
    ) -> Result<Value, EdgeCtrlError> {
        let mut qs: Vec<String> = Vec::new();
        if let Some(v) = node_id { qs.push(format!("node_id={}", v)); }
        if let Some(v) = point_external_id { qs.push(format!("point_external_id={}", v)); }
        let path = if qs.is_empty() { "/api/v1/opcua/mappings".to_string() } else { format!("/api/v1/opcua/mappings?{}", qs.join("&")) };
        self.send_json(reqwest::Method::GET, &path, None, None).await
    }

    /// `PUT /api/v1/opcua/mappings/{id}`
    pub async fn update_opcua_mapping(
        &self,
        id: &str,
        input: &OpcUaMappingInput,
        request_id: Option<&str>,
    ) -> Result<Value, EdgeCtrlError> {
        let body = serde_json::to_value(input).map_err(|e| EdgeCtrlError::InvalidInput(e.to_string()))?;
        let path = format!("/api/v1/opcua/mappings/{}", id);
        self.send_json(reqwest::Method::PUT, &path, request_id, Some(body)).await
    }

    /// `DELETE /api/v1/opcua/mappings/{id}`
    pub async fn delete_opcua_mapping(
        &self,
        id: &str,
        request_id: Option<&str>,
    ) -> Result<Value, EdgeCtrlError> {
        let path = format!("/api/v1/opcua/mappings/{}", id);
        self.send_json(reqwest::Method::DELETE, &path, request_id, None).await
    }

    /// `GET /api/v1/opcua/export`（灾备导出）
    pub async fn opcua_export(&self) -> Result<Value, EdgeCtrlError> {
        self.send_json(reqwest::Method::GET, "/api/v1/opcua/export", None, None).await
    }

    /// `POST /api/v1/opcua/import`（灾备恢复）
    pub async fn opcua_import(
        &self,
        tree: Value,
        request_id: Option<&str>,
    ) -> Result<Value, EdgeCtrlError> {
        self.send_json(reqwest::Method::POST, "/api/v1/opcua/import", request_id, Some(tree)).await
    }}