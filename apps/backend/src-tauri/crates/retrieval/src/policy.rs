//! 词法规则、意图判定与检索策略参数。
//!
//! 规则表**刻意不引入分词器 / 正则引擎**：`&'static [&'static str]` + 子串匹配
//! 就足够（设计文档 §4.4），这样本 crate 的依赖树保持 serde / thiserror 级别。

use serde::{Deserialize, Serialize};

use crate::error::{RetrievalError, RetrievalResult};
use crate::types::RouteMode;

/// 关系词 → `Intent::Relational`（顺序固定，改动需升 `route_policy_version`）
pub const RELATIONAL_WORDS: &[&str] = &[
    "关联",
    "关系",
    "引用",
    "被引用",
    "依赖",
    "上游",
    "下游",
    "属于",
    "影响",
    "牵连",
    "同系列",
    "衍生",
    "出处",
    "来源",
];

/// 描述词 → `Intent::Descriptive`
pub const DESCRIPTIVE_WORDS: &[&str] = &[
    "是什么",
    "定义",
    "含义",
    "怎么",
    "如何",
    "步骤",
    "说明",
    "总结",
    "概览",
    "区别",
];

/// 模态词 → `source_types`（`(关键词, kind)`，kind 与 V1.7 `source_type` 取值一致）
pub const MODALITY_RULES: &[(&str, &str)] = &[
    ("图片", "image"),
    ("截图", "image"),
    ("照片", "image"),
    ("图纸", "image"),
    ("视频", "video"),
    ("录像", "video"),
    ("录音", "audio"),
    ("音频", "audio"),
    ("时间点", "video"),
];

/// 向量通道过采样倍数（对齐 V1.7 §6.3）
pub const VECTOR_OVERSAMPLE: u8 = 4;
/// 向量通道 RRF 权重（图通道权重来自 `route_graph_weight`）
pub const VECTOR_WEIGHT: f32 = 1.0;
/// Hybrid 模式图通道 k-hop 上限（防爆边）
pub const MAX_GRAPH_DEPTH: u8 = 2;
/// `min_trust` 缺省值（低于该值不做信任加成）
pub const DEFAULT_MIN_TRUST: f32 = 0.05;

/// 查询意图（词法规则判定，纯函数）
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Intent {
    /// 只命中关系词（「A 和 B 有什么关联」）
    Relational,
    /// 只命中描述词（「这份合同的定义是什么」）
    Descriptive,
    /// 两类都命中
    Mixed,
    /// 都没命中
    Neutral,
}

/// 判定查询意图：只做子串匹配，顺序无关、结果确定
#[must_use]
pub fn classify_intent(query: &str) -> Intent {
    let relational = RELATIONAL_WORDS.iter().any(|word| query.contains(word));
    let descriptive = DESCRIPTIVE_WORDS.iter().any(|word| query.contains(word));
    match (relational, descriptive) {
        (true, true) => Intent::Mixed,
        (true, false) => Intent::Relational,
        (false, true) => Intent::Descriptive,
        (false, false) => Intent::Neutral,
    }
}

/// 命中哪些模态词（按 [`MODALITY_RULES`] 固定顺序去重返回 kind）
#[must_use]
pub fn detect_modalities(query: &str) -> Vec<String> {
    let mut kinds: Vec<String> = Vec::new();
    for (word, kind) in MODALITY_RULES {
        if query.contains(word) && !kinds.iter().any(|existing| existing == kind) {
            kinds.push((*kind).to_string());
        }
    }
    kinds
}

/// 解析「第 N 分钟」中的 `N`（秒级时间点的分钟标记）。
///
/// 刻意**不返回绝对时间**：参考时钟在 service 侧（本 crate 必须是纯函数，
/// 不得读时钟，见设计文档 §4.5）。
#[must_use]
pub fn detect_minute_mark(query: &str) -> Option<u32> {
    let marker = "第";
    let mut rest = query;
    while let Some(pos) = rest.find(marker) {
        let after = &rest[pos + marker.len()..];
        let digits_len = after.chars().take_while(char::is_ascii_digit).count();
        if digits_len > 0 {
            let digits: String = after.chars().take(digits_len).collect();
            let tail: String = after.chars().skip(digits_len).take(2).collect();
            if tail.starts_with('分') {
                return digits.parse::<u32>().ok();
            }
        }
        rest = &rest[pos + marker.len()..];
    }
    None
}

/// 从查询里提取「像编号」的锚点 token（`AST-2024-001`、`HT_2023_77`）。
///
/// 只做候选发现，是否真的存在由 service 侧 label 索引精确校验（设计文档 §4.1）。
#[must_use]
pub fn detect_anchor_tokens(query: &str) -> Vec<String> {
    /// 单次扫描的最小长度（太短的 token 噪声大）
    const MIN_LEN: usize = 4;

    let mut tokens: Vec<String> = Vec::new();
    let mut current = String::new();
    for ch in query.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
            current.push(ch);
            continue;
        }
        push_anchor(&current, &mut tokens, MIN_LEN);
        current.clear();
    }
    push_anchor(&current, &mut tokens, MIN_LEN);
    tokens
}

/// 把一个候选 token 收进结果（长度够、含数字、不能是纯数字）
fn push_anchor(token: &str, tokens: &mut Vec<String>, min_len: usize) {
    if token.chars().count() < min_len {
        return;
    }
    let has_digit = token.chars().any(|ch| ch.is_ascii_digit());
    let has_alpha = token.chars().any(|ch| ch.is_ascii_alphabetic());
    let has_sep = token.contains('-') || token.contains('_') || token.contains('/');
    if has_digit && (has_alpha || has_sep) {
        tokens.push(token.to_string());
    }
}

/// 检索策略（由 `[rag]` 段扁平配置映射而来，字段名与配置键一一对应）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RetrievalPolicy {
    /// `route_enabled`
    pub enabled: bool,
    /// `route_default_mode`：`auto` / `vector` / `graph` / `hybrid`
    pub default_mode: String,
    /// `route_policy_version`
    pub policy_version: String,
    /// `route_latency_budget_ms`
    pub latency_budget_ms: u32,
    /// `graph_cost_budget_ms`
    pub graph_cost_budget_ms: u32,
    /// `route_graph_min_nodes`
    pub graph_min_nodes: usize,
    /// `route_graph_depth`
    pub graph_depth: u8,
    /// `route_graph_seed_from_vector`
    pub seed_from_vector: bool,
    /// `route_graph_weight`
    pub graph_weight: f32,
    /// `route_rrf_k`
    pub rrf_k: u32,
    /// `route_trust_lambda`
    pub trust_lambda: f32,
    /// `route_per_doc_chunk_cap`
    pub per_doc_chunk_cap: usize,
    /// `route_fusion`：本期只支持 `rrf`
    pub fusion: String,
}

impl Default for RetrievalPolicy {
    /// **全部默认关闭**：与 `.env.example.toml` 的 `[rag]` 段逐键一致
    fn default() -> Self {
        Self {
            enabled: false,
            default_mode: "auto".to_string(),
            policy_version: "v1".to_string(),
            latency_budget_ms: 800,
            graph_cost_budget_ms: 120,
            graph_min_nodes: 20,
            graph_depth: 1,
            seed_from_vector: true,
            graph_weight: 0.6,
            rrf_k: 60,
            trust_lambda: 0.2,
            per_doc_chunk_cap: 3,
            fusion: "rrf".to_string(),
        }
    }
}

impl RetrievalPolicy {
    /// 显式指定的模式（`auto` 返回 `None`）
    #[must_use]
    pub fn explicit_mode(&self) -> Option<RouteMode> {
        if self.default_mode.trim().eq_ignore_ascii_case("auto") {
            None
        } else {
            RouteMode::parse(&self.default_mode)
        }
    }

    /// 有效 k-hop 深度（clamp 到 `1..=MAX_GRAPH_DEPTH`）
    #[must_use]
    pub fn effective_depth(&self) -> u8 {
        self.graph_depth.clamp(1, MAX_GRAPH_DEPTH)
    }

    /// 图是否已过冷启动阈值
    #[must_use]
    pub const fn graph_ready(&self, graph_nodes: usize) -> bool {
        graph_nodes >= self.graph_min_nodes
    }

    /// 延迟预算是否放得下图通道
    #[must_use]
    pub const fn budget_allows_graph(&self, latency_budget_ms: u32) -> bool {
        latency_budget_ms >= self.graph_cost_budget_ms
    }

    /// 校验配置；非法值直接报错（避免「配置写错却静默降级」）
    ///
    /// # Errors
    ///
    /// - `route_rrf_k = 0`、`route_graph_weight` 为负或非有限数
    /// - `route_graph_depth` 不在 `1..=MAX_GRAPH_DEPTH`
    /// - `route_fusion` 只接受 `rrf`，其余取值（如未实现的 `linear`）报错
    /// - `route_default_mode` 不是 `auto` / `vector` / `graph`
    /// - `route_trust_lambda < 0`、`route_per_doc_chunk_cap = 0`
    pub fn validate(&self) -> RetrievalResult<()> {
        if self.rrf_k == 0 {
            return Err(RetrievalError::InvalidConfig(
                "route_rrf_k 必须 >= 1".to_string(),
            ));
        }
        if !self.graph_weight.is_finite() || self.graph_weight < 0.0 {
            return Err(RetrievalError::InvalidConfig(format!(
                "route_graph_weight 必须是 >= 0 的有限数，当前 {}",
                self.graph_weight
            )));
        }
        if !self.trust_lambda.is_finite() || !(0.0..=1.0).contains(&self.trust_lambda) {
            return Err(RetrievalError::InvalidConfig(format!(
                "route_trust_lambda 必须在 [0,1]，当前 {}",
                self.trust_lambda
            )));
        }
        if self.per_doc_chunk_cap == 0 {
            return Err(RetrievalError::InvalidConfig(
                "route_per_doc_chunk_cap 必须 >= 1".to_string(),
            ));
        }
        if !(1..=MAX_GRAPH_DEPTH).contains(&self.graph_depth) {
            return Err(RetrievalError::InvalidConfig(format!(
                "route_graph_depth 必须在 1..={MAX_GRAPH_DEPTH}，当前 {}",
                self.graph_depth
            )));
        }
        if self.latency_budget_ms == 0 {
            return Err(RetrievalError::InvalidConfig(
                "route_latency_budget_ms 必须 >= 1".to_string(),
            ));
        }
        if !self.fusion.eq_ignore_ascii_case("rrf") {
            return Err(RetrievalError::InvalidConfig(format!(
                "route_fusion 本期只支持 rrf，当前 {}",
                self.fusion
            )));
        }
        if !self.default_mode.trim().eq_ignore_ascii_case("auto")
            && RouteMode::parse(&self.default_mode).is_none()
        {
            return Err(RetrievalError::InvalidConfig(format!(
                "route_default_mode 只能是 auto / vector / graph / hybrid，当前 {}",
                self.default_mode
            )));
        }
        Ok(())
    }
}
