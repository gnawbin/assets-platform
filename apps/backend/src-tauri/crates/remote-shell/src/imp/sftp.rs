//! SFTP 子系统实现（russh 通道 + `russh-sftp` 客户端）
//!
//! 与 [`super::open`] 的区别：SFTP 不开 PTY / 不起 shell，只申请 `sftp` 子系统，
//! 然后把通道转成字节流交给 [`SftpSession`] 做协议收发。
//!
//! 三条约束：
//! 1. **一请求一连接**：本模块不缓存连接，`SftpClient` 用完 `close()` 即断开（方案 §2 D1）；
//! 2. **握手 / 认证 / 指纹校验与终端完全同源**：直接复用 `super::connect` + `super::authenticate`；
//! 3. **`Handle` 必须活到会话结束**：`channel.into_stream()` 只接管通道，传输任务仍由
//!    `Handle` 驱动，因此 [`SftpClient`] 同时持有两者，`close()` 时才 `disconnect`。

use std::io::{self, SeekFrom};
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context, Poll};

use russh::client::Handle;
use russh::Disconnect;
use russh_sftp::client::SftpSession;
use russh_sftp::client::error::Error as SftpError;
use russh_sftp::client::fs::File;
use russh_sftp::protocol::{FileAttributes, OpenFlags, StatusCode};
use tokio::io::{AsyncRead, AsyncSeekExt, AsyncWrite, ReadBuf};
use tracing::{debug, warn};

use super::{CapturingHandler, Connection, authenticate, connect};
use crate::error::{SftpFailure, SshError};
use crate::sftp::{
    MAX_LIST_ENTRIES, SftpEntry, SftpFsStat, SftpKind, SftpListing, file_name_of, join_path,
    parent_path, sort_entries,
};
use crate::spec::{HostKeyInfo, SshTargetSpec};

/// SFTP RPC 默认应答超时（秒）：`set_timeout` 的单位是秒
const DEFAULT_RPC_TIMEOUT_SECS: u64 = 20;

fn rpc_timeout_secs() -> u64 {
    std::env::var("SSH_SFTP_RPC_TIMEOUT_SECS")
        .ok()
        .and_then(|value| value.trim().parse::<u64>().ok())
        .filter(|value| *value > 0)
        .unwrap_or(DEFAULT_RPC_TIMEOUT_SECS)
}

/// 已建立的 SFTP 连接（一次性使用，用完 `close()`）
pub struct SftpClient {
    /// 传输层句柄：`into_stream()` 后仍由它驱动事件循环，drop 即断链
    handle: Mutex<Option<Handle<CapturingHandler>>>,
    session: Arc<SftpSession>,
    host_key: HostKeyInfo,
}

impl SftpClient {
    /// 本次连接握手时记录的主机密钥指纹（供上层审计 / 展示）
    #[must_use]
    pub fn host_key(&self) -> &HostKeyInfo {
        &self.host_key
    }

    /// 规范化路径（`realpath`）：相对路径 / 符号链接都会被解析成绝对路径
    ///
    /// # Errors
    ///
    /// 远端路径不存在（`SftpFailure::NotFound`）、权限不足、连接中断。
    pub async fn realpath(&self, path: &str) -> Result<String, SshError> {
        let resolved = self
            .session
            .canonicalize(path.to_string())
            .await
            .map_err(map_error)?;
        Ok(resolved)
    }

    /// 列出目录（目录优先 + 名称不区分大小写排序，超过 `limit` 置 `truncated`）
    ///
    /// # Errors
    ///
    /// 同 [`Self::realpath`]；目标不是目录时远端返回 Failure。
    pub async fn list_dir(&self, path: &str, limit: usize) -> Result<SftpListing, SshError> {
        let resolved = self.realpath(path).await?;
        let limit = limit.clamp(1, MAX_LIST_ENTRIES);
        let mut entries = Vec::new();
        let mut truncated = false;
        let read_dir = self
            .session
            .read_dir(resolved.clone())
            .await
            .map_err(map_error)?;
        for entry in read_dir {
            let name = entry.file_name();
            if name == "." || name == ".." {
                continue;
            }
            if entries.len() >= limit {
                truncated = true;
                break;
            }
            let attrs = entry.metadata();
            entries.push(entry_of(&join_path(&resolved, &name), &name, &attrs));
        }
        sort_entries(&mut entries);
        let fs = self.fs_stat(&resolved).await;
        Ok(SftpListing {
            path: resolved.clone(),
            parent: parent_path(&resolved),
            entries,
            truncated,
            fs,
        })
    }

    /// 取单个路径的属性（`follow = true` 跟随符号链接）
    ///
    /// # Errors
    ///
    /// 路径不存在 / 权限不足 / 连接中断。
    pub async fn stat(&self, path: &str, follow: bool) -> Result<SftpEntry, SshError> {
        let attrs = if follow {
            self.session.metadata(path.to_string()).await
        } else {
            self.session.symlink_metadata(path.to_string()).await
        }
        .map_err(map_error)?;
        Ok(entry_of(path, &file_name_of(path), &attrs))
    }

    /// 新建目录（父目录必须存在）
    ///
    /// # Errors
    ///
    /// 已存在 / 父目录不存在 / 权限不足。
    pub async fn create_dir(&self, path: &str) -> Result<(), SshError> {
        self.session
            .create_dir(path.to_string())
            .await
            .map_err(map_error)
    }

    /// 重命名 / 移动：优先 `posix-rename@openssh.com`（原子覆盖），不支持则退普通 rename
    ///
    /// # Errors
    ///
    /// 源不存在 / 目标父目录不存在 / 权限不足。
    pub async fn rename(&self, from: &str, to: &str) -> Result<(), SshError> {
        match self
            .session
            .posix_rename(from.to_string(), to.to_string())
            .await
        {
            Ok(true) => Ok(()),
            Ok(false) => {
                debug!(from, to, "远端不支持 posix-rename，降级为普通 rename");
                self.session
                    .rename(from.to_string(), to.to_string())
                    .await
                    .map_err(map_error)
            }
            Err(err) => Err(map_error(err)),
        }
    }

    /// 删除普通文件
    ///
    /// # Errors
    ///
    /// 不存在 / 是目录（远端 Failure）/ 权限不足。
    pub async fn remove_file(&self, path: &str) -> Result<(), SshError> {
        self.session
            .remove_file(path.to_string())
            .await
            .map_err(map_error)
    }

    /// 删除空目录（非空时远端返回 Failure，上层映射 409）
    ///
    /// # Errors
    ///
    /// 不存在 / 非空 / 权限不足。
    pub async fn remove_dir(&self, path: &str) -> Result<(), SshError> {
        self.session
            .remove_dir(path.to_string())
            .await
            .map_err(map_error)
    }

    /// 远端文件系统容量（`statvfs@openssh.com` 扩展；不支持时返回 `None`）
    ///
    /// 这是「锦上添花」信息：任何失败都只记日志，不影响列表本身。
    pub async fn fs_stat(&self, path: &str) -> Option<SftpFsStat> {
        match self.session.fs_info(path.to_string()).await {
            Ok(Some(info)) => {
                let unit = if info.fragment_size > 0 {
                    info.fragment_size
                } else {
                    info.block_size
                };
                let total_bytes = unit.saturating_mul(info.blocks);
                let free_bytes = unit.saturating_mul(info.blocks_free);
                let available_bytes = unit.saturating_mul(info.blocks_avail).min(free_bytes);
                Some(SftpFsStat {
                    total_bytes,
                    used_bytes: total_bytes.saturating_sub(free_bytes),
                    available_bytes,
                })
            }
            Ok(None) => None,
            Err(err) => {
                debug!(path, error = %err, "读取远端文件系统容量失败（非致命）");
                None
            }
        }
    }

    /// 打开只读流（`offset > 0` 用于将来的断点续传）
    ///
    /// # Errors
    ///
    /// 路径不存在 / 权限不足 / 定位失败 / 连接中断。
    pub async fn open_read(
        self: &Arc<Self>,
        path: &str,
        offset: u64,
    ) -> Result<SftpReadStream, SshError> {
        let mut file = self
            .session
            .open(path.to_string())
            .await
            .map_err(map_error)?;
        if offset > 0 {
            file.seek(SeekFrom::Start(offset)).await.map_err(|err| {
                SshError::Sftp(SftpFailure::Other(format!("定位读游标失败：{err}")))
            })?;
        }
        Ok(SftpReadStream {
            _client: Arc::clone(self),
            file,
        })
    }

    /// 打开写入流（`truncate = true` 覆盖；`offset > 0` 用于续传）
    ///
    /// # Errors
    ///
    /// 父目录不存在 / 权限不足 / 定位失败 / 连接中断。
    pub async fn open_write(
        self: &Arc<Self>,
        path: &str,
        offset: u64,
        truncate: bool,
    ) -> Result<SftpWriteStream, SshError> {
        let mut flags = OpenFlags::WRITE | OpenFlags::CREATE;
        if truncate {
            flags |= OpenFlags::TRUNCATE;
        }
        let mut file = self
            .session
            .open_with_flags(path.to_string(), flags)
            .await
            .map_err(map_error)?;
        if offset > 0 && !truncate {
            file.seek(SeekFrom::Start(offset)).await.map_err(|err| {
                SshError::Sftp(SftpFailure::Other(format!("定位写游标失败：{err}")))
            })?;
        }
        Ok(SftpWriteStream {
            _client: Arc::clone(self),
            file: Some(file),
        })
    }

    /// 关闭会话并断开连接（幂等；错误只记日志，不抛给上层）
    ///
    /// 取 `&self` 而非 `self`：service 层用 `Arc<SftpClient>` 共享给读写流，
    /// 关闭时机由调用方决定，句柄本身在 `Mutex` 里被 `take()` 掉。
    pub async fn close(&self) {
        if let Err(err) = self.session.close().await {
            debug!(error = %err, "关闭 SFTP 会话时收到错误（忽略）");
        }
        let handle = self
            .handle
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(handle) = handle {
            if let Err(err) = handle
                .disconnect(Disconnect::ByApplication, "sftp closed", "en")
                .await
            {
                debug!(error = %err, "断开 SFTP 连接时收到错误（忽略）");
            }
        }
    }
}

/// 认证 + 申请 `sftp` 子系统
pub(crate) async fn open(spec: &SshTargetSpec) -> Result<SftpClient, SshError> {
    let Connection { mut handle, host_key } = connect(spec).await?;
    authenticate(&mut handle, spec).await?;

    let channel = handle
        .channel_open_session()
        .await
        .map_err(|error| SshError::Rejected(format!("打开会话通道失败：{error}")))?;
    channel.request_subsystem(true, "sftp").await.map_err(|error| {
        SshError::Sftp(SftpFailure::Unsupported(format!(
            "远端拒绝启动 sftp 子系统（请检查目标机 sshd 的 `Subsystem sftp` 配置）：{error}"
        )))
    })?;

    let session = SftpSession::new(channel.into_stream())
        .await
        .map_err(map_error)?;
    session.set_timeout(rpc_timeout_secs());
    debug!(
        host_key = %host_key.fingerprint,
        rpc_timeout_secs = rpc_timeout_secs(),
        "SFTP 会话已建立"
    );

    Ok(SftpClient {
        handle: Mutex::new(Some(handle)),
        session: Arc::new(session),
        host_key,
    })
}

/// 只读流（`AsyncRead`）；持有 client 保证底层会话不被提前 drop
pub struct SftpReadStream {
    /// 仅用于延长 `SftpClient` 生命周期
    _client: Arc<SftpClient>,
    file: File,
}

impl AsyncRead for SftpReadStream {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().file).poll_read(cx, buf)
    }
}

/// 写入流（`AsyncWrite` + 显式 `finish` / `abort`）
///
/// `finish()` 会 `fsync`（远端支持时）并等待 close 应答；
/// `abort()` 直接丢弃句柄（远端关闭文件，临时文件由调用方删除）。
pub struct SftpWriteStream {
    /// 仅用于延长 `SftpClient` 生命周期
    _client: Arc<SftpClient>,
    file: Option<File>,
}

impl SftpWriteStream {
    /// 落盘 + 关闭：成功后远端文件内容已可用
    ///
    /// # Errors
    ///
    /// 写入失败（前序 `write_all` 未报错的场景）、`fsync` 失败、close 被拒。
    pub async fn finish(mut self) -> Result<(), SshError> {
        let Some(file) = self.file.take() else {
            return Ok(());
        };
        file.sync_all().await.map_err(map_error)?;
        file.close()
            .await
            .map_err(|err| SshError::Sftp(SftpFailure::Other(format!("关闭远端文件失败：{err}"))))
    }

    /// 放弃写入（丢弃句柄即触发远端 close，不等待应答）
    pub fn abort(mut self) {
        drop(self.file.take());
    }
}

impl AsyncWrite for SftpWriteStream {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        let this = self.get_mut();
        match this.file.as_mut() {
            Some(file) => Pin::new(file).poll_write(cx, buf),
            None => Poll::Ready(Err(io::Error::other("写入流已关闭"))),
        }
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        match this.file.as_mut() {
            Some(file) => Pin::new(file).poll_flush(cx),
            None => Poll::Ready(Ok(())),
        }
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        match this.file.as_mut() {
            Some(file) => Pin::new(file).poll_shutdown(cx),
            None => Poll::Ready(Ok(())),
        }
    }
}

/// 远端属性 → 传输层条目（`nlink` 在 SFTP v3 里不存在，恒为 `None`）
fn entry_of(path: &str, name: &str, attrs: &FileAttributes) -> SftpEntry {
    SftpEntry {
        name: name.to_string(),
        path: path.to_string(),
        kind: kind_of(attrs),
        size: attrs.len(),
        mode: attrs.permissions.map(|mode| mode & 0o7777),
        nlink: None,
        uid: attrs.uid,
        gid: attrs.gid,
        owner: attrs.user.clone(),
        group: attrs.group.clone(),
        modified_ms: attrs.mtime.map(|secs| i64::from(secs).saturating_mul(1000)),
    }
}

fn kind_of(attrs: &FileAttributes) -> SftpKind {
    if attrs.is_dir() {
        SftpKind::Dir
    } else if attrs.is_symlink() {
        SftpKind::Symlink
    } else if attrs.is_regular() {
        SftpKind::File
    } else {
        SftpKind::Other
    }
}

/// `russh-sftp` 错误 → 传输层错误（上层只需按 [`SftpFailure`] 映射 HTTP 状态码）
fn map_error(error: SftpError) -> SshError {
    let failure = match error {
        SftpError::Status(status) => {
            let message = status.error_message.trim().to_string();
            match status.status_code {
                StatusCode::NoSuchFile => SftpFailure::NotFound(non_empty(message, "远端路径不存在")),
                StatusCode::PermissionDenied => {
                    SftpFailure::PermissionDenied(non_empty(message, "远端拒绝访问（权限不足）"))
                }
                StatusCode::OpUnsupported => {
                    SftpFailure::Unsupported(non_empty(message, "远端 SFTP 不支持该操作"))
                }
                StatusCode::NoConnection | StatusCode::ConnectionLost => {
                    SftpFailure::ConnectionLost(non_empty(message, "SFTP 连接已断开"))
                }
                _ => SftpFailure::Other(non_empty(message, "远端返回失败状态")),
            }
        }
        SftpError::Timeout => SftpFailure::Timeout("远端 SFTP 响应超时".to_string()),
        other => SftpFailure::Other(other.to_string()),
    };
    if matches!(failure, SftpFailure::ConnectionLost(_)) {
        warn!(error = %failure, "SFTP 连接中断");
    }
    SshError::Sftp(failure)
}

fn non_empty(message: String, fallback: &str) -> String {
    if message.is_empty() {
        fallback.to_string()
    } else {
        message
    }
}
