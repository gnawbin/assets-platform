//! 视频解析（mp4 / avi / mov / mkv / wmv / flv → 元数据 + 抽帧 + 音轨转写）
//!
//! 链路：ffprobe 元数据 → ffmpeg 定时抽帧（路径进 `ParseResult.images`，交上游 VLM）→
//! 音轨转 16 kHz WAV → SenseVoice 分窗转写 → `【视频信息】…` + `[mm:ss-mm:ss 语音] …`。
//!
//! 降级策略（与 `office.rs` 的「尽力解析」语义一致）：
//! - 单帧抽帧失败 → 记 warn 继续，抽到 0 帧且无音轨才报错；
//! - 音轨转写遇到**环境类**错误（ASR 未编入 / 模型未就绪 / ffmpeg 缺失）→ 只返回帧与元数据，
//!   并在文本与 metadata 里注明原因；其余错误上抛（队列可重试）。
//!
//! 画面帧 OCR 尚未实现（`ocr.rs` 是 stub），「画面通道」文本留待 Phase 2 接入。

use std::path::Path;
use std::time::Instant;

use serde_json::{Value, json};
use tracing::warn;

use crate::media::{self, FAILED_ERROR_PREFIX};
use crate::media_plan::{self, AsrSegment, VideoTextInput};
use crate::{asr, options::ParseOptions, text, types::ParseResult};

/// 解析视频文件
pub(crate) fn parse(path: &Path, options: &ParseOptions) -> Result<ParseResult, String> {
    let started = Instant::now();
    media::check_media_size(path)?;

    let _gate = media::media_gate();
    let info = media::probe(path)?;
    if !info.has_video {
        return Err(format!("{FAILED_ERROR_PREFIX}：文件不含视频流"));
    }

    let work_dir = media::work_dir(options)?;

    // ① 抽帧（路径留在调用方 work_dir，parse 返回后上层还要读成 data URL）
    let times = media_plan::frame_timestamps(
        info.duration_sec,
        options.frame_interval,
        options.max_frames,
    );
    let mut frames: Vec<(f64, String)> = Vec::new();
    let mut frame_errors = 0usize;
    for time_sec in &times {
        let file = work_dir.join(media_plan::frame_file_name(*time_sec));
        match media::extract_frame(path, *time_sec, &file) {
            Ok(()) => frames.push((*time_sec, file.to_string_lossy().into_owned())),
            Err(e) => {
                frame_errors += 1;
                warn!(
                    file = %text::basename(path),
                    t = *time_sec,
                    error = %e,
                    "视频抽帧失败"
                );
            }
        }
    }
    if frames.is_empty() && !info.has_audio {
        return Err(format!(
            "{FAILED_ERROR_PREFIX}：抽帧全部失败（成功 0 / {}），且文件不含音轨",
            times.len()
        ));
    }

    // ② 音轨转写（环境类错误降级，其余错误上抛让队列重试）
    let mut segments: Vec<AsrSegment> = Vec::new();
    let mut language: Option<String> = None;
    let mut asr_note: Option<String> = None;
    let mut asr_error: Option<String> = None;
    let mut asr_skipped = false;
    if info.has_audio {
        let max_secs = media::max_media_secs();
        if info.duration_sec > max_secs {
            asr_skipped = true;
            asr_note = Some(format!(
                "视频时长超过 ASR 上限 {:.0}s，已跳过语音转写",
                max_secs
            ));
        } else {
            let wav = work_dir.join("audio_16k.wav");
            let asr_result = media::decode_to_wav(path, &wav, info.duration_sec)
                .and_then(|()| asr::transcribe_wav(&wav, options));
            let _ = std::fs::remove_file(&wav);
            match asr_result {
                Ok((segs, lang)) => {
                    segments = segs;
                    language = lang;
                    if segments.is_empty() {
                        asr_note = Some("未识别到有效语音".to_string());
                    }
                }
                Err(e) if media::is_env_error(&e) => {
                    asr_skipped = true;
                    asr_note = Some(format!("语音转写不可用：{}", e));
                    asr_error = Some(e);
                }
                Err(e) => return Err(e),
            }
        }
    }

    // ③ 文本与 metadata
    let raw_text = media_plan::video_text(&VideoTextInput {
        duration_sec: info.duration_sec,
        width: info.width,
        height: info.height,
        has_audio: info.has_audio,
        segments: &segments,
        note: asr_note.as_deref(),
    });

    let source_type = match (frames.is_empty(), segments.is_empty()) {
        (false, false) => "asr+frames",
        (false, true) => "frames",
        (true, _) => "asr",
    };
    let frames_json: Vec<Value> = frames
        .iter()
        .map(|(time_sec, path)| {
            json!({
                "time_sec": media_plan::round3(*time_sec),
                "path": path,
            })
        })
        .collect();

    let mut metadata = json!({
        "sub_type": text::ext_of(path),
        "duration_sec": media_plan::round3(info.duration_sec),
        "width": info.width,
        "height": info.height,
        "fps": info.fps.map(media_plan::round3),
        "video_codec": info.video_codec,
        "audio_codec": info.audio_codec,
        "has_audio": info.has_audio,
        "frames_extracted": frames.len(),
        "frames": frames_json,
        "language": language,
        "asr_engine": asr::engine_name(),
        "asr_skipped": asr_skipped,
        "asr_empty": segments.is_empty(),
        "segments": media_plan::segments_json(&segments),
        "source_type": source_type,
        "work_dir": work_dir.to_string_lossy(),
        "parse_duration_ms": text::elapsed_ms(started),
    });
    if let Some(error) = asr_error {
        metadata["asr_error"] = json!(error);
    }
    if frame_errors > 0 {
        metadata["frame_errors"] = json!(frame_errors);
    }

    let images: Vec<String> = frames.into_iter().map(|(_, path)| path).collect();
    Ok(ParseResult::new(text::basename(path), "video", raw_text)
        .with_images(images)
        .with_metadata(metadata))
}
