//! `SqlChunkHydrator`：融合结果（只有 id / 分数）→ 回表取正文，还原 `ChunkResult`。
//!
//! 设计文档 §5.2.3 第 5 条要求通道**不 JOIN 正文**（V1.7「缓存只存 chunk_id」的配套
//! 要求），正文统一在这一层取：一次 `WHERE dc.id = ANY($1)` 批量回表，再按融合顺序
//! 重排（SQL 的返回顺序不保证）。
//!
//! 顺序不能靠 SQL 保证：`= ANY(...)` 的行序由执行计划决定，因此这里显式按
//! `fused[i].chunk_id` 重排——这是 `route_enabled=false` 与改造前逐字段一致的
//! 关键（改造前是单条 SQL 的 `ORDER BY dc.id`）。

use std::collections::HashMap;

use database::models::ChunkResult;
use retrieval::FusedChunk;
use sqlx::FromRow;

/// 回表 SQL（`{prefix}` 为租户 schema 前缀）
///
/// 列与改造前 `rag_service.rs::retrieve` 的投影**完全一致**（少 `0.0 AS similarity`，
/// 因为相似度已由融合结果携带）。
pub const HYDRATE_SQL_TEMPLATE: &str = r#"SELECT 
                dc.id, dc.chunk_text, dc.chunk_index,
                COALESCE(dc.title, '') AS title,
                COALESCE(dc.okf_type, '') AS okf_type,
                dc.asset_id, dc.token_count
            FROM {prefix}document_chunk dc
            WHERE dc.deleted = 0
                AND dc.id = ANY($1)
            ORDER BY dc.id"#;

/// 用 schema 前缀渲染回表 SQL
#[must_use]
pub fn hydrate_sql(prefix: &str) -> String {
    HYDRATE_SQL_TEMPLATE.replace("{prefix}", prefix)
}

/// 回表投影行
#[derive(Debug, Clone, FromRow)]
pub struct HydratedRow {
    /// `dc.id`
    pub id: i64,
    /// `dc.chunk_text`
    pub chunk_text: String,
    /// `dc.chunk_index`
    pub chunk_index: i32,
    /// `COALESCE(dc.title, '')`
    pub title: String,
    /// `COALESCE(dc.okf_type, '')`
    pub okf_type: String,
    /// `dc.asset_id`
    pub asset_id: i64,
    /// `dc.token_count`
    pub token_count: Option<i32>,
}

impl HydratedRow {
    /// 行 → 对外结构（`token_count` 的空值口径与改造前一致：`unwrap_or(0)`）
    #[must_use]
    pub fn into_chunk_result(self, similarity: f64) -> ChunkResult {
        ChunkResult {
            chunk_id: self.id,
            chunk_text: self.chunk_text,
            chunk_index: self.chunk_index,
            title: self.title,
            okf_type: self.okf_type,
            asset_id: self.asset_id,
            similarity,
            token_count: self.token_count.unwrap_or(0),
        }
    }
}

/// 按融合顺序把回表结果还原成 `Vec<ChunkResult>`（纯函数，便于单测）
///
/// 返回 `(结果, 回表缺失条数)`：`document_chunk` 在通道查询与回表之间被删除时会出现
/// 缺失，这类分片**跳过**（改造前的单条 SQL 不存在该窗口，属于已知且可接受的差异）。
#[must_use]
pub fn assemble(fused: &[FusedChunk], rows: Vec<HydratedRow>) -> (Vec<ChunkResult>, usize) {
    let mut by_id: HashMap<i64, HydratedRow> = HashMap::with_capacity(rows.len());
    for row in rows {
        by_id.entry(row.id).or_insert(row);
    }
    let mut results: Vec<ChunkResult> = Vec::with_capacity(fused.len());
    let mut missing = 0usize;
    for chunk in fused {
        match by_id.remove(&chunk.chunk_id) {
            // 相似度取融合值（改造前是 `0.0`，`LegacyScanLane` 下同样为 `0.0`）
            Some(row) => results.push(row.into_chunk_result(f64::from(chunk.similarity))),
            None => missing += 1,
        }
    }
    (results, missing)
}

/// 分片正文回表器
#[derive(Debug, Clone, Copy, Default)]
pub struct SqlChunkHydrator;

impl SqlChunkHydrator {
    /// 构造
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// 批量回表并按融合顺序还原
    ///
    /// # Errors
    ///
    /// 连接池不可用 / SQL 执行失败时返回与改造前同口径的中文错误串
    /// （`RAGRetriever::retrieve` 的返回类型是 `Result<_, String>`，签名不变）。
    pub async fn hydrate(&self, fused: &[FusedChunk]) -> Result<Vec<ChunkResult>, String> {
        if fused.is_empty() {
            // 空结果不回表：改造前 `LIMIT top_k` 命中 0 行时同样不会多打一次库
            return Ok(Vec::new());
        }
        let pool = database::get_read_pool().map_err(|err| format!("数据库连接失败: {err}"))?;
        let prefix = database::schema_prefix();
        let sql = hydrate_sql(&prefix);
        let ids: Vec<i64> = fused.iter().map(|chunk| chunk.chunk_id).collect();

        let rows = sqlx::query_as::<_, HydratedRow>(sqlx::AssertSqlSafe(sql))
            .bind(ids.as_slice())
            .fetch_all(&pool)
            .await
            .map_err(|err| format!("RAG 回表失败: {err}"))?;

        let (results, missing) = assemble(fused, rows);
        if missing > 0 {
            tracing::warn!(
                missing,
                requested = fused.len(),
                "RAG 回表缺失分片（通道查询后被删除），已跳过"
            );
        }
        Ok(results)
    }
}

#[cfg(test)]
mod tests {
    use retrieval::LaneKind;

    use super::*;

    fn fused(chunk_id: i64, asset_id: i64, similarity: f32) -> FusedChunk {
        FusedChunk {
            chunk_id,
            doc_id: asset_id,
            asset_id,
            doc_version: 0,
            chunk_index: 0,
            similarity,
            trust: 0.0,
            rrf: 0.1,
            score: 0.1,
            lanes: vec![LaneKind::Vector],
            content_chars: 4,
            est_tokens: 2,
        }
    }

    fn row(id: i64, text: &str, token_count: Option<i32>) -> HydratedRow {
        HydratedRow {
            id,
            chunk_text: text.to_string(),
            chunk_index: 0,
            title: format!("标题{id}"),
            okf_type: "contract".to_string(),
            asset_id: 900 + id,
            token_count,
        }
    }

    /// 回表 SQL 的返回顺序由执行计划决定，`assemble` 必须按**融合顺序**重排
    #[test]
    fn assemble_follows_fused_order_not_sql_order() {
        let fused_rows = vec![fused(3, 903, 0.0), fused(1, 901, 0.0), fused(2, 902, 0.0)];
        // SQL 按主键升序返回（1,2,3），融合顺序是 3,1,2
        let hydrated = vec![
            row(1, "一", Some(7)),
            row(2, "二", None),
            row(3, "三", Some(9)),
        ];

        let (results, missing) = assemble(&fused_rows, hydrated);
        assert_eq!(missing, 0);
        let ids: Vec<i64> = results.iter().map(|chunk| chunk.chunk_id).collect();
        assert_eq!(ids, vec![3, 1, 2], "必须与融合顺序一致");

        // 逐字段还原：空 token_count → 0（与改造前 unwrap_or(0) 一致），
        // similarity 取融合值（基线恒为 0.0）
        assert_eq!(results[0].chunk_id, 3);
        assert_eq!(results[0].token_count, 9);
        assert_eq!(results[1].chunk_id, 1);
        assert_eq!(results[1].token_count, 7);
        assert_eq!(results[1].chunk_text, "一");
        assert_eq!(results[1].title, "标题1");
        assert_eq!(results[1].okf_type, "contract");
        assert_eq!(results[1].asset_id, 901);
        assert_eq!(results[2].chunk_id, 2);
        assert_eq!(results[2].token_count, 0, "NULL token_count 按 0 还原");
        assert_eq!(results[2].chunk_text, "二");
        assert!((results[0].similarity - 0.0).abs() < f64::EPSILON);
    }

    /// 通道查询与回表之间被删除的分片：跳过并计数（不 panic、不填假数据）
    #[test]
    fn assemble_skips_missing_rows() {
        let fused_rows = vec![fused(1, 901, 0.0), fused(2, 902, 0.0)];
        let (results, missing) = assemble(&fused_rows, vec![row(1, "一", Some(1))]);
        assert_eq!(missing, 1);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].chunk_id, 1);
    }

    /// 回表 SQL 必须带 schema 前缀，且只按 id 集合回表（不再带树 / 类型过滤：
    /// 过滤已在通道查询完成，重复过滤会改变结果集）
    #[test]
    fn hydrate_sql_is_schema_prefixed_and_id_scoped() {
        let sql = hydrate_sql("sys.");
        assert!(sql.contains("FROM sys.document_chunk dc"));
        assert!(sql.contains("dc.id = ANY($1)"));
        assert!(sql.contains("dc.deleted = 0"));
        assert!(sql.starts_with("SELECT "));
        assert!(!sql.contains("tree_node_id"), "回表不得重复下推树过滤");
        assert!(!sql.contains("okf_type = $2"), "回表不得重复下推类型过滤");
    }
}
