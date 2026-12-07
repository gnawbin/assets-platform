//! `sftp` feature 关闭时的占位实现
//!
//! 只为让本 crate 在「无网络 / 不编译 russh-sftp」的环境下仍可 `cargo check`：
//! 所有方法返回 [`SshError::Disabled`]，上层（service）据此映射 503。
//! 真正的实现见 `imp/sftp.rs`。

use crate::error::SshError;
use crate::sftp::{SftpEntry, SftpFsStat, SftpListing};
use crate::spec::HostKeyInfo;

fn disabled() -> SshError {
    SshError::Disabled
}

/// SFTP 连接（占位：永远构造不出来）
pub struct SftpClient {
    _private: (),
}

impl SftpClient {
    /// 占位：`sftp` feature 关闭时 `SftpClient` 无法被构造，故直接 panic
    ///
    /// 保留该方法只为与 `imp/sftp.rs` 的实现保持同一份公开 API。
    #[must_use]
    pub fn host_key(&self) -> &HostKeyInfo {
        unreachable!("sftp feature 未启用：SftpClient 不可被构造")
    }

    /// 占位：恒返回 [`SshError::Disabled`]
    ///
    /// # Errors
    ///
    /// 恒返回 [`SshError::Disabled`]。
    pub async fn realpath(&self, _path: &str) -> Result<String, SshError> {
        Err(disabled())
    }

    /// 占位：恒返回 [`SshError::Disabled`]
    ///
    /// # Errors
    ///
    /// 恒返回 [`SshError::Disabled`]。
    pub async fn list_dir(&self, _path: &str, _limit: usize) -> Result<SftpListing, SshError> {
        Err(disabled())
    }

    /// 占位：恒返回 [`SshError::Disabled`]
    ///
    /// # Errors
    ///
    /// 恒返回 [`SshError::Disabled`]。
    pub async fn stat(&self, _path: &str, _follow: bool) -> Result<SftpEntry, SshError> {
        Err(disabled())
    }

    /// 占位：恒返回 [`SshError::Disabled`]
    ///
    /// # Errors
    ///
    /// 恒返回 [`SshError::Disabled`]。
    pub async fn create_dir(&self, _path: &str) -> Result<(), SshError> {
        Err(disabled())
    }

    /// 占位：恒返回 [`SshError::Disabled`]
    ///
    /// # Errors
    ///
    /// 恒返回 [`SshError::Disabled`]。
    pub async fn rename(&self, _from: &str, _to: &str) -> Result<(), SshError> {
        Err(disabled())
    }

    /// 占位：恒返回 [`SshError::Disabled`]
    ///
    /// # Errors
    ///
    /// 恒返回 [`SshError::Disabled`]。
    pub async fn remove_file(&self, _path: &str) -> Result<(), SshError> {
        Err(disabled())
    }

    /// 占位：恒返回 [`SshError::Disabled`]
    ///
    /// # Errors
    ///
    /// 恒返回 [`SshError::Disabled`]。
    pub async fn remove_dir(&self, _path: &str) -> Result<(), SshError> {
        Err(disabled())
    }

    /// 占位：恒返回 `None`
    pub async fn fs_stat(&self, _path: &str) -> Option<SftpFsStat> {
        None
    }

    /// 占位：恒返回 [`SshError::Disabled`]
    ///
    /// # Errors
    ///
    /// 恒返回 [`SshError::Disabled`]。
    pub async fn open_read(
        self: &std::sync::Arc<Self>,
        _path: &str,
        _offset: u64,
    ) -> Result<SftpReadStream, SshError> {
        Err(disabled())
    }

    /// 占位：恒返回 [`SshError::Disabled`]
    ///
    /// # Errors
    ///
    /// 恒返回 [`SshError::Disabled`]。
    pub async fn open_write(
        self: &std::sync::Arc<Self>,
        _path: &str,
        _offset: u64,
        _truncate: bool,
    ) -> Result<SftpWriteStream, SshError> {
        Err(disabled())
    }

    /// 占位：无连接可关
    pub async fn close(&self) {}
}

/// 只读流（占位：`sftp` 关闭时永远不会被构造）
pub struct SftpReadStream {
    _private: (),
}

/// 写入流（占位：`sftp` 关闭时永远不会被构造）
pub struct SftpWriteStream {
    _private: (),
}

impl SftpWriteStream {
    /// 占位：恒返回 [`SshError::Disabled`]
    ///
    /// # Errors
    ///
    /// 恒返回 [`SshError::Disabled`]。
    pub async fn finish(self) -> Result<(), SshError> {
        Err(disabled())
    }

    /// 占位：无句柄可放弃
    pub fn abort(self) {}
}
