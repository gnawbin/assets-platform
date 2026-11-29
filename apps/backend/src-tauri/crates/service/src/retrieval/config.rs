//! 混合路由配置：`.env.toml` 的 `[rag]` 段（经 `bootstrap::config::apply_table`
//! 映射为 `RAG_*` 环境变量）→ `RetrievalPolicy`。
//!
//! 两条硬约束（设计文档 §10）：
//!
//! 1. **必须扁平**：`apply_table` 只映射标量，`[rag.route]` 这类子表会被静默丢弃，
//!    所以本结构是 24 个平铺字段，不引入子结构；
//! 2. **默认全关**：`route_enabled = false` 时检索行为与改造前逐条一致
//!    （`mod.rs` 的 `route_disabled_matches_legacy_exactly` golden test 守护）。

use retrieval::{Budget, RetrievalPolicy};

/// 现状存储形态：`document_chunk` 扫表
pub const RAG_STORE_DOCUMENT_CHUNK: &str = "document_chunk";
/// V1.7 存储形态：`rag_chunk`（尚未落地，配置该值会 fail-fast）
pub const RAG_STORE_RAG_CHUNK: &str = "rag_chunk";

/// `[rag]` 段的全部配置（设计文档 §10.2）
///
/// 字段名 = 环境变量名去掉 `RAG_` 前缀后的小写形式，例如
/// `route_enabled` ↔ `RAG_ROUTE_ENABLED`。
#[derive(Debug, Clone, PartialEq)]
// 配置结构刻意平铺：拆成 `RouteConfig` / `GraphConfig` 子结构会让 `apply_table`
// 无法映射（嵌套表被 `_ => continue` 丢弃），这是设计文档 §10.1 的硬约束。
#[allow(clippy::struct_excessive_bools)]
pub struct RetrievalSettings {
    /// `route_enabled`：总开关，`false` 时逐条等同改造前
    pub route_enabled: bool,
    /// `route_default_mode`：`auto` / `vector` / `graph` / `hybrid`
    pub route_default_mode: String,
    /// `route_shadow_enabled`：影子模式（只记录差异，不改变返回；仅 `route_enabled=false`
    /// 时生效，见 [`Self::shadow_active`] 与 §11.3 S1）
    pub route_shadow_enabled: bool,
    /// `route_allowlist`：S2 灰度白名单（逗号分隔的租户 schema；**空 = 全部走基线**）
    ///
    /// 与 `route_enabled` 的分工：总开关管「全量」，白名单管「灰度」。命中白名单的租户
    /// 走路由内核，其余仍走基线内核——两者在同一进程内并存（见 `RetrievalService`）。
    /// 清空该值即瞬时回滚（无需重启进程内状态），所以运维必须能一键清空。
    pub route_allowlist: Vec<String>,
    /// `route_policy_version`：词法规则版本，进 `plan_hash`
    pub route_policy_version: String,
    /// `route_latency_budget_ms`：整条检索链路预算
    pub route_latency_budget_ms: u32,
    /// `graph_cost_budget_ms`：低于该值直接关图通道
    pub graph_cost_budget_ms: u32,
    /// `route_graph_min_nodes`：空图 / 冷启动保护
    pub route_graph_min_nodes: usize,
    /// `route_graph_depth`：k-hop 深度（1–2）
    pub route_graph_depth: u8,
    /// `route_graph_seed_from_vector`：无锚点时用向量 TopN 作 seed
    pub route_graph_seed_from_vector: bool,
    /// `route_graph_weight`：RRF 中图通道权重
    pub route_graph_weight: f32,
    /// `route_fusion`：本期只支持 `rrf`
    pub route_fusion: String,
    /// `route_rrf_k`：RRF 平滑常数
    pub route_rrf_k: u32,
    /// `route_trust_lambda`：信任加成系数
    pub route_trust_lambda: f32,
    /// `route_per_doc_chunk_cap`：单文档分片上限
    pub route_per_doc_chunk_cap: usize,
    /// `rag_store`：`document_chunk` / `rag_chunk`
    pub rag_store: String,
    /// `graph_cache_ttl_sec`：图快照 TTL（R3 生效）
    pub graph_cache_ttl_sec: u64,
    /// `graph_cache_max_tenants`：图缓存租户上限（R3 生效）
    pub graph_cache_max_tenants: usize,
    /// `graph_cache_max_edges`：图缓存加权容量（R3 生效）
    pub graph_cache_max_edges: usize,
    /// `graph_max_nodes`：构图节点上限，超限放弃图通道（R3 生效）
    pub graph_max_nodes: usize,
    /// `graph_build_timeout_ms`：构图超时（R3 生效）
    pub graph_build_timeout_ms: u64,
    /// `auto_link_enabled`：自动关联边总开关（R6 生效）
    pub auto_link_enabled: bool,
    /// `auto_link_threshold`：文档级相似度阈值（R6 生效）
    pub auto_link_threshold: f32,
    /// `auto_link_top_n`：每文档最多关联数（R6 生效）
    pub auto_link_top_n: usize,
}

impl Default for RetrievalSettings {
    /// 与 `.env.example.toml` 的 `[rag]` 段逐键一致（全部关闭）
    fn default() -> Self {
        Self {
            route_enabled: false,
            route_default_mode: "auto".to_string(),
            route_shadow_enabled: false,
            route_allowlist: Vec::new(),
            route_policy_version: "v1".to_string(),
            route_latency_budget_ms: 800,
            graph_cost_budget_ms: 120,
            route_graph_min_nodes: 20,
            route_graph_depth: 1,
            route_graph_seed_from_vector: true,
            route_graph_weight: 0.6,
            route_fusion: "rrf".to_string(),
            route_rrf_k: 60,
            route_trust_lambda: 0.2,
            route_per_doc_chunk_cap: 3,
            rag_store: RAG_STORE_DOCUMENT_CHUNK.to_string(),
            graph_cache_ttl_sec: 300,
            graph_cache_max_tenants: 16,
            graph_cache_max_edges: 200_000,
            graph_max_nodes: 200_000,
            graph_build_timeout_ms: 3000,
            auto_link_enabled: false,
            auto_link_threshold: 0.78,
            auto_link_top_n: 8,
        }
    }
}

impl RetrievalSettings {
    /// 从进程环境变量读取（`RAG_ROUTE_*` 等）
    ///
    /// # Errors
    ///
    /// 任一配置项无法解析为期望类型时返回错误（fail-fast，与 §10.4 一致）。
    pub fn from_env() -> Result<Self, String> {
        Self::from_lookup(|key| std::env::var(key).ok())
    }

    /// 从自定义查找函数读取（单测注入用，避免依赖进程环境变量）
    ///
    /// # Errors
    ///
    /// 同 [`Self::from_env`]。
    pub fn from_lookup<F>(lookup: F) -> Result<Self, String>
    where
        F: Fn(&str) -> Option<String>,
    {
        let d = Self::default();
        Ok(Self {
            route_enabled: boolean(&lookup, "RAG_ROUTE_ENABLED", d.route_enabled)?,
            route_default_mode: text(&lookup, "RAG_ROUTE_DEFAULT_MODE", &d.route_default_mode),
            route_shadow_enabled: boolean(
                &lookup,
                "RAG_ROUTE_SHADOW_ENABLED",
                d.route_shadow_enabled,
            )?,
            route_allowlist: allowlist(&lookup, "RAG_ROUTE_ALLOWLIST"),
            route_policy_version: text(
                &lookup,
                "RAG_ROUTE_POLICY_VERSION",
                &d.route_policy_version,
            ),
            route_latency_budget_ms: number(
                &lookup,
                "RAG_ROUTE_LATENCY_BUDGET_MS",
                d.route_latency_budget_ms,
            )?,
            graph_cost_budget_ms: number(
                &lookup,
                "RAG_GRAPH_COST_BUDGET_MS",
                d.graph_cost_budget_ms,
            )?,
            route_graph_min_nodes: number(
                &lookup,
                "RAG_ROUTE_GRAPH_MIN_NODES",
                d.route_graph_min_nodes,
            )?,
            route_graph_depth: number(&lookup, "RAG_ROUTE_GRAPH_DEPTH", d.route_graph_depth)?,
            route_graph_seed_from_vector: boolean(
                &lookup,
                "RAG_ROUTE_GRAPH_SEED_FROM_VECTOR",
                d.route_graph_seed_from_vector,
            )?,
            route_graph_weight: number(&lookup, "RAG_ROUTE_GRAPH_WEIGHT", d.route_graph_weight)?,
            route_fusion: text(&lookup, "RAG_ROUTE_FUSION", &d.route_fusion),
            route_rrf_k: number(&lookup, "RAG_ROUTE_RRF_K", d.route_rrf_k)?,
            route_trust_lambda: number(&lookup, "RAG_ROUTE_TRUST_LAMBDA", d.route_trust_lambda)?,
            route_per_doc_chunk_cap: number(
                &lookup,
                "RAG_ROUTE_PER_DOC_CHUNK_CAP",
                d.route_per_doc_chunk_cap,
            )?,
            // `apply_table` 是「段名_键名」大写拼接，所以 `[rag] rag_store` → `RAG_RAG_STORE`；
            // 不要"修正"成 `RAG_STORE`，那会让 `.env.toml` 的配置静默失效。
            rag_store: text(&lookup, "RAG_RAG_STORE", &d.rag_store),
            graph_cache_ttl_sec: number(&lookup, "RAG_GRAPH_CACHE_TTL_SEC", d.graph_cache_ttl_sec)?,
            graph_cache_max_tenants: number(
                &lookup,
                "RAG_GRAPH_CACHE_MAX_TENANTS",
                d.graph_cache_max_tenants,
            )?,
            graph_cache_max_edges: number(
                &lookup,
                "RAG_GRAPH_CACHE_MAX_EDGES",
                d.graph_cache_max_edges,
            )?,
            graph_max_nodes: number(&lookup, "RAG_GRAPH_MAX_NODES", d.graph_max_nodes)?,
            graph_build_timeout_ms: number(
                &lookup,
                "RAG_GRAPH_BUILD_TIMEOUT_MS",
                d.graph_build_timeout_ms,
            )?,
            auto_link_enabled: boolean(&lookup, "RAG_AUTO_LINK_ENABLED", d.auto_link_enabled)?,
            auto_link_threshold: number(&lookup, "RAG_AUTO_LINK_THRESHOLD", d.auto_link_threshold)?,
            auto_link_top_n: number(&lookup, "RAG_AUTO_LINK_TOP_N", d.auto_link_top_n)?,
        })
    }

    /// 是否走「改造前基线」（`route_enabled = false`）
    #[must_use]
    pub const fn is_legacy_baseline(&self) -> bool {
        !self.route_enabled
    }

    /// 影子模式是否生效（§11.3 S1 / S2）
    ///
    /// 条件：`route_shadow_enabled=true` **且** `route_enabled=false`。满足时有两种方向，
    /// 由 [`Self::shadow_compares_baseline`] 决定：
    ///
    /// - 白名单为空（S1）：影子跑路由内核，量「若开启会怎样」；
    /// - 白名单非空（S2）：影子跑**基线**内核，量「放开后丢了什么」（反向影子）。
    ///
    /// 总开关已经打开时不再做影子：影子计划与真实计划同源，对比没有信息量，
    /// 只会白白多打一次通道查询。
    #[must_use]
    pub const fn shadow_active(&self) -> bool {
        self.route_shadow_enabled && !self.route_enabled
    }

    /// 本次检索的预算
    ///
    /// `routed = false`（该租户走基线）时**不按 token 截断**：改造前的 SQL 也没有
    /// `max_tokens` 约束，只有 `LIMIT top_k`；因此 `max_items` 恒等于 `top_k`，
    /// `max_tokens` 置为 `i32::MAX`——否则 golden test 会在长文本上被截断（与改造前不一致）。
    ///
    /// `routed` 必须由调用方按**租户**给出（[`Self::routing_active_for`]），不能只看
    /// 总开关：S2 白名单下同一进程里两种口径同时存在。
    #[must_use]
    pub fn budget_for(&self, routed: bool, max_tokens: i32, top_k: usize) -> Budget {
        Budget {
            max_tokens: if routed { max_tokens.max(1) } else { i32::MAX },
            max_items: top_k.max(1),
        }
    }

    /// 取值范围校验（§10.2 / §10.4，启动期 fail-fast）
    ///
    /// # Errors
    ///
    /// 任一项越界或枚举非法时返回可读错误。
    pub fn validate(&self) -> Result<(), String> {
        check_range(
            "route_latency_budget_ms",
            self.route_latency_budget_ms,
            100,
            5000,
        )?;
        check_range("graph_cost_budget_ms", self.graph_cost_budget_ms, 10, 2000)?;
        check_range(
            "route_graph_min_nodes",
            self.route_graph_min_nodes,
            0,
            1_000_000,
        )?;
        check_range(
            "route_graph_depth",
            self.route_graph_depth,
            1,
            retrieval::MAX_GRAPH_DEPTH,
        )?;
        check_range("route_rrf_k", self.route_rrf_k, 1, 1000)?;
        check_range(
            "route_per_doc_chunk_cap",
            self.route_per_doc_chunk_cap,
            1,
            20,
        )?;
        check_range("graph_cache_ttl_sec", self.graph_cache_ttl_sec, 10, 3600)?;
        check_range(
            "graph_cache_max_tenants",
            self.graph_cache_max_tenants,
            1,
            256,
        )?;
        check_range(
            "graph_cache_max_edges",
            self.graph_cache_max_edges,
            1_000,
            5_000_000,
        )?;
        check_range("graph_max_nodes", self.graph_max_nodes, 1_000, 5_000_000)?;
        check_range(
            "graph_build_timeout_ms",
            self.graph_build_timeout_ms,
            100,
            60_000,
        )?;
        check_range("auto_link_top_n", self.auto_link_top_n, 1, 50)?;

        check_unit("route_graph_weight", self.route_graph_weight)?;
        check_unit("route_trust_lambda", self.route_trust_lambda)?;
        check_unit("auto_link_threshold", self.auto_link_threshold)?;

        if !self.route_fusion.eq_ignore_ascii_case("rrf") {
            return Err(format!(
                "route_fusion 本期只支持 rrf，当前 {}",
                self.route_fusion
            ));
        }
        if !self.route_default_mode.trim().eq_ignore_ascii_case("auto")
            && retrieval::RouteMode::parse(&self.route_default_mode).is_none()
        {
            return Err(format!(
                "route_default_mode 只能是 auto / vector / graph / hybrid，当前 {}",
                self.route_default_mode
            ));
        }
        for entry in &self.route_allowlist {
            if !is_schema_name(entry) {
                return Err(format!(
                    "route_allowlist 含非法租户 schema：{entry}（只允许小写字母 / 数字 / 下划线，不以数字开头，长度 ≤ 63）"
                ));
            }
        }
        match self.rag_store.trim() {
            RAG_STORE_DOCUMENT_CHUNK => Ok(()),
            RAG_STORE_RAG_CHUNK => Err(format!(
                "rag_store={RAG_STORE_RAG_CHUNK} 尚未落地（V1.7 rag_chunk 未上线），请保持 {RAG_STORE_DOCUMENT_CHUNK}"
            )),
            other => Err(format!(
                "rag_store 只能是 {RAG_STORE_DOCUMENT_CHUNK} / {RAG_STORE_RAG_CHUNK}，当前 {other}"
            )),
        }
    }

    /// 配置 → 路由策略
    ///
    /// `route_enabled = false` 时把 `per_doc_chunk_cap` 置为 `usize::MAX`：单通道基线
    /// 不允许因为「单文档分片上限」丢召回，否则与改造前不一致（R1 golden test 的
    /// 核心断言之一）。
    ///
    /// # Errors
    ///
    /// 见 [`Self::validate`]；`RetrievalPolicy::validate` 的失败也会转成字符串。
    pub fn to_policy(&self) -> Result<RetrievalPolicy, String> {
        self.validate()?;
        let mut policy = RetrievalPolicy {
            enabled: self.route_enabled,
            default_mode: self.route_default_mode.clone(),
            policy_version: self.route_policy_version.clone(),
            latency_budget_ms: self.route_latency_budget_ms,
            graph_cost_budget_ms: self.graph_cost_budget_ms,
            graph_min_nodes: self.route_graph_min_nodes,
            graph_depth: self.route_graph_depth,
            seed_from_vector: self.route_graph_seed_from_vector,
            graph_weight: self.route_graph_weight,
            rrf_k: self.route_rrf_k,
            trust_lambda: self.route_trust_lambda,
            per_doc_chunk_cap: self.route_per_doc_chunk_cap,
            fusion: self.route_fusion.clone(),
        };
        if self.is_legacy_baseline() {
            policy.per_doc_chunk_cap = usize::MAX;
        }
        policy.validate().map_err(|err| err.to_string())?;
        Ok(policy)
    }

    /// 配置 → **基线策略**（`route_enabled = false` 的语义，**与租户无关**）
    ///
    /// 两个"放松"必须同时给出：`enabled = false`（单通道）+ `per_doc_chunk_cap =
    /// usize::MAX`（不因单文档分片上限丢召回）。S2 白名单下它必须恒定，不能跟随
    /// `route_enabled`——否则拉起白名单会把未列入租户的召回一起改掉。
    ///
    /// # Errors
    ///
    /// 见 [`Self::validate`] / `RetrievalPolicy::validate`。
    pub fn to_baseline_policy(&self) -> Result<RetrievalPolicy, String> {
        let mut policy = self.to_policy()?;
        policy.enabled = false;
        policy.per_doc_chunk_cap = usize::MAX;
        policy.validate().map_err(|err| err.to_string())?;
        Ok(policy)
    }

    /// 配置 → **路由策略**（白名单命中或总开关开启时使用）
    ///
    /// 与基线策略的差别正是 S1/S2 要观察的两个变量：`enabled = true` 让路由规则真正
    /// 跑起来，`per_doc_chunk_cap = route_per_doc_chunk_cap` 用配置值（基线是 `usize::MAX`）。
    ///
    /// # Errors
    ///
    /// 见 [`Self::validate`] / [`RetrievalPolicy::validate`]。
    pub fn to_routed_policy(&self) -> Result<RetrievalPolicy, String> {
        let mut policy = self.to_policy()?;
        policy.enabled = true;
        policy.per_doc_chunk_cap = self.route_per_doc_chunk_cap;
        policy.validate().map_err(|err| err.to_string())?;
        Ok(policy)
    }

    /// 配置 → **影子策略**（= [`Self::to_routed_policy`]，保留 S1 语义名）
    ///
    /// # Errors
    ///
    /// 见 [`Self::to_routed_policy`]。
    pub fn to_shadow_policy(&self) -> Result<RetrievalPolicy, String> {
        self.to_routed_policy()
    }

    /// 白名单是否包含该租户（大小写不敏感；空白已在解析期归一）
    #[must_use]
    pub fn allowlist_contains(&self, schema: &str) -> bool {
        let needle = schema.trim().to_ascii_lowercase();
        !needle.is_empty() && self.route_allowlist.contains(&needle)
    }

    /// 该租户本次是否走路由（总开关 > 白名单）
    #[must_use]
    pub fn routing_active_for(&self, schema: &str) -> bool {
        self.route_enabled || self.allowlist_contains(schema)
    }

    /// S2 反向影子方向：白名单非空时影子跑**基线**（量「放开后丢了什么」），
    /// 否则跑**路由**（S1：量「若开启会怎样」）
    #[must_use]
    pub fn shadow_compares_baseline(&self) -> bool {
        !self.route_allowlist.is_empty()
    }
}

/// 逗号分隔的白名单（去空、去重、小写归一；顺序按首次出现）
///
/// 只接受标量：`.env.toml` 的 `[rag] route_allowlist = "a,b"` 经 `apply_table` 变成
/// `RAG_ROUTE_ALLOWLIST="a,b"`，数组 / 嵌套表都会被静默丢弃（§10.1 扁平约束）。
fn allowlist(lookup: &impl Fn(&str) -> Option<String>, key: &str) -> Vec<String> {
    let Some(raw) = lookup(key) else {
        return Vec::new();
    };
    let mut out: Vec<String> = Vec::new();
    for part in raw.split(',') {
        let entry = part.trim().to_ascii_lowercase();
        if entry.is_empty() || out.contains(&entry) {
            continue;
        }
        out.push(entry);
    }
    out
}

/// 租户 schema 合法性（PostgreSQL 未加引号标识符的下限）
///
/// 只允许小写字母 / 数字 / 下划线，且不以数字开头、长度 ≤ 63。白名单会被拼进
/// `schema_prefix()`，这里**必须**在启动期拦住非法值，否则等于开一个注入口子。
fn is_schema_name(value: &str) -> bool {
    let mut chars = value.chars();
    match chars.next() {
        Some(first) if first.is_ascii_lowercase() || first == '_' => {}
        _ => return false,
    }
    value.len() <= 63 && chars.all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_')
}

/// 标量文本（空串视为未设置）
fn text(lookup: &impl Fn(&str) -> Option<String>, key: &str, default: &str) -> String {
    lookup(key)
        .map(|raw| raw.trim().to_string())
        .filter(|raw| !raw.is_empty())
        .unwrap_or_else(|| default.to_string())
}

/// 标量数字
fn number<T>(lookup: &impl Fn(&str) -> Option<String>, key: &str, default: T) -> Result<T, String>
where
    T: std::str::FromStr,
    T::Err: std::fmt::Display,
{
    let Some(raw) = lookup(key) else {
        return Ok(default);
    };
    let raw = raw.trim();
    if raw.is_empty() {
        return Ok(default);
    }
    raw.parse::<T>()
        .map_err(|err| format!("配置 {key} 非法（{raw}）：{err}"))
}

/// 标量布尔（接受 `true/false`、`1/0`、`yes/no`、`on/off`）
fn boolean(
    lookup: &impl Fn(&str) -> Option<String>,
    key: &str,
    default: bool,
) -> Result<bool, String> {
    let Some(raw) = lookup(key) else {
        return Ok(default);
    };
    match raw.trim().to_ascii_lowercase().as_str() {
        "" => Ok(default),
        "1" | "true" | "yes" | "on" => Ok(true),
        "0" | "false" | "no" | "off" => Ok(false),
        other => Err(format!("配置 {key} 非法（只能是 true / false）：{other}")),
    }
}

/// 闭区间校验
fn check_range<T>(key: &str, value: T, min: T, max: T) -> Result<(), String>
where
    T: PartialOrd + std::fmt::Display,
{
    if value < min || value > max {
        return Err(format!("配置 {key} 必须在 {min}..={max}，当前 {value}"));
    }
    Ok(())
}

/// `[0,1]` 校验（并排除 NaN / inf）
fn check_unit(key: &str, value: f32) -> Result<(), String> {
    if !value.is_finite() || !(0.0..=1.0).contains(&value) {
        return Err(format!("配置 {key} 必须在 [0,1]，当前 {value}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    /// 构造注入式查找函数（键值即环境变量名，避免测试改进程环境）
    fn lookup(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(key, value)| ((*key).to_string(), (*value).to_string()))
            .collect();
        move |key| map.get(key).cloned()
    }

    /// 默认值必须与 `.env.example.toml` 的 `[rag]` 段逐键一致，且处于「改造前基线」
    #[test]
    fn defaults_match_env_example_and_stay_legacy() {
        let settings = RetrievalSettings::from_lookup(lookup(&[])).expect("空环境应取默认值");
        assert_eq!(settings, RetrievalSettings::default());
        assert!(settings.is_legacy_baseline());
        assert!(
            settings.route_allowlist.is_empty(),
            "默认白名单必须为空（否则默认配置就不再是改造前行为）"
        );

        let policy = settings.to_policy().expect("默认配置应通过校验");
        assert!(!policy.enabled, "默认必须关闭路由");
        assert_eq!(
            policy.per_doc_chunk_cap,
            usize::MAX,
            "基线不得因单文档分片上限丢召回"
        );
        assert_eq!(policy.rrf_k, 60);
        assert_eq!(policy.fusion, "rrf");
        assert_eq!(policy.graph_depth, 1);
        assert!(policy.seed_from_vector);
    }

    /// 影子策略只改两处：打开总开关 + 用配置里的 cap（基线是 `usize::MAX`）
    #[test]
    fn shadow_policy_opens_switch_and_keeps_configured_cap() {
        let settings = RetrievalSettings {
            route_shadow_enabled: true,
            ..RetrievalSettings::default()
        };
        assert!(settings.shadow_active(), "S1：影子开、总开关关");

        let baseline = settings.to_policy().expect("基线策略应合法");
        assert!(!baseline.enabled);
        assert_eq!(baseline.per_doc_chunk_cap, usize::MAX);

        let shadow = settings.to_shadow_policy().expect("影子策略应合法");
        assert!(shadow.enabled, "影子必须让路由规则真正跑起来");
        assert_eq!(
            shadow.per_doc_chunk_cap, settings.route_per_doc_chunk_cap,
            "影子必须用配置 cap，否则看不出单文档分片上限的影响"
        );
        assert_eq!(shadow.rrf_k, baseline.rrf_k, "其余参数保持不变");
        assert_eq!(shadow.graph_weight, baseline.graph_weight);
        assert_eq!(shadow.policy_version, baseline.policy_version);
    }

    /// 总开关已开时影子没有信息量（计划同源），必须自动关闭
    #[test]
    fn shadow_is_inactive_once_routing_is_enabled() {
        let both = RetrievalSettings {
            route_enabled: true,
            route_shadow_enabled: true,
            ..RetrievalSettings::default()
        };
        assert!(!both.shadow_active(), "S1 之外不做影子");
        let shadow = both.to_shadow_policy().expect("仍应可解析");
        assert!(shadow.enabled);
        assert_eq!(shadow.per_doc_chunk_cap, both.route_per_doc_chunk_cap);
    }

    /// 基线预算：`max_tokens` 不设限、`max_items = top_k`（等价改造前的 `LIMIT top_k`）
    #[test]
    fn legacy_budget_never_truncates_tokens() {
        let legacy = RetrievalSettings::default();
        let budget = legacy.budget_for(false, 64, 5);
        assert_eq!(budget.max_tokens, i32::MAX);
        assert_eq!(budget.max_items, 5);

        let enabled = RetrievalSettings {
            route_enabled: true,
            ..RetrievalSettings::default()
        };
        let budget = enabled.budget_for(true, 0, 5);
        assert_eq!(budget.max_tokens, 1, "启用路由后沿用调用方预算（至少 1）");
        assert_eq!(budget.max_items, 5);
    }

    /// 环境变量映射：`[rag] route_enabled` → `RAG_ROUTE_ENABLED`，
    /// `[rag] rag_store` → `RAG_RAG_STORE`（`apply_table` 是 `SECTION_KEY` 拼接）
    #[test]
    fn env_overrides_are_parsed() {
        let settings = RetrievalSettings::from_lookup(lookup(&[
            ("RAG_ROUTE_ENABLED", "true"),
            ("RAG_ROUTE_DEFAULT_MODE", "Hybrid"),
            ("RAG_ROUTE_SHADOW_ENABLED", "yes"),
            ("RAG_ROUTE_RRF_K", "77"),
            ("RAG_ROUTE_TRUST_LAMBDA", "0.5"),
            ("RAG_ROUTE_GRAPH_DEPTH", "2"),
            ("RAG_ROUTE_GRAPH_SEED_FROM_VECTOR", "no"),
            ("RAG_RAG_STORE", "document_chunk"),
        ]))
        .expect("合法值应解析成功");
        assert!(settings.route_enabled);
        assert_eq!(settings.route_default_mode, "Hybrid");
        assert!(
            settings.route_shadow_enabled,
            "RAG_ROUTE_SHADOW_ENABLED 应被解析"
        );
        assert_eq!(settings.route_rrf_k, 77);
        assert_eq!(settings.route_trust_lambda, 0.5);
        assert_eq!(settings.route_graph_depth, 2);
        assert!(!settings.route_graph_seed_from_vector);
        assert!(!settings.is_legacy_baseline());

        let policy = settings.to_policy().expect("应通过校验");
        assert!(policy.enabled);
        assert_eq!(policy.per_doc_chunk_cap, 3, "启用路由后采用配置值");
    }

    /// 空字符串按「未设置」处理（`.env.toml` 留空不会把默认值覆盖成空串）
    #[test]
    fn blank_values_fall_back_to_defaults() {
        let settings = RetrievalSettings::from_lookup(lookup(&[
            ("RAG_ROUTE_DEFAULT_MODE", "  "),
            ("RAG_ROUTE_RRF_K", ""),
        ]))
        .expect("空串应回落默认值");
        assert_eq!(settings.route_default_mode, "auto");
        assert_eq!(settings.route_rrf_k, 60);
    }

    /// 非法值必须在启动期 fail-fast（§10.4）
    #[test]
    fn invalid_values_are_rejected() {
        let cases: &[(&str, &str)] = &[
            ("RAG_ROUTE_ENABLED", "maybe"),
            ("RAG_ROUTE_RRF_K", "0"),
            ("RAG_ROUTE_GRAPH_DEPTH", "9"),
            ("RAG_ROUTE_GRAPH_DEPTH", "0"),
            ("RAG_ROUTE_FUSION", "weighted"),
            ("RAG_ROUTE_DEFAULT_MODE", "everything"),
            ("RAG_RAG_STORE", "rag_chunk"),
            ("RAG_RAG_STORE", "knowledge_chunk"),
            ("RAG_AUTO_LINK_THRESHOLD", "1.5"),
            ("RAG_ROUTE_LATENCY_BUDGET_MS", "999999"),
        ];
        for (key, value) in cases {
            let parsed = RetrievalSettings::from_lookup(lookup(&[(key, value)]));
            let rejected = match parsed {
                Err(_) => true,
                Ok(settings) => settings.validate().is_err(),
            };
            assert!(rejected, "{key}={value} 应被拒绝");
        }
    }

    /// S2 白名单：逗号分隔 + 空白 / 大小写归一 + 去重；空值 = 全部走基线
    #[test]
    fn allowlist_parses_normalizes_and_dedupes() {
        let settings = RetrievalSettings::from_lookup(lookup(&[(
            "RAG_ROUTE_ALLOWLIST",
            " tenant_a , TENANT_B,tenant_a,,",
        )]))
        .expect("白名单应可解析");
        assert_eq!(settings.route_allowlist, vec!["tenant_a", "tenant_b"]);
        assert!(settings.allowlist_contains("TENANT_A"), "大小写不敏感");
        assert!(!settings.allowlist_contains("tenant_c"));

        let empty = RetrievalSettings::from_lookup(lookup(&[("RAG_ROUTE_ALLOWLIST", "   ")]))
            .expect("空串应回落");
        assert!(empty.route_allowlist.is_empty());
        assert!(empty.is_legacy_baseline(), "空白名单 = 全部走基线");
    }

    /// 白名单决定「谁走路由」：总开关关闭时只有列入的租户切到路由，且预算口径随之切换
    #[test]
    fn allowlist_decides_routing_per_tenant() {
        let settings = RetrievalSettings {
            route_allowlist: vec!["tenant_a".to_string()],
            ..RetrievalSettings::default()
        };
        assert!(!settings.routing_active_for("tenant_b"), "未列入 → 基线");
        assert!(settings.routing_active_for("Tenant_A"), "列入 → 路由");
        assert_eq!(
            settings.budget_for(false, 64, 5).max_tokens,
            i32::MAX,
            "基线不做 token 截断"
        );
        assert_eq!(
            settings.budget_for(true, 64, 5).max_tokens,
            64,
            "路由租户沿用调用方预算"
        );

        let all = RetrievalSettings {
            route_enabled: true,
            route_allowlist: vec!["tenant_a".to_string()],
            ..RetrievalSettings::default()
        };
        assert!(all.routing_active_for("tenant_b"), "总开关优先于白名单");
    }

    /// 白名单拉起时基线策略必须恒定（否则未列入租户的召回会被一起改掉）
    #[test]
    fn baseline_policy_stays_legacy_while_allowlist_is_on() {
        let settings = RetrievalSettings {
            route_allowlist: vec!["tenant_a".to_string()],
            ..RetrievalSettings::default()
        };
        let baseline = settings.to_baseline_policy().expect("基线策略应合法");
        assert!(!baseline.enabled, "基线永远是单通道");
        assert_eq!(baseline.per_doc_chunk_cap, usize::MAX);

        let routed = settings.to_routed_policy().expect("路由策略应合法");
        assert!(routed.enabled);
        assert_eq!(routed.per_doc_chunk_cap, settings.route_per_doc_chunk_cap);

        let shadow = settings.to_shadow_policy().expect("影子策略应合法");
        assert_eq!(shadow.enabled, routed.enabled);
        assert_eq!(shadow.per_doc_chunk_cap, routed.per_doc_chunk_cap);
        assert_eq!(shadow.policy_version, routed.policy_version);

        // 白名单非空 → 影子方向翻转为「基线」（S2 反向影子）
        assert!(settings.shadow_compares_baseline());
        assert!(!RetrievalSettings::default().shadow_compares_baseline());
    }

    /// 非法 schema 必须在启动期拦住（白名单会拼进 `schema_prefix()`）
    #[test]
    fn invalid_allowlist_entries_are_rejected() {
        for bad in ["tenant-a", "1tenant", "tenant a", "tenant;drop", "租户"] {
            let settings = RetrievalSettings {
                route_allowlist: vec![bad.to_string()],
                ..RetrievalSettings::default()
            };
            let err = settings.validate().expect_err("非法 schema 应被拒绝");
            assert!(
                err.contains("route_allowlist"),
                "错误信息应指明配置项（{bad}）：{err}"
            );
        }

        RetrievalSettings {
            route_allowlist: vec!["t_a1".to_string()],
            ..RetrievalSettings::default()
        }
        .validate()
        .expect("合法 schema 应通过");
    }

    /// `rag_chunk` 的错误信息要说明「尚未落地」，便于运维定位
    #[test]
    fn rag_chunk_error_explains_v17_pending() {
        let settings = RetrievalSettings {
            rag_store: RAG_STORE_RAG_CHUNK.to_string(),
            ..RetrievalSettings::default()
        };
        let err = settings.validate().expect_err("rag_chunk 应被拒绝");
        assert!(err.contains("V1.7"), "错误信息应指向 V1.7 未落地：{err}");
        assert!(err.contains(RAG_STORE_DOCUMENT_CHUNK));
    }
}
