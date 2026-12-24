//! 音视频解析走查（`feature = "media"` 抽帧 / `feature = "asr"` SenseVoice 转写）
//!
//! 用法：
//! ```text
//! cargo run -p parser --features asr --example spike_media -- 样本.mp4
//! cargo run -p parser --features asr --example spike_media -- 样本.mp3 D:\tmp\work
//! ```
//!
//! 无参数时只做**环境自检**：ffmpeg / ffprobe / ASR 模型目录是否就绪，
//! 未就绪时给出可操作的提示（与运行期错误文案一致）。
//!
//! 退出码：`0` 解析成功或自检完成；`1` 解析失败。

use std::path::PathBuf;

use parser::{parse_file_blocking, ParseOptions};

fn main() {
    let args: Vec<PathBuf> = std::env::args().skip(1).map(PathBuf::from).collect();
    if args.is_empty() {
        env_report();
        return;
    }

    let media = &args[0];
    if !media.is_file() {
        eprintln!("❌ 文件不存在: {}", media.display());
        std::process::exit(1);
    }

    let mut options = ParseOptions::default();
    if let Some(work_dir) = args.get(1) {
        options.work_dir = Some(work_dir.clone());
    }

    match parse_file_blocking(media, &options) {
        Ok(result) => {
            println!("===== {}", media.display());
            println!("file_type     : {}", result.file_type);
            println!("file_name     : {}", result.file_name);
            println!("chars         : {}", result.raw_text.chars().count());
            println!("images        : {}", result.images.len());
            if let Some(metadata) = result.metadata.as_ref() {
                println!("metadata      : {}", metadata);
            }
            println!("--- raw_text (前 600 字符) ---");
            let preview: String = result.raw_text.chars().take(600).collect();
            println!("{}", preview);
            println!();
            println!("✅ 音视频解析完成");
        }
        Err(e) => {
            eprintln!("❌ 解析失败 {}: {}", media.display(), e);
            std::process::exit(1);
        }
    }
}

/// 环境自检：二进制定位与模型目录（不跑真实解析，避免无样本时卡住）
fn env_report() {
    println!("===== 音视频解析环境自检");
    for (label, candidates) in [
        ("ffmpeg", ["PARSER_FFMPEG_PATH", "FFMPEG_PATH"]),
        ("ffprobe", ["PARSER_FFPROBE_PATH", "FFPROBE_PATH"]),
    ] {
        let configured: Vec<String> = candidates
            .iter()
            .filter_map(|key| std::env::var(key).ok().map(|v| format!("{}={}", key, v)))
            .filter(|s| !s.ends_with('='))
            .collect();
        let in_path = std::process::Command::new(label)
            .arg("-version")
            .output()
            .map(|out| out.status.success())
            .unwrap_or(false);
        println!(
            "{:<8}: PATH={}{}",
            label,
            if in_path { "✅" } else { "❌" },
            if configured.is_empty() {
                String::new()
            } else {
                format!("｜环境变量：{}", configured.join(", "))
            }
        );
    }

    let model_dir = std::env::var("PARSER_ASR_MODEL_DIR")
        .or_else(|_| std::env::var("SHERPA_MODEL_DIR"))
        .ok();
    match model_dir {
        Some(dir) if !dir.trim().is_empty() => {
            let dir = PathBuf::from(dir.trim());
            for name in ["model.onnx", "tokens.txt"] {
                let ok = dir.join(name).is_file();
                println!("{:<8}: {}{} {}", name, dir.display(), "/", if ok { "✅" } else { "❌" });
            }
        }
        _ => println!(
            "ASR 模型 : ❌ 未配置 PARSER_ASR_MODEL_DIR（需 model.onnx + tokens.txt；下载源 github.com/k2-fsa/sherpa-onnx/releases → asr-models）"
        ),
    }

    println!();
    println!("用法：cargo run -p parser --features asr --example spike_media -- 样本.mp4 [work_dir]");
}
