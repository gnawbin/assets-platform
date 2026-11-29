//! 编排：Hybrid 融合、图通道降级、关闭开关时与单通道逐条一致。
//!
//! ```bash
//! cargo test -p retrieval --test retriever
//! ```

use std::collections::HashMap;
use std::future::Future;
use std::sync::Arc;
use std::task::{Context, Poll, Waker};

use async_trait::async_trait;
use retrieval::{
    DocChunkPort, GraphCoverage, GraphHits, GraphLane, HybridRetriever, LaneKind, LaneRequest,
    NodeId, QueryFilters, RetrievalError, RetrievalPolicy, RetrievalQuery, RetrievalResult,
    RetrievedChunk, RouteMode, VectorLane,
};

/// 最小 `block_on`：mock 通道的首个 poll 必然 `Ready`，因此不需要真实 runtime
fn block_on<F: Future>(future: F) -> F::Output {
    let mut future = std::pin::pin!(future);
    let waker = Waker::noop();
    let mut cx = Context::from_waker(waker);
    match future.as_mut().poll(&mut cx) {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("mock 通道不应让出执行权"),
    }
}

struct MockVector {
    chunks: Vec<RetrievedChunk>,
}

#[async_trait]
impl VectorLane for MockVector {
    async fn search(&self, req: &LaneRequest<'_>) -> RetrievalResult<Vec<RetrievedChunk>> {
        assert!(req.top_k >= 1, "通道规格必须至少召回 1 条");
        Ok(self.chunks.clone())
    }
}

struct MockGraph {
    nodes: Vec<(NodeId, f32, Vec<NodeId>)>,
    fail: bool,
}

#[async_trait]
impl GraphLane for MockGraph {
    fn coverage(&self) -> GraphCoverage {
        GraphCoverage::new(120, 480, "g1")
    }

    async fn search(
        &self,
        _req: &LaneRequest<'_>,
        seeds: &[NodeId],
        _depth: u8,
    ) -> RetrievalResult<GraphHits> {
        if self.fail {
            return Err(RetrievalError::lane("graph", "boom"));
        }
        if seeds.is_empty() {
            return Ok(GraphHits::default());
        }
        Ok(GraphHits {
            nodes: self.nodes.clone(),
        })
    }
}

struct MockDocs {
    per_doc: HashMap<NodeId, Vec<RetrievedChunk>>,
}

#[async_trait]
impl DocChunkPort for MockDocs {
    async fn chunks_of(
        &self,
        doc_ids: &[NodeId],
        _filters: &QueryFilters,
        limit_per_doc: usize,
    ) -> RetrievalResult<Vec<RetrievedChunk>> {
        let mut out = Vec::new();
        for doc_id in doc_ids {
            if let Some(chunks) = self.per_doc.get(doc_id) {
                out.extend(chunks.iter().take(limit_per_doc).cloned());
            }
        }
        Ok(out)
    }
}

fn retriever(
    policy: RetrievalPolicy,
    vector: Vec<RetrievedChunk>,
    graph: MockGraph,
    docs: MockDocs,
) -> HybridRetriever {
    HybridRetriever::new(
        policy,
        Arc::new(MockVector { chunks: vector }),
        Arc::new(graph),
        Arc::new(docs),
    )
    .expect("配置合法")
}

fn enabled_policy() -> RetrievalPolicy {
    RetrievalPolicy {
        enabled: true,
        ..RetrievalPolicy::default()
    }
}

#[test]
fn hybrid_merges_vector_and_graph_chunks() {
    let vector = vec![RetrievedChunk::vector(101, 11, 1, 0, 0.92, 240)];
    let graph = MockGraph {
        nodes: vec![(12, 0.9, vec![11, 12])],
        fail: false,
    };
    let mut per_doc: HashMap<NodeId, Vec<RetrievedChunk>> = HashMap::new();
    per_doc.insert(12, vec![RetrievedChunk::vector(201, 12, 1, 0, 0.5, 240)]);
    let docs = MockDocs { per_doc };

    let retriever = retriever(enabled_policy(), vector, graph, docs);
    let mut query = RetrievalQuery::new("本合同与其他合同有什么关联", 5);
    query.anchors = vec![11];
    let outcome = block_on(retriever.retrieve(&query)).expect("检索成功");

    assert_eq!(outcome.plan.mode, RouteMode::Hybrid);
    assert!(!outcome.degraded, "图通道正常时不应降级");
    let ids: Vec<i64> = outcome.chunks.iter().map(|chunk| chunk.chunk_id).collect();
    assert_eq!(ids.len(), 2);
    assert!(ids.contains(&101) && ids.contains(&201));
    let graph_chunk = outcome
        .chunks
        .iter()
        .find(|chunk| chunk.chunk_id == 201)
        .expect("图通道分片应在结果里");
    assert!(
        (graph_chunk.trust - 0.9).abs() < f32::EPSILON,
        "doc 级信任必须打到分片上"
    );
    assert_eq!(outcome.plan_hash.len(), 16);
}

#[test]
fn graph_failure_degrades_without_error() {
    let vector = vec![
        RetrievedChunk::vector(101, 11, 1, 0, 0.92, 240),
        RetrievedChunk::vector(102, 12, 1, 0, 0.90, 240),
    ];
    let graph = MockGraph {
        nodes: vec![(12, 0.9, vec![12])],
        fail: true,
    };
    let retriever = retriever(
        enabled_policy(),
        vector,
        graph,
        MockDocs {
            per_doc: HashMap::new(),
        },
    );

    let mut query = RetrievalQuery::new("这些合同的关联关系", 5);
    query.anchors = vec![11];
    let outcome = block_on(retriever.retrieve(&query)).expect("图通道报错不得冒泡");

    assert_eq!(outcome.plan.mode, RouteMode::Hybrid);
    assert!(outcome.degraded, "图通道失败必须记降级");
    let ids: Vec<i64> = outcome.chunks.iter().map(|chunk| chunk.chunk_id).collect();
    assert_eq!(ids, vec![101, 102], "降级后与向量通道原始序一致");
}

#[test]
fn graph_empty_result_degrades() {
    let vector = vec![RetrievedChunk::vector(101, 11, 1, 0, 0.92, 240)];
    let graph = MockGraph {
        nodes: Vec::new(),
        fail: false,
    };
    let retriever = retriever(
        enabled_policy(),
        vector,
        graph,
        MockDocs {
            per_doc: HashMap::new(),
        },
    );

    let mut query = RetrievalQuery::new("这些合同的关联关系", 5);
    query.anchors = vec![11];
    let outcome = block_on(retriever.retrieve(&query)).expect("图空结果不得报错");

    assert!(outcome.degraded);
    assert_eq!(outcome.chunks.len(), 1);
}

#[test]
fn disabled_policy_is_byte_identical_to_vector_only() {
    let vector = vec![
        RetrievedChunk::vector(101, 11, 1, 0, 0.92, 240),
        RetrievedChunk::vector(102, 12, 1, 1, 0.88, 240),
        RetrievedChunk::vector(103, 13, 1, 2, 0.81, 240),
    ];
    let graph = MockGraph {
        nodes: vec![(12, 0.99, vec![12])],
        fail: false,
    };
    let retriever = retriever(
        RetrievalPolicy::default(),
        vector.clone(),
        graph,
        MockDocs {
            per_doc: HashMap::new(),
        },
    );

    let mut query = RetrievalQuery::new("这些合同的关联关系", 3);
    query.anchors = vec![12];
    let outcome = block_on(retriever.retrieve(&query)).expect("检索成功");

    assert_eq!(outcome.plan.mode, RouteMode::Vector);
    assert!(!outcome.plan.has_graph_lane(), "关闭时不得出现图通道");
    assert!(!outcome.degraded);
    let ids: Vec<i64> = outcome.chunks.iter().map(|chunk| chunk.chunk_id).collect();
    let expected: Vec<i64> = vector.iter().map(|chunk| chunk.chunk_id).collect();
    assert_eq!(ids, expected, "关闭开关必须逐条等于向量通道输出");
    assert!(
        outcome
            .chunks
            .iter()
            .all(|chunk| chunk.trust.abs() < f32::EPSILON),
        "关闭时不得有任何信任加成"
    );
}

#[test]
fn graph_only_mode_is_not_used_by_auto() {
    let retriever = retriever(
        enabled_policy(),
        vec![RetrievedChunk::vector(101, 11, 1, 0, 0.92, 240)],
        MockGraph {
            nodes: vec![(12, 0.9, vec![12])],
            fail: false,
        },
        MockDocs {
            per_doc: HashMap::new(),
        },
    );

    // 中性 + 关系 + 描述意图都不得产出 Graph
    for text in ["随便问问", "这些合同有什么关联", "这个条款怎么解释"] {
        let outcome =
            block_on(retriever.retrieve(&RetrievalQuery::new(text, 5))).expect("检索成功");
        assert_ne!(outcome.plan.mode, RouteMode::Graph, "auto 永不产出纯图");
    }
}

#[test]
fn lane_reports_capture_hits_latency_and_rerank() {
    let vector = vec![
        RetrievedChunk::vector(101, 11, 1, 0, 0.92, 240),
        RetrievedChunk::vector(102, 12, 1, 0, 0.90, 240),
    ];
    let graph = MockGraph {
        nodes: vec![(12, 0.9, vec![12])],
        fail: false,
    };
    let mut per_doc: HashMap<NodeId, Vec<RetrievedChunk>> = HashMap::new();
    per_doc.insert(12, vec![RetrievedChunk::vector(201, 12, 1, 0, 0.5, 240)]);
    let hybrid = retriever(
        enabled_policy(),
        vector.clone(),
        graph,
        MockDocs { per_doc },
    );

    let mut query = RetrievalQuery::new("这些合同的关联关系", 5);
    query.anchors = vec![11];
    let outcome = block_on(hybrid.retrieve(&query)).expect("检索成功");

    assert_eq!(outcome.lanes.len(), 2, "向量与图通道各一份报告");
    let vector_report = &outcome.lanes[0];
    assert_eq!(vector_report.kind, LaneKind::Vector);
    assert_eq!(vector_report.hits, vector.len());
    assert_eq!(
        vector_report.top_k, outcome.plan.lanes[0].top_k,
        "报告的上限必须来自计划规格"
    );
    assert!(!vector_report.degraded, "向量通道失败会直接上抛，不会降级");

    let graph_report = &outcome.lanes[1];
    assert_eq!(graph_report.kind, LaneKind::Graph);
    assert_eq!(graph_report.hits, 1, "图通道命中 1 条展开分片");
    assert!(!graph_report.degraded);

    let lane_total: u64 = outcome.lanes.iter().map(|report| report.ms).sum();
    assert!(
        outcome.elapsed_ms >= lane_total,
        "总耗时不得小于各通道耗时之和（串行执行）"
    );
    assert!(
        outcome.rerank_moved <= outcome.chunks.len(),
        "重排数不可能超过结果条数"
    );

    // 单通道：只有一份报告，且不得出现「重排」
    let plain = retriever(
        RetrievalPolicy::default(),
        vector,
        MockGraph {
            nodes: Vec::new(),
            fail: false,
        },
        MockDocs {
            per_doc: HashMap::new(),
        },
    );
    let outcome = block_on(plain.retrieve(&RetrievalQuery::new("随便问问", 3))).expect("检索成功");
    assert_eq!(outcome.lanes.len(), 1);
    assert_eq!(outcome.lanes[0].kind, LaneKind::Vector);
    assert_eq!(outcome.rerank_moved, 0, "单通道名次与向量通道逐条一致");
}

#[test]
fn query_override_switches_plan_without_config_change() {
    let retriever = retriever(
        enabled_policy(),
        vec![RetrievedChunk::vector(101, 11, 1, 0, 0.92, 240)],
        MockGraph {
            nodes: Vec::new(),
            fail: false,
        },
        MockDocs {
            per_doc: HashMap::new(),
        },
    );

    // 中性意图默认单通道；请求级覆写 Hybrid 后必须出现图通道
    let auto = block_on(retriever.retrieve(&RetrievalQuery::new("随便问问", 3))).expect("检索成功");
    assert_eq!(auto.plan.mode, RouteMode::Vector);
    assert_eq!(auto.lanes.len(), 1);

    let forced = block_on(
        retriever.retrieve(&RetrievalQuery::new("随便问问", 3).with_mode(RouteMode::Hybrid)),
    )
    .expect("检索成功");
    assert_eq!(forced.plan.mode, RouteMode::Hybrid, "覆写必须改变计划");
    assert_eq!(forced.lanes.len(), 2);
    assert!(forced.degraded, "无图数据时 Hybrid 记降级");
    assert!(
        forced
            .plan
            .reasons
            .contains(&retrieval::RouteReason::ExplicitMode(RouteMode::Hybrid))
    );
}
