# MCP 资产化治理平台设计方案

> **关联文档**：`../apalis异步任务队列开发文档.md`（队列契约 / 依赖方向 / 多租户红线）、`../运维编排/AWX多实例接入实施方案.md`（「表 + 服务 + 路由 + 权限 + 菜单」落地顺序）、`../前端大整数精度丢失问题(Snowflake ID).md`、`../API-Swagger规范.md`
> **落地形态**：在现有 `assets-platform` 上增量扩展；不改动 `task_ticket` 既有列语义、不改动 `knowledge_*` / `ops_*` 任何表
> **状态**：方案定稿（P0 待实施） · **更新日期**：2026-12-14

---

## 0. 文档定位与本期边界

### 0.1 要解决的问题

把 MCP（Model Context Protocol）从「一个能跑的工具」变成**可管理、可观测、可回滚的平台资产**：

1. **统一注册**：远程 HTTP/SSE 与本地 stdio 两类 MCP 用同一张表管理；
2. **工具即契约**：`tools/list` 的 schema 落库，页面表单与 Agent 都读同一份；
3. **生成可控**：固定规范 + 三道校验，模型生成不合格不注册；
4. **异步解耦**：生成 / 修改进队列，页面 4 秒轮询，不阻塞；
5. **可回滚**：每次修改生成新版本、OSS 留档，切默认版本即回滚；
6. **可审计**：变量密文落库、日志脱敏、工具调用留痕。

### 0.2 本期不做什么

| 不做                                         | 原因 / 归属                                      |
| -------------------------------------------- | ------------------------------------------------ |
| MCP Host（对话客户端）实现                   | 平台只做治理面；Host 由 Claude Code / 智能体承担 |
| 多节点分布式 MCP 运行时调度                  | 单机 / 单实例 runtime；多实例留接口（P4）        |
| 任意语言代码生成                             | 本期只生成 Python（fastmcp）标准三文件           |
| 平台内做 MCP 协议网关（对外聚合 tools/list） | P4（与 AgentGateway 规划合并）                   |
| 工具级计费 / 配额                            | P4                                               |

### 0.3 验收口径（DoD）

- 后端：注册 / 测试 / 发现 / 执行 / 版本 / 回滚 / 生成队列全部落地，`authz::ROUTE_PERMS`、`sys_menu`、`COMMAND_ROUTE_MAP` 三处逐字对齐；
- 安全：变量仅密文落库，任何响应 / 日志 / `Debug` 不含明文；启动命令白名单校验；写操作需 `confirm` + 权限点；
- 数据：`mcp_*` 表随新租户建表与存量租户启动迁移自动创建；
- 验证：`cargo test -p mcp -p api -p service -p task-queue`、`cargo check -p bootstrap -p gateway`、`pnpm --filter web exec tsc --noEmit` 全绿。

---

## 1. 现状核查（实施前必须知道的硬事实）

| 能力             | 现状                                                                                 | 证据                                                        |
| ---------------- | ------------------------------------------------------------------------------------ | ----------------------------------------------------------- |
| MCP 代码         | **完全没有**（仅 3 份文档提及远期规划）                                              | 全仓 `grep -i mcp` 无业务命中                               |
| 异步队列         | 已成熟：apalis-postgres + `task_ticket` + 维护 cron                                  | `crates/task-queue/*`、`docs/apalis异步任务队列开发文档.md` |
| 队列启动/降级    | `TaskQueueRuntime::start`，`TASK_QUEUE_MODE=inline` 默认零副作用                     | `crates/bootstrap/src/lib.rs:28-82`                         |
| 任务契约演进规则 | 只增不改，新增字段 `#[serde(default)]`                                               | `task-queue/src/job.rs` 文件头 + 设计文档 §7.6              |
| 对象存储         | 预签名 / 分片 / 下载 / 删除 / 列举；**无 `put_object`**                              | `storage/src/s3.rs`（L182-500）                             |
| LLM 网关         | `LLMRouter::chat` / `chat_stream`，按 `model_type` 选厂商                            | `service/src/llm_gateway_service.rs:475/595`                |
| 凭证加密         | `utils::crypto::encrypt_api_key` / `decrypt_api_key`（AES-GCM）                      | `utils/src/crypto.rs:19/58`                                 |
| 沙箱             | 契约 + cube/openshell 实现，默认 `in_process`（不启用）                              | `crates/sandbox/*`、`service::sandbox_service`              |
| 权限兜底表       | 新增受保护路由必须登记，否则测试失败                                                 | `api/src/authz.rs:186` `ROUTE_PERMS`                        |
| 菜单种子         | `public_initial_data.sql` 幂等 INSERT；已用 ID：1、7、48/49、60–66、160–198、205–308 | 同文件 L3508+                                               |
| 前端命令映射     | `COMMAND_ROUTE_MAP` 单一事实来源                                                     | `apps/web/src/utils/adapters/httpAdapter.ts:55`             |

---

## 2. 概念与四层管理模型

MCP 不是模型、不是插件，而是 AI 应用与工具之间的开放协议：Host → Client → Server；Server 通过 `tools/list` 自描述工具清单与参数 schema，通过 `tools/call` 响应调用。**协议统一调用方式，但权限、凭证、审计、版本仍由平台治理。**

| 层                 | 平台职责                                             | 落点                                          |
| ------------------ | ---------------------------------------------------- | --------------------------------------------- |
| LAYER 01 服务注册  | 名称、连接方式、端口、启动命令、变量、源码目录       | `mcp_service` / `mcp_service_var`             |
| LAYER 02 工具发现  | `tools/list` → 工具名 / 说明 / schema 落库           | `mcp_tool`                                    |
| LAYER 03 运行      | 本机进程或远程服务；本机启动前从 OSS 物化默认版本    | `mcp_runtime_session` + `crates/mcp::runtime` |
| LAYER 04 版本      | 每次修改生成新版本、OSS 留档、默认版本可切、随时回滚 | `mcp_version`                                 |
| 生成队列（第五层） | 调模型 → 校验 → 传 OSS → 启动进程                    | `task-queue` 队列 `mcp-generate`              |

---

## 3. 总体架构

```mermaid
graph TB
    WEB["apps/web\n/mcp · /mcp/new · /mcp/queue · /mcp/{id}"] --> API["crates/api\nmcp_routes.rs\n(auth + authz)"]
    API --> SVC["crates/service\nmcp_service.rs"]
    SVC --> MCP["crates/mcp\n契约 · JSON-RPC · 规范/校验 · runtime"]
    SVC --> LLM["llm / llm_gateway_service"]
    SVC --> S3["storage (S3)"]
    SVC --> DB["database (租户 schema)"]
    TQ["crates/task-queue\nMcpGenerateTask"] --> SVC
    TQ --> TICKET["task_ticket\nmcp_generate"]
    WEB -. 4s 轮询 .-> TICKET
```

依赖方向（硬约束）：

```text
api ──► service ──► mcp ──► llm / storage / database / utils
task-queue ──► service / mcp / storage / database
禁止：mcp → api / gateway / bootstrap
```

理由：与 apalis 文档 §5.3 一致；桌面形态不得把 Tauri 拖进 `mcp` crate；`task-queue` 只消费序列化契约，不传运行时句柄。

---

## 4. 数据模型

迁移脚本：`crates/database/src/sql/mcp_module_migration.sql`，随「新租户建表 + 存量租户启动迁移」执行，全幂等。

```sql
-- ==============================
-- MCP 资产治理模块（P0）
-- 幂等脚本：新租户建表后执行，存量租户启动时重复执行。
-- 设计要点：
--   1. 全部为租户级表（{schema}.），与 knowledge_* / task_ticket 同域；
--   2. 变量只存密文（AES-GCM），表里不出现明文；
--   3. 版本文件清单入 manifest，OSS 为唯一源码事实来源。
-- ==============================

CREATE TABLE IF NOT EXISTS {schema}.mcp_service (
    id BIGINT PRIMARY KEY,
    name VARCHAR(128) NOT NULL,
    display_name VARCHAR(256),
    description TEXT,
    transport VARCHAR(32) NOT NULL DEFAULT 'streamable_http', -- streamable_http / sse / stdio
    connection_mode VARCHAR(16) NOT NULL DEFAULT 'remote',    -- remote / local
    endpoint_url TEXT,
    headers_enc TEXT,                                          -- 密文 JSON（认证头）
    host VARCHAR(128) DEFAULT '127.0.0.1',
    port INTEGER,
    start_command TEXT,
    package_name VARCHAR(128),
    default_version_id BIGINT,
    status VARCHAR(16) NOT NULL DEFAULT 'draft',               -- draft/starting/online/offline/error
    pid BIGINT,
    last_error TEXT,
    created_by BIGINT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_by BIGINT,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    deleted SMALLINT NOT NULL DEFAULT 0
);
COMMENT ON TABLE {schema}.mcp_service IS 'MCP 服务注册（LAYER 01 注册 + LAYER 03 运行状态）';
COMMENT ON COLUMN {schema}.mcp_service.transport IS '传输：streamable_http / sse / stdio';
COMMENT ON COLUMN {schema}.mcp_service.connection_mode IS '连接模式：remote 远程端点 / local 本机进程';
COMMENT ON COLUMN {schema}.mcp_service.headers_enc IS '认证头密文（AES-GCM），永不回显明文';
COMMENT ON COLUMN {schema}.mcp_service.default_version_id IS '默认版本（回滚 = 改这一列 + 重启）';
COMMENT ON COLUMN {schema}.mcp_service.status IS '状态：draft / starting / online / offline / error';

CREATE UNIQUE INDEX IF NOT EXISTS uk_mcp_service_name
    ON {schema}.mcp_service(name) WHERE deleted = 0;
CREATE INDEX IF NOT EXISTS idx_mcp_service_status
    ON {schema}.mcp_service(status) WHERE deleted = 0;

CREATE TABLE IF NOT EXISTS {schema}.mcp_service_var (
    id BIGINT PRIMARY KEY,
    service_id BIGINT NOT NULL,
    var_key VARCHAR(128) NOT NULL,
    value_enc TEXT NOT NULL,
    is_secret SMALLINT NOT NULL DEFAULT 1,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
COMMENT ON TABLE {schema}.mcp_service_var IS '服务变量：改动属于 RESTART REQUIRED；空值必须在启动时过滤（防覆盖代码默认值）';
CREATE UNIQUE INDEX IF NOT EXISTS uk_mcp_service_var_key
    ON {schema}.mcp_service_var(service_id, var_key);

CREATE TABLE IF NOT EXISTS {schema}.mcp_tool (
    id BIGINT PRIMARY KEY,
    service_id BIGINT NOT NULL,
    tool_name VARCHAR(128) NOT NULL,
    description TEXT,
    input_schema JSONB NOT NULL DEFAULT '{}'::jsonb,
    output_schema JSONB,
    read_only SMALLINT NOT NULL DEFAULT 1,
    requires_confirm SMALLINT NOT NULL DEFAULT 0,
    schema_hash VARCHAR(64),
    enabled SMALLINT NOT NULL DEFAULT 1,
    discovered_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    deleted SMALLINT NOT NULL DEFAULT 0
);
COMMENT ON TABLE {schema}.mcp_tool IS '工具清单：tools/list 回写；表单与 Agent 都读它';
COMMENT ON COLUMN {schema}.mcp_tool.input_schema IS '输入参数 JSON Schema（表单动态渲染依据）';
COMMENT ON COLUMN {schema}.mcp_tool.schema_hash IS 'schema 规范化签名，发现时比对判断是否变更';
CREATE UNIQUE INDEX IF NOT EXISTS uk_mcp_tool_name
    ON {schema}.mcp_tool(service_id, tool_name) WHERE deleted = 0;

CREATE TABLE IF NOT EXISTS {schema}.mcp_version (
    id BIGINT PRIMARY KEY,
    service_id BIGINT NOT NULL,
    version_no INTEGER NOT NULL,
    source VARCHAR(16) NOT NULL DEFAULT 'generated',  -- manual / generated / edit
    oss_bucket VARCHAR(128),
    oss_prefix TEXT,
    manifest JSONB NOT NULL DEFAULT '[]'::jsonb,
    file_count INTEGER NOT NULL DEFAULT 0,
    size_bytes BIGINT NOT NULL DEFAULT 0,
    status VARCHAR(16) NOT NULL DEFAULT 'archived',
    change_note TEXT,
    created_by BIGINT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    deleted SMALLINT NOT NULL DEFAULT 0
);
COMMENT ON TABLE {schema}.mcp_version IS '版本：每次修改生成一条；OSS 目录 mcp/{服务名}/{版本号}/';
COMMENT ON COLUMN {schema}.mcp_version.manifest IS '文件清单 [{path, sha256, size}]';
CREATE UNIQUE INDEX IF NOT EXISTS uk_mcp_version_no
    ON {schema}.mcp_version(service_id, version_no) WHERE deleted = 0;

CREATE TABLE IF NOT EXISTS {schema}.mcp_runtime_session (
    id BIGINT PRIMARY KEY,
    service_id BIGINT NOT NULL,
    version_id BIGINT,
    pid BIGINT,
    port INTEGER,
    status VARCHAR(16) NOT NULL DEFAULT 'starting',  -- starting/online/stopped/failed
    exit_code INTEGER,
    log_excerpt TEXT,
    started_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    stopped_at TIMESTAMPTZ
);
COMMENT ON TABLE {schema}.mcp_runtime_session IS '启动留痕：PID / 端口 / 脱敏日志（密码类参数打码）';
CREATE INDEX IF NOT EXISTS idx_mcp_runtime_service
    ON {schema}.mcp_runtime_session(service_id, started_at DESC);

CREATE TABLE IF NOT EXISTS {schema}.mcp_tool_call (
    id BIGINT PRIMARY KEY,
    service_id BIGINT NOT NULL,
    tool_name VARCHAR(128) NOT NULL,
    args_redacted JSONB,
    status VARCHAR(16) NOT NULL,                     -- success / failed / timeout
    duration_ms BIGINT,
    error TEXT,
    result_excerpt TEXT,
    user_id BIGINT,
    trace_id VARCHAR(64),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
COMMENT ON TABLE {schema}.mcp_tool_call IS '工具执行审计：密钥类参数脱敏，结果截断保存';
CREATE INDEX IF NOT EXISTS idx_mcp_tool_call_service
    ON {schema}.mcp_tool_call(service_id, created_at DESC);

-- 生成队列复用任务票据：MCP 任务用 ref_id 指向 service_id
ALTER TABLE IF EXISTS {schema}.task_ticket ADD COLUMN IF NOT EXISTS ref_id BIGINT;
COMMENT ON COLUMN {schema}.task_ticket.ref_id IS 'MCP 生成任务关联的 mcp_service.id（知识解析任务仍用 asset_id）';
CREATE INDEX IF NOT EXISTS idx_task_ticket_ref
    ON {schema}.task_ticket(task_type, ref_id);
```

接线：

| 位置                                                   | 改动                                                              |
| ------------------------------------------------------ | ----------------------------------------------------------------- |
| `database/src/postgres.rs::init_tenant_tables`（L902） | 末尾追加 `migrate_tenant_mcp_tables(pool, schema).await?`         |
| `database/src/postgres.rs` 启动流程 §11.5              | 追加 `migrate_all_tenant_mcp_tables(&pool)`（照 L1404-1411 范式） |

---

## 5. `crates/mcp` 设计

### 5.1 模块职责

| 模块                       | 职责                                                                                      | 阶段 |
| -------------------------- | ----------------------------------------------------------------------------------------- | ---- |
| `error.rs`                 | `McpError::{Invalid, Transient, Fatal}` → 可重试语义                                      | P0   |
| `model.rs`                 | `McpTransport`、`McpConnectionMode`、`ToolDefinition`、`VersionManifest`                  | P0   |
| `jsonrpc.rs`               | JSON-RPC 2.0 信封；`initialize` / `tools/list` / `tools/call`                             | P0   |
| `spec.rs`                  | 固定规范 6 条、依赖白名单、生成提示词                                                     | P0   |
| `validate.rs`              | 结构校验 + 依赖校验（P0 纯函数 + 单测）                                                   | P0   |
| `client.rs`                | HTTP 传输（`streamable_http`）：initialize 握手、`Mcp-Session-Id`、纯 JSON / SSE 正文兼容 | P1   |
| `transport/{sse,stdio}.rs` | SSE 事件流与 stdio 子进程（依赖 P2 的 runtime 与命令白名单）                              | P2   |
| `runtime.rs`               | 命令/环境白名单、端口分配、缓存物化、进程启停、日志脱敏                                   | P2   |

### 5.2 依赖与边界

- `Cargo.toml` 中所有依赖必须来自根 `Cargo.toml` 的 `[workspace.dependencies]`，禁止在成员 crate 写 `version`；
- **不依赖** `api` / `gateway` / `bootstrap` / `tauri`；
- 不读数据库：租户 schema 由调用方传入（`with_schema` 在 service / worker 侧完成）；
- 契约层不解析时间：时间字段以 RFC3339 字符串透传。

### 5.3 关键契约

```rust
pub enum McpTransport {
    StreamableHttp,
    Sse,
    Stdio,
}

pub enum McpConnectionMode {
    Remote,
    Local,
}

pub struct ToolDefinition {
    pub name: String,
    pub description: Option<String>,
    pub input_schema: serde_json::Value,
    pub read_only: bool,
    pub requires_confirm: bool,
}

pub enum McpError {
    Invalid(String),
    Transient(String),
    Fatal(String),
}
```

`ToolDefinition::schema_signature()`：对 `input_schema` 做规范化序列化（`serde_json::Map` 默认有序），作为 `mcp_tool.schema_hash` 的来源；发现工具时比对签名决定是否更新表单 schema。

---

## 6. 服务层与 HTTP 契约

路由文件：`crates/api/src/mcp_routes.rs`，挂入 `protected_routes`（自动继承 `auth_middleware` + `authz_middleware`）。

| 方法   | 路径                                                          | `command_name`         | 权限点                       |
| ------ | ------------------------------------------------------------- | ---------------------- | ---------------------------- |
| GET    | `/api/mcp/services`                                           | `list_mcp_services`    | `mcp:service:list`           |
| POST   | `/api/mcp/services`                                           | `create_mcp_service`   | `mcp:service:create`         |
| GET    | `/api/mcp/services/{serviceId}`                               | `get_mcp_service`      | `mcp:service:list`           |
| PUT    | `/api/mcp/services/{serviceId}`                               | `update_mcp_service`   | `mcp:service:update`         |
| DELETE | `/api/mcp/services/{serviceId}`                               | `delete_mcp_service`   | `mcp:service:delete`         |
| POST   | `/api/mcp/services/{serviceId}/test`                          | `test_mcp_service`     | `mcp:service:test`           |
| POST   | `/api/mcp/services/{serviceId}/discover`                      | `discover_mcp_tools`   | `mcp:tool:discover`          |
| POST   | `/api/mcp/services/{serviceId}/start`                         | `start_mcp_service`    | `mcp:service:start`          |
| POST   | `/api/mcp/services/{serviceId}/stop`                          | `stop_mcp_service`     | `mcp:service:start`          |
| GET    | `/api/mcp/services/{serviceId}/logs`                          | `get_mcp_service_logs` | `mcp:service:list`           |
| GET    | `/api/mcp/services/{serviceId}/vars`                          | `list_mcp_vars`        | `mcp:service:list`（值掩码） |
| PUT    | `/api/mcp/services/{serviceId}/vars`                          | `save_mcp_vars`        | `mcp:service:update`         |
| GET    | `/api/mcp/services/{serviceId}/tools`                         | `list_mcp_tools`       | `mcp:tool:list`              |
| POST   | `/api/mcp/services/{serviceId}/tools/{toolName}/execute`      | `execute_mcp_tool`     | `mcp:tool:execute`           |
| GET    | `/api/mcp/services/{serviceId}/versions`                      | `list_mcp_versions`    | `mcp:version:list`           |
| POST   | `/api/mcp/services/{serviceId}/versions`                      | `create_mcp_version`   | `mcp:version:create`         |
| POST   | `/api/mcp/services/{serviceId}/versions/{versionId}/rollback` | `rollback_mcp_version` | `mcp:version:rollback`       |
| DELETE | `/api/mcp/versions/{versionId}`                               | `delete_mcp_version`   | `mcp:version:delete`         |
| POST   | `/api/mcp/generate`                                           | `generate_mcp_service` | `mcp:generate:create`        |
| GET    | `/api/mcp/tasks`                                              | `list_mcp_tasks`       | `mcp:task:list`              |
| POST   | `/api/mcp/tasks/{taskId}/retry`                               | `retry_mcp_task`       | `mcp:task:retry`             |
| DELETE | `/api/mcp/tasks/{taskId}`                                     | `delete_mcp_task`      | `mcp:task:delete`            |

约定（与 `task_routes.rs` 一致）：

> **P3 实现范围**：P1 的 11 条 + P2 的 7 条 + 生成器 / 队列 4 条（共 22 条）已落地；
> 队列页 `/mcp/queue` 与菜单 71 已打开。启动阶段仅在 `MCP_RUNTIME_MODE=local` 时执行。

1. 租户 schema **只从鉴权上下文取**（`database::current_schema_name()`），绝不采信请求体；
2. 占位符名 = 前端命令参数名，`httpAdapter.extractParams` 才能剥离；
3. 入队成功返回 **202** + `taskId`；`TaskError::Transient → 503`；
4. 雪花 ID 一律字符串化（`serviceId` / `versionId` / `taskId`），见 `docs/前端大整数精度丢失问题(Snowflake ID).md`；
5. 执行类与启停类路由登记进 `SERVICE_FORBIDDEN_ROUTES`（禁止 API Key / 服务身份调用）。

服务层方法（`crates/service/src/mcp_service.rs`）：

| 方法                                                    | 说明                                                                           |
| ------------------------------------------------------- | ------------------------------------------------------------------------------ |
| `list_services` / `get_service`                         | 列表与详情（变量只回 `******`，`hasValue` 布尔）                               |
| `create_service` / `update_service` / `delete_service`  | 手写接入；`update` 若改了连接参数则置 `status=offline` + 提示 RESTART REQUIRED |
| `save_vars`                                             | 全量替换变量集；空值删除（防覆盖默认值）                                       |
| `test_connection`                                       | 远程：HTTP/SSE 探活；本地：物化 + 拉起 + `tools/list`，成功即刷新状态与工具数  |
| `discover_tools`                                        | `tools/list` → upsert `mcp_tool`；远端消失的工具 `deleted=1`（同步解绑）       |
| `execute_tool`                                          | 校验权限/只读/确认 → `tools/call` → 审计 `mcp_tool_call`（入参脱敏、结果截断） |
| `list_versions` / `rollback_version` / `delete_version` | 回滚 = 改 `default_version_id` + 重启；删除默认版本拒绝                        |
| `generate`                                              | 入队（写票据 + `push_mcp_generate`）                                           |

---

## 7. 生成队列

### 7.1 状态机

```text
排队中(pending) → 生成中(running) → 已完成(completed) / 失败(failed)
阶段：llm(25) → validate(50) → archive(75) → start(90) → done(100)
```

| 规则         | 实现                                                                    |
| ------------ | ----------------------------------------------------------------------- |
| 4 秒轮询     | 前端 `setInterval`，全部终态即停（复用 `isTaskTerminal` 语义）          |
| 失败重试     | 保持原参数重新入队（`retry_mcp_task`）                                  |
| 终态可删     | `completed` / `failed` 可删                                             |
| 生成中禁删   | 后端 409（避免中断模型调用 / 写文件）                                   |
| 修改现有服务 | 同一队列，payload 带 `base_version_id`，详情展示「基础版本 → 目标服务」 |
| 失败隔离     | 单任务失败不影响其他任务继续排队                                        |

### 7.2 契约（`task-queue/src/job.rs` 新增，只增不改）

```rust
pub const QUEUE_MCP_GENERATE: &str = "mcp-generate";

pub struct McpGenerateTask {
    /// 租户 schema：必须由服务端从鉴权上下文写入，绝不采信请求体
    pub tenant: String,
    pub service_name: String,
    pub display_name: String,
    /// 修改现有服务时的基础版本（新建为 None）
    #[serde(default)]
    pub base_version_id: Option<i64>,
    pub port: u16,
    pub requirement: String,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub task_id: Option<String>,
    /// 关联 mcp_service.id（新建时在 worker 内生成）
    #[serde(default)]
    pub ref_id: Option<i64>,
    #[serde(default = "default_version")]
    pub version: u8,
}
```

- 队列名 `mcp-generate`，`task_ticket(task_type='mcp_generate', ref_id=service_id)`；
- `max_attempts`：生成类任务只重试 1 次（成本高、噪声大）；参数错误直接 `Invalid` 不重试；
- worker 内必须先 `database::with_schema(task.tenant, async { ... })`（apalis 文档 §10.1 红线）。

### 7.3 worker 四阶段

| 阶段       | 动作                                                                    | 进度 |
| ---------- | ----------------------------------------------------------------------- | ---- |
| `llm`      | `LLMRouter::chat`，system = 固定规范，user = 用户补充                   | 25   |
| `validate` | 结构校验 → 依赖校验；失败带错误修复一次                                 | 50   |
| `archive`  | 写 OSS `{prefix}/{service}/{version}/`（需先补 `S3Client::put_object`） | 75   |
| `start`    | 物化缓存 → 注入变量（过滤空值）→ 拉进程 → `tools/list` → 回写工具表     | 90   |
| `done`     | 写 `mcp_version` + 设 `default_version_id` + `status=online`            | 100  |

---

## 8. 版本与 OSS

- Key 布局：`{MCP_OSS_PREFIX}/{service_name}/{version_no}/{path}`，默认前缀 `mcp`；
- `manifest` 记录 `path + sha256 + size`，物化后逐一校验；
- 回滚 = 改 `mcp_service.default_version_id` + 重启（**不改启动命令**）；
- 缓存目录：Windows `%LOCALAPPDATA%\aliops\mcp\{service}\{version}`；Linux/macOS `~/.cache/aliops/mcp/{service}/{version}`；
- 七步启动链路（严格照文档）：

```text
1. 读取该 MCP 的默认版本（V1、V2…）
2. 从 OSS 下载 {prefix}/{服务名}/{版本}/ 下的文件
3. 写入本机缓存目录（按版本区分）
4. 把启动命令的 --from 改指向缓存目录
5. 注入变量（过滤空字符串），追加 --transport 与 --port
6. 拉起进程，记录 PID、端口和启动日志（密码类参数打码）
7. 调用 tools/list 发现工具，写回 mcp_tool
```

- 两种传输：`stdio` 每次调用临时拉起、变量随进程注入；`streamable_http` / `sse` 常驻，**改变量必须重启**；
- 维护 cron 追加「非默认版本缓存清理」（P2），避免磁盘长期膨胀。

---

## 9. 生成器与三道校验

### 9.1 固定规范（后端不可改，硬编码在 `crates/mcp/src/spec.rs`）

1. 参数必须用 `Annotated` + `Field` 写中文说明；
2. 连接参数排在业务参数前面：`host`、`url`、`username`、`password`、`token`；
3. 地址 / 账号 / 密码通过环境变量读取，工具说明不写兜底话术；
4. 数值 / 布尔参数必须给默认值，避免空值崩溃；
5. 依赖优先标准库与 `fastmcp`，第三方库走白名单并写进 `pyproject.toml`；
6. 返回统一 JSON，工具默认只读。

### 9.2 标准工程结构（仅三文件）

```text
{service_name}/
├── pyproject.toml   # [project] 包名/版本/依赖；[project.scripts] 启动命令
├── {module}.py      # FastMCP 实例 + @mcp.tool 工具函数 + main()
└── README.md        # 使用说明
```

`main()` 用 `argparse` 解析 `--transport`（stdio / streamable-http）与 `--port`；平台注册时自动追加这两个参数。

### 9.3 三道校验

| 校验     | 内容                                                                                                                                        | 失败处理                       |
| -------- | ------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------ |
| 结构校验 | 三文件齐全；`[project]`、`[project.scripts]`、`def main(`、`@mcp.tool`；每个参数行含 `Annotated` + `Field`；连接参数置顶；数值/布尔有默认值 | 带具体错误修复一次             |
| 依赖校验 | import 的顶层包必须在白名单内，且在 `pyproject.toml` 的 `dependencies` 声明                                                                 | 白名单外直接拦截，列出允许清单 |
| 启动校验 | 临时目录拉起进程 + `tools/list`（`MCP_DISCOVER_TIMEOUT_SECS`）                                                                              | 失败即 `failed`，回显日志摘要  |

规则：**校验不通过 → 带错误让模型修复一次 → 仍不通过则失败并给出具体原因**，绝不把半成品静默注册。

### 9.4 五个典型坑 → 平台规则

| 编号 | 问题                   | 现象                              | 平台处理                                                |
| ---- | ---------------------- | --------------------------------- | ------------------------------------------------------- |
| 01   | 空变量覆盖默认值       | `int('')` 崩溃                    | 启动时过滤空变量；生成器解析默认值回填                  |
| 02   | `pyproject` 依赖没声明 | 回退 `sshpass` 报 WinError 2      | 白名单自动补依赖，白名单外拦截                          |
| 03   | 参数声明了却没使用     | 只接受 `tower_url` 却没传给客户端 | 结构校验 + 单测模板要求参数落地到客户端调用             |
| 04   | schema 定义不清楚      | Agent 只能猜参数含义              | `Annotated + Field` 中文说明 + 连接参数置顶             |
| 05   | 版本缓存未刷新         | 「改了没生效」                    | 每版本独立目录，启动前从 OSS 重新物化，切默认版本后重启 |

---

## 10. 安全设计

| 面                | 措施                                                                                                                                            |
| ----------------- | ----------------------------------------------------------------------------------------------------------------------------------------------- |
| 变量 / 认证头     | AES-GCM 密文落库（`utils::crypto::encrypt_api_key`）；API 返回 `******` + `hasValue`；日志与 `Debug` 一律掩码                                   |
| 启动命令          | 命令白名单（`uvx`/`python`/`python3`/`node`/`npx`，可用 `MCP_COMMAND_ALLOWLIST` 配置）；禁止 shell 拼接；工作目录必须在缓存根内（路径穿越拒绝） |
| 环境变量          | 白名单注入（`PATH`/`HOME`/`SYSTEMROOT`/`TEMP`/`LOCALAPPDATA` 等）+ 服务变量；**空值过滤**后再注入                                               |
| 网络              | 端点仅 http/https；拒绝云元数据地址（169.254.169.254 等）；本机回环仅 `local` 模式允许                                                          |
| 工具执行          | 权限点 + 非只读二次确认（`confirm`）+ 超时（`MCP_TOOL_CALL_TIMEOUT_SECS`）+ 输出上限 + 全量审计                                                 |
| 多租户            | 所有 SQL 走 `database::schema_prefix()` / `with_schema`；worker 内必须包裹任务体                                                                |
| 桌面 / 服务端差异 | 服务端默认 `MCP_RUNTIME_MODE=disabled`；需要本机运行时显式开启或改走沙箱                                                                        |

---

## 11. 前端设计

| 文件                                         | 内容                                                                                                                 |
| -------------------------------------------- | -------------------------------------------------------------------------------------------------------------------- |
| `apps/web/src/services/mcpService.ts`        | P1 已实现 11 条命令封装 + 状态中文标签 / 颜色                                                                        |
| `apps/web/src/utils/adapters/httpAdapter.ts` | 已追加 11 条 `COMMAND_ROUTE_MAP`                                                                                     |
| `apps/web/src/app/mcp/page.tsx`              | 服务列表：状态徽标、工具数、测试 / 发现 / 编辑 / 删除（P1 已实现）                                                   |
| `apps/web/src/app/mcp/detail/page.tsx`       | 详情：概览、工具清单 + Schema 动态执行、变量掩码编辑、启动/停止、启动日志、版本归档/回滚（静态路由 + `?serviceId=`） |
| `apps/web/src/app/mcp/new/page.tsx`          | 双路径：手动注册 / 生成器（P3；P1 的手动注册在列表页弹窗内完成）                                                     |
| `apps/web/src/app/mcp/queue/page.tsx`        | 四状态 + 4s 轮询 + 重试 / 删除（P3）                                                                                 |
| `apps/web/src/components/MCP/SchemaForm.tsx` | 按 `input_schema` 渲染（string/number/boolean/enum/required/default/description）                                    |
| `apps/web/src/types/mcp.ts`                  | DTO 类型（P1 直接内联在 `mcpService.ts`，拆文件留到 P4）                                                             |

交互要点：

1. 服务变量编辑保存后立即提示「RESTART REQUIRED」，并给出「重启」按钮；
2. 测试成功后立刻刷新在线状态与工具数（不发额外请求也能感知）；
3. 执行结果区分 `content`（文本/JSON）与 `isError`，JSON 自动格式化；
4. 队列页只在存在 `pending` / `running` 任务时轮询，全部终态自动停止。

---

## 12. 权限点与菜单种子

菜单 ID 取空闲段：目录 8、页面 70/71、按钮 310–324（已用 ID 见 §1）。**P0 写入时 `visible=false`，P1 页面落地后翻 `true`。**

| ID  | 类型 | 名称     | path / command                  | perms                  |
| --- | ---- | -------- | ------------------------------- | ---------------------- |
| 8   | 目录 | MCP 治理 | –                               | –                      |
| 70  | 菜单 | MCP 服务 | `/mcp` / `list_mcp_services`    | `mcp:service:list`     |
| 71  | 菜单 | MCP 队列 | `/mcp/queue` / `list_mcp_tasks` | `mcp:task:list`        |
| 310 | 按钮 | 新增服务 | `create_mcp_service`            | `mcp:service:create`   |
| 311 | 按钮 | 编辑服务 | `update_mcp_service`            | `mcp:service:update`   |
| 312 | 按钮 | 删除服务 | `delete_mcp_service`            | `mcp:service:delete`   |
| 313 | 按钮 | 测试连接 | `test_mcp_service`              | `mcp:service:test`     |
| 314 | 按钮 | 发现工具 | `discover_mcp_tools`            | `mcp:tool:discover`    |
| 315 | 按钮 | 启动服务 | `start_mcp_service`             | `mcp:service:start`    |
| 316 | 按钮 | 停止服务 | `stop_mcp_service`              | `mcp:service:start`    |
| 317 | 按钮 | 查看日志 | `get_mcp_service_logs`          | `mcp:service:list`     |
| 318 | 按钮 | 保存变量 | `save_mcp_vars`                 | `mcp:service:update`   |
| 319 | 按钮 | 执行工具 | `execute_mcp_tool`              | `mcp:tool:execute`     |
| 320 | 按钮 | 生成服务 | `generate_mcp_service`          | `mcp:generate:create`  |
| 321 | 按钮 | 回滚版本 | `rollback_mcp_version`          | `mcp:version:rollback` |
| 322 | 按钮 | 删除版本 | `delete_mcp_version`            | `mcp:version:delete`   |
| 323 | 按钮 | 重试任务 | `retry_mcp_task`                | `mcp:task:retry`       |
| 324 | 按钮 | 删除任务 | `delete_mcp_task`               | `mcp:task:delete`      |

三处对齐检查（逐字）：

```text
sys_menu.command_name / http_path  ↔  COMMAND_ROUTE_MAP  ↔  authz::ROUTE_PERMS
```

任何一处不一致都会导致：按钮 403（authz 兜底缺失）、菜单点击 404（路径错误）或前端命令未映射（`httpAdapter` 抛错）。

---

## 13. 阶段计划

| 阶段 | 内容                                                                             | 交付物                                                                             | 状态                                                 |
| ---- | -------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------- | ---------------------------------------------------- |
| P0   | 设计文档 + DDL + 菜单/权限种子 + `crates/mcp` 骨架（jsonrpc/spec/validate）      | 本文档、`mcp_module_migration.sql`、`public_initial_data.sql` 增量、`crates/mcp/*` | ✅ 已完成                                            |
| P1   | 手动注册 / 测试 / 发现 / 执行 / 审计 + 前端列表与详情 + `ROUTE_PERMS` + 菜单翻真 | `mcp_routes.rs`、`mcp_service.rs`、`client.rs`、`mcpService.ts`、`/mcp` 页面       | ✅ 已完成（远程 streamable_http；SSE / stdio 随 P2） |
| P2   | 版本归档（`S3Client::put_object`）/ 启停 supervisor / 回滚 / 启动日志 / 缓存清理 | `runtime.rs`、`create_version/rollback`、detail 页版本与日志区                     | ✅ 已完成（本机 streamable_http）                    |
| P3   | 生成器 + `mcp-generate` 队列 + 三道校验 + 队列页                                 | `McpGenerateTask`、worker 分支、`/mcp/queue`                                       | ✅ 已完成（启动校验需 `MCP_RUNTIME_MODE=local`）     |
| P4   | 联调、文档回填、多实例扩展点、Agent 绑定                                         | `docs/学习进度.md` 更新、E2E 记录                                                  | 待排                                                 |

---

## 14. 验收与测试

### 14.1 命令

```bash
cargo test  -p mcp -p api -p service -p task-queue
cargo check -p api -p bootstrap -p gateway -p task-queue
pnpm --filter web exec tsc --noEmit
pnpm lint
```

### 14.2 场景验收

| 场景                               | 期望                                              |
| ---------------------------------- | ------------------------------------------------- |
| 远程 MCP 注册 → 测试 → 发现 → 执行 | 状态 `online`，工具数正确，执行结果与审计记录一致 |
| 本地 MCP 生成（宿主有 `uv`）       | 队列四阶段依次推进，4s 轮询可见，最终 `completed` |
| 版本回滚                           | 切默认版本 + 重启后工具 schema 回到旧版本         |
| 空变量                             | 不覆盖代码默认值，不出现 `int('')` 崩溃           |
| 依赖未声明                         | 依赖校验拦截并给出白名单提示                      |
| 生成中删除任务                     | 后端 409，前端按钮禁用                            |
| 写工具未确认                       | 后端拒绝并提示需要 confirm                        |

### 14.3 单测（`cargo test -p mcp`）

- JSON-RPC 信封序列化形状、错误码解析；
- `tools/list` 结果 → `Vec<ToolDefinition>`；
- 固定规范提示词包含 6 条规则与服务名；
- 结构校验正反例（缺 `main()`、缺 `Annotated + Field`、连接参数未置顶）；
- 依赖校验（白名单内 / 白名单外 / 已 import 未声明）。

---

## 15. 风险与取舍

| 风险                        | 影响                                 | 对策                                                     |
| --------------------------- | ------------------------------------ | -------------------------------------------------------- |
| 宿主无 `uv` / Python        | 本地生成与启动不可用                 | `MCP_RUNTIME_MODE=disabled` 默认；仅远程模式零依赖       |
| 双形态（Tauri / 无头）      | 桌面允许本机进程，服务端不应任意执行 | 服务端默认禁用 `local`，或强制走沙箱（cube / openshell） |
| SSE 与 streamable-http 差异 | 老 MCP 只支持 SSE                    | `crates/mcp` 内消化 `initialize` / session 头差异        |
| `task_ticket` 增量列        | 影响知识解析链路                     | 仅 `ADD COLUMN IF NOT EXISTS`，旧任务反序列化不受影响    |
| 多版本缓存占磁盘            | 长期膨胀                             | 维护 cron 清理非默认版本目录（P2）                       |
| 生成质量不稳定              | 一次通过率低                         | 固定规范 + 三道校验 + repair-once + 失败原因回显         |
| 端口冲突                    | 本地服务起不来                       | 端口区间分配 + 启动前探活 + 失败回滚到 `offline`         |

---

## 附录 A. 配置项

| 变量                         | 默认                          | 说明                                                         |
| ---------------------------- | ----------------------------- | ------------------------------------------------------------ |
| `MCP_RUNTIME_MODE`           | `disabled`                    | `disabled` / `local`（允许本机进程）                         |
| `MCP_CACHE_DIR`              | 平台缓存目录                  | 版本物化根目录（Windows `%LOCALAPPDATA%` / *nix `~/.cache`） |
| `MCP_COMMAND_ALLOWLIST`      | `uvx,python,python3,node,npx` | 启动命令白名单（逗号分隔）                                   |
| `MCP_PORT_RANGE`             | `8100-8199`                   | 本机服务端口分配区间                                         |
| `MCP_OSS_PREFIX`             | `mcp`                         | OSS 版本目录前缀                                             |
| `MCP_DISCOVER_TIMEOUT_SECS`  | `20`                          | `tools/list` 超时                                            |
| `MCP_TOOL_CALL_TIMEOUT_SECS` | `60`                          | 工具执行超时                                                 |
| `MCP_TASK_QUEUE`             | `mcp-generate`                | apalis 队列名                                                |

---

## 附录 B. 术语

| 术语                   | 含义                                                     |
| ---------------------- | -------------------------------------------------------- |
| MCP                    | Model Context Protocol，AI 应用与工具之间的开放协议      |
| Host / Client / Server | 发起调用的应用 / 负责握手转发的客户端 / 暴露工具的服务端 |
| `tools/list`           | Server 自描述工具清单与参数 schema                       |
| `tools/call`           | 实际调用工具                                             |
| 默认版本               | `mcp_service.default_version_id`，回滚只改它             |
| 物化                   | 从 OSS 下载版本文件到本机缓存目录并按版本隔离            |
| RESTART REQUIRED       | 服务变量改动后必须重启才生效                             |

---

_文档结束_
P3 已完成并通过验证。

交付内容
队列契约（crates/task-queue）
文件	改动
src/job.rs	新增 QUEUE_MCP_GENERATE + McpGenerateTask（tenant / service_name / display_name / port / requirement / base_version_id / model / task_id / ref_id / version）+ queue() / idempotency_key() / validate() + 契约单测
src/ticket.rs	TaskTicket/NewTicket 增加 ref_id、payload；新增 list_by_type、set_ref、delete_finished；open/get/list SQL 同步
src/producer.rs	push_mcp_generate()（写票据 + 原始请求 payload + max_attempts=1/优先级 1）；既有 parse/vectorize 票据补 ref_id/payload=None
src/worker.rs	新增 mcp-generate worker（单并发）+ 四阶段执行体：llm → validate（失败修复一次）→ archive → start（仅 MCP_RUNTIME_MODE=local），阶段进度回写票据
src/lib.rs	导出 McpGenerateTask / push_mcp_generate / QUEUE_MCP_GENERATE
crates/task-queue/Cargo.toml	新增 mcp 依赖
MCP 协议层（crates/mcp）
validate::parse_generated_files()：解析 === FILE: <path> === 段落、剥离 Markdown 代码围栏；2 条单测
服务层（crates/service/src/mcp_service.rs）
ensure_generated_service()：按名字复用 / 创建 local 服务（ON CONFLICT 兜底）
generate_source() / repair_source()：LLMRouter::new + refresh_providers + chat，固定规范提示词 + 修复提示词（上次输出截断 20k）
create_version_with_source()：manual / generated / edit 三来源（create_version 保留为 manual 包装）
API / 权限 / 菜单
mcp_routes.rs：POST /api/mcp/generate（202）、GET /api/mcp/tasks、POST /api/mcp/tasks/{taskId}/retry（按原 payload 重入队）、DELETE /api/mcp/tasks/{taskId}（生成中拒绝）
lib.rs 4 条路由；authz 新增 4 权限点 + 3 条 forbidden 路由
public_initial_data.sql：打开菜单 71 MCP 队列（幂等 UPDATE）
前端
mcpService.ts：生成/队列 6 个方法 + McpTaskView + isMcpTaskTerminal + 阶段标签
httpAdapter.ts：4 条命令（+33 行）
app/mcp/page.tsx：新增「生成 MCP」弹窗（服务名/展示名/端口/业务需求/模型），提交后跳队列页
app/mcp/queue/page.tsx（新）：四状态、4s 轮询（全部终态自动停止）、阶段/进度/错误、按原参数重试、终态删除、跳转服务详情
文档
§6 P3 范围（22 条路由）、§13 P3 标记 ✅、README 队列页状态
验证结果
命令	结果
cargo check -p api	✅ Finished（1m09s）
cargo test -p mcp -p task-queue	✅ mcp 42 passed（含生成输出解析 2 条）+ task-queue 30 passed（含 McpGenerateTask 契约）
cargo test -p api authz	✅ 16 passed, 0 failed（新增 4 权限点 + 3 forbidden 路由自洽）
pnpm exec tsc --noEmit	✅ EXIT=0
prettier --write（mcp 页面/service/文档）	✅ unchanged（全部符合格式）
本次累计改动：17 个文件修改（+946/-10）+ 8 个新增路径；无生成物/临时文件残留。

边界与后续（P4）
生成依赖 TASK_QUEUE_MODE=queue 且已配置 LLM 厂商；未开启时入队返回「任务队列未开启」。
「启动校验」仅在 MCP_RUNTIME_MODE=local 时执行；否则任务完成于「归档」阶段（版本已可手动启动）。
base_version_id 已随请求入库并透传，但当前生成是新建版本而非基于旧版本的增量修改（后续可把基础版本作为修复上下文）。
LLMRouter 为每个生成任务临时构造并 refresh_providers，未复用进程单例；多任务并发时会有重复查库（P4 可注入全局 Router）。
生成中任务不能删除（后端 400）；若 worker 进程崩溃，任务会由 apalis 心跳判死，票据需在维护 cron 中收敛（已有 maintenance 兜底逻辑）。
剩余 P4：文档回填（apidoc OpenAPI 登记、bootstrap / Tauri 退出时 `shutdown_runtime()`、删除版本/服务时缓存清理与维护 cron 非默认版本清理已落地）。
如需继续，下一步可做 P4 联调收尾（OpenAPI、退出钩子、缓存清理、E2E 冒烟清单）。