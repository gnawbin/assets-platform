//! 音频解析（mp3 / wav / ogg / flac / m4a / aac → 语音转写文本）
//!
//! 链路：ffprobe 元数据 → ffmpeg 转 16 kHz 单声道 WAV → SenseVoice 分窗转写 →
//! `【音频文稿】…` 文本 + metadata。整条链路受进程级闸门串行保护（[`crate::media::media_gate`]）。
//!
//! 失败语义：音频没有「画面」这类备用信息通道，任何失败都直接返回 `Err`；
//! 其文案前缀（`解析环境不可用` / `暂不支持` / `解析超时` / `媒体解析失败`）
//! 供 `crates/task-queue` 的 `TaskError::from_parse_error` 区分是否重试。

use std::path::Path;
use std::time::Instant;

use serde_json::json;

use crate::media::{self, FAILED_ERROR_PREFIX, TARGET_SAMPLE_RATE};
use crate::media_plan;
use crate::{asr, options::ParseOptions, text, types::ParseResult};

/// 解析音频文件
pub(crate) fn parse(path: &Path, options: &ParseOptions) -> Result<ParseResult, String> {
    let started = Instant::now();
    media::check_media_size(path)?;

    let _gate = media::media_gate();
    let info = media::probe(path)?;
    if !info.has_audio {
        return Err(format!("{FAILED_ERROR_PREFIX}：文件不含可转写的音轨"));
    }
    let max_secs = media::max_media_secs();
    if info.duration_sec > max_secs {
        return Err(format!(
            "暂不支持：音频时长 {:.0}s 超过上限 {:.0}s（可通过 PARSER_MEDIA_MAX_SECS 调整）",
            info.duration_sec, max_secs
        ));
    }

    let work_dir = media::work_dir(options)?;
    let wav = work_dir.join("audio_16k.wav");
    let asr_result = media::decode_to_wav(path, &wav, info.duration_sec)
        .and_then(|()| asr::transcribe_wav(&wav, options));
    // 中间 WAV 只在本次转写内使用（16k mono 约 32 KB/s，长音频不清理会占盘）
    let _ = std::fs::remove_file(&wav);
    let (segments, language) = asr_result?;

    let note = if segments.is_empty() {
        Some("未识别到有效语音")
    } else {
        None
    };
    let raw_text = media_plan::audio_text(info.duration_sec, language.as_deref(), &segments, note);

    let metadata = json!({
        "sub_type": text::ext_of(path),
        "duration_sec": media_plan::round3(info.duration_sec),
        "sample_rate": TARGET_SAMPLE_RATE,
        "language": language,
        "asr_engine": asr::engine_name(),
        "asr_empty": segments.is_empty(),
        "segments": media_plan::segments_json(&segments),
        "source_type": "asr",
        "parse_duration_ms": text::elapsed_ms(started),
    });

    Ok(ParseResult::new(text::basename(path), "audio", raw_text).with_metadata(metadata))
}
