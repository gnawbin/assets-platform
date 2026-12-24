//! 语音转写（ASR）抽象层
//!
//! 引擎编译期选择：当前只有 `sherpa-rs` + SenseVoice（`feature = "asr"`）。
//! `audio.rs` / `video.rs` 只依赖 [`AsrEngine`] 与 [`transcribe_wav`]，
//! 将来接远程 ASR 或 whisper 只需新增实现并在 [`build_engine`] 里分支。
//!
//! 模型常驻内存：按语种缓存引擎单例（模型 ~230MB，只加载一次）。

#[cfg(feature = "asr")]
mod sensevoice;

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};

use crate::media::FAILED_ERROR_PREFIX;
use crate::media_plan::{AsrSegment, split_windows};
use crate::options::ParseOptions;

/// 引擎名（写入 `metadata.asr_engine`）
pub(crate) fn engine_name() -> &'static str {
    #[cfg(feature = "asr")]
    {
        sensevoice::ENGINE_NAME
    }
    #[cfg(not(feature = "asr"))]
    {
        "none"
    }
}

/// 单窗转写结果
#[derive(Debug, Clone, Default)]
pub(crate) struct TranscribeOutput {
    /// 识别文本（可含首尾空白，上层 `trim`）
    pub text: String,
    /// 识别语种（引擎给出时填）
    pub language: Option<String>,
}

/// 语音转写引擎
pub(crate) trait AsrEngine: Send {
    /// 转写一段 16 kHz 单声道 f32 PCM（窗口长度由上层控制）
    fn transcribe(&mut self, samples: &[f32], sample_rate: u32)
    -> Result<TranscribeOutput, String>;
}

/// 语种归一化：去空白 + 小写；空串回落 `auto`
pub(crate) fn normalize_language(language: &str) -> String {
    let trimmed = language.trim().to_ascii_lowercase();
    if trimmed.is_empty() {
        "auto".to_string()
    } else {
        trimmed
    }
}

/// 按窗转写：时间戳取窗边界，空文本窗丢弃，语种取首个非空结果
pub(crate) fn transcribe_windows(
    engine: &mut dyn AsrEngine,
    samples: &[f32],
    sample_rate: u32,
    window_sec: f64,
) -> Result<(Vec<AsrSegment>, Option<String>), String> {
    let mut segments = Vec::new();
    let mut language: Option<String> = None;
    for (start, end) in split_windows(samples.len(), sample_rate, window_sec) {
        let output = engine.transcribe(&samples[start..end], sample_rate)?;
        if language.is_none() {
            language = output.language.filter(|l| !l.trim().is_empty());
        }
        let text = output.text.trim().to_string();
        if !text.is_empty() {
            segments.push(AsrSegment {
                start_sec: start as f64 / sample_rate as f64,
                end_sec: end as f64 / sample_rate as f64,
                text,
            });
        }
    }
    Ok((segments, language))
}

type SharedEngine = Arc<Mutex<Box<dyn AsrEngine>>>;

static ENGINES: OnceLock<Mutex<HashMap<String, SharedEngine>>> = OnceLock::new();

fn registry() -> &'static Mutex<HashMap<String, SharedEngine>> {
    ENGINES.get_or_init(|| Mutex::new(HashMap::new()))
}

/// 取（必要时初始化）指定语种的引擎单例；初始化失败不写入缓存
pub(crate) fn engine_for(language: &str) -> Result<SharedEngine, String> {
    let key = normalize_language(language);
    if let Some(engine) = registry()
        .lock()
        .ok()
        .and_then(|map| map.get(&key).cloned())
    {
        return Ok(engine);
    }
    let engine: Box<dyn AsrEngine> = build_engine(&key)?;
    let shared: SharedEngine = Arc::new(Mutex::new(engine));
    let mut map = registry()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    Ok(map.entry(key).or_insert(shared).clone())
}

#[cfg(feature = "asr")]
fn build_engine(language: &str) -> Result<Box<dyn AsrEngine>, String> {
    sensevoice::build(language)
}

#[cfg(not(feature = "asr"))]
fn build_engine(_language: &str) -> Result<Box<dyn AsrEngine>, String> {
    Err(format!(
        "{}：ASR 未启用（编译特性 asr 未开启）",
        crate::media::ENV_ERROR_PREFIX
    ))
}

/// 读 16 kHz WAV → 分窗转写
///
/// 小于 WAV 头的文件按静音处理（返回空分段而不是错误），
/// 环境类错误（未编入 / 模型未就绪）带 [`ENV_ERROR_PREFIX`]，由上层决定降级或报错。
pub(crate) fn transcribe_wav(
    wav: &Path,
    options: &ParseOptions,
) -> Result<(Vec<AsrSegment>, Option<String>), String> {
    let engine = engine_for(&options.asr_language)?;
    let len = std::fs::metadata(wav).map(|m| m.len()).unwrap_or(0);
    if len < 44 {
        return Ok((Vec::new(), None));
    }
    let (samples, sample_rate) = read_audio(wav)?;
    let mut guard = engine
        .lock()
        .map_err(|_| format!("{FAILED_ERROR_PREFIX}：语音转写引擎状态异常（锁中毒）"))?;
    transcribe_windows(&mut **guard, &samples, sample_rate, options.asr_window_sec)
}

#[cfg(feature = "asr")]
fn read_audio(path: &Path) -> Result<(Vec<f32>, u32), String> {
    let text = path.to_str().ok_or_else(|| {
        format!(
            "{FAILED_ERROR_PREFIX}：音频路径含非法字符：{}",
            path.display()
        )
    })?;
    sherpa_rs::read_audio_file(text)
        .map_err(|e| format!("{FAILED_ERROR_PREFIX}：读取 WAV 失败（{}）: {}", path.display(), e))
}

#[cfg(not(feature = "asr"))]
fn read_audio(_path: &Path) -> Result<(Vec<f32>, u32), String> {
    Err(format!(
        "{}：ASR 未启用（编译特性 asr 未开启）",
        crate::media::ENV_ERROR_PREFIX
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 假引擎：按窗口序号返回固定文本，用于验证分窗 / 时间戳 / 空窗丢弃
    struct FakeEngine {
        replies: Vec<&'static str>,
        calls: usize,
        language: Option<&'static str>,
    }

    impl AsrEngine for FakeEngine {
        fn transcribe(
            &mut self,
            samples: &[f32],
            _sample_rate: u32,
        ) -> Result<TranscribeOutput, String> {
            let index = self.calls;
            self.calls += 1;
            assert!(!samples.is_empty(), "❌ 不应传入空窗");
            Ok(TranscribeOutput {
                text: self.replies.get(index).copied().unwrap_or("").to_string(),
                language: self.language.map(str::to_string),
            })
        }
    }

    #[test]
    fn normalize_language_trims_and_defaults_to_auto() {
        assert_eq!(normalize_language(" ZH "), "zh");
        assert_eq!(normalize_language(""), "auto");
        assert_eq!(normalize_language("   "), "auto");
    }

    #[test]
    fn transcribe_windows_builds_timestamps_and_skips_blank_windows() {
        // 95s @ 1kHz，窗 30s → 4 窗；第 2 窗返回空文本
        let samples = vec![0.0f32; 95_000];
        let mut engine = FakeEngine {
            replies: vec!["第一段", "   ", "第三段", "第四段"],
            calls: 0,
            language: Some("zh"),
        };
        let (segments, language) =
            transcribe_windows(&mut engine, &samples, 1_000, 30.0).expect("❌ 假引擎不应失败");

        assert_eq!(engine.calls, 4, "❌ 应按 4 个窗调用引擎");
        assert_eq!(language.as_deref(), Some("zh"));
        assert_eq!(
            segments,
            vec![
                AsrSegment {
                    start_sec: 0.0,
                    end_sec: 30.0,
                    text: "第一段".to_string()
                },
                AsrSegment {
                    start_sec: 60.0,
                    end_sec: 90.0,
                    text: "第三段".to_string()
                },
                AsrSegment {
                    start_sec: 90.0,
                    end_sec: 95.0,
                    text: "第四段".to_string()
                },
            ]
        );
    }

    #[test]
    fn transcribe_windows_reports_no_language_when_engine_omits_it() {
        let samples = vec![0.0f32; 1_000];
        let mut engine = FakeEngine {
            replies: vec!["hello"],
            calls: 0,
            language: None,
        };
        let (segments, language) =
            transcribe_windows(&mut engine, &samples, 1_000, 30.0).expect("❌ 假引擎不应失败");
        assert_eq!(segments.len(), 1);
        assert!(language.is_none());
    }

    #[cfg(not(feature = "asr"))]
    #[test]
    fn engine_for_reports_not_enabled_without_asr_feature() {
        let err = engine_for("zh").err().expect("❌ 未开启 asr 特性应报错");
        assert!(
            err.starts_with(crate::media::ENV_ERROR_PREFIX) && err.contains("ASR 未启用"),
            "实际错误：{}",
            err
        );
        assert_eq!(engine_name(), "none");
    }
}
