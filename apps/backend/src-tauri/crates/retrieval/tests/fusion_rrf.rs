//! 融合：单通道行为兼容、RRF 算例、去重、cap、预算截断。
//!
//! ```bash
//! cargo test -p retrieval --test fusion_rrf
//! ```

// 算例表达式刻意与设计文档 §6.3.1 逐字对齐（朴素乘加，便于人工核对）
#![allow(clippy::suboptimal_flops)]

use std::collections::HashMap;

use retrieval::{
    Budget, FusedChunk, Intent, LaneHits, LaneKind, QueryFilters, RetrievalPolicy, RetrievedChunk,
    RouteEngine, RoutePlan, RouteSignal, cap_per_doc, estimate_tokens, fuse, rrf_fuse,
    select_doc_chunks, truncate_by_budget,
};

const EPS: f64 = 1e-9;

fn signal() -> RouteSignal {
    RouteSignal {
        intent: Intent::Relational,
        anchors: vec![1],
        modality: Vec::new(),
        time_window: None,
        filters: QueryFilters::default(),
        budget: Budget {
            max_tokens: 4096,
            max_items: 10,
        },
        graph_nodes: 100,
        graph_edges: 200,
        latency_budget_ms: 800,
        top_k: 10,
    }
}

fn hybrid_plan() -> RoutePlan {
    let policy = RetrievalPolicy {
        enabled: true,
        ..RetrievalPolicy::default()
    };
    RouteEngine::new(policy).expect("配置合法").plan(&signal())
}

fn disabled_plan() -> RoutePlan {
    RouteEngine::new(RetrievalPolicy::default())
        .expect("配置合法")
        .plan(&signal())
}

fn fused(chunk_id: i64, doc_id: i64, chunk_index: i32, content_chars: usize) -> FusedChunk {
    FusedChunk {
        chunk_id,
        doc_id,
        asset_id: 0,
        doc_version: 1,
        chunk_index,
        similarity: 0.0,
        trust: 0.0,
        rrf: 0.01,
        score: 0.01,
        lanes: vec![LaneKind::Vector],
        content_chars,
        est_tokens: estimate_tokens(content_chars),
    }
}

#[test]
fn single_lane_keeps_vector_order() {
    let plan = disabled_plan();
    assert!(plan.is_vector_only());

    let sims = [
        0.95_f32, 0.90, 0.85, 0.80, 0.75, 0.70, 0.65, 0.60, 0.55, 0.50,
    ];
    let chunks: Vec<RetrievedChunk> = sims
        .iter()
        .enumerate()
        .map(|(offset, similarity)| {
            let chunk_id = i64::try_from(offset).expect("小整数") + 1;
            RetrievedChunk::vector(
                chunk_id,
                1000 + chunk_id,
                1,
                i32::try_from(offset).expect("小整数"),
                *similarity,
                240,
            )
        })
        .collect();
    let lanes = vec![LaneHits::new(LaneKind::Vector, 1.0, chunks)];

    let outcome = fuse(&lanes, &plan, 3, &HashMap::new());
    let ids: Vec<i64> = outcome.chunks.iter().map(|chunk| chunk.chunk_id).collect();
    assert_eq!(
        ids,
        (1..=10).collect::<Vec<i64>>(),
        "排序必须与向量原始序一致"
    );

    // 分数严格递减（RRF 单通道 = 1/(k+rank)）
    for pair in outcome.chunks.windows(2) {
        assert!(
            pair[0].score > pair[1].score,
            "单通道下分数必须严格递减，否则排序不稳定"
        );
    }
    assert!(
        outcome
            .chunks
            .iter()
            .all(|chunk| chunk.trust.abs() < f32::EPSILON)
    );
}

#[test]
fn rrf_matches_design_worked_example() {
    // 设计文档 §6.3.1 的三个分片：A(向量1/图2)、B(向量3/图1)、C(向量2/无图)
    let plan = hybrid_plan();
    let vector = vec![
        RetrievedChunk::vector(101, 11, 1, 0, 0.91, 240),
        RetrievedChunk::vector(103, 13, 1, 0, 0.88, 240),
        RetrievedChunk::vector(102, 12, 1, 0, 0.85, 240),
    ];
    let graph = vec![
        RetrievedChunk::graph(102, 12, 1, 0, 0.5, 240),
        RetrievedChunk::graph(101, 11, 1, 0, 0.9, 240),
    ];
    let mut doc_trust: HashMap<i64, f32> = HashMap::new();
    doc_trust.insert(11, 0.9);
    doc_trust.insert(12, 0.5);
    doc_trust.insert(13, 0.95);

    let lanes = vec![
        LaneHits::new(LaneKind::Vector, 1.0, vector),
        LaneHits::new(LaneKind::Graph, 0.6, graph),
    ];
    let outcome = fuse(&lanes, &plan, 3, &doc_trust);

    let ids: Vec<i64> = outcome.chunks.iter().map(|chunk| chunk.chunk_id).collect();
    assert_eq!(
        ids,
        vec![101, 102, 103],
        "图通道应把结构更相关的 A 提到首位"
    );

    let expected_a = (1.0 / 61.0 + 0.6 / 62.0) * (1.0 + 0.2 * 0.9);
    let expected_b = (1.0 / 63.0 + 0.6 / 61.0) * (1.0 + 0.2 * 0.5);
    let expected_c = (1.0 / 62.0) * (1.0 + 0.2 * 0.95);
    assert!((outcome.chunks[0].score - expected_a).abs() < EPS);
    assert!((outcome.chunks[1].score - expected_b).abs() < EPS);
    assert!(
        (outcome.chunks[2].score - expected_c).abs() < EPS,
        "C 只被单通道命中，不得越级"
    );
    assert_eq!(outcome.merged, 2, "A 与 B 都被两个通道命中，应合并 2 次");
}

#[test]
fn duplicate_chunk_accumulates_rrf_and_lanes() {
    let plan = hybrid_plan();
    let vector = vec![RetrievedChunk::vector(101, 11, 1, 0, 0.9, 240)];
    let graph = vec![RetrievedChunk::graph(101, 11, 1, 0, 0.8, 240)];
    let lanes = vec![
        LaneHits::new(LaneKind::Vector, 1.0, vector),
        LaneHits::new(LaneKind::Graph, 0.6, graph),
    ];

    let outcome = fuse(&lanes, &plan, 3, &HashMap::new());
    assert_eq!(outcome.merged, 1, "同一 (doc, chunk) 被两通道命中应合并");
    assert_eq!(outcome.chunks.len(), 1);
    let chunk = &outcome.chunks[0];
    assert_eq!(chunk.lanes, vec![LaneKind::Vector, LaneKind::Graph]);
    assert!((chunk.rrf - (1.0 / 61.0 + 0.6 / 61.0)).abs() < EPS);
    assert!(
        (chunk.trust - 0.8).abs() < f32::EPSILON,
        "多通道取最大 trust"
    );
}

#[test]
fn trust_below_min_trust_gets_no_boost() {
    let plan = hybrid_plan();
    let lanes = vec![LaneHits::new(
        LaneKind::Vector,
        1.0,
        vec![RetrievedChunk::vector(101, 11, 1, 0, 0.9, 240)],
    )];
    let mut doc_trust: HashMap<i64, f32> = HashMap::new();
    doc_trust.insert(11, 0.01);

    let outcome = fuse(&lanes, &plan, 3, &doc_trust);
    let chunk = &outcome.chunks[0];
    assert!(
        (chunk.score - chunk.rrf).abs() < EPS,
        "低于 min_trust 不加成"
    );
}

#[test]
fn rrf_fuse_reports_merged_count() {
    let lanes = vec![LaneHits::new(
        LaneKind::Vector,
        1.0,
        vec![
            RetrievedChunk::vector(101, 11, 1, 0, 0.9, 240),
            RetrievedChunk::vector(102, 12, 1, 0, 0.8, 240),
        ],
    )];
    let (candidates, merged) = rrf_fuse(&lanes, 60);
    assert_eq!(candidates.len(), 2);
    assert_eq!(merged, 0);
}

#[test]
fn per_doc_cap_drops_extra_chunks() {
    let chunks: Vec<FusedChunk> = (0..5)
        .map(|idx| fused(200 + idx, 11, i32::try_from(idx).expect("小整数"), 240))
        .collect();
    let (kept, dropped) = cap_per_doc(chunks, 3);

    assert_eq!(kept.len(), 3);
    assert_eq!(dropped, 2);
    assert_eq!(
        kept.iter()
            .map(|chunk| chunk.chunk_index)
            .collect::<Vec<i32>>(),
        vec![0, 1, 2],
        "保留入选顺序（已按分数排好）"
    );
}

#[test]
fn budget_truncation_keeps_at_least_one() {
    let chunks: Vec<FusedChunk> = (0..5)
        .map(|idx| fused(200 + idx, 10 + idx, 0, 600))
        .collect();
    let budget = Budget {
        max_tokens: 1,
        max_items: 5,
    };
    let (kept, dropped) = truncate_by_budget(chunks, &budget);
    assert_eq!(kept.len(), 1, "预算过小也必须保留 1 条");
    assert_eq!(dropped, 4);

    let chunks: Vec<FusedChunk> = (0..5)
        .map(|idx| fused(200 + idx, 10 + idx, 0, 100))
        .collect();
    let budget = Budget {
        max_tokens: 4096,
        max_items: 2,
    };
    let (kept, dropped) = truncate_by_budget(chunks, &budget);
    assert_eq!(kept.len(), 2, "max_items 优先截断");
    assert_eq!(dropped, 3);

    let chunks: Vec<FusedChunk> = (0..5)
        .map(|idx| fused(200 + idx, 10 + idx, 0, 400))
        .collect();
    let budget = Budget {
        max_tokens: 500,
        max_items: 10,
    };
    let (kept, dropped) = truncate_by_budget(chunks, &budget);
    assert_eq!(kept.len(), 2, "400/2=200 token ×2 = 400 ≤ 500");
    assert_eq!(dropped, 3);
}

#[test]
fn select_doc_chunks_prefers_vector_hits_then_chunk_index() {
    let mut candidates = vec![
        RetrievedChunk::graph(305, 11, 1, 5, 0.9, 240),
        RetrievedChunk::vector(301, 11, 1, 1, 0.71, 240),
        RetrievedChunk::graph(300, 11, 1, 0, 0.9, 240),
        RetrievedChunk::vector(304, 11, 1, 4, 0.93, 240),
    ];
    candidates.sort_by_key(|chunk| chunk.chunk_id);

    let selected = select_doc_chunks(&candidates, 3);
    assert_eq!(
        selected
            .iter()
            .map(|chunk| chunk.chunk_id)
            .collect::<Vec<i64>>(),
        vec![304, 301, 300],
        "向量命中按相似度优先，剩余按 chunk_index 补齐"
    );

    let selected = select_doc_chunks(&candidates, 10);
    assert_eq!(selected.len(), 4, "cap 大于候选数时全取");
    let mut ids: Vec<i64> = selected.iter().map(|chunk| chunk.chunk_id).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), 4, "不得重复");
}

#[test]
fn fusion_is_deterministic_and_stable_on_ties() {
    let plan = hybrid_plan();
    let vector = vec![
        RetrievedChunk::vector(101, 11, 1, 0, 0.9, 240),
        RetrievedChunk::vector(102, 12, 1, 0, 0.9, 240),
        RetrievedChunk::vector(103, 13, 1, 0, 0.9, 240),
    ];
    let lanes = vec![LaneHits::new(LaneKind::Vector, 1.0, vector)];

    let first = fuse(&lanes, &plan, 3, &HashMap::new());
    for _ in 0..100 {
        let again = fuse(&lanes, &plan, 3, &HashMap::new());
        assert_eq!(again.chunks, first.chunks, "同输入必须同输出");
    }
    let ids: Vec<i64> = first.chunks.iter().map(|chunk| chunk.chunk_id).collect();
    assert_eq!(
        ids,
        vec![101, 102, 103],
        "同 rank 不同 chunk 时按 chunk_id 升序"
    );
}
