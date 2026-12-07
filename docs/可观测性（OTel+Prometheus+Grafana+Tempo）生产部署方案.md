# 可观测性生产部署方案（OTel + Prometheus + Grafana + Tempo，K8s/Helm）

| 项 | 值 |
|---|---|
| 文档版本 | v1.0（设计稿；本轮**只产出文档**，`deploy/` 目录与代码改动留到下一轮） |
| 日期 | 2026-12-07 |
| 适用范围 | `apps/backend/src-tauri`（`assets-gateway` / `assets-server` / `agent-runner`）+ `apps/web`（浏览器 OTLP）+ K8s 集群 |
| 状态 | 待评审 |
| 关联文档 | `docs/业务网关（axum）多实例部署设计方案.md`（§0.1 第 9 条：`gw_*` 指标与 propagator 缺失，本文承接）、`docs/桌面与Web双形态部署指南.md`（§3.3.1 前端 OTel 注入）、`docs/知识库与知识图谱架构设计.md`（§六 导出与可视化）、`script/k8s/*.yaml`（现有运维 RBAC 命名空间约定） |

> 一句话：**浏览器与 Rust 都只往一个 OTel Collector 推 OTLP，Collector 把 trace 转 Tempo、把 metric 转成 Prometheus 可抓的端点，Grafana 读 Prometheus + Tempo 出大盘与告警。**
>
> 与「装个 chart 就完事」的关键差别在前置三条：① Rust 侧 `tracing` 到 OTel 的 Layer **目前根本没接**，修完之前 Tempo 里看不到任何 Rust span；② 应用**没有任何 metric**，Prometheus 里不会有 QPS/错误率/P99；③ `.env.toml` 的 `[otel]` 会**覆盖**容器环境变量，ConfigMap 照抄 `.env.example.toml` 会把 endpoint 写回 `localhost:4317` 且**不报错**。三条都在 §2 给了代码级证据，§9 给了改法。

---

## 0. 一页速读

1. **拓扑**：`浏览器 / Rust(assets-gateway, assets-server, agent-runner)` → **OTel Collector**（Deployment ×2，OTLP `4317` gRPC / `4318` HTTP / 自暴露指标 `8889`）→ **Tempo**（S3 存 trace）+ **Prometheus exporter**（`8889` 被 `kube-prometheus-stack` 抓取）→ **Grafana**（Prometheus + Tempo 数据源、大盘、告警）；Loki 为可选 P2（日志）。
2. **选型**：`kube-prometheus-stack`（Prometheus Operator，声明式 ServiceMonitor/PodMonitor，自带 node-exporter / kube-state-metrics / Alertmanager）+ `grafana/tempo`（**不要**再上独立 Jaeger 集群，`opentelemetry-jaeger` 已废弃；Tempo 自带 Jaeger 兼容查询层）+ `open-telemetry/opentelemetry-collector`（contrib 镜像）。
3. **命名空间**：`observability`（平台侧 `prod`、运维采集 `ops-platform` 之外新开一个，避免与应用 RBAC 交叉）。
4. **端口约定**：`8080` 是 `assets-gateway` 业务端口（`GATEWAY_PORT` 缺省值，见 `crates/gateway/src/config.rs:53`），探针 `GET /livez`（不查库）/`GET /readyz`（查库 + 通知通道 + draining，见 `crates/gateway/src/health.rs`）；Collector 不占 `8080`。
5. **采样**：P1 用 SDK 头部采样（`parentbased_traceidratio`，prod 从 `0.2` 起）；**tail sampling 必须两级**（agent → `loadbalancing`(traceID) → gateway 做 `tail_sampling`），单级多副本会把一条 trace 的 span 拆散到不同实例，得到"半条链路"。
6. **指标权威来源是应用侧原生 histogram**，`spanmetrics` 只作 service graph 辅助：从采样后的 trace 派生 QPS/P99 会被采样率放大误差。
7. **成本三闸**：Collector `memory_limiter`（第一）+ `batch`（最后）+ Tempo `block_retention`；Prometheus 用 `retentionSize` 兜底防打满；Grafana 侧禁掉 Collector 的 `metrics.level: detailed`（会把 Prometheus 撑爆）。
8. **浏览器**：静态导出产物靠 `<head>` 注入 `window.__OTEL_CONFIG__`（`apps/web/src/utils/telemetry.ts` 已实现），Collector 的 `cors.allowed_origins` 必须含页面 origin，否则浏览器静默失败、Collector 日志里**一条请求都没有**。
9. **工期**：S0（Rust 埋点修复，2–3d）→ S1（栈落地 + 验收，2d）→ S2（大盘/告警/SSE 指标，2–3d）→ S3（tail sampling / 可选 Loki，2–3d），合计约 8–11 人日。

### 0.1 三个必须在 S0 修复的问题

| # | 问题 | 证据 | 后果 | 修法 |
|---|---|---|---|---|
| 1 | `tracing` 的 span 不会变成 OTel span | `crates/utils/src/logging.rs:229-278`（`init_otel`）只做了 `opentelemetry::global::set_tracer_provider`，注释称"tracing-opentelemetry 会自动拾取"；全仓 `findstr tracing_opentelemetry` **0 命中**（依赖在 `crates/utils/Cargo.toml:25` 声明了却从未使用） | Tempo 里**没有** `assets-gateway` 的任何链路，`#[instrument]` 白加 | `tracing_subscriber::reload::Layer::new(None::<OpenTelemetryLayer<..>>)` 占位，`init_otel()` 里 `handle.modify(\|l\| *l = Some(tracing_opentelemetry::layer().with_tracer(tracer)))`（Tauri 场景运行时晚于 subscriber 初始化，只能 reload，不能重建） |
| 2 | 没有任何应用指标 | 同文件只有 `SdkTracerProvider` / `SdkLoggerProvider`，无 `SdkMeterProvider`；`crates/gateway/src/router.rs:65` 只有 `TraceLayer::new_for_http()` | Prometheus 无 QPS/错误率/P99，只能拿采样后的 span 反推 | 加 `SdkMeterProvider` + `PeriodicReader`（`opentelemetry-otlp` 的 `metrics` feature 已开，**不需要新依赖**）+ axum 中间件记 `http.server.request.duration` |
| 3 | `.env.toml` 覆盖容器环境变量 | `crates/bootstrap/src/config.rs:84-96`：`format!("{}_{}", section.to_uppercase(), key.to_uppercase())` 后无条件 `set_var`；`crates/gateway/src/main.rs:32` 的 `load_env_toml()` **早于** `:33` 的 `init_otel()` | ConfigMap 里若有 `[otel] exporter_otlp_endpoint = "http://localhost:4317"`，K8s 注入的 `OTEL_EXPORTER_OTLP_ENDPOINT` 被覆盖成 localhost → trace 全丢、也不报错 | ConfigMap **删掉 `[otel]` 段**，或模板渲染成 collector 的 svc 地址（见 §8.2） |

### 0.2 实施阶段一览

| 阶段 | 内容 | 出口条件 |
|---|---|---|
| **S0** | `crates/{utils,gateway}` 埋点修复：reload Layer、`SdkMeterProvider`、propagator、HTTP 中间件、SSE 仪表、sqlx 连接池 observable gauge | 本地 `docker compose up -d otel-collector` 后，Collector 输出里出现 `service.name=assets-gateway` 的 span 与 metric；`cargo test -p utils -p gateway` 零漂移 |
| **S1** | `observability` 命名空间：kube-prometheus-stack → Tempo → Collector → 规则/大盘；应用注入 `OTEL_*`（ConfigMap 里残留 `[otel]` 段视为未完成） | `up{job="otel-collector"}==1`；`count(http_server_request_duration_seconds_count) > 0`；Grafana Explore 能按 `service.name=assets-gateway` 查到 trace |
| **S2** | 3 张大盘 + 8 条告警 + SSE/连接池指标 + 基数治理（route 白名单） | 告警能真实触发一次并恢复（人为注入 5xx / 停掉 Tempo） |
| **S3** | tail sampling（两级）、可选 Loki、长期存储（Thanos/对象存储）、Grafana SSO | 采样率降到 10% 仍能抓到全部错误链路；trace→log 跳转可用 |

> 若只想先让"栈跑起来"，S0 可与 S1 并行；但**验收必须包含 S1 的第二条**（有业务指标），否则等于装了个空管道。

---

## 1. 背景、目标与边界

### 1.1 背景

- 平台已有两套入口共用业务实现：桌面 Tauri（`crates/server`）与多实例网关（`crates/gateway`，bin `assets-gateway`），业务路由都由 `api::build_router` 提供（`crates/gateway/src/router.rs:26`）。
- 前端是 `next build` 静态导出，OTel 由**浏览器**直接 OTLP/HTTP 上报（`apps/web/src/utils/telemetry.ts`）；后端 OTLP/gRPC 上报（`crates/utils/src/logging.rs`）。开发态已有 collector（`docker-compose.yml` + `otel-collector-config.yaml`，仅 stdout/file）。
- `docs/知识库与知识图谱架构设计.md` §六 已定方向：`Trace → Jaeger/Tempo`、`Metrics → Prometheus + Grafana`、`Logs → Loki`；本文把它落到 K8s/Helm 的具体取值。
- `docs/业务网关（axum）多实例部署设计方案.md` §0.1 第 9 条列了网关可观测欠账：**`set_text_map_propagator` 缺失、`gw_*` 指标缺失**。§9 是这两项的落地设计。

### 1.2 目标

| # | 目标 | 判定标准（可执行） |
|---|---|---|
| G1 | 一条请求能从浏览器追到 PG/S3 | Grafana → Tempo 按 `trace_id` 查到跨 `assets-platform-web` → `assets-gateway` 的完整 trace |
| G2 | 数值指标可回答 QPS / 错误率 / P50/P95/P99 | `histogram_quantile(0.99, ...)` 在 Grafana 有曲线，且与压测注入值误差 ≤5% |
| G3 | 管道自身可观测 | 大盘有 `otelcol_*` 的 accepted/refused/send_failed/queue；Collector 被限流或 Tempo 挂掉时 5 分钟内告警 |
| G4 | 故障定位不靠人肉 grep | 告警 → Grafana → 跳对应时间段 trace → 定位到具体 span |
| G5 | 成本可控 | trace 采样率可调；Prometheus 有 `retentionSize` 上限；Tempo 数据落对象存储且有过期策略 |

### 1.3 边界（本轮不做）

| 不做 | 原因 |
|---|---|
| 独立 Jaeger 集群 / `opentelemetry-jaeger` exporter | 已废弃；Tempo 已提供 Jaeger 兼容查询，维护两套存储无收益 |
| Prometheus 长期存储（Thanos/Mimir/Cortex） | 先把 15 天热数据跑稳；需要时按 §13.4 加 thanos sidecar，不影响现有 chart 结构 |
| 改 `crates/server`（Tauri 桌面形态）启动顺序 | 桌面端 `init_otel()` 在 Tauri `setup` 回调里调用，§9 的 reload 方案天然兼容 |
| 自研告警收敛/工单平台 | Alertmanager + 邮件/Webhook 足够；接钉钉/企微只需加 receiver |
| 改 `script/k8s/*.yaml`（运维采集 RBAC） | 那是"平台读取集群"的权限面，与本方案"集群内采集"无关 |

---

## 2. 现状盘点（代码级证据）

| 项 | 现状 | 位置 |
|---|---|---|
| Rust OTLP 导出 | `SpanExporter` / `LogExporter` 均已实现，支持 gRPC 与 `http_protobuf`；端点/服务名/开关走 `OTEL_EXPORTER_OTLP_ENDPOINT` / `OTEL_EXPORTER_OTLP_PROTOCOL` / `OTEL_SERVICE_NAME` / `OTEL_ENABLED` | `crates/utils/src/logging.rs:104-139`、`:21-27` |
| **tracing → OTel 桥接** | **缺失**（只设了 global tracer provider，没有 Layer） | `crates/utils/src/logging.rs:229-278` |
| **OTel 指标** | **缺失**（无 meter provider / reader / instrument） | 同上 |
| propagator | **缺失**（未 `set_text_map_propagator`，浏览器 `traceparent` 不会接续） | 全仓无命中；欠账见 `docs/业务网关（axum）多实例部署设计方案.md:27` |
| HTTP span | `tower_http::trace::TraceLayer::new_for_http()`（默认 span 名 `request`，字段 `http.method`/`http.uri`） | `crates/gateway/src/router.rs:65` |
| 探针 | `/livez`、`/readyz` 已分离，`/readyz` 查库 2s 超时、不阻塞滚动 | `crates/gateway/src/health.rs:11-56` |
| 优雅退出 | `axum::serve(...).with_graceful_shutdown(shutdown_signal)` | `crates/gateway/src/lib.rs:109-134` |
| `.env.toml` → env | `[section] key` → `SECTION_KEY`，**无条件覆盖**同名环境变量；`[otel] exporter_otlp_endpoint` → `OTEL_EXPORTER_OTLP_ENDPOINT` | `crates/bootstrap/src/config.rs:84-96` |
| 前端 | OTLP/HTTP，运行期注入 `window.__OTEL_CONFIG__` 优先于构建期 `NEXT_PUBLIC_*`；生产默认**关闭** | `apps/web/src/utils/telemetry.ts:1-90` |
| 开发态 Collector | 仅 `logging`/`debug`/`file` exporter，无 Tempo/Prometheus | `otel-collector-config.yaml:29-50` |
| 现有 K8s 资产 | 只有运维采集 RBAC（`ops-platform` 命名空间 + `prod` 命名空间）；**没有任何应用或平台的 Helm chart** | `script/k8s/01..04*.yaml` |
| 依赖就绪度 | `opentelemetry 0.33.1` / `opentelemetry_sdk 0.33.1` / `opentelemetry-otlp 0.33.1`（`metrics` feature 已开）/ `tracing-opentelemetry 0.34.0`（依赖 `opentelemetry ^0.33`，与工作区一致）/ `opentelemetry-appender-tracing 0.33.1` | `apps/backend/src-tauri/Cargo.toml`、`crates/utils/Cargo.toml:16-27` |

**结论**：`crates/utils` 已声明四个 OTel crate，S0 是**零新增依赖**的接线工作——缺的是代码，不是库。

---

## 3. 总体架构与数据流

```
┌─────────────── 浏览器 (apps/web, 静态导出) ───────────────┐
│ OTLP/HTTP  POST /v1/{traces,logs,metrics}                  │
│ 端点来自 window.__OTEL_CONFIG__.endpoint（运行期注入）      │
└──────────────────────────┬─────────────────────────────────┘
                           │  https://otel.<domain>（Ingress + TLS + CORS + rate-limit）
                           ▼
┌───────────────── observability/otel-collector (Deployment ×2) ─────────────────┐
│ receivers: otlp(grpc:4317, http:4318)                                          │
│ processors: memory_limiter → k8sattributes → resourcedetection →               │
│             transform/sanitize → batch                                         │
│ exporters:  otlp/tempo(trace) · prometheus(:8889, metric) · otlphttp/loki(log) │
│ self-metrics: :8888（被同一个 Prometheus 抓）                                   │
└───────┬───────────────────────────────┬───────────────────────────┬────────────┘
        │ traces                        │ metrics（pull）            │ logs（可选）
        ▼                               ▼                           ▼
   Tempo (:3200 API, :4317 ingest)  Prometheus(Operator)         Loki (:3100)
   S3: assets-tempo                 抓 :8889 + kube-state-metrics
        │                               │                           │
        └──────────┬────────────────────┴───────────────┬───────────┘
                   ▼                                    ▼
             Grafana（Prometheus / Tempo / Loki 三数据源、大盘、告警面板）
                   ▲
                   │ Alertmanager（kube-prometheus-stack 内置）
```

**关键数据流语义**

| 流 | 协议/方向 | 采样 | 落点 |
|---|---|---|---|
| 浏览器 trace/log/metric | OTLP/HTTP → `4318`（Internet 侧唯一入口） | 前端 SDK `parentbased` 头部采样 | Tempo / Prometheus / Loki |
| Rust trace/log/metric | OTLP/gRPC → `4317`（仅集群内 ClusterIP） | SDK 头部采样（`OTEL_TRACES_SAMPLER_ARG`） | 同上 |
| 应用指标（权威 QPS/P99） | 应用内 `SdkMeterProvider` → OTLP → Collector `prometheus` exporter | 不采样 | Prometheus（pull `:8889`） |
| span 派生指标（service graph） | Collector `spanmetrics` connector | 跟随 trace 采样 | 同上（仅辅助，勿用于 SLO 计算） |
| Collector 自身指标 | `service.telemetry.metrics` → `:8888` | 不采样 | Prometheus（pull `:8888`） |

> **不要**把 `4318` 暴露成对公网的 gRPC；浏览器只会用 HTTP，gRPC 端口留在 ClusterIP 上，减少被打面。

---

## 4. 组件选型与版本锁定

| 组件 | Chart / 镜像 | 作用 | 选型理由 | 版本策略 |
|---|---|---|---|---|
| Prometheus 全家桶 | `prometheus-community/kube-prometheus-stack` | Prometheus、Alertmanager、Grafana、node-exporter、kube-state-metrics、CRD（ServiceMonitor/PodMonitor/PrometheusRule） | K8s 上事实标准；声明式抓取；CRD 一旦铺好，后续接业务指标零成本 | 锁 `--version`，安装后把实际版本回填本文 §4.1；**要求 Prometheus ≥ 2.45**（`retentionSize` 与 `enableRemoteWriteReceiver` 语义稳定） |
| 链路后端 | `grafana/tempo`（single binary） | OTLP 接收、块存储、TraceQL、Jaeger 兼容查询 | 无 JVM、S3 存储、与 Grafana 深度联动（trace→metrics/logs 跳转、service graph） | 锁 `--version`；**要求 Tempo ≥ 2.4**（OTLP 接收与 TraceQL 指标能力） |
| 采集 | `open-telemetry/opentelemetry-collector`（image 用 `-contrib`） | OTLP 接收、属性补全、批量、扇出 | 与应用侧协议解耦；换后端只改 Collector | 锁 `--version`；**要求 contrib ≥ 0.100**（`spanmetrics` connector、`k8sattributes` 新语义） |
| 日志（可选 P2） | `grafana/loki` | 日志存储（trace_id 关联） | 与 Grafana 同源；单二进制 + S3 | P2 再锁版本 |
| 应用镜像 | `registry.example.com/assets-platform/assets-gateway:<tag>` | 埋点后的网关 | 与 `apps/agent-sandbox/README.md §2.1` 的镜像命名约定一致 | 与 `Cargo.lock` 发布 tag 对齐 |

### 4.1 版本锁定流程（**不允许**直接 `helm install` 用 latest）

```bash
helm repo add prometheus-community https://prometheus-community.github.io/helm-charts
helm repo add grafana https://grafana.github.io/helm-charts
helm repo add open-telemetry https://open-telemetry.github.io/opentelemetry-helm-charts
helm repo update

# 1) 选版本（记录到本文 §4.2 表里，评审后不再随手升）
helm search repo prometheus-community/kube-prometheus-stack --versions | head -n 10
helm search repo grafana/tempo --versions | head -n 10
helm search repo open-telemetry/opentelemetry-collector --versions | head -n 10

# 2) 拉默认 values 做键名核对（本文 §7 的键名以此为准，chart 升级可能改名）
helm show values prometheus-community/kube-prometheus-stack --version <V> > /tmp/kps.default.yaml
helm show values grafana/tempo --version <V> > /tmp/tempo.default.yaml
helm show values open-telemetry/opentelemetry-collector --version <V> > /tmp/otel.default.yaml

# 3) 关键字核对（快速发现改名）
grep -nE 'retentionSize|serviceMonitorSelectorNilUsesHelmValues|additionalDataSources' /tmp/kps.default.yaml
grep -nE 'traces:|otlp:|compactor:|serviceMonitor:' /tmp/tempo.default.yaml
grep -nE '^mode:|presets:|serviceMonitor:|alternateConfig' /tmp/otel.default.yaml
```

> §7 的所有 values 片段都是**覆盖片段**（不是完整文件），必须与 `helm show values` 的默认值合并使用。chart 大版本升级后必须重跑上面的 grep 核对，尤其是 `tempo.traces.otlp.*` 与 collector 的 `service.telemetry` 结构（这两处历史上改过）。

### 4.2 实际落地版本（安装后回填，评审基线）

| 组件 | chart 版本 | appVersion | 回填日期 |
|---|---|---|---|
| kube-prometheus-stack | 待填 | 待填 | — |
| tempo | 待填 | 待填 | — |
| opentelemetry-collector | 待填 | 待填 | — |
| loki（可选） | 待填 | 待填 | — |

---

## 5. 命名、标签与命名空间规范

| 项 | 约定 | 说明 |
|---|---|---|
| 命名空间 | `observability` | 与 `prod`（应用）、`ops-platform`（运维采集）分离；NetworkPolicy 以此为边界 |
| release 名 | `kps` / `tempo` / `otel` / `loki` | 短名便于 `kubectl -n observability get pods -l release=otel` |
| 服务名 | `<release>-<chart 后缀>`（chart 决定，**不要写死**，用 `kubectl get svc` 确认） | 本文示例用 `otel-collector.observability.svc.cluster.local` / `tempo.observability.svc.cluster.local`；实际名以 `helm install` 后 `kubectl -n observability get svc` 为准 |
| 应用 `service.name` | `assets-gateway` / `assets-server` / `assets-platform-web` / `agent-runner` | 与前端默认值 `assets-platform-web`（`apps/web/src/utils/telemetry.ts:27`）保持一致，避免同名混淆 |
| 资源属性 | `OTEL_RESOURCE_ATTRIBUTES=deployment.environment=prod,service.namespace=assets` | `Resource::builder()` 内含 `EnvResourceDetector`（`opentelemetry_sdk-0.33.1/src/resource/mod.rs:62`），该变量天然生效，无需改代码 |
| 自定义指标前缀 | `gw.*`（网关）、`sse.*`、`db.*` | 对齐 `docs/业务网关（axum）多实例部署设计方案.md:27` 的 `gw_*` 约定；导出到 Prometheus 后下划线化：`gw_sse_connections_active` |
| 大盘 ConfigMap | label `grafana_dashboard: "1"`，`annotations.folder: Assets` | kube-prometheus-stack 的 Grafana sidecar 按此 label 自动装载（`searchNamespace: ALL`） |
| 告警规则 | 独立 `PrometheusRule`，名 `assets-observability-rules` | 用 `kubectl apply` 而不是塞进 values，便于 diff/review |

---

## 6. 前置资源与安装顺序

### 6.1 前置（缺一项就会卡住，先做完）

| # | 资源 | 命令/说明 |
|---|---|---|
| 1 | 对象存储 bucket | 复用现有 S3/MinIO/RustFS（`apps/backend/.env.example.toml` 的 `[s3]` 同一套）：`assets-tempo`（trace 块）、`assets-loki`（可选）。**建议开 versioning 或生命周期清理**，否则过期块不会被回收 |
| 2 | Grafana 数据库 | 用现有 PostgreSQL 建独立库 `grafana` + 独立账号（比 sqlite+PVC 稳，滚动更新不丢配置） |
| 3 | Secret（不写明文进 git） | `grafana-admin`（`admin-user`/`admin-password`）、`grafana-db`（`GF_DATABASE_*`）、`tempo-s3`（`access_key`/`secret_key`）、`loki-s3`（可选） |
| 4 | `StorageClass` | Prometheus/Tempo 的 PVC 用；确认回收策略是 `Retain`（`kubectl get sc -o yaml`），避免误删 Pod 连带删数据 |
| 5 | Ingress Controller + TLS | 已有 nginx-ingress + cert-manager 时直接复用；`otel.<domain>` 需要能改 `proxy-body-size`（默认 1m 会把大 batch 打成 413） |

### 6.2 安装顺序（严格按序，后一步依赖前一步的 CRD/服务名）

> 下面出现的 `deploy/observability/**` 是**下一轮要创建的文件**（清单见 §18）；本轮评审阶段想先试装，把 values 落到 `/tmp/*.yaml` 再 `-f` 引用即可。

```bash
# 0) 命名空间
kubectl create namespace observability

# 1) 指标栈（含 CRD、Prometheus、Alertmanager、Grafana、kube-state-metrics、node-exporter）
helm upgrade --install kps prometheus-community/kube-prometheus-stack \
  -n observability --version <V> \
  -f deploy/observability/values/kube-prometheus-stack.yaml
kubectl -n observability rollout status deploy/kps-grafana --timeout=5m   # 名字以实际为准

# 2) 链路后端
helm upgrade --install tempo grafana/tempo \
  -n observability --version <V> \
  -f deploy/observability/values/tempo.yaml
kubectl -n observability get svc | grep tempo   # 记下真实 svc 名/端口，回填下一步

# 3) 采集器（依赖 tempo 的 svc 名）
helm upgrade --install otel open-telemetry/opentelemetry-collector \
  -n observability --version <V> \
  -f deploy/observability/values/otel-collector.yaml
kubectl -n observability rollout status deploy/otel-opentelemetry-collector --timeout=3m

# 4) 告警规则（独立 CRD，不进 values）
kubectl apply -f deploy/observability/alerts/assets.rules.yaml

# 5) 大盘（JSON → ConfigMap 由 script 生成，避免手抄两份）
node script/gen-grafana-configmaps.cjs
kubectl apply -f deploy/observability/grafana/configmaps/

# 6) 应用侧注入 OTEL_*（见 §8），滚动发布
kubectl -n prod rollout restart deploy/assets-gateway
```

> **顺序不能反**：Collector 先起而 Tempo 没起，会看到 `otlp/tempo` exporter 持续 `send_failed`（不致命，队列会重试，但会把 `memory_limiter` 顶到上限，触发 refused）。先 Tempo 后 Collector 是唯一省事顺序。

### 6.3 装完 3 分钟自检（复制即用）

```bash
NS=observability
kubectl -n $NS get pods -o wide
kubectl -n $NS get servicemonitor,podmonitor,prometheusrule

# Collector 健康 + 是否在收数据
kubectl -n $NS port-forward svc/otel-collector-opentelemetry-collector 13133:13133 &
curl -s localhost:13133/ | head

# Collector 暴露的应用指标（应有 http_server_request_duration_seconds）
kubectl -n $NS port-forward svc/otel-collector-opentelemetry-collector 8889:8889 &
curl -s localhost:8889/metrics | grep -E '^http_server_request_duration_seconds_count' | head

# Prometheus 里是否有这个 target，是否在抓 Collector 自身指标
kubectl -n $NS port-forward svc/kps-kube-prometheus-prometheus 9090:9090 &
curl -s localhost:9090/api/v1/targets | grep -o '"health":"[a-z]*"' | sort | uniq -c

# Tempo 收到 trace 没有
kubectl -n $NS port-forward svc/tempo 3200:3200 &
curl -s "localhost:3200/api/search?tags=service.name%3Dassets-gateway&limit=5"
```

> 端口/服务名以 `kubectl -n observability get svc` 实际输出为准（chart 版本不同后缀会变），**不要照抄本文示例名就断定"没数据"**。

---

## 7. 配置片段（覆盖片段，与 `helm show values` 合并使用）

### 7.1 `values/kube-prometheus-stack.yaml`

```yaml
crds:
  enabled: true

# ── Prometheus ──────────────────────────────────────────────────────────────
prometheus:
  prometheusSpec:
    replicas: 2                      # HA：两个副本各自抓取，Grafana 侧用（或不使用）去重
    retention: 15d
    retentionSize: 40GiB             # 防打满磁盘的硬闸（Prometheus v2.45+ 稳定）
    walCompression: true
    scrapeInterval: 30s
    evaluationInterval: 30s
    # 关键：让「别的 chart / 别的 namespace」的 ServiceMonitor 也能被选中
    serviceMonitorSelectorNilUsesHelmValues: false
    podMonitorSelectorNilUsesHelmValues: false
    ruleSelectorNilUsesHelmValues: false
    # 需要 Collector 反向 push 时打开（默认我们用 pull，保持关闭）
    enableRemoteWriteReceiver: false
    storageSpec:
      volumeClaimTemplate:
        spec:
          accessModes: ["ReadWriteOnce"]
          resources:
            requests:
              storage: 50Gi
    resources:
      requests: { cpu: 500m, memory: 2Gi }
      limits:   { cpu: "2",  memory: 4Gi }
    # P3 需要长期存储时打开 thanos sidecar（同时给 objectStorageConfig 指向 S3）
    thanos: {}
  # 托管 K8s / 拿不到控制面指标时关掉，否则永远 red：target down 告警噪声
  kubeEtcd:
    enabled: false
  kubeControllerManager:
    enabled: false
  kubeScheduler:
    enabled: false
  kubeProxy:
    enabled: false

# ── Alertmanager ────────────────────────────────────────────────────────────
alertmanager:
  alertmanagerSpec:
    replicas: 2
    resources:
      requests: { cpu: 50m, memory: 128Mi }
      limits:   { cpu: 200m, memory: 256Mi }
  # 告警出口：先用邮件/Webhook 占位，接钉钉/企微再加一个 receiver
  config:
    route:
      receiver: default
      group_by: ["alertname", "service_name", "severity"]
      group_wait: 30s
      group_interval: 5m
      repeat_interval: 4h
      routes:
        - matchers: ['severity="critical"']
          receiver: default
          repeat_interval: 1h
    receivers:
      - name: default
        webhook_configs:
          - url: http://alert-sink.ops-platform.svc.cluster.local:8080/alerts
            send_resolved: true

# ── Grafana ─────────────────────────────────────────────────────────────────
grafana:
  enabled: true
  replicas: 2
  admin:
    existingSecret: grafana-admin        # key: admin-user / admin-password
  # 用外部 PostgreSQL（建库 grafana），滚动更新不丢配置
  envFromSecret: grafana-db              # GF_DATABASE_TYPE/HOST/USER/PASSWORD/NAME
  grafana.ini:
    server:
      root_url: https://grafana.example.com
      serve_from_sub_path: false
    analytics:
      reporting_enabled: false
      check_for_updates: false
    date_formats:
      default_timezone: utc               # 与 tracing 时间戳对齐，避免跨时区误判
    auth.anonymous:
      enabled: false
    security:
      disable_gravatar: true
    panels:
      disable_sanitize_html: true
  persistence:
    enabled: false                        # 配置落 PG，不落本地盘
  ingress:
    enabled: true
    ingressClassName: nginx
    hosts: [grafana.example.com]
    tls:
      - secretName: grafana-tls
        hosts: [grafana.example.com]
    annotations:
      nginx.ingress.kubernetes.io/proxy-body-size: 16m
  sidecar:
    dashboards:
      enabled: true
      label: grafana_dashboard
      searchNamespace: ALL                # 允许 prod 命名空间也放业务大盘
      folderAnnotation: grafana_folder
      provider:
        foldersFromFilesStructure: false
    datasources:
      enabled: true
  # 数据源：Prometheus（内置）+ Tempo + Loki（可选）
  additionalDataSources:
    - name: Tempo
      type: tempo
      access: proxy
      url: http://tempo.observability.svc.cluster.local:3200   # 以 get svc 实际名为准
      jsonData:
        httpMethod: GET
        nodeGraph:
          enabled: true
        serviceMap:
          datasourceUid: prometheus
        search:
          hide: false
        tracesToMetrics:
          datasourceUid: prometheus
          tags: [{ key: service.name, value: service_name }]
          queries:
            - name: Request rate
              query: sum(rate(http_server_request_duration_seconds_count{service_name="$${__tags.service_name}"}[$__rate_interval]))
            - name: Errors
              query: sum(rate(http_server_request_duration_seconds_count{service_name="$${__tags.service_name}",http_response_status_code=~"5.."}[$__rate_interval]))
        tracesToLogs:
          datasourceUid: loki          # P2 装 Loki 后再启用；未装则此项无副作用
          filterByTraceID: true
          filterBySpanID: false
          mapTagNamesEnabled: false
```

### 7.2 `values/tempo.yaml`

```yaml
# 单二进制（single binary）形态：中小规模最省心；规模上来再换 tempo-distributed
replicas: 2

tempo:
  retention: 168h                      # 7 天；compactor.block_retention 必须一致

  storage:
    trace:
      backend: s3
      s3:
        bucket: assets-tempo
        endpoint: minio.example.com:9000
        region: us-east-1
        insecure: false                # 内部 MinIO 走 http 时置 true
        # 凭据由 Secret 注入；严禁把明文写进 git

  # 接收：OTLP（gRPC/HTTP）。Tempo 自身就能吃 OTLP，不必再挂 Jaeger agent
  receivers:
    otlp:
      protocols:
        grpc:
          endpoint: 0.0.0.0:4317
        http:
          endpoint: 0.0.0.0:4318

  compactor:
    compaction:
      block_retention: 168h            # 与 tempo.retention 对齐
      compacted_block_retention: 1h
    ring:
      kvstore:
        store: inmemory                # 单二进制足够；分布式形态才需要 consul/etcd/memberlist

  ingester:
    max_block_duration: 30m            # 块越小查询越快、S3 对象越多；30m 是平衡点
    max_block_bytes: 1073741824         # 1GiB，超过强制切块（防内存打爆）
    trace_idle_period: 10s
    flush_check_period: 15s
    complete_block_timeout: 2h

  querier:
    max_concurrent_queries: 20

  # 不启用 metrics-generator：RED 指标由应用侧原生 histogram + Collector spanmetrics 提供，
  # 双份会带来两套命名、两倍 Prometheus 序列
  metrics_generator:
    enabled: false

  # 单租户部署关闭多租户，避免 Grafana 查询需要带 X-Scope-OrgID
  multitenancy_enabled: false

# Service 端口显式打开（缺省常关，不开就没有 4317 接收）
traces:
  otlp:
    grpc:
      enabled: true
    http:
      enabled: true

serviceMonitor:
  enabled: true                        # 让 kube-prometheus-stack 抓 Tempo 自身指标
  labels:
    release: kps                       # 若 Prometheus 的 selectors 未放宽，这条 label 是必需的

persistence:
  enabled: true
  size: 50Gi                           # WAL + 本地缓存；真实数据在 S3

resources:
  requests: { cpu: 500m, memory: 2Gi }
  limits:   { cpu: "2",  memory: 4Gi }

podDisruptionBudget:
  enabled: true
  maxUnavailable: 1                    # 单副本时请置 false

global_overrides:
  defaults:
    metrics_generator:
      processors: []                   # 与 metrics_generator.enabled=false 保持一致
```

> **Tempo 兼容 Jaeger 查询**：Tempo 2.x 的 query-frontend 默认提供 `/api/traces/{traceID}`、`/api/services`、`/api/search` 等 Jaeger 风格接口，原生 Jaeger UI 可直接指过来；不必再部署 `jaeger-query`。这是"不单独上 Jaeger 集群"的技术前提。

### 7.3 `values/otel-collector.yaml` + `collector/config.yaml`

Collector 分两步配：chart 层（副本/端口/探针/RBAC/ServiceMonitor）与 config 层（pipeline 语义）。config 用 `config:` 内联，便于 `helm template` 直接审。

```yaml
# values/otel-collector.yaml
mode: deployment
replicaCount: 2
image:
  repository: otel/opentelemetry-collector-contrib   # 必须 contrib，spanmetrics/k8sattributes 只在 contrib

# 自注入 Pod IP，供 config 里 ${env:MY_POD_IP} 绑定（chart 默认即用这个变量）
extraEnvs:
  - name: MY_POD_IP
    valueFrom:
      fieldRef:
        fieldPath: status.podIP
  - name: K8S_NODE_NAME
    valueFrom:
      fieldRef:
        fieldPath: spec.nodeName

resources:
  requests: { cpu: 200m, memory: 512Mi }
  limits:   { cpu: "1",  memory: 1Gi }        # memory_limiter 的 80% 必须小于这个 limit

# 端口：4317/4318 收数据、8889 暴露应用指标（被 Prometheus 抓）、8888 Collector 自身指标
ports:
  otlp:
    enabled: true
    containerPort: 4317
    servicePort: 4317
    hostPort: 4317
    protocol: TCP
  otlp-http:
    enabled: true
    containerPort: 4318
    servicePort: 4318
    hostPort: 4318
    protocol: TCP
  metrics:
    enabled: true
    containerPort: 8889
    servicePort: 8889
    protocol: TCP
  telemetry:
    enabled: true
    containerPort: 8888
    servicePort: 8888
    protocol: TCP

# k8sattributes 需要读 Pod/Namespace 元数据的权限（chart 会自动建 SA + ClusterRole）
clusterRole:
  create: true
  rules:
    - apiGroups: [""]
      resources: ["pods", "namespaces", "nodes"]
      verbs: ["get", "list", "watch"]
    - apiGroups: ["apps"]
      resources: ["replicasets", "deployments", "daemonsets", "statefulsets"]
      verbs: ["get", "list", "watch"]

livenessProbe:
  httpGet: { path: /, port: 13133 }
readinessProbe:
  httpGet: { path: /, port: 13133 }

# 两个副本 + 抗单节点故障
podDisruptionBudget:
  enabled: true
  minAvailable: 1
topologySpreadConstraints:
  - maxSkew: 1
    topologyKey: kubernetes.io/hostname
    whenUnsatisfiable: ScheduleAnyway
    labelSelector:
      matchLabels:
        app.kubernetes.io/name: opentelemetry-collector

# Prometheus 抓两个端点：8889（应用指标）+ 8888（管道自身指标）
serviceMonitor:
  enabled: true
  extraLabels:
    release: kps
  metricsEndpoints:
    - port: metrics
      interval: 30s
      scheme: http
    - port: telemetry
      interval: 30s
      scheme: http

config:
  # ⚠️ 占位：把 §7.3.1 的 receivers / processors / connectors / exporters /
  #    extensions / service 六段整体**缩进 2 个空格**粘贴到这里（YAML 合并语义），
  #    或改用 extraConfigMap 挂载 collector/config.yaml 并删掉本键。
  #    直接留这个占位会 helm template 失败——这是有意的，防止"看起来装上了其实没配"。
```

> 若 chart 的 `ports`/`serviceMonitor.metricsEndpoints` 键名与你的版本不符（`helm show values` 核对），**以 chart 为准**——这两处是历史上改名最频繁的。落地时优先保证"4317/4318/8889/8888 四个端口都在 Service 上"这一事实，键名可以迁就 chart。

#### 7.3.1 `collector/config.yaml`（完整 pipeline）

```yaml
# ── extensions：健康检查 ─────────────────────────────────────────────────────
extensions:
  health_check:
    endpoint: ${env:MY_POD_IP}:13133

# ── receivers ───────────────────────────────────────────────────────────────
receivers:
  otlp:
    protocols:
      grpc:
        endpoint: ${env:MY_POD_IP}:4317
        max_recv_msg_size_mib: 8          # 默认 4MiB，大 batch（8192 span）容易被拒
        keepalive:
          server_parameters:
            max_connection_idle: 300s
            time: 60s
            timeout: 20s
      http:
        endpoint: ${env:MY_POD_IP}:4318
        max_request_body_size: 8388608    # 8MiB；浏览器批量上报
        cors:
          # ⚠️ 必须包含页面 origin，否则浏览器静默失败（Collector 日志一条请求都没有）
          allowed_origins:
            - https://assets.example.com
            - https://tauri.localhost
          allowed_headers: ["*"]
          max_age: 7200

# ── processors：顺序即语义，memory_limiter 必须第一，batch 必须最后 ──────────
processors:
  memory_limiter:
    check_interval: 1s
    limit_percentage: 80                 # 相对 Pod memory limit，必须小于 limits
    spike_limit_percentage: 25

  # 补齐 k8s.namespace.name / k8s.pod.name / k8s.deployment.name 等资源属性
  k8sattributes:
    auth_type: serviceAccount
    passthrough: false
    extract:
      metadata:
        - k8s.namespace.name
        - k8s.pod.name
        - k8s.pod.uid
        - k8s.deployment.name
        - k8s.node.name
      labels:
        - tag_name: app
          key: app
          from: pod
    pod_association:
      - sources: [{ from: resource_attribute, name: k8s.pod.ip }]
      - sources: [{ from: resource_attribute, name: k8s.pod.uid }]
      - sources: [{ from: connection }]

  resourcedetection:
    detectors: [env, system]
    system:
      hostname_sources: [os]

  # 脱敏：不要把 Authorization/Cookie 写进 trace（会进 S3，且能被任何人查）
  transform/sanitize:
    error_mode: ignore
    trace_statements:
      - context: span
        statements:
          - delete_key(attributes, "http.request.header.authorization")
          - delete_key(attributes, "http.request.header.cookie")
          - delete_key(attributes, "http.request.header.x-api-key")
    log_statements:
      - context: log
        statements:
          - delete_key(attributes, "http.request.header.authorization")
          - delete_key(attributes, "http.request.header.cookie")

  batch:
    send_batch_size: 8192
    timeout: 5s
    send_batch_max_size: 0               # 0 = 不强制拆批

# ── connectors：从 span 派生 RED 指标（service graph 用；不作 SLO 依据）──────
connectors:
  spanmetrics:
    namespace: span.metrics
    histogram:
      explicit:
        buckets: [5ms, 10ms, 25ms, 50ms, 100ms, 250ms, 500ms, 1s, 2s, 5s, 10s]
    dimensions:
      - name: http.request.method
      - name: http.response.status_code
    dimensions_cache_size: 1000
    aggregation_temporality: AGGREGATION_TEMPORALITY_CUMULATIVE

# ── exporters ───────────────────────────────────────────────────────────────
exporters:
  otlp/tempo:
    endpoint: tempo.observability.svc.cluster.local:4317   # 以 get svc 实际名为准
    tls:
      insecure: true                    # 集群内 gRPC；对外一律走 Ingress+TLS
    compression: gzip
    timeout: 10s
    retry_on_failure:
      enabled: true
      initial_interval: 5s
      max_interval: 30s
      max_elapsed_time: 300s
    sending_queue:
      enabled: true
      num_consumers: 10
      queue_size: 5000                  # 队列满即 refused，这是"背压"而不是"丢数据"

  # Prometheus 从这里 pull（不是 push），是"最稳"的关键：Prometheus 挂了不影响采集
  prometheus:
    endpoint: ${env:MY_POD_IP}:8889
    resource_to_telemetry_conversion:
      enabled: true                     # 不打开 → Grafana 里没有 service_name 标签

  # P2 装 Loki 后启用；未装时下面这条 pipeline 直接不写
  otlphttp/loki:
    endpoint: http://loki.observability.svc.cluster.local:3100/otlp
    tls:
      insecure: true
    retry_on_failure:
      enabled: true
      max_elapsed_time: 120s

# ── service ─────────────────────────────────────────────────────────────────
service:
  extensions: [health_check]

  # Collector 自身指标另走 8888（与应用的 8889 分开，便于分别告警）
  telemetry:
    logs:
      level: info
      encoding: json
    metrics:
      level: normal                     # ⚠️ 不要用 detailed：会让 Prometheus 序列数爆炸
      readers:
        - pull:
            exporter:
              prometheus:
                host: ${env:MY_POD_IP}
                port: 8888

  pipelines:
    traces:
      receivers: [otlp]
      processors: [memory_limiter, k8sattributes, resourcedetection, transform/sanitize, batch]
      exporters: [otlp/tempo, spanmetrics]
    metrics:
      receivers: [otlp, spanmetrics]
      processors: [memory_limiter, k8sattributes, resourcedetection, batch]
      exporters: [prometheus]
    logs:
      receivers: [otlp]
      processors: [memory_limiter, k8sattributes, resourcedetection, transform/sanitize, batch]
      exporters: [otlphttp/loki]        # 无 Loki 时整段删掉，或临时改 debug
```

> **不要**在 Collector 里猜属性名过滤探针流量（`TraceLayer` 默认 span 名是 `request`，字段是 `http.method`/`http.uri`，不是 `http.route`）。探针噪声在**应用侧**中间件按路由白名单跳过（§9.3），Collector 只做脱敏与批量。
>
> **基数（cardinality）**：`spanmetrics` 的 `dimensions` 一旦加入高基数维度（如 `user.id`、`url.full`），Prometheus 序列数会指数级上升。新增维度前先算 `基数 × pipeline 数`，超过 10 万序列就不要加。

### 7.4 `values/loki.yaml`（可选 P2）

```yaml
deploymentMode: SingleBinary           # 中小规模；规模上来换 SimpleScalable
singleBinary:
  replicas: 1
  resources:
    requests: { cpu: 200m, memory: 1Gi }
    limits:   { cpu: "1",  memory: 2Gi }

loki:
  commonConfig:
    replication_factor: 1
  auth_enabled: false                  # 单租户；多租户才开并配 X-Scope-OrgID
  storage:
    type: s3
    bucketNames:
      chunks: assets-loki
      ruler: assets-loki
    s3:
      endpoint: minio.example.com:9000
      region: us-east-1
      s3ForcePathStyle: true
      insecure: false                  # 凭据同样走 Secret
  schemaConfig:
    configs:
      - from: "2026-01-01"
        store: tsdb
        object_store: s3
        schema: v13
        index: { prefix: loki_index_, period: 24h }
  limits_config:
    retention_period: 720h             # 30 天
    reject_old_samples: true
    reject_old_samples_max_age: 168h
  compactor:
    retention_enabled: true
    delete_request_store: s3
  server:
    http_listen_port: 3100             # Collector 的 otlphttp/loki 指向这里

serviceMonitor:
  enabled: true
  labels:
    release: kps
```

### 7.5 Grafana 数据源与大盘装载

| 事项 | 做法 | 校验 |
|---|---|---|
| Prometheus 数据源 | kube-prometheus-stack 自动创建（`Prometheus`） | Connections → Data sources 存在且 Explore 能出图 |
| Tempo 数据源 | §7.1 的 `grafana.additionalDataSources`（含 `tracesToMetrics`、`serviceMap`） | Explore → Tempo → 按 `service.name=assets-gateway` 有结果 |
| Loki 数据源 | P2：追加 `type: loki` + `url: http://loki...:3100`，并把 Tempo 的 `tracesToLogs.datasourceUid` 填成它的 uid | trace 详情页出现 "Logs for this span" |
| 大盘装载 | JSON 为唯一源 → `script/gen-grafana-configmaps.cjs` 生成 ConfigMap（label `grafana_dashboard: "1"`、`grafana_folder: Assets`）→ `kubectl apply` | Dashboards → 文件夹 `Assets` 出现 3 张盘 |
| 大盘清单 | ① `assets-overview`（RED）② `assets-gateway-sse` ③ `otel-pipeline`（管道健康） | 见 §11.1 |

> 为什么用脚本生成 ConfigMap 而不是手写两份：仓库已有 `script/*.cjs` 惯例（`dev-clean.cjs`、`update-version.js`），JSON 改完忘同步 ConfigMap 是这类方案最常见的"改了没用"事故。

---

## 8. 应用侧接入（`assets-gateway` 为主，`assets-server` / `agent-runner` 同理）

### 8.1 环境变量（Deployment `env`）

```yaml
env:
  - name: OTEL_ENABLED
    value: "true"
  - name: OTEL_EXPORTER_OTLP_PROTOCOL
    value: "grpc"
  - name: OTEL_EXPORTER_OTLP_ENDPOINT
    value: "http://otel-collector-opentelemetry-collector.observability.svc.cluster.local:4317"
  - name: OTEL_SERVICE_NAME
    value: "assets-gateway"
  - name: OTEL_RESOURCE_ATTRIBUTES
    value: "deployment.environment=prod,service.namespace=assets"
  - name: OTEL_TRACES_SAMPLER
    value: "parentbased_traceidratio"
  - name: OTEL_TRACES_SAMPLER_ARG
    value: "0.2"                       # P1 从 0.2 起；压测/排障期临时调 1.0
  - name: OTEL_METRICS_ENABLED         # S0 新增，见 §9.2
    value: "true"
  - name: OTEL_METRIC_EXPORT_INTERVAL_SECS   # S0 新增，默认 30
    value: "30"
  - name: RUST_LOG
    value: "info,sqlx=warn,hyper=warn,h2=warn,tower_http=info"
  - name: GATEWAY_PORT
    value: "8080"
  - name: GATEWAY_INSTANCE_ID          # 租约归属键：用 Pod 名，重启即接管旧租约（config.rs:103-115）
    valueFrom:
      fieldRef:
        fieldPath: metadata.name
```

**为什么选 `grpc` 而不是 `http_protobuf`**：集群内 gRPC 少一层 HTTP 编解码、支持流式与更大消息；`http_protobuf` 只在"应用与 Collector 之间必须过 HTTP 代理"时才用（`crates/utils/src/logging.rs:66-72` 两种都支持）。

### 8.2 `.env.toml` 覆盖陷阱（部署必看）

| 现象 | 原因 | 正确做法 |
|---|---|---|
| Pod 内 `OTEL_EXPORTER_OTLP_ENDPOINT` 是 svc 地址，trace 却没到 Collector | ConfigMap 的 `.env.toml` 里留了 `[otel] exporter_otlp_endpoint = "http://localhost:4317"`，`load_env_toml()` 在 `init_otel()` 之前无条件 `set_var` 覆盖 | **ConfigMap 删掉整个 `[otel]` 段**；若确需文件配置，模板渲染成 collector svc 地址，且与 Deployment env 一致 |
| 改了 `[api] port` 端口没变 | `[api] port` 由 `.env.toml` **无条件覆盖**同名 env（`docs/桌面与Web双形态部署指南.md:282-283`） | 多实例并排部署靠不同 ConfigMap / `ASSETS_CONFIG_DIR`，别指望 `API_PORT` |
| 前端提示已初始化但没有 trace | Collector `cors.allowed_origins` 缺页面 origin；浏览器拦掉，服务端日志无痕 | 补齐 origin（§7.3.1），用 DevTools Network 看 `POST /v1/traces` 是否 4xx/CORS |

### 8.3 探针与生命周期（**不要**用 `/readyz` 当 liveness）

```yaml
livenessProbe:
  httpGet: { path: /livez, port: 8080 }
  initialDelaySeconds: 10
  periodSeconds: 10
  failureThreshold: 3              # 30s 才重启一次，避免 DB 抖动连带全量重启（health.rs:15）
readinessProbe:
  httpGet: { path: /readyz, port: 8080 }
  periodSeconds: 5
  failureThreshold: 2              # 10s 摘流量；/readyz 查库超时 2s（health.rs:11）
terminationGracePeriodSeconds: 30   # 与网关 drain（25s）配套
```

> `/readyz` 会返回 `db`/`listener`/`draining`/`sse_connections`（`crates/gateway/src/health.rs:47-55`），排查时直接 `kubectl exec ... curl localhost:8080/readyz` 比看日志快。

### 8.4 ServiceMonitor 与浏览器 OTLP 入口

```yaml
# 【可选】应用自身 /metrics 的兜底抓取。
# 默认架构是 OTLP push 到 Collector（§7.3.1 的 prometheus exporter），
# 只有"Collector 全挂仍要取指标"这类极端要求才需要开这条。
apiVersion: monitoring.coreos.com/v1
kind: ServiceMonitor
metadata:
  name: assets-gateway
  namespace: observability      # 放 observability，Prometheus 才默认选中
spec:
  namespaceSelector:
    matchNames: [prod]
  selector:
    matchLabels:
      app: assets-gateway
  endpoints:
    - port: http
      path: /metrics
      interval: 30s
---
# 浏览器 OTLP/HTTP 入口：只放行 /v1/{traces,logs,metrics}
apiVersion: networking.k8s.io/v1
kind: Ingress
metadata:
  name: otlp-http
  namespace: observability
  annotations:
    nginx.ingress.kubernetes.io/proxy-body-size: 8m
    nginx.ingress.kubernetes.io/proxy-read-timeout: "30"
    nginx.ingress.kubernetes.io/limit-rps: "50"        # 防公网刷爆 Collector
    nginx.ingress.kubernetes.io/enable-cors: "false"   # CORS 交给 Collector，避免双份头
spec:
  ingressClassName: nginx
  tls:
    - hosts: [otel.example.com]
      secretName: otel-tls
  rules:
    - host: otel.example.com
      http:
        paths:
          - path: /v1/traces
            pathType: Prefix
            backend: { service: { name: otel-collector-opentelemetry-collector, port: { number: 4318 } } }
          - path: /v1/logs
            pathType: Prefix
            backend: { service: { name: otel-collector-opentelemetry-collector, port: { number: 4318 } } }
          - path: /v1/metrics
            pathType: Prefix
            backend: { service: { name: otel-collector-opentelemetry-collector, port: { number: 4318 } } }
```

### 8.5 前端注入（生产）

```html
<!-- 由 nginx sub_filter 或 envsubst 模板注入到 index.html 的 <head> -->
<script>
  window.__OTEL_CONFIG__ = {
    enabled: true,
    endpoint: 'https://otel.example.com',   // 不带 /v1/traces 后缀（telemetry.ts 自动拼）
    serviceName: 'assets-platform-web'
  };
</script>
```

- 端点必须是**用户浏览器可达**的公网域名（TLS），不能用集群内 svc 名。
- 前端降采样需要改 `apps/web/src/utils/telemetry.ts` 的 `WebTracerProvider`（加 `sampler`），不在本次 K8s 配置范围内，列到 S2。

---

## 9. Rust 侧改造清单（S0，零新增依赖）

### 9.1 `crates/utils/src/logging.rs`：把 tracing 真正桥到 OTel

**为什么必须用 `reload`**：`init_tracing()` 在 Tauri 里先于 Tokio 运行时调用，`init_otel()` 在 `setup` 回调里才拿到运行时；`tracing_subscriber` 的 `try_init()` 只能调一次，所以只能"先占位、后塞实现"。`Option<L>` 实现了 `Layer`（`tracing-subscriber-0.3.23/src/layer/mod.rs:1560`），`None` 即 no-op，与现状行为完全一致。

```rust
// crates/utils/src/logging.rs —— 新增类型与静态句柄
use tracing_subscriber::{Registry, layer::SubscriberExt, reload};

/// trace 桥接层：必须带具体 SdkTracer 类型，才能在 reload 句柄里存 Option
type OtelTraceLayer = tracing_opentelemetry::OpenTelemetryLayer<
    Registry,
    opentelemetry_sdk::trace::SdkTracer,
>;
/// log 桥接层：P = Provider，L = Logger（opentelemetry-appender-tracing 0.33 的类型参数顺序）
type OtelLogLayer = opentelemetry_appender_tracing::layer::OpenTelemetryTracingBridge<
    opentelemetry_sdk::logs::SdkLoggerProvider,
    opentelemetry_sdk::logs::SdkLogger,
>;

static TRACE_RELOAD: OnceCell<reload::Handle<Option<OtelTraceLayer>, Registry>> = OnceCell::new();
static LOG_RELOAD: OnceCell<reload::Handle<Option<OtelLogLayer>, Registry>> = OnceCell::new();
```

```rust
// init_tracing() 里：先建 reload 层，再交给 registry（放在 env_filter 之后，让 RUST_LOG 仍能控流）
let (trace_reload, trace_handle) = reload::Layer::new(None::<OtelTraceLayer>);
let (log_reload, log_handle) = reload::Layer::new(None::<OtelLogLayer>);
let _ = TRACE_RELOAD.set(trace_handle);
let _ = LOG_RELOAD.set(log_handle);

let subscriber = tracing_subscriber::registry()
    .with(env_filter)
    .with(console_layer)
    .with(trace_reload)     // 初始 None → 不导出，行为与现状一致
    .with(log_reload);
// ……原有 #[cfg(not(debug_assertions))] 的 file_layer 逻辑保持不动
```

```rust
// init_otel() 里：provider 建好之后，把实现"塞"进占位层
let tracer = tracer_provider.tracer("assets-platform");

TRACE_RELOAD
    .get()
    .ok_or_else(|| anyhow!("init_tracing() 尚未调用，无法装载 OTel trace layer"))?
    .modify(|layer| *layer = Some(tracing_opentelemetry::layer().with_tracer(tracer)))
    .map_err(|e| anyhow!("装载 OTel trace layer 失败: {e}"))?;

LOG_RELOAD
    .get()
    .ok_or_else(|| anyhow!("init_tracing() 尚未调用，无法装载 OTel log bridge"))?
    .modify(|layer| *layer = Some(opentelemetry_appender_tracing::layer::OpenTelemetryTracingBridge::new(&logger_provider)))
    .map_err(|e| anyhow!("装载 OTel log bridge 失败: {e}"))?;
```

**采样器要显式设置**（`SdkTracerProvider::builder()` 不会自己读 `OTEL_TRACES_SAMPLER`）：

```rust
use opentelemetry_sdk::trace::Sampler;

fn build_sampler() -> Sampler {
    let arg = std::env::var("OTEL_TRACES_SAMPLER_ARG").ok()
        .and_then(|v| v.parse::<f64>().ok())
        .unwrap_or(1.0)
        .clamp(0.0, 1.0);
    match std::env::var("OTEL_TRACES_SAMPLER").as_deref() {
        Ok("always_on") => Sampler::AlwaysOn,
        Ok("always_off") => Sampler::AlwaysOff,
        // 缺省与显式 parentbased_traceidratio 都走这条（生产推荐）
        _ => Sampler::ParentBased(Box::new(Sampler::TraceIdRatioBased(arg))),
    }
}

let tracer_provider = opentelemetry_sdk::trace::SdkTracerProvider::builder()
    .with_resource(resource.clone())
    .with_sampler(build_sampler())            // ← 新增
    .with_batch_exporter(span_exporter)       // 默认 max_queue_size=2048 / 5s 批量，够用
    .build();
```

**`shutdown_tracing()` 必须补 meter provider 的 flush**（否则最后一个导出周期内的指标丢掉）：

```rust
if let Some(mp) = guard.meter_provider.take() {
    if let Err(e) = mp.force_flush() { eprintln!("flush meter provider 失败: {e}"); }
    if let Err(e) = mp.shutdown() { eprintln!("关闭 meter provider 出错: {e}"); }
}
```

### 9.2 `crates/utils/src/logging.rs`：补 `SdkMeterProvider`

`opentelemetry_sdk::metrics::PeriodicReader::builder(exporter).with_interval(..)` 与 `MetricExporter::builder().with_tonic()` 在 0.33.1 均可用（`opentelemetry_sdk-0.33.1/src/metrics/periodic_reader.rs:58`、`opentelemetry-otlp-0.33.1/src/metric.rs:115`）。

```rust
fn create_metric_exporter() -> Result<opentelemetry_otlp::MetricExporter> {
    let endpoint = get_otel_endpoint();
    match get_otel_protocol() {
        "http_protobuf" => opentelemetry_otlp::MetricExporter::builder()
            .with_http().with_endpoint(endpoint).build()
            .map_err(|e| anyhow!("创建 OTLP MetricExporter 失败: {e}")),
        _ => opentelemetry_otlp::MetricExporter::builder()
            .with_tonic().with_endpoint(endpoint).build()
            .map_err(|e| anyhow!("创建 OTLP MetricExporter 失败: {e}")),
    }
}

// init_otel() 内，logger_provider 之后：
let metric_exporter = create_metric_exporter()?;
let interval = Duration::from_secs(
    std::env::var("OTEL_METRIC_EXPORT_INTERVAL_SECS").ok()
        .and_then(|v| v.parse().ok()).unwrap_or(30)
);
let reader = opentelemetry_sdk::metrics::PeriodicReader::builder(metric_exporter)
    .with_interval(interval)
    .build();
let meter_provider = opentelemetry_sdk::metrics::SdkMeterProvider::builder()
    .with_resource(resource.clone())
    .with_reader(reader)
    .build();
opentelemetry::global::set_meter_provider(meter_provider.clone());
guard.meter_provider = Some(meter_provider);
```

同时 `OTelGuard` 增加字段：

```rust
struct OTelGuard {
    tracer_provider: Option<opentelemetry_sdk::trace::SdkTracerProvider>,
    logger_provider: Option<opentelemetry_sdk::logs::SdkLoggerProvider>,
    meter_provider:  Option<opentelemetry_sdk::metrics::SdkMeterProvider>,   // ← 新增
}
```

### 9.3 新增 `crates/utils/src/metrics.rs`：HTTP RED 中间件

```rust
//! HTTP 层 RED 指标（Rate / Errors / Duration）
//! 只做"通用语义"，不依赖 database / 业务 crate，避免 utils 被拽进依赖环。

use std::time::Instant;

use axum::{
    extract::MatchedPath,
    http::Request,
    middleware::Next,
    response::Response,
};
use once_cell::sync::Lazy;
use opentelemetry::{KeyValue, global, metrics::{Histogram, UpDownCounter}};

/// 探针/SSE 路径不计入 RED（SSE 的 duration 是连接存活时长，会毁掉 P99）
const SKIP_ROUTES: [&str; 3] = ["/livez", "/readyz", "/api/events"];

static HTTP_DURATION: Lazy<Histogram<f64>> = Lazy::new(|| {
    global::meter("assets-platform")
        .f64_histogram("http.server.request.duration")
        .with_description("HTTP 服务器请求耗时（秒）")
        .with_unit("s")
        .with_boundaries(vec![0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 5.0, 10.0])
        .build()
});

static HTTP_ACTIVE: Lazy<UpDownCounter<i64>> = Lazy::new(|| {
    global::meter("assets-platform")
        .i64_up_down_counter("http.server.active_requests")
        .with_description("当前处理中的 HTTP 请求数")
        .build()
});

/// axum 中间件：`Router::layer(middleware::from_fn(metrics::record_http_metrics))`
pub async fn record_http_metrics(req: Request<axum::body::Body>, next: Next) -> Response {
    // MatchedPath 只有"经 Router 路由后"的中间件才拿得到（挂在 Router::layer 上即可）
    let route = req
        .extensions()
        .get::<MatchedPath>()
        .map(|p| p.as_str().to_string())
        .unwrap_or_else(|| "unmatched".to_string());

    if SKIP_ROUTES.contains(&route.as_str()) {
        return next.run(req).await;
    }

    let method = req.method().clone();
    let started = Instant::now();
    HTTP_ACTIVE.add(1, &[]);
    let response = next.run(req).await;
    HTTP_ACTIVE.add(-1, &[]);

    let attrs = [
        KeyValue::new("http.request.method", method.as_str().to_string()),
        KeyValue::new("http.route", route),
        KeyValue::new("http.response.status_code", i64::from(response.status().as_u16())),
    ];
    HTTP_DURATION.record(started.elapsed().as_secs_f64(), &attrs);
    response
}
```

接线（`crates/gateway/src/router.rs`，注意**顺序**）：

```rust
app = app
    // 必须在路由匹配之后、TraceLayer 之前：既能取到 MatchedPath，又不影响 span 结构
    .layer(middleware::from_fn(utils::metrics::record_http_metrics))
    .layer(TraceLayer::new_for_http());
```

> `Lazy` 里的 instrument 在**第一次请求**时创建，此时 `init_otel()` 已跑完（`crates/gateway/src/main.rs:33` 早于 `:45` 的 `serve`），因此能绑到真实 provider；若把中间件用在 `init_otel()` 之前，会拿到 no-op meter。

### 9.4 `crates/gateway/src/metrics.rs`（新增）：SSE 与连接池

放 `gateway` 而不是 `utils`：需要同时用到 `database::get_pool()` 与 `crate::state::GatewayState`，`utils` 不该反向依赖这两者。

```rust
use once_cell::sync::Lazy;
use opentelemetry::{KeyValue, global, metrics::{Counter, UpDownCounter, ObservableGauge}};

pub static SSE_ACTIVE: Lazy<UpDownCounter<i64>> = Lazy::new(|| {
    global::meter("assets-platform")
        .i64_up_down_counter("gw.sse.connections.active")
        .with_description("当前活跃 SSE 连接数")
        .build()
});

pub static SSE_EVENTS: Lazy<Counter<u64>> = Lazy::new(|| {
    global::meter("assets-platform")
        .u64_counter("gw.sse.events.sent")
        .with_description("SSE 已推送事件数")
        .build()
});

/// 在 `crates/gateway/src/sse.rs`：
/// - 连接建立 → `metrics::SSE_ACTIVE.add(1, &[])`，并用一个 Drop guard 保证断开/panic 时 -1
/// - 事件广播成功 → `metrics::SSE_EVENTS.add(1, &[KeyValue::new("event", kind)])`
///   （`kind` 用固定枚举值，禁止带 user_id，否则序列数爆炸）

/// sqlx 连接池：observable gauge，随 PeriodicReader 每 30s 回调一次
pub fn register_db_pool_metrics(meter: &opentelemetry::metrics::Meter) {
    let _: ObservableGauge<i64> = meter
        .i64_observable_gauge("db.client.connections.usage")
        .with_description("sqlx 连接池状态（used / idle）")
        .with_callback(|obs| {
            if let Ok(pool) = database::get_pool() {
                let idle = i64::try_from(pool.num_idle()).unwrap_or(i64::MAX);
                let size = i64::try_from(pool.size()).unwrap_or(i64::MAX);
                obs.observe(size - idle, &[KeyValue::new("state", "used")]);
                obs.observe(idle, &[KeyValue::new("state", "idle")]);
            }
        })
        .build();
}
```

若想在 metric 里带 `worker_id`/`instance_id`（多实例排障很有用），**不要**做成 instrument 属性，而是在 `GatewayConfig::from_env()` 之后把它加进 resource：

```rust
// init_otel() 的 resource 构建处追加（或直接用 OTEL_RESOURCE_ATTRIBUTES 注入）
.with_attribute(opentelemetry::KeyValue::new("service.instance.id", instance_id))
```

### 9.5 propagator（浏览器 → 网关链路不断的关键）

```rust
// init_otel() 开头：必须在任何 serve 之前
opentelemetry::global::set_text_map_propagator(
    opentelemetry_sdk::propagation::TraceContextPropagator::new(),
);
```

- 前端 `FetchInstrumentation` 会注入 `traceparent`（`apps/web/src/utils/telemetry.ts:52`），网关用 `TraceContextPropagator` 提取后，`TraceLayer` 生成的 `request` span 才会成为**子 span**。
- 缺这一步的症状：浏览器和网关各自有 trace，永远拼不成一条——这正是 `docs/业务网关（axum）多实例部署设计方案.md:27` 记的欠账。

### 9.6 文件与测试清单

| 文件 | 改动 |
|---|---|
| `crates/utils/src/logging.rs` | reload 层 + `SdkMeterProvider` + sampler + propagator + `shutdown` 补 flush；`OTelGuard` 加 `meter_provider` |
| `crates/utils/src/metrics.rs` | **新增**：HTTP RED 中间件（`record_http_metrics`） |
| `crates/utils/src/lib.rs` | `pub mod metrics;` |
| `crates/gateway/src/metrics.rs` | **新增**：SSE 指标 + sqlx 连接池 observable gauge |
| `crates/gateway/src/lib.rs` / `router.rs` | 注册 `register_db_pool_metrics`；`.layer(from_fn(record_http_metrics))` 插在 `TraceLayer` 之前 |
| `crates/gateway/src/sse.rs` | 连接 guard（+1/-1）、事件计数 |
| `apps/backend/.env.example.toml` | `[otel]` 段补 `metrics_enabled` / `metric_export_interval_secs` / `traces_sampler` / `traces_sampler_arg` 注释（**只作文档，K8s 用 env**） |

```bash
# 本地验证（不依赖 K8s）
docker compose up -d otel-collector
cargo test -p utils -p gateway                 # 零漂移
cargo clippy -p utils -p gateway --all-targets # 新增文件 0 告警
GATEWAY_DEV_ENDPOINTS=1 OTEL_ENABLED=1 cargo run -p gateway
curl -s localhost:8080/livez >/dev/null && curl -s localhost:8080/readyz >/dev/null
docker compose logs -f otel-collector | grep -c 'service.name.*assets-gateway'
```

---

## 10. 指标口径与 PromQL

### 10.1 指标清单

| 指标（OTel 名） | Prometheus 名（下划线化） | 类型 | 来源 | 标签 | 用途 |
|---|---|---|---|---|---|
| `http.server.request.duration` | `http_server_request_duration_seconds{_bucket,_count,_sum}` | Histogram | §9.3 中间件 | `http_request_method`、`http_route`、`http_response_status_code`、`service_name`、`k8s_pod_name` | QPS、错误率、P50/P95/P99 |
| `http.server.active_requests` | `http_server_active_requests` | UpDownCounter | §9.3 | 同上（无 status） | 并发压力、雪崩前兆 |
| `gw.sse.connections.active` | `gw_sse_connections_active` | UpDownCounter | §9.4 | `service_name`、`k8s_pod_name` | 在线订阅数、单实例倾斜 |
| `gw.sse.events.sent` | `gw_sse_events_sent_total` | Counter | §9.4 | `event`（枚举） | 事件吞吐、广播是否生效 |
| `db.client.connections.usage` | `db_client_connections_usage` | ObservableGauge | §9.4 | `state=used\|idle` | 连接池打满预警（早于超时告警） |
| `traces.span.metrics.calls` | `traces_span_metrics_calls_total` | Counter | Collector `spanmetrics` | `service_name`、`span_name`、`status_code`、`http_request_method` | service graph（**不作 SLO 依据**） |
| `otelcol.receiver.accepted_spans` 等 | `otelcol_receiver_accepted_spans_total` | Counter | Collector 自身 | `receiver`、`transport` | 管道吞吐/丢弃 |
| `otelcol.exporter.send_failed_spans` | `otelcol_exporter_send_failed_spans_total` | Counter | Collector 自身 | `exporter` | Tempo 是否收不动 |
| `otelcol.exporter.queue_size` | `otelcol_exporter_queue_size` | Gauge | Collector 自身 | `exporter`、`data_type` | 背压程度 |
| `traces_spanmetrics_latency` | `traces_spanmetrics_latency_bucket` | Histogram | `spanmetrics` | 同上 | service graph 延迟（同 ① 的警告） |

> **指标名核对**：OTLP→Prometheus 的规范化规则是"`.`→`_`、单位 `s` 追加 `_seconds`、counter 追加 `_total`"。contrib 各版本对 `otelcol_*` 是否带 `_total` 有过变更，落地后必须实测：
> `kubectl -n observability port-forward svc/otel-collector-opentelemetry-collector 8889:8889 & curl -s localhost:8889/metrics | grep -E '^otelcol_(receiver|exporter)' | head`

### 10.2 常用 PromQL（大盘与告警共用这份定义）

```promql
# ① QPS（按路由）
sum by (http_route) (rate(http_server_request_duration_seconds_count[5m]))

# ② 全局 QPS（按服务）
sum by (service_name) (rate(http_server_request_duration_seconds_count[5m]))

# ③ 5xx 错误率（0..1）
sum(rate(http_server_request_duration_seconds_count{http_response_status_code=~"5.."}[5m]))
  /
sum(rate(http_server_request_duration_seconds_count[5m]))

# ④ 延迟分位（P50/P95/P99）
histogram_quantile(0.99,
  sum by (le, http_route) (rate(http_server_request_duration_seconds_bucket[5m])))
histogram_quantile(0.95,
  sum by (le, http_route) (rate(http_server_request_duration_seconds_bucket[5m])))
histogram_quantile(0.50,
  sum by (le, http_route) (rate(http_server_request_duration_seconds_bucket[5m])))

# ⑤ SSE 在线连接（按实例，看是否严重倾斜）
sum by (k8s_pod_name) (gw_sse_connections_active)

# ⑥ 连接池使用率
sum by (k8s_pod_name) (db_client_connections_usage{state="used"})
  /
clamp_min(sum by (k8s_pod_name) (db_client_connections_usage), 1)

# ⑦ Collector 是否在丢数据（0 是常态）
sum by (exporter) (rate(otelcol_exporter_send_failed_spans_total[5m]))
sum (rate(otelcol_receiver_refused_spans_total[5m]))

# ⑧ Tempo 抓不到新数据（按服务看最近是否有 span）
sum by (service_name) (rate(traces_span_metrics_calls_total[5m]))
```

> 延迟分位**必须**用 `sum by (le, ...)` 预先聚合再 `histogram_quantile`，直接对多实例求和会算错分位（这是最常见的 Grafana 大盘错误之一）。

---

## 11. 大盘与告警

### 11.1 三张大盘（`grafana/dashboards/*.json`）

| 大盘 | 面板（自上而下） | 数据源 |
|---|---|---|
| `assets-overview` | ① QPS 总量与 Top 路由 ② 5xx/4xx 错误率 ③ P50/P95/P99 曲线（按路由，Top10）④ 活跃请求数 ⑤ 按服务的 QPS 堆叠 ⑥ 最近 1h 异常 trace 链接（Tempo 跳转） | Prometheus + Tempo |
| `assets-gateway-sse` | ① SSE 在线连接（按实例）② 事件吞吐（按 event 类型）③ 实例 worker_id/租约分布（用 `kube_pod_info` + 自定义 label 拼）④ `/readyz` 各字段趋势（用 `probe_success` 或日志派生） | Prometheus |
| `otel-pipeline` | ① accepted/refused/send_failed 三条线 ② 队列深度 ③ Tempo ingest & query 失败 ④ Prometheus `up` 矩阵 ⑤ PVC 使用率 ⑥ Pod restart | Prometheus |

### 11.2 `alerts/assets.rules.yaml`（独立 PrometheusRule）

```yaml
apiVersion: monitoring.coreos.com/v1
kind: PrometheusRule
metadata:
  name: assets-observability-rules
  namespace: observability
  labels:
    release: kps          # 必须与 Prometheus 的 ruleSelector 匹配
spec:
  groups:
    - name: assets.runtime
      rules:
        - alert: AssetsHighErrorRate
          expr: |
            sum(rate(http_server_request_duration_seconds_count{http_response_status_code=~"5.."}[5m]))
              / clamp_min(sum(rate(http_server_request_duration_seconds_count[5m])), 0.001) > 0.01
          for: 5m
          labels: { severity: warning, service_name: assets-gateway }
          annotations:
            summary: "5xx 错误率 > 1%"
            runbook: "Grafana → assets-overview → 点异常时间点 → Tempo 查 5xx 链路"

        - alert: AssetsCriticalErrorRate
          expr: |
            sum(rate(http_server_request_duration_seconds_count{http_response_status_code=~"5.."}[5m]))
              / clamp_min(sum(rate(http_server_request_duration_seconds_count[5m])), 0.001) > 0.05
          for: 5m
          labels: { severity: critical, service_name: assets-gateway }

        - alert: AssetsHighP99Latency
          expr: |
            histogram_quantile(0.99,
              sum by (le) (rate(http_server_request_duration_seconds_bucket[5m]))) > 1
          for: 10m
          labels: { severity: warning }
          annotations:
            summary: "P99 > 1s（10 分钟）"

        - alert: AssetsCriticalP99Latency
          expr: |
            histogram_quantile(0.99,
              sum by (le) (rate(http_server_request_duration_seconds_bucket[5m]))) > 3
          for: 5m
          labels: { severity: critical }

        - alert: AssetsNoTraffic
          expr: sum(rate(http_server_request_duration_seconds_count[10m])) == 0
          for: 10m
          labels: { severity: critical }
          annotations:
            summary: "10 分钟零请求：入口挂了或埋点掉了（先看 Collector accepted_spans）"

    - name: assets.otel-pipeline
      rules:
        - alert: OtelCollectorRefusingSpans
          expr: sum(rate(otelcol_receiver_refused_spans_total[5m])) > 0
          for: 5m
          labels: { severity: critical }
          annotations:
            summary: "Collector 在拒绝 span（队列满/限流），链路数据正在丢"

        - alert: OtelExporterSendFailed
          expr: sum by (exporter) (rate(otelcol_exporter_send_failed_spans_total[5m])) > 0
          for: 5m
          labels: { severity: critical }
          annotations:
            summary: "{{ $labels.exporter }} 导出失败：Tempo/Loki 不可用或认证错误"

        - alert: OtelCollectorQueueBacklog
          expr: max(otelcol_exporter_queue_size) > 3000
          for: 10m
          labels: { severity: warning }

        - alert: TempoNotReceiving
          expr: sum(rate(traces_span_metrics_calls_total[10m])) == 0
          for: 10m
          labels: { severity: warning }
          annotations:
            summary: "Tempo 10 分钟无新 span（若应用仍在跑，说明链路断了）"

    - name: assets.infra
      rules:
        - alert: TargetDown
          expr: up == 0
          for: 5m
          labels: { severity: warning }

        - alert: PvcFillingUp
          expr: |
            kubelet_volume_stats_used_bytes / kubelet_volume_stats_capacity_bytes > 0.8
          for: 30m
          labels: { severity: warning }

        - alert: PodRestartingFrequently
          expr: increase(kube_pod_container_status_restarts_total[15m]) > 3
          for: 5m
          labels: { severity: warning }
```

> 告警阈值第一批都按"能真实触发"设计（1% / 3s / refused>0），跑两周后按实测分布收紧；**先有告警再有阈值**比"先定完美阈值"更靠谱。

---

## 12. 容量、资源与保留期

按"20 个 Pod / 1k QPS / 5k span·s⁻¹（采样前 2.5 万）/ 前端 200 在线用户"估算（中小规模；实际按 §12.1 / §12.2 公式重算）：

| 组件 | 副本 | Requests | Limits | 存储 | 保留 | 备注 |
|---|---|---|---|---|---|---|
| Prometheus | 2 | 500m / 2Gi | 2 / 4Gi | 50Gi PVC | 15d 或 40GiB | `retentionSize` 先触发是正常的 |
| Alertmanager | 2 | 50m / 128Mi | 200m / 256Mi | emptyDir | — | 2 副本满足 gossip |
| Grafana | 2 | 100m / 256Mi | 500m / 512Mi | 外部 PG | — | 不挂 PVC |
| Tempo | 2 | 500m / 2Gi | 2 / 4Gi | 50Gi PVC + S3 | 7d | S3 是主要成本，估 30–60 GiB/7d |
| Collector | 2 | 200m / 512Mi | 1 / 1Gi | emptyDir | — | `memory_limiter` 80% < 1Gi |
| Loki（可选） | 1 | 200m / 1Gi | 1 / 2Gi | S3 | 30d | 日志量按应用日志上限估 |
| kube-state-metrics / node-exporter | chart 默认 | — | — | — | — | DaemonSet 侧开销可忽略 |

### 12.1 存储估算公式

```
trace 存储 ≈ span 数/天 × 平均 span 大小(≈1.5 KiB 含属性) × 保留天数 × (1 - 压缩率≈0.3)
例：5k span/s × 86400 × 1.5 KiB × 7d × 0.7 ≈ 3.2 TiB 采样前 → 采样 20% ≈ 640 GiB
```

**先按采样 10–20% 上线**，两周后看 `otelcol_receiver_accepted_spans_total` 的实际增速再调 `OTEL_TRACES_SAMPLER_ARG`。

### 12.2 Prometheus 磁盘

```
磁盘 ≈ 活跃序列数 × 8 KiB × 保留天数 / 副本数
```
`service_name`+`http_route`+`status_code` 的组合是主要基数来源，路由数 > 200 时必须先在中间件里做"低流量路由归并为 `other`"。

### 12.3 扩缩容触发点

| 信号 | 动作 |
|---|---|
| `otelcol_exporter_queue_size` 持续 > 50% | 加 Collector 副本或加大 `num_consumers` |
| Collector CPU > 70% 持续 10m | 加副本（gRPC 长连接需重启客户端才会重平衡，滚动即可） |
| Tempo 查询 P99 > 5s | 缩短 `max_block_duration` 到 15m，或加 querier 副本 |
| Prometheus 抓取周期超时 | 提高 `scrapeInterval` 到 60s，而不是加副本 |
| 告警风暴（>20 条/小时） | 先调 `for:` 与分组，再考虑调阈值 |

### 12.4 成本控制开关（按收益排序）

1. **采样率**（最有效）：0.2 → 0.1 直接砍半 trace 存储。
2. **Tempo `block_retention`**：7d → 3d。
3. **spanmetrics 维度裁剪**：去掉 `http.response.status_code` 以外的维度。
4. **前端关闭 metrics 上报**（`window.__OTEL_CONFIG__` 只留 trace）：浏览器 metric 通常收益最低。
5. **关闭 Loki**（P2 再上）。

---

## 13. 稳定性与安全设计

### 13.1 可靠性清单（逐条都能在配置里找到落点）

| 风险 | 措施 | 落点 |
|---|---|---|
| Collector 被突发流量打爆 | `memory_limiter` 第一 + `batch` 最后 + 队列上限 | §7.3.1 |
| Tempo 挂了导致 Collector 内存涨爆 | `sending_queue.queue_size: 5000` + `retry_on_failure.max_elapsed_time: 300s` + `memory_limiter` | §7.3.1 |
| 单节点故障 | Collector `replicaCount: 2` + `topologySpreadConstraints` + PDB | §7.3 |
| 滚动更新断流 | PDB `minAvailable: 1`；应用侧 `terminationGracePeriodSeconds: 30` + `/readyz` draining | §7.3 / §8.3 |
| Prometheus 磁盘打满 | `retentionSize: 40GiB` + PVC 80% 告警 | §7.1 / §11.2 |
| 采集端点被公网刷 | Ingress `limit-rps: 50`、只放行 `/v1/*`、TLS、gRPC 不对公网 | §8.4 |
| 敏感 header 落盘 | Collector `transform/sanitize` 删 `authorization`/`cookie`/`x-api-key` | §7.3.1 |
| 查询把 Tempo 打挂 | `querier.max_concurrent_queries: 20` + 大盘统一限制时间范围 | §7.2 |
| 时区错位导致误判 | Grafana `default_timezone: utc` | §7.1 |
| 告警静默失效 | Alertmanager `send_resolved` + 每周演练一次（人为触发，S2 出口） | §7.1 / §0.2 |

### 13.2 采样策略（分阶段）

| 阶段 | SDK | Collector | 说明 |
|---|---|---|---|
| P1 | `parentbased_traceidratio = 0.2` | 无 | 简单稳定；错误链路有 20% 概率被漏 |
| P2 | 同上 | 无 | 大盘/告警就位后用指标判定，不再依赖 trace 全量 |
| P3 | `always_on`（或 1.0） | 两级：DaemonSet（不采样）→ `loadbalancing`(traceID) → Deployment `tail_sampling`（`status_code=ERROR` 100%、`latency>1s` 100%、其余 10%） | **必须两级**，否则同一 trace 的 span 落到不同实例，tail 判定失效 |

### 13.3 NetworkPolicy（最小连通）

```yaml
# 只列关键规则；默认 deny-all 需按集群现状补 DNS / API server
apiVersion: networking.k8s.io/v1
kind: NetworkPolicy
metadata: { name: otel-collector-ingress, namespace: observability }
spec:
  podSelector:
    matchLabels: { app.kubernetes.io/name: opentelemetry-collector }
  policyTypes: [Ingress]
  ingress:
    - from: [{ namespaceSelector: { matchLabels: { kubernetes.io/metadata.name: prod } } }]
      ports: [{ port: 4317, protocol: TCP }]
    - from: [{ namespaceSelector: { matchLabels: { kubernetes.io/metadata.name: ingress-nginx } } }]
      ports: [{ port: 4318, protocol: TCP }]
    - from: [{ namespaceSelector: { matchLabels: { kubernetes.io/metadata.name: observability } } }]
      ports: [{ port: 8888, protocol: TCP }, { port: 8889, protocol: TCP }]
```

### 13.4 长期存储路径（P3，不改变现有结构）

```
Prometheus(2×) --thanos sidecar--> S3(assets-thanos) <--store-- thanos-query <-- Grafana
```

`prometheus.prometheusSpec.thanos.objectStorageConfig` 指向 S3 Secret 即可；`kube-prometheus-stack` 不含 thanos-query，需另装 `bitnami/thanos` 并把 Grafana 的 Prometheus 数据源指到 thanos-query。**收益是"跨月对比"，代价是多两个组件**，所以放 P3。

### 13.5 权限与数据合规

| 项 | 约定 |
|---|---|
| Grafana 登录 | 禁匿名；接 OIDC（见 `docs/OIDC单点登录（SSO）接入设计方案.md`），仅 `ops`/`admin` 组可看全量 |
| Tempo/Loki 多租户 | 单租户部署 `multitenancy_enabled: false`；若按客户隔离，改 true 并由 Collector 注入 `X-Scope-OrgID` |
| trace 中的数据 | `transform/sanitize` 删鉴权头；**不要**把 `prompt`/`message` 正文写进 span 属性（LLM 内容属敏感数据） |
| 访问审计 | Grafana 的登录与 Explore 查询日志纳入 Loki 采集（P2 起） |

---

## 14. 部署与验收

### 14.1 验收清单（严格按顺序打勾）

| # | 步骤 | 命令 | 通过标准 |
|---|---|---|---|
| 1 | CRD 就绪 | `kubectl get crd \| grep -c monitoring.coreos.com` | ≥ 8 |
| 2 | Prometheus 抓自己 | `curl -s localhost:9090/api/v1/targets` | `prometheus`/`kube-state-metrics`/`node-exporter` 全 up |
| 3 | Collector 被抓 | 同上，找 `job="otel-collector"` | up=1，且两个端口（8888/8889）都在 |
| 4 | Collector 有业务指标 | `curl -s :8889/metrics \| grep http_server_request_duration_seconds_count` | 有非零样本 |
| 5 | Tempo 可查 | `curl -s "localhost:3200/api/search?tags=service.name%3Dassets-gateway"` | 返回 traces 非空 |
| 6 | Grafana 三数据源 | UI → Connections → Data sources | 均 "working" |
| 7 | 大盘出现 | UI → Dashboards → Assets | 3 张盘有数据 |
| 8 | 告警能触发 | 人为注入 5xx，或 `kubectl -n observability scale deploy/tempo --replicas=0` | 5 分钟内 critical 到 Alertmanager，恢复后 `resolved` |
| 9 | trace 贯通 | Tempo 里任选一条 trace | 同时含 `assets-platform-web` 与 `assets-gateway` 的 span |

### 14.2 滚动发布与探针联动（"发布 0 个 5xx"的前提）

1. 新 Pod `readinessProbe: /readyz` 通过才进 Endpoints（`/readyz` 已含 `listener` + `draining`，`health.rs:36-38`）。
2. 旧 Pod 收 SIGTERM 进入 draining → `/readyz` 立刻 503 → 提前摘流量 → 再等 SSE 推 `shutdown` 事件 + 25s drain（`docs/业务网关（axum）多实例部署设计方案.md` P0 第 5 项）。
3. 发布期间盯 `assets-overview` 的 5xx 与 P99；异常立即 `helm rollback`（栈侧）或 `kubectl rollout undo`（应用侧）。

---

## 15. 回滚与降级

| 场景 | 动作 | 数据影响 |
|---|---|---|
| 埋点导致应用异常 | 应用 Deployment 设 `OTEL_ENABLED=false`（**无需回滚 Helm**，`logging.rs:230-236` 会跳过初始化） | 无；链路中断，历史指标保留 |
| Collector 资源打爆 | 临时降副本/加内存，或把 pipeline exporter 改成 `debug` | 队列内未发送 span 丢失（≤5 分钟） |
| Tempo 故障 | 应用与 Collector 不受影响（`send_failed` 重试到 300s）；修好自动恢复 | 故障窗口 trace 丢失，指标不受影响 |
| Prometheus 故障 | 应用/Collector 不受影响（pull 模型） | 指标断档，会在 `up` 上体现 |
| Grafana 故障 | 数据仍在，只是看不到盘 | 无 |
| 栈整体回滚 | `helm rollback <release> <rev>`；**不要 `helm uninstall`**（CRD/PVC 保留） | 保留 |
| 彻底下线 | 先 `OTEL_ENABLED=false` 观察一周，再 `helm uninstall`；PVC 与 S3 bucket 人工确认后删除 | 需人工确认 |

---

## 16. 排障手册（症状 → 原因 → 命令）

| 症状 | 最可能原因 | 排查命令 |
|---|---|---|
| Tempo 里**完全没有** `assets-gateway` | §0.1 第 1 条（Layer 没接，S0 未做）或第 3 条（`.env.toml` 覆盖 endpoint） | `kubectl -n prod exec deploy/assets-gateway -- env \| grep OTEL`；`kubectl -n prod logs deploy/assets-gateway \| grep -i otel` |
| 日志说"OpenTelemetry 已启用"但 Collector 无输入 | endpoint 不可达 / NetworkPolicy 拦 | `kubectl -n prod exec deploy/assets-gateway -- sh -c 'nc -zv otel-collector-opentelemetry-collector.observability 4317'` |
| 有 trace 但 Grafana 查不到 | Tempo 数据源 URL 错 / `service.name` 拼错 | `curl -s "localhost:3200/api/search?tags=service.name%3Dassets-gateway"` |
| 有 trace 但 `http_server_request_duration` 没数据 | S0 只做了 trace 没做 metrics；或未开 `resource_to_telemetry_conversion` | `curl -s :8889/metrics \| grep -c http_server_request` |
| 前端上报 0 请求 | CORS origin 未配 / `endpoint` 写成集群内地址 | DevTools Network；`kubectl -n observability logs deploy/otel-collector-opentelemetry-collector \| grep -i cors` |
| 指标有但**没有** `service_name` 标签 | `resource_to_telemetry_conversion` 未开 | §7.3.1 exporters 段 |
| P99 曲线锯齿/缺段 | 直接对多实例算分位（未 `sum by (le)`）；或采样率过低 | 按 §10.2 ④ 改写查询 |
| 一直 `refused_spans` | 下游慢（Tempo S3 慢/凭据错）+ 队列满 | `curl -s :8888/metrics \| grep -E 'queue_size\|send_failed'`；`kubectl logs deploy/tempo` |
| Tempo 查询 5xx | S3 凭据/桶不存在 | `kubectl -n observability logs deploy/tempo \| grep -i s3` |
| 大盘空白但数据源 OK | 大盘 JSON 里的 datasource uid 与实际不一致 | 换成 `$datasource` 变量或实际 uid |
| SSE 指标一直 0 | `SSE_ACTIVE` 未在 `sse.rs` 加减（S0 漏做） | `grep -rn 'gw.sse' crates/gateway/src` |
| 告警不触发 | `PrometheusRule` 的 `labels.release` 与 `ruleSelector` 不匹配 | Prometheus UI → Status → Rules |

---

## 17. 已知限制与风险（诚实清单）

| # | 限制/风险 | 影响 | 处置 |
|---|---|---|---|
| L1 | 本文所有 chart **键名未在本机校验**（本机无 `helm`，`where helm` 为空） | 直接照抄可能因 chart 改键名而 `helm template` 报错 | 落地前必做 §4.1 的 `helm show values` + grep 核对；`values` 片段视为"待校验覆盖片段" |
| L2 | §9 的 Rust 代码是**设计片段**，未编译 | 类型名/泛型若与 0.33.1 实际签名有偏差会编译失败 | 已按 `~/.cargo/registry` 里 0.33.1/0.34.0/0.3.23 源码逐项核对（`Sampler::ParentBased`、`with_sampler`、`Option<L>: Layer`、`with_callback`、`with_boundaries`），但**仍以 `cargo check` 为准** |
| L3 | `otelcol_*` 指标是否带 `_total` 后缀随版本变化 | 告警规则可能永不触发 | 落地后用 §10.1 的 curl 实测，再定稿规则 |
| L4 | Prometheus 双副本**不去重** | Grafana 直接查会得到重复序列（曲线叠两条） | 二选一：① 单副本起步（简单）② 上 Thanos query 去重（P3）；**不要**长期容忍"叠两条" |
| L5 | Tempo 单二进制多副本共享同一 S3 前缀 | 副本间互不可见对方的 WAL，重启期间查询可能缺最近 30m 的块 | 若强依赖"重启不丢最近数据"，Tempo 用 1 副本 + PDB 保护，或直接上 `tempo-distributed` |
| L6 | 前端 OTLP 端点对公网开放 | 可能被刷（刷的是采集带宽与存储费） | Ingress `limit-rps` + Collector `max_request_body_size`；必要时加 WAF 或按 Referer 限流 |
| L7 | 采样导致"错误链路可能没被记录" | 排障时查不到某次失败的 trace | P1 期间对 `5xx` 用 `OTEL_TRACES_SAMPLER=always_on` 临时全采；P3 上 tail sampling 根治 |
| L8 | 无 Jaeger UI | 习惯了 Jaeger 的同学需要转向 Grafana Explore | Tempo 提供 Jaeger 兼容 API，可临时接 Jaeger UI 只做查询 |
| L9 | 应用侧 `/metrics` 未实现 | §8.4 的 ServiceMonitor 现在指向不存在的端点 | 默认架构不依赖它（pull 走 Collector），该 ServiceMonitor 标为可选、默认不启用 |

---

## 18. 本轮交付边界与下一轮文件清单

**本轮（v1.0）只交付本文档**，不新增 `deploy/` 目录、不改任何代码（与你选择的范围 D 一致）。下一轮落地时按下表创建：

```
docs/可观测性（OTel+Prometheus+Grafana+Tempo）生产部署方案.md   ← 本文（已完成）
deploy/observability/
├── README.md                       # 部署顺序 / 验收 / 回滚 / 排障（本文 §6、§14-16 的精简版）
├── values/
│   ├── kube-prometheus-stack.yaml  # §7.1
│   ├── tempo.yaml                  # §7.2
│   ├── otel-collector.yaml         # §7.3
│   └── loki.yaml                   # §7.4（可选）
├── collector/
│   └── config.yaml                 # §7.3.1
├── grafana/
│   ├── dashboards/{assets-overview,assets-gateway-sse,otel-pipeline}.json
│   └── configmaps/                 # 由 script 生成
├── alerts/assets.rules.yaml        # §11.2
└── app/otel-env.md                 # §8 的 env / 探针 / ServiceMonitor / Ingress 片段
script/gen-grafana-configmaps.cjs   # JSON → ConfigMap（沿用 script/*.cjs 惯例）
```

代码侧（S0）改动清单见 §9.6。

---

## 19. 变更记录

| 日期 | 版本 | 变更 |
|---|---|---|
| 2026-12-07 | v1.0 | 初稿：确定 `kube-prometheus-stack + Tempo + OTel Collector + Grafana` 组合与 `observability` 命名空间；★ 勘查发现并记录三个阻断性缺口（tracing 未桥接 OTel、应用无指标、`.env.toml` 覆盖容器 env）；给出 collector/tempo/kps/loki 覆盖 values、应用侧 env/探针/Ingress、Rust 侧 reload Layer + `SdkMeterProvider` + RED/SSE/连接池指标 + propagator 的设计片段、PromQL 口径、告警规则、容量与成本三闸、验收与回滚手册；明确 chart 键名与 Rust 片段需在集群侧/to `cargo check` 校验（限制 L1/L2） |

**待登记到根目录 `TODO.md` 的遗留项建议**（下一轮落地时补）：

| # | 项 | 归属阶段 |
|---|---|---|
| T1 | `crates/utils/src/logging.rs` reload Layer + `SdkMeterProvider` + propagator | S0 |
| T2 | `crates/utils/src/metrics.rs` + `crates/gateway/src/metrics.rs` | S0 |
| T3 | `deploy/observability/**` 与 `script/gen-grafana-configmaps.cjs` | S1 |
| T4 | 三张大盘 + `alerts/assets.rules.yaml` | S2 |
| T5 | tail sampling 两级化 / Loki / Thanos | S3 |

---

*文档结束*







