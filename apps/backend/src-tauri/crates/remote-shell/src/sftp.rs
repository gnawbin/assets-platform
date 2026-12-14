//! SFTP 传输层的数据类型与 feature 分派
//!
//! 与 [`crate::spec`] 同一思路：**本文件在 `sftp` feature 关闭时也要能编译**，
//! 因此不引用 `russh` / `russh_sftp` 的任何类型；具体实现放在
//! `imp/sftp.rs`（feature 开启）与 `sftp/disabled.rs`（feature 关闭）两处，
//! 对外只暴露同一套 `SftpClient` 接口。
//!
//! 路径安全性说明：SFTP 的越权边界在**远端 sshd 的 OS 权限**，
//! 本层只做「非法输入 / 误删」防护（NUL、控制字符、`..`），不做目录沙箱。

/// 目录列表默认条目上限（防一次 readdir 把大目录全量拉回打爆内存）
pub const MAX_LIST_ENTRIES: usize = 2000;
/// 路径长度上限（SFTP 协议本身无限制，这里防误传超长串）
pub const MAX_PATH_BYTES: usize = 4096;

#[cfg(feature = "sftp")]
pub use crate::imp::sftp::{SftpClient, SftpReadStream, SftpWriteStream};

#[cfg(not(feature = "sftp"))]
mod disabled;
#[cfg(not(feature = "sftp"))]
pub use self::disabled::{SftpClient, SftpReadStream, SftpWriteStream};

/// 远端目录项类型（不直接暴露 `russh_sftp` 的 `FileType`）
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SftpKind {
    /// 普通文件
    #[default]
    File,
    /// 目录
    Dir,
    /// 符号链接
    Symlink,
    /// 设备 / FIFO / Socket 等其它类型
    Other,
}

impl SftpKind {
    /// 稳定编码（与前端 `SftpEntry.kind` 一致）
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::File => "file",
            Self::Dir => "dir",
            Self::Symlink => "symlink",
            Self::Other => "other",
        }
    }

    /// 是否目录
    #[must_use]
    pub fn is_dir(self) -> bool {
        matches!(self, Self::Dir)
    }
}

/// 远端文件 / 目录的属性（`stat` / `lstat` 结果）
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SftpEntry {
    /// 名称（不含父目录；根目录为空串）
    pub name: String,
    /// 绝对路径（已由列表接口拼好，前端直接回传）
    pub path: String,
    /// 类型
    pub kind: SftpKind,
    /// 大小（字节；目录取元数据里的值，通常为 0 或块大小）
    pub size: u64,
    /// 权限位（`st_mode & 0o7777`，不含文件类型位）
    pub mode: Option<u32>,
    /// 硬链接数
    pub nlink: Option<u32>,
    /// 属主 uid / gid
    pub uid: Option<u32>,
    pub gid: Option<u32>,
    /// 属主 / 属组名（SFTP v3 无此字段，为 `None`；保留给 v6 扩展）
    pub owner: Option<String>,
    pub group: Option<String>,
    /// 修改时间（epoch 毫秒）
    pub modified_ms: Option<i64>,
}

/// 目录列表结果
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SftpListing {
    /// 规范化后的目录绝对路径（`realpath` 结果）
    pub path: String,
    /// 父目录（根目录为 `None`）
    pub parent: Option<String>,
    /// 条目（已排序：目录优先，再按名称不区分大小写）
    pub entries: Vec<SftpEntry>,
    /// 是否因条目上限被截断
    pub truncated: bool,
    /// 远端文件系统容量（`statvfs` 扩展不支持时为 `None`）
    pub fs: Option<SftpFsStat>,
}

/// 远端文件系统容量（`statvfs@openssh.com` 扩展）
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SftpFsStat {
    /// 总容量（字节）
    pub total_bytes: u64,
    /// 已用（字节）
    pub used_bytes: u64,
    /// 可用（字节）
    pub available_bytes: u64,
}

/// 拼路径：`/a/b` + `name` → `/a/b/name`（`base` 为 `/` 时不重复斜杠）
#[must_use]
pub fn join_path(base: &str, name: &str) -> String {
    let name = name.trim_start_matches('/');
    if base == "/" || base.is_empty() {
        format!("/{name}")
    } else {
        format!("{}/{name}", base.trim_end_matches('/'))
    }
}

/// 取父目录：`/a/b` → `Some("/a")`；`/a` → `Some("/")`；`/` / 空 → `None`
#[must_use]
pub fn parent_path(path: &str) -> Option<String> {
    let trimmed = path.trim_end_matches('/');
    if trimmed.is_empty() {
        return None;
    }
    match trimmed.rfind('/') {
        None => None,
        Some(0) => Some("/".to_string()),
        Some(index) => Some(trimmed[..index].to_string()),
    }
}

/// 取文件名（最后一段）：`/a/b.txt` → `b.txt`；`/` → 空串
#[must_use]
pub fn file_name_of(path: &str) -> String {
    let trimmed = path.trim_end_matches('/');
    match trimmed.rfind('/') {
        None => trimmed.to_string(),
        Some(index) => trimmed[index + 1..].to_string(),
    }
}

/// 目录列表排序：目录优先，其次按名称不区分大小写，最后按原名稳定
pub fn sort_entries(entries: &mut [SftpEntry]) {
    entries.sort_by(|left, right| {
        right
            .kind
            .is_dir()
            .cmp(&left.kind.is_dir())
            .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
            .then_with(|| left.name.cmp(&right.name))
    });
}

/// 目录项是否属于「点文件」（`.` / `..` / 以 `.` 开头）
#[must_use]
pub fn is_hidden_name(name: &str) -> bool {
    name.starts_with('.')
}

/// 比较两个条目是否等价（名称、类型、大小、修改时间、权限位均一致）
#[must_use]
pub fn same_entry(left: &SftpEntry, right: &SftpEntry) -> bool {
    left.name == right.name
        && left.kind == right.kind
        && left.size == right.size
        && left.modified_ms == right.modified_ms
        && left.mode == right.mode
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, kind: SftpKind) -> SftpEntry {
        SftpEntry {
            name: name.to_string(),
            path: format!("/tmp/{name}"),
            kind,
            ..SftpEntry::default()
        }
    }

    #[test]
    fn join_path_handles_root_and_trailing_slash() {
        assert_eq!(join_path("/", "a.txt"), "/a.txt");
        assert_eq!(join_path("", "a.txt"), "/a.txt");
        assert_eq!(join_path("/opt/app/", "a.txt"), "/opt/app/a.txt");
        assert_eq!(join_path("/opt/app", "/a.txt"), "/opt/app/a.txt");
    }

    #[test]
    fn parent_path_walks_up_to_root() {
        assert_eq!(parent_path("/opt/app/a.txt"), Some("/opt/app".to_string()));
        assert_eq!(parent_path("/opt"), Some("/".to_string()));
        assert_eq!(parent_path("/opt/"), Some("/".to_string()));
        assert_eq!(parent_path("/"), None);
        assert_eq!(parent_path(""), None);
    }

    #[test]
    fn file_name_of_extracts_last_segment() {
        assert_eq!(file_name_of("/opt/app/a.txt"), "a.txt");
        assert_eq!(file_name_of("/opt/app/"), "app");
        assert_eq!(file_name_of("/"), "");
        assert_eq!(file_name_of("a.txt"), "a.txt");
    }

    #[test]
    fn sort_puts_dirs_first_then_case_insensitive_name() {
        let mut entries = vec![
            entry("b.txt", SftpKind::File),
            entry("Zeta", SftpKind::Dir),
            entry("a.txt", SftpKind::File),
            entry("alpha", SftpKind::Dir),
        ];
        sort_entries(&mut entries);
        let names: Vec<&str> = entries.iter().map(|item| item.name.as_str()).collect();
        assert_eq!(names, ["alpha", "Zeta", "a.txt", "b.txt"]);
    }

    #[test]
    fn hidden_names_are_dot_prefixed() {
        assert!(is_hidden_name(".bashrc"));
        assert!(!is_hidden_name("bashrc"));
    }

    #[test]
    fn same_entry_compares_metadata() {
        let left = entry("a.txt", SftpKind::File);
        let mut right = left.clone();
        assert!(same_entry(&left, &right));
        right.size = 1;
        assert!(!same_entry(&left, &right));
    }
}

