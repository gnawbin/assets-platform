//! 错误类型。
//!
//! 只有「计划非法 / 通道失败」两类需要向上暴露；图通道不可用**不报错**
//! （返回空结果走降级，见设计文档 §5.5 降级矩阵）。

use thiserror::Error;

/// 混合路由检索结果别名
pub type RetrievalResult<T> = Result<T, RetrievalError>;

/// 混合路由检索错误
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum RetrievalError {
    /// 配置非法（如 `route_rrf_k = 0`、`route_graph_weight < 0`）
    #[error("混合路由配置非法：{0}")]
    InvalidConfig(String),

    /// 路由计划非法（如 `Graph` 模式却没有图通道、`top_k = 0`）
    #[error("路由计划非法：{0}")]
    InvalidPlan(String),

    /// 通道调用失败（向量库 / 数据库 / 图内核）
    #[error("{lane} 通道失败：{message}")]
    Lane {
        /// 通道名（`vector` / `graph` / `doc_chunk`）
        lane: &'static str,
        /// 原始错误信息（已 `to_string()`，本 crate 不持有驱动错误类型）
        message: String,
    },

    /// 通道超时（超过 `route_latency_budget_ms`）
    #[error("{lane} 通道超时（>{budget_ms}ms）")]
    Timeout {
        /// 通道名
        lane: &'static str,
        /// 预算毫秒
        budget_ms: u64,
    },

    /// 上游实现尚未就绪（如 R1 阶段的 `NoopGraphLane` 被显式要求召回）
    #[error("{0} 尚未实现")]
    Unimplemented(&'static str),
}

impl RetrievalError {
    /// 构造通道错误（`lane` 只能是常量，避免动态字符串泄漏）
    pub fn lane(lane: &'static str, message: impl Into<String>) -> Self {
        Self::Lane {
            lane,
            message: message.into(),
        }
    }
}
