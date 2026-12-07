//! 路由解释（`explain`）：把内核产出摊平成前端能直接展示的结构。
//!
//! 只在 `RetrieveParams::explain = true` 时构造——解释是**灰度验收 / 排障**用的，
//! 默认不付序列化与分配成本（S2 的硬约束：打开解释不得改变检索行为）。
//!
//! 口径：
//!
//! - `reasons` 是给人看的中文短句；机器可读形态仍在 `RoutePlan::reasons`，两者由同一份
//!   [`RouteReason`] 派生，不会漂移；
//! - `lanes` 直接复用内核的 [`LaneReport`]（通道耗时 / 命中 / 降级），service 不做二次聚合；
//! - `engine` 记录本次真实执行用的是基线还是路由内核——白名单灰度时同一租户可能前后落在
//!   不同引擎上，不看这一项就无法复盘「为什么这次结果变了」。

use retrieval::{LaneReport, RetrievalOutcome, RouteReason};
use serde::{Deserialize, Serialize};

use super::shadow::EngineKind;

/// 一次检索的路由解释（`explain = true` 时随结果返回）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RouteExplain {
    /// 真实执行的内核：`baseline` / `routed`
    pub engine: String,
    /// 实际模式：`vector` / `graph` / `hybrid`
    pub mode: String,
    /// 计划哈希（= 缓存 key，§4.6）
    pub plan_hash: String,
    /// 词法规则版本（改词表必须升版本，否则历史差异不可归因）
    pub policy_version: String,
    /// 是否降级（图通道无 seed / 空结果 / 报错）
    pub degraded: bool,
    /// 请求总耗时（毫秒）
    pub elapsed_ms: u64,
    /// 融合后相对向量通道名次变化的分片数（单通道恒为 0）
    pub rerank_moved: usize,
    /// 被多通道重复命中而合并的条数
    pub merged: usize,
    /// 被单文档分片上限丢弃的条数
    pub dropped_by_cap: usize,
    /// 被预算丢弃的条数
    pub dropped_by_budget: usize,
    /// 各通道执行报告（顺序与计划一致：vector 在前）
    pub lanes: Vec<LaneReport>,
    /// 可读归因短句（顺序与 `RoutePlan::reasons` 一致）
    pub reasons: Vec<String>,
}

impl RouteExplain {
    /// 从内核产出构造（`engine` 是本次真实执行的引擎）
    #[must_use]
    pub fn of(outcome: &RetrievalOutcome, engine: EngineKind) -> Self {
        Self {
            engine: engine.as_str().to_string(),
            mode: outcome.plan.mode.as_str().to_string(),
            plan_hash: outcome.plan_hash.clone(),
            policy_version: outcome.plan.policy_version.clone(),
            degraded: outcome.degraded,
            elapsed_ms: outcome.elapsed_ms,
            rerank_moved: outcome.rerank_moved,
            merged: outcome.fusion.merged,
            dropped_by_cap: outcome.fusion.dropped_by_cap,
            dropped_by_budget: outcome.fusion.dropped_by_budget,
            lanes: outcome.lanes.clone(),
            reasons: outcome.plan.reasons.iter().map(describe).collect(),
        }
    }
}

/// `RouteReason` → 可读短句（新增变体时这里必须同步，`explain_covers_every_reason` 守护）
#[must_use]
pub fn describe(reason: &RouteReason) -> String {
    match reason {
        RouteReason::RouteDisabled => "总开关关闭，强制单通道（与改造前逐字段一致）".to_string(),
        RouteReason::GraphColdStart { nodes } => {
            format!("图节点数 {nodes} 不足，冷启动保护回落单通道")
        }
        RouteReason::BudgetGuard => "延迟预算放不下图通道，回落单通道".to_string(),
        RouteReason::IntentRelational => "命中关系词，倾向图通道".to_string(),
        RouteReason::IntentDescriptive => "命中描述词，仅向量通道".to_string(),
        RouteReason::IntentMixed => "关系词与描述词同时命中，按关系口径处理".to_string(),
        RouteReason::AnchorsFound { count } => {
            format!("锚点精确命中 {count} 个，图通道由锚点起跳")
        }
        RouteReason::NoAnchorsSeedFromVector => "无锚点，图通道改用向量 TopN 作 seed".to_string(),
        RouteReason::ModalityFilter { kinds } => format!("模态过滤已下推：{}", kinds.join(",")),
        RouteReason::ExplicitMode(mode) => {
            format!("上层显式指定模式：{}", mode.as_str())
        }
    }
}

#[cfg(test)]
mod tests {
    use retrieval::{
        Budget, FusedChunk, FusionKind, FusionOutcome, Intent, LaneKind, LaneSpec, QueryFilters,
        RouteMode, RoutePlan, RouteSignal, SeedSource,
    };

    use super::*;

    fn vector_lane() -> LaneSpec {
        LaneSpec {
            kind: LaneKind::Vector,
            weight: 1.0,
            top_k: 20,
            oversample: 4,
            depth: 1,
            seed_from: SeedSource::Anchors,
        }
    }

    fn outcome(mode: RouteMode) -> RetrievalOutcome {
        RetrievalOutcome {
            plan: RoutePlan {
                mode,
                lanes: vec![vector_lane()],
                fusion: FusionKind::Rrf { k: 60 },
                trust: None,
                filters: QueryFilters::default(),
                budget: Budget::default(),
                policy_version: "v1".to_string(),
                reasons: vec![RouteReason::AnchorsFound { count: 2 }],
            },
            plan_hash: "0123456789abcdef".to_string(),
            chunks: Vec::<FusedChunk>::new(),
            fusion: FusionOutcome {
                chunks: Vec::new(),
                merged: 1,
                dropped_by_cap: 2,
                dropped_by_budget: 1,
            },
            degraded: false,
            lanes: vec![LaneReport {
                kind: LaneKind::Vector,
                top_k: 20,
                hits: 5,
                ms: 7,
                degraded: false,
            }],
            elapsed_ms: 9,
            rerank_moved: 1,
        }
    }

    /// 解释必须逐字段反映内核产出（尤其 `engine` 与各通道耗时）
    #[test]
    fn explain_mirrors_outcome() {
        let baseline = RouteExplain::of(&outcome(RouteMode::Vector), EngineKind::Baseline);
        assert_eq!(baseline.engine, "baseline");
        assert_eq!(baseline.mode, "vector");
        assert_eq!(baseline.plan_hash, "0123456789abcdef");
        assert_eq!(baseline.policy_version, "v1");
        assert!(!baseline.degraded);
        assert_eq!(baseline.elapsed_ms, 9);
        assert_eq!(baseline.rerank_moved, 1);
        assert_eq!(baseline.merged, 1);
        assert_eq!(baseline.dropped_by_cap, 2);
        assert_eq!(baseline.dropped_by_budget, 1);
        assert_eq!(baseline.lanes.len(), 1);
        assert_eq!(baseline.lanes[0].ms, 7);
        assert_eq!(
            baseline.reasons,
            vec!["锚点精确命中 2 个，图通道由锚点起跳"]
        );

        let routed = RouteExplain::of(&outcome(RouteMode::Hybrid), EngineKind::Routed);
        assert_eq!(routed.engine, "routed", "灰度时必须能区分走的是哪个内核");
        assert_eq!(routed.mode, "hybrid");
    }

    /// 解释不参与任何判定：同一产出重复构造必须逐字段一致（可安全重试 / 缓存）
    #[test]
    fn explain_is_deterministic_and_serializable() {
        let first = RouteExplain::of(&outcome(RouteMode::Vector), EngineKind::Routed);
        let again = RouteExplain::of(&outcome(RouteMode::Vector), EngineKind::Routed);
        assert_eq!(first, again);
        assert!(serde_json::to_string(&first).is_ok(), "必须可序列化给前端");
    }

    /// 所有 `RouteReason` 变体都要有中文归因（新增变体忘了写文案会在这里炸）
    #[test]
    fn explain_covers_every_reason() {
        let all = [
            RouteReason::RouteDisabled,
            RouteReason::GraphColdStart { nodes: 0 },
            RouteReason::BudgetGuard,
            RouteReason::IntentRelational,
            RouteReason::IntentDescriptive,
            RouteReason::IntentMixed,
            RouteReason::AnchorsFound { count: 0 },
            RouteReason::NoAnchorsSeedFromVector,
            RouteReason::ModalityFilter {
                kinds: vec!["image".to_string()],
            },
            RouteReason::ExplicitMode(RouteMode::Graph),
        ];
        for reason in all {
            let text = describe(&reason);
            assert!(!text.trim().is_empty(), "{reason:?} 必须有可读文案");
        }

        // 信号类型不进解释，但构造一次以锁定字段名（防未来重构误改）
        let signal = RouteSignal {
            intent: Intent::Neutral,
            anchors: Vec::new(),
            modality: Vec::new(),
            time_window: None,
            filters: QueryFilters::default(),
            budget: Budget::default(),
            graph_nodes: 0,
            graph_edges: 0,
            latency_budget_ms: 800,
            top_k: 5,
        };
        assert_eq!(signal.top_k, 5);
    }
}
