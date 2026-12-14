//! SFTP 下载一次性票据
//!
//! 浏览器原生下载（`<a download>` / `window.open`）带不了 `Authorization` 头，
//! 因此采用「先 Bearer 换票据、再带票据拉流」：票据是 `uuid v4`（122 bit 随机）、
//! **单次消费**、绑定 `user_id + target_id + schema + path`，默认 60 秒过期。
//!
//! 与 `ssh_ticket` 的差异：
//! - 终端票据绑定 `session_id`，下载票据绑定 `target_id`（复用给别的主机会被拒）；
//! - 下载路由**没有 auth 中间件**，租户 schema 必须随票据一起带走，
//!   否则审计会落到 `public`（见 `sftp_service::finalize_file_op`）。

use std::sync::OnceLock;
use std::time::{Duration, Instant};

use dashmap::DashMap;

/// 默认票据有效期（秒）
const DEFAULT_TTL_SECS: u64 = 60;

/// 票据内容（消费后交给下载 handler）
#[derive(Debug, Clone)]
pub struct DownloadTicket {
    /// 发起下载的用户
    pub user_id: i64,
    /// 目标主机 id（与 URL 里的 `{id}` 必须一致）
    pub target_id: i64,
    /// 租户 schema（下载路由无 auth 中间件，必须显式还原）
    pub schema: String,
    /// 文件绝对路径
    pub path: String,
    /// 客户端 IP（用于审计）
    pub client_ip: Option<String>,
}

/// 票据条目
struct Entry {
    ticket: DownloadTicket,
    expires_at: Instant,
}

/// 进程内票据存储
pub struct DownloadTicketStore {
    inner: DashMap<String, Entry>,
}

impl DownloadTicketStore {
    /// 新建空存储
    #[must_use]
    pub fn new() -> Self {
        Self {
            inner: DashMap::new(),
        }
    }

    /// 票据有效期（秒，`SSH_SFTP_DOWNLOAD_TICKET_TTL_SECS` 可覆盖）
    #[must_use]
    pub fn ttl_secs() -> u64 {
        std::env::var("SSH_SFTP_DOWNLOAD_TICKET_TTL_SECS")
            .ok()
            .and_then(|value| value.trim().parse::<u64>().ok())
            .filter(|value| *value > 0)
            .unwrap_or(DEFAULT_TTL_SECS)
    }

    /// 签发票据，返回 `(票据, 有效期秒数)`
    pub fn issue(&self, ticket: DownloadTicket) -> (String, u64) {
        let ttl = Self::ttl_secs();
        let token = self.issue_with_ttl(ticket, Duration::from_secs(ttl));
        (token, ttl)
    }

    /// 单次消费：返回票据内容；不存在 / 已过期 / 主机不匹配一律 `None`
    #[must_use]
    pub fn consume(&self, token: &str, target_id: i64) -> Option<DownloadTicket> {
        let (_, entry) = self.inner.remove(token)?;
        if entry.expires_at <= Instant::now() || entry.ticket.target_id != target_id {
            return None;
        }
        Some(entry.ticket)
    }

    /// 当前票据数量（自检 / 单测用）
    #[must_use]
    pub fn len(&self) -> usize {
        self.inner.len()
    }

    /// 是否没有票据
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    /// 指定 TTL 签发（便于单测过期分支）
    fn issue_with_ttl(&self, ticket: DownloadTicket, ttl: Duration) -> String {
        let now = Instant::now();
        self.inner.retain(|_, entry| entry.expires_at > now);
        let token = uuid::Uuid::new_v4().to_string();
        self.inner.insert(
            token.clone(),
            Entry {
                ticket,
                expires_at: now + ttl,
            },
        );
        token
    }
}

impl Default for DownloadTicketStore {
    fn default() -> Self {
        Self::new()
    }
}

/// 进程级票据存储（api 层 SFTP 路由共用一个实例）
pub fn store() -> &'static DownloadTicketStore {
    static STORE: OnceLock<DownloadTicketStore> = OnceLock::new();
    STORE.get_or_init(DownloadTicketStore::new)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ticket(target_id: i64, user_id: i64) -> DownloadTicket {
        DownloadTicket {
            user_id,
            target_id,
            schema: "tenant_a".to_string(),
            path: "/opt/app/a.txt".to_string(),
            client_ip: Some("10.0.0.1".to_string()),
        }
    }

    #[test]
    fn ticket_is_single_use() {
        let store = DownloadTicketStore::new();
        let (token, ttl) = store.issue(ticket(1, 7));
        assert!(ttl > 0);
        let consumed = store.consume(&token, 1).expect("首次消费成功");
        assert_eq!(consumed.user_id, 7);
        assert_eq!(consumed.schema, "tenant_a");
        assert!(store.consume(&token, 1).is_none());
        assert!(store.is_empty());
    }

    #[test]
    fn ticket_is_bound_to_target() {
        let store = DownloadTicketStore::new();
        let (token, _) = store.issue(ticket(1, 7));
        // 主机不匹配：消费失败且票据被移除（不可重放）
        assert!(store.consume(&token, 2).is_none());
        assert!(store.consume(&token, 1).is_none());
    }

    #[test]
    fn expired_ticket_is_rejected() {
        let store = DownloadTicketStore::new();
        let token = store.issue_with_ttl(ticket(1, 7), Duration::from_secs(0));
        assert!(store.consume(&token, 1).is_none());
    }

    #[test]
    fn unknown_ticket_is_rejected() {
        let store = DownloadTicketStore::new();
        assert!(store.consume("not-a-ticket", 1).is_none());
    }

    #[test]
    fn expired_tickets_are_pruned_on_issue() {
        let store = DownloadTicketStore::new();
        let _ = store.issue_with_ttl(ticket(1, 7), Duration::from_secs(0));
        let _ = store.issue(ticket(2, 7));
        assert_eq!(store.len(), 1);
    }
}
