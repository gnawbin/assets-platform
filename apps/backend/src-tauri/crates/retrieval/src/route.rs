//! 路由引擎：确定性决策 + 计划哈希。
//!
//! `RouteEngine::plan()` 是**纯函数**：只吃 [`RouteSignal`]，不读时钟、不读配置中心、
//! 不做 IO；同一输入连续 1000 次调用序列化结果逐字节一致（设计文档 §4.5）。
//!
//! 决策表严格按设计文档 §4.3 的顺序短路求值，**顺序不可调整**——例如
//! 「冷启动保护」必须早于「意图判定」，否则新租户会拿到空图通道。

use serde::Serialize;

use crate::error::RetrievalResult;
use crate::policy::{DEFAULT_MIN_TRUST, Intent, RetrievalPolicy, VECTOR_OVERSAMPLE, VECTOR_WEIGHT};
use crate::types::{
    Budget, FusionKind, LaneKind, LaneSpec, QueryFilters, RouteMode, RoutePlan, RouteReason,
    RouteSignal, SeedSource, TrustRerank,
};

/// 路由引擎
#[derive(Debug, Clone)]
pub struct RouteEngine {
    policy: RetrievalPolicy,
}

impl RouteEngine {
    /// 构造引擎（构造期即校验配置，非法配置不会拖到查询时才炸）
    ///
    /// # Errors
    ///
    /// 见 [`RetrievalPolicy::validate`]：配置非法时返回
    /// [`crate::RetrievalError::InvalidConfig`]。
    pub fn new(policy: RetrievalPolicy) -> RetrievalResult<Self> {
        policy.validate()?;
        Ok(Self { policy })
    }

    /// 只读策略（指标 / explain 用）
    #[must_use]
    pub const fn policy(&self) -> &RetrievalPolicy {
        &self.policy
    }

    /// 生成检索计划
    #[must_use]
    pub fn plan(&self, signal: &RouteSignal) -> RoutePlan {
        self.plan_with_override(signal, None)
    }

    /// 生成检索计划，并允许**请求级**覆写模式（S2 灰度排障用）
    ///
    /// 优先级：`route_enabled` 总开关 > 请求覆写 > `route_default_mode`。
    /// 总开关关闭时覆写被忽略——`route_disabled_matches_legacy_exactly` 的
    /// 逐字段等价不能因为一条请求参数就破功。
    ///
    /// 覆写只影响 `mode` / `lanes` / `trust`，因此**会改变 `plan_hash`**（缓存 key
    /// 随之变化），`reasons` 里记录 `ExplicitMode` 以便归因。
    #[must_use]
    pub fn plan_with_override(
        &self,
        signal: &RouteSignal,
        requested: Option<RouteMode>,
    ) -> RoutePlan {
        let mut reasons: Vec<RouteReason> = Vec::new();
        let filters = merge_filters(&signal.filters, &signal.modality, signal);
        if !signal.modality.is_empty() {
            reasons.push(RouteReason::ModalityFilter {
                kinds: signal.modality.clone(),
            });
        }

        let (mode, lanes, trust) = self.decide(signal, &mut reasons, requested);
        let budget = clamp_budget(signal.budget, signal.top_k);

        RoutePlan {
            mode,
            lanes,
            fusion: FusionKind::Rrf {
                k: self.policy.rrf_k,
            },
            trust,
            filters,
            budget,
            policy_version: self.policy.policy_version.clone(),
            reasons,
        }
    }

    /// 决策表（§4.3），返回 `(模式, 通道, 信任参数)`
    fn decide(
        &self,
        signal: &RouteSignal,
        reasons: &mut Vec<RouteReason>,
        requested: Option<RouteMode>,
    ) -> (RouteMode, Vec<LaneSpec>, Option<TrustRerank>) {
        // 1) 总开关关闭：与改造前完全一致（请求级覆写也不生效）
        if !self.policy.enabled {
            reasons.push(RouteReason::RouteDisabled);
            return (RouteMode::Vector, vec![Self::vector_lane(signal)], None);
        }

        // 2) 请求级覆写：优先于配置的 `route_default_mode`
        if let Some(explicit) = requested {
            reasons.push(RouteReason::ExplicitMode(explicit));
            return self.explicit_lanes(signal, explicit);
        }

        // 3) 显式模式：直接采用（Graph 只有这条路能出现）
        if let Some(explicit) = self.policy.explicit_mode() {
            reasons.push(RouteReason::ExplicitMode(explicit));
            return self.explicit_lanes(signal, explicit);
        }

        // 4) 冷启动保护
        if !self.policy.graph_ready(signal.graph_nodes) {
            reasons.push(RouteReason::GraphColdStart {
                nodes: signal.graph_nodes,
            });
            return (RouteMode::Vector, vec![Self::vector_lane(signal)], None);
        }

        // 5) 延迟预算放不下图通道
        if !self.policy.budget_allows_graph(signal.latency_budget_ms) {
            reasons.push(RouteReason::BudgetGuard);
            return (RouteMode::Vector, vec![Self::vector_lane(signal)], None);
        }

        // 6) 描述型问题：图通道没有增量价值
        if signal.intent == Intent::Descriptive {
            reasons.push(RouteReason::IntentDescriptive);
            return (RouteMode::Vector, vec![Self::vector_lane(signal)], None);
        }

        // 7) 关系型：有锚点从锚点起跳，无锚点从向量 top-N 起跳
        if signal.intent == Intent::Relational {
            reasons.push(RouteReason::IntentRelational);
            let from_anchors = !signal.anchors.is_empty();
            if from_anchors {
                reasons.push(RouteReason::AnchorsFound {
                    count: signal.anchors.len(),
                });
            } else {
                reasons.push(RouteReason::NoAnchorsSeedFromVector);
            }
            return (
                RouteMode::Hybrid,
                vec![
                    Self::vector_lane(signal),
                    self.graph_lane(signal, RouteMode::Hybrid, from_anchors),
                ],
                Some(self.trust_rerank()),
            );
        }

        // 8) 混合意图：图通道增强，seed 优先锚点
        if signal.intent == Intent::Mixed {
            reasons.push(RouteReason::IntentMixed);
            return (
                RouteMode::Hybrid,
                vec![
                    Self::vector_lane(signal),
                    self.graph_lane(signal, RouteMode::Hybrid, !signal.anchors.is_empty()),
                ],
                Some(self.trust_rerank()),
            );
        }

        // 9) 兜底：中性意图 → 单通道
        (RouteMode::Vector, vec![Self::vector_lane(signal)], None)
    }

    /// 向量通道规格（过采样 ×4，对齐 V1.7 §6.3）
    fn vector_lane(signal: &RouteSignal) -> LaneSpec {
        LaneSpec {
            kind: LaneKind::Vector,
            weight: VECTOR_WEIGHT,
            top_k: oversampled_top_k(signal.top_k, VECTOR_OVERSAMPLE),
            oversample: VECTOR_OVERSAMPLE,
            depth: 0,
            seed_from: SeedSource::VectorTopN,
        }
    }

    /// 图通道规格（`top_k * 2`；`Graph` 显式模式用深度上限）
    fn graph_lane(&self, signal: &RouteSignal, mode: RouteMode, from_anchors: bool) -> LaneSpec {
        let depth = if mode == RouteMode::Graph {
            crate::policy::MAX_GRAPH_DEPTH
        } else {
            self.policy.effective_depth()
        };
        let seed_from = if from_anchors || !self.policy.seed_from_vector {
            SeedSource::Anchors
        } else {
            SeedSource::VectorTopN
        };
        LaneSpec {
            kind: LaneKind::Graph,
            weight: self.policy.graph_weight,
            top_k: signal.top_k.saturating_mul(2),
            oversample: 1,
            depth,
            seed_from,
        }
    }

    /// 显式模式的通道组合（配置显式与请求级覆写共用，保证两者完全一致）
    fn explicit_lanes(
        &self,
        signal: &RouteSignal,
        mode: RouteMode,
    ) -> (RouteMode, Vec<LaneSpec>, Option<TrustRerank>) {
        match mode {
            RouteMode::Vector => (RouteMode::Vector, vec![Self::vector_lane(signal)], None),
            RouteMode::Graph => (
                RouteMode::Graph,
                vec![self.graph_lane(signal, RouteMode::Graph, false)],
                Some(self.trust_rerank()),
            ),
            RouteMode::Hybrid => (
                RouteMode::Hybrid,
                vec![
                    Self::vector_lane(signal),
                    self.graph_lane(signal, RouteMode::Hybrid, !signal.anchors.is_empty()),
                ],
                Some(self.trust_rerank()),
            ),
        }
    }

    /// 信任加成参数
    const fn trust_rerank(&self) -> TrustRerank {
        TrustRerank {
            lambda: self.policy.trust_lambda,
            min_trust: DEFAULT_MIN_TRUST,
        }
    }
}

/// 过采样后的召回上限（防溢出）
#[must_use]
pub fn oversampled_top_k(top_k: usize, oversample: u8) -> usize {
    top_k.saturating_mul(usize::from(oversample.max(1)))
}

/// `max_items` 与 `top_k` 取小（§6.6），且至少 1 条
fn clamp_budget(budget: Budget, top_k: usize) -> Budget {
    Budget {
        max_tokens: budget.max_tokens.max(1),
        max_items: budget.max_items.min(top_k.max(1)).max(1),
    }
}

/// 合并下推过滤：模态词 → `source_types`（仅当调用方未显式指定），时间窗 → `start_ms/end_ms`
fn merge_filters(base: &QueryFilters, modality: &[String], signal: &RouteSignal) -> QueryFilters {
    let mut filters = base.clone();
    if filters.source_types.is_empty() && !modality.is_empty() {
        filters.source_types = modality.to_vec();
    }
    if let Some(window) = signal.time_window {
        filters.start_ms = Some(window.start_ms);
        filters.end_ms = Some(window.end_ms);
    }
    filters
}

/// `plan_hash` 参与哈希的字段（`reasons` 刻意排除，§4.6）
#[derive(Serialize)]
struct PlanCore<'a> {
    mode: RouteMode,
    lanes: &'a [LaneSpec],
    fusion: FusionKind,
    trust: Option<TrustRerank>,
    filters: &'a QueryFilters,
    budget: Budget,
    policy_version: &'a str,
}

/// 计划哈希：`FNV-1a 64` 十六进制（16 字符）。
///
/// 只哈希影响检索结果的字段，**不含 `reasons`**（否则改解释文案会让缓存全失效）。
/// 用 FNV 而非 sha256 是刻意的：本 crate 的依赖白名单只有 serde / `serde_json` /
/// thiserror / async-trait（TODO #54），缓存判别不需要密码学强度。
#[must_use]
pub fn plan_hash(plan: &RoutePlan) -> String {
    let core = PlanCore {
        mode: plan.mode,
        lanes: &plan.lanes,
        fusion: plan.fusion,
        trust: plan.trust,
        filters: &plan.filters,
        budget: plan.budget,
        policy_version: &plan.policy_version,
    };
    let json = serde_json::to_string(&core).unwrap_or_default();
    format!("{:016x}", fnv1a64(json.as_bytes()))
}

/// FNV-1a 64 位
fn fnv1a64(bytes: &[u8]) -> u64 {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    bytes.iter().fold(OFFSET, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(PRIME)
    })
}
