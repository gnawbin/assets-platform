//! 引擎端口抽象：把 `engine_core` 的类型挡在 `workflow` crate 内部。
//!
//! 设计约束（文档 §1.4 / §6）：
//! - **默认引擎是 bpmninja**，端口只是让「可插拔」在代码上成立，不改默认行为；
//! - Camunda 8 是可选能力，整体挂在 Cargo feature `camunda8`（默认关闭）；
//! - 声明 camunda8 但不可用时**默认回退 bpmninja 并给提示**（D6），`CAMUNDA8_STRICT=true` 才报错。

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use std::collections::HashMap;

#[cfg(feature = "camunda8")]
pub mod camunda8;
pub mod bpmninja;

pub use bpmninja::BpmninjaEnginePort;

/// 执行引擎类型（与 `workflow.engine_type` 列取值一致）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineType {
    Bpmninja,
    Camunda8,
}

impl EngineType {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Bpmninja => "bpmninja",
            Self::Camunda8 => "camunda8",
        }
    }

    /// 反序列化；未知取值报错而不是静默回退（避免拼写错误被吞掉）
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "bpmninja" | "" => Ok(Self::Bpmninja),
            "camunda8" | "zeebe" => Ok(Self::Camunda8),
            other => Err(format!("未知的执行引擎: {other}（仅支持 bpmninja / camunda8）")),
        }
    }
}

/// 引擎 incident（Camunda 8 的 job / userTask 失败态）；bpmninja 侧恒为 `None`
#[derive(Debug, Clone)]
pub struct EngineIncident {
    pub error_type: String,
    pub error_message: String,
    pub retries: Option<i32>,
}

/// 引擎无关的实例运行态（字段口径见文档 §5.4 / §6.2）
#[derive(Debug, Clone)]
pub struct EngineInstanceState {
    /// running / waiting / success / failed / cancelled
    pub status: String,
    /// waiting_user_task / waiting_service_task / …
    pub bpmn_status: String,
    pub current_node_id: Option<String>,
    /// 实例变量（Camunda 8 是带 scope 的变量树，适配器负责拍平）
    pub variables: HashMap<String, serde_json::Value>,
    pub incident: Option<EngineIncident>,
}

/// 引擎无关的待办用户任务
#[derive(Debug, Clone)]
pub struct EngineUserTask {
    pub task_id: String,
    pub instance_id: String,
    pub node_id: String,
    pub assignee: String,
    pub business_key: Option<String>,
    pub created_at: DateTime<Utc>,
}

/// 引擎无关的服务任务（job）
#[derive(Debug, Clone)]
pub struct EngineJob {
    pub id: String,
    pub instance_id: String,
    pub node_id: String,
    pub topic: String,
    pub worker_id: Option<String>,
    /// 锁定时刻的变量快照
    pub variables: HashMap<String, serde_json::Value>,
}

/// 引擎解析结果：声明引擎 → 实际引擎 + 提示
#[derive(Debug, Clone)]
pub struct EngineSelection {
    pub declared: EngineType,
    pub effective: EngineType,
    /// 回退时给用户的提示（D6）
    pub notice: Option<String>,
    /// `CAMUNDA8_STRICT=true` 且不可用时的错误
    pub error: Option<String>,
}

impl EngineSelection {
    #[must_use]
    pub fn is_fallback(&self) -> bool {
        self.declared != self.effective
    }
}

/// 纯函数版：便于单测（不读环境变量 / feature）
///
/// 语义（D6）：
/// - 声明 bpmninja → 直接用 bpmninja；
/// - 声明 camunda8 且可用 → camunda8；
/// - 声明 camunda8 且不可用 → **默认回退 bpmninja + 提示**；`strict` 时改为报错。
#[must_use]
pub fn resolve_engine(
    declared: EngineType,
    camunda8_available: bool,
    strict: bool,
) -> EngineSelection {
    const FALLBACK_NOTICE: &str = "该流程声明使用 Camunda 8，但当前环境未启用该引擎（需要编译 feature `camunda8` 并配置 CAMUNDA8_ENABLED / 连接信息），已回退到 bpmninja 执行。";

    match declared {
        EngineType::Bpmninja => EngineSelection {
            declared,
            effective: EngineType::Bpmninja,
            notice: None,
            error: None,
        },
        EngineType::Camunda8 if camunda8_available => EngineSelection {
            declared,
            effective: EngineType::Camunda8,
            notice: None,
            error: None,
        },
        EngineType::Camunda8 => EngineSelection {
            declared,
            effective: EngineType::Bpmninja,
            notice: (!strict).then(|| FALLBACK_NOTICE.to_string()),
            error: strict.then(|| FALLBACK_NOTICE.to_string()),
        },
    }
}

/// 纯函数版：是否启用 camunda8（feature + 开关 + 连接配置三者都要成立）
#[must_use]
pub fn camunda8_enabled_with(feature: bool, flag: bool, configured: bool) -> bool {
    feature && flag && configured
}

/// 运行期是否启用 camunda8（默认 false，桌面端零影响）
#[must_use]
pub fn camunda8_enabled() -> bool {
    #[cfg(feature = "camunda8")]
    {
        camunda8_enabled_with(
            true,
            env_bool("CAMUNDA8_ENABLED", false),
            camunda8_configured(),
        )
    }
    #[cfg(not(feature = "camunda8"))]
    {
        false
    }
}

/// 是否严格模式（不可用时直接报错而不是回退）
#[must_use]
pub fn camunda8_strict() -> bool {
    env_bool("CAMUNDA8_STRICT", false)
}

// feature 关闭时该函数没有调用点（`camunda8_enabled()` 走常量 false 分支）
#[cfg_attr(not(feature = "camunda8"), allow(dead_code))]
fn camunda8_configured() -> bool {
    std::env::var("CAMUNDA8_REST_URL")
        .map(|value| !value.trim().is_empty())
        .unwrap_or(false)
}

fn env_bool(key: &str, default: bool) -> bool {
    match std::env::var(key) {
        Ok(value) => matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "true" | "1" | "yes" | "on"
        ),
        Err(_) => default,
    }
}

/// 引擎无关的运行/查询契约。
///
/// 只抽象「Camunda 8 也能提供」的语义；bpmninja 私有的 `restore_*` /
/// `deploy_definition(ProcessDefinition)` 等仍留在 `service.rs`（按 `engine_type` 分流）。
#[async_trait]
pub trait WorkflowEnginePort: Send + Sync {
    fn engine_type(&self) -> EngineType;

    /// 取消/终止实例（`instance_ref` 一律字符串，与 `TEXT` 键对齐）
    async fn cancel(&self, instance_ref: &str) -> Result<(), String>;

    /// 读取实例运行态
    async fn get_instance(&self, instance_ref: &str) -> Result<EngineInstanceState, String>;

    /// 全部待办用户任务（平台侧的 assignee / 审批组过滤在 service 层做）
    async fn list_user_tasks(&self) -> Result<Vec<EngineUserTask>, String>;

    /// 完成人工任务
    async fn complete_user_task(
        &self,
        task_ref: &str,
        variables: HashMap<String, serde_json::Value>,
    ) -> Result<(), String>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_type_roundtrips_and_rejects_unknown() {
        assert_eq!(EngineType::parse("bpmninja"), Ok(EngineType::Bpmninja));
        assert_eq!(EngineType::parse("camunda8"), Ok(EngineType::Camunda8));
        assert_eq!(EngineType::parse(""), Ok(EngineType::Bpmninja));
        assert!(EngineType::parse("activiti").is_err());
        assert_eq!(EngineType::Camunda8.as_str(), "camunda8");
    }

    #[test]
    fn resolve_engine_falls_back_by_default() {
        // 默认 bpmninja：不产生任何提示
        let selection = resolve_engine(EngineType::Bpmninja, false, false);
        assert_eq!(selection.effective, EngineType::Bpmninja);
        assert!(selection.notice.is_none());
        assert!(selection.error.is_none());
        assert!(!selection.is_fallback());

        // 声明 camunda8 但不可用 → 回退 + 提示（D6）
        let selection = resolve_engine(EngineType::Camunda8, false, false);
        assert_eq!(selection.effective, EngineType::Bpmninja);
        assert!(selection.is_fallback());
        assert!(selection.notice.is_some());
        assert!(selection.error.is_none());

        // 严格模式 → 报错，不静默回退
        let selection = resolve_engine(EngineType::Camunda8, false, true);
        assert!(selection.error.is_some());

        // 可用时按声明执行
        let selection = resolve_engine(EngineType::Camunda8, true, true);
        assert_eq!(selection.effective, EngineType::Camunda8);
        assert!(selection.error.is_none());
        assert!(!selection.is_fallback());
    }

    #[test]
    fn camunda8_requires_feature_flag_and_config() {
        assert!(!camunda8_enabled_with(false, true, true));
        assert!(!camunda8_enabled_with(true, false, true));
        assert!(!camunda8_enabled_with(true, true, false));
        assert!(camunda8_enabled_with(true, true, true));
    }
}
