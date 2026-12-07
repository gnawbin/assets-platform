//! 混合路由在 `service` 侧的装配层。
//!
//! 分工（设计文档 §3.5 / §5.1）：
//!
//! - `retrieval` crate：纯逻辑内核（路由决策、RRF 融合、端口 trait），**无 IO**；
//! - 本模块：IO 适配器 + 门面装配——
//!   [`config::RetrievalSettings`]（配置 → 策略）、
//!   [`vector_lane::LegacyScanLane`]（现状 SQL 复刻）、
//!   [`hydrate::SqlChunkHydrator`]（回表取正文，§5.2.3 第 5 条）、
//!   [`explain::RouteExplain`]（`explain = true` 时的路由解释）、
//!   [`shadow::ShadowProbe`]（影子：只记差异，不影响返回，§11.3）。
//!
//! S2 灰度期间同一个 [`RetrievalService`] 同时持有**两个内核**：
//!
//! - `baseline`：`route_enabled = false` 语义（单通道 + 不限单文档分片），未列入白名单的
//!   租户与「总开关关闭」的默认路径都走它；
//! - `routed`：`route_enabled = true` 语义，白名单命中或总开关开启时走它。
//!
//! 选择只看租户（[`RetrievalSettings::routing_active_for`]），不看请求体；请求级
//! `route_mode` 覆写只在这之后影响计划，且**在基线内核里被忽略**——`route_enabled=false`
//! 的逐字段等价红线不可被请求参数破坏。
//!
//! 对外入口是 [`RetrievalService::retrieve`]（签名与改造前 `RAGRetriever::retrieve`
//! 完全一致）与 [`RetrievalService::retrieve_with_explain`]（多返回一份解释，供灰度复盘）。

pub mod config;
pub mod explain;
pub mod hydrate;
pub mod shadow;
pub mod vector_lane;

use std::sync::Arc;

use database::models::{ChunkResult, RetrieveParams};
use retrieval::{
    Budget, DocChunkPort, GraphLane, HybridRetriever, LaneKind, NoopDocChunkPort, NoopGraphLane,
    QueryFilters, RetrievalOutcome, RetrievalQuery, RouteMode, VectorLane,
};
use serde::{Deserialize, Serialize};

pub use config::{RAG_STORE_DOCUMENT_CHUNK, RAG_STORE_RAG_CHUNK, RetrievalSettings};
pub use explain::{RouteExplain, describe};
pub use hydrate::{HydratedRow, SqlChunkHydrator, assemble, hydrate_sql};
pub use shadow::{
    EngineKind, MAX_SHADOW_INFLIGHT, ResultSnapshot, ShadowDiff, ShadowProbe, compare,
};
pub use vector_lane::{LegacyRow, LegacyScanLane, legacy_sql};

/// 检索结果 + 可选路由解释（[`RetrievalService::retrieve_with_explain`] 的返回体）
///
/// 不派生 `PartialEq`：`ChunkResult`（database 侧 DTO）没有实现，测试用序列化比对。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RetrievalResponse {
    /// 检索结果（与 [`RetrievalService::retrieve`] 的返回逐字段一致）
    pub results: Vec<ChunkResult>,
    /// `RetrieveParams::explain = true` 时的路由解释，否则 `None`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub explanation: Option<RouteExplain>,
}

impl RetrievalResponse {
    /// 空结果（`top_k <= 0` 短路用）
    #[must_use]
    pub const fn empty() -> Self {
        Self {
            results: Vec::new(),
            explanation: None,
        }
    }
}

/// 检索门面：配置 + 内核（`HybridRetriever`）+ 适配器
///
/// 不持有连接池：`LegacyScanLane` / `SqlChunkHydrator` 每次查询现取
/// `database::get_read_pool()` 与 `database::schema_prefix()`，天然跟随请求级租户。
pub struct RetrievalService {
    settings: RetrievalSettings,
    /// 基线内核（`route_enabled = false` 语义；任何配置下都存在）
    baseline: Arc<HybridRetriever>,
    /// 路由内核（`None` = 总开关关且白名单为空，此时全量走基线）
    routed: Option<Arc<HybridRetriever>>,
    /// 影子探针（仅 `route_shadow_enabled=true` **且**总开关关闭时装配）
    shadow: Option<Arc<ShadowProbe>>,
}

impl RetrievalService {
    /// 按配置组装（构造期校验配置，非法配置不拖到查询时才炸）
    ///
    /// R1/R2 阶段图通道与文档分片端口都是 `Noop`：图通道永远空 → `Hybrid` 计划自动降级为
    /// 单通道（且 `route_enabled=false` 时根本不产生图通道），符合设计文档 §5.5 降级矩阵。
    ///
    /// # Errors
    ///
    /// 配置越界 / 枚举非法时返回可读错误串。
    pub fn from_settings(settings: RetrievalSettings) -> Result<Self, String> {
        Self::with_lanes(
            settings,
            Arc::new(LegacyScanLane::new()),
            Arc::new(NoopGraphLane::new()),
            Arc::new(NoopDocChunkPort::new()),
        )
    }

    /// 用给定通道装配（R3 的真实图通道 / 单测替身从这里注入）
    ///
    /// 影子探针与真实内核**共用**同一批通道实例（`Arc` 共享）：`LegacyScanLane` 无状态，
    /// 连接池与 schema 每次查询现取，所以影子与真实请求必然看向同一个租户。
    ///
    /// # Errors
    ///
    /// 同 [`Self::from_settings`]；影子策略非法时同样 fail-fast。
    pub fn with_lanes(
        settings: RetrievalSettings,
        vector: Arc<dyn VectorLane>,
        graph: Arc<dyn GraphLane>,
        docs: Arc<dyn DocChunkPort>,
    ) -> Result<Self, String> {
        let baseline = Arc::new(
            HybridRetriever::new(
                settings.to_baseline_policy()?,
                Arc::clone(&vector),
                Arc::clone(&graph),
                Arc::clone(&docs),
            )
            .map_err(|err| err.to_string())?,
        );

        // 路由内核只在真的可能被选中时构造：默认配置（总开关关 + 空白名单 + 无影子）
        // 不多付一份开销；S1 影子也要它（影子跑的就是路由内核）
        let needs_routed = settings.route_enabled
            || !settings.route_allowlist.is_empty()
            || settings.shadow_active();
        let routed = if needs_routed {
            Some(Arc::new(
                HybridRetriever::new(
                    settings.to_routed_policy()?,
                    Arc::clone(&vector),
                    Arc::clone(&graph),
                    Arc::clone(&docs),
                )
                .map_err(|err| err.to_string())?,
            ))
        } else {
            None
        };

        // 影子：**复用**真实内核实例（`Arc` 共享），保证影子与真实请求看到完全一致的
        // 策略与租户；方向由 `run` 按本次真实引擎取反面（§11.3 S1 前瞻 / S2 反向）
        let shadow = match (&routed, settings.shadow_active()) {
            (Some(routed), true) => Some(Arc::new(ShadowProbe::new(
                Arc::clone(&baseline),
                Arc::clone(routed),
                settings.route_latency_budget_ms,
            ))),
            _ => None,
        };

        Ok(Self {
            settings,
            baseline,
            routed,
            shadow,
        })
    }

    /// 从环境变量组装（`[rag]` 段经 `bootstrap::config::apply_table` 映射而来）
    ///
    /// # Errors
    ///
    /// 同 [`Self::from_settings`]。
    pub fn from_env() -> Result<Self, String> {
        Self::from_settings(RetrievalSettings::from_env()?)
    }

    /// 只读配置（explain / 指标用）
    #[must_use]
    pub const fn settings(&self) -> &RetrievalSettings {
        &self.settings
    }

    /// 基线内核（`route_enabled=false` 语义）
    #[must_use]
    pub fn baseline(&self) -> &HybridRetriever {
        self.baseline.as_ref()
    }

    /// 路由内核（`None` = 总开关关且白名单为空且无影子）
    #[must_use]
    pub fn routed(&self) -> Option<&HybridRetriever> {
        self.routed.as_deref()
    }

    /// 按租户选出本次执行的内核（白名单 / 总开关）
    ///
    /// 这是 S2 白名单的唯一分发点：同一进程里两个内核并存，切换只看当前 schema。
    #[must_use]
    pub fn select(&self, schema: &str) -> (&HybridRetriever, EngineKind) {
        match &self.routed {
            Some(routed) if self.settings.routing_active_for(schema) => {
                (routed.as_ref(), EngineKind::Routed)
            }
            _ => (self.baseline.as_ref(), EngineKind::Baseline),
        }
    }

    /// 影子探针（`None` = 未开启，或总开关已开时无对比价值）
    #[must_use]
    pub fn shadow(&self) -> Option<&ShadowProbe> {
        self.shadow.as_deref()
    }

    /// 执行检索（签名与改造前 `RAGRetriever::retrieve` 一致）
    ///
    /// 流程：`RetrieveParams` → [`RetrievalQuery`] → 内核（计划 → 通道 → 融合）→ 回表 →
    /// `Vec<ChunkResult>`。
    ///
    /// 与改造前的**已知差异**（均不影响 `route_enabled=false` 的正常路径）：
    ///
    /// - `min_similarity` 改造前**未生效**（SQL 里没有该谓词），这里同样不生效，
    ///   保持逐字段一致；真实向量通道上线时（R2/R5）才启用；
    /// - `top_k <= 0` 直接返回空（改造前是 `LIMIT 0`，等价；负数改造前会被 PG 拒绝，
    ///   这里提前短路，避免把非法参数透传到数据库）；
    /// - 错误文案由 `sqlx::Error` 换成 `RetrievalError` 的中文描述（返回类型仍是 `String`）。
    ///
    /// # Errors
    ///
    /// 向量通道或回表失败时返回中文错误串（与改造前 `Result<_, String>` 同口径）。
    pub async fn retrieve(&self, params: &RetrieveParams) -> Result<Vec<ChunkResult>, String> {
        Ok(self.retrieve_with_explain(params).await?.results)
    }

    /// 执行检索，并按 `RetrieveParams::explain` 附带路由解释
    ///
    /// `explain = false`（默认）时与 [`Self::retrieve`] 逐字段一致，只是多返回一层
    /// `RetrievalResponse`；`explain = true` 时多构造一份 [`RouteExplain`]（只读快照，
    /// 不改变计划、不改变结果）。
    ///
    /// # Errors
    ///
    /// 同 [`Self::retrieve`]；`route_mode` 非法时额外 fail-fast（不静默忽略——否则
    /// 运维做对照实验会以为覆写生效了）。
    pub async fn retrieve_with_explain(
        &self,
        params: &RetrieveParams,
    ) -> Result<RetrievalResponse, String> {
        if params.top_k <= 0 {
            return Ok(RetrievalResponse::empty());
        }
        // 先校验用户输入，再选内核：非法值不能因为「这次走了基线」就被吞掉
        let requested = parse_requested_mode(params)?;

        let schema = database::current_schema_name();
        let (retriever, engine) = self.select(&schema);
        let routed = engine == EngineKind::Routed;
        if requested.is_some() && !routed {
            // 归因需要：基线内核会忽略覆写，但日志里要能看出「上层要过什么」。
            // 覆写本身由 `build_query` 按 `routed` 决定是否带进查询，这里不再改写。
            tracing::debug!(
                schema,
                route_mode = requested.map(RouteMode::as_str).unwrap_or("auto"),
                "基线内核忽略请求级 route_mode 覆写"
            );
        }
        let query = build_query(&self.settings, params, routed);

        let outcome = retriever
            .retrieve(&query)
            .await
            .map_err(|err| err.to_string())?;
        log_retrieval(&schema, engine, &outcome);

        let results = SqlChunkHydrator::new().hydrate(&outcome.chunks).await?;

        // 影子（§11.3）：结果已算好、属于本次返回，影子只是**旁路**再看一眼；
        // `run` 立即返回（后台任务），失败 / 超时只记日志，绝不改变这里的结果
        if let Some(probe) = &self.shadow {
            let shadow_routed = engine.opposite() == EngineKind::Routed;
            probe
                .run(
                    engine,
                    schema,
                    build_shadow_query(&self.settings, params, shadow_routed),
                    ResultSnapshot::of(&outcome),
                )
                .await;
        }

        let explanation = params.explain.then(|| RouteExplain::of(&outcome, engine));
        Ok(RetrievalResponse {
            results,
            explanation,
        })
    }
}

/// `RetrieveParams` → 内核查询（纯函数：不触库、不读时钟，便于单测）
///
/// `top_k <= 0` 由调用方提前短路；这里按至少 1 条归一。
///
/// `routed` = 该租户本次是否走路由内核（[`RetrievalService::select`] 的结果），决定两件事：
///
/// - 预算口径（基线不做 token 截断，见 [`RetrievalSettings::budget_for`]）；
/// - 请求级 `route_mode` 覆写是否生效。基线内核自己也会忽略覆写（`enabled=false` 的
///   优先级红线），这里不写是为了让 `plan_hash` 与改造前逐字节一致。
#[must_use]
pub fn build_query(
    settings: &RetrievalSettings,
    params: &RetrieveParams,
    routed: bool,
) -> RetrievalQuery {
    let top_k = usize::try_from(params.top_k).unwrap_or(1).max(1);
    let filters = QueryFilters {
        tree_node_id: params.bind_tree_node_id,
        okf_type: params.okf_type_filter.clone(),
        ..QueryFilters::default()
    };
    let explicit_mode = if routed {
        params.route_mode.as_deref().and_then(RouteMode::parse)
    } else {
        None
    };
    RetrievalQuery {
        text: params.question.clone(),
        // R1 阶段没有 embedding 调用方：`LegacyScanLane` 也不需要查询向量
        query_vector: None,
        top_k,
        filters,
        budget: settings.budget_for(routed, params.max_tokens, top_k),
        latency_budget_ms: settings.route_latency_budget_ms,
        anchors: Vec::new(),
        time_window: None,
        explicit_mode,
    }
}

/// 影子查询：与 [`build_query`] 同源，但预算按「开启路由后」的口径
///
/// 基线预算会把 `max_tokens` 抬到 `i32::MAX`（R1 兼容要求），影子若照抄就永远
/// 看不到预算截断的差异，所以这里用调用方给的真实 `max_tokens`（至少 1）；
/// `routed` 指**影子内核**是不是路由内核（真实执行的反面）。
#[must_use]
pub fn build_shadow_query(
    settings: &RetrievalSettings,
    params: &RetrieveParams,
    routed: bool,
) -> RetrievalQuery {
    let mut query = build_query(settings, params, routed);
    query.budget = Budget {
        max_tokens: params.max_tokens.max(1),
        max_items: query.top_k,
    };
    query
}

/// 解析请求级覆写（空 / `None` = 不覆写）
///
/// 非法值 fail-fast：调用方在做 A/B 对照，静默回落会让他误以为覆写生效。
fn parse_requested_mode(params: &RetrieveParams) -> Result<Option<RouteMode>, String> {
    let Some(raw) = params
        .route_mode
        .as_deref()
        .map(str::trim)
        .filter(|raw| !raw.is_empty())
    else {
        return Ok(None);
    };
    RouteMode::parse(raw)
        .map(Some)
        .ok_or_else(|| format!("route_mode 只能是 vector / graph / hybrid，当前 {raw}"))
}

/// 结构化指标日志（§11.1：`rag_retrieve_total` / `rag_lane_latency_ms` /
/// `rag_rerank_moved_total` / `rag_truncated_total`）
///
/// 仓库当前只有 OTel `tracer`、没有 meter 抽象，因此指标以日志字段输出；
/// 接入 meter 时只改这一个函数（与 [`ShadowDiff::emit`] 同一套约定）。
fn log_retrieval(schema: &str, engine: EngineKind, outcome: &RetrievalOutcome) {
    let lane_ms = |kind: LaneKind| -> u64 {
        outcome
            .lanes
            .iter()
            .find(|lane| lane.kind == kind)
            .map_or(0, |lane| lane.ms)
    };
    tracing::info!(
        target: "rag::retrieve",
        schema,
        engine = engine.as_str(),
        route_mode = outcome.plan.mode.as_str(),
        plan_hash = %outcome.plan_hash,
        rag_retrieve_total = 1,
        rag_lane_latency_ms_vector = lane_ms(LaneKind::Vector),
        rag_lane_latency_ms_graph = lane_ms(LaneKind::Graph),
        rag_rerank_moved_total = outcome.rerank_moved,
        rag_truncated_total = outcome.fusion.dropped_by_cap + outcome.fusion.dropped_by_budget,
        truncated_by_cap = outcome.fusion.dropped_by_cap,
        truncated_by_budget = outcome.fusion.dropped_by_budget,
        degraded = outcome.degraded,
        elapsed_ms = outcome.elapsed_ms,
        fused = outcome.fusion.chunks.len(),
        "RAG 检索指标"
    );
    if outcome.degraded {
        tracing::warn!(
            target: "rag::retrieve",
            schema,
            plan_hash = %outcome.plan_hash,
            mode = outcome.plan.mode.as_str(),
            reasons = ?outcome.plan.reasons,
            "混合路由降级为单通道"
        );
    }
}

/// 便捷构造：按当前环境变量装配一个门面（每次调用重新读配置）
///
/// 不做进程内单例：配置读取与策略构造都是纯 CPU 的微秒级操作，单例反而让
/// 集成测试无法在不改环境变量的前提下切换配置；R2 引入图缓存后再引入带状态的
/// 单例（届时缓存必须按 schema 分片，见设计文档 §5.3.2）。
///
/// # Errors
///
/// 同 [`RetrievalService::from_env`]。
pub fn hybrid() -> Result<RetrievalService, String> {
    RetrievalService::from_env()
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use retrieval::{LaneRequest, RetrievalResult, RetrievedChunk, VectorLane};

    use super::*;

    /// 用内存行模拟 `document_chunk`：`LIMIT $3` 语义 = 取前 `top_k` 行（`ORDER BY dc.id`）
    struct FakeScanLane {
        rows: Vec<LegacyRow>,
    }

    #[async_trait]
    impl VectorLane for FakeScanLane {
        async fn search(&self, req: &LaneRequest<'_>) -> RetrievalResult<Vec<RetrievedChunk>> {
            Ok(self
                .rows
                .iter()
                .take(req.top_k)
                .map(LegacyRow::to_chunk)
                .collect())
        }
    }

    /// 不触库的整条链路：查询构造 → 计划 → 通道 → 融合 → 回表装配
    async fn run(
        settings: &RetrievalSettings,
        rows: Vec<LegacyRow>,
        params: &RetrieveParams,
    ) -> Vec<ChunkResult> {
        let retriever = HybridRetriever::new(
            settings.to_policy().expect("配置应合法"),
            Arc::new(FakeScanLane { rows }),
            Arc::new(NoopGraphLane::new()),
            Arc::new(NoopDocChunkPort::new()),
        )
        .expect("内核应构造成功");
        let outcome = retriever
            .retrieve(&build_query(
                settings,
                params,
                !settings.is_legacy_baseline(),
            ))
            .await
            .expect("检索应成功");
        let hydrated = outcome
            .chunks
            .iter()
            .map(|chunk| HydratedRow {
                id: chunk.chunk_id,
                chunk_text: format!("正文{}", chunk.chunk_id),
                chunk_index: chunk.chunk_index,
                title: format!("标题{}", chunk.chunk_id),
                okf_type: "contract".to_string(),
                asset_id: chunk.asset_id,
                token_count: Some(7),
            })
            .collect();
        let (results, missing) = assemble(&outcome.chunks, hydrated);
        assert_eq!(missing, 0, "测试夹具不应出现回表缺失");
        results
    }

    /// 改造前实现的等价物：`ORDER BY dc.id LIMIT top_k` + 逐字段映射
    fn legacy_expected(rows: &[LegacyRow], top_k: i32) -> Vec<ChunkResult> {
        rows.iter()
            .take(usize::try_from(top_k).unwrap_or(0))
            .map(|row| ChunkResult {
                chunk_id: row.id,
                chunk_text: format!("正文{}", row.id),
                chunk_index: row.chunk_index,
                title: format!("标题{}", row.id),
                okf_type: "contract".to_string(),
                asset_id: row.asset_id,
                similarity: row.similarity.unwrap_or(0.0),
                token_count: row.token_count.unwrap_or(0),
            })
            .collect()
    }

    fn row(id: i64, asset_id: i64) -> LegacyRow {
        LegacyRow {
            id,
            chunk_text: format!("正文{id}"),
            chunk_index: i32::try_from(id).unwrap_or(0),
            title: format!("标题{id}"),
            okf_type: "contract".to_string(),
            asset_id,
            token_count: Some(7),
            similarity: Some(0.0),
        }
    }

    fn params(top_k: i32, max_tokens: i32) -> RetrieveParams {
        RetrieveParams {
            question: "合同的违约条款".to_string(),
            bind_tree_node_id: None,
            top_k,
            max_tokens,
            okf_type_filter: Some("contract".to_string()),
            min_similarity: 0.5,
            ..RetrieveParams::default()
        }
    }

    /// golden：`route_enabled=false` 时输出与改造前逐字段一致——
    /// 即使 `max_tokens` 小到只够 1 条（改造前也没有 token 截断）
    #[tokio::test]
    async fn route_disabled_matches_legacy_exactly() {
        let rows: Vec<LegacyRow> = (1..=12).map(|id| row(id, 100 + id % 3)).collect();
        let settings = RetrievalSettings::default();
        assert!(settings.is_legacy_baseline());

        let results = run(&settings, rows.clone(), &params(5, 8)).await;
        let expected = legacy_expected(&rows, 5);
        assert_eq!(results.len(), expected.len(), "条数必须与 LIMIT top_k 一致");
        for (got, want) in results.iter().zip(expected.iter()) {
            assert_eq!(
                got.chunk_id, want.chunk_id,
                "顺序必须与 ORDER BY dc.id 一致"
            );
            assert_eq!(got.chunk_text, want.chunk_text);
            assert_eq!(got.chunk_index, want.chunk_index);
            assert_eq!(got.title, want.title);
            assert_eq!(got.okf_type, want.okf_type);
            assert_eq!(got.asset_id, want.asset_id);
            assert_eq!(got.similarity, want.similarity, "基线 similarity 恒为 0.0");
            assert_eq!(got.token_count, want.token_count);
        }
    }

    /// 基线不做单文档分片上限：同一资产 4 条分片全都要在
    #[tokio::test]
    async fn route_disabled_ignores_per_doc_cap() {
        let rows: Vec<LegacyRow> = (1..=4).map(|id| row(id, 777)).collect();
        let settings = RetrievalSettings::default();
        let results = run(&settings, rows, &params(4, 0)).await;
        assert_eq!(results.len(), 4, "基线不得因 per_doc_chunk_cap 丢召回");
    }

    /// 打开路由后 cap 生效（同一资产最多 3 条）——证明开关确实改变行为，
    /// 而不是两条路径殊途同归
    #[tokio::test]
    async fn route_enabled_applies_per_doc_cap() {
        let rows: Vec<LegacyRow> = vec![row(1, 777), row(2, 777), row(3, 777), row(4, 777)];
        let settings = RetrievalSettings {
            route_enabled: true,
            route_per_doc_chunk_cap: 3,
            ..RetrievalSettings::default()
        };
        let results = run(&settings, rows, &params(4, 4096)).await;
        assert_eq!(results.len(), 3, "启用路由后同一文档最多 3 条");
        assert_eq!(
            results
                .iter()
                .map(|chunk| chunk.chunk_id)
                .collect::<Vec<_>>(),
            vec![1, 2, 3]
        );
    }

    /// `top_k <= 0` 在触库前短路（改造前是 `LIMIT 0`）
    #[tokio::test]
    async fn non_positive_top_k_short_circuits_without_db() {
        let service = RetrievalService::from_settings(RetrievalSettings::default())
            .expect("默认配置应可构造");
        for top_k in [0, -1] {
            let results = service
                .retrieve(&params(top_k, 4096))
                .await
                .expect("不应触库、不应报错");
            assert!(results.is_empty(), "top_k={top_k} 应返回空");
        }
    }

    /// 查询构造：过滤条件与预算口径（`top_k` 归一、基线不设 token 上限）
    #[test]
    fn build_query_maps_params_and_budget() {
        let settings = RetrievalSettings::default();
        let query = build_query(&settings, &params(6, 100), false);
        assert_eq!(query.text, "合同的违约条款");
        assert_eq!(query.top_k, 6);
        assert_eq!(query.filters.okf_type.as_deref(), Some("contract"));
        assert!(query.filters.tree_node_id.is_none());
        assert_eq!(query.budget.max_items, 6);
        assert_eq!(query.budget.max_tokens, i32::MAX);
        assert!(query.query_vector.is_none());
        assert!(query.explicit_mode.is_none(), "基线不得携带请求级覆写");
        assert_eq!(query.latency_budget_ms, settings.route_latency_budget_ms);

        // 非法 top_k 归一为 1（避免 0 预算 / 0 召回）
        let query = build_query(&settings, &params(0, 100), false);
        assert_eq!(query.top_k, 1);
        assert_eq!(query.budget.max_items, 1);
    }

    /// 请求级覆写只在路由内核里进查询（基线保持 `plan_hash` 与改造前一致）
    #[test]
    fn build_query_carries_override_only_when_routed() {
        let settings = RetrievalSettings::default();
        let mut params = params(5, 4096);
        params.route_mode = Some("Hybrid".to_string());

        assert!(
            build_query(&settings, &params, false)
                .explicit_mode
                .is_none()
        );
        assert_eq!(
            build_query(&settings, &params, true).explicit_mode,
            Some(RouteMode::Hybrid)
        );

        params.route_mode = Some("nonsense".to_string());
        assert!(
            build_query(&settings, &params, true)
                .explicit_mode
                .is_none(),
            "非法值在 `retrieve_with_explain` 里已 fail-fast，这里只做防御性丢弃"
        );
    }

    /// 影子查询：预算用真实 `max_tokens`（基线会把它抬到 `i32::MAX`，影子不能照抄）
    #[test]
    fn build_shadow_query_uses_real_budget() {
        let settings = RetrievalSettings::default();
        let baseline = build_query(&settings, &params(6, 128), false);
        assert_eq!(baseline.budget.max_tokens, i32::MAX);

        let shadow = build_shadow_query(&settings, &params(6, 128), true);
        assert_eq!(shadow.budget.max_tokens, 128, "影子必须能看出预算截断");
        assert_eq!(shadow.budget.max_items, 6);
        assert_eq!(shadow.top_k, 6);
        assert_eq!(shadow.filters.okf_type.as_deref(), Some("contract"));
        assert_eq!(shadow.text, baseline.text);

        // 非法 max_tokens 归一为 1（Budget 不允许 0，否则一路都是空结果）
        let shadow = build_shadow_query(&settings, &params(6, 0), true);
        assert_eq!(shadow.budget.max_tokens, 1);
    }

    /// S1 装配：`route_shadow_enabled=true` + 总开关关闭 → 影子探针就位；
    /// 其余组合不装配（避免白跑一次通道查询）
    #[test]
    fn shadow_probe_is_wired_only_for_s1() {
        let s1 = RetrievalService::from_settings(RetrievalSettings {
            route_shadow_enabled: true,
            ..RetrievalSettings::default()
        })
        .expect("S1 配置应可构造");
        let probe = s1.shadow().expect("S1 必须装配影子探针");
        assert_eq!(
            probe.timeout().as_millis(),
            800,
            "影子超时 = route_latency_budget_ms"
        );
        assert_eq!(probe.inflight(), 0);

        let off = RetrievalService::from_settings(RetrievalSettings::default())
            .expect("默认配置应可构造");
        assert!(off.shadow().is_none(), "默认全关：不得有任何影子开销");

        let enabled = RetrievalService::from_settings(RetrievalSettings {
            route_enabled: true,
            route_shadow_enabled: true,
            ..RetrievalSettings::default()
        })
        .expect("路由开启的配置应可构造");
        assert!(enabled.shadow().is_none(), "总开关已开时影子没有对比价值");
    }

    /// S2 白名单：列入的租户走路由内核，其余仍走基线
    #[test]
    fn allowlist_selects_routed_for_listed_schema() {
        let service = RetrievalService::from_settings(RetrievalSettings {
            route_allowlist: vec!["tenant_a".to_string()],
            ..RetrievalSettings::default()
        })
        .expect("白名单配置应可构造");
        assert!(service.routed().is_some(), "白名单非空必须装配路由内核");

        let (kernel, engine) = service.select("tenant_a");
        assert_eq!(engine, EngineKind::Routed);
        assert!(kernel.engine().policy().enabled, "选中的必须是路由内核");

        assert_eq!(
            service.select("TENANT_A").1,
            EngineKind::Routed,
            "白名单大小写不敏感"
        );
    }

    /// 未列入白名单的租户必须仍落在基线内核（召回口径不能被灰度波及）
    #[test]
    fn unlisted_schema_stays_baseline() {
        let service = RetrievalService::from_settings(RetrievalSettings {
            route_allowlist: vec!["tenant_a".to_string()],
            ..RetrievalSettings::default()
        })
        .expect("白名单配置应可构造");

        let (kernel, engine) = service.select("tenant_b");
        assert_eq!(engine, EngineKind::Baseline);
        let policy = kernel.engine().policy();
        assert!(!policy.enabled, "基线内核必须是单通道");
        assert_eq!(
            policy.per_doc_chunk_cap,
            usize::MAX,
            "基线不得因单文档分片上限丢召回"
        );
    }

    /// 清空白名单 = 瞬时回滚：不再装配路由内核，所有租户回到基线
    #[test]
    fn clearing_allowlist_rolls_back() {
        let service = RetrievalService::from_settings(RetrievalSettings::default())
            .expect("默认配置应可构造");
        assert!(service.routed().is_none(), "回滚后不得保留路由内核");
        for schema in ["tenant_a", "tenant_b", "public"] {
            assert_eq!(service.select(schema).1, EngineKind::Baseline);
        }
    }

    /// 影子方向跟着「真实执行」走：白名单租户跑路由 → 影子跑基线；其余反过来
    #[test]
    fn shadow_direction_follows_selection() {
        let service = RetrievalService::from_settings(RetrievalSettings {
            route_allowlist: vec!["tenant_a".to_string()],
            route_shadow_enabled: true,
            ..RetrievalSettings::default()
        })
        .expect("S2 配置应可构造");
        assert!(service.shadow().is_some(), "S2 必须装配反向影子");

        let (_, listened) = service.select("tenant_a");
        let (_, other) = service.select("tenant_b");
        assert_eq!(listened, EngineKind::Routed);
        assert_eq!(other, EngineKind::Baseline);
        assert_eq!(
            listened.opposite(),
            EngineKind::Baseline,
            "名单内影子量基线"
        );
        assert_eq!(other.opposite(), EngineKind::Routed, "名单外影子量路由");
    }

    /// 非法 schema 必须在构造期就被拒绝（白名单会拼进 `schema_prefix()`）
    #[test]
    fn invalid_allowlist_is_rejected() {
        let err = match RetrievalService::from_settings(RetrievalSettings {
            route_allowlist: vec!["tenant-a".to_string()],
            ..RetrievalSettings::default()
        }) {
            Ok(_) => panic!("非法 schema 应被拒绝"),
            Err(err) => err,
        };
        assert!(
            err.contains("route_allowlist"),
            "错误信息应指明配置项：{err}"
        );
    }

    /// `explain` 只在请求时构造；`explain=false` 的返回与 `retrieve` 逐字段一致
    #[tokio::test]
    async fn explain_only_when_requested() {
        let service = RetrievalService::with_lanes(
            RetrievalSettings::default(),
            Arc::new(FakeScanLane { rows: Vec::new() }),
            Arc::new(NoopGraphLane::new()),
            Arc::new(NoopDocChunkPort::new()),
        )
        .expect("内核应构造成功");

        let plain = service
            .retrieve_with_explain(&params(5, 4096))
            .await
            .expect("检索应成功");
        assert!(plain.explanation.is_none(), "默认不得构造解释");
        assert!(plain.results.is_empty(), "空通道不应产出结果");

        let asked = RetrieveParams {
            explain: true,
            ..params(5, 4096)
        };
        let explained = service
            .retrieve_with_explain(&asked)
            .await
            .expect("检索应成功");
        let explain = explained.explanation.expect("explain=true 必须带解释");
        assert_eq!(explain.engine, "baseline");
        assert_eq!(explain.mode, "vector");
        assert_eq!(explain.lanes.len(), 1, "单通道只有一份通道报告");
        assert!(
            explain
                .reasons
                .iter()
                .any(|reason| reason.contains("总开关关闭")),
            "基线归因缺失：{:?}",
            explain.reasons
        );

        // `retrieve` 的返回不受 `explain` 影响（同一个服务、同一份参数）
        let plain_results = service.retrieve(&asked).await.expect("检索应成功");
        assert_eq!(
            serde_json::to_string(&plain_results).expect("可序列化"),
            serde_json::to_string(&explained.results).expect("可序列化")
        );
    }

    /// 非法 `route_mode` 必须 fail-fast（否则 A/B 对照会误以为覆写生效）
    #[tokio::test]
    async fn invalid_route_mode_is_rejected() {
        let service = RetrievalService::from_settings(RetrievalSettings::default())
            .expect("默认配置应可构造");
        let bad = RetrieveParams {
            route_mode: Some("graph_only!".to_string()),
            ..params(5, 4096)
        };
        let err = service
            .retrieve_with_explain(&bad)
            .await
            .expect_err("非法覆写应报错");
        assert!(err.contains("route_mode"), "错误信息应指明参数：{err}");
    }
}
