//! 文档解析后端（进程内 Rust）
//!
//! 用纯 Rust crate 在进程内完成 PDF / Office / 纯文本（以及后续的图片 / 音频 / 视频）的
//! 文本化归一。输出形状历史上曾与 Python `doc-parser` 侧车逐字段对齐以便迁移期对比；
//! 侧车已移除，这里是**唯一**的解析实现，契约 [`ParseResult`] 保持不变。
//!
//! 相关文档：`docs/Rust原生多模态解析+pgvector多模态RAG设计文档_V1.7整合版.md`
//!
//! # 当前阶段
//!
//! | 模态 | 状态 |
//! |------|------|
//! | PDF | ✅ 文本提取 + 50 字符阈值 + `source_type` 元数据（扫描件 OCR 见 Phase 2） |
//! | Office docx/xlsx | ✅ 段落 + 表格 `" \| "` 拼接、`【工作表: x】` 分组 |
//! | Office doc/xls | ✅ 尽力解析（历史 Python 实现直接失败） |
//! | txt/md/csv/json/log | ✅ 原样读取（非 UTF-8 走 lossy 转码） |
//! | image / audio / video | ⏳ 未实现，当前返回明确错误 |

mod ocr;
mod office;
pub mod options;
mod pdf;
mod plaintext;
pub mod text;
pub mod types;

use std::path::{Path, PathBuf};

pub use options::ParseOptions;
pub use types::ParseResult;

/// 支持的文件格式 → 文件类型映射
///
/// 顺序沿用历史 Python 侧车 `SUPPORTED_FORMATS`（`pdf / document / text / image /
/// audio / video`），便于与旧输出做对比；新增的 `text` 类对应侧车移除后补上的
/// `.txt / .md / .csv / .json / .log` 纯文本分支（见 [`plaintext`]）。
pub const SUPPORTED_FORMATS: &[(&str, &[&str])] = &[
    ("pdf", &["pdf"]),
    ("document", &["doc", "docx", "xls", "xlsx"]),
    ("text", plaintext::TEXT_EXTS),
    (
        "image",
        &["jpg", "jpeg", "png", "gif", "bmp", "webp", "tiff"],
    ),
    ("audio", &["mp3", "wav", "ogg", "flac", "m4a", "aac"]),
    ("video", &["mp4", "avi", "mov", "mkv", "wmv", "flv"]),
];

/// 已实现的扩展名（服务层据此判断能否本地解析，未实现时给出明确错误）
pub const LOCAL_SUPPORTED_EXTS: &[&str] = &[
    "pdf", "doc", "docx", "xls", "xlsx", "txt", "md", "csv", "json", "log",
];

/// 扩展名 → 文件类型（`pdf` / `document` / `text` / `image` / `audio` / `video`）
pub fn detect_file_type(ext: &str) -> Option<&'static str> {
    let ext = ext.trim_start_matches('.').to_ascii_lowercase();
    SUPPORTED_FORMATS
        .iter()
        .find(|(_, exts)| exts.contains(&ext.as_str()))
        .map(|(file_type, _)| *file_type)
}

/// 是否为支持解析的文件类型
pub fn is_supported_ext(ext: &str) -> bool {
    detect_file_type(ext).is_some()
}

/// 是否已实现该扩展名的解析
pub fn is_locally_supported_ext(ext: &str) -> bool {
    let ext = ext.trim_start_matches('.').to_ascii_lowercase();
    LOCAL_SUPPORTED_EXTS.contains(&ext.as_str())
}

/// 解析本地文件 → 纯文本 + 图片路径
///
/// 内部用 `tokio::task::spawn_blocking` 包住同步解析，避免 PDF / Office 的 CPU
/// 密集解析阻塞异步运行时（设计文档 §4.3）。`options` 语义与历史 Python `/parse`
/// 接口的 `options` 字段一致（形状冻结，便于前端与队列任务透传）。
pub async fn parse_file(
    path: impl AsRef<Path>,
    options: ParseOptions,
) -> Result<ParseResult, String> {
    let path: PathBuf = path.as_ref().to_path_buf();
    match tokio::task::spawn_blocking(move || parse_file_blocking(&path, &options)).await {
        Ok(result) => result,
        Err(e) => Err(format!("解析任务执行失败: {}", e)),
    }
}

/// 同步解析入口（供 `spawn_blocking` 内调用，也方便同步上下文与单测直接使用）
pub fn parse_file_blocking(path: &Path, options: &ParseOptions) -> Result<ParseResult, String> {
    if !path.is_file() {
        return Err(format!("文件不存在: {}", path.display()));
    }

    let ext = text::ext_of(path);
    match detect_file_type(&ext) {
        Some("pdf") => pdf::parse(path, options),
        Some("document") => office::parse(path, options),
        Some("text") => plaintext::parse(path, options),
        Some(file_type) => Err(format!(
            "暂不支持 .{}（{}）解析，请上传 PDF / Word / Excel 或文本文件",
            ext, file_type
        )),
        _ => Err(format!("不支持的文件类型: .{}", ext)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_supported_formats_snapshot() {
        // 6 类 / 29 个扩展名（pdf 1 + document 4 + text 5 + image 7 + audio 6 + video 6）
        assert_eq!(SUPPORTED_FORMATS.len(), 6);
        let total: usize = SUPPORTED_FORMATS.iter().map(|(_, e)| e.len()).sum();
        assert_eq!(
            total, 29,
            "❌ 扩展名总数变化时需同步更新本文档与前端 ACCEPT"
        );
    }

    #[test]
    fn test_detect_file_type() {
        assert_eq!(detect_file_type("pdf"), Some("pdf"));
        assert_eq!(detect_file_type(".PDF"), Some("pdf"));
        assert_eq!(detect_file_type("DOCX"), Some("document"));
        assert_eq!(detect_file_type("xls"), Some("document"));
        assert_eq!(detect_file_type("md"), Some("text"));
        assert_eq!(detect_file_type(".txt"), Some("text"));
        assert_eq!(detect_file_type("tiff"), Some("image"));
        assert_eq!(detect_file_type("m4a"), Some("audio"));
        assert_eq!(detect_file_type("mkv"), Some("video"));
        assert_eq!(detect_file_type("exe"), None);
    }

    #[test]
    fn test_is_locally_supported_ext() {
        assert!(is_locally_supported_ext("pdf"));
        assert!(is_locally_supported_ext(".docx"));
        assert!(is_locally_supported_ext("txt"));
        assert!(is_locally_supported_ext("MD"));
        assert!(!is_locally_supported_ext("png"));
        assert!(!is_locally_supported_ext("mp4"));
    }

    #[test]
    fn test_missing_file_reports_clear_error() {
        let err = parse_file_blocking(
            Path::new("C:/definitely/not/here.pdf"),
            &ParseOptions::default(),
        )
        .expect_err("❌ 不存在的文件应报错");
        assert!(err.starts_with("文件不存在: "), "实际错误：{}", err);
    }

    #[test]
    fn test_unsupported_ext_reports_clear_error() {
        let dir = std::env::temp_dir();
        let path = dir.join("parser_unsupported_fixture.exe");
        std::fs::write(&path, b"x").expect("❌ 写入临时文件失败");
        let err = parse_file_blocking(&path, &ParseOptions::default())
            .expect_err("❌ 不支持的扩展名应报错");
        let _ = std::fs::remove_file(&path);
        assert_eq!(err, "不支持的文件类型: .exe");
    }

    #[test]
    fn test_known_but_unimplemented_ext_reports_clear_error() {
        // 图片 / 音频 / 视频虽在 SUPPORTED_FORMATS 里，但尚未实现，错误信息必须点明类型
        let dir = std::env::temp_dir();
        let path = dir.join("parser_unimplemented_fixture.mp4");
        std::fs::write(&path, b"x").expect("❌ 写入临时文件失败");
        let err = parse_file_blocking(&path, &ParseOptions::default())
            .expect_err("❌ 未实现的类型应报错");
        let _ = std::fs::remove_file(&path);
        assert!(
            err.starts_with("暂不支持 .mp4（video）解析"),
            "实际错误：{}",
            err
        );
    }
}
