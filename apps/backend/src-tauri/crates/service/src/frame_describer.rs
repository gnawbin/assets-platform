//! 视频关键帧 → VLM 语义描述
//!
//! 背景：`crates/parser` 解析视频只产出帧路径（`ParseResult.images`）与语音文本，
//! 画面语义由上游补齐（对应历史 Python 侧车 `video_parser.py` 的 `describe_image`）。
//!
//! 约定：
//! - 复用 [`LLMRouter`] 的 `vision` 模型（按数据库权重故障转移），不新增厂商客户端；
//! - 调用方必须已在 `database::with_schema` 内（`refresh_providers` 读租户 schema）；
//! - **尽力而为**：未配置视觉模型 / 单帧失败只影响该帧或整段降级，不阻断解析任务；
//! - 原始帧超过 [`MAX_FRAME_BYTES`] 直接跳过，避免 base64 撑爆 provider 请求体。

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64_STANDARD;
use database::models::{ChatMessage, ContentPart, ImageUrl, LLMChatRequest};
use tracing::warn;

use crate::llm_gateway_service::LLMRouter;

/// 单帧图片大小上限（原始字节；抽帧为 JPEG q3、宽 ≤1280，通常 100~300KB）
pub const MAX_FRAME_BYTES: u64 = 4 * 1024 * 1024;
/// 单次最多描述的帧数缺省值（防 token / 费用爆炸）
pub const DEFAULT_MAX_FRAMES: usize = 8;
/// 单帧描述的输出 token 上限
const MAX_TOKENS: i32 = 512;
/// 系统提示词：客观描述画面，便于检索
const SYSTEM_PROMPT: &str = "你是视频画面解读者：用中文客观描述画面里的主体、场景与可读文字，\
用于知识库检索；不要寒暄、不要猜测画外信息，控制在 120 字以内。";

/// 单帧描述结果
#[derive(Debug, Clone, PartialEq)]
pub struct FrameDescription {
    /// 时间轴标签（如 `00:30`；缺时间戳时为「画面」）
    pub label: String,
    /// 帧文件路径
    pub path: String,
    /// 描述文本（已 trim）
    pub text: String,
}

/// 描述关键帧列表（入参 `(label, path)`，按顺序最多 `max_frames` 帧）
///
/// - 不存在的帧文件自动跳过；
/// - 返回 `Ok(vec![])` 表示没有可描述的帧；
/// - 未配置视觉模型 / 熔断器开启时返回 `Err`（后续帧必然同样失败，交给调用方整体降级）；
/// - 单帧其他失败只记 WARN 并跳过该帧。
pub async fn describe_frames(
    frames: &[(String, String)],
    max_frames: usize,
) -> Result<Vec<FrameDescription>, String> {
    let limit = max_frames.max(1);
    let selected: Vec<&(String, String)> = frames
        .iter()
        .filter(|(_, path)| std::path::Path::new(path).is_file())
        .take(limit)
        .collect();
    if selected.is_empty() {
        return Ok(Vec::new());
    }

    let router = LLMRouter::new();
    router.refresh_providers().await?;

    let mut descriptions = Vec::with_capacity(selected.len());
    for (label, path) in selected {
        match describe_one(&router, label, path).await {
            Ok(text) => {
                let text = text.trim().to_string();
                if !text.is_empty() {
                    descriptions.push(FrameDescription {
                        label: label.clone(),
                        path: path.clone(),
                        text,
                    });
                }
            }
            // 环境类错误：后续帧必然同样失败，直接上抛
            Err(e) if is_fatal_vision_error(&e) => return Err(e),
            Err(e) => warn!(frame = %path, error = %e, "关键帧描述失败（跳过该帧）"),
        }
    }
    Ok(descriptions)
}

/// 未配置视觉模型 / 熔断属于「整体不可用」，不必逐帧重试
fn is_fatal_vision_error(message: &str) -> bool {
    message.contains("未配置视觉模型") || message.contains("熔断")
}

/// 单帧描述：读图 → data URL → vision 模型 → 文本
async fn describe_one(router: &LLMRouter, label: &str, path: &str) -> Result<String, String> {
    let size = std::fs::metadata(path)
        .map(|m| m.len())
        .map_err(|e| format!("读取帧信息失败（{path}）: {e}"))?;
    if size == 0 {
        return Err(format!("帧文件为空：{path}"));
    }
    if size > MAX_FRAME_BYTES {
        return Err(format!(
            "帧文件超过 {} MiB 上限：{path}（{size} 字节）",
            MAX_FRAME_BYTES / 1024 / 1024
        ));
    }
    let bytes = std::fs::read(path).map_err(|e| format!("读取帧失败（{path}）: {e}"))?;
    let data_url = format!("data:image/jpeg;base64,{}", B64_STANDARD.encode(bytes));

    let prompt = format!("视频时间点 {label} 的画面，请按系统要求描述。");
    let request = LLMChatRequest {
        messages: vec![
            ChatMessage {
                role: "system".to_string(),
                content: SYSTEM_PROMPT.to_string(),
                content_parts: None,
            },
            ChatMessage {
                role: "user".to_string(),
                content: prompt.clone(),
                content_parts: Some(vec![
                    ContentPart::Text {
                        r#type: "text".to_string(),
                        text: prompt,
                    },
                    ContentPart::Image {
                        r#type: "image_url".to_string(),
                        image_url: ImageUrl { url: data_url },
                    },
                ]),
            },
        ],
        model: None,
        temperature: Some(0.2),
        max_tokens: Some(MAX_TOKENS),
        stream: Some(false),
        user_id: None,
        conv_id: None,
    };

    let response = router.chat_with_vision(request, None).await?;
    Ok(response.content)
}

/// 把描述追加到 `raw_text` 末尾（`【画面描述】` + `[mm:ss] 文本` 逐行）
///
/// 追加后 `raw_text` 会同时被「分块入库」与「空正文回填」消费，画面语义因此进入向量库。
pub fn append_descriptions(raw_text: &mut String, descriptions: &[FrameDescription]) {
    if descriptions.is_empty() {
        return;
    }
    if !raw_text.trim().is_empty() {
        raw_text.push_str("\n\n");
    }
    raw_text.push_str("【画面描述】");
    for item in descriptions {
        raw_text.push_str(&format!("\n[{}] {}", item.label, item.text));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(label: &str, path: &str, text: &str) -> FrameDescription {
        FrameDescription {
            label: label.to_string(),
            path: path.to_string(),
            text: text.to_string(),
        }
    }

    #[test]
    fn append_descriptions_adds_block_after_existing_text() {
        let mut raw =
            "【视频信息】时长 00:10｜1280x720｜有音轨\n[00:00-00:10 语音] 大家好".to_string();
        append_descriptions(
            &mut raw,
            &[
                frame("00:00", "a.jpg", "画面是控制系统的组成框图"),
                frame("00:05", "b.jpg", "画面是示教器界面"),
            ],
        );
        assert_eq!(
            raw,
            "【视频信息】时长 00:10｜1280x720｜有音轨\n[00:00-00:10 语音] 大家好\n\n\
             【画面描述】\n[00:00] 画面是控制系统的组成框图\n[00:05] 画面是示教器界面"
        );
    }

    #[test]
    fn append_descriptions_handles_empty_input() {
        let mut raw = "已有文本".to_string();
        append_descriptions(&mut raw, &[]);
        assert_eq!(raw, "已有文本", "❌ 空描述不应改动原文");

        let mut empty = String::new();
        append_descriptions(&mut empty, &[frame("画面", "a.jpg", "只有画面")]);
        assert_eq!(empty, "【画面描述】\n[画面] 只有画面");
    }

    #[test]
    fn fatal_vision_errors_are_recognised() {
        assert!(is_fatal_vision_error(
            "未配置视觉模型，无法处理图片/视频。请在 LLM 厂商配置中添加 vision 类型模型"
        ));
        assert!(is_fatal_vision_error("LLM 服务暂时不可用（熔断器开启）"));
        assert!(!is_fatal_vision_error("视觉模型调用失败：timeout: 请求超时"));
        assert!(!is_fatal_vision_error("视觉模型调用失败：auth: 鉴权失败"));
    }

    #[tokio::test]
    async fn describe_frames_returns_empty_without_readable_files() {
        let frames = vec![(
            "00:00".to_string(),
            "C:/definitely/not/here.jpg".to_string(),
        )];
        let result = describe_frames(&frames, DEFAULT_MAX_FRAMES)
            .await
            .expect("❌ 没有可读帧时不应访问模型或报错");
        assert!(result.is_empty());
    }
}
