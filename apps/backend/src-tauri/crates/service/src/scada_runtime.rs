//! SCADA 运行时内存缓存（点位最新值 + 质量码 + 时间戳）。
//! V1 假设 SCADA 运行时单活实例（契约 §10）；多副本广播后续再评估。

use std::sync::OnceLock;

use dashmap::DashMap;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PointCacheEntry {
    pub point_id: String,
    pub value: Value,
    pub raw: Option<String>,
    pub quality: String,
    pub ts: Option<String>,
}

fn cache() -> &'static DashMap<i64, PointCacheEntry> {
    static CACHE: OnceLock<DashMap<i64, PointCacheEntry>> = OnceLock::new();
    CACHE.get_or_init(DashMap::new)
}

pub fn upsert_point(point_id: i64, entry: PointCacheEntry) {
    cache().insert(point_id, entry);
}

pub fn get_point(point_id: i64) -> Option<PointCacheEntry> {
    cache().get(&point_id).map(|v| v.clone())
}

/// 按 ids 查询缓存；ids 为空时返回全部缓存值（按 point_id 排序）。
pub fn query_points(ids: &[i64]) -> Vec<PointCacheEntry> {
    if ids.is_empty() {
        let mut all: Vec<PointCacheEntry> = cache().iter().map(|v| v.value().clone()).collect();
        all.sort_by(|a, b| a.point_id.cmp(&b.point_id));
        return all;
    }
    let mut out = Vec::new();
    for id in ids {
        if let Some(entry) = get_point(*id) {
            out.push(entry);
        }
    }
    out
}

pub fn cache_len() -> usize {
    cache().len()
}

pub fn clear_cache() {
    cache().clear();
}