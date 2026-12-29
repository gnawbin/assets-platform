# 远程桌面（RDP + VNC）实施方案

> **关联文档**：`SSH终端实施方案.md`（下称“SSH 方案”，本方案沿用其「一次性票据 + WS 泵 + 三层分层 + 权限 / 菜单 / httpAdapter 四处对齐」口径）、`SFTP文件传输实施方案.md`（同构的「一条通道 + 一组权限点 + 一个页面」范式）、`../运维采集模块/容器日志、性能与终端实施方案.md`（WS 通道与中文降级提示口径）、`../桌面与Web全HTTP改造清单.md`
> **落地形态**：在现有 `assets-platform` 上增量扩展；**不研发 RDP / VNC 协议服务端**——目标机自带 `xrdp` / `tigervnc-server` / Windows RDP，平台只做「WebSocket ↔ TCP 字节中继 + 一次性票据 + 权限 + 审计」。**不改** `ops_connection` / `ops_ssh_target` / `assets` / `asset_category` 任何列
> **状态**：后端 + 前端骨架已落盘（`cargo check` / `tsc --noEmit` 均 EXIT=0，见 §11）；**P0 spike 的浏览器段与 RDP 渲染器仍未完成**，遗留项见 §11.2 · **更新日期**：2026-12-08

---

## 0. 文档定位与本期边界

### 0.1 本期做什么

1. **浏览器内远程桌面**：`/ops/desktop` 页面上直接打开目标机的图形桌面。
   - VNC 资产：前端用 **noVNC**（RFB over WebSocket），成熟、直接、支持剪贴板。
   - RDP 资产：前端用 **IronRDP Web Component**（WASM，`@devolutions/iron-remote-desktop` + `@devolutions/iron-remote-desktop-rdp`），浏览器内解码。
   - 两条路径**协议解析都在浏览器**，服务端只做字节透传 ⇒ 不研发协议服务端、不转码、不落帧。
2. **目标配置中心**：新增 `ops_desktop_target`（协议 / 主机 / 端口 / 只读开关 / 并发上限 / 可选资产绑定）；平台代传的 VNC 密码只以 AES-256-GCM 密文落库。
3. **会话审计**：新增 `ops_desktop_session`，记录谁、何时、连了哪台、协议、字节数、关闭原因、失败原因。
4. **中继通道**：复用 SSH 方案的「Bearer 换一次性票据 → 带票据升级 WS → 双向泵」范式；WS 与 TCP 之间**零解析、零缓冲放大**，二进制帧 = 目标机原始字节。
5. **安全闸门**：目标 host 白名单 / 私网段校验（防 SSRF）、单用户并发上限、空闲超时、只读模式、开关默认关闭（`OPS_DESKTOP_ENABLED=false`）。
6. **权限与菜单**：`desktop:*` 权限点、菜单 66（`/ops/desktop`）与 6 个按钮行（193–198）；`authz::ROUTE_PERMS` / `SERVICE_FORBIDDEN_ROUTES` / `sys_menu` / `httpAdapter` 逐字对齐。

### 0.2 本期不做什么

| 不做 | 归属 |
|---|---|
| **自研 RDP / VNC 协议服务端**（`ironrdp-server` / `rustvncserver` + 截屏 + 输入注入） | 明确不做（见 §2 D1 方案 C，逐条对比后否决） |
| 服务端解码 + 帧转码（Guacamole 式：`ironrdp-client` / `vnc-rs` 解码后编 WebP / JPEG 再推 canvas） | 不选（见 §2 D1 方案 B），仅作为「前端完全不能跑 wasm」时的备选，另行立文 |
| 目标机侧的 `xrdp` / `tigervnc` 安装与加固 | 独立成文：[`远程桌面目标机（xrdp+TigerVNC）安装与安全配置清单.md`](./远程桌面目标机（xrdp+TigerVNC）安装与安全配置清单.md) |
| 音频重定向、多显示器、USB / 打印机 / 磁盘重定向 | P3（RDP 侧 IronRDP 已有 `rdpsnd` / `rdpdr` 扩展，但不在本期验收口） |
| 二进制剪贴板、双向文件拖拽 | P3（VNC 侧 noVNC 仅支持文本剪贴板；RDP 侧 `RdpFileTransferProvider` 留 P3） |
| 会话共享 / 协同 / 多人旁观 / 录制回放 | 不做规划（只读模式仅供「单人旁观」，不含多路信令） |
| 桌面端（Tauri）原生 RDP 客户端集成 | 不做（前端为纯 HTTP 单通道，见 §1.3；桌面端可直接拉起系统 `mstsc` / `xfreerdp`，不在本方案内） |
| 网关多实例下的会话迁移 | 不做（与 SSH 方案一致，明确为单实例 / sticky 约束） |

### 0.3 验收口径（DoD）

- 后端：**10 条 REST + 1 条 WebSocket** 路由全部落地；路由模板与 `authz::ROUTE_PERMS`、`SERVICE_FORBIDDEN_ROUTES`、`sys_menu.http_path`、`httpAdapter` 四处逐字一致。
- 中继：WS 与 TCP 之间**零协议解析**（字节进来就出去），单连接内存占用不随帧率增长；空闲超时与并发上限生效。
- 安全：`OPS_DESKTOP_ENABLED=false` 时全部接口返回 503 且提示中文；非白名单 / 非私网目标在**建会话前**拒绝（不是连上再断）；票据一次性、TTL 60s、绑定 `user_id + session_id + target_id + protocol`。
- 数据：`ops_desktop_target` / `ops_desktop_session` 随 `terminal_module_migration.sql` 自动建表（新租户 `init_tenant_tables` / 存量租户 `migrate_all_tenant_terminal_tables`），**零新增迁移函数**。
- 前端：`/ops/desktop` 可用；VNC 与 RDP 各能连上并在页面内操作；四类降级（无权限 / 开关关 / 目标不可达 / wasm 加载失败）均有中文提示；`pnpm --filter web exec tsc --noEmit` 0 错误。
- 验证：`cargo test -p remote-desktop`、`cargo test -p service desktop`、`cargo test -p api desktop`、`cargo test -p api authz`、`cargo test -p apidoc` 全绿。

---

## 1. 现状核查结论（实施前必须知道的硬事实）

### 1.1 已有能力：通道与票据范式齐全，但**没有任何图形远程桌面能力**

| 能力 | 现状 | 证据 |
|---|---|---|
| WS + 一次性票据 + 双向泵 | **已具备（可直接照抄）** | `crates/api/src/ssh_routes.rs`（`pump()` 双向泵、`parse_control()`）、`crates/api/src/ssh_ticket.rs`（`uuid v4`、单次消费、TTL 60s、绑 `session_id`）、`crates/api/src/lib.rs`（`ssh_open_router` 叠 auth/authz、`ssh_ws_router` 不叠） |
| 另一个同构 WS 通道 | **已具备** | `crates/ops-exec`（bollard / kube `ws`）+ `container_routes` 的会话终端 |
| axum 的 `ws` feature | **已开启** | 根 `Cargo.toml` L94：`axum = { version = "0.8.9", features = ["macros", "ws"] }` |
| `tokio` 的 `net` feature | **已开启** | 根 `Cargo.toml` L135-144：`features = ["rt-multi-thread", "rt", "macros", "time", "fs", "net", "signal", "sync"]` ⇒ 中继只需 `tokio::net::TcpStream`，**零新增 Rust 依赖** |
| 凭据加密唯一入口 | **已具备** | `utils::crypto::encrypt_api_key` / `decrypt_api_key`（AES-256-GCM，密钥 `LLM_KEY_ENCRYPT_KEY` 前 32 字节） |
| 权限点 / 菜单 / 命令映射四处对齐机制 | **已具备** | `api/src/authz.rs`（`ROUTE_PERMS` / `SERVICE_FORBIDDEN_ROUTES` / `PUBLIC_ROUTES_DECL`、`audit_route_coverage()`）、`database/src/sql/public_initial_data.sql`（§11.1 菜单 62、§11.4 菜单 65）、`apps/web/src/utils/adapters/httpAdapter.ts` L117-128 |
| 大整数序列化约定 | **已具备** | `database/src/models.rs`：`i64_to_string` / `opt_i64_to_string`（前端 Snowflake ID 精度） |
| 图形远程桌面（RDP / VNC） | **完全没有** | 全仓无 `ironrdp*` / `vnc*` / `noVNC` / `vinagre` 依赖；`apps/web/package.json` 仅 `@xterm/xterm` |
### 1.2 依赖可行性（本次实机核查，非推测）

| 依赖 | 结论 | 依据 |
|---|---|---|
| `@novnc/novnc`（前端，VNC 渲染） | **需新增** | RFB over WebSocket 的事实标准前端；支持 Tight / ZRLE / Hextile、`viewOnly`、`scaleViewport`、`clipboardPasteFrom`；只接受 `ws(s)://` 地址（无自定义头 ⇒ 票据必须走 query，与 SSH 一致） |
| `@devolutions/iron-remote-desktop`（前端，协议无关 Web Component） | **需新增** | canvas 渲染、键鼠输入、光标样式、剪贴板、`resize` / `setScale` / `shutdown` / `ctrlAltDel` / `setEnableClipboard`；后端以 `RemoteDesktopModule` 形式插入 |
| `@devolutions/iron-remote-desktop-rdp@0.8.0`（前端，RDP 后端 WASM） | **需新增** | 公共 npm registry 可装（发布者 GitHub Actions + SLSA provenance）；`license: MIT OR Apache-2.0`；`credentialsCallback()` 传 `{ username, password, domain }`；含 `RdpFileTransferProvider`、打印机、磁盘重定向等扩展 |
| `ironrdp` 客户端族（服务端一侧）（`ironrdp` 0.17.0 / `ironrdp-connector` 0.12.0，含 `credssp` 模块并 re-export `sspi`） | **本期不引入** | 只有选 §2 D1 方案 B（服务端转码）时才需要；纯中继方案不需要任何 RDP crate |
| 服务端 TLS provider | **必须 ring** | 根 `Cargo.toml` L164-170 硬约束：全仓 `rustls` 统一 `ring`（双 provider 会在首次构造 Client 时 panic）。若将来引入 `ironrdp-tls`，只能开其 `rustls` feature，**不得**引入 `native-tls` / `aws-lc-rs` |
| Rust 工具链 | 满足 | `rustc 1.99.1` / `cargo 1.99.1`（edition 2024）；`ironrdp-server` 的 MSRV 1.89 也满足（若将来改走方案 C） |
| Next.js 托管 wasm | 可满足 | Next 16（`apps/web/package.json`）；wasm 放 `public/` 直出即可，需保证 `Content-Type: application/wasm`（`next.config` 的 `headers()` 或静态托管天然满足） |

> 结论：**本方案的后端零新增 Rust 依赖**（axum `ws` + tokio `net` 已就绪），新增面全部在前端 3 个 npm 包与目标机侧软件；这也正是「不研发协议服务端」的直接收益。

### 1.3 四条硬约束（决定了本方案的形态）

1. **前端是纯 HTTP 单通道**（`apps/web/src/utils/adapters/index.ts` 恒为 `'http'`，Tauri IPC 已下线）⇒ 远程桌面必须走 HTTP 服务体系，**不新增 Tauri 命令**，`invoke_handler` 不动。
2. **浏览器 WebSocket 不能带 `Authorization` 头** ⇒ 必须「先 Bearer 换票据，再带票据升级 WS」；票据一次性、短 TTL、绑定会话，且**只进 query**，不进 `localStorage`、不进 URL 历史（与 SSH 方案 §2 D2 完全一致）。
3. **凭证加密密钥全仓唯一**（`LLM_KEY_ENCRYPT_KEY` 前 32 字节，AES-256-GCM）⇒ VNC 密码复用 `utils::crypto::encrypt_api_key`，不引入第二套密钥体系；该变量缺失时**建目标直接报错**，不允许明文兜底。
4. **不要发明第二套通道语义** ⇒ WS 与 TCP 之间只做字节搬运，不做分包、不加帧头、不做控制帧（除 `Close` / `Ping` / `Pong`）。任何「协议化包装」都会让 noVNC / IronRDP WASM 无法直接使用。

---

## 2. 关键设计决策（含权衡）

### D1 形态：**纯中继（A）**，否决服务端转码（B）与自研服务端（C）

| 方案 | 协议解析位置 | 服务端职责 | 研发协议服务端 | 后端 CPU / 带宽 | 画质 / 延迟 | 结论 |
|---|---|---|---|---|---|---|
| **A 纯中继（采用）** | **浏览器**（noVNC / IronRDP-WASM） | `WS ↔ TCP` 字节泵 + 票据 + 审计 | 否 | 几乎为零（只搬运） | 最好（原生编码流直传） | ✓ 采用 |
| B 服务端转码 | 服务端（`ironrdp-client` / `vnc-rs`） | 解码 → 脏矩形 → `image` 编 WebP / JPEG → 推 canvas | 否（用客户端库） | 高（每帧编码） | 差（有损 + 帧率受限） | ✗ 仅当「前端完全不能跑 wasm」时备选 |
| C 自研服务端 | 服务端（`ironrdp-server` / `rustvncserver`） | 截屏（`xcap`）+ 输入注入（`enigo`）+ 会话管理 | **是** | 高 | 中 | ✗ 不在本期（见下） |

否决 B 的理由：把解码从浏览器搬回服务端，换来的是**更差的画质、更高的 CPU / 带宽**，还要自研脏矩形合并、码率自适应、剪贴板通道；而在 Next 16 + React 19 里跑 wasm 没有障碍（唯一要处理的是 `ssr: false` 与 `Content-Type`）。

否决 C 的理由（本轮实测的生态现状）：RDP 侧 `ironrdp-server 0.13.0` 自述为 *Extendable skeleton*，只有 TLS 安全层 + FastPath 输入 + bitmap（RDP 6.0 压缩），**没有服务端 NLA / 会话管理 / 多用户**；VNC 侧 `rustvncserver 2.2.1` 虽覆盖 RFB 3.8 + 11 种编码，但**无 TLS / 无 WebSocket / 无多用户会话管理**，且为个人项目。用它们替代 `xrdp` / `tigervnc` 需要自己补会话、桌面环境启动、Wayland portal 授权——工作量最大、风险最高，与「网页能访问即可」的目标不匹配。

### D2 浏览器端组件：VNC 用 noVNC，RDP 用 IronRDP WASM

| 维度 | VNC（采用） | RDP（采用） |
|---|---|---|
| 前端组件 | `@novnc/novnc`（`new RFB(canvas, wsUrl, opts)`） | `@devolutions/iron-remote-desktop` + `@devolutions/iron-remote-desktop-rdp@0.8.0` |
| 传输 | WS 二进制帧 = RFB 字节流，服务端**原样透传** | WS = RDP 字节流（WASM 内自建 TLS / CredSSP），服务端**原样透传**（帧形态由 §9.3 P0 spike 定版） |
| 鉴权 | VNC 认证（VNC password）由前端透传协商 | NLA / CredSSP 由 `credentialsCallback()` 提供 `{ username, password, domain }` |
| 剪贴板 | 文本（`clipboardPasteFrom`） | 文本 + 二进制（`setEnableClipboard`），P1 只开文本 |
| 只读模式 | `viewOnly: true` | 不注入输入事件（前端拦截） |
| 已知坑 | 无 | Web Component 依赖 `document` ⇒ 必须 `dynamic(..., { ssr: false })`；wasm 包 unpacked ≈ 5.9 MB ⇒ 路由级懒加载 + 强缓存 |
### D3 传输：WebSocket + 一次性票据（照抄 SSH 方案，票据多绑两个字段）

| 项 | SSH 方案 | 本方案 | 理由 |
|---|---|---|---|
| 票据绑定字段 | `user_id + session_id` | **`user_id + session_id + target_id + protocol`** | 会话 id 是 Snowflake，理论上可猜；多绑目标与协议，票据被挪用到别的主机直接失效 |
| TTL 环境变量 | `SSH_TICKET_TTL_SECS`（默认 60） | `DESKTOP_TICKET_TTL_SECS`（默认 60） | 两套通道互不影响 |
| WS 子协议 | 无（原始字节 + JSON 控制帧） | VNC：**`binary`**；RDP：按 IronRDP Web 传输要求（§9.3 P0 spike 定版） | noVNC 需要 `binary` 子协议才会用 `ArrayBuffer` 收帧 |
| 帧方向与类型 | 双向，二进制 + 文本控制帧 | 双向，**仅二进制**；收到文本帧按协议违规直接关闭并记 `protocol_violation` | 避免有人给字节流加 JSON 包装（会同时打断 noVNC 与 WASM） |
| 会话关闭 | `DELETE` + WS 断开双触发幂等 | 同（`ssh_routes.rs` L571 注释里的做法直接照搬） | 前端强制关、页面崩、网络断，三条路径都要能收敛 |

票据规则：`POST /api/ops/desktop/sessions`（Bearer，叠 auth + authz）→ `{ sessionId, ticket, ttl, protocol, viewOnly }`；`GET /api/ops/desktop/sessions/{sessionId}/ws?ticket=...` 校验通过即从 `DashMap` 移除（单次消费）；**不把 JWT 放进 URL**。

### D4 数据模型：新建 `ops_desktop_target` / `ops_desktop_session`，**不复用** `ops_connection` / `ops_ssh_target`

| 方案 | 改动面 | 风险 | 结论 |
|---|---|---|---|
| 复用 `ops_connection`（provider=desktop） | 要改 `ops::Provider`、`provider_options()`、`allowed_auth_types()`、`AuthKind`、采集下拉与表单联动 | 采集链路回归；「采集来源」下拉凭空多两项；`Provider::is_data_store()` 分支与既有单测连带改 | ✗ |
| 给 `ops_ssh_target` 加 `protocol` 列 | 一张表两种协议 | SSH 与图形桌面认证方式、能力、审计字段完全不同；SFTP / 监控 / 进程 kill 全都要判协议分支 | ✗ |
| 新建两表 | 新增 DDL + 3 层代码，SSH 与采集链路零改动 | 多一套 CRUD 与页面 | ✓ 采用 |

### D5 安全闸门（本方案唯一需要自研的「业务逻辑」）

| 闸门 | 默认值 | 实现位置 | 说明 |
|---|---|---|---|
| 总开关 | `OPS_DESKTOP_ENABLED=false` | service | 与 `OPS_CONTAINER_EXEC_ENABLED` 同款习惯；关闭时全部接口 503 |
| 私网 / 白名单校验（防 SSRF） | 仅私网段；可用 `DESKTOP_ALLOWED_CIDRS` 覆盖 | crate `remote-desktop` | **解析后的 IP** 参与校验，并且**用解析结果直连**（消除 DNS rebinding 的二次解析窗口）；不允许 0.0.0.0 / 组播 / 回环 |
| 端口白名单 | 5900 / 5901 / 3389（可配） | crate | 避免把中继当成任意 TCP 打洞器 |
| 单用户并发 | `DESKTOP_MAX_SESSIONS_PER_USER=2` | service | 开会话时计数，超限 429 |
| 单目标并发 | `ops_desktop_target.max_sessions`（默认 3） | service | 防止一台机被开满 |
| 空闲超时 | `DESKTOP_IDLE_TIMEOUT_SECS=900` | api 中继 | **不能用「无字节」判空闲**（VNC / RDP 静屏时确实没有字节），必须用 WS Ping/Pong 或前端心跳；实现取「N 秒内没有任何 WS 帧（含 Pong）」 |
| 会话最长时长 | P2（`DESKTOP_MAX_DURATION_SECS`） | api 中继 | 本期不强制 |
| 只读模式 | `view_only` 列 | **仅前端承诺** | ⚠️ 字节透明 ⇒ 服务端无法区分输入方向与图像方向，**只读不是服务端强制**。此限制必须写进页面提示与 §10.3，不能对外宣称「服务端只读」 |

### D6 后端 crate：`crates/remote-desktop`，**零第三方依赖、默认编译**

| 方案 | 优点 | 缺点 | 结论 |
|---|---|---|---|
| 新建 crate，不设 feature gate | 没有重依赖，可默认编进主构建；`cargo test -p remote-desktop` 独立可测 | 需要 env 开关兜住「默认不可用」 | ✓ 采用 |
| 照 `remote-shell` 用 feature gate（`desktop = []`） | 与 SSH 一致的显式开关 | 本 crate 无重依赖，gate 只增加调用方配置成本 | ✗ |

职责边界（**刻意切分**）：

- `crates/remote-desktop`：目标地址校验（`HostAllowlist`）、端口白名单、`connect()`、`RelayLimits` / `RelayStats` 类型、错误类型。**不依赖 axum**，只依赖 `tokio` / `thiserror` / `tracing`。
- `crates/api/src/desktop_relay.rs`：`WebSocket ↔ TcpStream` 双向泵（依赖 axum 的 `ws`），与 `ssh_routes::pump` 同构。
- `crates/service/src/desktop_service.rs`：CRUD、开关、配额、会话 hub（`DashMap`）、审计写库。

---

## 3. 数据模型

追加进现有 `apps/backend/src-tauri/crates/database/src/sql/terminal_module_migration.sql`（**不新建迁移文件、不新增迁移函数**），风格与既有段落一致：`{schema}` 占位、`IF NOT EXISTS`、`COMMENT ON TABLE`、软删 `deleted SMALLINT`、主键由应用层 Snowflake 生成（`utils::snowflake::next_id`，不用 `BIGSERIAL`）。

```sql
-- ==============================
-- ops_desktop_target：图形远程桌面目标（VNC / RDP）
-- ==============================
CREATE TABLE IF NOT EXISTS {schema}.ops_desktop_target (
    id BIGINT PRIMARY KEY,
    target_name VARCHAR(100) NOT NULL,
    protocol VARCHAR(16) NOT NULL,                 -- vnc / rdp
    host VARCHAR(255) NOT NULL,
    port INTEGER NOT NULL,                         -- vnc 默认 5900 / rdp 默认 3389
    asset_id BIGINT,                               -- 软引用资产台账，未绑定为 NULL
    credential_hint VARCHAR(128),                  -- 只放「VNC 密码（已配置）」这类提示
    auth_config_enc TEXT,                          -- base64(nonce + ciphertext)，只进不出
    view_only SMALLINT NOT NULL DEFAULT 0,         -- 前端强制只读（服务端不强制，见方案 §2 D5）
    max_sessions INTEGER NOT NULL DEFAULT 3,
    connect_timeout_secs INTEGER NOT NULL DEFAULT 10,
    description TEXT,
    enabled SMALLINT NOT NULL DEFAULT 1,
    last_connected_at TIMESTAMPTZ,
    last_error TEXT,
    created_by BIGINT, created_at TIMESTAMPTZ, updated_by BIGINT, updated_at TIMESTAMPTZ,
    deleted SMALLINT NOT NULL DEFAULT 0
);
COMMENT ON TABLE {schema}.ops_desktop_target IS '图形远程桌面目标（VNC / RDP）；凭证为 AES-256-GCM 密文，密钥来自 LLM_KEY_ENCRYPT_KEY';
CREATE UNIQUE INDEX IF NOT EXISTS uk_ops_desktop_target_name
    ON {schema}.ops_desktop_target (target_name) WHERE deleted = 0;
CREATE INDEX IF NOT EXISTS idx_ops_desktop_target_asset
    ON {schema}.ops_desktop_target (asset_id) WHERE deleted = 0;

-- ==============================
-- ops_desktop_session：图形远程桌面会话审计
-- ==============================
CREATE TABLE IF NOT EXISTS {schema}.ops_desktop_session (
    id BIGINT PRIMARY KEY,
    target_id BIGINT NOT NULL,
    user_id BIGINT NOT NULL,
    protocol VARCHAR(16) NOT NULL,
    state VARCHAR(16) NOT NULL,                    -- opening / active / closed / failed
    client_ip VARCHAR(64),
    started_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    ended_at TIMESTAMPTZ,
    bytes_in BIGINT NOT NULL DEFAULT 0,            -- 客户端 → 目标机
    bytes_out BIGINT NOT NULL DEFAULT 0,           -- 目标机 → 客户端
    close_reason VARCHAR(64),                      -- client_closed / target_closed / idle_timeout / forced / error
    error TEXT
);
COMMENT ON TABLE {schema}.ops_desktop_session IS '图形远程桌面会话审计（谁 / 何时 / 哪台 / 协议 / 字节数 / 关闭原因）；字节泵只存在于持有它的进程内';
CREATE INDEX IF NOT EXISTS idx_ops_desktop_session_user
    ON {schema}.ops_desktop_session (user_id, started_at DESC);
CREATE INDEX IF NOT EXISTS idx_ops_desktop_session_target
    ON {schema}.ops_desktop_session (target_id, started_at DESC);
```

> **不加物理外键**（与 `asset_ops_link.asset_id`、`ops_ssh_target.asset_id` 一致）：`asset_id` / `target_id` 的合法性由 service 层显式校验，避免租户 schema 重建与软删带来的外键阻塞。

`models.rs` 同步新增 `OpsDesktopTarget` / `OpsDesktopSession`：`auth_config_enc` 加 `#[serde(skip)]`；所有 `BIGINT` 字段按仓库约定 `#[serde(serialize_with = "i64_to_string", deserialize_with = "i64_from_string")]`，`Option<i64>` 用 `opt_i64_to_string`。---

## 4. 后端实现

### 4.1 分层与文件清单

| 层 | 文件 | 变更 |
|---|---|---|
| 根依赖 | `apps/backend/src-tauri/Cargo.toml` | **零新增第三方依赖**；仅在 `[workspace.dependencies]` 加内部 crate `remote-desktop = { path = "crates/remote-desktop" }` |
| 传输 crate | `crates/remote-desktop/{Cargo.toml, src/lib.rs}` | 新建（只依赖 `tokio` / `thiserror` / `tracing` / `serde`，**不依赖 axum**） |
| 数据 | `crates/database/src/sql/terminal_module_migration.sql` | 追加 §3 两表（幂等） |
| 数据 | `crates/database/src/models.rs` | `OpsDesktopTarget` / `OpsDesktopSession` |
| 服务 | `crates/service/src/desktop_service.rs` | 新建（CRUD + 开关 + 配额 + 会话 hub + 审计） |
| 服务 | `crates/service/src/lib.rs`、`crates/service/Cargo.toml` | `pub mod desktop_service;`、`remote-desktop.workspace = true` |
| API | `crates/api/src/desktop_ticket.rs` | 新建（照 `ssh_ticket.rs`，票据多绑 `target_id` / `protocol`） |
| API | `crates/api/src/desktop_relay.rs` | 新建（`WebSocket` 与 `TcpStream` 双向泵） |
| API | `crates/api/src/desktop_routes.rs` | 新建（9 REST + 1 WS） |
| API | `crates/api/src/lib.rs` | 3 个 `pub mod`；`desktop_open_router` / `desktop_ws_router` 装配与 `merge` |
| API | `crates/api/src/authz.rs` | `ROUTE_PERMS` 10 条 + `SERVICE_FORBIDDEN_ROUTES` 1 条（WS） |
| API | `crates/api/Cargo.toml` | `uuid.workspace = true`（票据）、`remote-desktop.workspace = true` |
| 文档 | `crates/apidoc/src/openapi.rs` | 登记 10 条 REST + DTO schema（WS 不登记） |
| 种子 | `database/src/sql/public_initial_data.sql` | §11.5：菜单 66 + 按钮 193–198 |
| 前端 | 见 §6 | `desktopService.ts`、`httpAdapter`、`/ops/desktop` 页面、`Sidebar` 图标 |

### 4.2 `crates/remote-desktop` 对外契约

```rust
pub enum DesktopProtocol { Vnc, Rdp }

impl DesktopProtocol {
    pub fn default_port(self) -> u16;              // Vnc 得到 5900，Rdp 得到 3389
    pub fn as_str(self) -> &'static str;            // "vnc" / "rdp"
    pub fn parse(raw: &str) -> Result<Self, DesktopError>;
}

/// 目标网段 + 端口白名单（`DESKTOP_ALLOWED_CIDRS` / `DESKTOP_ALLOWED_PORTS`）
pub struct HostAllowlist;

impl HostAllowlist {
    pub fn from_env() -> Result<Self, DesktopError>;
    /// 解析 → 校验（私网 / 白名单 / 拒绝 unspecified、multicast、loopback）→ 返回**直连用的** SocketAddr
    pub async fn resolve(&self, host: &str, port: u16) -> Result<SocketAddr, DesktopError>;
}

pub struct DesktopTargetSpec {
    pub host: String, pub port: u16, pub protocol: DesktopProtocol, pub timeout_secs: u64,
}

pub struct RelayLimits { pub idle_timeout_secs: u64, pub max_bytes: u64 }  // max_bytes = 0 表示不限
pub struct RelayStats  { pub bytes_in: u64, pub bytes_out: u64, pub close_reason: &'static str }

pub struct ProbeReport { pub protocol: DesktopProtocol, pub banner: Option<String>, pub rtt_ms: u128 }

/// 校验 + 解析 + 连接；用 resolve() 给出的 IP 直连（不做二次解析，消除 DNS rebinding 窗口）
pub async fn connect(spec: &DesktopTargetSpec, allow: &HostAllowlist) -> Result<TcpStream, DesktopError>;

/// 协议探活：VNC 读 RFB 版本串；RDP 发 TPKT + X.224 Connection Request 并读响应
pub async fn probe(spec: &DesktopTargetSpec, allow: &HostAllowlist) -> Result<ProbeReport, DesktopError>;
```

实现要点：

- **CIDR 匹配手写**（`struct Cidr { base: IpAddr, prefix: u8 }` + `contains()`），不引入 `ipnet`，保持零第三方依赖。
- `resolve()` 把「校验」与「连接」绑死：返回的 `SocketAddr` 就是 `TcpStream::connect` 的入参；否则白名单可以被 DNS 二次解析绕过。
- RDP 探活报文固定 19 字节：`03 00 00 13 0e e0 00 00 00 00 00 01 00 08 00 03 00 00 00`，读首个 TPKT 头即可判定「是不是 RDP 端口」。
- VNC 探活：读 12 字节，期望前缀 `RFB `（RFB 3.8 为 `RFB 003.008`）。
- 单测（无网络，`cargo test -p remote-desktop`）：CIDR 边界（10.0.0.0/8 命中、11.0.0.0 不命中、`::1` 拒绝）、端口白名单、`DesktopProtocol::parse` 大小写、`resolve()` 对 loopback / multicast / unspecified 的拒绝、探活报文常量长度。

> 依赖方向与本仓既有惯例一致：`remote-desktop` 不知道 `service` / `api`；`api` 只通过 `service` 间接使用它（与 `remote-shell` 之于 `ssh_service` 相同）。

### 4.3 `service::desktop_service`（会话 hub + 审计）

```rust
struct SessionEntry {
    user_id: i64, target_id: i64, protocol: DesktopProtocol,
    schema: String,                                // 开会话时 database::current_schema_name() 的快照
    cancel: Arc<Notify>,                           // DELETE / 配额回收时通知泵退出
    bytes_in: Arc<AtomicU64>, bytes_out: Arc<AtomicU64>,
}
static HUB: OnceLock<DashMap<i64, SessionEntry>> = OnceLock::new();
```

对外函数：

| 函数 | 职责 |
|---|---|
| `list_targets()` / `get_target(id)` | 列表 / 详情（`credential_hint` 只回提示串） |
| `create_target(req)` / `update_target(id, req)` / `delete_target(id)` | CRUD；密码走 `utils::crypto::encrypt_api_key`；软删 |
| `probe_target(id)` / `probe_draft(req)` | 建会话前验连通性（调 `remote_desktop::probe`） |
| `open_session(ctx, target_id)` | 开关 → 目标 enabled → 配额（用户 / 目标）→ `allowlist.resolve`（**提前失败**）→ 插 `ops_desktop_session(state=opening)` → 签票据 |
| `attach(session_id, ticket, user_id, protocol, target_id)` | 消费票据 → 逐字校验绑定字段 → `state=active` → 更新 `last_connected_at` |
| `close_session(session_id, user_id)` | `cancel.notify_waiters()`；幂等（已关闭直接 Ok） |
| `finish(session_id, stats, reason)` | 写审计（`bytes_in` / `bytes_out` / `close_reason` / `error`）并从 HUB 摘除 |

**关键点**：WS 路由没有 auth 中间件，线程本地租户上下文不可靠 ⇒ `finish()` 必须用 `database::with_schema(entry.schema, ...)` 还原上下文再写库（照 SSH 方案 §2 D5）。

### 4.4 API 层装配（照 `ssh_open_router` / `ssh_ws_router` 范式）

```rust
let desktop_state = Arc::new(desktop_routes::DesktopRouterState { tickets: desktop_ticket::store() });

// 只有 REST 这一支叠 auth / authz；WS 靠一次性票据
let desktop_open_router = Router::new()
    .route("/api/ops/desktop/sessions", post(desktop_routes::open_session))
    .with_state(desktop_state.clone())
    .layer(middleware::from_fn(authz::authz_middleware))
    .layer(middleware::from_fn(auth_middleware));

let desktop_ws_router = Router::new()
    .route("/api/ops/desktop/sessions/{sessionId}/ws", get(desktop_routes::session_ws))
    .with_state(desktop_state);
```

`desktop_relay::pump` 签名与要点：

```rust
pub async fn pump(
    socket: WebSocket,
    stream: TcpStream,
    limits: RelayLimits,
    bytes_in: Arc<AtomicU64>,
    bytes_out: Arc<AtomicU64>,
    cancel: Arc<Notify>,
) -> &'static str;   // 返回 close_reason
```

- `tokio::select!` 三路：WS 帧 / TCP 读 / `cancel.notified()`。
- WS 只接受 `Binary` / `Ping` / `Pong` / `Close`；收到 `Text` 立刻关闭并返回 `protocol_violation`。
- TCP 到 WS：`Message::Binary(bytes.into())`；WS 到 TCP：`stream.write_all()`，**不缓冲、不聚合、不切包**。
- 字节计数同向：`bytes_in` = 客户端到目标机（与审计列同向）。
- 空闲判定用「最后一次任意 WS 帧（含 Pong）时间」，后台 30s tick 检查；**不能**用「TCP 无字节」判空闲（静屏时 VNC / RDP 本来就没数据）。
---

## 5. API 契约

### 5.1 路由一览（10 条 REST + 1 条 WebSocket）

| # | 方法 | 路径 | 权限点 | 装配位置 | 说明 |
|---|---|---|---|---|---|
| 1 | GET | `/api/ops/desktop/targets` | `desktop:target:list` | 主 protected router | 目标列表 |
| 2 | GET | `/api/ops/desktop/targets/{id}` | `desktop:target:list` | 主 protected router | 目标详情 |
| 3 | POST | `/api/ops/desktop/targets` | `desktop:target:create` | 主 protected router | 新建（VNC 密码以密文入库） |
| 4 | PUT | `/api/ops/desktop/targets/{id}` | `desktop:target:update` | 主 protected router | 编辑 |
| 5 | DELETE | `/api/ops/desktop/targets/{id}` | `desktop:target:delete` | 主 protected router | 软删 |
| 6 | POST | `/api/ops/desktop/targets/test` | `desktop:target:test` | 主 protected router | 草稿探活（未保存也能测） |
| 7 | POST | `/api/ops/desktop/targets/{id}/probe` | `desktop:target:test` | 主 protected router | 已存目标探活 |
| 8 | GET | `/api/ops/desktop/sessions` | `desktop:session:list` | 主 protected router | 会话审计列表 |
| 9 | POST | `/api/ops/desktop/sessions` | `desktop:session:open` | **desktop_open_router**（叠 auth + authz） | 开会话并签发票据 |
| 10 | DELETE | `/api/ops/desktop/sessions/{sessionId}` | `desktop:session:close` | 主 protected router | 强制关闭（幂等） |
| 11 | GET | `/api/ops/desktop/sessions/{sessionId}/ws` | `desktop:session:attach` | **desktop_ws_router**（不叠 auth，票据鉴权） | WS 中继 |

请求 / 响应形状（`POST /api/ops/desktop/sessions`）：

```json
{ "targetId": "1846723456789012", "viewOnly": false }
```

```json
{
  "code": 0,
  "data": {
    "sessionId": "1846723456789013",
    "ticket": "9f2c...（uuid v4，60s 内单次有效）",
    "ttl": 60,
    "protocol": "vnc",
    "viewOnly": false,
    "target": { "id": "1846723456789012", "name": "测试机-桌面", "host": "10.20.1.31", "port": 5900 },
    "vncPassword": "仅当平台代管 VNC 凭证时出现（见 §10.3 的边界说明）"
  }
}
```

> **为什么响应里会出现 VNC 密码**：RFB 的认证发生在**浏览器与目标机之间**，平台只转发字节，无法替前端完成握手。所以密码**必然**要到达前端；落库加密防的是「拖库」，不是「防发起会话的用户看到自己的密码」。默认建议**不存密码**（前端弹框输入），仅在「统一代管」场景才填。

### 5.2 WebSocket 帧协议（**字节透明**）

| 项 | 规则 |
|---|---|
| 子协议 | VNC：客户端声明 `Sec-WebSocket-Protocol: binary`（noVNC 默认行为），服务端必须**原样回显**该子协议；RDP：按 `iron-remote-desktop-rdp` 的 Web 传输要求（§9.3 P0 定版）。**实现口径（2026-12-25 起）**：`select_subprotocol()` 优先回显 `binary`，客户端没请求 `binary` 时回显它请求的**第一个**，客户端不请求则不下发（旧写法 `ws.protocols(["binary"])` 对不请求 binary 的客户端一个子协议都不回，见 §9.3.1 S2 注） |
| 客户端 → 服务端 | `Binary` 帧 = RFB / RDP 原始字节，**原样** `write_all` 到 TCP；`Text` 帧 = 协议违规，立即关闭（code 4400） |
| 服务端 → 客户端 | TCP 读到的字节**原样**包成 `Binary` 帧；不做合并、不做分包、不加帧头 |
| **上游（两条）** | VNC：目标机 TCP（`desktop_relay::pump`）；**RDP = 拓扑 B（§9.3.3）**：平台 → Devolutions Gateway `/jet/rdp`（`desktop_relay::pump_ws`）。浏览器侧规则两条上游完全一致，只是「原样写上游」的目标从 TCP 换成网关那条 WS；验签与连目标 3389 由网关负责 |
| 心跳 | 服务端每 30s 发一次 `Ping`；收到任意帧（含 `Pong`）刷新空闲计时 |
| 关闭码 | `1000` 正常；`1008` 票据无效/过期；`1011` 目标断开；`4400` 协议违规（收到文本帧）；`4408` 空闲超时；`4429` 并发超限；`4502` 后端连不上目标 |
| 不支持的帧 | `Ping` / `Pong` 透传处理（由 axum 自动回 Pong），`Close` 立即收敛并写审计 |

### 5.3 错误口径

| HTTP | 触发条件 | 中文文案 |
|---|---|---|
| 400 | `protocol` 不在枚举 / `targetId` 非法 / `view_only` 与 `viewOnly` 冲突 | `无效的参数：{detail}` |
| 403 | 权限点缺失；目标不在允许网段 / 端口白名单 | `无权访问该目标：{reason}` |
| 404 | 目标已软删 / 跨租户访问 | `目标不存在` |
| 401 | 票据无效、已过期或已被消费 | `票据无效或已过期，请重新打开会话` |
| 429 | 单用户 / 单目标并发超限 | `并发会话已达上限（当前上限 {limit}），请先关闭其他会话` |
| 502 | `connect` / `probe` 失败；**RDP 拓扑 B 下还包括平台连不上 Devolutions Gateway**（WS 升级前建连失败，§9.3.3） | `目标不可达：{host}:{port}（{io_error}）` / `连接 Devolutions Gateway 失败：网关未启动 / 端口不可达 / 地址不是 /jet/rdp 入口` |
| 503 | `OPS_DESKTOP_ENABLED=false`；**RDP 且未配置 Devolutions Gateway**（`DESKTOP_GATEWAY_URL` / `_PROVISIONER_KEY` 缺任一项、私钥读不到或解析不了） | `远程桌面功能未启用（OPS_DESKTOP_ENABLED=false）` / `RDP 需要 Devolutions Gateway（DESKTOP_GATEWAY_URL / DESKTOP_GATEWAY_PROVISIONER_KEY 未配置）` |
| 504 | 连接超时（`connect_timeout_secs`） | `连接目标超时（{secs}s）` |

> 全部错误经 `ApiError` + `ApiResponse` 统一包装，沿用 `ssh_routes.rs::map_service_error` 的写法；**不把凭证明文 / 密文 / 目标 IP 之外的内部细节放进响应**。

---

## 6. 前端实现

### 6.1 依赖与加载策略

| 包 / 资源 | 用途 | 加载方式 |
|---|---|---|
| `@novnc/novnc` | VNC 渲染 + RFB 协议 | `dynamic(() => import('@/components/desktop/VncViewer'), { ssr: false })` |
| `@devolutions/iron-remote-desktop` | 协议无关 Web Component（canvas / 输入 / 剪贴板） | 同上，仅 RDP 分支加载 |
| `@devolutions/iron-remote-desktop-rdp@0.8.0` | RDP 后端（WASM） | 同上；wasm 产物放 `apps/web/public/ironrdp/`，由 Next 静态直出 |
| `next.config` | 保证 `*.wasm` 的 `Content-Type: application/wasm` | `headers()` 加一条 `source: '/ironrdp/:path*.wasm'` |

三条硬性注意：

1. **必须 `ssr: false`**：`iron-remote-desktop` 是 Web Component（依赖 `document` / `customElements`），SSR 直接崩。
2. **包体大**：`iron-remote-desktop-rdp` unpacked 约 5.9 MB ⇒ 路由级懒加载 + `Cache-Control: public, max-age=31536000, immutable`。
3. **只读是前端承诺**：`viewOnly` 只关掉输入事件与 `RFB` 的 `viewOnly` 选项；服务端字节透明，无法强制（§2 D5 / §10.3）。

### 6.2 服务层（`apps/web/src/services/desktopService.ts`）

| 函数 | HTTP 命令（`httpAdapter` 键） |
|---|---|
| `listDesktopTargets()` | `get_desktop_targets` |
| `getDesktopTarget(id)` | `get_desktop_target` |
| `createDesktopTarget(req)` | `create_desktop_target` |
| `updateDesktopTarget(id, req)` | `update_desktop_target` |
| `deleteDesktopTarget(id)` | `delete_desktop_target` |
| `probeDesktopTarget(id)` | `probe_desktop_target` |
| `probeDesktopDraft(req)` | `probe_draft_desktop_target` |
| `listDesktopSessions(query)` | `get_desktop_sessions` |
| `openDesktopSession(req)` | `open_desktop_session` |
| `closeDesktopSession(sessionId)` | `close_desktop_session` |
| `buildDesktopWsUrl(sessionId, ticket)` | **不进 `httpAdapter`**（照 `buildSshWsUrl` 的写法与注释） |

### 6.3 页面与组件（`/ops/desktop`）

| 组件 | 职责 |
|---|---|
| `DesktopTargetList` | 左侧列表：协议徽标（VNC / RDP）、状态灯（最近连接成功/失败）、只读标记、`?target=<id>` 直达 |
| `DesktopViewer` | 右侧容器：按 `protocol` 切换 `VncViewer` / `RdpViewer`；顶栏（全屏 / 适应窗口 / 只读切换 / 剪贴板开关 / 断开） |
| `VncViewer` | `new RFB(canvas, wsUrl, { credentials })`；`viewOnly` / `scaleViewport` / `clipViewport`；监听 `connect` / `disconnect` / `securityfailure` / `clipboard` |
| `RdpViewer` | `element.module = RdpBackend`；`configBuilder().withDestination(host).withServerUrl(wsUrl)`；`credentialsCallback(() => ({ username, password, domain }))`；`ready` 事件里 `setEnableClipboard(true)`、`resize()` |
| `TargetDialog` | 新建 / 编辑：协议切换时自动填默认端口（5900 / 3389）、VNC 密码、只读、并发上限、资产绑定 |

### 6.4 票据与 URL

- `openDesktopSession()` 拿到 `ticket` 后**立即**建 WS（票据 60s 内单次有效，禁止预取 / 缓存）。
- URL 形如 `wss://<host>/api/ops/desktop/sessions/<sessionId>/ws?ticket=<ticket>`，与 `buildSshWsUrl` 同一份实现思路（跟随 `API_BASE` 的 http/https 推导 ws/wss）。
- 页面卸载 / 主动断开 → `closeDesktopSession()`（幂等）；服务端在 WS 断开时同样写审计，两条路径都能收敛。

### 6.5 四类降级提示（与容器终端同款口径）

| 场景 | 判定 | 提示 |
|---|---|---|
| 无权限 | `openDesktopSession` 返回 403 | `无远程桌面权限，请联系管理员分配 desktop:session:open` |
| 开关关闭 | 返回 503 | `远程桌面功能未启用（OPS_DESKTOP_ENABLED=false）` |
| 目标不可达 | 返回 502 / 504 或 WS 关闭码 `4502` | `目标不可达：{host}:{port}`（附「先点『测试连通性』」引导） |
| 前端加载失败 | wasm / 组件 import 失败 | `远程桌面组件加载失败，请刷新重试（RDP 需支持 WebAssembly 的浏览器）` |
| RDP 握手失败 | `IronError.kind()`（0–6） | 见下方「IronError 翻译口径」 |

**IronError 翻译口径**（`apps/web/src/components/Ops/ironError.ts`，原在 `RdpViewer.tsx` 内）

- `IronError` 只有 `kind()` / `backtrace()` / `rdcleanpathDetails()`，**没有 `message`**（`@devolutions/iron-remote-desktop@0.12.1/index.d.ts:191-220`），所以**禁止**写 `err.message ?? String(err)`（会打出 `代理连接失败（[object Object]）`，2026-12-25 已修）。
- 上屏形态：`<kind 中文>（<rdcleanpathDetails 四项>；<一句话根因>）。<可操作说明>`；根因取 `Error.message` → `backtrace()` 里最后一条 `Caused by:` / `Error:` 行（截断 200 字）→ `JSON.stringify` → `String()`，全部 `try/catch`（跨 WASM 边界可能抛）。
- `kind=4 / 5` 必须附「平台中继是裸 TCP 字节桥，需 Devolutions Gateway（或改用 VNC 目标）」（§9.3.1 S1）；`rdcleanpathDetails.httpStatusCode` 按 §4.2 / §5.3 契约翻成 401「票据无效或已过期」/ 502「目标不可达」等。
- `hint`（含 §9.3 S1 结论）与 `error` **同时可见**：`RdpViewer` 早先写成 `hint && !error`，把唯一可操作的提示在出错时藏掉了，已改。
- 诊断信息只进 `console.warn`（`ironErrorSnapshot()`，`backtrace` 截 2000 字）；**中继地址展示前必须去掉 `?ticket=`**，票据与 RDP 密码不进界面 / 日志（§6.4 / §10.3）。
- **脱敏是强制的（2026-12-25 补）**：`backtrace()` 里带着完整中继 URL（`…/ws?ticket=<uuid>`），直接上屏并 `console.warn` 等于把一次性票据打进界面与日志。`ironError.ts` 的 `redactSecrets()` 在**唯一读出点**（`readBacktrace` / `extractRawText`）统一把 `ticket|token|password|passwd|pwd|secret=`、`Bearer …`、JSON/`k: v` 形态的值换成 `***`，并固定「**先脱敏 → 再截断**」（先截断会留下半截可用的票据）；URL 路径保留（排查要看路由）。`describeIronError(err, { relayUrl })` 还会把详情里与抬头重复的中继地址折叠成「中继 WS」。
- **服务端拒绝原因必须落日志（2026-12-25 补）**：浏览器 WebSocket API 拿不到握手状态码（只报「连接关闭」），所以 `desktop_routes::session_ws` 在三个拒绝点各写一条 `warn!`（票据无效/已过期/已消费 → 401、`attach_session` 失败 → 409/404、`open_stream` 失败 → 502）。**日志里不出现票据值**。

---

## 7. 菜单与权限种子（四处逐字对齐）

### 7.1 `crates/api/src/authz.rs`

`ROUTE_PERMS` 追加 11 条（10 REST + 1 WS 也要登记，否则 `audit_route_coverage()` 会报「code-only 路由」）：

```rust
// ===== 图形远程桌面（VNC / RDP）=====
// 权限点遵守「模块:资源[:动作]」：desktop:target:* / desktop:session:*
("GET", "/api/ops/desktop/targets", "desktop:target:list"),
("GET", "/api/ops/desktop/targets/{id}", "desktop:target:list"),
("POST", "/api/ops/desktop/targets", "desktop:target:create"),
("POST", "/api/ops/desktop/targets/test", "desktop:target:test"),
("PUT", "/api/ops/desktop/targets/{id}", "desktop:target:update"),
("DELETE", "/api/ops/desktop/targets/{id}", "desktop:target:delete"),
("POST", "/api/ops/desktop/targets/{id}/probe", "desktop:target:test"),
("GET", "/api/ops/desktop/sessions", "desktop:session:list"),
("POST", "/api/ops/desktop/sessions", "desktop:session:open"),
("DELETE", "/api/ops/desktop/sessions/{sessionId}", "desktop:session:close"),
("GET", "/api/ops/desktop/sessions/{sessionId}/ws", "desktop:session:attach"),
```

`SERVICE_FORBIDDEN_ROUTES` 追加 1 条（WS 属于「浏览器直连、不应经 service 内部调用」的通道）：

```rust
("GET", "/api/ops/desktop/sessions/{sessionId}/ws"),
```

- **不加** `PUBLIC_ROUTES_DECL`：全部受保护（WS 的「免 auth 中间件」是靠票据 + 单独装配，不是公开路由）。
- `audit_route_coverage()` 必须 0 警告；`cargo test -p api authz` 里「`SERVICE_FORBIDDEN_ROUTES` 必须在 `ROUTE_PERMS` 登记」的断言自动覆盖 WS 那条。

### 7.2 `public_initial_data.sql` 新增 §11.5（必须位于「12. 默认角色菜单关联」之前）

> 现状：菜单 62（`/ops/terminal`）、63（容器终端）、64（`/ops/monitor`）、65（`/ops/sftp`）已占用；按钮 166–192 已占用。本方案取**菜单 66**、按钮 **193–198**。实施前用一条 SQL 复核：`SELECT id, menu_name, order_num FROM public.sys_menu WHERE parent_id = 7 ORDER BY order_num;`

```sql
-- ==============================
-- 11.5 运维终端（图形远程桌面 VNC / RDP）菜单（菜单 + 按钮）
-- 说明：与运维采集 / SSH 终端共用目录 7；按钮行的 command_name / http_method / http_path
--       必须与 §5.1 逐字一致，否则 authz 启动自检会把它们算成「code-only 路由」。
-- ==============================
INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 66, '远程桌面', 7, '/ops/desktop', '/ops/desktop/page', 'IconDeviceDesktop', 7, true, 'desktop:target:list', 2, false, 'get_desktop_targets', 'GET', '/api/ops/desktop/targets', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 66);

INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 193, '新增桌面目标', 66, NULL, NULL, NULL, 1, true, 'desktop:target:create', 3, true, 'create_desktop_target', 'POST', '/api/ops/desktop/targets', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 193);
INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 194, '编辑桌面目标', 66, NULL, NULL, NULL, 2, true, 'desktop:target:update', 3, true, 'update_desktop_target', 'PUT', '/api/ops/desktop/targets/{id}', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 194);
INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 195, '删除桌面目标', 66, NULL, NULL, NULL, 3, true, 'desktop:target:delete', 3, true, 'delete_desktop_target', 'DELETE', '/api/ops/desktop/targets/{id}', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 195);
INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 196, '测试连通性', 66, NULL, NULL, NULL, 4, true, 'desktop:target:test', 3, true, 'probe_desktop_target', 'POST', '/api/ops/desktop/targets/{id}/probe', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 196);
INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 197, '打开桌面会话', 66, NULL, NULL, NULL, 5, true, 'desktop:session:open', 3, true, 'open_desktop_session', 'POST', '/api/ops/desktop/sessions', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 197);
INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 198, '桌面接入(WS)', 66, NULL, NULL, NULL, 6, true, 'desktop:session:attach', 3, true, 'attach_desktop_session', 'GET', '/api/ops/desktop/sessions/{sessionId}/ws', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 198);
```

### 7.3 前端两处映射

- `apps/web/src/utils/adapters/httpAdapter.ts`：在 §「运维终端（SSH）」之后新增 §「图形远程桌面」，10 条命令（与 §6.2 表格逐字一致），并保留同款注释「WS 通道走 `buildDesktopWsUrl`，不经过本映射表」。
- `apps/web/src/components/Sidebar.tsx` 的 `ICON_MAP`：新增 `IconDeviceDesktop`（Tabler），与菜单 66 的 `icon` 字段逐字对应。
---

## 8. 任务拆分与验收

| 阶段 | 任务 | 产出 | 验收 |
|---|---|---|---|
| **P0 spike**（1–3 天，**先做，决定后续形态**） | 见 §9.3 的 6 条 | 一页结论记录（§9.3 表格）+ 一个 80 行的 axum WS 泵样例 | 6 条全部有明确结论；若不通过则按 §9.3 的分叉决策执行 |
| **P1 后端**（≈1 周） | DDL + models + `remote-desktop` crate + `desktop_service` + `desktop_ticket` + `desktop_routes` + `desktop_relay` + `authz` 登记 + 种子 SQL + apidoc | 10 REST + 1 WS 全部可 curl 调通；`cargo test` 全绿 | §0.3 后端 / 安全 / 数据三条 |
| **P2 前端**（≈1 周） | `desktopService.ts` + `httpAdapter` + `/ops/desktop` 页面 + `VncViewer` + `RdpViewer` + 四类降级 + 菜单图标 | 页面可用：VNC 与 RDP 各能连上并操作 | §0.3 前端条 |
| **P3 增强**（可选） | 会话最长时长、二进制剪贴板、文件传输（RDP `RdpFileTransferProvider`）、水印、会话录屏（保留 WS 字节流写文件 + 回放） | — | 另立清单 |

---

## 9. 验证矩阵

### 9.1 自动化

| 命令 | 覆盖 |
|---|---|
| `cargo test -p remote-desktop` | CIDR / 端口白名单 / `DesktopProtocol::parse` / `resolve()` 拒绝分支 / 探活报文常量 |
| `cargo test -p service desktop` | 配额（用户 / 目标）、开关关闭、`finish()` 的 `with_schema` 还原、软删 |
| `cargo test -p api desktop` | 路由模板、`map_service_error` 映射、票据绑定字段校验 |
| `cargo test -p api authz` | `ROUTE_PERMS` / `SERVICE_FORBIDDEN_ROUTES` / `audit_route_coverage()` |
| `cargo test -p apidoc` | 10 条 REST 的 OpenAPI 结构（WS 不登记） |
| `cargo check -p service -p api` | 装配正确 |
| `pnpm --filter web exec tsc --noEmit` | 前端类型 0 错误 |

### 9.2 手工冒烟（实施的最后一关）

1. `OPS_DESKTOP_ENABLED=false` 起服务 ⇒ `/api/ops/desktop/targets` 返回 503 且中文文案正确。
2. 置 `true`，新建一个 VNC 目标（`10.20.1.31:5900`）⇒ 点「测试连通性」返回 `RFB 003.008` 横幅与 RTT。
3. 新建一个**公网**目标（如 `8.8.8.8:3389`）⇒ 建会话被拒（403，提示不在允许网段），**不是**连上再断。
4. 用 `?target=<id>` 直达，打开 VNC 会话，拖窗口 / 打字 / 复制粘贴文本，关页面后 `ops_desktop_session` 出现 `closed` 行且 `bytes_in/out` 非 0。
5. 同一用户开 3 个会话（上限 2）⇒ 第 3 个 429；关掉一个后可再开。
6. `DELETE /sessions/{id}` 后 WS 立刻收到关闭（码 1000），审计 `close_reason=forced`。
7. 把 VNC 服务停掉再开会话 ⇒ 502 + 中文提示；页面出现「目标不可达」降级。
8. RDP 目标同样跑一遍 3–7（用 Windows 机或 `xrdp`）。

### 9.3 P0 spike 验收口径（**本方案能否成立的分水岭**）

目标：在不写任何业务代码的前提下，验证「自研 WS 泵 + 现成前端组件」这条链路真实可用。做法是用一个 80 行的 axum 路由（`/spike/ws?dst=host:port`，不鉴权、只在本机跑）把 WS 直接桥到 TCP，然后让官方 demo 连上来。

| # | 待验证事项 | 判定标准（**可判定，不接受「差不多」**） | 不通过怎么办 |
|---|---|---|---|
| S1 | `@devolutions/iron-remote-desktop` 的 WS 传输能否连「裸 TCP 桥」 | 用 `npm i` 装 `@devolutions/iron-remote-desktop@0.8.x` + `-rdp@0.8.0`，`RdpBackend` 连接到本地桥后 **canvas 出现真实桌面画面**；同时记录 `ConfigBuilder` 实际可用的字段名（`withServerUrl` / `withDestination` 是否存在、语义） | 改用 **Devolutions Gateway 免费版**（`jet`）作为 WS ↔ RDP 代理，平台侧只连 Gateway；协议解析仍在浏览器，仍属「不研发协议服务端」 |
| S2 | WS 子协议 / 帧形态 | 抓包或加日志确认：客户端是否要求特定 `Sec-WebSocket-Protocol`、帧是否为「一个 WS 帧 = 一段 RDP 字节」的裸字节；若是 envelope 则记录封装格式 | 有 envelope 时：中继层加最小解包/回包（仍无需理解 RDP PDU），并把结论写回 §5.2 |
| S3 | `xrdp` 与 WASM 客户端的兼容性 | `xrdp.ini` 置 `security_layer=tls` 后：Windows 自带的 `mstsc` 与 WASM 客户端**都能**登录到桌面；再试默认 `negotiate`（含 NLA）并记录是否可用 | 只能用 `tls` 就写进目标机清单（`远程桌面目标机（xrdp+TigerVNC）安装与安全配置清单.md` §4）；若连 `tls` 也不通，RDP 资产本期先不做 |
| S4 | noVNC 与 TigerVNC | `new RFB(canvas, 'ws://127.0.0.1:PORT/spike/ws?dst=...')` 能出画面、能打字、能双向文本剪贴板（`clipboardPasteFrom` 生效） | 换 `x11vnc` 或调整 TigerVNC 编码（`-Tight` / `-ZRLE`）后复测；noVNC 侧无需改代码 |
| S5 | 性能基线 | 1080p 静态桌面：中继进程 CPU < 3%，单会话内存增量 < 5 MB；视频/滚动场景下 CPU 仍由目标机编码主导（中继不成为瓶颈） | 若中继 CPU 异常，检查是否误加了缓冲/拷贝（`Vec` 复制、`Bytes` 拼接） |
| S6 | 票据与关闭收敛 | 票据 60s 内可用、复用第二次被拒（409）；`DELETE` 后 WS 在 1s 内关闭；WS 断开后审计行落 `closed`。可在 spike 里用最小内存版票据验证 | 说明「关闭联动」设计需调整（如改用 `CancellationToken` 而非 `Notify`） |

**结论记录模板**（spike 完成后原样填进本节的表下，作为方案定稿依据）：

```text
S1 结论：通过 / 不通过（走 Gateway）｜ConfigBuilder 实际字段：____
S2 结论：裸字节 / envelope（格式：____）｜子协议：____
S3 结论：xrdp tls=可用 / negotiate=可用 / 均不可用｜WASM 客户端版本：____
S4 结论：noVNC 出图=是/否｜剪贴板=是/否｜使用的编码：____
S5 结论：中继 CPU=__%｜单会话内存增量=__MB
S6 结论：票据单次消费=是/否｜DELETE 到 WS 关闭=__ms
结论日期：____  执行人：____
```

#### 9.3.1 实机结论（2026-12-25，Linux 主机 + Xtigervnc `:1`，无桌面环境）

自验目标 `vnc-self-97` = `192.168.0.97:5901`（Xtigervnc `:1`，1280×800，`-SecurityTypes VncAuth`，只跑了 `xclock` / `xlogo` / `xev`）；服务端 `target/debug/assets-server`（`0.0.0.0:3001`）；浏览器 `google-chrome --headless` + Playwright（`/tmp/e2e_vnc2.cjs`，日志 `/tmp/e2e_vnc2.log`）。

| # | 实际结论 | 证据 |
|---|---|---|
| S1 | **不通过（RDP 侧，走 Gateway 分支）** | `RdpBackend` 的 WS 传输不是裸字节泵：`ConfigBuilder` 实机字段（读 `node_modules` 里 `@devolutions/iron-remote-desktop@0.12.1` + `-rdp@0.8.0` 产物核对）是 `withDestination` / `withProxyAddress` / `withAuthToken`（三者必填，缺一 `build()` 直接抛）+ `withUsername` / `withPassword` / `withServerDomain` / `withDesktopSize` / `withWebSocketProtocols` / `withExtension`，**没有** `withServerUrl`；其中 `withProxyAddress` 的语义是 **RDCleanPath 代理（Devolutions Gateway）**，不是任意 WS↔TCP 桥。平台中继按 §D1 只做字节透明转发，没有 Gateway 时握手就停，浏览器拿不到 RDP 画面（前端 `RdpViewer` 已按此把失败翻译成「需 Gateway」提示） ⇒ 按本节「不通过怎么办」改挂 **Devolutions Gateway（`jet`）**，`withProxyAddress` 指向 Gateway |
| S2 | **裸字节** | 连接后第一帧 12 B 即 `RFB 003.008\n`；服务端原样回显子协议；发 `Text` 帧 → 立即 4400 关闭（`close_reason=protocol_violation`） |
| S3 | **未验证**（被 S1 阻塞；C0 后继见 §9.3.3 G6） | 无 Gateway、无 xrdp 目标机，`xrdp.ini` 的 `tls` / `negotiate` 组合未上机。**2026-12-25 C0 spike 补记**：`security_layer=negotiate` 下 IronRDP WASM 经 Devolutions Gateway 可拉起 xrdp 登录框（`withUsername` 预填用户名，密码在 xrdp 会话选择框里再填），`mstsc` 侧与 NLA 未单独测 |
| S4 | **通过（出图 + 打字）**，剪贴板未测 | 浏览器 canvas 出现 xclock / xlogo / xev 三个窗口（截图 `/tmp/e2e_vnc2_connected.png`）；在远端 xev 窗口键入 `CLINE` → 目标机 `xev` 记录 `keysym 0x43/0x4c/0x49/0x4e/0x45` 的 `KeyPress`；编码由 TigerVNC 与 noVNC 自协商（主端不关心） |
| S5 | 未做严格采样 | 单会话中继期间 API 进程 RSS `103.2 MB → 103.5 MB`（整进程口径，含其它路由）；CPU 未单独采样 |
| S6 | **通过** | 同一票据第二次升级 → `401 会话票据无效或已过期`；`DELETE /sessions/{id}` → WS **12 ms** 内收到 `1000 closed by user`；WS 断开后审计行 `closed` 且 `bytes_in/bytes_out` 非 0（浏览器会话 `388 / 7922`） |

> 由 S1 ⇒ 分叉决策第 2 条生效：**VNC 按本方案交付；RDP 未闭环，必须等 Gateway 接入后再放量**（前端 `DesktopViewer` 的 `rdp` 分支**已接线** `RdpViewer` / IronRDP WASM，但没有 Gateway 时握手必然停在 WS 建连阶段，失败文案按 §6.5 翻成「需 Devolutions Gateway」，见 §11.2 L3）。完整证据与偏差清单见 §11.5。
>
> **2026-12-25 后继**：C0 spike 已在真实 Devolutions Gateway 上跑通「浏览器 → Gateway → xrdp 3389」并出图（含 `wss` 与令牌签发），参数集见 **§9.3.3**；平台侧的接线（票据 → Gateway 令牌 → 中继）随 C1/C2 落地。

**分叉决策**（spike 结束后必须二选一，不允许悬空）：

- S1–S4 全通过 ⇒ 按本方案 P1 → P2 推进。
- S1 不通过 ⇒ RDP 侧改挂 Devolutions Gateway（免费版），平台只做「票据 + 到 Gateway 的 WS 中继」；其余章节不变（VNC 侧不受影响）。
- S3 完全不通过且不接受 Gateway ⇒ RDP 资产本期不做，只交付 VNC；或退到 §2 D1 方案 B（服务端转码），另立文档。

#### 9.3.2 S1 失败面排查表（RDP `kind()=4/5` 的五种落点）

`kind()=5`（ProxyConnect）且 `rdcleanpathDetails()` 为空 ⇒ 失败发生在 **WebSocket 建连阶段**，还没走到 RDCleanPath 交换。浏览器 WebSocket API 拿不到握手状态码，A–D 四种落点在客户端**都只显示 `WebSocket is Closed`**（E 在 101 之后、带 details），所以必须靠服务端日志（2026-12-25 起 `session_ws` 各拒绝点都有 `warn!`，票据值不进日志）区分：

| 代号 | 落点 | 客户端可见 | 服务端证据 | 处理 |
|---|---|---|---|---|
| A | 票据过期 / 已消费（401） | `failed to connect to … (WebSocket is \`Closed\`)`，无 details | `warn! … 票据无效 / 已过期 / 已消费（401）`（**不带票据值**） | 断开后重新连接换新票据；RDP 路径在「签票 → 开 WS」之间要做 5 MB 级动态 import + WASM 编译，60s TTL 有超期风险（须预热 WASM） |
| B | `open_stream()` 失败（502） | 同上 | `warn! … 目标建连失败（502）` + `ops_desktop_target.last_error` | 先点「测试连通性」；查准入（`DESKTOP_ALLOWED_CIDRS` / `_PORTS`）与目标机防火墙 |
| C | 路由 / 版本不匹配（404） | 同上 | **无任何 `warn!`**（请求根本进不到 handler） | 确认跑的是带 `/api/ops/desktop/sessions/{sessionId}/ws` 的最新二进制（`cargo build -p assets-platform`），别用旧进程 |
| D | 101 后立刻关闭 | 同上（可能伴随 close code 4400 / 4408 / 4502） | 审计行 `close_reason`（`protocol_violation` / `idle_timeout` / `target_closed` …） | 子协议改为回显客户端（§5.2）；`Text` 帧违规 → 4400；空闲 30s×N → 4408 |
| E | **拓扑 B 专属**：平台 ↔ 网关这一跳或网关那一跳失败（§9.3.3） | `kind()=4/5` + `rdcleanpathDetails()`（如 `代理 HTTP 401`）；HTTP 阶段失败则是 `POST /sessions` 503/400 或 WS 升级 502 | 平台日志：`RDP 需要 Devolutions Gateway（… 未配置）`（503）、`RDP 代理令牌签发失败（503）`、`Devolutions Gateway 建连失败（502）`；网关日志：`bad token: failed to verify token signature using main provisioner key`（G3：私钥不是网关 provisioner 那把） / `processing cleanpath PDU` | 平台侧：`DESKTOP_GATEWAY_URL` 是否指向网关 **HTTP 口 + `/jet/rdp`**、网关是否在跑、私钥是否与网关 `PROVISIONER_PRIVATE_KEY_B64` 同一把；网关侧：`dst_hst` 与目标 `host:port` 是否逐字一致、网关到目标 3389 是否通 |

#### 9.3.3 C0 spike：Devolutions Gateway（`jet`）直连实机结论（2026-12-25，G1–G6）

背景：§9.3.1 的 S1 不通过后，按本节「不通过怎么办」改挂 Gateway。C0 spike 的唯一目的是**在写任何业务代码之前**把「浏览器 → Gateway → 目标 3389」钉死到一套可复制的参数（入口 / 令牌 / 传输 / TLS / 渲染），C1/C2 只照此实现，不再猜。

环境（全部实机）：Gateway 镜像 `docker.1ms.run/devolutions/devolutions-gateway:2027.1.0`（容器 `gw-spike`，HTTP/WS `7171` + TCP `8181`，配置目录 `/tmp/gw/config` ↔ 容器 `/tmp/devolutions-gateway`，`/jet/health` 200）；spike 页 `/tmp/gw-spike/index.html`（`<iron-remote-desktop>` + `@devolutions/iron-remote-desktop@0.12.1` + `-rdp@0.8.0`），由 Node 24 的 CDP 脚本 `/tmp/gw-spike/cdp.cjs` 在 `google-chrome --headless` 下驱动（**必须** `--use-gl=angle --use-angle=swiftshader --enable-unsafe-swiftshader`，否则无 GPU 时 canvas 恒黑）；目标 `192.168.0.97:3389`（xrdp）。

> 证据文件（下文表格「证据」列的 `/tmp/gw/*`、`/tmp/gw-spike/*`）与容器 `gw-spike` / `gw-tls` 都是**临时产物**，宿主机重启 / 清 `/tmp` 后即失效（2026-12-25 收尾时 `gw-spike` / `gw-tls` 已 Exited(255)、`/tmp/gw*` 已不在，xrdp 仍在 `0.0.0.0:3389` 便于 C1/C2 复测）。需要复现证据时按本段「环境」重建即可；结论行本身不依赖这些文件存在。

| # | 待验证事项 | 实机结论 | 证据 |
|---|---|---|---|
| G1 | Gateway 的 WS 入口 | **`ws(s)://<host>:7171/jet/rdp`**——`/jet/rdp` 在 **HTTP 监听口** 上（`8181` 是独立 TCP 监听，不能当 WS 用）。握手 **101**，**不需要** `Sec-WebSocket-Protocol`（客户端一个都不请求，网关也不下发） | `/tmp/gw/run5.txt`、`/tmp/gw/spike-8.json`（`REQ` 的 `Sec-WebSocket-*` 只有 `key` / `version` / `extensions`；`RESP 101`） |
| G2 | 令牌怎么送 | **既不在 URL 也不在头里**：`withAuthToken(jwt)` 把 JWT 放进 **RDCleanPath PDU 的 `proxy_auth`**，随第一个 WS 二进制帧（`opcode=2`）进网关。网关在「解析 cleanpath PDU」阶段验签——失败日志是 `processing cleanpath PDU: authorization error: bad token: failed to verify token signature using main provisioner key`（**验签在 PDU 层，不在握手层**）；此时浏览器侧是 **101 之后**才 `connect-failed`：`received an RDCleanPath error: general error (code 1); HTTP 401 unauthorized` | `/tmp/gw/spike-6-summary.txt`、`/tmp/gw/gwlogs6.txt`、`/tmp/gw/spike-7-summary.txt` |
| G3 | 令牌形态与签名密钥 | **RS256 JWT**：header `{alg:RS256, typ:JWT, cty:ASSOCIATION}`，payload `{iat, nbf, exp, jti, jet_ap:"rdp", jet_cm:"fwd", jet_aid:<uuid v4>, dst_hst:"host:port"}`，由网关的 **provisioner 私钥**（`provisioner.key`，RSA 2048）签发，`New-DGatewayToken` 默认 TTL 120s。**delegation 密钥（`DelegationPublicKeyFile`）不能验 ASSOCIATION 令牌**（`bad token: failed to verify token signature using main provisi[oner key]`）；**sub-provisioner 公钥（`SubProvisionerPublicKey={Id,Value:<base64 SPKI>,Format:"Spki",Encoding:"Base64"}`）在 2027.1.0 下也没放行**（配置已加载、网关 `alive and healthy`，仍只按 main provisioner key 验签）⇒ 平台要自己签票，就必须持 **provisioner 私钥** | `/tmp/gw/spike-6-summary.txt`、`/tmp/gw/subprov-test.txt`、`/tmp/gw/spike-7-summary.txt`、`/tmp/gw/module-funcs.txt`（`New-DGatewayToken` 默认读 `ProvisionerPrivateKeyFile`） |
| G4 | TLS | `WEB_SCHEME=https` 时网关**自动生成自签证书**（`CN=<Hostname>`，1825 天）：`https://…:7171/jet/health` 用 `curl -k` 200、不加 `-k` 报 `self-signed certificate`；IronRDP 的 `withProxyAddress` 用 **`wss://…:7171/jet/rdp` 同样 101 + 出图**（`--ignore-certificate-errors`）。生产必须给真证书（`TLS_CERTIFICATE_B64` / `TLS_PRIVATE_KEY_B64`）或在反代终止 TLS | `/tmp/gw/tls-test.txt`、`/tmp/gw/spike-9-summary.txt`、`/tmp/gw/spike-9.png` |
| G5 | 渲染 | `connect()` resolve **之后必须调 `ui.setVisibility(true)`**，否则 `<iron-remote-desktop>` 的 canvas 一直 `hidden`（元素被移出视口），截图是一片空白；调用后立刻出 xrdp 登录框与真实桌面。**这条是 C2 的必做项** | `/tmp/gw/spike-5.png`、`/tmp/gw/spike-9.png`（`phase = connected`，`Login to DESKTOP-40S0TG7` 对话框） |
| G6 | 凭据 | `withUsername` / `withPassword` 走 RDP 的 ClientInfo：xrdp 登录框会**预填用户名**（`ops`），密码在 xrdp 会话选择框里再填（xrdp 自身行为，与 Gateway 无关）；`security_layer=negotiate` 下可用（本次未单独测 NLA） | `/tmp/gw/spike-9.png` |

**由此确定的 C1/C2 参数集**：

- 拓扑（下称「拓扑 B」）：**浏览器 →（平台 `session_ws`，一次性票据鉴权）→ 平台（WS 客户端 `tokio-tungstenite`）→ Gateway `/jet/rdp` → 目标 3389**。平台仍是唯一对外入口；审计、并发配额、`DESKTOP_ALLOWED_CIDRS` 准入、`DELETE` 强制关闭、字节计数全部不变（中继只是把「WS ↔ TCP」换成了「WS ↔ WS」，字节透明语义不变）。
- 平台新增环境变量：`DESKTOP_GATEWAY_URL`（`ws://<gateway>:7171/jet/rdp`，平台 → 网关这跳内网明文即可，对外那跳由平台自己的 TLS 承担）、`DESKTOP_GATEWAY_PROVISIONER_KEY`（PEM 内容或文件路径，与网关 `PROVISIONER_PRIVATE_KEY_B64` 是同一把私钥）、`DESKTOP_GATEWAY_TOKEN_TTL_SECS`（默认 60）。
- 网关侧固定 provisioner 密钥对（别让它每次启动 `-Force` 重新生成，否则平台签的票立刻失效）：`PROVISIONER_PUBLIC_KEY_B64` + `PROVISIONER_PRIVATE_KEY_B64`（`entrypoint.ps1` 第 126–152 行），平台只拿私钥。
- 浏览器侧：`withProxyAddress(平台 session WS 地址)` + `withAuthToken(rdp_auth_token)` + `withDestination(host:port)`；`connect()` 之后 `ui.setVisibility(true)`（G5）。
- RDP 在 Gateway 未配置时，「打开会话」直接 503（不假装能连）。

---

## 10. 风险与限制

### 10.1 IronRDP Web 客户端与自研 WS 泵的握手（**最高风险**）

- 事实：`iron-remote-desktop` 自述为「protocol-agnostic Web Component」，RDP 能力在 `iron-remote-desktop-rdp`；仓库里同时存在 `iron-svelte-client`（官方 demo）与 Devolutions Gateway（生产用）。**官方未承诺「可以连任意裸 TCP 桥」**，上游明说 demo「not intended to be used in production as-is」。
- 影响：若 S1/S2 不通过，RDP 侧需要多一跳 Gateway（多一个部署物、多一份运维），但**通道形态与审计口径不变**。
- 缓解：P0 spike 先跑（§9.3）；方案里 RDP 与 VNC 的解耦已经做到「RDP 出问题不影响 VNC 上线」。

### 10.2 目标机必须装软件（「不研发协议服务端」的代价）

- Linux 资产要装 `xrdp` 与 / 或 `tigervnc-server`，并开监听端口；Windows 资产要允许 RDP。
- 安全面因此扩大：3389 / 5900 一旦对公网开放等于把主机挂到公网上。**必须**按 [`远程桌面目标机（xrdp+TigerVNC）安装与安全配置清单.md`](./远程桌面目标机（xrdp+TigerVNC）安装与安全配置清单.md) 做「仅平台后端 IP 可达」的收口，并在 `DESKTOP_ALLOWED_CIDRS` 侧二次收口。
- 未装软件 / 端口不通的资产，平台只能给出「目标不可达」提示，不能替用户装包（本期不做 agent 下发）。

### 10.3 审计粒度与「只读模式」的真实边界

- 审计只能到**会话级**（谁 / 何时 / 哪台 / 协议 / 字节数 / 关闭原因）。图形协议里的人眼操作**无法**做命令级审计；命令级审计仍走已有的 SSH 终端。
- **`view_only` 是前端承诺，不是服务端强制**：中继是字节透明的，服务端分不清「输入方向」与「图像方向」，也没有解密能力（RDP 走 TLS / CredSSP，VNC 认证在客户端协商）。页面上必须提示「只读仅防误操作，不是权限边界」。
- **VNC 密码必然到达前端**：RFB 认证是浏览器 ↔ 目标机的握手，平台无法代办。`auth_config_enc` 的加密只解决「拖库」问题；因此默认策略是**不存密码**（打开会话时前端弹框输入），仅在需要统一代管时才落库，并由 `POST /sessions` 一次性回给会话发起人（受 `desktop:session:open` 保护、不进日志）。
- 因此：真正的权限边界是「能不能连上这台目标」（`desktop:session:open` + 目标网段白名单），而不是「连上后能不能操作」。

### 10.4 环境变量

| 变量 | 默认 | 作用 |
|---|---|---|
| `OPS_DESKTOP_ENABLED` | `false` | 总开关；关闭时全部接口 503 |
| `DESKTOP_TICKET_TTL_SECS` | `60` | WS 票据有效期（单次消费） |
| `DESKTOP_ALLOWED_CIDRS` | 私网段（`10.0.0.0/8`、`172.16.0.0/12`、`192.168.0.0/16`） | 允许连接的目标网段；逗号分隔 |
| `DESKTOP_ALLOWED_PORTS` | `5900,5901,3389` | 允许连接的目标端口；逗号分隔 |
| `DESKTOP_MAX_SESSIONS_PER_USER` | `2` | 单用户并发会话上限 |
| `DESKTOP_IDLE_TIMEOUT_SECS` | `900` | 空闲超时（按「最后一次 WS 帧」计） |
| `DESKTOP_CONNECT_TIMEOUT_SECS` | `10` | 建连超时 |
| `DESKTOP_GATEWAY_URL` | 空（= 未配置） | **RDP 拓扑 B**（§9.3.3）：Devolutions Gateway 入口 `ws://<host>:7171/jet/rdp`。`http://` 自动按 `ws://` 处理；`wss://` 当前不支持（平台 → 网关走内网明文 / 反代，对外那跳的 TLS 由平台承担）。**未配置 ⇒ RDP 开会话 503**（VNC 不受影响） |
| `DESKTOP_GATEWAY_PROVISIONER_KEY` | 空（= 未配置） | 网关 provisioner 私钥（与网关 `PROVISIONER_PRIVATE_KEY_B64` 同一把，PEM，PKCS#1 / PKCS#8 均可）：以 `-----` 开头按**内联 PEM**解析（换行可写成字面 `\n`），否则按**文件路径**读。读不到 / 解析不了 ⇒ 按未配置处理（RDP 503）。**值绝不进日志** |
| `DESKTOP_GATEWAY_TOKEN_TTL_SECS` | `60` | RDP 关联令牌（RS256 ASSOCIATION JWT）有效期，秒；网关自身 `New-DGatewayToken` 默认 120 |

### 10.5 已知未覆盖（本期明确不承诺）

| 项 | 说明 |
|---|---|
| 音频重定向 | RDP 侧需 `ironrdp-rdpsnd` 支持，WASM 包里是否开放需 spike 确认；VNC 协议本身无音频 |
| 多显示器 | noVNC 只渲染单屏；RDP 侧 `displayControl` 扩展留 P3 |
| 二进制剪贴板 / 文件拖拽 | VNC 只有文本；RDP 侧 `RdpFileTransferProvider` 留 P3 |
| 单实例 / sticky | 与 SSH 方案一致：WS 与 TCP 的连接只存在于持有它的进程内，依赖 WS 天然粘在同一实例（网关多实例时不得跨实例重连） |
| 目标机软件生命周期 | 装包、升级、证书轮换均在目标机侧，本方案不纳管 |
| 浏览器兼容性 | 需 WebAssembly + `WebSocket`；IE / 老 Edge / 部分国产内核浏览器未验证 |

---

## 11. 实施进度与遗留（2026-12-08 实机核对）

### 11.1 已完成并验证

| 步 | 产出（落盘位置） | 验证命令 | 结果 |
|---|---|---|---|
| S0 spike | `crates/ws-spike/`（WS↔TCP 字节桥 + `/spike/probe` 探活 + 一次性票据 + 页面自报日志）；`script/spike/{vnc.html,rdp.html,README.md,task.cmd,svc.cmd,tsc.cmd}`（**2026-12-26 已删除**，见 §11.6） | `cargo test -p ws-spike` | ✅ 3/3 通过 |
| S1 数据层 | `terminal_module_migration.sql`（两表，挂现有迁移）；`models.rs`（`OpsDesktopTarget` / `OpsDesktopSession`） | `cargo check -p database` | ✅ EXIT=0 |
| S2 契约 crate | `crates/remote-desktop/`（`DesktopProtocol` / `HostAllowlist` / `connect` / `probe` / `RelayLimits`，零第三方协议依赖） | `cargo test -p remote-desktop` | ✅ 14/14 通过 |
| S3 service | `crates/service/src/desktop_service.rs`（CRUD + 探活 + 配额 + 会话 hub + 审计 + `open_stream`） | 随 S4 一并 check | ✅ 编译通过 |
| S4 api | `api/src/{desktop_ticket,desktop_relay,desktop_routes}.rs` + `lib.rs`（两支子 router + 8 条 REST） | `cargo check -p api` | ✅ 编译通过 |
| S5 权限/文档 | `authz.rs`（`ROUTE_PERMS` 11 条 + `SERVICE_FORBIDDEN_ROUTES` 3 条）；`apidoc/src/openapi.rs`（10 条 REST） | `cargo check -p apidoc` | ✅ 编译通过 |
| S6 种子 | `public_initial_data.sql` §11.5（菜单 **66** + 按钮 **193–198**，位于 §12 之前，幂等） | 幂等重跑 | ✅ 结构核对通过 |
| S7 前端服务 | `apps/web/src/services/desktopService.ts`（10 方法 + `buildDesktopWsUrl`）；`httpAdapter.ts` 10 条命令 | `pnpm --filter web exec tsc --noEmit` | ✅ EXIT=0 |
| S8 前端页面 | `app/ops/desktop/page.tsx` + `components/Ops/DesktopViewer.tsx`（noVNC 懒加载，失败给安装提示） | 同上 | ✅ 类型通过 |
| S9 图标 | `Sidebar.tsx` 的 `ICON_MAP` **已存在** `IconDeviceDesktop`，零改动 | — | ✅ |

> 实施期修正的真实问题（供后续参考）：`DashMap::get` 需 `&i64`；`AuthPrincipal` 必须从 `super::auth` 导入（`authz` 里的同名是私有再导出）；axum 0.8 的 `WebSocket` **没有** `close()`，用 `send(Message::Close(None))`；noVNC 实例需自定义最小接口 `RfbLike` 才能通过 `tsc`。

### 11.2 遗留项（**必须先处理这 4 条，才算真正可用**）

| # | 遗留 | 影响 | 处理方式 |
|---|---|---|---|
| L1 | **service / api 的单测未跑通** | 编译已绿，但 `desktop_service` 的 7 个单测与 `desktop_ticket` 的 4 个单测尚未执行过；本机终端会话被反复打断（多个 cargo 抢构建锁死锁，已清理 5 个僵尸进程） | 在稳定终端执行：`cargo test -p service --lib desktop`、`cargo test -p api --lib desktop`；若失败按 §9.1 修 |
| L2 | **S0 的浏览器段未执行**（§9.3 的 S1/S2/S4 结论为空） | RDP 走「自研泵」还是「Devolutions Gateway」仍悬空 | ① `pnpm add -w -D @novnc/novnc @devolutions/iron-remote-desktop @devolutions/iron-remote-desktop-rdp@0.8.0`；② 产物复制到 `script/spike/vendor/{novnc,ironrdp,ironrdp-rdp}/`；③ `cargo run -p ws-spike` 后开 `http://127.0.0.1:17001/`（VNC 页）与 `/rdp`（RDP 页）；④ 把 `script/spike/spike-log.txt` 的事实填回 §9.3 |
| L3 | **RDP 渲染器留白** | `DesktopViewer` 对 `rdp` 只给「需安装 IronRDP 包」提示，**未接** IronRDP WASM | 依赖 L2 的 S1/S2 结论：走自研泵则按 `ConfigBuilder` 实际字段接线；走 Gateway 则前端只改 `withServerUrl` 指向 Gateway |
| L4 | **`crates/ws-spike` 仍在工作区里** | 它是 `crates/*` 通配成员，会参与全量构建（目前无害，编译已验证） | spike 结论落档后删除：`Remove-Item -Recurse -Force apps\backend\src-tauri\crates\ws-spike, script\spike`（无需改根 `Cargo.toml`） |

> **2026-12-25 状态更新**：**L1 已关闭**（`cargo test -p service --lib desktop` 9 passed、`cargo test -p api --lib desktop` 7 passed）；**L2 已有结论**——S1 **不通过**（RDP 需 Gateway）、S2/S4/S6 通过、S3 未验证（见 §9.3.1，浏览器段验证的是**平台中继**而非 `ws-spike`）；**L3 已接线**（`DesktopViewer` 的 `rdp` 分支渲染 `RdpViewer`，IronRDP WASM 真实调用；唯因 S1，必然报「需 Devolutions Gateway」）；**L4 未处理**（`crates/ws-spike` 仍在）。
>
> **2026-12-26 状态更新**：L1 / L2 / L3 / L4 **全部关闭**——RDP 按拓扑 B 接入 Devolutions Gateway 后浏览器端真实出图（§11.6）；`crates/ws-spike/` 与 `script/spike/` 已删除（根 `Cargo.toml` 用 `crates/*` 通配，无需改动）；升级前失败（502）不再留下 `active` 僵尸行与配额泄漏（新增 `fail_before_upgrade`，§11.6）。

### 11.3 未纳入本期、按原计划后置

| 项 | 归属 |
|---|---|
| 音频重定向、多显示器、USB/打印机/磁盘重定向、二进制剪贴板、双向文件拖拽 | P3（§0.2 / §10.5） |
| 会话最长时长（`DESKTOP_MAX_DURATION_SECS`） | P2 增强 |
| 桌面端（Tauri）原生 RDP 客户端拉起 | 不在本方案（前端纯 HTTP 单通道） |
| 审计报表页（会话历史筛选/导出） | 后续迭代（当前只有 `GET /sessions` 列表） |

### 11.4 上线前的 Go/No-Go 判定

1. L1 全绿 + L2 的 S1–S4 有结论 + L3 至少 VNC 端到端可用 ⇒ **可以按「仅 VNC」放量**。
2. RDP 要放量必须额外满足：S1 通过（或已接 Gateway）且 S3（xrdp `security_layer` 组合）有明确可用配置。
3. 目标机侧必须已完成《远程桌面目标机（xrdp+TigerVNC）安装与安全配置清单》§6 的双层收口，否则**禁止上线**（等于把 3389/590x 暴露到公网）。

> **2026-12-25 复核**：第 1 条已满足（L1 单测全绿 + VNC 端到端通过，见 §11.5）；第 2 条**未满足**（S1 不通过，RDP 只能等 Gateway 接入，见 §9.3.1）——同日 C0 spike 已在真实 Devolutions Gateway 上跑通「浏览器 → Gateway → xrdp 3389」并出图（参数集见 §9.3.3），第 2 条由此转为「等 C1/C2 接线」（S3 的 `tls` / `negotiate` 组合仍只补了 `negotiate` 一条，见 §9.3.1 S3）。
>
> **2026-12-25 C1/C2 落地**：RDP 已按**拓扑 B** 接线（浏览器 → 平台 `session_ws` → 平台 WS 客户端 → Gateway `/jet/rdp` → 目标 3389）：`service/src/desktop_gateway.rs` 签 RS256 ASSOCIATION 令牌（`dst_hst` 绑定目标）、`api/src/desktop_gateway.rs` 连网关、`api/src/desktop_relay.rs::pump_ws` 做 WS↔WS 双向泵、`desktop_routes` 下发 `rdp_auth_token`（未配置 503 / 网关建连失败 502）；前端 `RdpViewer` 在 `connect()` 后调 `setVisibility(true)`（§9.3.3 G5）。第 2 条从「等接线」变为「**按 §10.4 配好网关三项环境变量**」（未配置时 RDP 开会话直接 503，VNC 不受影响；S3 的 `xrdp` `security_layer` 组合仍只有 `negotiate` 有实机结论）。

### 11.5 2026-12-25 实机端到端验证（VNC 通过 / RDP 阻塞）

**运行环境**：`next dev -p 1480`（Next 16.4 + Turbopack，`next.config.js` 为 `output: 'export'` 静态导出）+ `target/debug/assets-server`（`0.0.0.0:3001`，`LD_LIBRARY_PATH=<src-tauri/target/debug>` 启动，`OPS_DESKTOP_ENABLED=true`，日志 `/tmp/server.log`）；租户 `默认厂区`（schema `single`）；目标 `vnc-self-97` = `192.168.0.97:5901`（本机 `Xtigervnc :1` 1280×800，`-SecurityTypes VncAuth`，`-localhost no`，无 WM，只起 `xclock` / `xlogo` / `xev`，`xev` 事件写 `/tmp/xev1.log`）；浏览器 `/usr/bin/google-chrome --headless` 由 Playwright 驱动。

**浏览器端跑通的链路**（`/tmp/e2e_vnc2.cjs` → `/tmp/e2e_vnc2.log`）：

| 步 | 观察到的证据 |
|---|---|
| 登录 | `POST /api/auth/login` 200；`POST /api/tenants/switch {tenant_id:1}` 200 |
| 打开 | `/ops/desktop` 列出 `vnc-self-97`；点「连接」→ `POST /api/ops/desktop/sessions` 200 |
| 中继 | WS `ws://127.0.0.1:3001/api/ops/desktop/sessions/394810623361290240/ws?ticket=…` 升级成功，第一帧 12 B = `RFB 003.008` |
| 画面 | `canvas` 挂载、状态徽标 CONNECTED、稳态累计 8 帧 / 7872 B；截图 `/tmp/e2e_vnc2_connected.png` 显示 xclock + xlogo + xev |
| 输入 | 鼠标点进远端 xev 窗口（远端坐标 800,200 ← canvas 框 `{x:697,y:315.3,w:782,h:488.75}` 按 1280×800 换算）后键入 `CLINE`，目标机 `xev` 记录 `KeyPress`：`keysym 0x43/0x4c/0x49/0x4e/0x45`（C/L/I/N/E） |
| 断开 | 点「断开」→ `DELETE /sessions/{id}` 200 → WS 关闭（frames=9 / 7922 B）→ canvas 归零；审计行 `closed / forced / bytes_in=388 / bytes_out=7922` |

**接口级断言**（Node 24 全局 `WebSocket`，`/tmp/wsprobe.mjs` + `/tmp/wsprobe2.mjs`）：

| 断言 | 结果 |
|---|---|
| 子协议回显 | `ws.protocol === "binary"` |
| 帧形态（§5.2 裸字节） | `frame#1 = "RFB 003.008\n"`，12 B |
| 票据单次消费 | 同票据二次升级 → `HTTP 401 {"code":401,"message":"会话票据无效或已过期"}` |
| `Text` 帧 | 服务端 `4400 text frame` 关闭，审计 `close_reason=protocol_violation` |
| 客户端正常断开 | 审计 `closed / client_closed`，`bytes_out=12` |
| `DELETE` 强制关闭（§9.2 第 6 条） | WS 在 **12 ms** 内收到 `1000 "closed by user"`，审计 `closed / forced` |

**本次为跑通链路补的代码**（`crates/service/src/desktop_service.rs`，`crates/api/src/lib.rs` 启动任务）：

- 问题：并发配额按**进程内 hub 条目数**算，而 `close_session` 只做 `cancel.notify_waiters()`；用户开了会话却没连 WS（关页面 / 票据过期）时条目永远留在 hub 里，`opening` 审计行也永远不收尾 ⇒ 实测连开 3 次即第 2 次起全部 `400 当前已有 2 个远程桌面会话，已达上限 2`。
- 改法：`SessionEntry` 增加 `attached: AtomicBool` / `opened_at: Instant`；`stale_after() = max(2 × DESKTOP_TICKET_TTL_SECS, 120s)`；`is_stale_opening(attached, opened_for, stale_after)` 判据；`reap_stale_sessions()` 摘条目并把审计行收尾为 `close_reason=ticket_expired`；`spawn_idle_reaper()` 每 30s 跑一轮（进程内只启动一次）；`open_session()` 入口先跑一轮；`attach_session()` 置 `attached=true`（已连上的会话交给 `desktop_relay::pump` 的 4408 空闲回收，两处不重叠）。
- 实证：03:17:55 打开的两条 `opening` 在 03:20:02（127s，命中 30s 轮询）被回收并打日志 `远程桌面会话票据过期仍未连上，已回收配额`，03:20:40 重新开会话 200；`cargo test -p service --lib desktop` → **9 passed**（含 `stale_after_keeps_grace_floor` 等 5 条新增）。

**偏差与已知限制（随上线记录）**：

| 项 | 事实 | 处置 |
|---|---|---|
| RDP 未闭环 | `iron-remote-desktop-rdp` 需要 Gateway 形态的 WS 传输，纯字节泵不成立（§9.3.1 S1） | 本期只交付 VNC；RDP 侧已接 IronRDP WASM（`RdpViewer`），失败按 §6.5「IronError 翻译口径」如实报「代理连接失败 / RDCleanPath 握手失败 + 需 Devolutions Gateway」；放量前先接 Gateway 再补 §9.3 的 S3 |
| RDP 报错只显示 `[object Object]` | `IronError` 没有 `message` 字段（只有 `kind()` / `backtrace()` / `rdcleanpathDetails()`），旧 `describeIronError` 落到 `String(err)`；且 `hint && !error` 把「需 Gateway」提示在出错时整个藏掉 | 2026-12-25 已修：抽出 `apps/web/src/components/Ops/ironError.ts`（按真实形状取值、全部 `try/catch`、任何输入都不产出 `[object Object]`）与 `apps/web/src/tests/components/ops/ironError.test.ts`（14 条）；`hint` 改为与 `error` 同时可见；`session.run()` 的 rejection 不再被静默吞掉 |
| 静态导出 → 无 COOP/COEP | `next.config.js` 为 `output: 'export'`，没有服务端响应头可加 `Cross-Origin-Opener-Policy` / `Cross-Origin-Embedder-Policy` | noVNC 不依赖 `SharedArrayBuffer`，VNC 不受影响；将来接 WASM 版 RDP（或自研）时必须由 nginx / 反代补 `COOP/COEP`（或在静态托管层加头发） |
| `ops_desktop_*` 在租户 schema 内 | 目标与会话表随租户 schema 建（`single` / `elco` 各一份），切租户后看到的是另一套数据 | 运维文档与验收脚本必须先 `POST /api/tenants/switch`；跨租户看不到彼此的目标/会话（符合设计） |
| 进程重启遗留孤儿行 | hub 是进程内的，重启后 `opening/active` 行没有对应条目，`reap_stale_sessions()` 只扫 hub，覆盖不到 | 与 SSH 终端同构（`ssh_service::reap_once` 同样只看 hub），本次未改公共逻辑；已在环境里人工收尾 2 行（`elco`，`close_reason=server_restart`）。上线前按需补一条「启动时清理无 hub 条目的旧行」或定期 SQL |
| 关闭码 WARN | 客户端主动关闭时 `pump` 先 `writer.shutdown()` 再 `send(Close(None))`，日志有 `关闭 WS 失败 error=WebSocket protocol error: Sending after closing is not allowed`（WARN） | 不影响审计收敛（`client_closed` 正常落库）；服务端强制关闭路径是标准 `1000 closed by user` |
| 无桌面环境 | 自验机没有 WM，`Xtigervnc` 报 unix socket 警告（无害）；只有 xclock/xlogo/xev | 真实桌面需按《远程桌面目标机（xrdp+TigerVNC）安装与安全配置清单》装 `xrdp` / `tigervnc-server` 并做端口收口 |
| dev 期前端必须用 `http://localhost:1480` | Next 16 默认拦截跨源 dev 资源（`127.0.0.1` 访问会被 `Blocked cross-origin request to Next.js dev resource /_next/hmr` 拦掉，页面停在「正在连接服务器…」不水合） | 仅影响本地 dev 自验；要在 `127.0.0.1` 调试，需在 `next.config.js` 加 `allowedDevOrigins: ['127.0.0.1']`（本次未改配置） |

**本次自动化回归**：`cargo test -p remote-desktop` **14 passed**、`cargo test -p service --lib desktop` **9 passed**、`cargo test -p api --lib desktop` **7 passed**（`desktop_ticket` 4 条：单次消费 / 绑定字段 / TTL 覆盖 / 未知票据 + `desktop_routes` 3 条）、`cargo test -p apidoc` **8 passed**、`pnpm --filter web exec tsc --noEmit` **0 错误**。

### 11.6 2026-12-26 复验：RDP 拓扑 B 全链路打通（浏览器出图）+ 升级前失败收尾修复

**运行环境**：`next dev -p 1480`（同上）+ `target/debug/assets-server`（`0.0.0.0:3001`）+ 本机 Docker 里的 Devolutions Gateway（`2027.1.0`，镜像入口 `ws://127.0.0.1:7171/jet/rdp`，provisioner 私钥由容器环境注入、平台侧用**同一把私钥**的 PEM 文件）；`.env.toml` 的 `[desktop]` 三项齐全（`gateway_url` / `gateway_provisioner_key` / `gateway_token_ttl_secs`）；目标 `rdp-self-97` = `192.168.0.97:3389`（本机 `xrdp`）；浏览器 `/usr/bin/google-chrome --headless` 由 Playwright 驱动（`node tmp-rdp-e2e.cjs`，临时脚本，验完即删）。

**浏览器端跑通的链路**（证据在 `/tmp/br4.log`、`/tmp/rdp_browser.png`，审计在 `single.ops_desktop_session`）：

| 步 | 观察到的证据 |
|---|---|
| 登录 | `POST /api/auth/login` 200；`/ops/desktop` 列出 `rdp-self-97` |
| 打开 | 凭证弹窗填 `xrdpuser` 后点「连接」→ `POST /api/ops/desktop/sessions` 200，审计行 `395242289452027904`（`rdp`，`started_at 15:51:45`） |
| 中继 | 浏览器侧 WS `ws://localhost:3001/api/ops/desktop/sessions/395242289452027904/ws` 升级成功；网关日志 `GET /jet/rdp` **101** + `fwd{session_id="cc4cc5d0-…" target="tcp://192.168.0.97:3389"} RDP-TLS forwarding (RDCleanPath)`（即令牌是在 RDCleanPath PDU 层才被验的，与 §9.3.3 一致） |
| 握手 | IronRDP 控制台依次 `Begin connection procedure` → `Server confirmed connection selected_protocol=SecurityProtocol(SSL) flags=ResponseFlags(EXTENDED_CLIENT_DATA_SUPPORTED)` → `Client licensing completed` → `ironrdp_async::connector: Connected with success` → `ironrdp_web::session: Connected!` → `Start RDP session` |
| 画面 | 状态徽标 `CONNECTED`；`<iron-remote-desktop>` 的 `canvas` 从 800×600 变 **1280×800**；截图显示 xrdp 登录框 `Login to DESKTOP-40S0TG7`（`Session: Xorg`，`username` 已由 `withUsername` 预填 `xrdpuser`，光标在 `password` 框）——**不是黑屏，是真实远端画面** |
| 断开 | 点「断开」→ `DELETE /api/ops/desktop/sessions/395242289452027904` 200 → 徽标回 `idle`、`<iron-remote-desktop>` 摘除；审计行 `closed / forced / bytes_in=2514 / bytes_out=51387`；服务端 `api::desktop_relay: 远程桌面中继结束（RDP 经 Devolutions Gateway） reason="forced" bytes_in=2514 bytes_out=51387`；网关 `devolutions_gateway::proxy: Forwarding ended` |

> 结论：§11.5 的「RDP 阻塞」在接上拓扑 B 之后**已解除**——浏览器 → 平台 `session_ws` → 平台 WS 客户端 → Gateway `/jet/rdp` → 目标 3389 全线贯通且**真实出图**；`0.8.0` 版 `iron-remote-desktop-rdp` 走的就是 RDCleanPath + WS，平台侧只需要把 `rdp_auth_token` 作为 `proxy_auth` 送进去（§9.3.3 G2）。

**接口级断言（Node 24 全局 `WebSocket` / `fetch`，`.env.toml` 与网关同机；日志 `/tmp/down2.txt`、`/tmp/down3.txt`，审计在 `single.ops_desktop_session`）**：

| 断言 | 结果 | 审计/日志落点 |
|---|---|---|
| 正常路径 | `POST /sessions` 200 带 `rdp_auth_token`（RS256 ASSOCIATION JWT，`jet_ap=rdp`，`dst_hst=192.168.0.97:3389`）→ WS **101** → 转发 8 B → `DELETE` 200 → 客户端收 **1000** | 行 `395237492468486144`：`closed / forced / bytes_in=8` |
| 网关停掉（502） | WS 升级被拒（客户端 1006，**31 / 44 ms**），HTTP **502**，响应文案「连接 Devolutions Gateway 失败：网关未启动 / 端口不可达 / 地址不是 /jet/rdp 入口」 | 行 `395243054019121152` / `395243054119784448`：`failed / close_reason=error`，`ended_at` 已写，目标 `last_error` 同步更新；服务端 `api::desktop_gateway: 连接 Devolutions Gateway 失败（502） error=IO error: Connection refused` + `api::desktop_routes: 远程桌面 WS 被拒绝：Devolutions Gateway 建连失败（502） session_id=… protocol=rdp` |
| 502 后配额释放 | 连开 3 次（3× RDP + 3× VNC）全被 502 收尾，**第 3 次不再出现** `400 当前已有 2 个远程桌面会话，已达上限 2` | 6 行全部 `failed / error`（`395237119343202304`…`395237136778924032`） |
| 未配置网关 | 把 `[desktop]` 三项重新注释掉并重启后端后，RDP 开会话 **3 次全部 503**（`RDP 需要 Devolutions Gateway（DESKTOP_GATEWAY_URL / DESKTOP_GATEWAY_PROVISIONER_KEY 未配置）`），且不会留下 `opening` 行（连开 3 次都是 503，不是第 3 次 400） | 单测 `desktop_gateway::tests` + `desktop_service` 覆盖；实现见 `open_session()` 的 `is_configured()` 前置判断 |

**本次修复（升级前失败后置资源未回收）**：

- 问题：`attach_session()` 在向上游建连**之前**就把 hub 条目置 `attached=true`、把审计行写成 `active`；若随后连网关失败（502）直接返回，条目会永久留在 hub 里占配额（`reap_stale_sessions()` 只回收「未 attach 的 `opening`」，已 attach 的不碰），审计行停在 `active` 永不收尾。实机抓到过：网关停掉那次 502 在库里留下 `rdp / active / bytes 0 / ended_at NULL` 的僵尸行，且第 3 次开会话开始 400。
- 改法：`crates/service/src/desktop_service.rs` 新增 `fail_before_upgrade(session_id, error)`（`REASON_UPSTREAM_FAILED = "error"`）——先按开会话时快照下来的租户 schema 写目标 `last_error`（与 `open_stream` 同口径，WS 路由里线程本地 schema 不可靠，故用 `database::with_schema`），再 `finish_session(session_id, "error", Some(error))`（摘条目 + `state=failed` / `close_reason=error`）；`crates/api/src/desktop_routes.rs::session_ws` 把 `attach_session(...)?` 改成 `match`，在返回 502 之前先调用它。
- 回归：`cargo test -p service --lib desktop` **14 passed**、`cargo test -p api --lib desktop` **14 passed**（含 `fail_before_upgrade` 相关断言，文案与 `last_error` 写法均在测试里锁定）。

**清理（同批完成）**：删除 spike 产物 `crates/ws-spike/` 与 `script/spike/`（§11.2 L4 关闭；根 `Cargo.toml` 用 `crates/*` 通配，无需改）。`.env.toml` 的 `[desktop]` 三项**默认注释**（不随仓库提交私钥/网关地址，见 §10.4）。自验机审计表里 4 行没人收尾的旧行已人工收尾：1 行是修复前 502 留下的 `active`（写 `close_reason=error`），3 行是进程重启/主机重启留下的（写 `close_reason=server_restart`，与 §11.5 偏差表「进程重启遗留孤儿行」同一处置口径）；当前 `single.ops_desktop_session` 里 `ended_at IS NULL` 的行数为 **0**。

---

## 12. 变更记录

| 日期 | 变更 | 说明 |
|---|---|---|
| 2026-12-08 | 初稿 | 形态定为「纯中继（A）+ 浏览器端解码」；给出 10 REST + 1 WS 契约、两表 DDL、10 条权限点 + 菜单 66 / 按钮 193–198、P0 spike 六条验收口径；目标机安装与加固独立成文 |
| 2026-12-08 | 实施 P1/P2 骨架 | 新增 §11「实施进度与遗留」；`remote-desktop` crate / `desktop_service` / `desktop_ticket` / `desktop_relay` / `desktop_routes` / 种子 / 前端 service 与页面全部落盘；`cargo check -p service -p api -p apidoc` 与 `tsc --noEmit` 均 EXIT=0；订正 §5.1（VNC 密码必然到前端）与 §5.3（票据失效 401） |
| 2026-12-25 | 实机端到端验证（VNC 通过 / RDP 阻塞）+ 陈旧会话回收 | 新增 §9.3.1（S1 不通过 → 走 Gateway 分支；S2/S4/S6 通过；S3 未验证）与 §11.5（证据链 + 偏差表）；`desktop_service.rs` 补 `stale_after` / `is_stale_opening` / `reap_stale_sessions` / `spawn_idle_reaper`（30s 轮询、`2×票据TTL 且 ≥120s`、未 attach 的 `opening` 摘条目并写 `ticket_expired`），`api/src/lib.rs` 启动任务，`open_session()` 入口先回收；`service` desktop 单测 7 → 9 条；回归：`remote-desktop` 14 / `service --lib desktop` 9 / `api --lib desktop` 7 / `apidoc` 8 / `tsc --noEmit` 0 |
| 2026-12-25 | RDP 报错文案修复（`[object Object]`）+ 提示不再被吞 | 新增 §6.5「IronError 翻译口径」；新增 `apps/web/src/components/Ops/ironError.ts`（`IRON_ERROR_KIND` / `describeIronError` / `ironErrorSnapshot`，按 `index.d.ts` 真实形状取 `kind()` / `backtrace()` / `rdcleanpathDetails()`，任何 thrown 值都不产出 `[object Object]`）与 `apps/web/src/tests/components/ops/ironError.test.ts`（14 条）；`RdpViewer.tsx` 改引新模块、`hint` 改为与 `error` 同时可见、`session.run()` 的 rejection 落盘为错误态、`console.warn` 只记 `destination` / 去 ticket 的中继地址 / 错误快照；文档：§11.2 的 L3 状态改为「已接线」、§11.5 偏差表补两行；回归：`jest ironError` 14 passed / `tsc --noEmit` 0 / `eslint` 0 error（2 条改动前既有 warning） |
| 2026-12-25 | P0 加固：票据脱敏 + 拒绝日志 + 子协议回显 | `ironError.ts` 新增 `redactSecrets()`（在 `readBacktrace` / `extractRawText` 两个唯一读出点统一脱敏，顺序固定「先脱敏 → 再截断」）与 `describeIronError(err, { relayUrl })` 的中继地址折叠；`RdpViewer.tsx` 两处调用传 `relayUrl`；`ironError.test.ts` 14 → 25 条（脱敏 7 + 折叠 3 + snapshot 脱敏 1）。`api/src/desktop_routes.rs`：`session_ws` 三个拒绝点各一条 `warn!`（票据值不进日志）、新增 `select_subprotocol()`（优先 `binary`，否则回显客户端请求的第一个，否则不下发）替换 `ws.protocols(["binary"])`，单测 +3。文档：§5.2 子协议实现口径、§6.5 补两条（脱敏强制 / 拒绝原因落日志）、新增 **§9.3.2 失败面排查表（A–D 四种落点）**、§9.3.1 S2 措辞同步；回归：`jest` 26 套全绿 / `tsc --noEmit` 0 / `eslint` 0 error（2 条既有 warning）/ `cargo test -p api --lib desktop` |
| 2026-12-25 | C0 spike 结论：Devolutions Gateway 直连参数集（G1–G6） | 新增 **§9.3.3**（入口 `ws(s)://…:7171/jet/rdp`、JWT 走 RDCleanPath PDU 的 `proxy_auth`、RS256 ASSOCIATION 令牌由 provisioner 私钥签发、delegation / sub-provisioner 均不可用、`wss` 自签可用、`connect()` 后必须 `setVisibility(true)`）与 §9.3.1 的后继指引；确定 C1/C2 采用「拓扑 B」与三个新环境变量（`DESKTOP_GATEWAY_URL` / `_PROVISIONER_KEY` / `_TOKEN_TTL_SECS`）；同步 §9.3.1 S1/S3 与 §11.4 的状态口径（`RdpViewer` 已接线 WASM；S3 只补 `negotiate` 一条），《远程桌面目标机（xrdp+TigerVNC）安装与安全配置清单.md》§4.1 `security_layer` 注释与 §12 变更记录同步。仅文档，无业务代码变更 |
| 2026-12-26 | RDP 拓扑 B 全链路复验 + 升级前失败收尾修复（`fail_before_upgrade`） | 新增 **§11.6**（浏览器出图证据链：IronRDP `Connected with success` / `CONNECTED` / canvas 1280×800 / xrdp 登录框截图 / `closed·forced·bytes_in=2514·bytes_out=51387`；接口级：正常路径 `bytes_in=8`、网关停掉 502、502 后配额释放、未配置 503）。代码：`crates/service/src/desktop_service.rs` 新增 `fail_before_upgrade()` 与 `REASON_UPSTREAM_FAILED = "error"`（写目标 `last_error` + `finish_session` 摘 hub 条目、审计行 `failed/error`），`crates/api/src/desktop_routes.rs::session_ws` 改为 `match` 并在 502 前调用（此前 `attach_session` 后直接 `?` 返回，留下 `active` 僵尸行并永久占并发配额）。清理：删除 `crates/ws-spike/`、`script/spike/`（L4 关闭）。回归：`cargo test -p service --lib desktop` 14 passed / `cargo test -p api --lib desktop` 14 passed |
