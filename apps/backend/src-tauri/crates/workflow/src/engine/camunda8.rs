//! Camunda 8（Zeebe REST v2）引擎端口实现 —— **可选能力，默认不编译**。
//!
//! 启用方式：
//! ```text
//! cargo build --features camunda8
//! CAMUNDA8_ENABLED=true
//! CAMUNDA8_REST_URL=https://<cluster>/v2        # 自建或 SaaS 的 REST v2 基址
//! CAMUNDA8_CLIENT_ID / CAMUNDA8_CLIENT_SECRET   # SaaS / 开启鉴权时必填
//! CAMUNDA8_TENANT_ID                            # 多租户（8.3+）可选
//! ```
//!
//! 状态：**骨架 + 未联调**（决策 D3：本期不接入集群，只交付可部署的 `.bpmn`）。
//! 因此这里只实现端口约定的 4 个方法，且不做重试 / 限流 / 长轮询；
//! 接入真实集群前必须按目标版本核对端点与字段名。

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;

use super::{EngineInstanceState, EngineType, EngineUserTask, WorkflowEnginePort};

/// 连接配置（全部来自环境变量）
#[derive(Debug, Clone)]
pub struct Camunda8Config {
    pub rest_url: String,
    pub client_id: Option<String>,
    pub client_secret: Option<String>,
    pub tenant_id: Option<String>,
    /// 直接指定 Bearer token（优先级高于 client credentials）
    pub token: Option<String>,
}

impl Camunda8Config {
    #[must_use]
    pub fn from_env() -> Self {
        let env = |key: &str| {
            std::env::var(key)
                .ok()
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty())
        };
        Self {
            rest_url: env("CAMUNDA8_REST_URL").unwrap_or_default(),
            client_id: env("CAMUNDA8_CLIENT_ID"),
            client_secret: env("CAMUNDA8_CLIENT_SECRET"),
            tenant_id: env("CAMUNDA8_TENANT_ID"),
            token: env("CAMUNDA8_TOKEN"),
        }
    }

    #[must_use]
    pub fn is_configured(&self) -> bool {
        !self.rest_url.trim().is_empty()
    }
}

/// 最小 percent-encoding（只保留 RFC 3986 unreserved 字符）
fn url_encode(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(char::from(*byte));
            }
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

/// Camunda 8 端口实现（REST v2）
pub struct Camunda8EnginePort {
    config: Camunda8Config,
    client: Arc<reqwest::Client>,
}

impl Camunda8EnginePort {
    #[must_use]
    pub fn new(config: Camunda8Config) -> Self {
        Self {
            config,
            client: Arc::new(reqwest::Client::new()),
        }
    }

    fn url(&self, path: &str) -> String {
        format!("{}{}", self.config.rest_url.trim_end_matches('/'), path)
    }

    /// 取 Bearer token：优先 `CAMUNDA8_TOKEN`，否则用 client credentials 换 token。
    async fn bearer(&self) -> Result<String, String> {
        if let Some(token) = &self.config.token {
            return Ok(token.clone());
        }
        let (Some(client_id), Some(secret)) = (&self.config.client_id, &self.config.client_secret)
        else {
            return Err(
                "Camunda 8 缺少鉴权配置：请设置 CAMUNDA8_TOKEN 或 CAMUNDA8_CLIENT_ID/SECRET"
                    .to_string(),
            );
        };
        // 自建集群通常在 REST 基址同源下提供 /oauth/token；SaaS 需按实际 issuer 调整。
        // 注意：工作区 reqwest 只开了 json/query/stream，没有 form feature，
        // 因此这里手工拼 x-www-form-urlencoded 请求体。
        let body = format!(
            "grant_type=client_credentials&client_id={}&client_secret={}&audience=zeebe.camunda.io",
            url_encode(client_id),
            url_encode(secret)
        );
        let response = self
            .client
            .post(self.url("/oauth/token"))
            .header(reqwest::header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(body)
            .send()
            .await
            .map_err(|e| format!("请求 Camunda 8 token 失败: {e}"))?;
        if !response.status().is_success() {
            return Err(format!(
                "Camunda 8 token 接口返回 {}",
                response.status().as_u16()
            ));
        }
        let payload: Value = response
            .json()
            .await
            .map_err(|e| format!("解析 Camunda 8 token 响应失败: {e}"))?;
        payload
            .get("access_token")
            .and_then(Value::as_str)
            .map(ToString::to_string)
            .ok_or_else(|| "Camunda 8 token 响应缺少 access_token".to_string())
    }
}

#[async_trait]
impl WorkflowEnginePort for Camunda8EnginePort {
    fn engine_type(&self) -> EngineType {
        EngineType::Camunda8
    }

    async fn cancel(&self, instance_ref: &str) -> Result<(), String> {
        let token = self.bearer().await?;
        let response = self
            .client
            .post(self.url(&format!("/process-instances/{instance_ref}/cancellation")))
            .bearer_auth(token)
            .send()
            .await
            .map_err(|e| format!("取消 Camunda 8 实例失败: {e}"))?;
        if response.status().is_success() {
            Ok(())
        } else {
            Err(format!(
                "取消 Camunda 8 实例 {instance_ref} 返回 {}",
                response.status().as_u16()
            ))
        }
    }

    async fn get_instance(&self, instance_ref: &str) -> Result<EngineInstanceState, String> {
        let token = self.bearer().await?;
        let response = self
            .client
            .get(self.url(&format!("/process-instances/{instance_ref}")))
            .bearer_auth(token)
            .send()
            .await
            .map_err(|e| format!("读取 Camunda 8 实例失败: {e}"))?;
        if !response.status().is_success() {
            return Err(format!(
                "读取 Camunda 8 实例 {instance_ref} 返回 {}",
                response.status().as_u16()
            ));
        }
        let payload: Value = response
            .json()
            .await
            .map_err(|e| format!("解析 Camunda 8 实例响应失败: {e}"))?;

        // 目标版本字段核对项：state / elementId / incident
        let state = payload
            .get("state")
            .and_then(Value::as_str)
            .unwrap_or("ACTIVE");
        let (status, bpmn_status) = match state {
            "COMPLETED" => ("success", "completed"),
            "TERMINATED" => ("cancelled", "cancelled"),
            _ => ("running", "running"),
        };
        let incident = payload
            .get("incident")
            .filter(|value| !value.is_null())
            .map(|value| super::EngineIncident {
                error_type: value
                    .get("errorType")
                    .and_then(Value::as_str)
                    .unwrap_or("UNKNOWN")
                    .to_string(),
                error_message: value
                    .get("errorMessage")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                retries: value
                    .get("retries")
                    .and_then(Value::as_i64)
                    .and_then(|retries| i32::try_from(retries).ok()),
            });

        Ok(EngineInstanceState {
            status: status.to_string(),
            bpmn_status: if incident.is_some() {
                "incident".to_string()
            } else {
                bpmn_status.to_string()
            },
            current_node_id: payload
                .get("elementId")
                .and_then(Value::as_str)
                .map(ToString::to_string),
            // 变量树需单独调用 /variables/search 并按 scope 拍平（本期未实现）
            variables: HashMap::new(),
            incident,
        })
    }

    async fn list_user_tasks(&self) -> Result<Vec<EngineUserTask>, String> {
        let token = self.bearer().await?;
        let mut body = serde_json::json!({ "pageSize": 100 });
        if let Some(tenant) = &self.config.tenant_id {
            body["tenantId"] = Value::String(tenant.clone());
        }
        let response = self
            .client
            .post(self.url("/user-tasks/search"))
            .bearer_auth(token)
            .json(&body)
            .send()
            .await
            .map_err(|e| format!("查询 Camunda 8 待办失败: {e}"))?;
        if !response.status().is_success() {
            return Err(format!(
                "查询 Camunda 8 待办返回 {}",
                response.status().as_u16()
            ));
        }
        let payload: Value = response
            .json()
            .await
            .map_err(|e| format!("解析 Camunda 8 待办响应失败: {e}"))?;
        let items = payload
            .get("items")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();

        Ok(items
            .into_iter()
            .filter_map(|item| {
                let task_id = item.get("userTaskKey")?.as_i64()?.to_string();
                let numeric = |name: &str| {
                    item.get(name)
                        .and_then(Value::as_i64)
                        .map(|value| value.to_string())
                };
                Some(EngineUserTask {
                    task_id,
                    instance_id: numeric("processInstanceKey")?,
                    node_id: item
                        .get("elementId")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    assignee: item
                        .get("assignee")
                        .and_then(Value::as_str)
                        .unwrap_or("unassigned")
                        .to_string(),
                    business_key: item
                        .get("businessKey")
                        .and_then(Value::as_str)
                        .map(ToString::to_string),
                    created_at: item
                        .get("creationDate")
                        .and_then(Value::as_str)
                        .and_then(|raw| DateTime::parse_from_rfc3339(raw).ok())
                        .map_or_else(Utc::now, |value| value.with_timezone(&Utc)),
                })
            })
            .collect())
    }

    async fn complete_user_task(
        &self,
        task_ref: &str,
        variables: HashMap<String, Value>,
    ) -> Result<(), String> {
        let token = self.bearer().await?;
        let body = serde_json::json!({ "variables": variables });
        let response = self
            .client
            .post(self.url(&format!("/user-tasks/{task_ref}/completion")))
            .bearer_auth(token)
            .json(&body)
            .send()
            .await
            .map_err(|e| format!("完成 Camunda 8 待办失败: {e}"))?;
        if response.status().is_success() {
            Ok(())
        } else {
            Err(format!(
                "完成 Camunda 8 待办 {task_ref} 返回 {}",
                response.status().as_u16()
            ))
        }
    }
}

