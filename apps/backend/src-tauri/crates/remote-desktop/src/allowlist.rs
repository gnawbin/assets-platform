//! 目标地址准入：网段白名单 + 端口白名单 + 「校验即连接」的解析
//!
//! 三条硬规则（实施方案 §2 D5）：
//! 1. `resolve()` 返回的 `SocketAddr` **必须**直接喂给 `TcpStream::connect`，
//!    否则白名单可以被 DNS 二次解析绕过（DNS rebinding）；
//! 2. 拒绝 unspecified / multicast / loopback —— 平台后端与目标机永远不是同一台；
//! 3. CIDR 匹配手写实现，不为一条掩码比较引入 `ipnet`（保持零第三方依赖）。

use std::fmt;
use std::net::{IpAddr, SocketAddr};

use tokio::net::lookup_host;

use crate::error::{DesktopError, Result};

/// 默认允许网段（RFC1918 私网）
pub const DEFAULT_CIDRS: &str = "10.0.0.0/8,172.16.0.0/12,192.168.0.0/16";
/// 默认允许端口（VNC / VNC-1 / RDP）
pub const DEFAULT_PORTS: &str = "5900,5901,3389";

/// 一条 CIDR 网段
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cidr {
    /// 网段基址
    base: IpAddr,
    /// 前缀长度
    prefix: u8,
}

impl Cidr {
    /// 解析 `10.0.0.0/8` / `::1/128`
    pub fn parse(raw: &str) -> Result<Self> {
        let text = raw.trim();
        let (ip_text, prefix_text) = text
            .split_once('/')
            .ok_or_else(|| DesktopError::InvalidCidr(text.to_string()))?;
        let base: IpAddr = ip_text
            .trim()
            .parse()
            .map_err(|_| DesktopError::InvalidCidr(text.to_string()))?;
        let prefix: u8 = prefix_text
            .trim()
            .parse()
            .map_err(|_| DesktopError::InvalidCidr(text.to_string()))?;
        let max = match base {
            IpAddr::V4(_) => 32,
            IpAddr::V6(_) => 128,
        };
        if prefix > max {
            return Err(DesktopError::InvalidCidr(text.to_string()));
        }
        Ok(Self { base, prefix })
    }

    /// 是否包含给定 IP（v4 与 v6 不互相匹配）
    #[must_use]
    pub fn contains(&self, ip: IpAddr) -> bool {
        match (self.base, ip) {
            (IpAddr::V4(base), IpAddr::V4(ip)) => {
                same_prefix_v4(u32::from(base), u32::from(ip), self.prefix)
            }
            (IpAddr::V6(base), IpAddr::V6(ip)) => {
                same_prefix_v6(base.octets(), ip.octets(), self.prefix)
            }
            _ => false,
        }
    }
}

impl fmt::Display for Cidr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.base, self.prefix)
    }
}

/// v4 前缀比较
fn same_prefix_v4(base: u32, ip: u32, prefix: u8) -> bool {
    if prefix == 0 {
        return true;
    }
    let mask = u32::MAX << (32 - u32::from(prefix));
    (base & mask) == (ip & mask)
}

/// v6 前缀比较（按整字节 + 余数位两段）
fn same_prefix_v6(base: [u8; 16], ip: [u8; 16], prefix: u8) -> bool {
    let full = usize::from(prefix / 8);
    let rem = prefix % 8;
    if base[..full] != ip[..full] {
        return false;
    }
    if rem == 0 {
        return true;
    }
    let mask = 0xffu8 << (8 - rem);
    (base[full] & mask) == (ip[full] & mask)
}
/// 目标准入规则
#[derive(Debug, Clone)]
pub struct HostAllowlist {
    cidrs: Vec<Cidr>,
    ports: Vec<u16>,
}

impl HostAllowlist {
    /// 直接构造（单测 / 显式配置用）
    #[must_use]
    pub fn new(cidrs: Vec<Cidr>, ports: Vec<u16>) -> Self {
        Self { cidrs, ports }
    }

    /// 从环境变量读取：`DESKTOP_ALLOWED_CIDRS` / `DESKTOP_ALLOWED_PORTS`
    pub fn from_env() -> Result<Self> {
        let cidr_text = std::env::var("DESKTOP_ALLOWED_CIDRS")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_CIDRS.to_string());
        let mut cidrs = Vec::new();
        for item in cidr_text.split(',') {
            if item.trim().is_empty() {
                continue;
            }
            cidrs.push(Cidr::parse(item)?);
        }

        let port_text = std::env::var("DESKTOP_ALLOWED_PORTS")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_PORTS.to_string());
        let mut ports = Vec::new();
        for item in port_text.split(',') {
            let item = item.trim();
            if item.is_empty() {
                continue;
            }
            let port: u16 = item
                .parse()
                .map_err(|_| DesktopError::InvalidPortList(item.to_string()))?;
            ports.push(port);
        }
        Ok(Self { cidrs, ports })
    }

    /// IP 是否准入（先排除 unspecified / multicast / loopback，再匹配网段）
    #[must_use]
    pub fn allows_ip(&self, ip: IpAddr) -> bool {
        if ip.is_unspecified() || ip.is_multicast() || ip.is_loopback() {
            return false;
        }
        self.cidrs.iter().any(|cidr| cidr.contains(ip))
    }

    /// 端口是否准入
    #[must_use]
    pub fn allows_port(&self, port: u16) -> bool {
        self.ports.contains(&port)
    }

    /// 解析 + 校验，返回**直连用**的地址（不要再用 host 二次解析）
    pub async fn resolve(&self, host: &str, port: u16) -> Result<SocketAddr> {
        let host = host.trim();
        if host.is_empty() {
            return Err(DesktopError::EmptyHost);
        }
        if !self.allows_port(port) {
            return Err(DesktopError::Denied(format!(
                "端口 {port} 不在允许端口白名单内（当前：{}）",
                self.port_list_label()
            )));
        }
        let addrs = lookup_host((host, port))
            .await
            .map_err(|source| DesktopError::Resolve {
                host: host.to_string(),
                source,
            })?;
        let mut rejected: Option<SocketAddr> = None;
        for addr in addrs {
            if self.allows_ip(addr.ip()) {
                return Ok(addr);
            }
            rejected = Some(addr);
        }
        match rejected {
            Some(addr) => Err(DesktopError::Denied(format!(
                "{addr} 不在允许网段内（当前：{}）",
                self.cidr_list_label()
            ))),
            None => Err(DesktopError::NoAddress(host.to_string())),
        }
    }

    /// 网段列表展示串
    fn cidr_list_label(&self) -> String {
        self.cidrs
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(",")
    }

    /// 端口列表展示串
    fn port_list_label(&self) -> String {
        self.ports
            .iter()
            .map(u16::to_string)
            .collect::<Vec<_>>()
            .join(",")
    }
}

#[cfg(test)]
mod tests {
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

    use super::{Cidr, DEFAULT_CIDRS, HostAllowlist};

    fn ip(value: &str) -> IpAddr {
        value.parse().expect("测试 IP 必须可解析")
    }

    fn default_allowlist() -> HostAllowlist {
        let cidrs = DEFAULT_CIDRS
            .split(',')
            .map(|item| Cidr::parse(item).expect("默认网段必须可解析"))
            .collect();
        HostAllowlist::new(cidrs, vec![5900, 5901, 3389])
    }

    #[test]
    fn cidr_v4_boundaries() {
        let cidr = Cidr::parse("10.0.0.0/8").unwrap();
        assert!(cidr.contains(ip("10.0.0.1")));
        assert!(cidr.contains(ip("10.255.255.255")));
        assert!(!cidr.contains(ip("11.0.0.0")));
        assert!(!cidr.contains(ip("9.255.255.255")));

        let host16 = Cidr::parse("192.168.0.0/16").unwrap();
        assert!(host16.contains(ip("192.168.1.7")));
        assert!(!host16.contains(ip("192.169.0.1")));

        let slash32 = Cidr::parse("172.16.0.9/32").unwrap();
        assert!(slash32.contains(ip("172.16.0.9")));
        assert!(!slash32.contains(ip("172.16.0.10")));

        let slash0 = Cidr::parse("0.0.0.0/0").unwrap();
        assert!(slash0.contains(ip("8.8.8.8")));
    }

    #[test]
    fn cidr_v6_boundaries() {
        let cidr = Cidr::parse("fd00::/8").unwrap();
        assert!(cidr.contains(ip("fd00::1")));
        assert!(!cidr.contains(ip("fe80::1")));
        // v4 与 v6 不互相匹配
        assert!(!cidr.contains(ip("10.0.0.1")));
    }

    #[test]
    fn cidr_parse_rejects_garbage() {
        assert!(Cidr::parse("10.0.0.0").is_err());
        assert!(Cidr::parse("10.0.0.0/33").is_err());
        assert!(Cidr::parse("::1/129").is_err());
        assert!(Cidr::parse("abc/8").is_err());
    }

    #[test]
    fn allowlist_rejects_loopback_multicast_unspecified() {
        let allow = default_allowlist();
        assert!(!allow.allows_ip(IpAddr::V4(Ipv4Addr::LOCALHOST)));
        assert!(!allow.allows_ip(ip("224.0.0.1")));
        assert!(!allow.allows_ip(IpAddr::V4(Ipv4Addr::UNSPECIFIED)));
        assert!(!allow.allows_ip(IpAddr::V6(Ipv6Addr::LOCALHOST)));

        // 即使把回环写进白名单也不放行（第 2 条硬规则优先）
        let loopback_only =
            HostAllowlist::new(vec![Cidr::parse("127.0.0.0/8").unwrap()], vec![3389]);
        assert!(!loopback_only.allows_ip(ip("127.0.0.1")));
    }

    #[test]
    fn allowlist_ports_and_cidr() {
        let allow = default_allowlist();
        assert!(allow.allows_port(3389));
        assert!(allow.allows_port(5900));
        assert!(!allow.allows_port(22));
        assert!(allow.allows_ip(ip("10.20.1.31")));
        assert!(!allow.allows_ip(ip("8.8.8.8")));
    }

    #[tokio::test]
    async fn resolve_rejects_port_outside_whitelist() {
        let allow = default_allowlist();
        let err = allow.resolve("10.20.1.31", 22).await.unwrap_err();
        assert!(err.to_string().contains("端口 22"), "{err}");
    }

    #[tokio::test]
    async fn resolve_rejects_empty_host() {
        let allow = default_allowlist();
        let err = allow.resolve("   ", 3389).await.unwrap_err();
        assert!(err.to_string().contains("为空"), "{err}");
    }

    #[tokio::test]
    async fn resolve_accepts_private_ip_literal() {
        let allow = default_allowlist();
        let addr = allow.resolve("10.20.1.31", 3389).await.unwrap();
        assert_eq!(addr.ip(), ip("10.20.1.31"));
        assert_eq!(addr.port(), 3389);
    }
}

