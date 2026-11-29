//! 融合：分片级 RRF → doc 级信任加成 → 去重 / 稳定排序 / cap / 预算截断。
//!
//! 全程**只用 rank**，不做分数归一化（设计文档 §6.1）；单通道时
//! `rrf = w / (k + rank)` 关于 rank 严格单调，因此排序与向量通道原始序一致——
//! 这是 `route_enabled=false` 行为兼容的数学保证。

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::types::{Budget, LaneKind, RetrievedChunk, RoutePlan};

/// 单个通道的召回结果
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LaneHits {
    /// 通道种类
    pub kind: LaneKind,
    /// RRF 权重
    pub weight: f32,
    /// 已按通道内相关度降序排好的分片
    pub chunks: Vec<RetrievedChunk>,
}

impl LaneHits {
    /// 构造通道结果
    #[must_use]
    pub const fn new(kind: LaneKind, weight: f32, chunks: Vec<RetrievedChunk>) -> Self {
        Self {
            kind,
            weight,
            chunks,
        }
    }

    /// 是否无召回（图通道降级时常见）
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.chunks.is_empty()
    }
}

/// 融合后的分片（对外只暴露 id 与分数，正文由 service hydrate）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FusedChunk {
    /// 分片 ID
    pub chunk_id: i64,
    /// 文档 ID
    pub doc_id: i64,
    /// 资产 ID
    pub asset_id: i64,
    /// 文档版本
    pub doc_version: i32,
    /// 分片序号
    pub chunk_index: i32,
    /// 原始相似度（多通道取最大）
    pub similarity: f32,
    /// doc 级信任分（多通道取最大）
    pub trust: f32,
    /// RRF 原始分（未加成）
    pub rrf: f64,
    /// 最终分（`rrf × (1 + λ·trust)`）
    pub score: f64,
    /// 命中该分片的通道（按首次命中顺序）
    pub lanes: Vec<LaneKind>,
    /// 正文字符数
    pub content_chars: usize,
    /// 估算 token 数
    pub est_tokens: usize,
}

/// 融合统计
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FusionOutcome {
    /// 融合后的分片（已排序、已 cap、已按预算截断）
    pub chunks: Vec<FusedChunk>,
    /// 被多通道重复命中而合并的条数
    pub merged: usize,
    /// 超过 `per_doc_chunk_cap` 被丢弃的条数
    pub dropped_by_cap: usize,
    /// 超过预算被截断的条数
    pub dropped_by_budget: usize,
}

/// 无估算器时的 token 估算：`chars / 2`，至少 1
#[must_use]
pub const fn estimate_tokens(content_chars: usize) -> usize {
    let half = content_chars / 2;
    if half == 0 { 1 } else { half }
}

/// 第一级：分片级 RRF。
///
/// 返回 `(候选, 去重合并条数)`；候选的 `score == rrf`（加成在第二级）。
#[must_use]
pub fn rrf_fuse(lanes: &[LaneHits], k: u32) -> (Vec<FusedChunk>, usize) {
    let k = f64::from(k.max(1));
    let mut candidates: Vec<FusedChunk> = Vec::new();
    let mut index: HashMap<(i64, i64), usize> = HashMap::new();
    let mut merged = 0usize;

    for lane in lanes {
        let weight = f64::from(if lane.weight.is_finite() {
            lane.weight.max(0.0)
        } else {
            0.0
        });
        for (position, chunk) in lane.chunks.iter().enumerate() {
            // rank 从 1 开始；候选数远小于 2^52，精度无损
            #[allow(clippy::cast_precision_loss)]
            let rank = (position as f64) + 1.0;
            let contribution = weight / (k + rank);
            let key = (chunk.doc_id, chunk.chunk_id);
            if let Some(&existing) = index.get(&key) {
                let target = &mut candidates[existing];
                target.rrf += contribution;
                target.score = target.rrf;
                target.similarity = target.similarity.max(chunk.similarity);
                target.trust = target.trust.max(chunk.trust);
                if !target.lanes.contains(&lane.kind) {
                    target.lanes.push(lane.kind);
                }
                merged += 1;
                continue;
            }
            index.insert(key, candidates.len());
            candidates.push(FusedChunk {
                chunk_id: chunk.chunk_id,
                doc_id: chunk.doc_id,
                asset_id: chunk.asset_id,
                doc_version: chunk.doc_version,
                chunk_index: chunk.chunk_index,
                similarity: chunk.similarity,
                trust: chunk.trust,
                rrf: contribution,
                score: contribution,
                lanes: vec![lane.kind],
                content_chars: chunk.content_chars,
                est_tokens: estimate_tokens(chunk.content_chars),
            });
        }
    }
    (candidates, merged)
}

/// 第二级：doc 级信任加成（rerank-only，不新增候选）。
///
/// `final = rrf × (1 + λ·trust)`；`trust < min_trust` 时**不加成**（防噪声放大）。
///
/// 刻意不用 `mul_add`：FMA 会让不同 CPU 上的末位结果不同，`plan_hash` + 影子日志
/// 要求跨机可复现，因此这里保留朴素乘加。
#[allow(clippy::suboptimal_flops)]
pub fn apply_trust_boost(chunks: &mut [FusedChunk], lambda: f32, min_trust: f32) {
    let lambda = f64::from(if lambda.is_finite() {
        lambda.max(0.0)
    } else {
        0.0
    });
    let min_trust = if min_trust.is_finite() {
        min_trust.max(0.0)
    } else {
        0.0
    };
    for chunk in chunks.iter_mut() {
        let trust = if chunk.trust.is_finite() {
            chunk.trust.clamp(0.0, 1.0)
        } else {
            0.0
        };
        chunk.trust = trust;
        chunk.score = if trust > 0.0 && f64::from(trust) >= f64::from(min_trust) {
            chunk.rrf * (1.0 + lambda * f64::from(trust))
        } else {
            chunk.rrf
        };
    }
}

/// 三重稳定排序：`score desc → chunk_id asc → doc_version desc`（§6.4）
pub fn sort_candidates(chunks: &mut [FusedChunk]) {
    chunks.sort_by(|left, right| {
        right
            .score
            .total_cmp(&left.score)
            .then_with(|| left.chunk_id.cmp(&right.chunk_id))
            .then_with(|| right.doc_version.cmp(&left.doc_version))
    });
}

/// 单文档分片上限（§6.5 的 ③），返回 `(保留, 丢弃条数)`
#[must_use]
pub fn cap_per_doc(chunks: Vec<FusedChunk>, cap: usize) -> (Vec<FusedChunk>, usize) {
    let cap = cap.max(1);
    let mut kept: Vec<FusedChunk> = Vec::with_capacity(chunks.len());
    let mut counts: HashMap<i64, usize> = HashMap::new();
    let mut dropped = 0usize;
    for chunk in chunks {
        let counter = counts.entry(chunk.doc_id).or_insert(0);
        if *counter >= cap {
            dropped += 1;
            continue;
        }
        *counter += 1;
        kept.push(chunk);
    }
    (kept, dropped)
}

/// 预算截断（§6.6）：保持顺序，超 `max_tokens` 或 `max_items` 即停，**至少保留 1 条**
#[must_use]
pub fn truncate_by_budget(chunks: Vec<FusedChunk>, budget: &Budget) -> (Vec<FusedChunk>, usize) {
    let max_items = budget.max_items.max(1);
    let max_tokens = usize::try_from(budget.max_tokens.max(1)).unwrap_or(usize::MAX);
    let total = chunks.len();
    let mut kept: Vec<FusedChunk> = Vec::with_capacity(total.min(max_items));
    let mut used = 0usize;
    for chunk in chunks {
        if kept.len() >= max_items {
            break;
        }
        // 至少保留 1 条：kept 为空时无条件收下，避免预算配得过小导致 0 召回
        if !kept.is_empty() && used.saturating_add(chunk.est_tokens) > max_tokens {
            break;
        }
        used = used.saturating_add(chunk.est_tokens);
        kept.push(chunk);
    }
    let dropped = total.saturating_sub(kept.len());
    (kept, dropped)
}

/// 文档 → 分片的选择规则（§6.5）：向量已命中的分片优先，其次按 `chunk_index` 补齐
#[must_use]
pub fn select_doc_chunks(candidates: &[RetrievedChunk], cap: usize) -> Vec<RetrievedChunk> {
    let cap = cap.max(1);
    let mut vector_hits: Vec<&RetrievedChunk> = candidates
        .iter()
        .filter(|chunk| chunk.lane == LaneKind::Vector)
        .collect();
    vector_hits.sort_by(|left, right| {
        right
            .similarity
            .total_cmp(&left.similarity)
            .then_with(|| left.chunk_index.cmp(&right.chunk_index))
            .then_with(|| left.chunk_id.cmp(&right.chunk_id))
    });
    let mut others: Vec<&RetrievedChunk> = candidates
        .iter()
        .filter(|chunk| chunk.lane != LaneKind::Vector)
        .collect();
    others.sort_by(|left, right| {
        left.chunk_index
            .cmp(&right.chunk_index)
            .then_with(|| left.chunk_id.cmp(&right.chunk_id))
    });

    let mut selected: Vec<RetrievedChunk> = Vec::with_capacity(cap);
    for chunk in vector_hits.into_iter().chain(others) {
        if selected.len() >= cap {
            break;
        }
        if selected.iter().any(|kept| kept.chunk_id == chunk.chunk_id) {
            continue;
        }
        selected.push(chunk.clone());
    }
    selected
}

/// 完整融合链：RRF → doc 级信任注入 → 信任加成 → 稳定排序 → 单文档 cap → 预算截断
///
/// `doc_trust` 是**图通道给出的 doc → 信任分**映射：它作用在**所有已召回候选**
/// 上（含向量通道命中的、属于同一文档的分片），因为信任是 doc 级属性；
/// 但它**不新增候选**（rerank-only，§6.2）。
#[allow(clippy::implicit_hasher)] // 调用方只有 HybridRetriever，泛型化 BuildHasher 无收益
#[must_use]
pub fn fuse(
    lanes: &[LaneHits],
    plan: &RoutePlan,
    per_doc_cap: usize,
    doc_trust: &HashMap<i64, f32>,
) -> FusionOutcome {
    let k = plan.fusion.rrf_k().unwrap_or(60);
    let (mut candidates, merged) = rrf_fuse(lanes, k);
    if !doc_trust.is_empty() {
        for chunk in &mut candidates {
            if let Some(trust) = doc_trust.get(&chunk.doc_id)
                && trust.is_finite()
            {
                chunk.trust = chunk.trust.max(trust.clamp(0.0, 1.0));
            }
        }
    }
    match plan.trust {
        Some(trust) => apply_trust_boost(&mut candidates, trust.lambda, trust.min_trust),
        None => {
            for chunk in &mut candidates {
                chunk.score = chunk.rrf;
            }
        }
    }
    sort_candidates(&mut candidates);
    let (capped, dropped_by_cap) = cap_per_doc(candidates, per_doc_cap);
    let (chunks, dropped_by_budget) = truncate_by_budget(capped, &plan.budget);
    FusionOutcome {
        chunks,
        merged,
        dropped_by_cap,
        dropped_by_budget,
    }
}
