//! 固定规范：生成器唯一允许的「怎么写」。
//!
//! 这份规范由后端硬编码，前端只做只读展示；用户只能补充「写什么」（业务功能、
//! 工具清单、字段含义、返回格式）。每条规则都对应一次真实故障（见设计文档 §9.4）。

/// 标准入口文件（`python -m` 与 `[project.scripts]` 的落点）。
pub const REQUIRED_ENTRY_FILE: &str = "main.py";
/// 依赖与入口声明文件。
pub const REQUIRED_PYPROJECT_FILE: &str = "pyproject.toml";
/// 使用说明文件。
pub const REQUIRED_README_FILE: &str = "README.md";

/// 标准目录仅三文件。
pub const REQUIRED_FILES: [&str; 3] = [
    REQUIRED_PYPROJECT_FILE,
    REQUIRED_ENTRY_FILE,
    REQUIRED_README_FILE,
];

/// 固定规范（顺序即展示顺序，后端校验逐条对应）。
pub const SPEC_RULES: [&str; 6] = [
    "参数必须用 Annotated + Field 写中文说明",
    "连接参数排在业务参数前面：host、url、username、password、token",
    "地址、账号、密码通过环境变量读取，工具说明不写兜底话术",
    "数值 / 布尔参数必须给默认值，避免空值崩溃",
    "依赖优先标准库与 fastmcp，第三方库走白名单并写进 pyproject",
    "返回统一 JSON，工具默认只读",
];

/// 必须排在最前面的连接参数。
pub const CONNECTION_PARAMS: [&str; 5] = ["host", "url", "username", "password", "token"];

/// 第三方依赖白名单（import 名）。
///
/// 白名单内的库必须同时在 `pyproject.toml` 的 `dependencies` 中声明；
/// 白名单外的 import 直接被依赖校验拦截。新增条目需在 PR 中说明理由。
pub const ALLOWED_THIRD_PARTY_DEPS: [&str; 8] = [
    "fastmcp",
    "httpx",
    "jinja2",
    "paramiko",
    "pydantic",
    "pyyaml",
    "requests",
    "rich",
];

/// import 名与 PyPI 包名不一致的白名单别名。
pub const DEP_IMPORT_ALIASES: [(&str, &str); 1] = [("yaml", "pyyaml")];

/// 常用标准库（放行，无需写进 `pyproject.toml`）。
pub const STDLIB_MODULES: &[&str] = &[
    "__future__",
    "abc",
    "argparse",
    "array",
    "ast",
    "asyncio",
    "base64",
    "binascii",
    "bisect",
    "calendar",
    "codecs",
    "collections",
    "concurrent",
    "contextlib",
    "copy",
    "csv",
    "dataclasses",
    "datetime",
    "decimal",
    "difflib",
    "email",
    "enum",
    "errno",
    "fnmatch",
    "fractions",
    "functools",
    "getpass",
    "gettext",
    "glob",
    "gzip",
    "hashlib",
    "heapq",
    "hmac",
    "http",
    "importlib",
    "inspect",
    "io",
    "itertools",
    "json",
    "logging",
    "lzma",
    "math",
    "mimetypes",
    "multiprocessing",
    "operator",
    "os",
    "pathlib",
    "pkgutil",
    "platform",
    "pprint",
    "queue",
    "random",
    "re",
    "secrets",
    "select",
    "shutil",
    "signal",
    "socket",
    "sqlite3",
    "ssl",
    "stat",
    "statistics",
    "string",
    "struct",
    "subprocess",
    "sys",
    "tarfile",
    "tempfile",
    "textwrap",
    "threading",
    "time",
    "traceback",
    "types",
    "typing",
    "urllib",
    "uuid",
    "warnings",
    "xml",
    "zipfile",
    "zlib",
];

/// 是否为标准库模块（放行，无需写进 `pyproject.toml`）。
#[must_use]
pub fn is_stdlib(module: &str) -> bool {
    STDLIB_MODULES.contains(&module)
}

/// import 名 → PyPI 包名（`yaml` → `pyyaml`），其余原样返回。
#[must_use]
pub fn dependency_name(module: &str) -> &str {
    DEP_IMPORT_ALIASES
        .iter()
        .find(|(import_name, _)| *import_name == module)
        .map_or(module, |(_, package)| *package)
}

/// 是否允许的依赖（标准库，或白名单内且已映射到包名）。
#[must_use]
pub fn is_allowed_dependency(module: &str) -> bool {
    is_stdlib(module) || ALLOWED_THIRD_PARTY_DEPS.contains(&dependency_name(module))
}

/// 生成器提示词（固定规范 + 用户补充）。
///
/// 输出格式用 `=== FILE: <path> ===` 分隔，P3 的解析器按此切分文件；
/// 改动这里必须同步 `validate`（结构校验依赖同一套文件名）。
#[must_use]
pub fn build_generate_prompt(service_name: &str, port: u16, requirement: &str) -> String {
    let rules = SPEC_RULES
        .iter()
        .enumerate()
        .map(|(index, rule)| format!("{}. {rule}", index + 1))
        .collect::<Vec<_>>()
        .join("\n");

    format!(
        "你是 MCP Server 代码生成器，只输出文件内容，不输出任何解释。\n\
         \n\
         服务名：{service_name}\n\
         监听端口：{port}\n\
         业务需求：\n\
         {requirement}\n\
         \n\
         固定规范（必须逐条满足，违反任意一条都会被平台校验拦截）：\n\
         {rules}\n\
         \n\
         工程结构（只允许以下三个文件，不得新增）：\n\
         - pyproject.toml\n\
         - main.py\n\
         - README.md\n\
         \n\
         实现要求：\n\
         - main.py 创建 fastmcp 的 FastMCP 实例，工具用 @mcp.tool 装饰器声明；\n\
         - main() 使用 argparse 解析 --transport（stdio / streamable-http，默认 streamable-http）与 --port（默认 {port}）；\n\
         - 地址、账号、密码从环境变量读取，缺少时在调用内显式报错；\n\
         - 工具返回 JSON 字符串（json.dumps(..., ensure_ascii=False)）；\n\
         - 工具默认只读，不得修改远端状态。\n\
         \n\
         输出格式（严格按此分隔，不要使用其他标题）：\n\
         === FILE: pyproject.toml ===\n\
         <文件内容>\n\
         === FILE: main.py ===\n\
         <文件内容>\n\
         === FILE: README.md ===\n\
         <文件内容>\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stdlib_and_whitelist_are_recognized() {
        assert!(is_stdlib("json"));
        assert!(is_stdlib("pathlib"));
        assert!(!is_stdlib("fastmcp"));

        assert_eq!(dependency_name("yaml"), "pyyaml");
        assert_eq!(dependency_name("requests"), "requests");

        assert!(is_allowed_dependency("json"), "标准库必须放行");
        assert!(is_allowed_dependency("fastmcp"));
        assert!(is_allowed_dependency("yaml"), "yaml 应映射到 pyyaml 白名单");
        assert!(!is_allowed_dependency("boto3"), "白名单外必须拦截");
    }

    #[test]
    fn prompt_contains_every_rule_and_user_input() {
        let prompt = build_generate_prompt("tower-mcp", 8130, "查询 Tower 作业状态");
        for rule in SPEC_RULES {
            assert!(prompt.contains(rule), "提示词必须包含规范：{rule}");
        }
        assert!(prompt.contains("tower-mcp"));
        assert!(prompt.contains("8130"));
        assert!(prompt.contains("查询 Tower 作业状态"));
        assert!(prompt.contains("Annotated"));
        assert!(prompt.contains("=== FILE: main.py ==="));
    }

    #[test]
    fn prompt_declares_exactly_three_files() {
        let prompt = build_generate_prompt("demo", 8100, "demo");
        assert!(REQUIRED_FILES.iter().all(|file| prompt.contains(*file)));
        assert_eq!(REQUIRED_FILES.len(), 3);
    }
}

