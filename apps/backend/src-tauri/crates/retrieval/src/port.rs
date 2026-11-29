//! 通道端口。
//!
//! 本 crate 只定义 trait，**不提供**任何 SQL / HTTP / 图内核实现：向量通道
//! （`LegacyScanLane` / `DocumentChunkLane` / `RagChunkLane`）与图通道
//! （`GraphLaneImpl`）都在 `service` 侧，见设计文档 §5.2.2 与 §5.3。

use std::sync::Arc;

use async_trait::async_trait;

use crate::error::RetrievalResult;
use crate::types::{Budget, NodeId, QueryFilters, RetrievedChunk};

/// 通道请求（借用，避免热路径复制 query）
pub struct LaneRequest<'a> {
    /// 原始查询文本（图通道的锚点匹配可能用到）
    pub query: &'a str,
    /// 查询向量（`RAG_USE_VECTOR=false` 时为 `None`，走扫表复刻）
    pub query_vector: Option<Arc<Vec<f32>>>,
    /// 本通道召回上限（已含过采样）
    pub top_k: usize,
    /// 过采样倍数
    pub oversample: u8,
    /// 下推过滤（含 `perm_hash` 与模态 / 时间窗）
    pub filters: &'a QueryFilters,
    /// 预算
    pub budget: Budget,
}

/// 向量通道
#[async_trait]
pub trait VectorLane: Send + Sync {
    /// 召回分片，**必须**按通道内相关度降序返回（RRF 依赖 rank）
    async fn search(&self, req: &LaneRequest<'_>) -> RetrievalResult<Vec<RetrievedChunk>>;
}

/// 图规模（供路由做冷启动判断，也进日志）
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GraphCoverage {
    /// 节点数
    pub nodes: usize,
    /// 边数
    pub edges: usize,
    /// 版本（由 `max(updated_at)` + 计数派生）
    pub version: String,
}

impl GraphCoverage {
    /// 构造
    #[must_use]
    pub fn new(nodes: usize, edges: usize, version: impl Into<String>) -> Self {
        Self {
            nodes,
            edges,
            version: version.into(),
        }
    }
}

/// 图通道命中：只到「节点（文档 / 资产）」粒度，映射到分片由 §6.5 的规则做
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GraphHits {
    /// `(节点, 信任分, 到 seed 的路径)`，按信任分降序、`NodeId` 升序稳定排序
    pub nodes: Vec<(NodeId, f32, Vec<NodeId>)>,
}

impl GraphHits {
    /// 是否为空（图不可用 / 无命中）
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// 取前 `limit` 个节点 ID（保持入参顺序：信任分降序）
    #[must_use]
    pub fn doc_ids(&self, limit: usize) -> Vec<NodeId> {
        let mut ids: Vec<NodeId> = Vec::with_capacity(self.nodes.len().min(limit.max(1)));
        for (node, _trust, _path) in &self.nodes {
            if ids.len() >= limit.max(1) {
                break;
            }
            if !ids.contains(node) {
                ids.push(*node);
            }
        }
        ids
    }

    /// 某节点的信任分（不存在返回 `None`）
    #[must_use]
    pub fn trust_of(&self, node: NodeId) -> Option<f32> {
        self.nodes
            .iter()
            .find(|(candidate, _trust, _path)| *candidate == node)
            .map(|(_node, trust, _path)| *trust)
    }
}

/// 图通道
#[async_trait]
pub trait GraphLane: Send + Sync {
    /// 当前租户图规模（O(1)，供路由决策）
    fn coverage(&self) -> GraphCoverage;

    /// k-hop 召回。`Ok(GraphHits::default())` 表示图不可用 / 为空，
    /// 调用方按降级处理，**不报错**（§5.5）
    async fn search(
        &self,
        req: &LaneRequest<'_>,
        seeds: &[NodeId],
        depth: u8,
    ) -> RetrievalResult<GraphHits>;
}

/// 文档 → 分片的水合端口（图通道只给节点，分片由这里取）
#[async_trait]
pub trait DocChunkPort: Send + Sync {
    /// 取若干文档的分片（每个文档最多 `limit_per_doc` 条，按 `chunk_index` 升序）
    async fn chunks_of(
        &self,
        doc_ids: &[NodeId],
        filters: &QueryFilters,
        limit_per_doc: usize,
    ) -> RetrievalResult<Vec<RetrievedChunk>>;
}

/// R3 未落地前的图通道兜底：永远空，等价于关闭图通道
#[derive(Debug, Clone, Copy, Default)]
pub struct NoopGraphLane;

impl NoopGraphLane {
    /// 构造
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

#[async_trait]
impl GraphLane for NoopGraphLane {
    fn coverage(&self) -> GraphCoverage {
        GraphCoverage::default()
    }

    async fn search(
        &self,
        _req: &LaneRequest<'_>,
        _seeds: &[NodeId],
        _depth: u8,
    ) -> RetrievalResult<GraphHits> {
        Ok(GraphHits::default())
    }
}

/// 未接入水合实现时的兜底：图节点无法映射到分片 → 等价于图通道无贡献
#[derive(Debug, Clone, Copy, Default)]
pub struct NoopDocChunkPort;

impl NoopDocChunkPort {
    /// 构造
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

#[async_trait]
impl DocChunkPort for NoopDocChunkPort {
    async fn chunks_of(
        &self,
        _doc_ids: &[NodeId],
        _filters: &QueryFilters,
        _limit_per_doc: usize,
    ) -> RetrievalResult<Vec<RetrievedChunk>> {
        Ok(Vec::new())
    }
}
