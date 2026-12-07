//! 影子模式（设计文档 §11.3 S1 / S2）：只记「另一个引擎会给出什么」，**绝不改变返回**。
//!
//! 两个阶段共用同一套探针，差别只在方向：
//!
//! - **S1 前瞻影子**（`route_shadow_enabled=true` + `route_enabled=false` + 空白名单）：
//!   真实请求照旧走基线，影子用「总开关打开」的策略再算一遍，量「若开启会怎样」；
//! - **S2 反向影子**（白名单灰度期间）：列入白名单的租户已经走路由，影子改跑**基线**，
//!   量「放开后丢了什么」。未列入的租户真实走基线，影子仍跑路由。
//!
//! 换句话说：影子永远跑**与真实执行相反**的那个内核（[`EngineKind::opposite`]），
//! 两侧结果逐条比对后写成一条结构化日志（`rag_shadow_diff_total` 等字段，对应 §11.1
//! 的指标）。差异可解释、无 panic 连续 3 天才允许扩大白名单。
//!
//! 三条硬约束：
//!
//! 1. **纯旁路**：影子结果不参与返回，任何失败（超时 / 通道报错）都只记 `warn`，
//!    绝不上抛——[`ShadowProbe::run`] 的返回类型就是 `()`；
//! 2. **不丢租户**：`database` 的 schema 是 `tokio::task_local!`，`tokio::spawn`
//!    出来的子任务**继承不到**。所以 [`ShadowProbe::run`] 在 spawn 之前先快照
//!    `database::current_schema_name()`，任务内用 `database::with_schema` 重新进入，
//!    否则影子查询会落到 `GLOBAL_SCHEMA`（桌面会话的租户）上，这是跨租户数据泄露
//!    红线（设计文档 §13 风险 4）；
//! 3. **不饿死连接池**：同一时刻最多 [`MAX_SHADOW_INFLIGHT`] 个影子查询，超出直接
//!    跳过并记 `debug`——影子永远不该抢真实请求的池连接。
//!
//! 差异只比较 `chunk_id` 序列与计划元信息，**不比较正文**（正文在灰度阶段没有被
//! 改变的可能，也没必要为影子多打一次回表查询）。

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use retrieval::{HybridRetriever, RetrievalOutcome, RetrievalQuery, RouteMode, RouteReason};

/// 同进程并行的影子查询上限（防连接池饥饿，§11.3「纯旁路」）
pub const MAX_SHADOW_INFLIGHT: usize = 8;

/// 日志里最多带几个 chunk_id 样本（正文绝不入日志，§11.2）
const SAMPLE_LIMIT: usize = 5;

/// 本次**真实执行**用的引擎；影子自动取另一个（[`Self::opposite`]）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineKind {
    /// 基线内核（`route_enabled=false` 语义：单通道 + 无单文档分片上限）
    Baseline,
    /// 路由内核（白名单命中 / 总开关开启）
    Routed,
}

impl EngineKind {
    /// 稳定字符串（日志字段 `executed_engine` / `shadow_kind`）
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Baseline => "baseline",
            Self::Routed => "routed",
        }
    }

    /// 影子方向（永远与真实执行相反）
    #[must_use]
    pub const fn opposite(self) -> Self {
        match self {
            Self::Baseline => Self::Routed,
            Self::Routed => Self::Baseline,
        }
    }
}

/// 一次检索结果的可比较快照（只有 id 与计划元信息，不含正文）
#[derive(Debug, Clone, PartialEq)]
pub struct ResultSnapshot {
    /// 计划哈希（§4.6：`reasons` 不参与哈希）
    pub plan_hash: String,
    /// 实际模式
    pub mode: RouteMode,
    /// 解释信息（`plan_hash` 之外，仅用于差异归因）
    pub reasons: Vec<RouteReason>,
    /// 是否降级（图通道无 seed / 空结果 / 报错）
    pub degraded: bool,
    /// 融合后的分片 ID（已按最终名次排好）
    pub chunk_ids: Vec<i64>,
}

impl ResultSnapshot {
    /// 从内核产出拍快照（`chunk_ids` 保持融合顺序）
    #[must_use]
    pub fn of(outcome: &RetrievalOutcome) -> Self {
        Self {
            plan_hash: outcome.plan_hash.clone(),
            mode: outcome.plan.mode,
            reasons: outcome.plan.reasons.clone(),
            degraded: outcome.degraded,
            chunk_ids: outcome.chunks.iter().map(|chunk| chunk.chunk_id).collect(),
        }
    }
}

/// 影子与现状的差异（一条 `rag_shadow_diff_total` 的可读展开）
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShadowDiff {
    /// 影子计划哈希（若开启路由会用的计划）
    pub plan_hash: String,
    /// 现状模式（S1 恒为 `vector`）
    pub executed_mode: RouteMode,
    /// 影子模式（`vector` / `hybrid`）
    pub shadow_mode: RouteMode,
    /// 影子计划的解释信息（路由理由，用于判断「为什么它选了这条路」）
    pub reasons: Vec<RouteReason>,
    /// 现状条数
    pub executed_len: usize,
    /// 影子条数
    pub shadow_len: usize,
    /// 两边都有的条数
    pub kept: usize,
    /// 影子独有（新增召回）
    pub added: usize,
    /// 现状独有（被影子丢弃）
    pub removed: usize,
    /// 共有但名次变化的条数
    pub rank_moved: usize,
    /// 影子侧是否降级
    pub shadow_degraded: bool,
    /// 影子独有条目的样本（最多 [`SAMPLE_LIMIT`] 个，便于按 id 复盘）
    pub added_sample: Vec<i64>,
    /// 现状独有条目的样本（同上）
    pub removed_sample: Vec<i64>,
}

impl ShadowDiff {
    /// 差异条数（= 影子独有 + 现状独有 + 名次变化），即 `rag_shadow_diff_total`
    #[must_use]
    pub const fn diff_total(&self) -> usize {
        self.added + self.removed + self.rank_moved
    }

    /// 是否逐条一致（集合与顺序都相同）
    #[must_use]
    pub const fn is_identical(&self) -> bool {
        self.added == 0 && self.removed == 0 && self.rank_moved == 0
    }

    /// 结构化日志（灰度阶段唯一的产出；`rag_shadow_diff_total` 由日志管道按字段聚合）
    ///
    /// `executed` 是本次**真实执行**的引擎，日志里同时记 `shadow_kind`（影子那一刻跑的
    /// 是哪个内核），不带这两个字段就无法区分「前瞻」与「反向」两种差异。
    ///
    /// 仓库当前只有 OTel `tracer`（`utils::logging::init_otel`），没有 meter 抽象，
    /// 因此指标以日志字段形式输出；后续接入 meter 时只改这一个函数即可。
    pub fn emit(&self, schema: &str, executed: EngineKind) {
        let shadow_kind = executed.opposite().as_str();
        if self.is_identical() {
            tracing::debug!(
                target: "rag::shadow",
                schema,
                plan_hash = %self.plan_hash,
                route_mode = self.shadow_mode.as_str(),
                executed_engine = executed.as_str(),
                shadow_kind,
                kept = self.kept,
                "影子结果与现状逐条一致"
            );
            return;
        }
        tracing::info!(
            target: "rag::shadow",
            schema,
            plan_hash = %self.plan_hash,
            route_mode = self.executed_mode.as_str(),
            shadow_mode = self.shadow_mode.as_str(),
            executed_engine = executed.as_str(),
            shadow_kind,
            rag_shadow_diff_total = self.diff_total(),
            added = self.added,
            added_sample = ?self.added_sample,
            removed = self.removed,
            removed_sample = ?self.removed_sample,
            rank_moved = self.rank_moved,
            kept = self.kept,
            executed_len = self.executed_len,
            shadow_len = self.shadow_len,
            shadow_degraded = self.shadow_degraded,
            reasons = ?self.reasons,
            "影子结果与现状存在差异（仅记录，不影响返回）"
        );
    }
}

/// 比较现状与影子结果（纯函数；`chunk_id` 不重复——融合层已按 `(doc_id, chunk_id)` 去重）
#[must_use]
pub fn compare(executed: &ResultSnapshot, shadow: &ResultSnapshot) -> ShadowDiff {
    let executed_pos: HashMap<i64, usize> = executed
        .chunk_ids
        .iter()
        .enumerate()
        .map(|(index, id)| (*id, index))
        .collect();
    let shadow_ids: HashSet<i64> = shadow.chunk_ids.iter().copied().collect();

    let mut added = 0usize;
    let mut rank_moved = 0usize;
    let mut added_sample: Vec<i64> = Vec::new();
    for (index, id) in shadow.chunk_ids.iter().enumerate() {
        match executed_pos.get(id) {
            None => {
                added += 1;
                if added_sample.len() < SAMPLE_LIMIT {
                    added_sample.push(*id);
                }
            }
            Some(previous) if *previous != index => rank_moved += 1,
            Some(_) => {}
        }
    }

    let removed_ids: Vec<i64> = executed
        .chunk_ids
        .iter()
        .copied()
        .filter(|id| !shadow_ids.contains(id))
        .collect();

    ShadowDiff {
        plan_hash: shadow.plan_hash.clone(),
        executed_mode: executed.mode,
        shadow_mode: shadow.mode,
        reasons: shadow.reasons.clone(),
        executed_len: executed.chunk_ids.len(),
        shadow_len: shadow.chunk_ids.len(),
        kept: executed.chunk_ids.len() - removed_ids.len(),
        added,
        removed: removed_ids.len(),
        rank_moved,
        shadow_degraded: shadow.degraded,
        added_sample,
        removed_sample: removed_ids.into_iter().take(SAMPLE_LIMIT).collect(),
    }
}

/// 影子探针：同时持有基线 / 路由两个内核，每次只跑**真实执行的反面**
///
/// 与真实内核**共用同一批通道实例**（`Arc` 共享；`LegacyScanLane` 无状态，
/// 连接池与 schema 每次查询现取），因此影子与真实请求看到的租户完全一致。
pub struct ShadowProbe {
    /// 基线内核（`route_enabled=false` 语义）
    baseline: Arc<HybridRetriever>,
    /// 路由内核（白名单 / 总开关语义）
    routed: Arc<HybridRetriever>,
    timeout: Duration,
    max_inflight: usize,
    inflight: AtomicUsize,
}

impl ShadowProbe {
    /// 构造（并发上限取 [`MAX_SHADOW_INFLIGHT`]，超时取 `route_latency_budget_ms`）
    ///
    /// 两个参数都是 `Arc`：影子必须**复用**服务里那两个真实内核实例（`Arc` 共享），
    /// 否则影子会跑一份「自己另外构造的」策略，差异就不再可信。
    #[must_use]
    pub fn new(
        baseline: Arc<HybridRetriever>,
        routed: Arc<HybridRetriever>,
        timeout_ms: u32,
    ) -> Self {
        Self::with_limit(baseline, routed, timeout_ms, MAX_SHADOW_INFLIGHT)
    }

    /// 构造并指定并发上限（单测用；生产走 [`Self::new`]）
    #[must_use]
    pub fn with_limit(
        baseline: Arc<HybridRetriever>,
        routed: Arc<HybridRetriever>,
        timeout_ms: u32,
        max_inflight: usize,
    ) -> Self {
        Self {
            baseline,
            routed,
            timeout: Duration::from_millis(u64::from(timeout_ms)),
            max_inflight,
            inflight: AtomicUsize::new(0),
        }
    }

    /// 按引擎取内核（`executed` 给的是真实执行的引擎，影子用其反面）
    fn kernel(&self, engine: EngineKind) -> &Arc<HybridRetriever> {
        match engine {
            EngineKind::Baseline => &self.baseline,
            EngineKind::Routed => &self.routed,
        }
    }

    /// 当前在途影子查询数（单测 / 观测用）
    #[must_use]
    pub fn inflight(&self) -> usize {
        self.inflight.load(Ordering::Acquire)
    }

    /// 影子超时（= `route_latency_budget_ms`）
    #[must_use]
    pub const fn timeout(&self) -> Duration {
        self.timeout
    }

    /// 纯旁路入口：**立即返回**，影子在后台跑完只写日志
    ///
    /// `executed` 是本次真实执行用的引擎，影子自动取相反的那个。
    ///
    /// 有 reactor 时 `tokio::spawn`（并显式重建 schema 作用域，见模块文档第 2 条）；
    /// 没有 reactor 的宿主理论上不存在，但为了不丢日志仍内联兜底执行。
    pub async fn run(
        self: &Arc<Self>,
        executed: EngineKind,
        schema: String,
        query: RetrievalQuery,
        snapshot: ResultSnapshot,
    ) {
        if tokio::runtime::Handle::try_current().is_err() {
            self.execute(executed, &schema, &query, &snapshot).await;
            return;
        }
        let probe = Arc::clone(self);
        // 纯旁路：不等待影子，也不保留 JoinHandle（差异只体现在日志里）
        drop(tokio::spawn(async move {
            let log_schema = schema.clone();
            database::with_schema(schema, async move {
                probe
                    .execute(executed, &log_schema, &query, &snapshot)
                    .await;
            })
            .await;
        }));
    }

    /// 执行一次影子检索并返回差异（不经日志；`run` 与单测共用）
    ///
    /// 影子内核 = `executed` 的反面：真实走基线 → 影子跑路由（S1 前瞻），真实走路由 →
    /// 影子跑基线（S2 反向）。
    ///
    /// `Ok(None)` 表示并发已满、本次跳过（不是错误）。
    ///
    /// # Errors
    ///
    /// 影子通道失败或超时；调用方只记日志，**不上抛给用户**。
    pub async fn probe(
        &self,
        executed: EngineKind,
        query: &RetrievalQuery,
        snapshot: &ResultSnapshot,
    ) -> Result<Option<ShadowDiff>, String> {
        let Some(_slot) = self.try_enter() else {
            tracing::debug!(
                target: "rag::shadow",
                inflight = self.inflight(),
                max_inflight = self.max_inflight,
                "影子查询并发已满，本次跳过"
            );
            return Ok(None);
        };
        let shadow_kind = executed.opposite();
        let outcome = tokio::time::timeout(self.timeout, self.kernel(shadow_kind).retrieve(query))
            .await
            .map_err(|_| format!("影子检索超时（{}ms）", self.timeout.as_millis()))?
            .map_err(|err| format!("影子检索失败: {err}"))?;
        Ok(Some(compare(snapshot, &ResultSnapshot::of(&outcome))))
    }

    /// 执行 + 记日志（失败只 `warn`，绝不 panic、绝不阻塞返回）
    async fn execute(
        &self,
        executed: EngineKind,
        schema: &str,
        query: &RetrievalQuery,
        snapshot: &ResultSnapshot,
    ) {
        match self.probe(executed, query, snapshot).await {
            Ok(Some(diff)) => diff.emit(schema, executed),
            Ok(None) => {}
            Err(err) => tracing::warn!(
                target: "rag::shadow",
                schema,
                executed_engine = executed.as_str(),
                error = %err,
                "影子检索失败（已忽略，不影响返回）"
            ),
        }
    }

    /// 抢占一个在途名额（CAS 循环，名额满返回 `None`）
    fn try_enter(&self) -> Option<InflightSlot<'_>> {
        let mut current = self.inflight.load(Ordering::Acquire);
        loop {
            if current >= self.max_inflight {
                return None;
            }
            match self.inflight.compare_exchange_weak(
                current,
                current + 1,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => return Some(InflightSlot(&self.inflight)),
                Err(actual) => current = actual,
            }
        }
    }
}

/// 在途计数守卫（`Drop` 时释放名额，正常返回 / panic / 超时都会走到）
struct InflightSlot<'a>(&'a AtomicUsize);

impl Drop for InflightSlot<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use async_trait::async_trait;
    use retrieval::{
        LaneRequest, NoopDocChunkPort, NoopGraphLane, RetrievalError, RetrievalResult,
        RetrievedChunk, VectorLane,
    };

    use super::*;
    use crate::retrieval::config::RetrievalSettings;

    /// 现状通道替身：按 `take(top_k)` 返回，可选注入失败
    struct FakeLane {
        rows: Vec<(i64, i64)>,
        fail: bool,
    }

    impl FakeLane {
        fn ok(rows: Vec<(i64, i64)>) -> Self {
            Self { rows, fail: false }
        }

        fn fail() -> Self {
            Self {
                rows: Vec::new(),
                fail: true,
            }
        }
    }

    #[async_trait]
    impl VectorLane for FakeLane {
        async fn search(&self, req: &LaneRequest<'_>) -> RetrievalResult<Vec<RetrievedChunk>> {
            if self.fail {
                return Err(RetrievalError::lane("vector", "通道故障"));
            }
            Ok(self
                .rows
                .iter()
                .take(req.top_k)
                .enumerate()
                .map(|(index, (chunk_id, doc_id))| {
                    RetrievedChunk::vector(
                        *chunk_id,
                        *doc_id,
                        0,
                        i32::try_from(index).unwrap_or(0),
                        0.0,
                        4,
                    )
                })
                .collect())
        }
    }

    /// 计数 + 闸门：用于证明 `run` 不等待影子
    struct GatedLane {
        calls: Arc<AtomicUsize>,
        gate: Arc<tokio::sync::Notify>,
    }

    #[async_trait]
    impl VectorLane for GatedLane {
        async fn search(&self, _req: &LaneRequest<'_>) -> RetrievalResult<Vec<RetrievedChunk>> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            self.gate.notified().await;
            Ok(Vec::new())
        }
    }

    /// 慢通道：用于超时用例（10ms 预算 vs 200ms 通道）
    struct SlowLane;

    #[async_trait]
    impl VectorLane for SlowLane {
        async fn search(&self, _req: &LaneRequest<'_>) -> RetrievalResult<Vec<RetrievedChunk>> {
            tokio::time::sleep(Duration::from_millis(200)).await;
            Ok(Vec::new())
        }
    }

    /// 影子内核：策略 = 「总开关打开」+ 指定 cap（即 S1 里「若开启会怎样」）
    fn retriever(lane: Arc<dyn VectorLane>, cap: usize) -> Arc<HybridRetriever> {
        let settings = RetrievalSettings {
            route_shadow_enabled: true,
            route_per_doc_chunk_cap: cap,
            ..RetrievalSettings::default()
        };
        let policy = settings.to_shadow_policy().expect("影子策略应合法");
        assert!(policy.enabled, "影子策略必须打开总开关");
        Arc::new(
            HybridRetriever::new(
                policy,
                lane,
                Arc::new(NoopGraphLane::new()),
                Arc::new(NoopDocChunkPort::new()),
            )
            .expect("内核应构造成功"),
        )
    }

    fn snapshot(ids: &[i64]) -> ResultSnapshot {
        ResultSnapshot {
            plan_hash: "0000000000000000".to_string(),
            mode: RouteMode::Vector,
            reasons: Vec::new(),
            degraded: false,
            chunk_ids: ids.to_vec(),
        }
    }

    /// 逐条一致 → 零差异（S1 的基线：同样的请求不该报差异，否则噪声会淹没真信号）
    #[test]
    fn identical_results_have_zero_diff() {
        let diff = compare(&snapshot(&[1, 2, 3]), &snapshot(&[1, 2, 3]));
        assert!(diff.is_identical());
        assert_eq!(diff.diff_total(), 0);
        assert_eq!(diff.kept, 3);
        assert!(diff.added_sample.is_empty());
        assert!(diff.removed_sample.is_empty());
    }

    /// 新增 / 丢失 / 名次变化必须分开计数（分不清就不可解释，S1 不放行）
    #[test]
    fn compare_counts_added_removed_and_rank_moves() {
        let diff = compare(&snapshot(&[1, 2, 3, 4]), &snapshot(&[4, 2, 9, 3]));
        assert_eq!(diff.kept, 3);
        assert_eq!(diff.added, 1);
        assert_eq!(diff.added_sample, vec![9]);
        assert_eq!(diff.removed, 1);
        assert_eq!(diff.removed_sample, vec![1]);
        assert_eq!(diff.rank_moved, 2, "4 与 3 都换了名次");
        assert_eq!(diff.diff_total(), 4);
        assert!(!diff.is_identical());
    }

    /// 影子被 cap / 预算截断 → 只体现为「现状独有」，不虚报名次变化
    #[test]
    fn truncation_reports_removed_only() {
        let diff = compare(&snapshot(&[1, 2, 3]), &snapshot(&[1, 2]));
        assert_eq!(
            (diff.added, diff.removed, diff.rank_moved),
            (0, 1, 0),
            "截断不得被算成名次变化"
        );
        assert_eq!(diff.removed_sample, vec![3]);
        assert_eq!(diff.diff_total(), 1);
        assert_eq!(diff.shadow_len, 2);
    }

    /// 同一资产的 4 条分片 + `per_doc_chunk_cap = 1`：影子只剩 1 条，
    /// 差异必须能归因到「cap 截断」——这正是 S1 要观察的、开启路由后的真实变化
    #[tokio::test]
    async fn probe_detects_per_doc_cap_shrinkage() {
        let lane: Arc<dyn VectorLane> =
            Arc::new(FakeLane::ok(vec![(1, 7), (2, 7), (3, 7), (4, 7)]));
        let probe = ShadowProbe::new(retriever(Arc::clone(&lane), 4), retriever(lane, 1), 800);
        let diff = probe
            .probe(
                EngineKind::Baseline,
                &RetrievalQuery::new("合同的违约条款", 4),
                &snapshot(&[1, 2, 3, 4]),
            )
            .await
            .expect("影子不应报错")
            .expect("并发未满必须执行");
        assert_eq!(
            diff.shadow_mode,
            RouteMode::Vector,
            "图通道是 Noop → 冷启动回落单通道"
        );
        assert!(
            diff.reasons
                .iter()
                .any(|reason| matches!(reason, RouteReason::GraphColdStart { .. })),
            "影子差异必须可解释：{:?}",
            diff.reasons
        );
        assert_eq!(diff.shadow_len, 1);
        assert_eq!(diff.removed, 3);
        assert_eq!(diff.diff_total(), 3);
        assert!(!diff.shadow_degraded, "单通道不算降级");
    }

    /// 方向必须随真实引擎翻转：真实走基线 → 影子跑路由内核；反之亦然
    #[tokio::test]
    async fn shadow_runs_the_opposite_engine() {
        let lane: Arc<dyn VectorLane> =
            Arc::new(FakeLane::ok(vec![(1, 7), (2, 7), (3, 7), (4, 7)]));
        let probe = ShadowProbe::new(retriever(Arc::clone(&lane), 4), retriever(lane, 1), 800);
        let query = RetrievalQuery::new("x", 4);

        // 真实 = 基线（4 条，cap 放宽）→ 影子 = 路由（cap 1）→ 3 条被丢
        let forward = probe
            .probe(EngineKind::Baseline, &query, &snapshot(&[1, 2, 3, 4]))
            .await
            .expect("不应报错")
            .expect("并发未满必须执行");
        assert_eq!(forward.shadow_len, 1, "影子跑的是路由内核（cap 1）");
        assert_eq!(forward.removed, 3);

        // 真实 = 路由（1 条）→ 影子 = 基线（4 条）→ 3 条新增（反向影子）
        let reverse = probe
            .probe(EngineKind::Routed, &query, &snapshot(&[1]))
            .await
            .expect("不应报错")
            .expect("并发未满必须执行");
        assert_eq!(reverse.shadow_len, 4, "影子跑的是基线内核（cap 放宽）");
        assert_eq!(reverse.added, 3, "反向影子量的是「放开后丢了什么」");
        assert_eq!(reverse.removed, 0);
        assert!(EngineKind::Baseline.opposite() == EngineKind::Routed);
    }

    /// 通道报错只变成 `Err`（由 `run` 记 warn），不得 panic
    #[tokio::test]
    async fn probe_reports_lane_error_without_panicking() {
        let probe = ShadowProbe::new(
            retriever(Arc::new(FakeLane::fail()), 3),
            retriever(Arc::new(FakeLane::fail()), 3),
            800,
        );
        let err = probe
            .probe(
                EngineKind::Baseline,
                &RetrievalQuery::new("x", 3),
                &snapshot(&[1]),
            )
            .await
            .expect_err("通道故障应返回错误");
        assert!(err.contains("影子检索失败"), "错误信息应可定位：{err}");
    }

    /// 超时必须由探针兜住（`route_latency_budget_ms` 就是影子的硬上限）
    #[tokio::test]
    async fn probe_times_out_instead_of_blocking() {
        let probe = ShadowProbe::new(
            retriever(Arc::new(SlowLane), 3),
            retriever(Arc::new(SlowLane), 3),
            10,
        );
        let err = probe
            .probe(
                EngineKind::Baseline,
                &RetrievalQuery::new("x", 3),
                &snapshot(&[]),
            )
            .await
            .expect_err("慢通道应超时");
        assert!(err.contains("超时"), "错误信息应区分超时与故障：{err}");
    }

    /// 并发已满 → `Ok(None)` 跳过（影子不得抢真实请求的池连接）
    #[tokio::test]
    async fn probe_skips_when_inflight_saturated() {
        let lane: Arc<dyn VectorLane> = Arc::new(FakeLane::ok(vec![(1, 1)]));
        let probe =
            ShadowProbe::with_limit(retriever(Arc::clone(&lane), 3), retriever(lane, 3), 800, 0);
        let outcome = probe
            .probe(
                EngineKind::Baseline,
                &RetrievalQuery::new("x", 3),
                &snapshot(&[1]),
            )
            .await
            .expect("跳过不是错误");
        assert!(outcome.is_none(), "上限为 0 时必须跳过");
        assert_eq!(probe.inflight(), 0);
    }

    /// 名额必须释放（否则灰度跑几条之后影子永久停摆）
    #[tokio::test]
    async fn inflight_slot_is_released_after_probe() {
        let lane: Arc<dyn VectorLane> = Arc::new(FakeLane::ok(vec![(1, 1)]));
        let probe =
            ShadowProbe::with_limit(retriever(Arc::clone(&lane), 3), retriever(lane, 3), 800, 1);
        let query = RetrievalQuery::new("x", 1);
        let executed = snapshot(&[1]);
        assert!(
            probe
                .probe(EngineKind::Baseline, &query, &executed)
                .await
                .expect("不应报错")
                .is_some()
        );
        assert_eq!(probe.inflight(), 0, "返回后名额应已释放");
        assert!(
            probe
                .probe(EngineKind::Baseline, &query, &executed)
                .await
                .expect("不应报错")
                .is_some(),
            "同一条探针可重复使用"
        );
    }

    /// 纯旁路：`run` 只投递任务就返回，不等影子通道（灰度不得拖慢用户请求）
    #[tokio::test]
    async fn run_returns_before_shadow_finishes() {
        let calls = Arc::new(AtomicUsize::new(0));
        let gate = Arc::new(tokio::sync::Notify::new());
        let lane: Arc<dyn VectorLane> = Arc::new(GatedLane {
            calls: Arc::clone(&calls),
            gate: Arc::clone(&gate),
        });
        let probe = Arc::new(ShadowProbe::new(
            retriever(Arc::clone(&lane), 3),
            retriever(lane, 3),
            5_000,
        ));
        probe
            .run(
                EngineKind::Baseline,
                "tenant_a".to_string(),
                RetrievalQuery::new("x", 3),
                snapshot(&[1]),
            )
            .await;
        assert_eq!(calls.load(Ordering::SeqCst), 0, "run 不得等待影子通道");
        for _ in 0..8 {
            tokio::task::yield_now().await;
        }
        assert_eq!(
            calls.load(Ordering::SeqCst),
            1,
            "让出后影子任务应已开始执行"
        );
        gate.notify_one();
    }
}
