//! 编排：按 `RoutePlan` 调通道 → 融合 → 产出。
//!
//! `HybridRetriever` 是 `service` 侧 `RAGRetriever` 门面的**唯一内核**：门面签名
//! 保持不变，内部把原来的单条 SQL 换成「计划 → 通道 → 融合」（设计文档 §3.5）。
//!
//! 通道调用目前是**串行**的：本 crate 的依赖白名单不含 tokio / futures，并行化
//! 需要 `service` 侧用 `tokio::join!` 包装（R2 阶段优化，不影响正确性）。

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use crate::error::{RetrievalError, RetrievalResult};
use crate::fusion::{self, FusedChunk, FusionOutcome, LaneHits};
use crate::policy::{self, RetrievalPolicy};
use crate::port::{DocChunkPort, GraphCoverage, GraphHits, GraphLane, LaneRequest, VectorLane};
use crate::route::{RouteEngine, plan_hash};
use crate::types::{
    Budget, LaneKind, LaneReport, LaneSpec, NodeId, QueryFilters, RetrievedChunk, RouteMode,
    RoutePlan, RouteSignal, SeedSource, TimeWindow,
};

/// 一次检索请求
#[derive(Debug, Clone)]
pub struct RetrievalQuery {
    /// 查询文本
    pub text: String,
    /// 查询向量（`RAG_USE_VECTOR=false` 时为 `None`）
    pub query_vector: Option<Arc<Vec<f32>>>,
    /// 期望条数
    pub top_k: usize,
    /// 下推过滤
    pub filters: QueryFilters,
    /// 预算
    pub budget: Budget,
    /// 延迟预算（毫秒）
    pub latency_budget_ms: u32,
    /// 锚点（**由 service 用 label 索引校验后注入**，本 crate 不做 IO）
    pub anchors: Vec<NodeId>,
    /// 时间窗（由 service 用媒体时长 / 参考时钟算出）
    pub time_window: Option<TimeWindow>,
    /// 请求级模式覆写（S2 灰度排障用；`None` = 按配置决策）
    ///
    /// 总开关关闭（`policy.enabled = false`）时内核会忽略它，
    /// 见 [`RouteEngine::plan_with_override`]。
    pub explicit_mode: Option<RouteMode>,
}

impl RetrievalQuery {
    /// 最小构造：其余字段取默认（预算 800ms / 4096 token）
    #[must_use]
    pub fn new(text: impl Into<String>, top_k: usize) -> Self {
        Self {
            text: text.into(),
            query_vector: None,
            top_k: top_k.max(1),
            filters: QueryFilters::default(),
            budget: Budget::default(),
            latency_budget_ms: RetrievalPolicy::default().latency_budget_ms,
            anchors: Vec::new(),
            time_window: None,
            explicit_mode: None,
        }
    }

    /// 请求级模式覆写（灰度排障：同一条请求强制 `vector` / `hybrid` 做对照）
    #[must_use]
    pub const fn with_mode(mut self, mode: RouteMode) -> Self {
        self.explicit_mode = Some(mode);
        self
    }

    /// 带查询向量
    #[must_use]
    pub fn with_vector(mut self, vector: Arc<Vec<f32>>) -> Self {
        self.query_vector = Some(vector);
        self
    }

    /// 带下推过滤
    #[must_use]
    pub fn with_filters(mut self, filters: QueryFilters) -> Self {
        self.filters = filters;
        self
    }

    /// 带锚点（内部会排序去重）
    #[must_use]
    pub fn with_anchors(mut self, anchors: Vec<NodeId>) -> Self {
        self.anchors = anchors;
        self
    }
}

/// 一次检索的产出
#[derive(Debug, Clone)]
pub struct RetrievalOutcome {
    /// 实际执行的计划
    pub plan: RoutePlan,
    /// 计划哈希（缓存 key 的第 7 段）
    pub plan_hash: String,
    /// 融合后的分片（= `fusion.chunks`）
    pub chunks: Vec<FusedChunk>,
    /// 融合统计
    pub fusion: FusionOutcome,
    /// 是否发生降级（图通道无 seed / 空结果 / 报错）
    pub degraded: bool,
    /// 各通道执行报告（耗时 / 命中数 / 通道级降级；顺序同计划通道顺序）
    pub lanes: Vec<LaneReport>,
    /// 整次检索耗时（毫秒；通道串行执行，`sum(lanes.ms) ≤ elapsed_ms`）
    pub elapsed_ms: u64,
    /// 融合后相对向量通道名次变化的分片数（单通道恒 0；图通道新增的分片不计入）
    pub rerank_moved: usize,
}

/// 混合检索器
pub struct HybridRetriever {
    engine: RouteEngine,
    vector: Arc<dyn VectorLane>,
    graph: Arc<dyn GraphLane>,
    docs: Arc<dyn DocChunkPort>,
}

impl HybridRetriever {
    /// 组装（构造期校验配置）
    ///
    /// # Errors
    ///
    /// 配置非法时返回 [`RetrievalError::InvalidConfig`]（见 [`RetrievalPolicy::validate`]）。
    pub fn new(
        policy: RetrievalPolicy,
        vector: Arc<dyn VectorLane>,
        graph: Arc<dyn GraphLane>,
        docs: Arc<dyn DocChunkPort>,
    ) -> RetrievalResult<Self> {
        Ok(Self {
            engine: RouteEngine::new(policy)?,
            vector,
            graph,
            docs,
        })
    }

    /// 只读引擎（影子对比 / explain 用）
    #[must_use]
    pub const fn engine(&self) -> &RouteEngine {
        &self.engine
    }

    /// 执行一次检索
    ///
    /// 图通道的所有失败都**不向上冒泡**（Hybrid 下记 `degraded` 继续走单通道，
    /// `Graph` 显式模式下返回空结果），见设计文档 §5.5 降级矩阵。
    ///
    /// # Errors
    ///
    /// - 向量通道（或其下游 RAG 服务）失败 → [`RetrievalError::Lane`]
    /// - 图节点映射到分片时数据库失败 → [`RetrievalError::Lane`]
    /// - `Graph` 显式模式下**计划与通道不一致**：计划里有图通道但实现报错 → 原样返回
    pub async fn retrieve(&self, query: &RetrievalQuery) -> RetrievalResult<RetrievalOutcome> {
        let started = Instant::now();
        let coverage = self.graph.coverage();
        let signal = build_signal(query, &coverage, self.engine.policy());
        let plan = self.engine.plan_with_override(&signal, query.explicit_mode);
        let hash = plan_hash(&plan);
        let mut lane_hits: Vec<LaneHits> = Vec::new();
        let mut lane_reports: Vec<LaneReport> = Vec::new();
        let mut doc_trust: HashMap<i64, f32> = HashMap::new();
        let mut degraded = false;

        // 1) 向量通道（`Graph` 显式模式不跑）
        let vector_chunks = match plan.lane(LaneKind::Vector) {
            Some(spec) if plan.mode != RouteMode::Graph => {
                let lane_started = Instant::now();
                let request = LaneRequest {
                    query: &query.text,
                    query_vector: query.query_vector.clone(),
                    top_k: spec.top_k,
                    oversample: spec.oversample,
                    filters: &plan.filters,
                    budget: plan.budget,
                };
                let chunks = self
                    .vector
                    .search(&request)
                    .await
                    .map_err(|err| RetrievalError::lane("vector", err.to_string()))?;
                lane_reports.push(LaneReport {
                    kind: LaneKind::Vector,
                    top_k: spec.top_k,
                    hits: chunks.len(),
                    ms: elapsed_ms(lane_started),
                    // 向量通道的失败会直接上抛，走到这里必然是正常返回
                    degraded: false,
                });
                lane_hits.push(LaneHits::new(LaneKind::Vector, spec.weight, chunks.clone()));
                chunks
            }
            _ => Vec::new(),
        };

        // 2) 图通道（成功 / 空结果 / 报错三条路径都收敛到「通道结果 + 报告 + 降级标记」）
        if let Some(spec) = plan.lane(LaneKind::Graph) {
            let (graph_hits, report, trust, graph_degraded) = self
                .graph_lane(query, &plan, spec, &signal.anchors, &vector_chunks)
                .await?;
            degraded |= graph_degraded;
            if let Some(hits) = graph_hits {
                lane_hits.push(hits);
            }
            doc_trust.extend(trust);
            lane_reports.push(report);
        }

        // 3) 融合
        let fused = fusion::fuse(
            &lane_hits,
            &plan,
            self.engine.policy().per_doc_chunk_cap,
            &doc_trust,
        );
        let rerank_moved = count_rank_moved(&fused.chunks, &vector_chunks);
        Ok(RetrievalOutcome {
            plan,
            plan_hash: hash,
            chunks: fused.chunks.clone(),
            fusion: fused,
            degraded,
            lanes: lane_reports,
            elapsed_ms: elapsed_ms(started),
            rerank_moved,
        })
    }

    /// 图通道：seed 解析 → 通道查询 → 按 `per_doc_chunk_cap` 展开分片（§5.5 降级矩阵）
    ///
    /// 返回 `(通道结果, 执行报告, doc 信任, 是否降级)`：
    ///
    /// - `Graph` 显式模式下通道报错**原样上抛**（计划与实现不一致要让上层看见）；
    /// - `Hybrid` 下把「无 seed / 空结果 / 报错」收敛成降级标记，绝不打断向量通道的返回。
    async fn graph_lane(
        &self,
        query: &RetrievalQuery,
        plan: &RoutePlan,
        spec: &LaneSpec,
        anchors: &[NodeId],
        vector_chunks: &[RetrievedChunk],
    ) -> RetrievalResult<(Option<LaneHits>, LaneReport, HashMap<i64, f32>, bool)> {
        let lane_started = Instant::now();
        let mut report = LaneReport {
            kind: LaneKind::Graph,
            top_k: spec.top_k,
            hits: 0,
            ms: 0,
            degraded: false,
        };
        let mut doc_trust: HashMap<i64, f32> = HashMap::new();
        let seeds = match spec.seed_from {
            SeedSource::Anchors => anchors.to_vec(),
            SeedSource::VectorTopN => top_docs(vector_chunks, spec.top_k),
        };
        let mut lane_hits = None;
        let degraded;
        if seeds.is_empty() {
            // 没有 seed 就没有图通道：Hybrid 记降级，Graph 返回空
            degraded = plan.mode == RouteMode::Hybrid;
            report.degraded = true;
        } else {
            let request = LaneRequest {
                query: &query.text,
                query_vector: query.query_vector.clone(),
                top_k: spec.top_k,
                oversample: spec.oversample,
                filters: &plan.filters,
                budget: plan.budget,
            };
            match self.graph.search(&request, &seeds, spec.depth).await {
                Ok(hits) if !hits.is_empty() => {
                    let cap = self.engine.policy().per_doc_chunk_cap;
                    for (node, trust, _path) in &hits.nodes {
                        doc_trust.insert(*node, *trust);
                    }
                    let doc_ids = hits.doc_ids(spec.top_k);
                    let fetched = self
                        .docs
                        .chunks_of(&doc_ids, &plan.filters, cap)
                        .await
                        .map_err(|err| RetrievalError::lane("doc_chunk", err.to_string()))?;
                    let graph_chunks = expand_graph_hits(&doc_ids, &hits, &fetched, cap);
                    report.hits = graph_chunks.len();
                    lane_hits = Some(LaneHits::new(LaneKind::Graph, spec.weight, graph_chunks));
                    degraded = false;
                }
                Ok(_) => {
                    // 图空结果：Hybrid 降级，Graph 模式返回空（不报错）
                    degraded = plan.mode == RouteMode::Hybrid;
                    report.degraded = true;
                }
                Err(err) => {
                    if plan.mode == RouteMode::Graph {
                        return Err(err);
                    }
                    degraded = true;
                    report.degraded = true;
                }
            }
        }
        report.ms = elapsed_ms(lane_started);
        Ok((lane_hits, report, doc_trust, degraded))
    }
}

/// 单次耗时（毫秒；`u64::MAX` 兜底而不是截断）
fn elapsed_ms(start: Instant) -> u64 {
    u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX)
}

/// 融合后相对**向量通道**名次变化的分片数
///
/// 只统计两边都有的分片：图通道独有（新增召回）由 `fusion` 的计数体现，
/// 混进来会让「重排」与「新增」两个指标互相污染。
fn count_rank_moved(fused: &[FusedChunk], vector: &[RetrievedChunk]) -> usize {
    let mut position: HashMap<i64, usize> = HashMap::new();
    for (index, chunk) in vector.iter().enumerate() {
        position.entry(chunk.chunk_id).or_insert(index);
    }
    fused
        .iter()
        .enumerate()
        .filter(|(index, chunk)| {
            position
                .get(&chunk.chunk_id)
                .is_some_and(|previous| previous != index)
        })
        .count()
}

/// 把查询 + 图规模整理成路由信号（纯函数）
fn build_signal(
    query: &RetrievalQuery,
    coverage: &GraphCoverage,
    policy: &RetrievalPolicy,
) -> RouteSignal {
    let mut anchors = query.anchors.clone();
    anchors.sort_unstable();
    anchors.dedup();
    RouteSignal {
        intent: policy::classify_intent(&query.text),
        anchors,
        modality: policy::detect_modalities(&query.text),
        time_window: query.time_window,
        filters: query.filters.clone(),
        budget: query.budget,
        graph_nodes: coverage.nodes,
        graph_edges: coverage.edges,
        latency_budget_ms: query.latency_budget_ms.min(policy.latency_budget_ms),
        top_k: query.top_k,
    }
}

/// 向量命中的文档 ID（去重，保序）
fn top_docs(chunks: &[RetrievedChunk], limit: usize) -> Vec<NodeId> {
    let mut docs: Vec<NodeId> = Vec::new();
    for chunk in chunks {
        if docs.len() >= limit.max(1) {
            break;
        }
        if !docs.contains(&chunk.doc_id) {
            docs.push(chunk.doc_id);
        }
    }
    docs
}

/// 图节点 → 分片（§6.5：向量已命中的分片优先，其次按 `chunk_index` 补齐）
fn expand_graph_hits(
    doc_ids: &[NodeId],
    hits: &GraphHits,
    fetched: &[RetrievedChunk],
    cap: usize,
) -> Vec<RetrievedChunk> {
    let mut expanded: Vec<RetrievedChunk> = Vec::new();
    for doc_id in doc_ids {
        let trust = hits.trust_of(*doc_id).unwrap_or(0.0);
        let group: Vec<RetrievedChunk> = fetched
            .iter()
            .filter(|chunk| chunk.doc_id == *doc_id)
            .cloned()
            .collect();
        for mut chunk in fusion::select_doc_chunks(&group, cap) {
            chunk.lane = LaneKind::Graph;
            chunk.trust = trust;
            chunk.similarity = 0.0;
            expanded.push(chunk);
        }
    }
    expanded
}
