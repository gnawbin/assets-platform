//! 生成结果的静态校验：结构校验 + 依赖校验。
//!
//! P0 采用**行扫描**，不引入 Python 解析器；P1 可换用 `crates/ast`（tree-sitter）
//! 提升准确度，但本模块的函数签名保持不变（`validate_all` 是唯一入口）。
//!
//! 对应设计文档 §9.3：结构 → 依赖 →（启动校验在 worker 的 `start` 阶段完成）。

use crate::spec::{
    CONNECTION_PARAMS, REQUIRED_ENTRY_FILE, REQUIRED_FILES, REQUIRED_PYPROJECT_FILE,
    dependency_name, is_allowed_dependency, is_stdlib,
};

/// 待校验的生成文件（路径为包内相对路径）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct McpSourceFile {
    /// 包内相对路径，如 `main.py`。
    pub path: String,
    /// 文件内容。
    pub content: String,
}

impl McpSourceFile {
    /// 构造文件。
    #[must_use]
    pub fn new(path: impl Into<String>, content: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            content: content.into(),
        }
    }
}

/// 解析模型输出中的 `=== FILE: <path> ===` 段落（自动剥离 Markdown 代码围栏）。
///
/// 输出示例：
/// ```text
/// === FILE: pyproject.toml ===
/// [project]
/// ...
/// === FILE: main.py ===
/// ...
/// ```
#[must_use]
pub fn parse_generated_files(output: &str) -> Vec<McpSourceFile> {
    let mut files: Vec<McpSourceFile> = Vec::new();
    let mut current_path: Option<String> = None;
    let mut buffer: Vec<&str> = Vec::new();

    let flush = |path: &Option<String>, buffer: &mut Vec<&str>, files: &mut Vec<McpSourceFile>| {
        let Some(path) = path.as_deref() else {
            buffer.clear();
            return;
        };
        let content = strip_code_fence(&buffer.join("\n"));
        if !path.trim().is_empty() && !content.trim().is_empty() {
            files.push(McpSourceFile::new(path.trim(), content));
        }
        buffer.clear();
    };

    for line in output.lines() {
        if let Some(path) = parse_file_header(line) {
            flush(&current_path, &mut buffer, &mut files);
            current_path = Some(path);
        } else if current_path.is_some() {
            buffer.push(line);
        }
    }
    flush(&current_path, &mut buffer, &mut files);
    files
}

/// 识别 `=== FILE: path ===`（大小写不敏感，允许前后空白与多余 `=`）。
fn parse_file_header(line: &str) -> Option<String> {
    let trimmed = line.trim();
    let upper = trimmed.to_ascii_uppercase();
    if !upper.starts_with("=== FILE:") {
        return None;
    }
    let rest = trimmed["=== FILE:".len()..].trim();
    let path = rest.trim_end_matches('=').trim();
    if path.is_empty() {
        None
    } else {
        Some(path.to_string())
    }
}

/// 去掉整体包裹的 Markdown 代码围栏（```toml ... ```）。
fn strip_code_fence(content: &str) -> String {
    let trimmed = content.trim();
    let Some(stripped) = trimmed.strip_prefix("```") else {
        return trimmed.to_string();
    };
    let without_first = stripped
        .split_once('\n')
        .map_or("", |(_lang, rest)| rest);
    without_first
        .trim_end()
        .strip_suffix("```")
        .unwrap_or(without_first)
        .trim_end()
        .to_string()
}

/// 全部校验（结构 + 依赖）。
///
/// 返回错误列表：空表示通过；非空时按「结构问题在前、依赖问题在后」排列，
/// 调用方（worker）把这些文案原样交给模型修复一次。
#[must_use]
pub fn validate_all(files: &[McpSourceFile]) -> Vec<String> {
    let mut errors = validate_structure(files);
    errors.extend(validate_dependencies(files));
    errors
}

/// 结构校验。
///
/// 规则（对应固定规范 1/2/4/6）：
/// - 标准三文件齐全且非空；
/// - `pyproject.toml` 含 `[project]`、`[project.scripts]`、`dependencies`；
/// - `main.py` 含 `main()`、`argparse`、`--transport`、`--port`、`@mcp.tool`；
/// - 每个工具函数的参数都用 `Annotated` + `Field` 标注；
/// - 连接参数（host/url/username/password/token）排在业务参数前面；
/// - 数值 / 布尔参数必须给默认值。
#[must_use]
pub fn validate_structure(files: &[McpSourceFile]) -> Vec<String> {
    let mut errors = Vec::new();

    for required in REQUIRED_FILES {
        match find(files, required) {
            None => errors.push(format!("缺少文件：{required}")),
            Some(file) if file.content.trim().is_empty() => {
                errors.push(format!("文件内容为空：{required}"));
            }
            Some(_) => {}
        }
    }

    if let Some(pyproject) = find(files, REQUIRED_PYPROJECT_FILE) {
        for (needle, message) in [
            ("[project]", "pyproject.toml 缺少 [project] 段"),
            (
                "[project.scripts]",
                "pyproject.toml 缺少 [project.scripts] 段",
            ),
            ("dependencies", "pyproject.toml 缺少 dependencies 声明"),
        ] {
            if !pyproject.content.contains(needle) {
                errors.push(message.to_string());
            }
        }
    }

    if let Some(entry) = find(files, REQUIRED_ENTRY_FILE) {
        for (needle, message) in [
            ("def main(", "main.py 缺少 main() 入口"),
            ("argparse", "main.py 未使用 argparse 解析 --transport / --port"),
            ("--transport", "main.py 未声明 --transport 参数"),
            ("--port", "main.py 未声明 --port 参数"),
        ] {
            if !entry.content.contains(needle) {
                errors.push(message.to_string());
            }
        }
        if !entry.content.contains("mcp.tool") {
            errors.push("main.py 未使用 @mcp.tool 声明工具".to_string());
        }
        errors.extend(check_tool_signatures(&entry.content));
    }

    errors
}

/// 按路径查找文件。
fn find<'a>(files: &'a [McpSourceFile], path: &str) -> Option<&'a McpSourceFile> {
    files.iter().find(|file| file.path == path)
}

/// 检查所有工具函数的签名（不含 `main`）。
fn check_tool_signatures(content: &str) -> Vec<String> {
    let mut errors = Vec::new();
    let mut search_from = 0usize;

    while let Some(offset) = content[search_from..].find("def ") {
        let start = search_from + offset;
        // 必须是行首（允许缩进），避免匹配到注释 / 字符串中的 "def "
        let line_start = content[..start].rfind('\n').map_or(0, |index| index + 1);
        if !content[line_start..start].trim().is_empty() {
            search_from = start + 4;
            continue;
        }

        let Some(open_offset) = content[start..].find('(') else {
            break;
        };
        let open = start + open_offset;

        // 括号深度归零处才是参数列表结束（Annotated[...] / Field(...) 内还有括号）
        let mut depth = 0i32;
        let mut close = None;
        for (index, ch) in content[open..].char_indices() {
            match ch {
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' => {
                    depth -= 1;
                    if depth == 0 {
                        close = Some(open + index);
                        break;
                    }
                }
                _ => {}
            }
        }
        let Some(close) = close else {
            break;
        };

        let header = content[start..open].trim().to_string();
        let inner = &content[open + 1..close];
        search_from = close + 1;

        if header == "def main" {
            continue;
        }

        let params = split_top_level(inner);
        let mut cleaned: Vec<(String, String)> = Vec::new();
        for param in params {
            let name = param_name(&param);
            if name.is_empty() || name == "self" || name == "cls" {
                continue;
            }
            cleaned.push((name, param));
        }
        if cleaned.is_empty() {
            continue;
        }

        for (name, segment) in &cleaned {
            if !segment.contains("Annotated") || !segment.contains("Field") {
                errors.push(format!("工具参数 {name} 缺少 Annotated + Field 说明"));
            }
            let lower = segment.to_ascii_lowercase();
            let needs_default = lower.contains("int") || lower.contains("bool");
            // 默认值可能写在 `Field(default=...)`，也可能写成语义尾部的 `= 10`；
            // 不能只看 `=`（`Field(description="x")` 里也有等号）。
            let after_annotation = segment
                .rfind(']')
                .map_or(segment.as_str(), |index| &segment[index + 1..]);
            let has_default = lower.contains("default") || after_annotation.contains('=');
            if needs_default && !has_default {
                errors.push(format!("数值 / 布尔参数 {name} 必须给默认值"));
            }
        }

        let first_connection = cleaned
            .iter()
            .position(|(name, _)| CONNECTION_PARAMS.contains(&name.as_str()));
        if let Some(connection_index) = first_connection {
            let first_business = cleaned
                .iter()
                .position(|(name, _)| !CONNECTION_PARAMS.contains(&name.as_str()));
            if let Some(business_index) = first_business {
                if business_index < connection_index {
                    errors.push(
                        "连接参数（host/url/username/password/token）必须排在业务参数前面"
                            .to_string(),
                    );
                }
            }
        }
    }

    errors
}

/// 按顶层逗号切分（忽略 `()` / `[]` / `{}` 内的逗号）。
fn split_top_level(text: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut current = String::new();

    for ch in text.chars() {
        match ch {
            '(' | '[' | '{' => {
                depth += 1;
                current.push(ch);
            }
            ')' | ']' | '}' => {
                depth -= 1;
                current.push(ch);
            }
            ',' if depth == 0 => {
                let part = current.trim();
                if !part.is_empty() {
                    parts.push(part.to_string());
                }
                current.clear();
            }
            _ => current.push(ch),
        }
    }

    let tail = current.trim();
    if !tail.is_empty() {
        parts.push(tail.to_string());
    }
    parts
}

/// 从参数片段取出参数名（去掉 `*` / `**`、类型注解与默认值）。
fn param_name(segment: &str) -> String {
    let trimmed = segment.trim().trim_start_matches(['*', ' ']);
    let end = trimmed.find([':', '=']).unwrap_or(trimmed.len());
    trimmed[..end].trim().to_ascii_lowercase()
}

/// 依赖校验。
///
/// 规则（对应固定规范 3/5）：
/// - `import` 的顶层包必须是标准库或白名单内；
/// - 白名单内的第三方库必须写进 `pyproject.toml` 的 `dependencies`。
#[must_use]
pub fn validate_dependencies(files: &[McpSourceFile]) -> Vec<String> {
    let Some(entry) = find(files, REQUIRED_ENTRY_FILE) else {
        return Vec::new();
    };
    let pyproject = find(files, REQUIRED_PYPROJECT_FILE)
        .map(|file| file.content.as_str())
        .unwrap_or_default();

    let mut errors = Vec::new();
    let mut checked: Vec<String> = Vec::new();

    for module in scan_imports(&entry.content) {
        if checked.contains(&module) {
            continue;
        }
        checked.push(module.clone());

        if is_stdlib(&module) {
            continue;
        }
        if !is_allowed_dependency(&module) {
            errors.push(format!("依赖不在白名单：{module}"));
            continue;
        }
        let package = dependency_name(&module);
        if !declared_in_pyproject(pyproject, package) {
            errors.push(format!(
                "依赖 {package} 未在 pyproject.toml 的 dependencies 中声明"
            ));
        }
    }

    errors
}

/// 扫描 `import x` / `from x import y`，返回顶层模块名（小写、去重前）。
fn scan_imports(content: &str) -> Vec<String> {
    let mut modules = Vec::new();

    for raw in content.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }

        if let Some(rest) = line.strip_prefix("import ") {
            for part in rest.split(',') {
                if let Some(module) = top_module(part) {
                    modules.push(module);
                }
            }
        } else if let Some(rest) = line.strip_prefix("from ") {
            let module_part = rest.split_whitespace().next().unwrap_or_default();
            if let Some(module) = top_module(module_part) {
                modules.push(module);
            }
        }
    }

    modules
}

/// 取顶层模块名（`os.path` → `os`，跳过相对导入）。
fn top_module(token: &str) -> Option<String> {
    let token = token.trim();
    if token.is_empty() || token.starts_with('.') {
        return None;
    }
    let name = token.split_whitespace().next()?;
    let name = name.split('.').next()?.trim();
    if name.is_empty() {
        None
    } else {
        Some(name.to_ascii_lowercase())
    }
}

/// `pyproject.toml` 是否声明了某个包（大小写 / `-` 与 `_` 归一）。
fn declared_in_pyproject(pyproject: &str, package: &str) -> bool {
    let haystack = pyproject.to_ascii_lowercase().replace('_', "-");
    let needle = package.to_ascii_lowercase().replace('_', "-");
    haystack.contains(&needle)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spec::REQUIRED_README_FILE;

    const DEFAULT_DEPS: &str = "\"fastmcp>=2.0\", \"pydantic>=2.0\"";

    const VALID_PARAMS: &str = r#"    host: Annotated[str, Field(description="Tower 地址")],
    token: Annotated[str, Field(description="访问令牌")],
    job_id: Annotated[str, Field(description="作业 ID")],
    limit: Annotated[int, Field(default=10, description="返回条数")] = 10,"#;

    fn pyproject_with(deps: &str) -> McpSourceFile {
        McpSourceFile::new(
            REQUIRED_PYPROJECT_FILE,
            format!(
                "[project]\nname = \"tower-mcp\"\nversion = \"0.1.0\"\ndependencies = [{deps}]\n\n[project.scripts]\ntower-mcp = \"main:main\"\n"
            ),
        )
    }

    fn main_with(params: &str, extra_imports: &str) -> McpSourceFile {
        McpSourceFile::new(
            REQUIRED_ENTRY_FILE,
            format!(
                r#"import json
import os
from typing import Annotated
from fastmcp import FastMCP
from pydantic import Field
{extra_imports}

mcp = FastMCP("tower-mcp")


@mcp.tool()
def get_job(
{params}
) -> str:
    """查询作业状态"""
    return json.dumps({{"ok": True}}, ensure_ascii=False)


def main() -> None:
    import argparse

    parser = argparse.ArgumentParser()
    parser.add_argument("--transport", default="streamable-http")
    parser.add_argument("--port", type=int, default=8100)
    args = parser.parse_args()
"#
            ),
        )
    }

    fn readme() -> McpSourceFile {
        McpSourceFile::new(REQUIRED_README_FILE, "# tower-mcp\n\n查询 Tower 作业状态。\n")
    }

    fn valid_files() -> Vec<McpSourceFile> {
        vec![
            pyproject_with(DEFAULT_DEPS),
            main_with(VALID_PARAMS, ""),
            readme(),
        ]
    }

    #[test]
    fn valid_generated_files_pass() {
        let errors = validate_all(&valid_files());
        assert!(errors.is_empty(), "合法产物不应报错，实际：{errors:?}");
    }

    #[test]
    fn missing_required_file_is_reported() {
        let mut files = valid_files();
        files.retain(|file| file.path != REQUIRED_README_FILE);
        let errors = validate_structure(&files);
        assert!(
            errors.iter().any(|error| error.contains("缺少文件：README.md")),
            "{errors:?}"
        );
    }

    #[test]
    fn missing_main_entry_is_reported() {
        let mut files = valid_files();
        files[1].content = files[1]
            .content
            .replace("def main() -> None:", "def entry() -> None:");
        let errors = validate_structure(&files);
        assert!(
            errors.iter().any(|error| error.contains("缺少 main() 入口")),
            "{errors:?}"
        );
    }

    #[test]
    fn parameter_without_annotated_is_reported() {
        let mut files = valid_files();
        files[1].content = files[1].content.replace(
            "job_id: Annotated[str, Field(description=\"作业 ID\")]",
            "job_id: str",
        );
        let errors = validate_structure(&files);
        assert!(
            errors
                .iter()
                .any(|error| error.contains("job_id") && error.contains("Annotated")),
            "{errors:?}"
        );
    }

    #[test]
    fn business_param_before_connection_is_reported() {
        let reordered = r#"    job_id: Annotated[str, Field(description="作业 ID")],
    host: Annotated[str, Field(description="Tower 地址")],
    token: Annotated[str, Field(description="访问令牌")],"#;
        let files = vec![
            pyproject_with(DEFAULT_DEPS),
            main_with(reordered, ""),
            readme(),
        ];
        let errors = validate_structure(&files);
        assert!(
            errors
                .iter()
                .any(|error| error.contains("必须排在业务参数前面")),
            "{errors:?}"
        );
    }

    #[test]
    fn int_without_default_is_reported() {
        let params = r#"    host: Annotated[str, Field(description="Tower 地址")],
    limit: Annotated[int, Field(description="返回条数")],"#;
        let files = vec![
            pyproject_with(DEFAULT_DEPS),
            main_with(params, ""),
            readme(),
        ];
        let errors = validate_structure(&files);
        assert!(
            errors
                .iter()
                .any(|error| error.contains("limit") && error.contains("必须给默认值")),
            "{errors:?}"
        );
    }

    #[test]
    fn disallowed_import_is_reported() {
        let files = vec![
            pyproject_with(DEFAULT_DEPS),
            main_with(VALID_PARAMS, "import boto3"),
            readme(),
        ];
        let errors = validate_dependencies(&files);
        assert!(
            errors.iter().any(|error| error.contains("boto3")),
            "{errors:?}"
        );
    }

    #[test]
    fn whitelisted_import_must_be_declared() {
        let files = vec![
            pyproject_with(DEFAULT_DEPS),
            main_with(VALID_PARAMS, "import paramiko"),
            readme(),
        ];
        let errors = validate_dependencies(&files);
        assert!(
            errors
                .iter()
                .any(|error| error.contains("paramiko") && error.contains("未在 pyproject.toml")),
            "{errors:?}"
        );
    }

    #[test]
    fn stdlib_and_relative_imports_are_ignored() {
        let files = vec![
            pyproject_with(DEFAULT_DEPS),
            main_with(VALID_PARAMS, "import os.path\nfrom .local import helper"),
            readme(),
        ];
        let errors = validate_dependencies(&files);
        assert!(
            errors.is_empty(),
            "标准库 / 相对导入不应报错，实际：{errors:?}"
        );
    }

    #[test]
    fn parses_generated_files_and_strips_fences() {
        let output = "以下是生成结果：\n\
                      === FILE: pyproject.toml ===\n\
                      ```toml\n\
                      [project]\n\
                      name = \"demo\"\n\
                      ```\n\
                      === FILE: main.py ===\n\
                      ```python\n\
                      print('ok')\n\
                      ```\n\
                      === FILE: README.md ===\n\
                      # demo\n";
        let files = parse_generated_files(output);
        assert_eq!(files.len(), 3, "应解析出三个文件：{files:?}");
        assert_eq!(files[0].path, "pyproject.toml");
        assert!(files[0].content.starts_with("[project]"));
        assert!(!files[0].content.contains("```"), "必须剥离代码围栏");
        assert_eq!(files[1].path, "main.py");
        assert_eq!(files[2].path, "README.md");
    }

    #[test]
    fn ignores_text_before_first_header() {
        let files = parse_generated_files("说明文字\n没有文件段落\n");
        assert!(files.is_empty());
    }
}



