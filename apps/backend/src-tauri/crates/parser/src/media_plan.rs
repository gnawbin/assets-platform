//! 音视频解析的纯逻辑（抽帧时间轴 / ASR 分窗 / 文本拼装）
//!
//! 不依赖 ffmpeg、模型或环境变量，**默认特性下也编入并单测**，保证
//! `cargo test -p parser` 就能覆盖音视频的核心决策；真正的进程调用集中在
//! `crate::media`（`feature = "media"`），语音识别在 `crate::asr`。
//!
//! 输出格式对齐历史 Python 侧车 `video_parser.py` / `audio_parser.py`：
//! `[00:00-00:30 语音] ……`（时间戳 `mm:ss`，≥1 小时 `hh:mm:ss`）。

use crate::options::{DEFAULT_ASR_WINDOW_SEC, DEFAULT_FRAME_INTERVAL};
use crate::text;

/// 视频超过该时长（秒）只抽首尾两段（历史 `video_parser.py` 的策略）
pub const LONG_VIDEO_THRESHOLD_SEC: f64 = 1800.0;
/// 长视频首尾各取多少秒
pub const EDGE_WINDOW_SEC: f64 = 300.0;

/// 单条转写分段（时间戳取分窗边界，见 [`split_windows`]）
#[derive(Debug, Clone, PartialEq)]
pub struct AsrSegment {
    /// 分段起始秒
    pub start_sec: f64,
    /// 分段结束秒
    pub end_sec: f64,
    /// 识别出的文本（已 `trim`，非空）
    pub text: String,
}

/// 保留 3 位小数（写进 metadata 的时间，避免浮点尾数噪声）
pub fn round3(value: f64) -> f64 {
    if !value.is_finite() {
        return 0.0;
    }
    (value * 1000.0).round() / 1000.0
}

/// 分段 → `metadata.segments` JSON 数组
pub fn segments_json(segments: &[AsrSegment]) -> Vec<serde_json::Value> {
    segments
        .iter()
        .map(|seg| {
            serde_json::json!({
                "start_sec": round3(seg.start_sec),
                "end_sec": round3(seg.end_sec),
                "text": seg.text,
            })
        })
        .collect()
}

/// 计算抽帧时间点（秒；升序、不重复、数量 ≤ `max_frames`）
///
/// 规则（与历史实现一致 + Rust 侧保护）：
/// 1. `duration <= 0` / `max_frames == 0` → 空；
/// 2. `interval` 非法（≤0 / NaN）回落 [`DEFAULT_FRAME_INTERVAL`]；
/// 3. 时长 ≤ [`LONG_VIDEO_THRESHOLD_SEC`]（30 分钟）：按间隔从 0 开始覆盖全片；
/// 4. 时长 > 30 分钟：只取首 [`EDGE_WINDOW_SEC`] 与末 [`EDGE_WINDOW_SEC`] 两段；
/// 5. 全程受 `max_frames` 上限裁剪（先到先得，首段优先）。
pub fn frame_timestamps(duration_sec: f64, interval_sec: f64, max_frames: usize) -> Vec<f64> {
    if !duration_sec.is_finite() || duration_sec <= 0.0 || max_frames == 0 {
        return Vec::new();
    }
    let interval = if interval_sec.is_finite() && interval_sec > 0.0 {
        interval_sec
    } else {
        DEFAULT_FRAME_INTERVAL
    };

    let mut times: Vec<f64> = Vec::new();
    let mut push_range = |from: f64, to: f64| {
        let mut t = from.max(0.0);
        while t < to && times.len() < max_frames {
            // 首尾两段拼接时防止间隔过小导致重复点
            let duplicate = times
                .last()
                .is_some_and(|last| (t - *last).abs() < interval * 0.5);
            if !duplicate && !times.iter().any(|last| (t - *last).abs() < 1e-6) {
                times.push(round3(t));
            }
            t += interval;
        }
    };

    if duration_sec > LONG_VIDEO_THRESHOLD_SEC {
        push_range(0.0, EDGE_WINDOW_SEC);
        push_range(duration_sec - EDGE_WINDOW_SEC, duration_sec);
    } else {
        push_range(0.0, duration_sec);
    }
    times
}

/// 把采样点切成 ASR 转写窗口（半开区间 `[start, end)`，单位：采样点）
///
/// - `total_samples == 0` / `sample_rate == 0` → 空；
/// - `window_sec` 非法回落 [`DEFAULT_ASR_WINDOW_SEC`]；
/// - 末窗不足一个窗口也保留（不丢尾音）。
pub fn split_windows(total_samples: usize, sample_rate: u32, window_sec: f64) -> Vec<(usize, usize)> {
    if total_samples == 0 || sample_rate == 0 {
        return Vec::new();
    }
    let window_sec = if window_sec.is_finite() && window_sec > 0.0 {
        window_sec
    } else {
        DEFAULT_ASR_WINDOW_SEC
    };
    let window = ((window_sec * sample_rate as f64).round() as usize).max(1);

    let mut windows = Vec::new();
    let mut start = 0usize;
    while start < total_samples {
        let end = (start + window).min(total_samples);
        windows.push((start, end));
        start = end;
    }
    windows
}

/// 帧文件名：`frame_{毫秒:08}.jpg`（毫秒定宽，任何抽帧间隔都不会重名）
pub fn frame_file_name(time_sec: f64) -> String {
    let millis = if time_sec.is_finite() && time_sec > 0.0 {
        (time_sec * 1000.0).round() as u64
    } else {
        0
    };
    format!("frame_{:08}.jpg", millis)
}

/// 音频 `raw_text`：首行摘要 + 每窗一行 `[mm:ss-mm:ss] 文本` + 可选说明
pub fn audio_text(
    duration_sec: f64,
    language: Option<&str>,
    segments: &[AsrSegment],
    note: Option<&str>,
) -> String {
    let mut header = format!("【音频文稿】时长 {}", text::fmt_timestamp(duration_sec));
    if let Some(lang) = language.filter(|l| !l.trim().is_empty()) {
        header.push_str(&format!("｜语言 {}", lang.trim()));
    }
    let spoken = segments.iter().filter(|s| !s.text.trim().is_empty()).count();
    if spoken > 0 {
        header.push_str(&format!("｜分段 {}", spoken));
    }

    let mut lines = vec![header];
    for seg in segments {
        let body = seg.text.trim();
        if body.is_empty() {
            continue;
        }
        lines.push(format!(
            "[{}-{}] {}",
            text::fmt_timestamp(seg.start_sec),
            text::fmt_timestamp(seg.end_sec),
            body
        ));
    }
    if let Some(note) = note.filter(|n| !n.trim().is_empty()) {
        lines.push(format!("（{}）", note.trim()));
    }
    lines.join("\n")
}

/// 视频文本拼装入参
pub struct VideoTextInput<'a> {
    /// 视频时长（秒）
    pub duration_sec: f64,
    /// 视频宽（未知为 `None`）
    pub width: Option<u32>,
    /// 视频高（未知为 `None`）
    pub height: Option<u32>,
    /// 是否含音轨
    pub has_audio: bool,
    /// 语音转写分段
    pub segments: &'a [AsrSegment],
    /// 降级 / 空结果说明（如「未识别到有效语音」「语音转写不可用：…」）
    pub note: Option<&'a str>,
}

/// 视频 `raw_text`：首行信息 + 每窗一行 `[mm:ss-mm:ss 语音] 文本` + 可选说明
pub fn video_text(input: &VideoTextInput<'_>) -> String {
    let mut header = format!("【视频信息】时长 {}", text::fmt_timestamp(input.duration_sec));
    if let (Some(width), Some(height)) = (input.width, input.height) {
        header.push_str(&format!("｜{}x{}", width, height));
    }
    header.push_str(if input.has_audio {
        "｜有音轨"
    } else {
        "｜无音轨"
    });

    let mut lines = vec![header];
    for seg in input.segments {
        let body = seg.text.trim();
        if body.is_empty() {
            continue;
        }
        lines.push(format!(
            "[{}-{} 语音] {}",
            text::fmt_timestamp(seg.start_sec),
            text::fmt_timestamp(seg.end_sec),
            body
        ));
    }
    if let Some(note) = input.note.filter(|n| !n.trim().is_empty()) {
        lines.push(format!("（{}）", note.trim()));
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seg(start: f64, end: f64, text: &str) -> AsrSegment {
        AsrSegment {
            start_sec: start,
            end_sec: end,
            text: text.to_string(),
        }
    }

    #[test]
    fn frame_timestamps_covers_short_video_at_interval() {
        assert_eq!(
            frame_timestamps(95.0, 30.0, 300),
            vec![0.0, 30.0, 60.0, 90.0]
        );
        assert_eq!(frame_timestamps(10.0, 30.0, 300), vec![0.0]);
    }

    #[test]
    fn frame_timestamps_rejects_empty_input() {
        assert!(frame_timestamps(0.0, 30.0, 300).is_empty());
        assert!(frame_timestamps(-1.0, 30.0, 300).is_empty());
        assert!(frame_timestamps(f64::NAN, 30.0, 300).is_empty());
        assert!(
            frame_timestamps(100.0, 30.0, 0).is_empty(),
            "❌ max_frames=0 时不应抽帧"
        );
    }

    #[test]
    fn frame_timestamps_falls_back_on_invalid_interval() {
        assert_eq!(
            frame_timestamps(65.0, 0.0, 300),
            vec![0.0, 30.0, 60.0],
            "❌ 非法间隔应回落默认 30s"
        );
        assert_eq!(frame_timestamps(65.0, f64::NAN, 300), vec![0.0, 30.0, 60.0]);
    }

    #[test]
    fn frame_timestamps_limits_long_video_to_head_and_tail() {
        // 1800s 恰好不触发首尾策略
        let exact = frame_timestamps(1800.0, 30.0, 300);
        assert_eq!(exact.len(), 60);
        assert_eq!(exact.first(), Some(&0.0));
        assert_eq!(exact.last(), Some(&1770.0));

        // 1900s：首 0..270（10 个）+ 尾 1600..1870（10 个）
        let long = frame_timestamps(1900.0, 30.0, 300);
        assert_eq!(long.len(), 20, "实际：{:?}", long);
        assert_eq!(
            &long[..10],
            &[0.0, 30.0, 60.0, 90.0, 120.0, 150.0, 180.0, 210.0, 240.0, 270.0]
        );
        assert_eq!(long[10], 1600.0);
        assert_eq!(*long.last().unwrap(), 1870.0);
    }

    #[test]
    fn frame_timestamps_respects_max_frames() {
        let capped = frame_timestamps(300.0, 30.0, 3);
        assert_eq!(capped, vec![0.0, 30.0, 60.0]);
    }

    #[test]
    fn split_windows_keeps_tail_and_handles_edge_cases() {
        assert!(split_windows(0, 16_000, 30.0).is_empty());
        assert!(split_windows(16_000, 0, 30.0).is_empty());

        // 95s @ 1kHz，窗 30s → 30/30/30/5
        let windows = split_windows(95_000, 1_000, 30.0);
        assert_eq!(
            windows,
            vec![
                (0, 30_000),
                (30_000, 60_000),
                (60_000, 90_000),
                (90_000, 95_000)
            ],
            "❌ 末窗不足应保留"
        );

        // 非法窗长回落 30s
        assert_eq!(split_windows(40_000, 1_000, 0.0).len(), 2);
    }

    #[test]
    fn frame_file_name_is_unique_per_millisecond() {
        assert_eq!(frame_file_name(0.0), "frame_00000000.jpg");
        assert_eq!(frame_file_name(30.0), "frame_00030000.jpg");
        assert_eq!(frame_file_name(30.5), "frame_00030500.jpg");
        assert_eq!(frame_file_name(-3.0), "frame_00000000.jpg");
    }

    #[test]
    fn audio_text_renders_header_and_segments() {
        let segments = vec![seg(0.0, 30.0, "第一段"), seg(30.0, 59.2, " 第二段 ")];
        let text = audio_text(192.4, Some("zh"), &segments, None);
        assert_eq!(
            text,
            "【音频文稿】时长 03:12｜语言 zh｜分段 2\n[00:00-00:30] 第一段\n[00:30-00:59] 第二段"
        );
    }

    #[test]
    fn audio_text_marks_empty_result_and_skips_blank_segments() {
        let text = audio_text(5.0, None, &[], Some("未识别到有效语音"));
        assert_eq!(text, "【音频文稿】时长 00:05\n（未识别到有效语音）");

        let blank = vec![seg(0.0, 30.0, "   ")];
        let text = audio_text(30.0, Some("zh"), &blank, Some("无有效内容"));
        assert!(
            !text.contains("｜分段"),
            "❌ 空文本分段不应计入分段数：{}",
            text
        );
        assert!(text.contains("（无有效内容）"));
    }

    #[test]
    fn video_text_renders_header_segments_and_degrade_note() {
        let segments = vec![seg(0.0, 30.0, "大家好")];
        let text = video_text(&VideoTextInput {
            duration_sec: 750.0,
            width: Some(1920),
            height: Some(1080),
            has_audio: true,
            segments: &segments,
            note: None,
        });
        assert_eq!(
            text,
            "【视频信息】时长 12:30｜1920x1080｜有音轨\n[00:00-00:30 语音] 大家好"
        );

        let degraded = video_text(&VideoTextInput {
            duration_sec: 10.0,
            width: None,
            height: None,
            has_audio: false,
            segments: &[],
            note: Some("语音转写不可用：未找到 ffmpeg"),
        });
        assert_eq!(
            degraded,
            "【视频信息】时长 00:10｜无音轨\n（语音转写不可用：未找到 ffmpeg）"
        );
    }

    #[test]
    fn round3_trims_float_noise() {
        assert_eq!(round3(1.23456), 1.235);
        assert_eq!(round3(f64::NAN), 0.0);
    }

    #[test]
    fn segments_json_matches_metadata_shape() {
        let segments = vec![seg(0.0, 30.0, "第一段"), seg(30.0, 59.2, "第二段")];
        let value = serde_json::json!(segments_json(&segments));
        assert_eq!(value[0]["start_sec"], 0.0);
        assert_eq!(value[0]["end_sec"], 30.0);
        assert_eq!(value[0]["text"], "第一段");
        assert_eq!(value[1]["end_sec"], 59.2);
    }
}
