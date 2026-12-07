//! 运维采集：Docker / Swarm / Kubernetes **只读**连接器
//!
//! 本 crate 是《IT资产与运维排查一体化系统落地方案》§3 采集发现引擎的连接层：
//! 只负责把远端资源归一化成 [`model::ResourceRecord`]，不做落库、不做调度、
//! 不做启停（对账器 / 调度器 / 操作器见后续迭代）。
//!
//! # 特性开关（默认全关，避免拖慢 Tauri 主构建）
//! - `docker`：[`connector::docker::DockerConnector`]，bollard 实现，覆盖单机 Docker 与 Swarm；
//! - `k8s`：[`connector::k8s::K8sConnector`]，kube-rs 实现，只走 `APIServer`。
//!
//! ```bash
//! cargo test -p ops --features docker,k8s
//! RUST_LOG=ops=debug cargo run -p ops --example ops_probe --features docker,k8s
//! ```
//!
//! # 只读纪律（方案 §6）
//! 连接器只调用 ping / version / list / get 类接口：不 exec、不启停、不删除；
//! 不直连 K8s 节点的 `docker.sock`；`ConfigMap` / `Secret` 只取元数据，绝不取内容。
//!
//! 容器日志 / 性能同样是 **GET** 语义，因此留在本 crate（终端 exec 属写操作，见
//! `docs/运维采集模块/容器日志、性能与终端实施方案.md` §0.1）：
//! - Docker：`GET /containers/{id}/logs`（[`probe::ContainerLogsRequest`]）、
//!   `GET /containers/{id}/stats`（[`probe::ContainerStats`]）；
//! - K8s：`GET .../pods/{pod}/log`（[`k8s_probe::PodLogsRequest`]）、
//!   `metrics.k8s.io/v1beta1` 的 `PodMetrics`（[`k8s_probe::PodMetrics`]，
//!   集群需安装 metrics-server）。
//!
//! 日志正文只随响应返回，**不落库、不进 tracing**；性能数值在本 crate 内完成换算，
//! 前端不再二次计算。
//!
//! # 加密 provider
//! `rustls` 的 `CryptoProvider` 全仓统一为 `ring`（kube 的 `ring` feature 与 bollard
//! `ssl` 内部一致）。**但 feature 统一不等于进程内已安装**：各二进制入口
//! （`assets-server` / `assets-gateway` / 桌面 `run()` / `agent-runner`）都必须在
//! 任何 TLS 使用之前调用 `utils::tls::install_rustls_crypto_provider()`
//! （`agent-runner` 直接调 `rustls`）。否则一旦依赖图里出现 `rustls/aws-lc-rs`，
//! 首次构造 TLS 客户端就会因
//! "Could not automatically determine the process-level CryptoProvider" 而 panic。
//!
//! # 安全约定
//! 连接凭证（Token、客户端证书、kubeconfig）只在本 crate 内使用，既不 `Debug`
//! 打印也不落日志；[`connector::AuthKind`] 的 `Debug` 实现已对敏感字段做掩码。

pub mod connector;
pub mod error;
pub mod model;
pub mod serde_util;

#[cfg(feature = "docker")]
pub mod probe;
#[cfg(feature = "k8s")]
pub mod k8s_probe;

pub use connector::{
    AuthKind, ConnectionConfig, ConnectionHealth, ConnectionTier, Connector, ConnectorRegistry,
};
pub use error::{FailureClass, OpsError, OpsResult};
pub use model::{
    CategoryScope, Provider, ResourceKey, ResourceKind, ResourceRecord, ResourceSnapshot,
    ResourceStatus,
};

#[cfg(feature = "docker")]
pub use probe::{
    ContainerLogLine, ContainerLogs, ContainerLogsRequest, ContainerStats, LogStream,
};
#[cfg(feature = "k8s")]
pub use k8s_probe::{ContainerMetrics, PodLogs, PodLogsRequest, PodMetrics};
