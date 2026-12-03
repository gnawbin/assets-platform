//! 对话会话 Service
//!
//! 提供多轮对话的创建、消息发送、历史获取等能力。
//! 集成 RAG 检索 + LLM 生成。

use crate::llm_gateway_service::LLMRouter;
use crate::rag_service::RAGRetriever;
use database;
use database::models::{
    ChatMessage, ChunkResult, ContentPart, Conversation, ImageUrl, LLMChatRequest, Message,
    RetrieveParams,
};
use tokio::sync::mpsc;
use tracing::{error, info, warn};

/// 对话响应
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ConversationResponse {
    pub conv_id: String,
    pub answer: String,
    pub cited_assets: Vec<AssetInfo>,
    pub usage: TokenUsageInfo,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct AssetInfo {
    pub id: String,
    pub title: String,
    pub okf_type: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct TokenUsageInfo {
    pub input_tokens: i32,
    pub output_tokens: i32,
    pub total_tokens: i32,
    pub cost: f64,
}

/// 流式回答的累积结果（边推 token 边累积，结束后落库）
struct StreamAnswer {
    answer: String,
    cited_ids: Vec<i64>,
    usage: TokenUsageInfo,
}

/// 聊天附件参数（前端传入）
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentParam {
    /// 附件类型：image / video / audio / document
    pub r#type: String,
    /// 文件名
    pub name: String,
    /// 图片的 base64 data URL（type=image 时）
    pub data_url: Option<String>,
    /// S3 文件 URL（video/audio/document 时）
    pub url: Option<String>,
    /// MIME 类型
    pub mime: Option<String>,
}

// ======================== 附件限制常量 ========================

/// 单条消息附件总数上限
const MAX_ATTACHMENTS_PER_MESSAGE: usize = 5;
/// 单条消息图片上限
const MAX_IMAGES_PER_MESSAGE: usize = 5;
/// 视频/音频解析出的关键帧上限（防 token 爆炸）
const MAX_VIDEO_FRAMES: usize = 6;
/// 图片 data URL 长度上限（约 10MB 原始图的 base64）
const MAX_IMAGE_DATA_URL_LEN: usize = 14 * 1024 * 1024;

// ======================== 回答质量保护配置 ========================

/// 单次回答的输出 token 上限（默认值）
///
/// 2048 对推理型模型（`deepseek-reasoner` / `qwen3-*-thinking` / `glm-4.5+` 等）偏小：
/// 思考过程会把额度吃光，`content` 变成空串 → 前端只剩空白气泡。
/// 可用环境变量 [`ENV_MAX_OUTPUT_TOKENS`] 覆盖。
const DEFAULT_MAX_OUTPUT_TOKENS: i32 = 8192;
/// 输出上限的环境变量名
const ENV_MAX_OUTPUT_TOKENS: &str = "CHAT_MAX_OUTPUT_TOKENS";

/// 单个附件拼进 Prompt 的正文字符上限（默认值）
///
/// 超长正文会挤爆模型上下文（provider 直接 400）或把输出额度压没，
/// 因此截断并显式标注。可用环境变量 [`ENV_MAX_ATTACH_TEXT_CHARS`] 覆盖。
const DEFAULT_MAX_ATTACH_TEXT_CHARS: usize = 20_000;
/// 附件正文上限的环境变量名
const ENV_MAX_ATTACH_TEXT_CHARS: &str = "CHAT_ATTACH_MAX_CHARS";

/// 正整数解析：缺失 / 非法 / 非正 → `None`（由调用方回落默认值）
fn parse_positive_number(raw: Option<&str>) -> Option<u64> {
    let value = raw?.trim().parse::<u64>().ok()?;
    (value > 0).then_some(value)
}

/// 会话不可访问的统一错误文案
///
/// 「会话不存在」与「会话不属于当前用户」返回同一条消息，调用方无法据此区分，
/// 避免越权探测他人会话是否存在。HTTP 层按「未找到」映射为 404。
pub const CONVERSATION_NOT_FOUND: &str = "会话未找到（不存在或不属于当前用户）";

/// 归属判定（纯函数，便于单测）
///
/// `owner` 为 `None` 表示会话不存在——与「属于别人」同样不可访问。
fn is_owned_by(owner: Option<i64>, user_id: i64) -> bool {
    matches!(owner, Some(owner_id) if owner_id == user_id)
}

/// 临时解析目录 guard（Drop 时自动清理）
struct ParseJobDir(std::path::PathBuf);

impl ParseJobDir {
    fn new() -> Result<Self, String> {
        let dir = std::env::temp_dir()
            .join("assets-chat-parser")
            .join(uuid::Uuid::new_v4().to_string());
        std::fs::create_dir_all(&dir).map_err(|e| format!("创建临时目录失败: {}", e))?;
        Ok(Self(dir))
    }

    fn path(&self) -> &std::path::Path {
        &self.0
    }
}

impl Drop for ParseJobDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// 对话系统 Service
pub struct ConversationService;

impl ConversationService {
    /// 构建 RAG 增强的 Prompt
    fn build_rag_prompt(question: &str, chunks: &[ChunkResult]) -> (String, String) {
        if chunks.is_empty() {
            return (
                "你是一个智能问答助手。如果用户的问题不是知识库相关的问题，你可以直接回答。\
                如果用户的问题是询问知识库内容，请如实告知未找到相关信息，不要编造。"
                    .to_string(),
                question.to_string(),
            );
        }

        let mut context = String::from("以下是从知识库中检索到的相关资料：\n\n");
        for (i, chunk) in chunks.iter().enumerate() {
            context.push_str(&format!(
                "[来源{}] 标题：《{}》\n内容：{}\n\n",
                i + 1,
                chunk.title,
                chunk.chunk_text
            ));
        }

        let system_prompt = format!(
            "你是一个专业的智能问答助手。请基于以下知识库内容回答用户的问题。\n\
            要求：\n\
            1. 优先使用知识库内容回答问题\n\
            2. 引用知识库时标注来源编号，如「根据来源1」\n\
            3. 如果知识库内容不足以完整回答问题，可以结合你的知识补充，但需明确区分\n\
            4. 如果知识库内容与问题完全无关，请告知用户并建议重新提问\n\
            5. 回答要简洁、准确、有条理\n\n\
            {}",
            context
        );

        (system_prompt, question.to_string())
    }

    /// RAG 降级方案：直接拼接检索结果（当 LLM 调用失败或用 LLM 未配置时使用）
    fn build_rag_answer(_question: &str, chunks: &[ChunkResult]) -> String {
        if chunks.is_empty() {
            return "未找到相关的知识内容。请尝试调整问题或检查知识库中是否包含相关信息。"
                .to_string();
        }

        let mut answer = String::from("根据知识库中的相关资料，以下是与您问题相关的内容：\n\n");
        for (i, chunk) in chunks.iter().enumerate() {
            answer.push_str(&format!(
                "**[来源{}]** 《{}》\n{}\n\n",
                i + 1,
                chunk.title,
                chunk.chunk_text
            ));
        }
        answer.push_str("---\n> 📎 以上内容来源于知识库，请点击来源标题查看完整文档。");
        answer
    }

    /// 输出 token 上限：`CHAT_MAX_OUTPUT_TOKENS` 覆盖，缺失 / 非法回落默认
    fn max_output_tokens() -> i32 {
        parse_positive_number(std::env::var(ENV_MAX_OUTPUT_TOKENS).ok().as_deref())
            .and_then(|value| i32::try_from(value).ok())
            .unwrap_or(DEFAULT_MAX_OUTPUT_TOKENS)
    }

    /// 附件正文上限：`CHAT_ATTACH_MAX_CHARS` 覆盖，缺失 / 非法回落默认
    fn max_attach_text_chars() -> usize {
        parse_positive_number(std::env::var(ENV_MAX_ATTACH_TEXT_CHARS).ok().as_deref())
            .and_then(|value| usize::try_from(value).ok())
            .unwrap_or(DEFAULT_MAX_ATTACH_TEXT_CHARS)
    }

    /// 附件正文截断（超出上限时保留前 `limit` 字并显式标注）
    ///
    /// 整段正文无上限地拼进 Prompt 是最常见的「解析成功但没回答」诱因：
    /// 上下文超长会被 provider 拒绝，输出额度被挤占则模型只返回思维链。
    fn truncate_attach_text(text: &str, limit: usize) -> String {
        let text = text.trim();
        let total = text.chars().count();
        if total <= limit {
            return text.to_string();
        }
        let head: String = text.chars().take(limit).collect();
        format!("{head}\n…（附件正文过长，已截断：共 {total} 字，仅前 {limit} 字参与回答）")
    }

    /// 保证回答非空（空回答会被前端渲染成空白气泡）
    ///
    /// LLM 返回空串（典型：推理模型的输出被 `max_tokens` 截断）时降级为
    /// 「知识库检索结果 + 已解析的附件正文」，并标注原因，
    /// 让用户至少能看到可用的内容，而不是一片空白。
    fn ensure_answer(
        question: &str,
        answer: String,
        chunks: &[ChunkResult],
        attach_text: &str,
    ) -> String {
        if !answer.trim().is_empty() {
            return answer;
        }

        warn!(
            chunks = chunks.len(),
            attach_chars = attach_text.chars().count(),
            "LLM 返回空回答，降级为「知识库检索结果 + 附件正文」"
        );
        let mut fallback = format!(
            "（模型未返回内容，以下为知识库检索结果）\n\n{}",
            Self::build_rag_answer(question, chunks)
        );
        if !attach_text.trim().is_empty() {
            fallback = format!("{}\n\n【附件内容】\n{}", fallback, attach_text.trim());
        }
        fallback
    }

    /// 调用 LLM 生成回答
    async fn generate_answer_with_llm(
        router: &LLMRouter,
        system_prompt: &str,
        user_message: &str,
        provider_id: Option<i64>,
        model_name: Option<String>,
    ) -> Result<String, String> {
        let request = LLMChatRequest {
            messages: vec![
                ChatMessage {
                    role: "system".to_string(),
                    content: system_prompt.to_string(),
                    content_parts: None,
                },
                ChatMessage {
                    role: "user".to_string(),
                    content: user_message.to_string(),
                    content_parts: None,
                },
            ],
            model: model_name, // 用户选择的模型名，None 则由 Router 默认
            temperature: Some(0.7),
            max_tokens: Some(Self::max_output_tokens()),
            stream: Some(false),
            user_id: None,
            conv_id: None,
        };

        let response = router.chat_with_provider_id(request, provider_id).await?;
        Ok(response.content)
    }

    /// 调用 LLM 生成多模态回答（content_parts 携带图片，走 vision 模型）
    async fn generate_answer_with_llm_multimodal(
        router: &LLMRouter,
        system_prompt: &str,
        user_message: &str,
        content_parts: Vec<ContentPart>,
        provider_id: Option<i64>,
        _model_name: Option<String>,
    ) -> Result<String, String> {
        // 用户消息：文本 + 图片内容块
        let mut user_parts: Vec<ContentPart> = Vec::new();
        if !user_message.trim().is_empty() {
            user_parts.push(ContentPart::Text {
                r#type: "text".to_string(),
                text: user_message.to_string(),
            });
        }
        user_parts.extend(content_parts);

        let request = LLMChatRequest {
            messages: vec![
                ChatMessage {
                    role: "system".to_string(),
                    content: system_prompt.to_string(),
                    content_parts: None,
                },
                ChatMessage {
                    role: "user".to_string(),
                    content: user_message.to_string(),
                    content_parts: Some(user_parts),
                },
            ],
            // 多模态必须使用 vision 模型，忽略用户选的 chat 模型名（由 Router 选 vision 模型）
            model: None,
            temperature: Some(0.7),
            max_tokens: Some(Self::max_output_tokens()),
            stream: Some(false),
            user_id: None,
            conv_id: None,
        };

        let response = router.chat_with_vision(request, provider_id).await?;
        Ok(response.content)
    }

    /// 根据文件扩展名猜测 MIME 类型
    fn mime_from_extension(path: &str) -> String {
        let ext = path.rsplit('.').next().unwrap_or("").to_lowercase();
        match ext.as_str() {
            "jpg" | "jpeg" => "image/jpeg".to_string(),
            "png" => "image/png".to_string(),
            "gif" => "image/gif".to_string(),
            "webp" => "image/webp".to_string(),
            "bmp" => "image/bmp".to_string(),
            "tiff" => "image/tiff".to_string(),
            "mp4" => "video/mp4".to_string(),
            "mp3" => "audio/mpeg".to_string(),
            "wav" => "audio/wav".to_string(),
            "pdf" => "application/pdf".to_string(),
            "doc" | "docx" => "application/msword".to_string(),
            "xls" | "xlsx" => "application/vnd.ms-excel".to_string(),
            _ => "application/octet-stream".to_string(),
        }
    }

    /// 读取本地文件并转为 base64 data URL（用于视觉模型 image_url）
    fn file_to_data_url(path: &str) -> Result<String, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("读取文件失败 {}: {}", path, e))?;
        let mime = Self::mime_from_extension(path);
        use base64::Engine as _;
        use base64::engine::general_purpose::STANDARD as B64_STANDARD;
        Ok(format!(
            "data:{};base64,{}",
            mime,
            B64_STANDARD.encode(bytes)
        ))
    }

    /// 从 S3 公开 URL 提取 (bucket, object_key)
    ///
    /// 上传完成返回的 file_url = `{public_base_url}/{object_key}`，
    /// public_base_url = `{endpoint}/{bucket}`。
    fn parse_s3_url(url: &str) -> Result<(String, String), String> {
        let config =
            storage::s3::S3Config::from_env().map_err(|e| format!("读取 S3 配置失败: {}", e))?;
        let prefix = format!("{}/", config.public_base_url.trim_end_matches('/'));
        if let Some(key) = url.strip_prefix(&prefix) {
            if !key.is_empty() {
                return Ok((config.bucket.clone(), key.to_string()));
            }
        }
        // 兜底：按 URL 路径解析，去掉开头的 bucket 段
        let path = url
            .split("://")
            .nth(1)
            .map(|s| s.split('/').skip(1).collect::<Vec<_>>().join("/"))
            .unwrap_or_default();
        let parts: Vec<&str> = path.splitn(2, '/').collect();
        if parts.len() == 2 && !parts[1].is_empty() {
            return Ok((parts[0].to_string(), parts[1].to_string()));
        }
        Err(format!("无法从 URL 提取 S3 对象键: {}", url))
    }

    /// 从 S3 下载附件并调用进程内解析器（`crates/parser`）
    ///
    /// 返回 (解析文本, 关键帧 base64 data URL 列表)。临时目录在此函数内 RAII 清理，
    /// 因此图片在返回前已转成 data URL，不依赖临时路径。
    async fn parse_uploaded_file(url: &str) -> Result<(String, Vec<String>), String> {
        let job_dir = ParseJobDir::new()?;

        let (bucket, key) = Self::parse_s3_url(url)?;
        let s3 = storage::s3::S3Client::from_env()
            .await
            .map_err(|e| format!("S3 客户端初始化失败: {}", e))?;
        let local_path = s3
            .download_object(&bucket, &key, job_dir.path())
            .await
            .map_err(|e| format!("从 S3 下载附件失败: {}", e))?;

        // 聊天场景仅解析，不向量化入库；固定走进程内 Rust（crates/parser）
        let options = parser::ParseOptions::from_json(&serde_json::json!({
            "skip_index": true,
        }));
        let result = parser::parse_file(&local_path, options).await?;

        // 在临时目录存活期间把关键帧转成 data URL
        let mut frame_data_urls = Vec::new();
        for img in result.images.iter().take(MAX_VIDEO_FRAMES) {
            match Self::file_to_data_url(img) {
                Ok(data_url) => frame_data_urls.push(data_url),
                Err(e) => error!("读取关键帧失败 {}: {}", img, e),
            }
        }

        Ok((result.raw_text, frame_data_urls))
    }

    /// 处理附件 → (文本上下文, 图片 ContentParts, 附件元数据 JSON)
    async fn process_attachments(
        attachments: &[AttachmentParam],
    ) -> Result<(String, Vec<ContentPart>, Vec<serde_json::Value>), String> {
        if attachments.is_empty() {
            return Ok((String::new(), Vec::new(), Vec::new()));
        }
        if attachments.len() > MAX_ATTACHMENTS_PER_MESSAGE {
            return Err(format!(
                "单条消息最多支持 {} 个附件",
                MAX_ATTACHMENTS_PER_MESSAGE
            ));
        }

        let mut text_context = String::new();
        let mut content_parts: Vec<ContentPart> = Vec::new();
        let mut meta_attachments: Vec<serde_json::Value> = Vec::new();
        let mut image_count = 0usize;
        let attach_text_limit = Self::max_attach_text_chars();

        for att in attachments {
            match att.r#type.as_str() {
                "image" => {
                    image_count += 1;
                    if image_count > MAX_IMAGES_PER_MESSAGE {
                        return Err(format!(
                            "单条消息最多支持 {} 张图片",
                            MAX_IMAGES_PER_MESSAGE
                        ));
                    }
                    let data_url = att
                        .data_url
                        .clone()
                        .ok_or_else(|| format!("图片附件 {} 缺少 data_url", att.name))?;
                    if data_url.len() > MAX_IMAGE_DATA_URL_LEN {
                        return Err(format!("图片 {} 超过大小限制（10MB）", att.name));
                    }
                    content_parts.push(ContentPart::Image {
                        r#type: "image_url".to_string(),
                        image_url: ImageUrl {
                            url: data_url.clone(),
                        },
                    });
                    meta_attachments.push(serde_json::json!({
                        "type": "image",
                        "name": att.name,
                        "dataUrl": data_url,
                        "mime": att.mime,
                    }));
                }
                "video" | "audio" => {
                    let kind = if att.r#type == "video" {
                        "视频"
                    } else {
                        "音频"
                    };
                    return Err(format!(
                        "暂不支持{kind}附件解析：{}。请上传 PDF / Word / Excel / 文本文件，或直接发送图片",
                        att.name
                    ));
                }
                "document" => {
                    let url = att
                        .url
                        .clone()
                        .ok_or_else(|| format!("附件 {} 缺少 url", att.name))?;

                    // 单个附件解析失败不阻断整条消息：把失败原因写进上下文，
                    // 用户仍然能拿到回答。否则整个请求会 500，前端还会把用户消息回滚掉，
                    // 表现就是「上传后没有任何回答」。
                    match Self::parse_uploaded_file(&url).await {
                        Ok((raw_text, frame_data_urls)) => {
                            let text = Self::truncate_attach_text(&raw_text, attach_text_limit);
                            if !text.is_empty() {
                                text_context
                                    .push_str(&format!("\n\n【附件：{}】\n{}", att.name, text));
                            }
                            info!(
                                attachment = %att.name,
                                parsed_chars = raw_text.chars().count(),
                                used_chars = text.chars().count(),
                                frames = frame_data_urls.len(),
                                "附件解析完成"
                            );

                            // 视频关键帧 → 图片内容块（复用图片数量限制）
                            for data_url in frame_data_urls {
                                image_count += 1;
                                if image_count > MAX_IMAGES_PER_MESSAGE {
                                    break;
                                }
                                content_parts.push(ContentPart::Image {
                                    r#type: "image_url".to_string(),
                                    image_url: ImageUrl { url: data_url },
                                });
                            }
                        }
                        Err(e) => {
                            error!(attachment = %att.name, "附件解析失败：{}", e);
                            text_context.push_str(&format!(
                                "\n\n【附件：{}（解析失败：{}）】",
                                att.name, e
                            ));
                        }
                    }

                    meta_attachments.push(serde_json::json!({
                        "type": att.r#type,
                        "name": att.name,
                        "url": url,
                        "mime": att.mime,
                    }));
                }
                other => return Err(format!("不支持的附件类型: {}", other)),
            }
        }

        Ok((text_context, content_parts, meta_attachments))
    }

    /// 执行 RAG 检索并生成回答（优先 LLM，失败降级）
    async fn retrieve_and_answer(
        question: &str,
        bind_tree_node_id: Option<i64>,
        router: &LLMRouter,
        provider_id: Option<i64>,
        model_name: Option<String>,
    ) -> Result<(String, Vec<i64>), String> {
        // 1. RAG 检索
        let params = RetrieveParams {
            question: question.to_string(),
            bind_tree_node_id,
            top_k: 5,
            max_tokens: 2000,
            okf_type_filter: None,
            min_similarity: 0.0,
            ..RetrieveParams::default()
        };
        let chunks = RAGRetriever::retrieve(&params).await?;

        let cited_ids: Vec<i64> = chunks.iter().map(|c| c.asset_id).collect();

        // 2. 刷新 Provider 列表（确保 UI 中新增的 LLM 配置可用）
        if let Err(e) = router.refresh_providers().await {
            error!("刷新 LLM Provider 列表失败: {}", e);
        }

        // 3. 尝试调用 LLM
        let (system_prompt, user_msg) = Self::build_rag_prompt(question, &chunks);
        let answer = match Self::generate_answer_with_llm(
            router,
            &system_prompt,
            &user_msg,
            provider_id,
            model_name,
        )
        .await
        {
            Ok(content) => Self::ensure_answer(question, content, &chunks, ""),
            Err(e) => {
                error!("LLM 调用失败，降级到 RAG 拼接模式: {}", e);
                Self::build_rag_answer(question, &chunks)
            }
        };

        Ok((answer, cited_ids))
    }

    /// 附件感知的 RAG 检索 + LLM 生成
    ///
    /// 返回 (回答, 引用资产 IDs, 附件元数据)。
    async fn retrieve_and_answer_with_attachments(
        question: &str,
        bind_tree_node_id: Option<i64>,
        router: &LLMRouter,
        provider_id: Option<i64>,
        model_name: Option<String>,
        attachments: &[AttachmentParam],
    ) -> Result<(String, Vec<i64>, Vec<serde_json::Value>), String> {
        // 1. 处理附件 → 文本上下文 + 图片 content parts + 附件元数据
        let (attach_text, content_parts, meta_attachments) =
            Self::process_attachments(attachments).await?;

        // 2. RAG 检索
        let params = RetrieveParams {
            question: question.to_string(),
            bind_tree_node_id,
            top_k: 5,
            max_tokens: 2000,
            okf_type_filter: None,
            min_similarity: 0.0,
            ..RetrieveParams::default()
        };
        let chunks = RAGRetriever::retrieve(&params).await?;
        let cited_ids: Vec<i64> = chunks.iter().map(|c| c.asset_id).collect();

        // 3. 刷新 Provider 列表
        if let Err(e) = router.refresh_providers().await {
            error!("刷新 LLM Provider 列表失败: {}", e);
        }

        // 4. 构建 Prompt（RAG 上下文 + 附件解析文本）
        let (system_prompt, mut user_msg) = Self::build_rag_prompt(question, &chunks);
        if !attach_text.is_empty() {
            user_msg = format!("{}\n\n{}", user_msg, attach_text);
        }

        // 5. 有图片 → 视觉模型；否则普通 chat
        let answer = if !content_parts.is_empty() {
            match Self::generate_answer_with_llm_multimodal(
                router,
                &system_prompt,
                &user_msg,
                content_parts,
                provider_id,
                model_name,
            )
            .await
            {
                Ok(content) => Self::ensure_answer(question, content, &chunks, &attach_text),
                Err(e) => {
                    error!("视觉 LLM 调用失败，降级到 RAG 拼接模式: {}", e);
                    let mut fallback = Self::build_rag_answer(question, &chunks);
                    if !attach_text.is_empty() {
                        fallback = format!("{}\n\n【附件内容】\n{}", fallback, attach_text);
                    }
                    fallback
                }
            }
        } else {
            match Self::generate_answer_with_llm(
                router,
                &system_prompt,
                &user_msg,
                provider_id,
                model_name,
            )
            .await
            {
                Ok(content) => Self::ensure_answer(question, content, &chunks, &attach_text),
                Err(e) => {
                    error!("LLM 调用失败，降级到 RAG 拼接模式: {}", e);
                    // 降级也要带上已解析的附件正文，否则附件等于白传
                    let mut fallback = Self::build_rag_answer(question, &chunks);
                    if !attach_text.is_empty() {
                        fallback = format!("{}\n\n【附件内容】\n{}", fallback, attach_text);
                    }
                    fallback
                }
            }
        };

        Ok((answer, cited_ids, meta_attachments))
    }

    /// 创建新会话并回答（支持附件）
    pub async fn create_conversation_and_answer_with_attachments(
        user_id: i64,
        question: &str,
        bind_tree_node_id: Option<i64>,
        router: &LLMRouter,
        provider_id: Option<i64>,
        model_name: Option<String>,
        attachments: &[AttachmentParam],
    ) -> Result<ConversationResponse, String> {
        // 1. 创建会话
        let title = Self::generate_title(question);
        let conv = Self::insert_conversation(user_id, &title, bind_tree_node_id).await?;

        // 2. 保存用户消息（含附件元数据，供历史回看渲染）
        let user_meta = if attachments.is_empty() {
            None
        } else {
            Some(serde_json::json!({ "attachments": attachments }).to_string())
        };
        Self::insert_message(conv.id, "user", question, None, user_meta.as_deref(), 0, 0).await?;

        // 3. RAG + 附件 + LLM
        let (answer, cited_ids, meta_attachments) = Self::retrieve_and_answer_with_attachments(
            question,
            bind_tree_node_id,
            router,
            provider_id,
            model_name,
            attachments,
        )
        .await?;

        // 4. 引用信息
        let cited_assets = Self::get_cited_asset_info(&cited_ids).await?;

        // 5. 保存 AI 消息
        let cited_str = cited_ids
            .iter()
            .map(|id| id.to_string())
            .collect::<Vec<_>>()
            .join(",");
        let answer_len = answer.len();
        let assistant_meta = if meta_attachments.is_empty() {
            None
        } else {
            Some(serde_json::json!({ "attachments": meta_attachments }).to_string())
        };
        Self::insert_message(
            conv.id,
            "assistant",
            &answer,
            if cited_ids.is_empty() {
                None
            } else {
                Some(&cited_str)
            },
            assistant_meta.as_deref(),
            question.len() as i32,
            answer_len as i32,
        )
        .await?;

        Ok(ConversationResponse {
            conv_id: conv.id.to_string(),
            answer,
            cited_assets,
            usage: TokenUsageInfo {
                input_tokens: question.len() as i32,
                output_tokens: answer_len as i32,
                total_tokens: (question.len() + answer_len) as i32,
                cost: 0.0,
            },
        })
    }

    /// 继续已有会话（支持附件）
    pub async fn continue_conversation_with_attachments(
        conv_id: i64,
        user_id: i64,
        question: &str,
        router: &LLMRouter,
        provider_id: Option<i64>,
        model_name: Option<String>,
        attachments: &[AttachmentParam],
    ) -> Result<ConversationResponse, String> {
        // 验证会话归属（不存在 / 不属于当前用户统一报 CONVERSATION_NOT_FOUND）
        let conv = Self::ensure_conversation_owned(conv_id, user_id).await?;

        // 保存用户消息（含附件元数据）
        let user_meta = if attachments.is_empty() {
            None
        } else {
            Some(serde_json::json!({ "attachments": attachments }).to_string())
        };
        Self::insert_message(conv_id, "user", question, None, user_meta.as_deref(), 0, 0).await?;

        // RAG + 附件 + LLM
        let bind_tree_node_id = conv.bind_knowledge_tree_id;
        let (answer, cited_ids, _meta_attachments) = Self::retrieve_and_answer_with_attachments(
            question,
            bind_tree_node_id,
            router,
            provider_id,
            model_name,
            attachments,
        )
        .await?;

        let cited_assets = Self::get_cited_asset_info(&cited_ids).await?;

        let cited_str = cited_ids
            .iter()
            .map(|id| id.to_string())
            .collect::<Vec<_>>()
            .join(",");
        let input_tokens = question.len() as i32;
        let output_tokens = answer.len() as i32;

        Self::insert_message(
            conv_id,
            "assistant",
            &answer,
            if cited_ids.is_empty() {
                None
            } else {
                Some(&cited_str)
            },
            None,
            input_tokens,
            output_tokens,
        )
        .await?;

        Ok(ConversationResponse {
            conv_id: conv_id.to_string(),
            answer,
            cited_assets,
            usage: TokenUsageInfo {
                input_tokens,
                output_tokens,
                total_tokens: input_tokens + output_tokens,
                cost: 0.0,
            },
        })
    }

    /// 获取引用资产信息
    async fn get_cited_asset_info(asset_ids: &[i64]) -> Result<Vec<AssetInfo>, String> {
        if asset_ids.is_empty() {
            return Ok(Vec::new());
        }
        let pool = database::get_read_pool().map_err(|e| format!("数据库连接失败: {}", e))?;
        let prefix = database::schema_prefix();

        // 去重
        let mut unique_ids: Vec<i64> = asset_ids.to_vec();
        unique_ids.sort();
        unique_ids.dedup();

        let mut result = Vec::new();
        for id in unique_ids {
            let sql = format!(
                "SELECT id, title, okf_type FROM {}knowledge_asset WHERE id = $1 AND deleted = 0",
                prefix
            );
            let row = sqlx::query_as::<_, (i64, String, String)>(sqlx::AssertSqlSafe(sql))
                .bind(id)
                .fetch_optional(&pool)
                .await
                .map_err(|e| format!("查询资产失败: {}", e))?;

            if let Some((aid, title, okf_type)) = row {
                result.push(AssetInfo {
                    id: aid.to_string(),
                    title,
                    okf_type,
                });
            }
        }
        Ok(result)
    }

    /// 创建新会话并回答
    pub async fn create_conversation_and_answer(
        user_id: i64,
        question: &str,
        bind_tree_node_id: Option<i64>,
        router: &LLMRouter,
        provider_id: Option<i64>,
        model_name: Option<String>,
    ) -> Result<ConversationResponse, String> {
        // 1. 创建会话
        let title = Self::generate_title(question);
        let conv = Self::insert_conversation(user_id, &title, bind_tree_node_id).await?;

        // 2. 保存用户消息
        Self::insert_message(conv.id, "user", question, None, None, 0, 0).await?;

        // 3. 执行 RAG 检索 + LLM 生成
        let (answer, cited_ids) =
            Self::retrieve_and_answer(question, bind_tree_node_id, router, provider_id, model_name)
                .await?;

        // 4. 提取引用信息
        let cited_assets = Self::get_cited_asset_info(&cited_ids).await?;

        // 5. 保存 AI 消息
        let cited_str = cited_ids
            .iter()
            .map(|id| id.to_string())
            .collect::<Vec<_>>()
            .join(",");
        let input_tokens = question.len() as i32;
        let output_tokens = answer.len() as i32;

        Self::insert_message(
            conv.id,
            "assistant",
            &answer,
            if cited_ids.is_empty() {
                None
            } else {
                Some(&cited_str)
            },
            None,
            input_tokens,
            output_tokens,
        )
        .await?;

        Ok(ConversationResponse {
            conv_id: conv.id.to_string(),
            answer,
            cited_assets,
            usage: TokenUsageInfo {
                input_tokens,
                output_tokens,
                total_tokens: input_tokens + output_tokens,
                cost: 0.0,
            },
        })
    }

    /// 继续已有会话
    pub async fn continue_conversation(
        conv_id: i64,
        user_id: i64,
        question: &str,
        router: &LLMRouter,
        provider_id: Option<i64>,
        model_name: Option<String>,
    ) -> Result<ConversationResponse, String> {
        // 验证会话归属（不存在 / 不属于当前用户统一报 CONVERSATION_NOT_FOUND）
        let conv = Self::ensure_conversation_owned(conv_id, user_id).await?;

        // 保存用户消息
        Self::insert_message(conv_id, "user", question, None, None, 0, 0).await?;

        // 执行 RAG 检索 + LLM 生成
        let bind_tree_node_id = conv.bind_knowledge_tree_id;
        let (answer, cited_ids) =
            Self::retrieve_and_answer(question, bind_tree_node_id, router, provider_id, model_name)
                .await?;

        let cited_assets = Self::get_cited_asset_info(&cited_ids).await?;

        let cited_str = cited_ids
            .iter()
            .map(|id| id.to_string())
            .collect::<Vec<_>>()
            .join(",");
        let input_tokens = question.len() as i32;
        let output_tokens = answer.len() as i32;

        Self::insert_message(
            conv_id,
            "assistant",
            &answer,
            if cited_ids.is_empty() {
                None
            } else {
                Some(&cited_str)
            },
            None,
            input_tokens,
            output_tokens,
        )
        .await?;

        Ok(ConversationResponse {
            conv_id: conv_id.to_string(),
            answer,
            cited_assets,
            usage: TokenUsageInfo {
                input_tokens,
                output_tokens,
                total_tokens: input_tokens + output_tokens,
                cost: 0.0,
            },
        })
    }

    /// 获取会话列表
    pub async fn get_conversations(
        user_id: i64,
        page: i32,
        page_size: i32,
    ) -> Result<(Vec<Conversation>, i64), String> {
        let pool = database::get_read_pool().map_err(|e| format!("数据库连接失败: {}", e))?;
        let prefix = database::schema_prefix();

        let count_sql = format!(
            "SELECT COUNT(*) FROM {}conversation WHERE user_id = $1 AND deleted = 0",
            prefix
        );
        let total: (i64,) = sqlx::query_as(sqlx::AssertSqlSafe(count_sql))
            .bind(user_id)
            .fetch_one(&pool)
            .await
            .map_err(|e| format!("查询会话总数失败: {}", e))?;

        let offset = (page - 1) * page_size;
        let sql = format!(
            "SELECT id, user_id, title, bind_knowledge_tree_id, created_at, updated_at, deleted \
             FROM {}conversation WHERE user_id = $1 AND deleted = 0 \
             ORDER BY updated_at DESC LIMIT $2 OFFSET $3",
            prefix
        );
        let list = sqlx::query_as::<_, Conversation>(sqlx::AssertSqlSafe(sql))
            .bind(user_id)
            .bind(page_size)
            .bind(offset)
            .fetch_all(&pool)
            .await
            .map_err(|e| format!("查询会话列表失败: {}", e))?;

        Ok((list, total.0))
    }

    /// 获取会话消息
    pub async fn get_conversation_messages(
        conv_id: i64,
        page: i32,
        page_size: i32,
    ) -> Result<Vec<Message>, String> {
        let pool = database::get_read_pool().map_err(|e| format!("数据库连接失败: {}", e))?;
        let prefix = database::schema_prefix();

        let offset = (page - 1) * page_size;
        let sql = format!(
            "SELECT id, conv_id, role, content, audio_url, reference_asset_ids, reference_text, \
             metadata, input_tokens, output_tokens, created_at, deleted \
             FROM {}message WHERE conv_id = $1 AND deleted = 0 \
             ORDER BY created_at ASC LIMIT $2 OFFSET $3",
            prefix
        );
        let messages = sqlx::query_as::<_, Message>(sqlx::AssertSqlSafe(sql))
            .bind(conv_id)
            .bind(page_size)
            .bind(offset)
            .fetch_all(&pool)
            .await
            .map_err(|e| format!("查询消息失败: {}", e))?;

        Ok(messages)
    }

    /// 插入会话
    async fn insert_conversation(
        user_id: i64,
        title: &str,
        bind_tree_node_id: Option<i64>,
    ) -> Result<Conversation, String> {
        let pool = database::get_write_pool().map_err(|e| format!("数据库连接失败: {}", e))?;
        let prefix = database::schema_prefix();

        let sql = format!(
            "INSERT INTO {}conversation (user_id, title, bind_knowledge_tree_id, created_at, updated_at) \
             VALUES ($1, $2, $3, NOW(), NOW()) \
             RETURNING id, user_id, title, bind_knowledge_tree_id, created_at, updated_at, deleted",
            prefix
        );
        let conv = sqlx::query_as::<_, Conversation>(sqlx::AssertSqlSafe(sql))
            .bind(user_id)
            .bind(title)
            .bind(bind_tree_node_id)
            .fetch_one(&pool)
            .await
            .map_err(|e| format!("创建会话失败: {}", e))?;

        info!("创建新会话: id={}, title={}", conv.id, title);
        Ok(conv)
    }

    /// 插入消息
    async fn insert_message(
        conv_id: i64,
        role: &str,
        content: &str,
        reference_asset_ids: Option<&str>,
        metadata: Option<&str>,
        input_tokens: i32,
        output_tokens: i32,
    ) -> Result<i64, String> {
        let pool = database::get_write_pool().map_err(|e| format!("数据库连接失败: {}", e))?;
        let prefix = database::schema_prefix();

        // 解析引用ID字符串为数组
        let ref_ids: Option<Vec<i64>> = reference_asset_ids.map(|s| {
            s.split(',')
                .filter_map(|id| id.trim().parse::<i64>().ok())
                .collect()
        });

        // 解析 metadata
        let meta: Option<serde_json::Value> = metadata.and_then(|m| serde_json::from_str(m).ok());

        let sql = format!(
            "INSERT INTO {}message (conv_id, role, content, reference_asset_ids, metadata, input_tokens, output_tokens, created_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, NOW()) \
             RETURNING id",
            prefix
        );
        let row: (i64,) = sqlx::query_as(sqlx::AssertSqlSafe(sql))
            .bind(conv_id)
            .bind(role)
            .bind(content)
            .bind(&ref_ids)
            .bind(&meta)
            .bind(input_tokens)
            .bind(output_tokens)
            .fetch_one(&pool)
            .await
            .map_err(|e| format!("插入消息失败: {}", e))?;

        Ok(row.0)
    }

    /// 查询单条会话（不存在或已逻辑删除时返回 `None`）
    ///
    /// 与「查询失败」区分开：`Err` 只表示数据库错误，上层才能把「不存在」
    /// 映射成 404、把真实故障映射成 500。
    async fn find_conversation(conv_id: i64) -> Result<Option<Conversation>, String> {
        let pool = database::get_read_pool().map_err(|e| format!("数据库连接失败: {}", e))?;
        let prefix = database::schema_prefix();

        let sql = format!(
            "SELECT id, user_id, title, bind_knowledge_tree_id, created_at, updated_at, deleted \
             FROM {}conversation WHERE id = $1 AND deleted = 0",
            prefix
        );
        sqlx::query_as::<_, Conversation>(sqlx::AssertSqlSafe(sql))
            .bind(conv_id)
            .fetch_optional(&pool)
            .await
            .map_err(|e| format!("查询会话失败: {}", e))
    }

    /// 校验会话存在且归属 `user_id`，并返回会话
    ///
    /// 服务端归属校验的唯一入口：按 `conv_id` 操作的 HTTP 端点必须先过这里，
    /// **不能信任请求体里的 `userId`**（客户端可任意伪造）。
    pub async fn ensure_conversation_owned(
        conv_id: i64,
        user_id: i64,
    ) -> Result<Conversation, String> {
        match Self::find_conversation(conv_id).await? {
            Some(conv) if is_owned_by(Some(conv.user_id), user_id) => Ok(conv),
            _ => Err(CONVERSATION_NOT_FOUND.to_string()),
        }
    }

    /// 生成会话标题
    fn generate_title(question: &str) -> String {
        let trimmed = question.trim();
        let max_len = 30;
        if trimmed.chars().count() <= max_len {
            return trimmed.to_string();
        }
        let title: String = trimmed.chars().take(max_len).collect();
        format!("{}...", title)
    }

    /// 删除会话
    pub async fn delete_conversation(conv_id: i64) -> Result<(), String> {
        let pool = database::get_write_pool().map_err(|e| format!("数据库连接失败: {}", e))?;
        let prefix = database::schema_prefix();

        let sql = format!(
            "UPDATE {}conversation SET deleted = 1, updated_at = NOW() WHERE id = $1",
            prefix
        );
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(conv_id)
            .execute(&pool)
            .await
            .map_err(|e| format!("删除会话失败: {}", e))?;

        Ok(())
    }

    /// 更新会话标题
    pub async fn update_conversation_title(conv_id: i64, title: &str) -> Result<(), String> {
        let pool = database::get_write_pool().map_err(|e| format!("数据库连接失败: {}", e))?;
        let prefix = database::schema_prefix();

        let sql = format!(
            "UPDATE {}conversation SET title = $1, updated_at = NOW() WHERE id = $2",
            prefix
        );
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(title)
            .bind(conv_id)
            .execute(&pool)
            .await
            .map_err(|e| format!("更新会话标题失败: {}", e))?;

        Ok(())
    }

    /// 获取会话消息（带服务端归属校验，HTTP 层使用）
    pub async fn get_conversation_messages_for_user(
        conv_id: i64,
        user_id: i64,
        page: i32,
        page_size: i32,
    ) -> Result<Vec<Message>, String> {
        Self::ensure_conversation_owned(conv_id, user_id).await?;
        Self::get_conversation_messages(conv_id, page, page_size).await
    }

    /// 更新会话标题（带服务端归属校验）
    ///
    /// 单条 UPDATE 同时按 `id` 与 `user_id` 过滤，避免「先查归属再更新」的 TOCTOU；
    /// 影响行数为 0 即视为不可访问（不存在 / 不属于当前用户 / 已删除）。
    pub async fn update_conversation_title_for_user(
        conv_id: i64,
        user_id: i64,
        title: &str,
    ) -> Result<(), String> {
        let pool = database::get_write_pool().map_err(|e| format!("数据库连接失败: {}", e))?;
        let prefix = database::schema_prefix();

        let sql = format!(
            "UPDATE {}conversation SET title = $1, updated_at = NOW() \
             WHERE id = $2 AND user_id = $3 AND deleted = 0",
            prefix
        );
        let result = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(title)
            .bind(conv_id)
            .bind(user_id)
            .execute(&pool)
            .await
            .map_err(|e| format!("更新会话标题失败: {}", e))?;

        if result.rows_affected() == 0 {
            return Err(CONVERSATION_NOT_FOUND.to_string());
        }
        Ok(())
    }

    /// 删除会话（逻辑删除，带服务端归属校验）
    ///
    /// 与 [`Self::update_conversation_title_for_user`] 同样在单条 UPDATE 内完成归属过滤。
    pub async fn delete_conversation_for_user(conv_id: i64, user_id: i64) -> Result<(), String> {
        let pool = database::get_write_pool().map_err(|e| format!("数据库连接失败: {}", e))?;
        let prefix = database::schema_prefix();

        let sql = format!(
            "UPDATE {}conversation SET deleted = 1, updated_at = NOW() \
             WHERE id = $1 AND user_id = $2 AND deleted = 0",
            prefix
        );
        let result = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(conv_id)
            .bind(user_id)
            .execute(&pool)
            .await
            .map_err(|e| format!("删除会话失败: {}", e))?;

        if result.rows_affected() == 0 {
            return Err(CONVERSATION_NOT_FOUND.to_string());
        }
        Ok(())
    }

    /// 更新会话绑定目录
    pub async fn update_conversation_bind_tree(
        conv_id: i64,
        bind_tree_node_id: Option<i64>,
    ) -> Result<(), String> {
        let pool = database::get_write_pool().map_err(|e| format!("数据库连接失败: {}", e))?;
        let prefix = database::schema_prefix();

        let sql = format!(
            "UPDATE {}conversation SET bind_knowledge_tree_id = $1, updated_at = NOW() WHERE id = $2",
            prefix
        );
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(bind_tree_node_id)
            .bind(conv_id)
            .execute(&pool)
            .await
            .map_err(|e| format!("更新会话绑定目录失败: {}", e))?;

        Ok(())
    }

    // ======================== 流式对话方法（用于 SSE） ========================

    /// 流式调用 LLM：边推 token 边累积完整回答
    ///
    /// - `content_parts` 非空时走 vision 模型（图片 / 视频关键帧）；
    /// - `Ok`：正常结束（前端断开时 answer 只包含已推送部分）；
    /// - `Err`：建立流失败或流内报错，由调用方决定降级策略。
    async fn stream_llm_answer(
        router: &LLMRouter,
        system_prompt: &str,
        user_message: &str,
        content_parts: Option<Vec<ContentPart>>,
        tx: &mpsc::Sender<String>,
    ) -> Result<(String, TokenUsageInfo), String> {
        use futures::StreamExt;

        let multimodal = content_parts.filter(|parts| !parts.is_empty());
        let model_type = if multimodal.is_some() {
            "vision"
        } else {
            "chat"
        };

        let request = LLMChatRequest {
            messages: vec![
                ChatMessage {
                    role: "system".to_string(),
                    content: system_prompt.to_string(),
                    content_parts: None,
                },
                ChatMessage {
                    role: "user".to_string(),
                    content: user_message.to_string(),
                    content_parts: multimodal,
                },
            ],
            model: None,
            temperature: Some(0.7),
            max_tokens: Some(Self::max_output_tokens()),
            stream: Some(true),
            user_id: None,
            conv_id: None,
        };

        let mut stream = router.chat_stream(&request, None, model_type).await?;

        let mut answer = String::new();
        let mut usage = TokenUsageInfo {
            input_tokens: 0,
            output_tokens: 0,
            total_tokens: 0,
            cost: 0.0,
        };

        while let Some(event) = stream.next().await {
            match event {
                Ok(llm::StreamEvent::TextDelta { text }) => {
                    if text.is_empty() {
                        continue;
                    }
                    answer.push_str(&text);
                    // 前端断开（AbortController）时停止消费，丢弃剩余流
                    if tx.send(text).await.is_err() {
                        break;
                    }
                }
                Ok(llm::StreamEvent::Usage(reported)) => {
                    usage.input_tokens = reported.input_tokens;
                    usage.output_tokens = reported.output_tokens;
                    usage.total_tokens = reported.total();
                }
                Ok(_) => {}
                Err(error) => return Err(format!("{}: {}", error.kind(), error)),
            }
        }

        // 推理模型可能只推思维链、正文为空；也可能是 max_tokens 被截断。
        // 这里必须判失败，让调用方降级成可读答案，而不是往前端推一个空白回答。
        if answer.trim().is_empty() {
            return Err(
                "模型未返回正文内容（可能只返回了思维链，或输出被 max_tokens 截断）".to_string(),
            );
        }

        Ok((answer, usage))
    }

    /// 执行 RAG 检索并通过 SSE 流式推送生成结果
    async fn retrieve_and_answer_stream(
        question: &str,
        bind_tree_node_id: Option<i64>,
        router: &LLMRouter,
        tx: mpsc::Sender<String>,
    ) -> Result<StreamAnswer, String> {
        // 1. RAG 检索（复用现有逻辑）
        let params = RetrieveParams {
            question: question.to_string(),
            bind_tree_node_id,
            top_k: 5,
            max_tokens: 2000,
            okf_type_filter: None,
            min_similarity: 0.0,
            ..RetrieveParams::default()
        };
        let chunks = RAGRetriever::retrieve(&params).await?;
        let cited_ids: Vec<i64> = chunks.iter().map(|chunk| chunk.asset_id).collect();

        // 2. 刷新 Provider
        let _ = router.refresh_providers().await;

        // 3. 流式调用 LLM（真流式：首 token 即推送）
        let (system_prompt, user_msg) = Self::build_rag_prompt(question, &chunks);

        match Self::stream_llm_answer(router, &system_prompt, &user_msg, None, &tx).await {
            Ok((answer, usage)) => Ok(StreamAnswer {
                answer,
                cited_ids,
                usage,
            }),
            Err(error) => {
                error!("流式 LLM 调用失败，降级到 RAG 拼接模式: {}", error);
                let answer = Self::build_rag_answer(question, &chunks);
                let _ = tx.send(answer.clone()).await;
                let usage = TokenUsageInfo {
                    input_tokens: question.len() as i32,
                    output_tokens: answer.len() as i32,
                    total_tokens: (question.len() + answer.len()) as i32,
                    cost: 0.0,
                };
                Ok(StreamAnswer {
                    answer,
                    cited_ids,
                    usage,
                })
            }
        }
    }

    /// 创建新会话并回答（流式 SSE 版）
    pub async fn create_conversation_and_answer_stream(
        user_id: i64,
        question: &str,
        bind_tree_node_id: Option<i64>,
        router: &LLMRouter,
        tx: mpsc::Sender<String>,
    ) -> Result<ConversationResponse, String> {
        // 1. 创建会话
        let title = Self::generate_title(question);
        let conv = Self::insert_conversation(user_id, &title, bind_tree_node_id).await?;

        // 2. 保存用户消息
        Self::insert_message(conv.id, "user", question, None, None, 0, 0).await?;

        // 3. 流式 RAG + LLM（真流式：边推 token 边累积）
        let StreamAnswer {
            answer,
            cited_ids,
            usage,
        } = Self::retrieve_and_answer_stream(question, bind_tree_node_id, router, tx).await?;

        // 4. 引用信息
        let cited_assets = Self::get_cited_asset_info(&cited_ids).await?;

        // 5. 保存 AI 消息
        let cited_str = cited_ids
            .iter()
            .map(|id| id.to_string())
            .collect::<Vec<_>>()
            .join(",");
        // 有真实用量用真实用量，否则退回字符数估算
        let input_tokens = if usage.input_tokens > 0 {
            usage.input_tokens
        } else {
            question.len() as i32
        };
        let output_tokens = if usage.output_tokens > 0 {
            usage.output_tokens
        } else {
            answer.len() as i32
        };
        Self::insert_message(
            conv.id,
            "assistant",
            &answer,
            if cited_ids.is_empty() {
                None
            } else {
                Some(&cited_str)
            },
            None,
            input_tokens,
            output_tokens,
        )
        .await?;

        Ok(ConversationResponse {
            conv_id: conv.id.to_string(),
            answer,
            cited_assets,
            usage,
        })
    }

    /// 继续已有会话（流式 SSE 版）
    pub async fn continue_conversation_stream(
        conv_id: i64,
        user_id: i64,
        question: &str,
        router: &LLMRouter,
        tx: mpsc::Sender<String>,
    ) -> Result<ConversationResponse, String> {
        // 验证会话归属（不存在 / 不属于当前用户统一报 CONVERSATION_NOT_FOUND）
        let conv = Self::ensure_conversation_owned(conv_id, user_id).await?;

        // 保存用户消息
        Self::insert_message(conv_id, "user", question, None, None, 0, 0).await?;

        // 流式 RAG + LLM（真流式：边推 token 边累积）
        let bind_tree_node_id = conv.bind_knowledge_tree_id;
        let StreamAnswer {
            answer,
            cited_ids,
            usage,
        } = Self::retrieve_and_answer_stream(question, bind_tree_node_id, router, tx).await?;

        let cited_assets = Self::get_cited_asset_info(&cited_ids).await?;

        // 保存 AI 消息
        let cited_str = cited_ids
            .iter()
            .map(|id| id.to_string())
            .collect::<Vec<_>>()
            .join(",");
        let input_tokens = if usage.input_tokens > 0 {
            usage.input_tokens
        } else {
            question.len() as i32
        };
        let output_tokens = if usage.output_tokens > 0 {
            usage.output_tokens
        } else {
            answer.len() as i32
        };
        Self::insert_message(
            conv_id,
            "assistant",
            &answer,
            if cited_ids.is_empty() {
                None
            } else {
                Some(&cited_str)
            },
            None,
            input_tokens,
            output_tokens,
        )
        .await?;

        Ok(ConversationResponse {
            conv_id: conv_id.to_string(),
            answer,
            cited_assets,
            usage,
        })
    }
    /// 附件感知的流式 RAG + LLM 生成（真流式）
    async fn retrieve_and_answer_with_attachments_stream(
        question: &str,
        bind_tree_node_id: Option<i64>,
        router: &LLMRouter,
        tx: mpsc::Sender<String>,
        attachments: &[AttachmentParam],
    ) -> Result<StreamAnswer, String> {
        // 1. 处理附件 → 文本上下文 + 图片 content parts
        let (attach_text, content_parts, _meta) = Self::process_attachments(attachments).await?;

        // 2. RAG 检索
        let params = RetrieveParams {
            question: question.to_string(),
            bind_tree_node_id,
            top_k: 5,
            max_tokens: 2000,
            okf_type_filter: None,
            min_similarity: 0.0,
            ..RetrieveParams::default()
        };
        let chunks = RAGRetriever::retrieve(&params).await?;
        let cited_ids: Vec<i64> = chunks.iter().map(|chunk| chunk.asset_id).collect();

        // 3. 刷新 Provider
        let _ = router.refresh_providers().await;

        // 4. 构建 Prompt
        let (system_prompt, mut user_msg) = Self::build_rag_prompt(question, &chunks);
        if !attach_text.is_empty() {
            user_msg = format!("{}\n\n{}", user_msg, attach_text);
        }

        // 5. 流式调用 LLM（有图片 → vision，否则 chat），失败降级
        let parts = if content_parts.is_empty() {
            None
        } else {
            Some(content_parts)
        };

        match Self::stream_llm_answer(router, &system_prompt, &user_msg, parts, &tx).await {
            Ok((answer, usage)) => Ok(StreamAnswer {
                answer,
                cited_ids,
                usage,
            }),
            Err(error) => {
                error!("流式 LLM 调用失败，降级到 RAG 拼接模式: {}", error);
                let mut answer = Self::build_rag_answer(question, &chunks);
                if !attach_text.is_empty() {
                    answer = format!("{}\n\n【附件内容】\n{}", answer, attach_text);
                }
                let _ = tx.send(answer.clone()).await;
                let usage = TokenUsageInfo {
                    input_tokens: question.len() as i32,
                    output_tokens: answer.len() as i32,
                    total_tokens: (question.len() + answer.len()) as i32,
                    cost: 0.0,
                };
                Ok(StreamAnswer {
                    answer,
                    cited_ids,
                    usage,
                })
            }
        }
    }

    /// 创建新会话并回答（流式 SSE 版，支持附件）
    pub async fn create_conversation_and_answer_with_attachments_stream(
        user_id: i64,
        question: &str,
        bind_tree_node_id: Option<i64>,
        router: &LLMRouter,
        tx: mpsc::Sender<String>,
        attachments: &[AttachmentParam],
    ) -> Result<ConversationResponse, String> {
        // 1. 创建会话
        let title = Self::generate_title(question);
        let conv = Self::insert_conversation(user_id, &title, bind_tree_node_id).await?;

        // 2. 保存用户消息（含附件元数据）
        let user_meta = if attachments.is_empty() {
            None
        } else {
            Some(serde_json::json!({ "attachments": attachments }).to_string())
        };
        Self::insert_message(conv.id, "user", question, None, user_meta.as_deref(), 0, 0).await?;

        // 3. 流式 RAG + 附件 + LLM（真流式）
        let StreamAnswer {
            answer,
            cited_ids,
            usage,
        } = Self::retrieve_and_answer_with_attachments_stream(
            question,
            bind_tree_node_id,
            router,
            tx,
            attachments,
        )
        .await?;

        // 4. 引用信息
        let cited_assets = Self::get_cited_asset_info(&cited_ids).await?;

        // 5. 保存 AI 消息
        let cited_str = cited_ids
            .iter()
            .map(|id| id.to_string())
            .collect::<Vec<_>>()
            .join(",");
        let input_tokens = if usage.input_tokens > 0 {
            usage.input_tokens
        } else {
            question.len() as i32
        };
        let output_tokens = if usage.output_tokens > 0 {
            usage.output_tokens
        } else {
            answer.len() as i32
        };
        Self::insert_message(
            conv.id,
            "assistant",
            &answer,
            if cited_ids.is_empty() {
                None
            } else {
                Some(&cited_str)
            },
            None,
            input_tokens,
            output_tokens,
        )
        .await?;

        Ok(ConversationResponse {
            conv_id: conv.id.to_string(),
            answer,
            cited_assets,
            usage,
        })
    }

    /// 继续已有会话（流式 SSE 版，支持附件）
    pub async fn continue_conversation_with_attachments_stream(
        conv_id: i64,
        user_id: i64,
        question: &str,
        router: &LLMRouter,
        tx: mpsc::Sender<String>,
        attachments: &[AttachmentParam],
    ) -> Result<ConversationResponse, String> {
        // 验证会话归属（不存在 / 不属于当前用户统一报 CONVERSATION_NOT_FOUND）
        let conv = Self::ensure_conversation_owned(conv_id, user_id).await?;

        // 保存用户消息（含附件元数据）
        let user_meta = if attachments.is_empty() {
            None
        } else {
            Some(serde_json::json!({ "attachments": attachments }).to_string())
        };
        Self::insert_message(conv_id, "user", question, None, user_meta.as_deref(), 0, 0).await?;

        // 流式 RAG + 附件 + LLM（真流式）
        let bind_tree_node_id = conv.bind_knowledge_tree_id;
        let StreamAnswer {
            answer,
            cited_ids,
            usage,
        } = Self::retrieve_and_answer_with_attachments_stream(
            question,
            bind_tree_node_id,
            router,
            tx,
            attachments,
        )
        .await?;

        let cited_assets = Self::get_cited_asset_info(&cited_ids).await?;

        let cited_str = cited_ids
            .iter()
            .map(|id| id.to_string())
            .collect::<Vec<_>>()
            .join(",");
        let input_tokens = if usage.input_tokens > 0 {
            usage.input_tokens
        } else {
            question.len() as i32
        };
        let output_tokens = if usage.output_tokens > 0 {
            usage.output_tokens
        } else {
            answer.len() as i32
        };
        Self::insert_message(
            conv_id,
            "assistant",
            &answer,
            if cited_ids.is_empty() {
                None
            } else {
                Some(&cited_str)
            },
            None,
            input_tokens,
            output_tokens,
        )
        .await?;

        Ok(ConversationResponse {
            conv_id: conv_id.to_string(),
            answer,
            cited_assets,
            usage,
        })
    }
}

#[cfg(test)]
mod ownership_tests {
    use super::*;

    /// 本人会话可访问
    #[test]
    fn owner_can_access_own_conversation() {
        assert!(is_owned_by(Some(7), 7));
    }

    /// 他人会话不可访问（即使会话确实存在）
    #[test]
    fn other_user_cannot_access_conversation() {
        assert!(!is_owned_by(Some(8), 7));
    }

    /// 会话不存在与「属于别人」同样不可访问，调用方无法区分二者
    #[test]
    fn missing_conversation_is_indistinguishable_from_foreign_one() {
        assert!(!is_owned_by(None, 7));
        // 两种情况的判定结果必须一致，越权探测才无法区分
        assert_eq!(is_owned_by(None, 7), is_owned_by(Some(8), 7));
    }

    /// 错误文案必须能被 HTTP 层按「未找到」映射为 404
    ///
    /// `crates/api/src/conversation_routes.rs::map_service_error` 依赖该约定，
    /// 改动文案会同时改变 HTTP 状态码，因此这里锁住契约。
    #[test]
    fn not_found_message_stays_http_mappable() {
        assert!(
            CONVERSATION_NOT_FOUND.contains("未找到"),
            "HTTP 层按「未找到」映射 404，文案必须保留该关键词：{}",
            CONVERSATION_NOT_FOUND
        );
        assert!(
            !CONVERSATION_NOT_FOUND.contains("无权"),
            "不要用「无权」误导成 403——会话存在性对调用方不应可见"
        );
    }
}

#[cfg(test)]
mod answer_guard_tests {
    use super::*;

    fn chunk(title: &str, text: &str) -> ChunkResult {
        ChunkResult {
            chunk_id: 1,
            chunk_text: text.to_string(),
            chunk_index: 0,
            title: title.to_string(),
            okf_type: "fact".to_string(),
            asset_id: 9,
            similarity: 0.8,
            token_count: 10,
        }
    }

    #[test]
    fn positive_number_parsing_falls_back_on_invalid_values() {
        assert_eq!(parse_positive_number(Some("1024")), Some(1024));
        assert_eq!(parse_positive_number(Some("  2048 ")), Some(2048));
        // 0 / 负数 / 非数字 / 缺失 都必须回落默认值，避免配置写错把上限配成 0
        assert_eq!(parse_positive_number(Some("0")), None);
        assert_eq!(parse_positive_number(Some("-5")), None);
        assert_eq!(parse_positive_number(Some("8k")), None);
        assert_eq!(parse_positive_number(Some("")), None);
        assert_eq!(parse_positive_number(None), None);
    }

    #[test]
    fn short_attach_text_is_kept_verbatim() {
        let text = ConversationService::truncate_attach_text("  合同正文  ", 100);
        assert_eq!(text, "合同正文");
    }

    #[test]
    fn long_attach_text_is_truncated_with_note() {
        let raw = "字".repeat(120);
        let text = ConversationService::truncate_attach_text(&raw, 100);
        assert!(text.starts_with(&"字".repeat(100)));
        assert!(text.contains("已截断"), "{text}");
        assert!(text.contains("120"), "应告知原始长度：{text}");
    }

    #[test]
    fn non_empty_answer_is_returned_untouched() {
        let answer = ConversationService::ensure_answer(
            "问题",
            "模型给的回答".to_string(),
            &[chunk("资产A", "知识库内容")],
            "【附件】附件正文",
        );
        assert_eq!(answer, "模型给的回答");
    }

    #[test]
    fn empty_answer_falls_back_to_rag_and_attachment() {
        // 空白气泡的真实来源：LLM 返回空串。必须变成可读内容。
        let answer = ConversationService::ensure_answer(
            "问题",
            "   ".to_string(),
            &[chunk("资产A", "知识库内容")],
            "【附件：a.pdf】\n附件正文",
        );

        assert!(answer.contains("模型未返回内容"), "{answer}");
        assert!(answer.contains("知识库内容"), "应带上检索结果：{answer}");
        assert!(answer.contains("附件正文"), "应带上附件正文：{answer}");
    }

    #[test]
    fn empty_answer_without_context_still_explains_the_failure() {
        let answer = ConversationService::ensure_answer("问题", String::new(), &[], "");
        assert!(!answer.trim().is_empty(), "回答永远不能为空");
        assert!(answer.contains("模型未返回内容"), "{answer}");
        assert!(answer.contains("未找到相关的知识内容"), "{answer}");
    }
}
