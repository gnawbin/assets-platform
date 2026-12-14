//! 图形远程桌面（VNC / RDP）的通道侧契约
//!
//! 归属：[`docs/运维终端/远程桌面（RDP+VNC）实施方案.md`](../../../../../docs/运维终端/远程桌面（RDP+VNC）实施方案.md)
//!
//! 本 crate 只做三件事：**目标准入校验**、**建连**、**探活**。
//! 它**不**做协议解析、**不**做字节泵（泵在 `crates/api/src/desktop_relay.rs`）、
//! **不**做会话与审计（在 `crates/service/src/desktop_service.rs`）。
//!
//! 依赖方向：`remote-desktop` ← `service` ← `api`；本 crate 不反向依赖任何业务 crate。

mod allowlist;
mod error;
mod probe;
mod spec;

pub use allowlist::{Cidr, DEFAULT_CIDRS, DEFAULT_PORTS, HostAllowlist};
pub use error::{DesktopError, Result};
pub use probe::{RDP_CONNECT_REQUEST, connect, probe};
pub use spec::{DesktopProtocol, DesktopTargetSpec, ProbeReport, RelayLimits};
