//! 路由与融合的数据类型。
//!
//! 所有结构体都 `Serialize`：`RoutePlan` 会被序列化成「计划快照」写入日志与
//! explain，`plan_hash` 也基于其规范化 JSON（见 [`crate::route::plan_hash`]）。

use serde::{Deserialize, Serialize};

use crate::policy::Intent;

/// 图节点 ID（沿用 Snowflake `i64`；V1.7 的 `doc_id` 是 TEXT，映射见设计文档 §7）
pub type NodeId = i64;

/// 检索模式
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RouteMode {
    /// 仅向量通道（= 改造前行为）
    Vector,
    /// 仅图通道（只有显式 `route_default_mode=graph` 才会出现）
    Graph,
    /// 向量 + 图通道融合
    Hybrid,
}

impl RouteMode {
    /// 稳定字符串（缓存 key / 指标标签用）
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Vector => "vector",
            Self::Graph => "graph",
            Self::Hybrid => "hybrid",
        }
    }

    /// 解析配置字符串；未知值返回 `None`（调用方决定报错还是回落 `auto`）
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "vector" | "vector_only" => Some(Self::Vector),
            "graph" | "graph_only" => Some(Self::Graph),
            "hybrid" => Some(Self::Hybrid),
            _ => None,
        }
    }
}

/// 通道种类。`Lexical` / `ImageVector` 为预留（V1.8+），本期不产出。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LaneKind {
    /// 向量通道（pgvector `<=>`）
    Vector,
    /// 图通道（trustgraph-lite k-hop + 信任传播）
    Graph,
    /// 预留：关键词通道（`pg_trgm` / `tsvector`）
    Lexical,
    /// 预留：图像向量通道（V1.8 TEI）
    ImageVector,
}

impl LaneKind {
    /// 稳定字符串（指标标签用）
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Vector => "vector",
            Self::Graph => "graph",
            Self::Lexical => "lexical",
            Self::ImageVector => "image_vector",
        }
    }

    /// 是否已实现（未实现的通道不得进入 `RoutePlan`）
    #[must_use]
    pub const fn is_implemented(self) -> bool {
        matches!(self, Self::Vector | Self::Graph)
    }
}

/// 图通道的 seed 来源
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeedSource {
    /// 查询里的锚点（资产编号 / 合同号 / 文档标题）精确命中
    Anchors,
    /// 向量通道 top-N 命中的文档节点
    VectorTopN,
}

/// 单通道召回规格
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LaneSpec {
    /// 通道种类
    pub kind: LaneKind,
    /// RRF 权重（`vector=1.0`、`graph=route_graph_weight`）
    pub weight: f32,
    /// 本通道召回上限（含过采样）
    pub top_k: usize,
    /// 向量过采样倍数（默认 4，对齐 V1.7 §6.3）；图通道为 1
    pub oversample: u8,
    /// k-hop 深度（图通道有效；Hybrid 默认 1，上限 2）
    pub depth: u8,
    /// seed 来源
    pub seed_from: SeedSource,
}

impl LaneSpec {
    /// 图通道是否由锚点起跳
    #[must_use]
    pub const fn seeds_from_anchors(&self) -> bool {
        matches!(self.seed_from, SeedSource::Anchors)
    }
}

/// 融合算法
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FusionKind {
    /// Reciprocal Rank Fusion，`k` 默认 60
    Rrf {
        /// 平滑常数
        k: u32,
    },
    /// 预留：线性加权（本期不使用，配置 `linear` 会被校验拒绝）
    Linear,
}

impl FusionKind {
    /// RRF 的 k 值（`Linear` 返回 `None`）
    #[must_use]
    pub const fn rrf_k(self) -> Option<u32> {
        match self {
            Self::Rrf { k } => Some(k),
            Self::Linear => None,
        }
    }
}

/// doc 级信任加成参数
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TrustRerank {
    /// `final = rrf * (1 + lambda * trust)`，默认 0.2
    pub lambda: f32,
    /// 低于该信任分不参与加成（防噪声放大）
    pub min_trust: f32,
}

/// 下推到通道的过滤条件
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueryFilters {
    /// 模态过滤：`text` / `pdf` / `document` / `image` / `audio` / `video`
    pub source_types: Vec<String>,
    /// 时间窗起点（毫秒，含）
    pub start_ms: Option<i64>,
    /// 时间窗终点（毫秒，含）
    pub end_ms: Option<i64>,
    /// 目录树节点（`bind_tree_node_id`）
    pub tree_node_id: Option<i64>,
    /// 知识类型过滤（`document_chunk.okf_type`：合同 / 制度 / 报告…），与模态正交
    ///
    /// `None` 时不参与序列化，因此 `route_enabled=false` 的 `plan_hash` 与加字段前
    /// 逐字节一致（`tests/route_plan.rs` 的哈希用例守护）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub okf_type: Option<String>,
    /// 权限指纹（沿用 V1.7 七元组）
    pub perm_hash: String,
}

impl QueryFilters {
    /// 是否带模态过滤（空数组表示不过滤）
    #[must_use]
    pub const fn has_source_filter(&self) -> bool {
        !self.source_types.is_empty()
    }

    /// 是否带时间窗
    #[must_use]
    pub const fn has_time_window(&self) -> bool {
        self.start_ms.is_some() || self.end_ms.is_some()
    }
}

/// 预算
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Budget {
    /// prompt 侧 token 上限（截断用）
    pub max_tokens: i32,
    /// 条数上限（与 `top_k` 取小）
    pub max_items: usize,
}

impl Default for Budget {
    fn default() -> Self {
        Self {
            max_tokens: 4096,
            max_items: 10,
        }
    }
}

/// 时间窗（毫秒，含边界）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimeWindow {
    /// 起点
    pub start_ms: i64,
    /// 终点
    pub end_ms: i64,
}

/// 路由决策原因（写日志 / explain，**不参与 `plan_hash`**）
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RouteReason {
    /// `route_enabled=false`，强制单通道
    RouteDisabled,
    /// 图节点数不足，冷启动保护
    GraphColdStart {
        /// 当前图节点数
        nodes: usize,
    },
    /// 延迟预算放不下图通道（`latency_budget_ms < graph_cost_budget_ms`）
    BudgetGuard,
    /// 命中关系词
    IntentRelational,
    /// 命中描述词
    IntentDescriptive,
    /// 关系词与描述词同时命中
    IntentMixed,
    /// 锚点精确命中
    AnchorsFound {
        /// 锚点个数
        count: usize,
    },
    /// 无锚点，改用向量 top-N 作为 seed
    NoAnchorsSeedFromVector,
    /// 模态过滤已下推
    ModalityFilter {
        /// 命中的模态 kind
        kinds: Vec<String>,
    },
    /// 上层显式指定模式
    ExplicitMode(RouteMode),
}

/// 路由计划（缓存 key 的语义载体）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoutePlan {
    /// 检索模式
    pub mode: RouteMode,
    /// 参与的通道（顺序固定：vector 在前，graph 在后）
    pub lanes: Vec<LaneSpec>,
    /// 融合算法
    pub fusion: FusionKind,
    /// 信任加成参数（单通道时为 `None`）
    pub trust: Option<TrustRerank>,
    /// 下推过滤条件
    pub filters: QueryFilters,
    /// 预算
    pub budget: Budget,
    /// 词法规则版本（进 `plan_hash`）
    pub policy_version: String,
    /// 解释信息，**不参与缓存 key 哈希**（见设计文档 §4.6）
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reasons: Vec<RouteReason>,
}

impl RoutePlan {
    /// 是否只有向量通道（= 现状行为）
    #[must_use]
    pub fn is_vector_only(&self) -> bool {
        self.mode == RouteMode::Vector
    }

    /// 取某通道的规格
    #[must_use]
    pub fn lane(&self, kind: LaneKind) -> Option<&LaneSpec> {
        self.lanes.iter().find(|spec| spec.kind == kind)
    }

    /// 计划里是否含图通道
    #[must_use]
    pub fn has_graph_lane(&self) -> bool {
        self.lanes
            .iter()
            .any(|spec| matches!(spec.kind, LaneKind::Graph))
    }

    /// 解释原因是否包含某类（日志断言用）
    #[must_use]
    pub fn has_reason(&self, predicate: impl Fn(&RouteReason) -> bool) -> bool {
        self.reasons.iter().any(predicate)
    }
}

/// 路由输入信号（纯数据，便于单测构造）
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RouteSignal {
    /// 查询意图
    pub intent: Intent,
    /// 锚点（已排序去重；空表示无锚点）
    pub anchors: Vec<NodeId>,
    /// 命中的模态 kind（`image` / `audio` / `video` …）
    pub modality: Vec<String>,
    /// 时间窗（来自模态词「第 N 分钟」等）
    pub time_window: Option<TimeWindow>,
    /// 下推过滤
    pub filters: QueryFilters,
    /// 预算
    pub budget: Budget,
    /// 当前租户图节点数
    pub graph_nodes: usize,
    /// 当前租户图边数
    pub graph_edges: usize,
    /// 本次请求的延迟预算（毫秒）
    pub latency_budget_ms: u32,
    /// 本次请求的 `top_k`（通道规格按过采样倍率推导）
    pub top_k: usize,
}

/// 单通道执行报告（耗时 / 命中数 / 是否降级）
///
/// `Serialize` 供 explain 与指标日志（`rag_lane_latency_ms`）使用；内核只负责
/// 采集，不做任何聚合——门槛判定由 service 侧按 `route_mode` 标签聚合。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LaneReport {
    /// 通道种类
    pub kind: LaneKind,
    /// 本通道召回上限（已含过采样）
    pub top_k: usize,
    /// 实际命中条数（图通道 = 按 `per_doc_chunk_cap` 展开后的分片数）
    pub hits: usize,
    /// 通道耗时（毫秒；串行执行，各通道之和 ≤ 请求总耗时）
    pub ms: u64,
    /// 本通道是否降级（图通道无 seed / 空结果 / 报错）
    pub degraded: bool,
}

/// 通道召回的一条分片
///
/// `content_chars` 只记录正文字符数（token 估算用），**不携带正文**——
/// 正文统一在 service 侧 hydrate（设计文档 §9.3）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RetrievedChunk {
    /// 分片主键（现状 BIGINT；V1.7 TEXT 在 service 侧映射为稳定 i64）
    pub chunk_id: i64,
    /// 文档主键（图节点 ID 的映射来源，见 §7）
    pub doc_id: i64,
    /// 资产主键（`document_chunk.asset_id`，可空时置 0）
    pub asset_id: i64,
    /// 文档版本（越大越新）
    pub doc_version: i32,
    /// 分片序号
    pub chunk_index: i32,
    /// 原始相似度（仅向量通道有意义；图通道为 0.0）
    pub similarity: f32,
    /// 产出该分片的通道
    pub lane: LaneKind,
    /// doc 级信任分（图通道给出，`[0,1]`；向量通道为 0.0）
    pub trust: f32,
    /// 正文字符数（token 估算 = `chars / 2`）
    pub content_chars: usize,
}

impl RetrievedChunk {
    /// 构造一条向量通道命中
    #[must_use]
    pub const fn vector(
        chunk_id: i64,
        doc_id: i64,
        doc_version: i32,
        chunk_index: i32,
        similarity: f32,
        content_chars: usize,
    ) -> Self {
        Self {
            chunk_id,
            doc_id,
            asset_id: 0,
            doc_version,
            chunk_index,
            similarity,
            lane: LaneKind::Vector,
            trust: 0.0,
            content_chars,
        }
    }

    /// 构造一条图通道命中（`similarity` 恒为 0.0）
    #[must_use]
    pub const fn graph(
        chunk_id: i64,
        doc_id: i64,
        doc_version: i32,
        chunk_index: i32,
        trust: f32,
        content_chars: usize,
    ) -> Self {
        Self {
            chunk_id,
            doc_id,
            asset_id: 0,
            doc_version,
            chunk_index,
            similarity: 0.0,
            lane: LaneKind::Graph,
            trust,
            content_chars,
        }
    }

    /// 设置资产 ID
    #[must_use]
    pub const fn with_asset(mut self, asset_id: i64) -> Self {
        self.asset_id = asset_id;
        self
    }

    /// 估算该分片的 token 数（无估算器时按 `chars / 2`，至少 1）
    #[must_use]
    pub const fn est_tokens(&self) -> usize {
        crate::fusion::estimate_tokens(self.content_chars)
    }
}
