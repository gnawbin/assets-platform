//! bpmninja（`engine-core`）的引擎端口实现。
//!
//! 只做「类型翻译」：把引擎键转成字符串、把 `engine_core` 的状态 / 任务类型翻译成
//! `engine` 模块的平台类型。业务规则（审批组、assignee 匹配等）仍在 `workflow_service`。

use async_trait::async_trait;
use engine_core::WorkflowEngine;
use std::collections::HashMap;
use std::sync::Arc;
use uuid::Uuid;

use super::{EngineInstanceState, EngineType, EngineUserTask, WorkflowEnginePort};
use crate::types::map_instance_state;

/// 基于 bpmninja `WorkflowEngine` 的端口实现。
pub struct BpmninjaEnginePort {
    engine: Arc<WorkflowEngine>,
}

impl BpmninjaEnginePort {
    #[must_use]
    pub fn new(engine: Arc<WorkflowEngine>) -> Self {
        Self { engine }
    }

    /// 引擎键 → `Uuid`（bpmninja 内部键类型）
    fn parse_key(reference: &str, label: &str) -> Result<Uuid, String> {
        Uuid::parse_str(reference.trim())
            .map_err(|e| format!("无效的{label}: {reference}（{e}）"))
    }
}

#[async_trait]
impl WorkflowEnginePort for BpmninjaEnginePort {
    fn engine_type(&self) -> EngineType {
        EngineType::Bpmninja
    }

    async fn cancel(&self, instance_ref: &str) -> Result<(), String> {
        let instance_id = Self::parse_key(instance_ref, "引擎实例ID")?;
        self.engine
            .delete_instance(instance_id)
            .await
            .map_err(|e| format!("停止流程实例失败: {e}"))
    }

    async fn get_instance(&self, instance_ref: &str) -> Result<EngineInstanceState, String> {
        let instance_id = Self::parse_key(instance_ref, "引擎实例ID")?;
        let state = self
            .engine
            .get_instance_state(instance_id)
            .await
            .map_err(|e| format!("读取流程实例状态失败: {e}"))?;
        let mapped = map_instance_state(&state);
        let details = self.engine.get_instance_details(instance_id).await.ok();
        let current_node_id = details
            .as_ref()
            .map(|details| details.current_node.clone())
            .filter(|node| !node.is_empty());
        let variables = details.map(|details| details.variables).unwrap_or_default();

        Ok(EngineInstanceState {
            status: mapped.status.to_string(),
            bpmn_status: mapped.bpmn_status.to_string(),
            current_node_id,
            variables,
            // bpmninja 用 CompletedWithError 表达失败，没有 Camunda 的 incident 概念
            incident: None,
        })
    }

    async fn list_user_tasks(&self) -> Result<Vec<EngineUserTask>, String> {
        Ok(self
            .engine
            .get_pending_user_tasks_enriched()
            .await
            .into_iter()
            .map(|task| EngineUserTask {
                task_id: task.task_id.to_string(),
                instance_id: task.instance_id.to_string(),
                node_id: task.node_id,
                assignee: task.assignee,
                business_key: task.business_key,
                created_at: task.created_at,
            })
            .collect())
    }

    async fn complete_user_task(
        &self,
        task_ref: &str,
        variables: HashMap<String, serde_json::Value>,
    ) -> Result<(), String> {
        let task_id = Self::parse_key(task_ref, "审批任务ID")?;
        self.engine
            .complete_user_task(task_id, variables)
            .await
            .map_err(|e| format!("完成审批任务失败: {e}"))
    }
}
