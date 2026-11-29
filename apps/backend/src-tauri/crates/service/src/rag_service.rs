//! RAG 检索引擎
//!
//! 提供文本切片、向量化、语义检索等 RAG 核心能力。

use database;
use database::models::{ChunkResult, DocumentChunk, RetrieveParams};
use tracing::info;

// ======================== 文本切片引擎 ========================

/// 文本切片器
pub struct TextChunker {
    pub chunk_size: usize,
    pub chunk_overlap: usize,
    pub separator: String,
}

impl Default for TextChunker {
    fn default() -> Self {
        Self {
            chunk_size: 512,
            chunk_overlap: 128,
            separator: "\n\n".to_string(),
        }
    }
}

impl TextChunker {
    /// 对文本进行切片
    pub fn chunk(&self, text: &str) -> Vec<(String, i32)> {
        let mut chunks = Vec::new();
        if text.is_empty() {
            return chunks;
        }

        // 按分隔符分割
        let paragraphs: Vec<&str> = text.split(&self.separator).collect();
        let mut current = String::new();
        let mut current_tokens: i32 = 0;
        let chunk_size_i32 = self.chunk_size as i32;
        let chunk_overlap_i32 = self.chunk_overlap as i32;

        for para in paragraphs {
            let para_tokens = self.estimate_tokens(para);
            if current_tokens + para_tokens > chunk_size_i32 && !current.is_empty() {
                chunks.push((current.clone(), current_tokens));
                // 重叠逻辑：保留最后一部分
                let overlap_bytes = (chunk_overlap_i32 * 4) as usize;
                let overlap_start = current.len().saturating_sub(overlap_bytes);
                if overlap_start < current.len() {
                    current = current[overlap_start..].to_string();
                    current_tokens = self.estimate_tokens(&current);
                } else {
                    current.clear();
                    current_tokens = 0;
                }
            }
            if !current.is_empty() {
                current.push_str(&self.separator);
            }
            current.push_str(para);
            current_tokens += para_tokens;
        }

        if !current.is_empty() {
            chunks.push((current, current_tokens));
        }

        chunks
    }

    /// 估算文本的 Token 数（中英文混合：中文约 1.5 字符/token，英文约 4 字符/token）
    fn estimate_tokens(&self, text: &str) -> i32 {
        let mut tokens = 0;
        for ch in text.chars() {
            if ch.is_ascii() {
                tokens += 1;
            } else {
                tokens += 2;
            }
        }
        (tokens / 4).max(1)
    }
}

// ======================== RAG 检索器 ========================

/// RAG 检索器
pub struct RAGRetriever;

impl RAGRetriever {
    /// 执行 RAG 语义检索
    ///
    /// 签名与返回类型保持不变，内部委托给混合路由内核（`crate::retrieval`）：
    /// `route_enabled = false`（默认）时 `LegacyScanLane` 逐字复用改造前的 SQL，
    /// 结果与改造前**逐字段一致**（设计文档 §5.2.1 / TODO #55）。
    ///
    /// # Errors
    ///
    /// 配置非法、通道失败、回表失败。
    pub async fn retrieve(params: &RetrieveParams) -> Result<Vec<ChunkResult>, String> {
        crate::retrieval::hybrid()?.retrieve(params).await
    }

    /// 执行 RAG 检索，并按 `params.explain` 附带路由解释（S2 灰度排障用）
    ///
    /// 与 [`Self::retrieve`] 的唯一差别是返回体：`results` 逐字段一致，另带一份可选
    /// `explanation`（`explain = true` 时才有）。灰度复盘时用它对比「同一问题在基线 /
    /// 路由两个内核下的计划与召回」，不必改配置重启。
    ///
    /// # Errors
    ///
    /// 同 [`Self::retrieve`]；`route_mode` 非法时额外 fail-fast。
    pub async fn retrieve_explain(
        params: &RetrieveParams,
    ) -> Result<crate::retrieval::RetrievalResponse, String> {
        crate::retrieval::hybrid()?
            .retrieve_with_explain(params)
            .await
    }

    /// 对知识资产执行分片 + 向量化
    pub async fn chunk_and_vectorize(
        asset_id: i64,
        content: &str,
        title: &str,
        okf_type: &str,
        tags: &[String],
        tree_node_id: Option<i64>,
    ) -> Result<Vec<DocumentChunk>, String> {
        let chunker = TextChunker::default();
        let chunks = chunker.chunk(content);

        let pool = database::get_write_pool().map_err(|e| format!("数据库连接失败: {}", e))?;
        let prefix = database::schema_prefix();

        let mut results = Vec::new();

        for (i, (text, tokens)) in chunks.iter().enumerate() {
            let sql = format!(
                "INSERT INTO {}document_chunk (asset_id, chunk_index, chunk_text, token_count, title, okf_type, tags, tree_node_id, created_at) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, NOW()) \
                 RETURNING id, asset_id, chunk_index, chunk_text, token_count, embedding, title, okf_type, tags, tree_node_id, created_at, deleted",
                prefix
            );

            let inserted = sqlx::query_as::<_, DocumentChunk>(sqlx::AssertSqlSafe(sql))
                .bind(asset_id)
                .bind(i as i32)
                .bind(text)
                .bind(*tokens)
                .bind(title)
                .bind(okf_type)
                .bind(tags)
                .bind(tree_node_id)
                .fetch_one(&pool)
                .await
                .map_err(|e| format!("插入分片失败: {}", e))?;

            results.push(inserted);
        }

        info!("知识资产 {} 已完成分片: {} 个分片", asset_id, results.len());
        Ok(results)
    }
}
