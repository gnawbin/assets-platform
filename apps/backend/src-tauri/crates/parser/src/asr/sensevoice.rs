//! SenseVoice（sherpa-onnx）本地语音转写实现（`feature = "asr"`）
//!
//! 模型不入仓库、不入安装包，由部署方放置后通过 `PARSER_ASR_MODEL_DIR`
//! （兼容 `SHERPA_MODEL_DIR`）指向目录，目录内需要：
//! - `model.onnx`（SenseVoiceSmall，约 230MB）
//! - `tokens.txt`
//!
//! 下载源：`github.com/k2-fsa/sherpa-onnx/releases` → `asr-models` →
//! `sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2024-07-17.tar.bz2`。
//!
//! 模型加载失败属于**环境不可用**（带 `解析环境不可用` 前缀），不重试。

use std::path::{Path, PathBuf};

use sherpa_rs::sense_voice::{SenseVoiceConfig, SenseVoiceRecognizer};

use super::{AsrEngine, TranscribeOutput};
use crate::media::ENV_ERROR_PREFIX;

/// 引擎名（写入 `metadata.asr_engine`）
pub(crate) const ENGINE_NAME: &str = "sensevoice";
/// 模型目录环境变量（兼容历史 spike 示例用的 `SHERPA_MODEL_DIR`）
const ENV_MODEL_DIR: &str = "PARSER_ASR_MODEL_DIR";
const LEGACY_MODEL_DIR: &str = "SHERPA_MODEL_DIR";
/// onnxruntime 线程数
const ENV_NUM_THREADS: &str = "PARSER_ASR_NUM_THREADS";
/// 是否开启 ITN（数字 / 时间 / 单位归一化）
const ENV_USE_ITN: &str = "PARSER_ASR_USE_ITN";
/// 模型目录必需文件
const MODEL_FILES: [&str; 2] = ["model.onnx", "tokens.txt"];

/// 构建 SenseVoice 引擎（`language` 已由上层归一化：`auto` / `zh` / `en` / `ja` / `ko` / `yue`）
pub(crate) fn build(language: &str) -> Result<Box<dyn AsrEngine>, String> {
    let dir = resolve_model_dir()?;
    let config = SenseVoiceConfig {
        model: dir.join("model.onnx").to_string_lossy().into_owned(),
        tokens: dir.join("tokens.txt").to_string_lossy().into_owned(),
        language: language.to_string(),
        use_itn: use_itn(),
        provider: Some("cpu".to_string()),
        num_threads: Some(num_threads()),
        debug: false,
    };
    let recognizer = SenseVoiceRecognizer::new(config)
        .map_err(|e| format!("{ENV_ERROR_PREFIX}：ASR 模型加载失败（{}）: {}", dir.display(), e))?;
    Ok(Box::new(SenseVoiceEngine { recognizer }))
}

struct SenseVoiceEngine {
    recognizer: SenseVoiceRecognizer,
}

impl AsrEngine for SenseVoiceEngine {
    fn transcribe(
        &mut self,
        samples: &[f32],
        sample_rate: u32,
    ) -> Result<TranscribeOutput, String> {
        if samples.is_empty() {
            return Ok(TranscribeOutput::default());
        }
        let result = self.recognizer.transcribe(sample_rate, samples);
        Ok(TranscribeOutput {
            text: result.text,
            language: Some(result.lang).filter(|l| !l.trim().is_empty()),
        })
    }
}

/// 解析模型目录：显式环境变量 → 校验必需文件 → 报错
fn resolve_model_dir() -> Result<PathBuf, String> {
    for key in [ENV_MODEL_DIR, LEGACY_MODEL_DIR] {
        if let Ok(raw) = std::env::var(key) {
            if !raw.trim().is_empty() {
                let dir = PathBuf::from(raw.trim());
                ensure_model_files(&dir)?;
                return Ok(dir);
            }
        }
    }
    Err(format!(
        "{ENV_ERROR_PREFIX}：ASR 模型未就绪，请配置 {ENV_MODEL_DIR} 指向 SenseVoice 模型目录（需 model.onnx + tokens.txt；下载源 github.com/k2-fsa/sherpa-onnx/releases → asr-models）"
    ))
}

/// 校验模型目录里 `model.onnx` / `tokens.txt` 是否存在
fn ensure_model_files(dir: &Path) -> Result<(), String> {
    for name in MODEL_FILES {
        if !dir.join(name).is_file() {
            return Err(format!(
                "{ENV_ERROR_PREFIX}：ASR 模型未就绪：{} 缺少 {}（下载源 github.com/k2-fsa/sherpa-onnx/releases → asr-models）",
                dir.display(),
                name
            ));
        }
    }
    Ok(())
}

/// ITN 开关：未配置 / 非法值回落 `true`（SenseVoice 默认开启标点与 ITN 更适合知识库）
fn use_itn() -> bool {
    std::env::var(ENV_USE_ITN)
        .ok()
        .and_then(|v| parse_bool(&v))
        .unwrap_or(true)
}

/// onnxruntime 线程数：环境变量优先，缺省 `min(4, 核数)`
fn num_threads() -> i32 {
    std::env::var(ENV_NUM_THREADS)
        .ok()
        .and_then(|v| v.trim().parse::<i32>().ok())
        .filter(|v| *v > 0)
        .unwrap_or_else(|| {
            std::thread::available_parallelism()
                .map(|n| n.get().min(4) as i32)
                .unwrap_or(2)
        })
}

/// 布尔环境变量解析：`1/true/yes/on` 与 `0/false/no/off`（大小写不敏感）
fn parse_bool(raw: &str) -> Option<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => Some(true),
        "0" | "false" | "no" | "off" => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_bool_accepts_common_spellings() {
        assert_eq!(parse_bool("1"), Some(true));
        assert_eq!(parse_bool(" TRUE "), Some(true));
        assert_eq!(parse_bool("on"), Some(true));
        assert_eq!(parse_bool("0"), Some(false));
        assert_eq!(parse_bool("No"), Some(false));
        assert_eq!(parse_bool("maybe"), None);
    }

    #[test]
    fn ensure_model_files_requires_both_files() {
        let dir = std::env::temp_dir().join(format!("parser_sensevoice_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("❌ 创建临时模型目录失败");

        let err = ensure_model_files(&dir).expect_err("❌ 空目录应报缺文件");
        assert!(
            err.starts_with(ENV_ERROR_PREFIX) && err.contains("model.onnx"),
            "实际错误：{}",
            err
        );

        std::fs::write(dir.join("model.onnx"), b"x").expect("❌ 写 model.onnx 失败");
        let err = ensure_model_files(&dir).expect_err("❌ 缺 tokens.txt 应报错");
        assert!(err.contains("tokens.txt"), "实际错误：{}", err);

        std::fs::write(dir.join("tokens.txt"), b"x").expect("❌ 写 tokens.txt 失败");
        assert!(ensure_model_files(&dir).is_ok());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
