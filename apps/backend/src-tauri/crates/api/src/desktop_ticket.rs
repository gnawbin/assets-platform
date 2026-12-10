//! 远程桌面 WebSocket 一次性票据
//!
//! 与 `ssh_ticket` 同一套范式，只多绑两个字段（目标 + 协议）：
//! 浏览器 WebSocket 无法携带 `Authorization` 头，因此采用「先 Bearer 换票据、
//! 再带票据升级 WS」：票据是 `uuid v4`（122 bit 随机）、**单次消费**、
//! 绑定 `session_id + user_id + target_id + protocol`、默认 60 秒过期，
//! 绝不把 JWT 放进 URL（避免日志 / 历史泄露）。
//!
//! 票据只存在于进程内，与实施方案 §10.5 的单实例 / sticky 约束一致。

use std::sync::OnceLock;
use std::time::{Duration, Instant};

use dashmap::DashMap;

/// 默认票据有效期（秒）
const DEFAULT_TICKET_TTL_SECS: u64 = 60;

/// 票据条目
struct Ticket {
    user_id: i64,
    target_id: i64,
    protocol: String,
    expires_at: Instant,
}

/// 票据消费结果
#[derive(Debug, Clone)]
pub struct TicketClaim {
    /// 发起会话的用户
    pub user_id: i64,
    /// 目标 id（与会话行逐字比对）
    pub target_id: i64,
    /// 协议（vnc / rdp）
    pub protocol: String,
}

/// 进程内票据存储
pub struct TicketStore {
    inner: DashMap<String, Ticket>,
}

impl TicketStore {
    /// 新建空存储
    #[must_use]
    pub fn new() -> Self {
        Self {
            inner: DashMap::new(),
        }
    }

    /// 票据有效期（秒，`DESKTOP_TICKET_TTL_SECS` 可覆盖）
    #[must_use]
    pub fn ttl_secs() -> u64 {
        std::env::var("DESKTOP_TICKET_TTL_SECS")
            .ok()
            .and_then(|value| value.trim().parse::<u64>().ok())
            .filter(|value| *value > 0)
            .unwrap_or(DEFAULT_TICKET_TTL_SECS)
    }

    /// 签发票据，返回 `(票据, 有效期秒数)`
    ///
    /// 顺带清理已过期条目，避免长期运行后 DashMap 里堆积垃圾。
    pub fn issue(&self, user_id: i64, session_id: i64, target_id: i64, protocol: &str) -> (String, u64) {
        let ttl = Self::ttl_secs();
        let ticket = self.issue_with_ttl(
            user_id,
            session_id,
            target_id,
            protocol,
            Duration::from_secs(ttl),
        );
        (ticket, ttl)
    }

    /// 单次消费：返回票据绑定的 `user_id + target_id + protocol`；
    /// 票据不存在 / 已过期 / `session_id` 不匹配一律 `None`
    #[must_use]
    pub fn consume(&self, ticket: &str, session_id: i64) -> Option<TicketClaim> {
        let key = format!("{session_id}:{ticket}");
        let (_, entry) = self.inner.remove(&key)?;
        if entry.expires_at <= Instant::now() {
            return None;
        }
        Some(TicketClaim {
            user_id: entry.user_id,
            target_id: entry.target_id,
            protocol: entry.protocol,
        })
    }

    /// 当前票据数（单测 / 观测用）
    #[must_use]
    pub fn len(&self) -> usize {
        self.inner.len()
    }

    /// 是否没有票据
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    /// 指定 TTL 签发（便于单测过期分支），返回票据串
    fn issue_with_ttl(
        &self,
        user_id: i64,
        session_id: i64,
        target_id: i64,
        protocol: &str,
        ttl: Duration,
    ) -> String {
        // 顺带清理过期条目
        let now = Instant::now();
        self.inner.retain(|_, item| item.expires_at > now);

        let ticket = uuid::Uuid::new_v4().to_string();
        // session_id 通过前缀绑定，避免与 target/protocol 一起做哈希键
        let key = format!("{session_id}:{ticket}");
        self.inner.insert(
            key,
            Ticket {
                user_id,
                target_id,
                protocol: protocol.to_string(),
                expires_at: now + ttl,
            },
        );
        ticket
    }

}

impl Default for TicketStore {
    fn default() -> Self {
        Self::new()
    }
}

/// 进程级单例
pub fn store() -> &'static TicketStore {
    static STORE: OnceLock<TicketStore> = OnceLock::new();
    STORE.get_or_init(TicketStore::new)
}

#[cfg(test)]
mod tests {
    use super::TicketStore;

    #[test]
    fn issue_then_consume_once() {
        let store = TicketStore::new();
        let (ticket, ttl) = store.issue(7, 100, 200, "vnc");
        assert_eq!(ttl, TicketStore::ttl_secs());

        let claim = store.consume(&ticket, 100).expect("首次消费应成功");
        assert_eq!(claim.user_id, 7);
        assert_eq!(claim.target_id, 200);
        assert_eq!(claim.protocol, "vnc");

        // 单次消费：第二次必须失败
        assert!(store.consume(&ticket, 100).is_none());
        assert!(store.is_empty());
    }

    #[test]
    fn session_mismatch_is_rejected() {
        let store = TicketStore::new();
        let (ticket, _) = store.issue(7, 100, 200, "rdp");
        // 用另一个 session 去消费，票据不应被消耗成功
        assert!(store.consume(&ticket, 101).is_none());
        // 原 session 仍然可用（因为 key 前缀不同，没被误删）
        assert!(store.consume(&ticket, 100).is_some());
    }

    #[test]
    fn unknown_ticket_is_rejected() {
        let store = TicketStore::new();
        assert!(store.consume("no-such-ticket", 1).is_none());
        assert!(store.is_empty());
    }

    #[test]
    fn ttl_env_override_is_positive_only() {
        // 只验证返回值为正数（环境变量在不同机器上可能不同）
        assert!(TicketStore::ttl_secs() > 0);
    }
}
