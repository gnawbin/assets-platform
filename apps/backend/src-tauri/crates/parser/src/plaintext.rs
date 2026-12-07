//! 纯文本解析（txt / md / csv / json / log）
//!
//! 前端把 `.txt` / `.md` 归入 `document` 附件，历史上由 Python 侧车按纯文本读取；
//! 侧车移除后这里补上同语义实现：
//!
//! - 按字节读入后 `from_utf8_lossy` 转码，GBK 等非 UTF-8 编码不会让聊天链路失败
//!   （代价是极少数字节变成 `U+FFFD`，对上下文检索足够）；
//! - 不做分块、不做编码嗅探，原样交给上层（与 Python 侧 `read_text` 行为一致）。

use std::path::Path;
use std::time::Instant;

use serde_json::json;

use crate::{options::ParseOptions, text, types::ParseResult};

/// 纯文本类扩展名（都会走本模块）
pub const TEXT_EXTS: &[&str] = &["txt", "md", "csv", "json", "log"];

/// 解析纯文本文件
pub(crate) fn parse(path: &Path, _options: &ParseOptions) -> Result<ParseResult, String> {
    let started = Instant::now();
    let bytes = std::fs::read(path).map_err(|e| format!("读取文本文件失败: {}", e))?;
    let raw_text = String::from_utf8_lossy(&bytes).to_string();

    Ok(
        ParseResult::new(text::basename(path), "document", raw_text).with_metadata(json!({
            "sub_type": text::ext_of(path),
            "parse_duration_ms": text::elapsed_ms(started),
        })),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_plain_text_reads_utf8_and_tolerates_invalid_bytes() {
        let path = std::env::temp_dir().join("parser_plaintext_fixture.txt");
        std::fs::write(&path, b"hello\nworld\xff").expect("❌ 写入临时文件失败");

        let result = parse(&path, &ParseOptions::default()).expect("❌ 文本解析不应失败");
        let _ = std::fs::remove_file(&path);

        assert_eq!(result.file_type, "document");
        assert!(result.raw_text.starts_with("hello\nworld"));
        assert_eq!(
            result
                .metadata
                .as_ref()
                .and_then(|m| m["sub_type"].as_str()),
            Some("txt")
        );
    }
}
