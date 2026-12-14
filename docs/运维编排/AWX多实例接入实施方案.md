# AWX（Ansible Tower）多实例接入实施方案

> **关联文档**：`../运维采集模块/运维采集模块实施方案.md`（下称“ops 方案”，沿用其分层 / 加密 / 权限口径）、`../运维终端/SSH终端实施方案.md`（沿用其「表 + 服务 + 路由 + 权限 + 菜单」落地顺序）、`../API-Swagger规范.md`
> **落地形态**：在现有 `assets-platform` 上增量扩展；**不改** `ops_connection` / `assets` / `asset_category` / `ops_ssh_*` 任何列
> **状态**：方案已定稿（待实施） · **更新日期**：2026-12-07

---

## 0. 文档定位与本期边界

### 0.1 本期做什么

1. **多 AWX 实例接入**：新增 `ops_awx_connection`，用 DB 存多套 AWX（Ansible Tower）实例配置（`base_url` + 认证方式 + 凭证密文 + TLS 策略），通过其 `/api/v2/` REST API 与平台打通。
2. **触发作业闭环**：新增 `ops_awx_job`，把「本地 jobId ↔ AWX `awx_job_id` ↔ `connection_id`」一一映射，支撑「触发 → 查状态 → 拉输出 → 取消」。
3. **服务层**：新增 `crates/service/src/awx_service.rs`，`AwxClient` **与配置来源无关**（端点由调用方传入），既服务 DB 多实例，也给单测/未来其它来源复用。
4. **接口层**：新增 `crates/api/src/awx_routes.rs`，连接 CRUD + 测试 + 模板列表 + 触发 + 作业查询 / 输出 / 取消 / SSE 实时流。
5. **权限与菜单**：新增 `awx:*` 权限点，写入 `authz::ROUTE_PERMS`、`sys_menu` 菜单与按钮种子；高危写操作进 `SERVICE_FORBIDDEN_ROUTES`。
6. **前端**：`apps/web/src/services/awxService.ts` + `/ops/awx` 页面（连接管理 + 模板触发 + 作业实时输出）。

### 0.2 本期不做什么

| 不做 | 归属 |
|---|---|
| Ansible**控制节点**能力（平台自己当控制节点跑 playbook / 动态 inventory） | 不做（平台只做 AWX 的 API 客户端；见 §2 D1 的边界） |
| `ansible-pull` / connection plugin / 复刻 `remote-shell` | 不做（`remote-shell` 是 SSH 传输 lib，与 AWX HTTP 路径无关） |
| Inventory / Host / Credential / Project 的完整 CRUD | P2（本期只读 `job_templates` 并触发） |
| 组织（Organization）/ 用户（User）同步与 SSO 对接 AWX | 不做规划 |
| AWX 侧 Webhook（AWX 本身无原生 webhook） | 不做；实时输出用后端轮询 + SSE 转发（§2 D4） |
| 作业输出**持久化归档**（对象存储） | P2（本期只在 `ops_awx_job` 记元数据 + 现拉现看） |
| 定时 / cron 触发、工作流（Workflow）模板 | P2（本期只做普通 `job_template` 手动触发） |

### 0.3 验收口径（DoD）

- 后端：**连接 CRUD + 测试 + 模板 + 触发 + 作业（查/输出/取消/SSE）** 全部落地，命名与 `authz::ROUTE_PERMS`、`sys_menu`、`httpAdapter` 三处逐字对齐。
- 多实例：新增两个不同 AWX 实例后可分别 CRUD / 测试 / 触发；`GET /api/awx/jobs/{jobId}` 能凭本地 jobId 精确路由到其所属实例并返回正确结果。
- 数据：`ops_awx_connection` / `ops_awx_job` 随 `init_tenant_tables`（新租户）与 `init_postgres_database`（存量租户）自动创建。
- 安全：凭证仅以 AES-256-GCM 密文落库；任何响应 / 日志 / `Debug` 都不含明文；`extra_vars` 密文落库、审计日志不含正文；自签证书需显式 `verify_tls=false` 并在响应中可感知。
- 验证：`cargo test -p service awx`、`cargo test -p api awx`、`cargo test -p api authz`、`cargo test -p apidoc`、`cargo check -p service -p api -p bootstrap -p database`、`pnpm --filter web exec tsc --noEmit` 全绿。

---

## 1. 现状核查结论（实施前必须知道的硬事实）

### 1.1 全仓**没有任何** Ansible / AWX 代码，也不是「平台当控制节点」

| 能力 | 现状 | 证据 |
|---|---|---|
| Ansible / AWX / Tower 代码 | **完全没有** | 全仓 `git grep -i ansible\|awx\|tower` 无业务命中 |
| SSH 客户端 | 有，但不是 AWX 通道 | `crates/remote-shell`（russh 0.65，纯 SSH **client** lib），与 AWX `/api/v2/` HTTP 无关，**不改** |
| 外部连接 CRUD + 凭证加密 | 现成模板 | `crates/service/src/ops_service.rs`（`encrypt_auth()` = `utils::crypto::encrypt_api_key(serde_json)`） |
| reqwest 客户端 + 认证头 + 错误映射 | 现成模板 | `crates/llm-openai/src/client.rs`（`bearer_auth` / 状态码分类 / `parse_json`） |
| `reqwest` 依赖 | 已在 `service` | `crates/service/Cargo.toml:37` `reqwest.workspace = true` |

> 结论：本方案是**从 0 到 1** 的独立模块，唯一可复用的是「连接 CRUD + AES-GCM 凭证」范式与 reqwest 客户端范式；**不触碰** `remote-shell`。

### 1.2 reqwest 0.13 的 TLS provider 坑（决定单测必须装 provider）

- 根 `Cargo.toml` 的 `reqwest 0.13` 用 `rustls-no-provider`：**必须先调用 `utils::tls::install_rustls_crypto_provider()` 再 `ClientBuilder::build()`**，否则建 `Client` panic。
- 进程启动流程已调用该函数；**但 unit test 进程不会自动跑启动流程** → `awx_service` 的单测在 `Client::new` 前需手动 `let _ = utils::tls::install_rustls_crypto_provider();`。
- `danger_accept_invalid_certs(!verify_tls)` 用于自签 AWX 证书；默认 `verify_tls=true`（严格校验）。

### 1.3 无 mock HTTP 库 → 用 `TcpListener` 起假 AWX

- 全仓无 `wiremock` / `httpmock` / `mockito`。
- 单测假服务器照 `crates/ops/src/connector/docker.rs::spawn_fake_docker`：`TcpListener::bind("127.0.0.1:0")` + 手写最小 HTTP/1.1 响应，读完请求行即回固定 JSON。
- 可覆盖：`ping`（无鉴权）、`me`、`job_templates` 列表、`launch`（201）、`jobs/{id}`、`jobs/{id}/stdout?format=txt`、`jobs/{id}/cancel`（202）、401/403/404/500 错误分支。

### 1.4 三条硬约束

1. **前端纯 HTTP 单通道**（`apps/web/src/utils/adapters/index.ts` 恒为 `'http'`）→ 全部走 REST + SSE，不新增 Tauri 命令。
2. **凭证加密密钥全仓唯一**：`LLM_KEY_ENCRYPT_KEY` 前 32 字节（AES-256-GCM，`base64(nonce + ciphertext)`）→ AWX token / 密码复用 `utils::crypto::encrypt_api_key` / `decrypt_api_key`，**不引入第二套密钥**；缺失时保存凭证直接报错，禁止明文兜底。
3. **AWX 无原生 webhook** → 想「实时看输出」只能后端**轮询** AWX 再以 **SSE** 推给前端（照 `api/src/chat_routes.rs:86-213` 的 SSE 用法）。

---

## 2. 关键设计决策（含权衡）

### D1 数据模型：新建 `ops_awx_connection` / `ops_awx_job`，**不复用 `ops_connection`**

`ops_connection` 的语义是「只读采集连接（Docker/Swarm/K8s）」：`ops::Provider` 枚举、`service::provider_options()`、`allowed_auth_types()`、采集调度全部围绕采集。AWX 是**动作型**外部系统（触发作 业、流式输出、取消），生命周期与采集完全不同。把 `awx` 塞进 `Provider` 会污染采集链路的枚举与前端下拉。→ **独立两表**（与 SSH 终端不复用 `ops_connection` 同一理由）。

### D2 `AwxClient` 配置来源无关（这是「多实例」的关键）

`AwxClient::new(&AwxEndpoint)` 只吃一个「已解密的端点描述」，**不读全局配置、不读环境变量**。DB 场景下由 `awx_service::connection_to_endpoint(row)` 解密凭证后构造；单测场景直接传 `AwxEndpoint`。→ 同一套客户端既能服务 N 个 DB 实例，也天然可测。

### D3 `ops_awx_job` 是**核心表**，不是可选审计表

触发后前端只拿到**本地 jobId**；后续「查状态 / 拉输出 / 取消」都要靠它反查出 `connection_id`（决定打哪个 AWX）与 `awx_job_id`（决定 AWX 内哪条 job）。没有它就无法在多实例下正确路由。→ 核心表，随触发即写、状态可回写。

### D4 实时输出 = 后端轮询 + SSE 转发（AWX 无 webhook）

- 前端订阅 `GET /api/awx/jobs/{jobId}/stream`（SSE）。
- 后端 `tokio::time::interval(2s)` 轮询 `GET /api/v2/jobs/{awx_job_id}/`（状态）+ 增量 `GET .../stdout/?format=txt&start_line=N`（输出），以 `event: status` / `event: stdout` 推给前端。
- 支持 `since_line` 断线续拉；作业进入终态（`successful/failed/error/canceled`）后推一条 `event: done` 并结束流。

### D5 TLS：默认严格校验，自签需显式放宽

`ops_awx_connection.verify_tls` 默认 `1`；管理员为自签 AWX 显式关掉时，`danger_accept_invalid_certs(true)`，并在 `AwxConnectionView` 回显 `verify_tls=false` 供前端标风险。

### D6 认证：token（主）/ basic（备），只回 hint

`auth_type ∈ {token, basic}`：token → `Authorization: Bearer`；basic → `Authorization: Basic`。落库只存密文 + `credential_hint`（如「Token（已配置）」），View 永不含明文。

---

## 3. 数据模型

### 3.1 迁移文件 `crates/database/src/sql/awx_module_migration.sql`

沿用 `{schema}` 占位、`CREATE TABLE IF NOT EXISTS`、`COMMENT ON`、软删 `deleted` 的既有 DDL 风格（照 `terminal_module_migration.sql`）。**独立文件**，不复用 terminal 迁移，模块边界清晰。

**表 A：`ops_awx_connection`（AWX 实例配置）**

```sql
CREATE TABLE IF NOT EXISTS {schema}.ops_awx_connection (
    id BIGINT PRIMARY KEY,
    connection_name VARCHAR(100) NOT NULL,
    base_url VARCHAR(255) NOT NULL,        -- 例 https://awx.example.com，不含 /api/v2
    auth_type VARCHAR(16) NOT NULL,        -- token / basic
    auth_config_enc TEXT,                  -- {"token"} 或 {"username","password"} 的 AES-GCM 密文
    credential_hint VARCHAR(128),
    verify_tls SMALLINT NOT NULL DEFAULT 1,
    timeout_secs INTEGER NOT NULL DEFAULT 30,
    awx_version VARCHAR(64),               -- ping 拿到的版本，便于排障
    enabled SMALLINT NOT NULL DEFAULT 1,
    description TEXT,
    last_connected_at TIMESTAMPTZ,
    last_error TEXT,
    created_by BIGINT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_by BIGINT,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    deleted SMALLINT NOT NULL DEFAULT 0
);
COMMENT ON TABLE {schema}.ops_awx_connection IS 'AWX（Ansible Tower）实例配置；凭证 AES-256-GCM 密文，密钥来自 LLM_KEY_ENCRYPT_KEY';
COMMENT ON COLUMN {schema}.ops_awx_connection.base_url IS 'AWX 根地址，如 https://awx.example.com（不含 /api/v2，代码统一拼）';
COMMENT ON COLUMN {schema}.ops_awx_connection.auth_type IS '认证方式：token（Bearer）/ basic（用户名+密码）';
COMMENT ON COLUMN {schema}.ops_awx_connection.auth_config_enc IS '凭证密文，只进不出';
COMMENT ON COLUMN {schema}.ops_awx_connection.verify_tls IS '1=校验 TLS 证书；0=允许自签（管理员显式放宽，标记风险）';
CREATE UNIQUE INDEX IF NOT EXISTS uk_ops_awx_connection_name
    ON {schema}.ops_awx_connection(connection_name) WHERE deleted = 0;
```

**表 B：`ops_awx_job`（触发作业记录 / 状态映射）**

```sql
CREATE TABLE IF NOT EXISTS {schema}.ops_awx_job (
    id BIGINT PRIMARY KEY,                 -- 本地雪花 id
    connection_id BIGINT NOT NULL,         -- 软引用 ops_awx_connection.id
    template_id BIGINT NOT NULL,           -- AWX job_template id
    template_name VARCHAR(255),
    awx_job_id BIGINT,                     -- launch 返回的 AWX job id
    job_type VARCHAR(16) NOT NULL DEFAULT 'run',   -- run / check
    status VARCHAR(24) NOT NULL DEFAULT 'new',
    failed SMALLINT NOT NULL DEFAULT 0,
    limit_pattern VARCHAR(255),
    extra_vars_enc TEXT,                   -- extra_vars 的 AES-GCM 密文（可能含敏感值）
    started_at TIMESTAMPTZ,
    finished_at TIMESTAMPTZ,
    elapsed REAL,
    job_explanation TEXT,
    launched_by BIGINT,
    client_ip VARCHAR(64),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    deleted SMALLINT NOT NULL DEFAULT 0
);
COMMENT ON TABLE {schema}.ops_awx_job IS 'AWX 作业触发记录：本地 id ↔ awx_job_id，状态/耗时同步自 AWX';
CREATE INDEX IF NOT EXISTS idx_ops_awx_job_conn ON {schema}.ops_awx_job(connection_id, created_at DESC) WHERE deleted = 0;
CREATE INDEX IF NOT EXISTS idx_ops_awx_job_awx ON {schema}.ops_awx_job(awx_job_id) WHERE deleted = 0;
```

### 3.2 模型 `crates/database/src/models.rs`

新增 `OpsAwxConnection`、`OpsAwxJob`（`#[derive(...FromRow)]`），约定与 `OpsSshTarget` 一致：

- `i64` 主键 / 引用用 `serialize_with = "i64_to_string"`（可选引用用 `opt_i64_to_string`）。
- `auth_config_enc` / `extra_vars_enc` 加 `#[serde(skip)]`（密文也不下发）。
- 时间字段 `DateTime<Utc>`；`verify_tls` / `enabled` / `failed` 用 `i16`（DB 是 SMALLINT），转 view 时 `!= 0`。

### 3.3 迁移接线 `crates/database/src/postgres.rs`

- 新增 `migrate_tenant_awx_tables(pool, schema)`（`include_str!("sql/awx_module_migration.sql")`）。
- 新增 `migrate_all_tenant_awx_tables(pool)`（遍历 `public.sys_tenant` 启用租户；单租户失败仅 `warn` 不阻断，照 `migrate_all_tenant_terminal_tables`）。
- **新租户**：`init_tenant_tables` 在 `migrate_tenant_terminal_tables(...)` 之后追加 `migrate_tenant_awx_tables(pool, schema).await?`（postgres.rs:900 处）。
- **存量租户**：`init_postgres_database` 的 step 11.x（postgres.rs:1324「迁移其余租户运维终端表」之后）追加：
  `run_init_step(&mut failures, "其余租户 AWX 表迁移", migrate_all_tenant_awx_tables(&pool))`。

---

## 4. 后端实现

### 4.1 依赖

`crates/service/Cargo.toml` 已有 `reqwest` / `serde` / `serde_json` / `chrono` / `tracing` / `sqlx` / `utils` / `database` / `tokio` / `futures`。
**需补一行** `thiserror.workspace = true`（已存在于 `[workspace.dependencies]`，供 `AwxError` 派生）。
若不想加：手写 `enum AwxError` + 手写 `Display` + `http_status()`，风格对齐 `SshMonitorError`（二选一，推荐 `thiserror`）。

`crates/service/src/lib.rs` 注册 `pub mod awx_service;`（与 `ssh_service` / `ops_service` 并列）。

### 4.2 类型与 `AwxError`

```rust
#[derive(Clone)]
pub enum AwxAuth { Token { token: String }, Basic { username: String, password: String } }
impl std::fmt::Debug for AwxAuth { /* 手写掩码，绝不打明文 */ }

#[derive(Clone)]
pub struct AwxEndpoint {
    pub base_url: String,   // 已归一化：去尾 /，剥 /api/v2
    pub auth: AwxAuth,
    pub verify_tls: bool,
    pub timeout: std::time::Duration,
}

#[derive(Debug, thiserror::Error)]
pub enum AwxError {
    #[error("AWX 配置错误: {0}")]        Config(String),      // → 400
    #[error("AWX 连接失败: {0}")]        Transport(String),   // → 502
    #[error("AWX 请求超时")]             Timeout,             // → 504
    #[error("AWX 认证失败或无权限")]      Unauthorized,        // → 400（不回传原始报文体）
    #[error("AWX 资源不存在")]           NotFound,            // → 404
    #[error("AWX 响应解析失败: {0}")]     Decode(String),      // → 502
    #[error("AWX 业务错误: {0}")]         Api(String),         // → 502
    #[error("{0}")]                      Db(String),          // → 500
}
impl AwxError { pub fn http_status(&self) -> u16 { /* 按上注释映射 */ } }
```

> 状态码分类照 `llm-openai/src/client.rs::parse_json`：先看 `reqwest::Error`（超时 / 连接 / 解码），再看 HTTP 状态（401/403/404/其它），最后 `serde_json` 解析。

### 4.3 `AwxClient`（配置来源无关）

```rust
struct AwxClient { http: reqwest::Client, base: String, auth: AwxAuth }

impl AwxClient {
    fn new(ep: &AwxEndpoint) -> Result<Self, AwxError> {
        utils::tls::install_rustls_crypto_provider(); // 幂等；保证 test / 独立调用也安全
        let http = reqwest::Client::builder()
            .timeout(ep.timeout)
            .danger_accept_invalid_certs(!ep.verify_tls)
            .user_agent("assets-platform/awx")
            .build()
            .map_err(|e| AwxError::Config(e.to_string()))?;
        Ok(Self { http, base: normalize_base(&ep.base_url), auth: ep.auth.clone() })
    }

    fn req(&self, b: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        match &self.auth {
            AwxAuth::Token { token } => b.bearer_auth(token),
            AwxAuth::Basic { username, password } => b.basic_auth(username, Some(password)),
        }
    }

    async fn ping(&self) -> Result<AwxPing, AwxError>;                    // GET  /api/v2/ping/（无需鉴权）
    async fn me(&self) -> Result<AwxMe, AwxError>;                        // GET  /api/v2/me/
    async fn list_templates(&self, page: u32, search: Option<&str>)
        -> Result<AwxPage<AwxTemplate>, AwxError>;                        // GET  /api/v2/job_templates/?page=&search=
    async fn launch(&self, tpl: i64, body: &AwxLaunchBody)
        -> Result<AwxJob, AwxError>;                                     // POST /api/v2/job_templates/{tpl}/launch/ → 201
    async fn get_job(&self, awx_job_id: i64) -> Result<AwxJob, AwxError>; // GET  /api/v2/jobs/{id}/
    async fn job_stdout(&self, awx_job_id: i64, start_line: u64)
        -> Result<String, AwxError>;                                     // GET  /api/v2/jobs/{id}/stdout/?format=txt&start_line=
    async fn cancel(&self, awx_job_id: i64) -> Result<(), AwxError>;      // POST /api/v2/jobs/{id}/cancel/ → 202
}
```

- `normalize_base`：`trim_end_matches('/')`；若误填以 `/api/v2` 结尾则剥掉；校验 scheme ∈ {http, https}，否则 `Config`。
- 所有 GET 统一 `req(...).send()` → 状态码分类 → `parse_json`；`job_stdout` 走 `.text()`（`format=txt`）。

### 4.4 DTO

- `AwxAuthPayload`（`#[serde(tag = "type", rename_all = "snake_case")]`：`Token { token }` / `Basic { username, password }`），手写 `Debug` 掩码；`AwxSecret` 为落库 serde 结构，`encrypt_api_key(serde_json)` / `decrypt_api_key` 互转。
- `AwxConnectionInput`：`connection_name` / `base_url` / `auth_type` / `auth`（编辑时缺省 = 保留原凭证）/ `verify_tls` / `timeout_secs` / `description` / `enabled`。
- `AwxConnectionView`：**无密文**——`has_credential` + `credential_hint` + `awx_version` + `verify_tls` + `last_connected_at` + `last_error` + 时间戳。
- `AwxTemplateView`（id / name / description / job_type 等裁剪字段）、`AwxPage<T>`（count / next / previous / results）。
- `AwxLaunchInput`：`extra_vars: Option<serde_json::Value>` / `limit` / `job_type`（run|check）/ `verbosity`。
- `AwxJobView`：本地 `id` + `awx_job_id` + `connection_id` + `template_name` + `status` + `failed` + `started_at` / `finished_at` / `elapsed` + `job_explanation`。

### 4.5 服务入口（`awx_service.rs`）

**连接 CRUD + 凭证**（照 `ssh_service`）：

```text
list_connections() -> Vec<AwxConnectionView>
get_connection(id) -> AwxConnectionView
create_connection(input, user_id) -> AwxConnectionView      // 校验 base_url、名称唯一、加密凭证
update_connection(id, input, user_id) -> AwxConnectionView  // 凭证缺省=保留；名称唯一（排除自身）
delete_connection(id) -> ()                                 // 软删，deleted=1
test_connection(id) -> AwxConnTestResult                    // ping + me；写回 awx_version/last_connected_at/last_error
test_draft(input) -> AwxConnTestResult                      // 表单未保存时用明文凭证临时测
```

**作业**：

```text
list_job_templates(connection_id, page, search) -> AwxPage<AwxTemplateView>
launch_job(connection_id, template_id, input, user_id, client_ip) -> AwxJobView
get_job(local_job_id) -> AwxJobView                          // 用 connection_id 建 client，回写状态
get_job_stdout(local_job_id, start_line) -> (String, u64)    // (文本, next_line)
cancel_job(local_job_id) -> ()                               // cancel + 回写 status=canceled（后续 get 校正）
stream_job(local_job_id) -> impl Stream<Item = AwxStreamEvent>  // 轮询状态+增量输出，终态 done
```

- `connection_to_endpoint(row) -> AwxEndpoint`：`decrypt_api_key(auth_config_enc)` → `AwxAuth`；`verify_tls = row.verify_tls != 0`；`timeout = clamp(timeout_secs, 5..=300)`。
- `launch_job` 流程：载入连接（校验 `enabled`）→ `AwxClient` → `launch` 拿 `awx_job_id` → INSERT `ops_awx_job`（`extra_vars` 加密存 `extra_vars_enc`、`template_name` 快照、`status` 取 AWX 返回或默认 `pending`）→ 返回本地 `AwxJobView`。
- `get_job`：载 row → `client.get_job(awx_job_id)` → **回写** `status/failed/started_at/finished_at/elapsed/job_explanation` 到 `ops_awx_job`（`UPDATE ... SET updated_at = NOW()`），返回合并视图。
- `stream_job`：`async_stream` 或 `futures::stream::unfold`；`interval(2s)` 每拍 `get_job` + `job_stdout(cursor)`；终态 `successful/failed/error/canceled` 发 `Done` 并 `return`。

### 4.6 DB 存取范式（与 ssh_service 一致）

```rust
let pool = write_pool()?;                 // database::get_write_pool()
let p = database::schema_prefix();        // "tenant_x." / ""
let sql = format!("INSERT INTO {p}ops_awx_connection (...) VALUES (...) RETURNING {COLS}");
sqlx::query_as::<_, OpsAwxConnection>(sqlx::AssertSqlSafe(sql))
    .bind(next_id() as i64)               // utils::snowflake::next_id
    .bind(...)
    .fetch_one(&pool).await.map_err(|e| AwxError::Db(e.to_string()))?;
```

### 4.7 单测（假 AWX）

- `spawn_fake_awx(routes: impl Fn(&str) -> (u16, &str))`：`TcpListener::bind("127.0.0.1:0")`，线程读请求行，按 path 回固定响应（照 `crates/ops/src/connector/docker.rs::spawn_fake_docker`）。
- 覆盖：`normalize_base` 各分支、状态码→`AwxError` 映射、`ping/me/template/launch/job/stdout` 反序列化、`connection_to_endpoint` 解密、`create/update` 凭证缺省保留、`launch_job` 落库 + `get_job` 回写、`stream_job` 终态收尾。每个需建 `Client` 的用例先 `install_rustls_crypto_provider()`。

---

## 5. API 契约

### 5.1 路由一览

| 方法 | 路径 | 权限点 | 说明 |
|---|---|---|---|
| GET | `/api/awx/connections` | `awx:connection:list` | 实例列表（无密文） |
| POST | `/api/awx/connections` | `awx:connection:create` | 新建实例 |
| GET | `/api/awx/connections/{id}` | `awx:connection:list` | 实例详情 |
| PUT | `/api/awx/connections/{id}` | `awx:connection:update` | 编辑（凭证缺省 = 保留原凭证） |
| DELETE | `/api/awx/connections/{id}` | `awx:connection:delete` | 软删 |
| POST | `/api/awx/connections/test` | `awx:connection:test` | 表单未保存时测连通（`ping` + `me`） |
| POST | `/api/awx/connections/{id}/test` | `awx:connection:test` | 用已存凭证测连通 |
| GET | `/api/awx/connections/{id}/job_templates` | `awx:job:list` | 模板列表（分页 / 搜索） |
| POST | `/api/awx/connections/{id}/templates/{tplId}/launch` | `awx:job:launch` | 触发模板，返回本地 jobId |
| GET | `/api/awx/jobs/{jobId}` | `awx:job:read` | 作业状态（回写 DB） |
| GET | `/api/awx/jobs/{jobId}/stdout?since_line=` | `awx:job:read` | 文本输出 + `next_line` |
| POST | `/api/awx/jobs/{jobId}/cancel` | `awx:job:cancel` | 取消作业 |
| GET(SSE) | `/api/awx/jobs/{jobId}/stream?since_line=` | `awx:job:read` | 实时状态 + 增量输出 |

`POST .../templates/{tplId}/launch` 请求 / 响应：

```json
// 请求
{ "extra_vars": { "target_group": "web" }, "limit": "web-01", "job_type": "run", "verbosity": 1 }
// 响应 data
{ "id": "1843000000000000123", "connection_id": "1843000000000000001",
  "awx_job_id": "9001", "template_name": "Deploy Nginx", "status": "pending", "failed": false }
```

所有 ID 出参一律**字符串**（Snowflake 精度）；入参允许字符串或数字（`i64_from_string`）。

### 5.2 SSE 帧协议（`GET .../stream`）

| event | data | 语义 |
|---|---|---|
| `status` | `{"status":"running","failed":false}` | 状态变化（含首次快照） |
| `stdout` | `{"line":42,"text":"PLAY [all] ..."}` | 增量输出（`line` = 该批起始行号，对应 `start_line`） |
| `done` | `{"status":"successful","failed":false}` | 终态，服务端关闭流 |
| `error` | `{"message":"..."}` | 轮询出错（不泄漏凭证）后关闭流 |

前端断线重连时把已收到的最大 `line + 1` 作为 `since_line` 续拉；`KeepAlive` 每 15s 一次心跳。

### 5.3 错误口径

| 场景 | HTTP | 说明 |
|---|---|---|
| 实例不存在 / 已删除 | 404 | 与「不存在」同文案，避免枚举 |
| `base_url` 非法 / 缺少加密密钥 | 400 | 明确提示，不回明文 |
| AWX 不可达 / DNS 失败 | 502 | 原文进 `last_error`，响应含诊断但不含凭证 |
| AWX 超时 | 504 | `AwxError::Timeout` |
| AWX 401 / 403 | 400 | 「认证失败或无权限」，**不回传 AWX 原始报文体** |
| AWX 404（模板/作业不存在） | 404 | 直接映射 |
| AWX 响应解析失败 | 502 | `AwxError::Decode` |
| 服务身份（API Key / OAuth）调用写操作 | 403 | 见 §6.3 |
| 触发已停用实例 | 400 | `enabled=false` 拒绝 |

---

## 6. 权限 / 菜单 / OpenAPI

### 6.1 `ROUTE_PERMS`

在 `crates/api/src/authz.rs::ROUTE_PERMS` 逐条登记（模块 `awx`，小写 2–3 段，须过 `route_perms_entries_are_well_formed`）：

```text
awx:connection:list     GET    /api/awx/connections
awx:connection:create   POST   /api/awx/connections
awx:connection:update   PUT    /api/awx/connections/{id}
awx:connection:delete   DELETE /api/awx/connections/{id}
awx:connection:test     POST   /api/awx/connections/test
awx:connection:test     POST   /api/awx/connections/{id}/test
awx:job:list            GET    /api/awx/connections/{id}/job_templates
awx:job:launch          POST   /api/awx/connections/{id}/templates/{tplId}/launch
awx:job:read            GET    /api/awx/jobs/{jobId}
awx:job:read            GET    /api/awx/jobs/{jobId}/stdout
awx:job:read            GET    /api/awx/jobs/{jobId}/stream
awx:job:cancel          POST   /api/awx/jobs/{jobId}/cancel
```

### 6.2 `SERVICE_FORBIDDEN_ROUTES`

`launch` / `cancel` / 连接写操作（create/update/delete/test）加入 `SERVICE_FORBIDDEN_ROUTES`——Service principal（API Key / OAuth 客户端凭证）不得触发或改动外部自动化。

### 6.3 菜单与按钮种子（`public_initial_data.sql`）

追加到 §11（**必须在「默认角色菜单关联」之前**），沿用 `INSERT ... SELECT ... WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = N)` 幂等写法；新 id 段避开现有 1–278（取 280 起，实施时以 `grep 'sys_menu' public_initial_data.sql` 实测最大 id 为准）：

| id | 名称 | parent | path | component | perms | menu_type |
|---|---|---|---|---|---|---|
| 280 | AWX 自动化 | 7 | `/ops/awx` | `/ops/awx/page` | `awx:connection:list` | 2 菜单 |
| 281 | 新增实例 | 280 | — | — | `awx:connection:create` | 3 按钮 |
| 282 | 编辑实例 | 280 | — | — | `awx:connection:update` | 3 按钮 |
| 283 | 删除实例 | 280 | — | — | `awx:connection:delete` | 3 按钮 |
| 284 | 测试连接 | 280 | — | — | `awx:connection:test` | 3 按钮 |
| 285 | 模板列表 | 280 | — | — | `awx:job:list` | 3 按钮 |
| 286 | 触发作业 | 280 | — | — | `awx:job:launch` | 3 按钮 |
| 287 | 查看作业 | 280 | — | — | `awx:job:read` | 3 按钮 |
| 288 | 取消作业 | 280 | — | — | `awx:job:cancel` | 3 按钮 |

> 按钮行的 `command_name` / `http_method` / `http_path` 必须与 §5.1 逐字一致，否则 `authz` 启动自检把它们算成「code-only 路由」告警。

### 6.4 OpenAPI

`crates/apidoc/src/openapi.rs` 的 handler 列表追加 `api::awx_routes::*`（每个 `#[utoipa::path]` 函数都要注册，否则 `cargo test -p apidoc` 断言缺登记）。

---

## 7. 前端实现

### 7.1 服务层 `apps/web/src/services/awxService.ts`

```ts
export interface AwxConnectionView {
    id: string; connection_name: string; base_url: string;
    auth_type: 'token' | 'basic'; has_credential: boolean; credential_hint: string | null;
    verify_tls: boolean; timeout_secs: number; awx_version: string | null;
    enabled: boolean; last_connected_at: string | null; last_error: string | null;
    description: string | null; created_at: string | null; updated_at: string | null;
}
export const getAwxConnections = () => api.get<AwxConnectionView[]>('get_awx_connections');
export const launchAwxJob = (connectionId: string, templateId: string, body: AwxLaunchInput) =>
    api.post<AwxJobView>('launch_awx_job', { connection_id: connectionId, template_id: templateId, ...body });
export const buildAwxStreamUrl = (jobId: string, sinceLine = 0) =>
    `${apiBase()}/api/awx/jobs/${jobId}/stream?since_line=${sinceLine}`;
```

> 字段名与后端 serde **逐字一致（snake_case）**，不做 camelCase 转换；`httpAdapter` 直接把命令参数当 body 发，前端擅自改名会 400（`awxService.test.ts` 断言守着）。

### 7.2 `httpAdapter` 映射

`apps/web/src/utils/adapters/httpAdapter.ts` 的 `COMMAND_ROUTE_MAP` 追加对应命令（`get_awx_connections` / `create_awx_connection` / `get_awx_connection` / `update_awx_connection` / `delete_awx_connection` / `test_awx_connection` / `test_draft_awx_connection` / `get_awx_job_templates` / `launch_awx_job` / `get_awx_job` / `get_awx_job_stdout` / `cancel_awx_job` 等）；`tests/utils/adapters/httpAdapter.test.ts` 的手工命令清单**只增不改**地补上同名命令。

### 7.3 `useAwxJobStream`（SSE 订阅）

依赖浏览器 `EventSource`（只读 GET，无需自定义 Header）。逻辑：

```ts
// 1) url = buildAwxStreamUrl(jobId, sinceLine)
// 2) es.addEventListener('status', e => setStatus(JSON.parse(e.data)))
// 3) es.addEventListener('stdout', e => { const {line,text} = JSON.parse(e.data); append(text); cursor = line; })
// 4) es.addEventListener('done', e => { setStatus(...); es.close(); })
// 5) es.onerror → 关闭并标记断开；用户点「重连」= 以 cursor 作 since_line 重开
// 6) 卸载：es.close()
```

> 若后端挂 `Authorization` 拦截器只作用于 `fetch`，`EventSource` 无法带 Bearer：本方案 SSE 端点走 `protected_routes` 默认鉴权，前端改用 **`fetch` + `ReadableStream` 手写 SSE 解析**（照 `apps/web/src/hooks/useChatStream.ts` 的 SSE 解析分支），确保带上 `Authorization` 头。

### 7.4 页面与组件

| 文件 | 职责 |
|---|---|
| `components/Ops/AwxConnectionFormFields.tsx` | 仿 `ConnectionFormFields`：`connection_name` / `base_url` / `auth_type`（token \| basic）/ token 或用户名+密码 / `verify_tls` 开关（关闭时红字告警）/ `timeout_secs` / `enabled`；「测试连接」按钮回显 `awx_version` 或错误 |
| `components/Ops/AwxJobPanel.tsx` | 模板列表 + 触发表单（`extra_vars` JSON 编辑 / `limit` / `job_type` run\|check）+ 作业详情抽屉（状态徽标 + `AwxJobStream` 输出终端 + 取消按钮） |
| `app/ops/awx/page.tsx` | `'use client'` + `Layout`：左列实例卡片（CRUD / 测试 / 选中），右列模板与作业；`?connection=<id>` 直达；错误 `Alert`、操作反馈 `notifications.show`（与 `/ops/connections` 一致） |

菜单/路由注册 + 权限钩子 `hasScope('awx:...')`。

---

## 8. 任务拆分与验收

| # | 任务 | 主要文件 | DoD / 验证 |
|---|---|---|---|
| T1 | `AwxClient` + DTO + `AwxError` + 单测 | `crates/service/src/awx_service.rs`、`service/Cargo.toml`、`service/src/lib.rs` | `cargo test -p service awx`（假 AWX 覆盖 ping/me/template/launch/job/stdout/错误映射） |
| T2 | 迁移 + 模型 + 接线 | `database/src/sql/awx_module_migration.sql`、`models.rs`、`postgres.rs` | `cargo check -p database`；`init_tenant_tables`/`init_postgres_database` 幂等验证 |
| T3 | 连接 CRUD + 加密凭证 + 测试 | `awx_service.rs` | 凭证缺省保留、名称唯一、`test_connection`/`test_draft` 单测 |
| T4 | 模板 + 触发 + 作业（查/输出/取消/流） | `awx_service.rs` | `launch_job` 落库、`get_job` 回写、`stream_job` 终态收尾单测 |
| T5 | 路由 + 挂载 + SSE | `crates/api/src/awx_routes.rs`、`api/src/lib.rs` | `cargo test -p api awx`（含错误映射）；SSE handler 编译通过 |
| T6 | 权限 + 菜单 + OpenAPI + 审计 | `authz.rs`、`public_initial_data.sql`、`apidoc/src/openapi.rs`、`sys_oper_log` | `cargo test -p api authz`、`cargo test -p apidoc`；触发/取消写审计 |
| T7 | 前端 | `awxService.ts`、`httpAdapter.ts`、`useAwxJobStream.ts`、`/ops/awx` | `pnpm --filter web exec tsc --noEmit` 0 错误；`awxService.test.ts` 契约全绿 |

---

## 9. 验证矩阵

### 9.1 自动化

| 层 | 命令 | 期望 |
|---|---|---|
| 服务（客户端 / 映射 / 流程） | `cargo test -p service awx` | 全绿（假 AWX 覆盖资源成功 + 错误分支） |
| API（路由 / 错误码 / SSE handler） | `cargo test -p api awx` | 全绿 |
| 权限 | `cargo test -p api authz` | 全绿（`ROUTE_PERMS` 自洽 + `SERVICE_FORBIDDEN_ROUTES` 不破老用例） |
| 文档 | `cargo test -p apidoc` | 全绿（Swagger 路径数增加，handler 全登记） |
| 编译 | `cargo check -p service -p api -p bootstrap -p database` | 0 错误 |
| 前端 | `pnpm --filter web exec tsc --noEmit` | 0 错误 |
| 前端契约 | `pnpm --filter web test -- awxService httpAdapter` | 全绿（命令→路由、snake_case、SSE url） |

### 9.2 手工冒烟（实施的最后一关）

1. 起两个 AWX（或同一 AWX 用两个 token / 不同 `base_url` 别名，验证多实例路由）→ 后台「运维采集 → AWX 自动化」分别新增实例 → 点「测试连接」回显 `awx_version`。
2. 选实例 → 拉 `job_templates` 列表 → 触发一个简单作业（`job_type=run`）。
3. 作业详情页看 SSE 输出实时滚动；中途刷新页面 → 以 `since_line` 续拉不丢输出。
4. 触发一个长作业 → 点「取消」→ 状态转 `canceled`，输出停止滚动。
5. 反例：把 token 改错 → 测试连接报「认证失败或无权限」（400）且不泄漏 AWX 原始报文体；停用一个实例后触发 → 400「实例已停用」。
6. 重启服务端 → 迁移幂等，无重复建表报错；侧边栏菜单仍在。

---

## 10. 风险与限制

### 10.1 轮询放大与限流

- 每个打开的 SSE 流 = 一条 `interval(2s)` 轮询（2 个 AWX 请求/拍）。同一作业多人同时看会成倍放大对 AWX 的压力。
- 缓解：终态即停；同一 `jobId` 建议前端只开一个流；后续可加「流复用 / 进程内广播」与可配间隔（环境变量 `AWX_STREAM_INTERVAL_SECS`，默认 2）。

### 10.2 AWX 版本漂移

- 只依赖 `/api/v2/` 的稳定端点；字段按「能缺省就缺省」反序列化（`Option` + `#[serde(default)]`），AWX 小版本差异不炸。
- `awx_version` 落库便于排障；不保证兼容 AWX 更早的 `/api/v1/`。

### 10.3 自签证书与 TLS

- `verify_tls=false` 会 `danger_accept_invalid_certs(true)`，存在中间人风险；默认关闭该放宽，且响应回显 `verify_tls=false` 供前端标红。

### 10.4 extra_vars 可能含敏感值

- `extra_vars` 密文落库（`extra_vars_enc`）；`sys_oper_log` 与响应**不含** `extra_vars` 正文；审计只记「触发了哪个模板 / jobId」。
- 前端展示 `extra_vars` 时按「是否敏感」由用户自行判断，不做自动回填展示（仅触发时提交）。

### 10.5 SSE 与网关

- SSE 是**无状态**长连接，天然可跨网关多实例（不依赖 sticky）；但网关需**关闭对 SSE 的响应缓冲**、放行 `text/event-stream`，并调大读超时。

### 10.6 已知未覆盖

- Inventory / Host / Credential / Project / Workflow 的 CRUD 留 P2。
- 作业输出不落对象存储（现拉现看）；历史输出在 AWX 侧保留期内可重拉，逾期不可。
- 不做定时 / cron 触发。

---

## 11. 变更记录

| 日期 | 阶段 | 内容 | 验证 |
|---|---|---|---|
| 2026-12-07 | 方案 | 定稿（方案 B：多 AWX 实例 DB 存储）：数据模型（`ops_awx_connection` / `ops_awx_job`）、`AwxClient` 配置来源无关、SSE 轮询转发、权限/菜单/OpenAPI、任务 T1–T7 | 本文件评审通过；现状与依赖核查见 §1 |



