//! 向量通道适配器。
//!
//! R1 阶段只有 [`LegacyScanLane`]：改造前 `rag_service.rs::retrieve` 的 SQL **逐字复刻**
//! （设计文档 §5.2.1 第一行 / §5.2.2）。`DocumentChunkLane`（真实 pgvector）与
//! `RagChunkLane`（V1.7 `rag_chunk`）待 embedding 服务就绪后补，届时本文件继续承载。
//!
//! 注意：本通道**只回 chunk_id 等标量**，正文由 [`super::hydrate::SqlChunkHydrator`]
//! 统一回表（设计文档 §5.2.3 第 5 条「不 JOIN `doc_meta` 取正文」）。

use async_trait::async_trait;
use retrieval::{LaneRequest, RetrievalError, RetrievalResult, RetrievedChunk, VectorLane};
use sqlx::FromRow;

/// 改造前检索 SQL（`{prefix}` 为租户 schema 前缀，`public` 时为空串）
///
/// 与改造前唯一的差别是把 `format!` 的三处 `{}` 换成具名占位符 `{prefix}`，
/// 文本本身（含缩进、`0.0 AS similarity`、`ORDER BY dc.id`）逐字节未变。
pub const LEGACY_SQL_TEMPLATE: &str = r#"SELECT 
                dc.id, dc.chunk_text, dc.chunk_index,
                COALESCE(dc.title, '') AS title,
                COALESCE(dc.okf_type, '') AS okf_type,
                dc.asset_id, dc.token_count,
                0.0 AS similarity
            FROM {prefix}document_chunk dc
            WHERE dc.deleted = 0
                AND ($1::BIGINT IS NULL OR dc.tree_node_id IN (
                    WITH RECURSIVE sub_tree AS (
                        SELECT id FROM {prefix}knowledge_tree WHERE id = $1 AND deleted = 0
                        UNION ALL
                        SELECT kt.id FROM {prefix}knowledge_tree kt
                        JOIN sub_tree st ON kt.parent_id = st.id
                        WHERE kt.deleted = 0
                    )
                    SELECT id FROM sub_tree
                ))
                AND ($2::VARCHAR IS NULL OR dc.okf_type = $2)
            ORDER BY dc.id
            LIMIT $3"#;

/// 用 schema 前缀渲染 SQL
#[must_use]
pub fn legacy_sql(prefix: &str) -> String {
    LEGACY_SQL_TEMPLATE.replace("{prefix}", prefix)
}

/// 改造前 SQL 的投影行（字段顺序与 `SELECT` 一致）
#[derive(Debug, Clone, FromRow)]
pub struct LegacyRow {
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
    /// `0.0 AS similarity`
    pub similarity: Option<f64>,
}

impl LegacyRow {
    /// 行 → 通道命中
    ///
    /// `doc_id` 取 `asset_id`：`document_chunk` 没有「文档」概念，V1.7 `rag_chunk`
    /// 未落地时图节点按 `NodeKind::Asset` 走（设计文档 §12.2 依赖门禁），
    /// 因此 R1 阶段 `doc_id == asset_id`、`doc_version = 0`。
    #[must_use]
    pub fn to_chunk(&self) -> RetrievedChunk {
        // `similarity` 恒为 `0.0`（SQL 里就是字面量），f64 → f32 无损。
        #[allow(clippy::cast_possible_truncation)]
        let similarity = self.similarity.unwrap_or(0.0) as f32;
        RetrievedChunk::vector(
            self.id,
            self.asset_id,
            0,
            self.chunk_index,
            similarity,
            self.chunk_text.chars().count(),
        )
        .with_asset(self.asset_id)
    }
}

/// 改造前扫表通道
///
/// 无状态：连接池与 schema 前缀**每次查询现取**，这样同一份单例可以服务
/// 不同租户的请求（`database` 的 schema 是请求级作用域）。
#[derive(Debug, Clone, Copy, Default)]
pub struct LegacyScanLane;

impl LegacyScanLane {
    /// 构造
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

#[async_trait]
impl VectorLane for LegacyScanLane {
    async fn search(&self, req: &LaneRequest<'_>) -> RetrievalResult<Vec<RetrievedChunk>> {
        let pool = database::get_read_pool()
            .map_err(|err| RetrievalError::lane("vector", format!("数据库连接失败: {err}")))?;
        let prefix = database::schema_prefix();
        let sql = legacy_sql(&prefix);
        // 与改造前一致：改造前直接 bind `params.top_k`（i32），这里保持同样的窄化口径
        let limit = i32::try_from(req.top_k.max(1)).unwrap_or(i32::MAX);

        // 过滤条件与改造前完全一致：目录树（递归子节点）+ 知识类型。
        // `source_types` / 时间窗在 `document_chunk` 上没有对应列，R1 阶段不下推（R6 处理）。
        let rows = sqlx::query_as::<_, LegacyRow>(sqlx::AssertSqlSafe(sql))
            .bind(req.filters.tree_node_id)
            .bind(req.filters.okf_type.clone())
            .bind(limit)
            .fetch_all(&pool)
            .await
            .map_err(|err| RetrievalError::lane("vector", format!("RAG 检索失败: {err}")))?;

        Ok(rows.iter().map(LegacyRow::to_chunk).collect())
    }
}

#[cfg(test)]
mod tests {
    use retrieval::LaneKind;

    use super::*;

    fn row(id: i64, asset_id: i64, text: &str, chunk_index: i32) -> LegacyRow {
        LegacyRow {
            id,
            chunk_text: text.to_string(),
            chunk_index,
            title: String::new(),
            okf_type: String::new(),
            asset_id,
            token_count: None,
            similarity: Some(0.0),
        }
    }

    /// SQL 文本是行为契约：`0.0 AS similarity` 与 `ORDER BY dc.id` 一旦被改，
    /// `route_enabled=false` 的 golden test 立刻失效（TODO #55）
    #[test]
    fn legacy_sql_keeps_frozen_shape() {
        let sql = legacy_sql("");
        assert!(sql.starts_with("SELECT \n"), "首行缩进与改造前一致");
        assert!(sql.contains("0.0 AS similarity"));
        assert!(sql.contains("ORDER BY dc.id"));
        assert!(sql.ends_with("LIMIT $3"));
        assert!(sql.contains("dc.deleted = 0"));
        assert_eq!(sql.matches("document_chunk dc").count(), 1);
        assert_eq!(
            sql.matches("knowledge_tree").count(),
            2,
            "递归 CTE：起点一处 + 递归项一处"
        );
    }

    /// 三处 `{prefix}` 都要被替换（多租户下的表名空间）
    #[test]
    fn legacy_sql_replaces_every_prefix_slot() {
        let sql = legacy_sql("tenant_42.");
        assert!(!sql.contains("{prefix}"));
        assert_eq!(sql.matches("tenant_42.document_chunk").count(), 1);
        assert_eq!(sql.matches("tenant_42.knowledge_tree").count(), 2);
    }

    /// 行 → 通道命中：`doc_id == asset_id`（V1.7 前图节点按 `Asset` 走）
    #[test]
    fn legacy_row_maps_to_vector_chunk() {
        let chunk = row(7, 42, "合同正文", 3).to_chunk();
        assert_eq!(chunk.chunk_id, 7);
        assert_eq!(chunk.doc_id, 42);
        assert_eq!(chunk.asset_id, 42);
        assert_eq!(chunk.doc_version, 0);
        assert_eq!(chunk.chunk_index, 3);
        assert_eq!(chunk.lane, LaneKind::Vector);
        assert_eq!(chunk.trust, 0.0);
        assert!((chunk.similarity - 0.0).abs() < f32::EPSILON);
        assert_eq!(chunk.content_chars, "合同正文".chars().count());
    }

    /// `similarity` 为 NULL 时按 0.0 处理（改造前 `unwrap_or(0.0)`）
    #[test]
    fn legacy_row_null_similarity_is_zero() {
        let mut raw = row(1, 1, "x", 0);
        raw.similarity = None;
        let chunk = raw.to_chunk();
        assert!((chunk.similarity - 0.0).abs() < f32::EPSILON);
    }
}
