//! retrieval：混合路由检索的纯逻辑内核。
//!
//! 本 crate 只负责**决策与融合**，不触碰任何 IO：
//!
//! - [`types`]：`RoutePlan` / `RouteMode` / `LaneSpec` / `RetrievedChunk` / `RouteReason`；
//! - [`policy`]：词法规则（关系词 / 描述词 / 模态词）、`Intent` 判定、`RetrievalPolicy`；
//! - [`route`]：`RouteEngine::plan()`（7 类信号 + 固定顺序短路）与 `plan_hash()`；
//! - [`fusion`]：RRF（k=60）+ doc 级信任加成（λ=0.2）+ `per_doc_chunk_cap` + 预算截断；
//! - [`port`]：`VectorLane` / `GraphLane` / `DocChunkPort` 端口与 `NoopGraphLane`；
//! - [`retrieve`]：`HybridRetriever`，按 plan 编排通道 → 融合 → 产出；
//! - [`error`]：`RetrievalError` 与 `RetrievalResult`。
//!
//! 设计文档：`docs/知识库模块/混合路由（Hybrid Routing）架构设计方案.md`。
//!
//! # 依赖方向
//!
//! `service` / `api` → `retrieval`。本 crate 不反向依赖 `database` / `service` /
//! `api` / `vector` / `trustgraph-lite`，也不引入 `sqlx`、`pgvector`、`moka`、
//! `reqwest`、`opentelemetry`。
//!
//! ```bash
//! cargo test -p retrieval
//! ```
//!
//! # 行为兼容铁律
//!
//! `RetrievalPolicy::enabled = false` 时 [`route::RouteEngine::plan`] 恒定产出
//! `RouteMode::Vector` 单通道计划，且[`fusion`]的 RRF 在单通道下严格单调（
//! `w / (k + rank)`），排序与向量通道原始序**逐条一致**——这是 §12.3 golden test
//! 的数学前提（`tests/fusion_rrf.rs::single_lane_keeps_vector_order` 守护）。

pub mod error;
pub mod fusion;
pub mod policy;
pub mod port;
pub mod retrieve;
pub mod route;
pub mod types;

pub use error::{RetrievalError, RetrievalResult};
pub use fusion::{
    FusedChunk, FusionOutcome, LaneHits, apply_trust_boost, cap_per_doc, estimate_tokens, fuse,
    rrf_fuse, select_doc_chunks, sort_candidates, truncate_by_budget,
};
pub use policy::{
    DEFAULT_MIN_TRUST, DESCRIPTIVE_WORDS, Intent, MAX_GRAPH_DEPTH, MODALITY_RULES,
    RELATIONAL_WORDS, RetrievalPolicy, VECTOR_OVERSAMPLE, VECTOR_WEIGHT, classify_intent,
    detect_anchor_tokens, detect_minute_mark, detect_modalities,
};
pub use port::{
    DocChunkPort, GraphCoverage, GraphHits, GraphLane, LaneRequest, NoopDocChunkPort,
    NoopGraphLane, VectorLane,
};
pub use retrieve::{HybridRetriever, RetrievalOutcome, RetrievalQuery};
pub use route::{RouteEngine, plan_hash};
pub use types::{
    Budget, FusionKind, LaneKind, LaneReport, LaneSpec, NodeId, QueryFilters, RetrievedChunk,
    RouteMode, RoutePlan, RouteReason, RouteSignal, SeedSource, TimeWindow, TrustRerank,
};
