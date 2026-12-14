# SFTP 文件传输与文件管理实施方案

> 关联文档：[`SSH终端实施方案.md`](./SSH终端实施方案.md)（本方案是其 §0.2「SFTP / 文件上传下载 → P2」的落地稿，沿用其分层、凭证加密、主机指纹、审计与菜单口径）、[`SSH网络监控与远程Kill进程设计方案.md`](./SSH网络监控与远程Kill进程设计方案.md)（同构的「加一条能力 + 一个权限点 + 一个按钮」范式）、[`../大文件分片上传与断点续传设计.md`](../大文件分片上传与断点续传设计.md)（P4 分片续传沿用其 init/chunk/complete 协议形状）
> 落地形态：在现有 `assets-platform` 上增量扩展；新增 1 张审计表、8 条受保护 REST + 1 条票据下载流、1 个前端页面，**不改** `ops_ssh_target` / `ops_ssh_session` 任何列（P4 才考虑加 `sftp_enabled`）
> 状态：已实施（P1 浏览 / 下载 / 上传 / 目录与删除最小闭环 + 终端页入口按钮 + 文件属性弹窗）；**未完成项（U1–U10）与验证待补（V1–V4）见 [§12.1](#121-未完成清单2026-12-08-复核逐项带代码证据)** · 更新日期：2026-12-08

---

## 0. 边界与验收口径

### 0.1 本期做什么

1. **文件浏览**：目录列表（名称 / 类型 / 大小 / 权限 / 属主 / 修改时间）、`realpath` 规范化、父目录、隐藏文件开关、条目数上限截断提示。
2. **文件下载**：`stat` 取大小 → 一次性票据 → 浏览器原生流式下载（`Content-Disposition` + `Content-Length`），大文件不经过 JS 内存、不整文件落中间磁盘。
3. **文件上传**：单文件流式上传（分块读 body → 分块写 SFTP），**先写临时文件再原子替换**，覆盖需显式确认，失败自动清理。
4. **文件管理**：新建目录、重命名（同目录改名）、删除（单文件 / 空目录 / 批量）。
5. **审计**：新增 `ops_ssh_file_op` 表，记录 谁 / 何时 / 哪台机 / 什么操作 / 哪个路径 / 字节数 / 结果 / 失败原因。
6. **权限与菜单**：`ssh:sftp:list|write|delete|upload|download` 五个权限点、菜单 65、按钮 185–192；`ROUTE_PERMS` / `SERVICE_FORBIDDEN_ROUTES` / `PUBLIC_ROUTES_DECL` / `sys_menu` / `httpAdapter` 逐字对齐。
7. **前端页面**：`/ops/sftp`（左主机列表 + 右文件浏览器 + 上传队列），支持 `?target=<id>` 直达。

### 0.2 本期不做什么

| 不做 | 归属 |
|---|---|
| 分片 / 断点续传、Range 下载、断线重试 | P4（`offset` **尚未**接到 api / service：`SftpUploadQuery` 与 `upload_start` 都没有该参数，只有 `SftpClient::open_write(path, offset, truncate)` 支持） |
| 递归删除目录、目录打包下载（zip 流） | P4 |
| `chmod` / `chown` / 在线文本编辑 | P4 |
| 本地磁盘 ↔ 远端目录双栏拖拽、文件夹整体上传 | P4 |
| 复用终端会话的「同一连接多通道复用」 | 不做（见 §2 D1） |
| SFTP 作为服务端（被人连）、SCP 回退 | 不做 |
| 远端目录沙箱（chroot 到某根目录） | 不做（远端 sshd 的 OS 权限即边界，见 §10） |

> 上表「归属 P4」的条目并非全部待办：各项落地状态、代码证据与落地要点见 **§12.1 未完成清单**（`fs_info` 配额展示已提前实现）。

### 0.3 验收口径（DoD）

- 后端：8 条受保护 REST + 1 条票据下载流全部落地；路由模板与 `authz::ROUTE_PERMS`、`sys_menu.http_path`、`COMMAND_ROUTE_MAP` 三处逐字一致。
- 安全：下载流**不经过** `auth_middleware`（浏览器 `<a download>` 带不了 Bearer），改由一次性票据鉴权，票据绑定 `user_id + target_id + schema + path`，TTL 60s，单次有效。
- 数据：`ops_ssh_file_op` 随 `terminal_module_migration.sql` 自动建表（新租户 `init_tenant_tables` / 存量租户 `migrate_all_tenant_terminal_tables`），**零新增迁移函数**。
- 大文件：上传不整文件进内存（分块读 body → 分块写 SFTP），下载走 `Body::from_stream`，两侧均受 `SSH_SFTP_*` 限制。
- 前端：`/ops/sftp` 可用，`pnpm --filter web exec tsc --noEmit` 0 错误。

---

## 1. 现状核查（实施前的硬事实）

| 事实 | 证据 |
|---|---|
| SSH 传输层已成熟，SFTP 只差「开子系统通道」一步 | `crates/remote-shell/src/imp.rs`：`connect()`（TCP + 握手 + 指纹校验）、`authenticate()`（密码 / 私钥）、`probe()`、`open()`、`exec()` |
| `connect` / `authenticate` 可被子模块直接复用 | `imp` 为 `lib.rs` 的私有模块，新增 `imp/sftp.rs` 后 `use super::{connect, authenticate, Connection}` 即可 |
| 主机指纹 / 严格校验 / TOFU 逻辑无需重写 | `CapturingHandler::check_server_key` + `spec.normalized_fingerprint()` |
| `russh 0.65.4` 具备 `request_subsystem` 与 `into_stream()` | `russh::Channel::request_subsystem(true, "sftp")`、`Channel::into_stream()` |
| `russh-sftp` 4.0.0 的 API 与本需求吻合 | `SftpSession::{new,set_timeout,canonicalize,read_dir,metadata,symlink_metadata,create_dir,remove_dir,remove_file,rename,posix_rename,open_with_flags,fs_info}`；`File` 实现 `AsyncRead + AsyncWrite + AsyncSeek` |
| axum 已支持流式请求 / 响应 | `axum 0.8.9`（`Body::from_stream`、`Body::into_data_stream`）、`tokio-util 0.7.20`（`ReaderStream`，根 workspace 已声明，`api` 需继承） |
| 上传进度已有前端范式 | `apps/web/src/services/uploadService.ts`（XHR + `getAuthToken()` + 401 续期 + `extractServerMessage`） |
| `httpAdapter` 的 DELETE 不带 body | `utils/adapters/httpAdapter.ts`（`api.delete` 无 body 参数）⇒ 批量删除必须 `POST .../files/delete` |
| 票据 + 免认证子 router 的范式已存在 | `api/src/lib.rs`（`ssh_open_router` 叠 auth/authz、`ssh_ws_router` 不叠）、`api/src/ssh_ticket.rs` |
| 每次请求建连接的「粘性」问题不存在 | 与终端 hub 不同，SFTP 走「一请求一连接」，网关多实例无需 sticky |
| 建表挂在运维终端迁移脚本上即可覆盖全部租户 | `database/src/sql/terminal_module_migration.sql`（幂等）、`postgres.rs::migrate_all_tenant_terminal_tables` |
| 鉴权自检只告警不 panic，但项目口径要求 DB 也登记 | `authz.rs::audit_route_coverage()` |

---

## 2. 关键设计决策

### D1 连接模型：一请求一短连接 + 并发闸门（不做会话复用 / 连接池）

| 方案 | 结论 | 理由 |
|---|---|---|
| 复用终端 hub 里的 `SshSession` | ❌ | 终端会话已开 PTY + shell，生命周期绑 xterm，关页面即断；hub 是单实例内存态，网关多实例不可用 |
| 进程内连接池（按 target 复用） | ❌（P4 可选） | 需要空闲回收、失效重连、并发写串行化，复杂度不划算（`russh` 握手约百毫秒级） |
| 一请求一连接（`open_sftp` 用完即断） | ✅ | 无状态、可横向扩容、异常隔离；代价是每次多一次握手 |

护栏：进程级 `Semaphore`（`SSH_SFTP_MAX_CONCURRENT`，默认 8）+ 用户级计数（`SSH_SFTP_MAX_PER_USER`，默认 2）；许可绑在 `SftpHandle` 上，`Drop` 自动归还（下载流被客户端中断也不泄漏）。

### D2 传输通道：REST 流式 + 下载一次性票据

- 列表 / stat / mkdir / rename / delete：普通 JSON REST（走 `httpAdapter`，自动 401 续期）。
- 上传：`POST .../files/upload`，**原始二进制 body**，`Body::into_data_stream()` → SFTP 分块写。
- 下载：`POST .../files/download-ticket` 换票据 → `GET .../files/download?ticket=` 由浏览器原生下载，流式落盘。
- 不用 WebSocket：WS 需要自建帧协议 + 进度通道 + 断线重连；而下载最大的诉求是「大文件不爆内存」，HTTP 流式已满足，且 `Content-Disposition` 让浏览器自己写盘。

### D3 库：`russh-sftp 4.0.0` + 现有 `russh 0.65.4` handle

`russh-sftp` 不依赖特定 `russh` 版本（russh 只是它的 dev-dependency），只吃 `AsyncRead + AsyncWrite + 'static` 的字节流，与现有传输层零冲突。feature 门禁沿用本仓库既有风格：

```toml
# crates/remote-shell/Cargo.toml
[features]
ssh  = ["dep:russh"]
sftp = ["ssh", "dep:russh-sftp"]   # 依赖 ssh：复用同一套握手 / 认证 / 指纹校验
```

`ssh` / `sftp` 关闭时本 crate 仍可编译，`open_sftp` 返回 `SshError::Disabled`（上层映射 503）。

### D4 UI 形态：独立页面 `/ops/sftp`

与 `/ops/terminal`、`/ops/monitor`、`/ops/containers` 并列（父菜单 7），终端页只放入口按钮。文件管理的信息密度（列表 + 面包屑 + 上传队列 + 传输记录）塞进 xterm 面板会挤爆，且权限点独立便于授权。

---

## 3. 架构与调用链

```
web /ops/sftp (page.tsx)
  ├─ SftpBrowserPanel ── useSftpBrowser ─┐
  ├─ 上传：XHR（sftpService.uploadFile） │ sftpService.ts
  └─ 下载：票据 + <a download>          ┘
                │ Bearer / 票据
gateway (axum) ─┴─ api::build_router：create_router（8 条受保护）+ 票据下载 router（免认证）
                          │
                    service::sftp_service
                     ├─ SftpHandle（并发闸门 + 复用 ssh_service::{auth_from_row, spec_from_row, load_target_row}）
                     ├─ 审计 ops_ssh_file_op（running → success / failed / aborted）
                     └─ remote_shell::open_sftp → imp/sftp.rs → russh connect/authenticate
                                                 → channel → subsystem "sftp"
                                                 → russh_sftp::SftpSession
```

上传时序（临时文件 + 原子替换）：

```
POST /files/upload?path=/opt/app/a.tar.gz&overwrite=true   (body = 原始字节流)
  → 校验路径 / 大小 / 并发 → open_sftp → stat 目标（决定 409 还是覆盖）
  → create 临时文件 "<dir>/.a.tar.gz.sftptmp-<opId>"
  → for chunk in body.into_data_stream():
        若累计 > MAX → 413 并中止
        tokio::time::timeout(IDLE, writer.write_all(chunk))     // 超时 → 504
  → file.sync_all() + file.close()
  → posix_rename(tmp, target)（不支持则 rename，再退 remove + rename）
  → 审计 success(bytes)；任何失败：remove tmp + 审计 failed
```

下载时序：

```
POST /files/download-ticket {path} → stat 拿 size，签发票据 {user,target,schema,path,size}，TTL 60s
GET  /files/download?ticket=xxx    → 消费票据 → with_schema(ticket.schema) 打开 sftp → open(path)
                                   → 200 + Content-Length / Content-Disposition + Body::from_stream(ReaderStream)
                                   → 读完 / 中断时审计（中断记 aborted，字节数为已发字节）
```

---

## 4. 数据模型

### 4.1 `ops_ssh_file_op`（文件操作审计）

追加到 `crates/database/src/sql/terminal_module_migration.sql`（现有 `ops_ssh_session` / `ops_ssh_monitor_sample` / 网络列之后）：

```sql
CREATE TABLE IF NOT EXISTS {schema}.ops_ssh_file_op (
    id          BIGINT PRIMARY KEY,
    target_id   BIGINT      NOT NULL,
    user_id     BIGINT      NOT NULL,
    op          VARCHAR(16) NOT NULL,   -- mkdir / rename / delete / upload / download
    path        TEXT        NOT NULL,
    new_path    TEXT,                   -- rename 的目标路径
    bytes       BIGINT      NOT NULL DEFAULT 0,
    state       VARCHAR(16) NOT NULL,   -- running / success / failed / aborted
    error       TEXT,
    client_ip   VARCHAR(64),
    started_at  TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    ended_at    TIMESTAMPTZ
);
```

- `id` 用 `utils::snowflake::next_id()`（与 `insert_session_row` 同源）。
- **不新增迁移函数**：`migrate_tenant_terminal_tables`（新租户）+ `migrate_all_tenant_terminal_tables`（存量租户）已覆盖本文件。
- `database/src/models.rs` 增加 `OpsSshFileOp`（`sqlx::FromRow + Serialize + Deserialize`）。

### 4.2 P4 可选（本期不建）：`ops_ssh_target.sftp_enabled SMALLINT NOT NULL DEFAULT 1`

用于「单台主机禁传文件」的合规诉求；仅 `ADD COLUMN IF NOT EXISTS`（附加式）。P1 先用环境变量 + 权限点控制。

---

## 5. remote-shell 层（传输层）

| 文件 | 动作 |
|---|---|
| `crates/remote-shell/Cargo.toml` | 加 `sftp` feature + `russh-sftp` optional 依赖 |
| `crates/remote-shell/src/imp/sftp.rs` | 新增：`SftpClient`（通道 + `SftpSession`）、`SftpReadStream`、`SftpWriteStream` |
| `crates/remote-shell/src/sftp.rs` | 新增：与协议无关的 DTO（`SftpEntry` / `SftpListing` / `SftpKind` / `SftpFsStat`）+ feature 分派 |
| `crates/remote-shell/src/sftp/disabled.rs` | 新增：`sftp` 关闭时的占位实现（全部返回 `SshError::Disabled`） |
| `crates/remote-shell/src/error.rs` | `SshError` 增加 `Sftp(String)` 变体 |
| `crates/remote-shell/src/lib.rs` | 导出 `SftpClient` / `SftpEntry` / `SftpListing` / `open_sftp()` / `sftp_enabled()` |

对外 API（service 只依赖这些，不直接见 `russh_sftp`）：

```rust
pub async fn open_sftp(spec: &SshTargetSpec) -> Result<SftpClient, SshError>;

impl SftpClient {
    pub fn host_key(&self) -> &HostKeyInfo;
    pub async fn realpath(&self, path: &str) -> Result<String, SshError>;
    pub async fn list_dir(&self, path: &str, limit: usize) -> Result<SftpListing, SshError>;
    pub async fn stat(&self, path: &str, follow: bool) -> Result<SftpEntry, SshError>;
    pub async fn create_dir(&self, path: &str) -> Result<(), SshError>;
    pub async fn rename(&self, from: &str, to: &str) -> Result<(), SshError>;   // 优先 posix_rename
    pub async fn remove_file(&self, path: &str) -> Result<(), SshError>;
    pub async fn remove_dir(&self, path: &str) -> Result<(), SshError>;
    pub async fn fs_stat(&self, path: &str) -> Option<SftpFsStat>;              // statvfs（扩展不支持则为 None）
    pub async fn open_read(&self, path: &str, offset: u64) -> Result<SftpReadStream, SshError>;
    pub async fn open_write(&self, path: &str, offset: u64, truncate: bool) -> Result<SftpWriteStream, SshError>;
    pub async fn close(self);
}
```

要点：

- `SftpReadStream` / `SftpWriteStream` **自带 client**（Rust 只能单 owner，故用 `Arc<SftpClient>`），否则上层一 `drop` client 就读写失败。
- 删除语义分离：`remove_file` / `remove_dir`（`russh-sftp` 的 `remove` 已按 metadata 分流，但显式区分能给出更准确的错误文案）。
- `list_dir` 内做条目上限（`limit`，默认 2000）与排序（目录优先、按名不区分大小写），返回 `truncated`。
- `fs_info` / `posix_rename` 返回 `Option` / 布尔（扩展不支持时降级），不当作错误。

---

## 6. service 层（编排 + 审计 + 安全闸门）

新增 `crates/service/src/sftp_service.rs`。

### 6.1 复用 ssh_service 的既有能力

`ssh_service.rs` 里三个函数已是 `pub(crate)`，同 crate 直接用：

```rust
ssh_service::load_target_row(id)
ssh_service::auth_from_row(&row)
ssh_service::spec_from_row(&row, auth, strict)
```

复用后在**严格指纹校验、加密凭证解密、超时夹取**上与终端完全一致，不产生第二套安全口径。

### 6.2 配置（沿用 `OnceLock<Config>` 风格）

| 变量 | 默认 | 说明 |
|---|---|---|
| `SSH_SFTP_MAX_CONCURRENT` | 8 | 进程级并发出站连接上限（`Semaphore`） |
| `SSH_SFTP_MAX_PER_USER` | 2 | 单用户并发上限（防一人打满） |
| `SSH_SFTP_IDLE_TIMEOUT_SECS` | 120 | 传输单块无进展超时 → 504 / 断流 |
| `SSH_SFTP_RPC_TIMEOUT_SECS` | 20 | 单次 SFTP RPC（stat / readdir / open）应答超时（读点在 `remote-shell/imp/sftp.rs`，传给 `SftpSession::set_timeout`） |
| `SSH_SFTP_MAX_UPLOAD_BYTES` | 5 GiB | 超限 413，并删临时文件 |
| `SSH_SFTP_MAX_LIST_ENTRIES` | 2000 | 目录条目上限（默认取 `remote_shell::MAX_LIST_ENTRIES`），超出置 `truncated` |
| `SSH_SFTP_DOWNLOAD_TICKET_TTL_SECS` | 60 | 下载票据有效期（读点在 `api::sftp_ticket`） |

> 读写分块固定 256 KiB：api 侧 `DOWNLOAD_CHUNK_BYTES` 决定 `ReaderStream` 的块大小，上传侧按 `Body::into_data_stream()` 的块直接写（不额外攒包）。



### 6.3 错误类型

```rust
pub enum SftpServiceError {
    InvalidInput(String),      // 400 路径非法 / 名称为空 / 含 .. 或控制字符
    HostNotFound(String),      // 404 主机不存在
    HostDisabled(String),      // 400 主机已停用 / 未固定指纹但要求严格校验
    PathNotFound(String),      // 404 NoSuchFile
    PermissionDenied(String),  // 403 远端 EACCES
    Conflict(String),          // 409 目标已存在 / 目录非空
    TooLarge(String),          // 413 超上限
    Busy(String),              // 429 并发超限（全局 Semaphore / 单用户计数）
    Disabled(String),          // 503 sftp feature 未编译 / 环境变量关闭
    Timeout(String),           // 504 连接或单块读写超时
    Transfer(String),          // 502 远端 IO / 协议错误 / 未启用 sftp 子系统
    Internal(String),          // 500 审计 / 数据库失败
}
impl SftpServiceError { pub fn http_status(&self) -> u16; pub fn into_message(self) -> String; }
```

> `Display` 同时实现（`into_message` 以外的日志路径用它）；`map_sftp_error` 只做 `(status, message)` 两段式转换，**不解析错误字符串**。


### 6.4 路径规整（所有入口统一走这一道）

```rust
fn normalize_path(raw: &str) -> Result<String, SftpServiceError> {
    // 1) 长度 1..=4096；2) 拒绝 NUL / 0x01-0x1F / 0x7F（防日志注入与协议异常）
    // 3) 折叠重复 '/'；4) 拒绝任何 ".." 段
    // 5) 写操作必须绝对路径（前端只传列表里拿到的规范化 path）
    // 6) mkdir / rename 的「名称」不含 '/'
}
```

> 说明：SFTP 的越权边界在**远端 sshd 的 OS 权限**，本层只做「非法输入 / 注入 / 误删」防护，不假装做目录沙箱（明确写进 §10 非目标）。

### 6.5 对外函数

```rust
pub async fn list_dir(user_id, target_id, path: Option<String>, show_hidden: bool, limit: Option<usize>) -> Result<SftpListResult, SftpServiceError>;
pub async fn stat(user_id, target_id, path, follow: bool) -> Result<SftpEntryView, SftpServiceError>;
pub async fn create_dir(user_id, target_id, input: SftpCreateDirInput, client_ip) -> Result<SftpEntryView, SftpServiceError>;
pub async fn rename(user_id, target_id, input: SftpRenameInput, client_ip) -> Result<SftpEntryView, SftpServiceError>;
pub async fn delete(user_id, target_id, input: SftpDeleteInput, client_ip) -> Result<SftpDeleteResult, SftpServiceError>;
pub async fn upload_start(user_id, target_id, raw_path: String, overwrite: bool, client_ip) -> Result<SftpUploader, SftpServiceError>;
pub async fn download_open(user_id, target_id, path, client_ip) -> Result<SftpDownload, SftpServiceError>;
pub async fn list_file_ops(target_id: Option<i64>, limit: i64) -> Result<Vec<SftpFileOpView>, SftpServiceError>;
```

- 入参结构体（`SftpCreateDirInput` / `SftpRenameInput` / `SftpDeleteInput`）就是 api 层的 `request_body`：字段用 snake_case 定义、camelCase 走 `#[serde(alias)]`（`new_name|newName`、`allow_dir|allowDir`），与 `httpAdapter` 的请求体键逐字一致。
- `SftpUploader`：`write_chunk(&[u8])` / `finish()` / `abort(reason)`，内部持有临时文件句柄、审计 id 与已写字节。
- `SftpDownload`：`reader`（`Box<dyn AsyncRead + Send + Unpin>`）、`file_name`、`size`、`target_id`、`path`；`CountingReader` 在 EOF 落 `success`、读错 / 被 drop 落 `aborted`（含 `tracing::warn!`）。
- 审计状态机：`running`（插入）→ `success` / `failed` / `aborted`。收尾用 `tokio::spawn` 异步落库，且用**显式 schema 前缀字符串**（异步收尾任务里已没有 task-local）。


---

## 7. api 层（axum 路由）

新增 `crates/api/src/sftp_routes.rs` + `crates/api/src/sftp_ticket.rs`。

### 7.1 路由表（8 受保护 + 1 票据流）

| # | 方法 | 路径 | 权限点 | 说明 |
|---|---|---|---|---|
| 1 | GET | `/api/ops/ssh/targets/{id}/files` | `ssh:sftp:list` | `?path=&showHidden=&limit=` |
| 2 | GET | `/api/ops/ssh/targets/{id}/files/stat` | `ssh:sftp:list` | `?path=&follow=` |
| 3 | POST | `/api/ops/ssh/targets/{id}/files/dirs` | `ssh:sftp:write` | `{parent, name}` |
| 4 | POST | `/api/ops/ssh/targets/{id}/files/rename` | `ssh:sftp:write` | `{path, newName}` |
| 5 | POST | `/api/ops/ssh/targets/{id}/files/delete` | `ssh:sftp:delete` | `{paths:[], allowDir:false}`（**POST**：adapter 的 DELETE 不带 body） |
| 6 | POST | `/api/ops/ssh/targets/{id}/files/upload` | `ssh:sftp:upload` | `?path=&overwrite=`，body = 原始流 |
| 7 | POST | `/api/ops/ssh/targets/{id}/files/download-ticket` | `ssh:sftp:download` | `{path}` → `{ticket, expires_in, file_name, size}` |
| 8 | GET | `/api/ops/ssh/targets/{id}/files/download?ticket=` | —（票据） | 免 auth 中间件，流式 |
| 9 | GET | `/api/ops/ssh/file-ops` | `ssh:sftp:list` | `?targetId=&limit=`，审计列表 |

### 7.2 装配方式（照抄终端票据范式）

```rust
// ① 受保护：7 条 JSON + 1 条上传（上传需关闭 body 上限）
//    在 create_router() 里登记 → 自动叠 auth_middleware + authz_middleware
// ② 票据流：不叠 auth（浏览器 <a download> 带不了 Bearer）
let sftp_download_router = Router::new()
    .route("/api/ops/ssh/targets/{id}/files/download", get(sftp_routes::download_file));
app = app.merge(sftp_download_router);
```

### 7.3 handler 要点

- 上传：`request: Request` 必须是**最后一个**参数；`body.into_data_stream()` 逐块 `write_chunk`；`DefaultBodyLimit::disable()`。
- 下载：消费票据 → `database::with_schema(ticket.schema, …)`（**票据必须带 schema**：下载路由没有 auth 中间件，`schema_prefix()` 会回落 `public`，不写 schema 会把审计写到错的租户）→ `ReaderStream::with_capacity` → `Body::from_stream`。
- 响应头：`Content-Type: application/octet-stream`、`Content-Length`、`Content-Disposition: attachment; filename*=UTF-8''…`（RFC 5987）、`Cache-Control: no-store`、`X-Content-Type-Options: nosniff`。
- 流式响应一旦发出 header 就无法改状态码：中途失败只能**断流**，失败原因落审计 + `tracing::warn!`（前端表现为下载中断）。

### 7.4 `sftp_ticket.rs`（照 `ssh_ticket.rs` 结构）

```rust
pub struct DownloadTicket { user_id, target_id, schema, path, client_ip }
pub struct DownloadTicketStore { /* DashMap + TTL + 单次消费 */ }
impl DownloadTicketStore {
    pub fn issue(&self, ticket: DownloadTicket) -> (String, u64);          // (票据, TTL 秒)
    pub fn consume(&self, token: &str, target_id: i64) -> Option<DownloadTicket>;  // 过期 / 主机不符 → None（且票据已被移除，不可重放）
    pub fn ttl_secs() -> u64;                                              // SSH_SFTP_DOWNLOAD_TICKET_TTL_SECS
}
pub fn store() -> &'static DownloadTicketStore;   // 进程级单例
```

票据 token 用 `uuid v4`（与 `ssh_ticket` 同源），TTL 由 `SSH_SFTP_DOWNLOAD_TICKET_TTL_SECS` 覆盖；`consume` 先 `DashMap::remove` 再校验，**校验失败也拿不回来**（防重放），`issue` 时顺手 `retain` 清理过期票据防内存堆积。


---

## 8. 权限 / 菜单 / 前端映射四处对齐

### 8.1 `api/src/authz.rs`

- `ROUTE_PERMS`：追加 8 条（7 条 JSON + 上传 + 审计列表共 8 条受保护路由；下载流不登记=公开）。
- `SERVICE_FORBIDDEN_ROUTES`：追加 8 条（全部依赖 `UserContext`，服务身份无 `user_id` → 明确 403）。
- `PUBLIC_ROUTES_DECL`：追加 `GET /api/ops/ssh/targets/{id}/files/download`（靠一次性票据，等价于 WS query ticket）。
- 下载流**不建菜单按钮行**（否则自检会把它算成 `db_only`）；权限由 191 号的 `download-ticket` 承载。

### 8.2 `public_initial_data.sql` 新 §11.4（必须位于「12. 默认角色菜单关联」之前）

| id | 名称 | parent | perms | 类型 | 绑定路由 |
|---|---|---|---|---|---|
| 65 | SFTP 文件 | 7 | `ssh:sftp:list` | 菜单（`/ops/sftp`） | `GET /api/ops/ssh/targets/{id}/files` |
| 185 | 浏览目录 | 65 | `ssh:sftp:list` | 按钮 | `GET /api/ops/ssh/targets/{id}/files` |
| 186 | 文件属性 | 65 | `ssh:sftp:list` | 按钮 | `GET /api/ops/ssh/targets/{id}/files/stat` |
| 187 | 新建目录 | 65 | `ssh:sftp:write` | 按钮 | `POST /api/ops/ssh/targets/{id}/files/dirs` |
| 188 | 重命名 | 65 | `ssh:sftp:write` | 按钮 | `POST /api/ops/ssh/targets/{id}/files/rename` |
| 189 | 删除文件 | 65 | `ssh:sftp:delete` | 按钮 | `POST /api/ops/ssh/targets/{id}/files/delete` |
| 190 | 上传文件 | 65 | `ssh:sftp:upload` | 按钮 | `POST /api/ops/ssh/targets/{id}/files/upload` |
| 191 | 下载文件 | 65 | `ssh:sftp:download` | 按钮 | `POST /api/ops/ssh/targets/{id}/files/download-ticket` |
| 192 | 文件操作记录 | 65 | `ssh:sftp:list` | 按钮 | `GET /api/ops/ssh/file-ops` |

> 每个 `ROUTE_PERMS` 权限点都必须有 `sys_menu` 行承载，否则非超管角色永远无法授予该权限。

### 8.3 `apps/web/src/utils/adapters/httpAdapter.ts`

命令名与路由逐字登记（`upload_sftp_file` 只作契约登记，实际走 XHR 以拿进度）；同步补 `tests/utils/adapters/httpAdapter.test.ts` 的 HTTP-only 命令清单。

### 8.4 `components/Sidebar.tsx` 的 `ICON_MAP`

加 `IconFolder: <IconFolder size={18} />`。

---

## 9. 前端设计

| 文件 | 职责 |
|---|---|
| `src/services/sftpService.ts` | 8 个 JSON 命令 + 下载票据封装 + `uploadSftpFile`（XHR 进度、401 续期照 `uploadService.ts`、返回 `abort()`） |
| `src/hooks/useSftpBrowser.ts` | 当前 target / path / entries / loading / error / 排序 / 刷新 / 导航（`open` / `goUp`） |
| `src/components/Ops/SftpBrowserPanel.tsx` | 面包屑 + 工具栏（上级 / 刷新 / 新建目录 / 上传 / 隐藏文件）+ 列表 + 行操作（属性 / 下载 / 重命名 / 删除）+ 上传进度条（上传队列当前内联在此组件，P4 如需多任务再加 `useSftpTransfer`） |
| `src/app/ops/terminal/page.tsx` | 工具栏「SFTP 文件」入口按钮 → `/ops/sftp?target=<当前选中主机>`（方案 §2 D4 / §14） |
| `src/app/ops/sftp/page.tsx` | 页面骨架：左主机列表（复用 `getSshTargets`）+ 右浏览器 + 文件操作记录（`getSftpFileOps`）+ `?target=` 深链 |
| `src/tests/services/sftpService.test.ts` | 命令名 ↔ 路由契约、路径编码、上传 URL / 头构造、票据下载 URL |
| `src/utils/adapters/httpAdapter.ts` | `COMMAND_ROUTE_MAP` 登记 8 个命令（`upload_sftp_file` 只作契约登记，实际走 XHR 拿进度） |
| `src/components/Sidebar.tsx` | `ICON_MAP` 增 `IconFolder`（菜单 65 图标） |

> 上传队列 / 进度 UI 目前内联在 `SftpBrowserPanel`（单任务 + `abort()`）；多任务并行与「传输历史」列表留到 P4 再拆 `useSftpTransfer` + `SftpTransferList`。


关键交互：

- **下载**：`POST download-ticket` → `const a = document.createElement('a'); a.href = url; a.download = fileName; a.click()`。大文件由浏览器直写磁盘。
- **上传**：`XMLHttpRequest` + `xhr.upload.onprogress`；浏览器自身流式发送 Blob，不整文件进 JS 内存。
- **覆盖**：上传前 `stat` 探测；已存在则弹「覆盖 / 跳过」；服务端 `overwrite=false` 兜 409 双保险。
- **删除**：非空目录服务端 409（P1 不做递归），前端提示改用「单文件删除」或 P4 递归。

---

## 10. 安全设计

| 风险 | 处置 |
|---|---|
| 越权访问主机 | 所有入口先 `load_target_row`（软删视为不存在），与终端同一口径 |
| 指纹绕过 | 复用 `spec_from_row(strict…)`；`open_sftp` 与终端同一 `check_server_key` |
| 凭证泄漏 | 零新增凭证路径；`SshTargetSpec` 的 `Debug` 已脱敏，日志不打 `auth` |
| 大文件打爆内存 | 上传分块读 → 分块写；下载 `Body::from_stream`；两侧均有上限与超时 |
| 误删 / 覆盖 | 上传走临时文件 + `posix_rename` 原子替换；删除仅单文件 / 空目录；前端二次确认 |
| 路径注入 / 控制字符 | `normalize_path` 统一拦截 NUL / 控制字符 / `..`；响应头 `filename` 做 RFC 5987 编码 |
| 下载链接泄漏 | 一次性票据 + 60s TTL + 绑定 `user_id / target_id / schema / path` |
| 连接风暴 | 全局 + 用户双层信号量；`Drop` 归还，断流不泄漏 |
| 审计缺失 | 写 / 传输操作全量落 `ops_ssh_file_op`；客户端中断记 `aborted`（`Drop` 兜底） |
| 服务身份（API Key）滥用 | 全部登记 `SERVICE_FORBIDDEN_ROUTES` → 403 |
| 租户串写 | 票据路由必须 `with_schema` + 审计用显式前缀 |

---

## 11. 测试与验收

- `cargo test -p remote-shell`：路径规整 / 条目排序纯函数；`sftp` feature 关闭时 `open_sftp` 返回 `Disabled`。
- `cargo test -p service sftp`：`normalize_path` 全用例（`..` / NUL / 超长 / 空名 / 相对路径）；`SftpServiceError::http_status` 映射；上传入参校验。
- `cargo test -p api authz`：`ROUTE_PERMS × SERVICE_FORBIDDEN_ROUTES × PUBLIC_ROUTES_DECL` 自洽（含新增 8 + 1 条）。
- `cargo test -p api sftp`：票据单次消费 / 过期 / 主机不匹配 / 未知票据；`content_disposition` 的 RFC 5987 编码（中文名 / 纯 ASCII）。
- `pnpm --filter web exec tsc --noEmit` + `jest sftpService`（命令 ↔ 路由契约、路径编码、上传 URL / 头）。
- 手工验收：目录浏览（符号链接 / 隐藏文件 / 中文名）→ 上传（1MB / 200MB / 断网中断）→ 下载（1GB，观察浏览器直下）→ 覆盖确认 → 新建 / 重命名 / 删除 → 行内「属性」弹窗（符号链接取目标属性）→ 非空目录删除报 409 → 未启用 sftp 的主机报友好错误 → 无权限账号按钮不可见 → 审计列表有记录 → 客户端断开后审计为 `aborted`。
- 入口验收：`/ops/terminal` 工具栏「SFTP 文件」按钮 → 选中主机时跳 `/ops/sftp?target=<id>` 并自动选中该主机；未选中时跳 `/ops/sftp`。
- 本轮复核状态（2026-12-08）：上述前端 `tsc --noEmit` / `jest`、后端 `cargo test` 与手工验收**尚未实跑**（构建环境未装 `node_modules`、无真实 SFTP 目标机），逐项记录见 §12.1「（2）验证待补」。

---

## 12. 实施阶段与文件清单

### P1 浏览 + 下载
`remote-shell`（feature / `imp/sftp.rs` / `sftp.rs` / `error.rs` / `lib.rs`）、`terminal_module_migration.sql`、`models.rs`、`service/src/sftp_service.rs`、`api/src/sftp_ticket.rs` + `sftp_routes.rs` + `lib.rs`、`authz.rs` 三张表、`public_initial_data.sql` §11.4、前端 `sftpService` + `useSftpBrowser` + `SftpBrowserPanel` + `/ops/sftp` 页面 + `httpAdapter` + Sidebar 图标。

### P2 上传（已实施）
`upload_start`（临时文件 `.‹name›.sftptmp-‹opId›` + `posix_rename` 原子替换 + 413 / 409 / 504 + `abort()` 清理临时文件并记 `failed`）、`SftpWriteStream`、前端 XHR 进度条（内联在 `SftpBrowserPanel`）、按钮 190、超限与中断审计。

### P3 文件管理（已实施）
mkdir / rename / delete（批量、非空目录 409）+ 文件操作记录 UI + 按钮 187–189、192。

### P4 增强（可选）
分片续传（先给 `SftpUploadQuery` / `upload_start` 补 `offset`，init/complete 形状照大文件分片上传文档）、Range 下载、递归删除、打包下载、`chmod`、`sftp_enabled` 列、小文件在线编辑、`fs_info` 配额展示（已提前实现）、多任务上传队列（`useSftpTransfer` + `SftpTransferList`）。

### 12.1 未完成清单（2026-12-08 复核，逐项带代码证据）

> 口径：只列「文档要求 / 已规划但代码里没有」的项，每条给出**当前证据**与**落地要点**，下次复核不必再翻代码。
> P1–P3 已闭环（含 `/ops/terminal` 入口按钮、行内文件属性弹窗）；下表除「验证待补」外均属 P4 增强。

#### （1）功能缺失

| # | 未完成项 | 证据（现状） | 落地要点 / 依赖 |
|---|---|---|---|
| U1 | **上传 `offset` 未接到 api / service** | `SftpUploadQuery` 只有 `path` / `overwrite`（`api/src/sftp_routes.rs:78-84`）；`upload_start(user_id, target_id, raw_path, overwrite, client_ip)` 无 `offset`（`service/src/sftp_service.rs:1130-1136`）。底层已支持：`SftpClient::open_write(path, offset, truncate)`（`remote-shell/src/sftp.rs:245-262`） | 一切分片 / 续传的前置；先定语义（续写目标文件 vs 跨请求复用临时文件），再决定临时文件 + `posix_rename` 的原子替换是否保留 |
| U2 | **分片 / 断点续传**（init / chunk / complete） | 无任何 chunk 路由；上传仍是「单请求原始流 → 一次性写临时文件」（同 U1 证据） | 依赖 U1；协议形状照 `../大文件分片上传与断点续传设计.md`；**不复用** `upload:*` 权限点 |
| U3 | **Range 下载 / 断点续传下载** | `download_open` 固定 `open_read(&path, 0)`（`sftp_service.rs:1271`）；`download_file` 不读 `Range` 头，恒 200 + 全量 `Content-Length`（`api/src/sftp_routes.rs:317-373`） | 解析 `Range: bytes=start-end` → `open_read(path, start)` + 206 / `Content-Range` / `Accept-Ranges`；`PUBLIC_ROUTES_DECL` 已登记该 GET，无需加菜单 |
| U4 | **递归删除目录** | `delete` 显式 409「当前版本不支持递归删除」（`sftp_service.rs:927`） | 需要「先列目录后删」的深度优先实现 + 递归深度 / 条目数上限（防误删与超时）；前端删除弹窗文案（`SftpBrowserPanel.tsx:546-548`）同步改 |
| U5 | **目录打包下载（zip 流）** | `download_open` 对目录直接 409「请先打包，见 P4」（`sftp_service.rs:1253-1255`） | 服务端边读边压 → `Body::from_stream`；`Content-Length` 未知时去掉该头、保持 chunked |
| U6 | **`chmod` / `chown`** | `remote-shell` 无 setstat / set_metadata 类 API（`SftpClient` 仅 `create_dir` / `rename` / `remove_*` / `open_*` / `stat` / `fs_stat`） | 新增 `SftpClient::set_metadata`；权限点建议复用 `ssh:sftp:write`，若新增 `ssh:sftp:chmod` 则按 §8 三表 + 菜单逐字登记 |
| U7 | **`ops_ssh_target.sftp_enabled` 列**（单机禁传） | 未加列；全仓只有编译期开关 `remote_shell::sftp_enabled()`（`remote-shell/src/lib.rs:35-39`） | 按 §4.2 附加式加列（`ADD COLUMN IF NOT EXISTS … DEFAULT 1`）+ `open_client` 早退 + 列表页禁用入口 |
| U8 | **小文件在线文本编辑** | 前端无编辑器；后端无「读文本 / 写回」接口 | 建议限大小（如 ≤ 256 KiB）+ UTF-8 校验；写回仍走临时文件 + `posix_rename` |
| U9 | **多任务上传队列**（`useSftpTransfer` + `SftpTransferList`） | 全仓无这两个文件；上传状态内联在 `SftpBrowserPanel`（单任务 + `abort()`） | 从面板抽出队列 hook，保留「覆盖确认 / 进度 / 中断」三件套；审计侧无需改（每次上传已有独立 `op_id`） |
| U10 | **本地 ↔ 远端双栏拖拽、文件夹整体上传** | 无 | 依赖 U2（文件夹 = 多文件 + 目录树）；拖拽可用 `@mantine/dropzone`（`apps/web/package.json` 已依赖） |

#### （2）验证待补（DoD 未闭合，非功能缺失）

| # | 项 | 现状 |
|---|---|---|
| V1 | `pnpm --filter web exec tsc --noEmit` | 本轮环境未安装 `node_modules`（`apps/web/node_modules/.bin` 不存在）且 npm 走公网被拒（`EPERM`），**未实跑** |
| V2 | `pnpm --filter web exec jest sftpService / httpAdapter` | 同上未跑；本轮已把 8 条 SFTP 命令补进 `httpAdapter.test.ts` 的 HTTP-only 清单，并新增「映射表 ↔ 清单成对登记」断言 |
| V3 | `cargo test -p remote-shell` / `-p service sftp` / `-p api sftp` / `-p api authz` | 用例均在仓库（`sftp_service.rs` 9 条、`sftp_ticket.rs` 5 条、`sftp_routes.rs` 2 条 `content_disposition`），本轮未编译验证 |
| V4 | §11 手工验收（1GB 直下 / 断网中断记 `aborted` / 非空目录 409 / 未开 `Subsystem sftp` 的友好错误） | 需真实 SFTP 目标机，未执行 |

#### （3）明确「不做」（非待办，避免被当成遗漏）

- 复用终端会话的「同一连接多通道复用」、进程内连接池：见 §2 D1，`open_client` 保持「一请求一连接」。
- SFTP 作为服务端（被人连）、SCP 回退、远端目录沙箱（chroot）：见 §0.2 与 §10 非目标。


---

## 13. 风险与回滚

| 风险 | 影响 | 缓解 |
|---|---|---|
| 目标机未开 `Subsystem sftp` | 上传 / 下载全不可用 | 错误文案直接给排查指令；列表页对该主机禁用入口 |
| 老 sshd 不支持 `posix-rename` / `statvfs` | 覆盖不原子 / 无配额 | `posix_rename` 失败降级为 `rename`；`fs_info` 返回 `None` 不报错 |
| 代理 / 网关超时切断长连接 | 大文件传输中断 | 文档明确 Nginx `proxy_read_timeout` 建议值；P4 断点续传兜底 |
| 前端上传无服务端进度 | 只能显示「浏览器已发送」 | 明确文案「已发送 X MB」；P4 分片可给准确进度 |
| 每次都握手 | 目录切换稍慢 | 列表接口一次返回 `fs` + 条目；前端做短时内存缓存（同 target + path） |
| 迁移脚本写错列 | 老租户建表失败 | 只用 `CREATE TABLE IF NOT EXISTS` + `CREATE INDEX IF NOT EXISTS`，单租户失败仅 `warn` |

回滚：

1. 前端：删 `/ops/sftp` 页面 + `Sidebar` 的 `IconFolder` + `httpAdapter` 的 8 条映射（页面即下线）。
2. 权限：删菜单 65 与按钮 185–192（先删 `sys_role_menu` 引用）、删 `ROUTE_PERMS` / `SERVICE_FORBIDDEN_ROUTES` / `PUBLIC_ROUTES_DECL` 的 9 条登记。
3. 后端：删 `sftp_routes` / `sftp_ticket` 模块与 `lib.rs` 的 merge；`sftp` feature 关掉后 `open_sftp` 返回 `Disabled`，上层自动 503，**不会编译失败**。
4. 数据：`ops_ssh_file_op` 表保留（不删历史审计），需要彻底移除时再 `DROP TABLE`。

---

## 14. 与既有文档的交叉链接

- 终端方案 §0.2：「SFTP / 文件上传下载」由 P2 调整为独立文档（本文），入口按钮加在 `/ops/terminal` 页工具栏。
- 大文件分片上传文档：P4 分片续传沿用其 `init / chunk / complete` 状态机，但**不复用** `upload:*` 权限点（远端文件与对象存储是两套生命周期）。
- 网络监控 / kill 文档：同构范式（环境开关 + 权限点 + 按钮 + `SERVICE_FORBIDDEN_ROUTES` + 幂等迁移），本文按同一模板落地。

---

## 15. 已决事项（原「待确认」三项）

| # | 议题 | 结论 | 理由 |
|---|---|---|---|
| Q1 | 独立页面还是终端页 Tab | **独立页面** `/ops/sftp`（菜单 65，父 7） | 信息密度、权限点独立、深链可分享 |
| Q2 | 权限点命名 | `ssh:sftp:list / write / delete / upload / download`（5 个，模块仍是 `ssh`） | 沿用「模块:资源[:动作]」3 段式；`ops:ssh:*` 4 段已被 `authz` 单测判为非法 |
| Q3 | 分期 | P1 浏览 + 下载 → P2 上传 → P3 管理 → P4 增强 | 下载无需写入面，风险最低；上传需要临时文件 / 原子替换等写路径，单独一期便于回归 |

> 如后续需要「单台主机禁传文件」（合规审计常见诉求），按 §4.2 追加 `sftp_enabled` 列并在此文档登记即可，无需改表结构以外的东西。






