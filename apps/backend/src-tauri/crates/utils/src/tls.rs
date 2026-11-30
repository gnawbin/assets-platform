//! 进程级 rustls `CryptoProvider` 安装
//!
//! # 为什么必须显式安装
//!
//! rustls 0.23 在「依赖图里同时启用多个 provider feature」时**拒绝自动判定**默认 provider，
//! 任何未显式安装 provider 的 `ClientConfig::builder()` 都会 panic：
//!
//! ```text
//! Could not automatically determine the process-level CryptoProvider from Rustls crate features.
//! Call CryptoProvider::install_default() before this point to select a provider manually,
//! or make sure exactly one of the 'aws-lc-rs' and 'ring' features is enabled.
//! ```
//!
//! 本仓库的实际情况（2026-11-30 排查）：
//! - 工作区 `rustls` 固定为 `ring`（kube / bollard / sqlx / tonic / aws-smithy 同源）；
//! - 但 `reqwest 0.13` 的 `rustls` feature 会额外启用 `rustls/aws-lc-rs`；
//! - 两者叠加后首次构造 `reqwest::Client`（LLM 调用 / 文档解析 / sandbox / 更新检查）
//!   就在 worker 线程 panic。
//!
//! 现已把工作区 `reqwest` 改为 `rustls-no-provider`、`jsonwebtoken` 改为 `rust_crypto`，
//! `aws-lc-rs` 已从依赖图彻底移除（rustls 的唯一 provider = ring）；各二进制入口仍
//! **必须在任何 TLS 使用之前**调用本函数：
//! - `assets-server`（`crates/server`）
//! - `assets-gateway`（`crates/gateway`）
//! - 桌面 `run()`（`apps/backend/src-tauri/src/lib.rs`）
//! - `agent-runner`（沙箱侧不依赖 utils，直接调 `rustls`，见其 `main.rs` 注释）

use std::sync::Once;

static INSTALL: Once = Once::new();

/// 安装 `ring` 作为进程级 `CryptoProvider`（幂等）
///
/// 若进程内已有其他组件先安装了 provider，则保留先到的那个，不 panic。
pub fn install_rustls_crypto_provider() {
    INSTALL.call_once(|| {
        // `Err` 表示已被其他方安装（或并发 race 输掉），忽略即可——
        // rustls 的语义是「进程内最多成功安装一次」。
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 安装后必须能构建 `ClientConfig`（这正是双 provider 时 panic 的调用点）
    #[test]
    fn client_config_builds_after_install() {
        install_rustls_crypto_provider();
        // 只验证 provider 解析链路，不建立任何连接
        let _ = rustls::ClientConfig::builder();
    }

    /// 重复调用必须幂等（多个入口 / 多次初始化都不应 panic）
    #[test]
    fn install_is_idempotent() {
        install_rustls_crypto_provider();
        install_rustls_crypto_provider();
        assert!(rustls::crypto::CryptoProvider::get_default().is_some());
    }
}
