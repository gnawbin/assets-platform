//! 媒体基础设施（音频 / 视频解析共用的 ffmpeg 封装）
//!
//! 所有外部进程调用集中在这里，约定：
//! - **不自动下载**、不依赖网络：找不到二进制就是「解析环境不可用」；
//! - 进程级串行闸门 [`media_gate`]：重任务一次只跑一个，避免内存峰值叠加；
//! - 每个子进程都有超时，超时杀进程并返回「解析超时」（上层归类为可重试）；
//! - 错误文案带固定前缀，供 `audio.rs` / `video.rs` 与 `task-queue` 按关键字分类：
//!   [`ENV_ERROR_PREFIX`] / [`UNSUPPORTED_ERROR_PREFIX`] / [`TIMEOUT_ERROR_PREFIX`] / [`FAILED_ERROR_PREFIX`]。

use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tracing::{debug, warn};

use crate::options::ParseOptions;

/// ASR 目标采样率（16 kHz / 单声道 / 16 bit，与 SenseVoice 输入一致）
pub(crate) const TARGET_SAMPLE_RATE: u32 = 16_000;
/// ffprobe 超时
const PROBE_TIMEOUT: Duration = Duration::from_secs(10);
/// 单帧抽帧超时
const FRAME_TIMEOUT: Duration = Duration::from_secs(30);
/// 整段转码超时下限 / 上限（按素材时长的 2 倍动态取值）
const MIN_TRANSCODE_TIMEOUT_SEC: f64 = 120.0;
const MAX_TRANSCODE_TIMEOUT_SEC: f64 = 1800.0;
/// 失败时回传的 stderr 尾部字符数
const STDERR_TAIL_CHARS: usize = 500;
/// 抽帧输出宽度上限（超过则等比缩小，控制 VLM data URL 体积）
const MAX_FRAME_WIDTH: u32 = 1280;
/// 抽帧 JPEG 质量（ffmpeg `-q:v`，越小越好）
const FRAME_JPEG_QUALITY: &str = "3";

/// 环境变量：ffmpeg / ffprobe 可执行文件路径（兼容不带 `PARSER_` 前缀的旧名）
const ENV_FFMPEG_PATH: &str = "PARSER_FFMPEG_PATH";
const LEGACY_FFMPEG_PATH: &str = "FFMPEG_PATH";
const ENV_FFPROBE_PATH: &str = "PARSER_FFPROBE_PATH";
const LEGACY_FFPROBE_PATH: &str = "FFPROBE_PATH";
/// 单文件大小上限（字节），默认 2 GiB
const ENV_MEDIA_MAX_BYTES: &str = "PARSER_MEDIA_MAX_BYTES";
const DEFAULT_MEDIA_MAX_BYTES: u64 = 2 * 1024 * 1024 * 1024;
/// 音视频时长上限（秒），默认 4 小时
const ENV_MEDIA_MAX_SECS: &str = "PARSER_MEDIA_MAX_SECS";
const DEFAULT_MEDIA_MAX_SECS: f64 = 4.0 * 3600.0;

/// 错误前缀：环境不可用（ffmpeg / 模型缺失，不重试）
pub(crate) const ENV_ERROR_PREFIX: &str = "解析环境不可用";
/// 错误前缀：文件层面确定性错误（不重试）
pub(crate) const UNSUPPORTED_ERROR_PREFIX: &str = "暂不支持该媒体文件";
/// 错误前缀：超时（可重试）
pub(crate) const TIMEOUT_ERROR_PREFIX: &str = "解析超时";
/// 错误前缀：其他失败（可重试）
pub(crate) const FAILED_ERROR_PREFIX: &str = "媒体解析失败";

/// 是否为环境不可用类错误（调用方据此决定降级而不是报错）
pub(crate) fn is_env_error(message: &str) -> bool {
    message.starts_with(ENV_ERROR_PREFIX)
}

/// ffprobe 提取出的媒体信息
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct MediaInfo {
    /// 时长（秒）；元数据缺失时为 0
    pub duration_sec: f64,
    /// 视频宽
    pub width: Option<u32>,
    /// 视频高
    pub height: Option<u32>,
    /// 视频帧率
    pub fps: Option<f64>,
    /// 是否含音轨
    pub has_audio: bool,
    /// 是否含视频流（排除封面图这类 `attached_pic`）
    pub has_video: bool,
    /// 视频编码名
    pub video_codec: Option<String>,
    /// 音频编码名
    pub audio_codec: Option<String>,
}

/// 进程级重任务闸门（ffmpeg / ASR 串行执行，对齐 apalis 文档 §10.3）
pub(crate) fn media_gate() -> MutexGuard<'static, ()> {
    static GATE: OnceLock<Mutex<()>> = OnceLock::new();
    GATE.get_or_init(|| Mutex::new(()))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// 定位 ffmpeg：`PARSER_FFMPEG_PATH` → `FFMPEG_PATH` → PATH → sidecar 同目录
pub(crate) fn ffmpeg_bin() -> Result<PathBuf, String> {
    resolve_bin(ENV_FFMPEG_PATH, LEGACY_FFMPEG_PATH, "ffmpeg", || {
        PathBuf::from(ffmpeg_sidecar::paths::ffmpeg_path())
    })
}

/// 定位 ffprobe（规则同 [`ffmpeg_bin`]）
pub(crate) fn ffprobe_bin() -> Result<PathBuf, String> {
    resolve_bin(ENV_FFPROBE_PATH, LEGACY_FFPROBE_PATH, "ffprobe", || {
        PathBuf::from(ffmpeg_sidecar::ffprobe::ffprobe_path())
    })
}

/// 二进制定位：显式环境变量 → PATH 探活 → sidecar 目录 → 报错
fn resolve_bin(
    primary_env: &str,
    legacy_env: &str,
    name: &str,
    sidecar: impl FnOnce() -> PathBuf,
) -> Result<PathBuf, String> {
    for key in [primary_env, legacy_env] {
        if let Some(value) = std::env::var_os(key) {
            if !value.to_string_lossy().trim().is_empty() {
                return Ok(PathBuf::from(value));
            }
        }
    }
    if probe_in_path(name) {
        return Ok(PathBuf::from(name));
    }
    let sidecar = sidecar();
    if sidecar.is_file() {
        return Ok(sidecar);
    }
    Err(format!(
        "{ENV_ERROR_PREFIX}：未找到 {name}（请安装并加入 PATH，或通过 {primary_env} 指定；ffmpeg 需使用 LGPL 构建）"
    ))
}

/// 用 `-version` 探活 PATH 中的可执行文件
fn probe_in_path(name: &str) -> bool {
    Command::new(name)
        .arg("-version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

/// 单文件大小上限检查（`PARSER_MEDIA_MAX_BYTES`，默认 2 GiB）
pub(crate) fn check_media_size(path: &Path) -> Result<u64, String> {
    let meta = std::fs::metadata(path).map_err(|e| {
        format!(
            "{FAILED_ERROR_PREFIX}：读取文件信息失败 {}: {}",
            path.display(),
            e
        )
    })?;
    let max = env_u64(ENV_MEDIA_MAX_BYTES, DEFAULT_MEDIA_MAX_BYTES);
    if meta.len() > max {
        return Err(format!(
            "暂不支持：媒体文件超过上限（{:.1} GiB，可通过 {ENV_MEDIA_MAX_BYTES} 调整）",
            max as f64 / 1024.0 / 1024.0 / 1024.0
        ));
    }
    Ok(meta.len())
}

/// 音视频时长上限（秒，`PARSER_MEDIA_MAX_SECS`，默认 4 小时）
pub(crate) fn max_media_secs() -> f64 {
    env_f64(ENV_MEDIA_MAX_SECS, DEFAULT_MEDIA_MAX_SECS)
}

/// 中间产物落盘目录
///
/// 优先用 `options.work_dir`（调用方负责清理，帧路径要活到 parse 返回之后）；
/// 未传时回落到系统临时目录下的进程级子目录，**不自动清理**并记 warn。
pub(crate) fn work_dir(options: &ParseOptions) -> Result<PathBuf, String> {
    let dir = match &options.work_dir {
        Some(dir) => dir.clone(),
        None => {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let dir = std::env::temp_dir()
                .join("assets-parser")
                .join(format!("{}-{}", std::process::id(), nanos));
            warn!(
                "未指定 ParseOptions.work_dir，中间产物不会被自动清理: {}",
                dir.display()
            );
            dir
        }
    };
    std::fs::create_dir_all(&dir).map_err(|e| {
        format!(
            "{FAILED_ERROR_PREFIX}：创建解析工作目录失败 {}: {}",
            dir.display(),
            e
        )
    })?;
    Ok(dir)
}

fn env_u64(key: &str, default: u64) -> u64 {
    std::env::var(key)
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .filter(|v| *v > 0)
        .unwrap_or(default)
}

fn env_f64(key: &str, default: f64) -> f64 {
    std::env::var(key)
        .ok()
        .and_then(|v| v.trim().parse::<f64>().ok())
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or(default)
}

/// 执行外部命令：带超时，成功返回 stdout+stderr，失败返回带前缀的错误
pub(crate) fn run(bin: &Path, args: &[OsString], timeout: Duration) -> Result<String, String> {
    let name = bin
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("ffmpeg")
        .to_string();
    let mut child = Command::new(bin)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{ENV_ERROR_PREFIX}：启动 {} 失败: {}", name, e))?;

    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();
    let stdout_reader = thread::spawn(move || read_pipe(stdout_pipe));
    let stderr_reader = thread::spawn(move || read_pipe(stderr_pipe));

    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!(
                        "{TIMEOUT_ERROR_PREFIX}：{} 超过 {} 秒未结束",
                        name,
                        timeout.as_secs()
                    ));
                }
                thread::sleep(Duration::from_millis(20));
            }
            Err(e) => {
                return Err(format!(
                    "{FAILED_ERROR_PREFIX}：等待 {} 结束失败: {}",
                    name, e
                ));
            }
        }
    };

    let stdout = stdout_reader.join().unwrap_or_default();
    let stderr = stderr_reader.join().unwrap_or_default();
    if status.success() {
        debug!(bin = %name, "外部命令执行成功");
        return Ok(format!("{stdout}{stderr}"));
    }

    let mut detail = stderr.trim().to_string();
    if detail.is_empty() {
        detail = stdout.trim().to_string();
    }
    Err(format!(
        "{FAILED_ERROR_PREFIX}：{} 退出码 {:?}：{}",
        name,
        status.code(),
        tail_chars(&detail, STDERR_TAIL_CHARS)
    ))
}

fn read_pipe(pipe: Option<impl Read>) -> String {
    let Some(mut pipe) = pipe else {
        return String::new();
    };
    let mut buf = Vec::new();
    let _ = pipe.read_to_end(&mut buf);
    String::from_utf8_lossy(&buf).into_owned()
}

/// 取文本尾部 `max` 个字符（错误信息只保留 stderr 结尾）
fn tail_chars(text: &str, max: usize) -> String {
    let count = text.chars().count();
    if count <= max {
        return text.to_string();
    }
    text.chars().skip(count - max).collect()
}

/// 用 ffprobe 读取媒体信息
pub(crate) fn probe(path: &Path) -> Result<MediaInfo, String> {
    let bin = ffprobe_bin()?;
    let args: Vec<OsString> = vec![
        "-v".into(),
        "error".into(),
        "-print_format".into(),
        "json".into(),
        "-show_format".into(),
        "-show_streams".into(),
        path.as_os_str().to_os_string(),
    ];
    let output = run(&bin, &args, PROBE_TIMEOUT)?;
    parse_probe_json(&output)
}

/// 解析 `ffprobe -print_format json -show_format -show_streams` 输出（纯函数，便于单测）
pub(crate) fn parse_probe_json(json: &str) -> Result<MediaInfo, String> {
    let root: serde_json::Value = serde_json::from_str(json)
        .map_err(|e| format!("{UNSUPPORTED_ERROR_PREFIX}：ffprobe 输出不是合法 JSON：{}", e))?;

    let mut info = MediaInfo::default();
    let mut stream_duration = 0.0f64;

    if let Some(streams) = root.get("streams").and_then(serde_json::Value::as_array) {
        for stream in streams {
            let codec_type = stream
                .get("codec_type")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default();
            let duration = json_f64(stream.get("duration")).unwrap_or(0.0);
            if duration.is_finite() && duration > stream_duration {
                stream_duration = duration;
            }
            let codec_name = stream
                .get("codec_name")
                .and_then(serde_json::Value::as_str)
                .map(str::to_string);

            match codec_type {
                "video" => {
                    // 封面图（attached_pic=1）不算视频流，常见于带封面的 mp3 / m4a
                    let attached_pic = stream
                        .pointer("/disposition/attached_pic")
                        .and_then(serde_json::Value::as_i64)
                        .unwrap_or(0)
                        != 0;
                    if attached_pic {
                        continue;
                    }
                    info.has_video = true;
                    info.video_codec = codec_name;
                    info.width = json_u32(stream.get("width"));
                    info.height = json_u32(stream.get("height"));
                    info.fps = stream
                        .get("avg_frame_rate")
                        .and_then(serde_json::Value::as_str)
                        .and_then(parse_ratio)
                        .or_else(|| {
                            stream
                                .get("r_frame_rate")
                                .and_then(serde_json::Value::as_str)
                                .and_then(parse_ratio)
                        });
                }
                "audio" => {
                    info.has_audio = true;
                    if info.audio_codec.is_none() {
                        info.audio_codec = codec_name;
                    }
                }
                _ => {}
            }
        }
    }

    let format_duration = root
        .pointer("/format/duration")
        .and_then(|v| json_f64(Some(v)))
        .unwrap_or(0.0);
    info.duration_sec = if format_duration.is_finite() && format_duration > 0.0 {
        format_duration
    } else {
        stream_duration
    };

    if !info.has_video && !info.has_audio {
        return Err(format!(
            "{UNSUPPORTED_ERROR_PREFIX}：未找到可用的音频或视频流"
        ));
    }
    Ok(info)
}

fn json_f64(value: Option<&serde_json::Value>) -> Option<f64> {
    let value = value?;
    match value {
        serde_json::Value::Number(n) => n.as_f64(),
        serde_json::Value::String(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    }
}

fn json_u32(value: Option<&serde_json::Value>) -> Option<u32> {
    let value = value?;
    match value {
        serde_json::Value::Number(n) => n.as_u64().and_then(|v| u32::try_from(v).ok()),
        serde_json::Value::String(s) => s.trim().parse::<u32>().ok(),
        _ => None,
    }
}

/// `"30000/1001"` → `29.97`；非法 / 分母 0 → `None`
fn parse_ratio(raw: &str) -> Option<f64> {
    let raw = raw.trim();
    if raw.is_empty() || raw == "0/0" {
        return None;
    }
    let value = match raw.split_once('/') {
        Some((num, den)) => {
            let num: f64 = num.trim().parse().ok()?;
            let den: f64 = den.trim().parse().ok()?;
            if den == 0.0 {
                return None;
            }
            num / den
        }
        None => raw.parse::<f64>().ok()?,
    };
    (value.is_finite() && value > 0.0).then_some(value)
}

/// 把音轨（或音频文件）转成 16 kHz / 单声道 / 16 bit WAV（SenseVoice 输入格式）
pub(crate) fn decode_to_wav(src: &Path, dst: &Path, duration_sec: f64) -> Result<(), String> {
    let bin = ffmpeg_bin()?;
    let args: Vec<OsString> = vec![
        "-y".into(),
        "-loglevel".into(),
        "error".into(),
        "-i".into(),
        src.as_os_str().to_os_string(),
        "-vn".into(),
        "-ac".into(),
        "1".into(),
        "-ar".into(),
        TARGET_SAMPLE_RATE.to_string().into(),
        "-c:a".into(),
        "pcm_s16le".into(),
        "-f".into(),
        "wav".into(),
        dst.as_os_str().to_os_string(),
    ];
    run(&bin, &args, transcode_timeout(duration_sec)).map(|_| ())
}

/// 导出单帧 JPEG（等比缩到宽 ≤ [`MAX_FRAME_WIDTH`]，`-ss` 前置走快速定位）
pub(crate) fn extract_frame(src: &Path, time_sec: f64, dst: &Path) -> Result<(), String> {
    let bin = ffmpeg_bin()?;
    let seek = format!("{:.3}", time_sec.max(0.0));
    let scale = format!("scale='min({},iw)':-2", MAX_FRAME_WIDTH);
    let args: Vec<OsString> = vec![
        "-y".into(),
        "-loglevel".into(),
        "error".into(),
        "-ss".into(),
        seek.into(),
        "-i".into(),
        src.as_os_str().to_os_string(),
        "-frames:v".into(),
        "1".into(),
        "-vf".into(),
        scale.into(),
        "-q:v".into(),
        FRAME_JPEG_QUALITY.into(),
        dst.as_os_str().to_os_string(),
    ];
    run(&bin, &args, FRAME_TIMEOUT).map(|_| ())
}

/// 整段转码超时：素材时长的 2 倍，夹在 [2min, 30min]
fn transcode_timeout(duration_sec: f64) -> Duration {
    let secs = if duration_sec.is_finite() && duration_sec > 0.0 {
        (duration_sec * 2.0).clamp(MIN_TRANSCODE_TIMEOUT_SEC, MAX_TRANSCODE_TIMEOUT_SEC)
    } else {
        MIN_TRANSCODE_TIMEOUT_SEC
    };
    Duration::from_secs_f64(secs)
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIDEO_PROBE_JSON: &str = r#"{
      "streams": [
        {
          "codec_type": "video",
          "codec_name": "h264",
          "width": 1920,
          "height": 1080,
          "avg_frame_rate": "30000/1001",
          "duration": "750.0",
          "disposition": { "attached_pic": 0 }
        },
        { "codec_type": "audio", "codec_name": "aac", "duration": "750.0" }
      ],
      "format": { "duration": "750.04" }
    }"#;

    const AUDIO_ONLY_JSON: &str = r#"{
      "streams": [
        {
          "codec_type": "video",
          "codec_name": "mjpeg",
          "width": 500,
          "height": 500,
          "disposition": { "attached_pic": 1 }
        },
        { "codec_type": "audio", "codec_name": "mp3", "duration": "192.4" }
      ],
      "format": { "duration": "192.4" }
    }"#;

    #[test]
    fn parse_probe_json_reads_video_and_audio_streams() {
        let info = parse_probe_json(VIDEO_PROBE_JSON).expect("❌ 合法 ffprobe 输出不应失败");
        assert_eq!(info.duration_sec, 750.04);
        assert_eq!(info.width, Some(1920));
        assert_eq!(info.height, Some(1080));
        assert_eq!(info.video_codec.as_deref(), Some("h264"));
        assert_eq!(info.audio_codec.as_deref(), Some("aac"));
        assert!(info.has_video);
        assert!(info.has_audio);
        let fps = info.fps.expect("❌ fps 应从 avg_frame_rate 解析");
        assert!((fps - 29.97).abs() < 0.01, "实际 fps：{}", fps);
    }

    #[test]
    fn parse_probe_json_ignores_attached_pic_cover() {
        let info = parse_probe_json(AUDIO_ONLY_JSON).expect("❌ 带封面的音频应解析成功");
        assert!(!info.has_video, "❌ 封面图（attached_pic）不应算视频流");
        assert!(info.has_audio);
        assert_eq!(info.audio_codec.as_deref(), Some("mp3"));
        assert_eq!(info.duration_sec, 192.4);
        assert_eq!(info.width, None);
    }

    #[test]
    fn parse_probe_json_falls_back_to_stream_duration() {
        let json = r#"{ "streams": [{ "codec_type": "audio", "duration": "61.5" }] }"#;
        let info =
            parse_probe_json(json).expect("❌ 缺 format.duration 时应回落 stream.duration");
        assert_eq!(info.duration_sec, 61.5);
    }

    #[test]
    fn parse_probe_json_rejects_garbage_and_empty_streams() {
        let err = parse_probe_json("not json").expect_err("❌ 非 JSON 应报错");
        assert!(
            err.starts_with(UNSUPPORTED_ERROR_PREFIX),
            "实际错误：{}",
            err
        );

        let err = parse_probe_json(r#"{ "streams": [] }"#).expect_err("❌ 空流列表应报错");
        assert!(
            err.starts_with(UNSUPPORTED_ERROR_PREFIX) && err.contains("未找到可用的音频或视频流"),
            "实际错误：{}",
            err
        );
    }

    #[test]
    fn parse_ratio_handles_strings_and_invalid_values() {
        assert_eq!(parse_ratio("25/1"), Some(25.0));
        assert_eq!(parse_ratio("0/0"), None);
        assert_eq!(parse_ratio("30/0"), None);
        assert_eq!(parse_ratio(""), None);
        assert_eq!(parse_ratio("abc"), None);
    }

    #[test]
    fn tail_chars_keeps_last_characters() {
        assert_eq!(tail_chars("abcdef", 3), "def");
        assert_eq!(tail_chars("abc", 10), "abc");
        assert_eq!(tail_chars("媒体解析失败", 2), "失败");
    }

    #[test]
    fn is_env_error_matches_only_env_prefix() {
        assert!(is_env_error("解析环境不可用：未找到 ffmpeg"));
        assert!(!is_env_error("媒体解析失败：退出码 1"));
        assert!(!is_env_error("解析超时：ffmpeg 超过 30 秒未结束"));
    }

    #[test]
    fn transcode_timeout_is_clamped() {
        assert_eq!(transcode_timeout(0.0).as_secs(), 120);
        assert_eq!(transcode_timeout(600.0).as_secs(), 1200);
        assert_eq!(transcode_timeout(99_999.0).as_secs(), 1800);
    }
}
