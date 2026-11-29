# 架构修复清单

## 🔴 严重问题
- [x] 1. 修复 `postgres.rs` 中 `init_postgres_tables()` 的表结构与 `models.rs` 实体不匹配
- [x] 2. 补充 HTTP API 路由中缺失的端点（reset_password, get_role_menu_ids, assign_role_menus）
- [x] 3. 修复 `api/user_routes.rs` 中字段映射错误（display_name → real_name）
- [x] 4. 统一数据库连接池管理，消除双重管理

## 🟡 中等问题
- [x] 5. 统一前后端参数命名（permissionService.ts 与后端一致）
- [x] 6. 从 JWT 中提取当前用户，替代硬编码 `Some(1)`
- [x] 7. 修复 `api/role_routes.rs` 中路由层直接构造 Role 对象的问题
- [x] 8. 为受保护路由添加 JWT 用户信息提取

## 🟢 轻微问题
- [x] 9. 修复 `AssetCategory.parent_id` 类型为 `Option<i64>`
- [x] 10. 为 `postgres.rs` 中的表添加 `deleted` 字段
- [x] 11. 清理未使用的依赖（opa-wasm, aes, cbc, hmac, pbkdf2, sha2, zeroize）
- [x] 12. 删除无意义的模板测试代码
- [x] 13. 修复 `register_placeholder` 返回格式
- [x] 14. 清理未使用的 `database/sql/` 目录

## 🐛 已修复 Bug
- [x] 15. **Tauri v2 invoke 参数名 camelCase 问题**：`menuService.ts` 中调用 `get_user_menus` 时传参使用 `user_id`（snake_case），但 Tauri v2 的 `invoke()` 要求参数名使用 camelCase，导致 Rust 后端收到 `None`，左侧菜单不显示。修复：将 `{ user_id }` 改为 `{ userId }`。

## ⚠️ 已知问题
- [ ] 16. **前后端长整数精度失真**：数据库主键为 `bigint`（i64），通过 Tauri invoke 序列化为 JSON 时，JavaScript 的 Number 类型无法精确表示超过 2^53 的整数。需要统一处理：Rust 端将 i64 序列化为字符串，前端使用时再转回。涉及所有表的主键 ID 字段。

## 📤 上传流程改进：两步提交（Two-Phase Commit）

### 问题
当前上传流程：选择文件 → init（创建 S3 MultipartUpload） → 直传 S3 → complete（合并）→ 回调里关联业务。文件直接上传到 S3 没有业务上下文，且没有"先占位后上传"机制。

### 改进目标
两步提交：先占位（在数据库创建 record，status=pending，关联 context）→ 再上传 → 上传完成后 commit 关联业务实体。

### file_uploads 表文件版本号设计

通过 `file_group_id` 将同一文件的不同版本归组，`version` 标记版本号。

**新增字段：**
| 字段 | 类型 | 说明 |
|------|------|------|
| `file_group_id` | `VARCHAR(36)` | UUID，同一文件不同版本共用（如替换 report.pdf 时用同一 group_id） |
| `version` | `INTEGER DEFAULT 1` | 版本号，从 1 开始递增 |
| `is_latest` | `BOOLEAN DEFAULT true` | 是否为当前最新版本 |
| `change_reason` | `VARCHAR(500)` | 变更原因，如"更新合同条款" |
| `file_md5` | `VARCHAR(64)` | 文件 MD5，用于判断是否真的变更 |
| `UNIQUE (file_group_id, version)` | 约束 | 同一组内版本号唯一 |

**版本替换流程：**
```
第一次上传：file_group_id = "uuid", version = 1, is_latest = true
第二次替换：step1: UPDATE is_latest=false; step2: INSERT version=2, is_latest=true
```

**S3 Object Key：**
```
旧：uploads/{YYYY-MM}/{uuid}-{filename}
新：uploads/{YYYY-MM}/{file_group_id}/v{version}/{uuid}-{filename}
```

**新增 API：**
- `get_version_history(file_group_id)` → 返回版本列表
- `rollback_to_version(file_group_id, target_version)` → 回滚到指定版本
- 清理策略：保留最近 N 个版本，软删除/硬删除旧版本

### 涉及的表

| 表 | 位置 | 操作 | 说明 |
|----|------|------|------|
| `file_uploads` | `tenant_tables.sql` | ✅ **直接修改** | 新增版本字段（file_group_id/version/is_latest/change_reason/file_md5）+ context 字段（context_type/context_id/commit_at）+ status 增加 pending/committed。**file_uploads 本身就是附件表**，一个业务实体可以通过 context_id 关联多个上传文件，每个文件支持多版本 |
| `knowledge_asset` | `tenant_tables.sql` | 🔗 **仅作为 context 目标** | 通过 `file_uploads.context_id = knowledge_asset.id` 实现一对多关系 |
| `knowledge_tree` | `tenant_tables.sql` | 🔗 间接关联 | 链路：`file_uploads.context_id → knowledge_asset.id → knowledge_tree.id` |
| `asset_documents` | `tenant_tables.sql` | 📌 未来可复用 | 同一套 file_uploads 机制可用于资产文档附件上传 |

### 实施优先级

按依赖关系分为 4 个阶段，每阶段可独立上线：

#### Phase 1：后端基础设施（先做，3 项）
依赖链：DB → Rust 模型 → S3 Key

- [ ] **P1-17.** 数据库表 `file_uploads` 扩展现有字段（`tenant_tables.sql`）
- [ ] **P1-18.** Rust `FileUploadRecord` 模型扩展（`storage/upload.rs`）
- [ ] **P1-25.** S3 Object Key 生成逻辑修改（`storage/upload.rs`）

#### Phase 2：后端核心逻辑（上述完成后，2 项）
依赖链：UploadManager → Tauri 命令

- [ ] **P2-19.** `UploadManager` 重构（`storage/upload.rs`）：init/start_upload/complete/commit 方法拆分 + 版本逻辑
- [ ] **P2-20.** Tauri 命令新增（`commands/upload_commands.rs`）：commit_upload、get_version_history、rollback_version

#### Phase 3：前端基础设施（上述完成后，2 项）
依赖链：Service → Hook

- [ ] **P3-21.** 前端 `uploadService.ts` 改造：新增参数和方法
- [ ] **P3-22.** 前端 `useChunkedUpload.ts` 改造：新增参数，流程改为两步提交

#### Phase 4：前端 UI 集成（上述完成后，2 项）
依赖链：Component → 页面集成

- [ ] **P4-23.** 前端 `FileUploader.tsx` 改造：新增 context/fileGroupId/changeReason 属性
- [ ] **P4-24.** 知识库页面集成测试：传入 context，验证完整上传链路

## 🔐 认证与鉴权改造（设计见 `docs/OAuth2.1与API Key统一鉴权设计方案.md`）

### Phase 0：安全基座（必须先做，1–2 天）
- [x] **26.** `JWT_SECRET` 校验**只加在 `api::start_http_server_with()` 入口**（缺失/过短 → 返回 `Err`，仅 HTTP 不启动；**不改** `auth.rs:43`、`user_service.rs:76`、`src/commands/user_commands.rs:116` 的默认值兜底——Tauri 也在用，见设计文档 §16 T-2/§16.3）
  - 已实现：`crates/api/src/lib.rs` 入口处校验（缺失 / < 32 字节 → `Err`），桌面端兜底逻辑零改动。
- [x] **27.** `/api/upload/*`（7 条）、`/api/chat/stream` 纳入 `auth_middleware`（当前在 `lib.rs:121` 于中间件之外 merge，匿名可访问）
  - 已实现：两个独立 `Router` 各自 `with_state()` 后挂 `.layer(middleware::from_fn(auth_middleware))`。
  - `chat_routes` 改为以令牌 `sub` 为准（body `user_id` 不一致时告警并以令牌为准），避免冒用他人身份。
  - 前端同步带令牌：`uploadService.ts`（8 处 `/api/upload/*` fetch，S3 presigned PUT 不加）、`useChatStream.ts`（SSE），统一走 `utils/authToken.ts`。
- [x] **28.** 删除 `auth.rs:149` 的 `set_global_schema()` 调用（**仅删 HTTP 侧**；`GLOBAL_SCHEMA` 保留给 Tauri，`lib.rs:148` 与 `switch_tenant` 命令语义不变，见设计文档 §16 T-3）
  - 已实现：`auth.rs` 中间件不再写 `GLOBAL_SCHEMA`；另补 `database::global_schema_name()`，在 HTTP 的 `login` / `switch_tenant` 调用共享 service 前后保存 / 恢复快照（service 内部会写 `GLOBAL_SCHEMA`，不改其签名）。
- [x] **29.** 新增 `utils/src/api_key.rs`（`generate_api_key` / `hash_api_key` / `parse_prefix`）+ `sha2` 依赖
  - 已实现：`ak_<env>_<prefix16>_<secret43>`，入库 `SHA-256` hex；含 base32/格式/前缀解析单测；`sha2` 加入 workspace 依赖与 `utils` crate。

### Phase 1：API Key + 鉴权执行点（5–8 天）
- [x] **30.** DDL：`sys_api_key` + `sys_menu` 权限点补录（12 个新权限点：`system:apikey:*` 4 个、`upload:file:add/list/delete` 3 个、`chat:completion:add`、`system:oauthclient:*` 4 个）
  - 已实现：`public_migration.sql` 新增 `sys_api_key`（`IF NOT EXISTS` 幂等 DDL + `uk_sys_api_key_hash` / 租户 / 前缀索引）与 44 条 `sys_menu` 权限点（API Key 4 + 页面 1 + OAuth 客户端 4 + 技能 4 + 注册 2 + 上传 3 + 对话 1 + 用户 5 + 角色 3 + 部门 3 + 租户 2 + 知识 3 + 流程 9），id 段 200–278 与既有 1–165 不冲突，`command_name` 全部为 NULL（不污染 Tauri 映射）。
- [x] **31.** 路由 → perms 映射补录：105 条路由全覆盖（当前仅 38 条带 `http_path`），中间用 `AUTHZ_MODE=warn` 过渡后再切 `enforce`
  - 已实现：`api/src/authz.rs::ROUTE_PERMS` 覆盖约 140 条路由模板（含 `/api/upload/*`、`/api/chat/stream`、`/api/skills*`、`/api/api-keys*`），DB（`sys_menu.http_method` + `http_path`）优先、代码兜底，60s 缓存。
  - `AUTHZ_MODE` 默认 `warn`（JWT 仅告警），**Service principal 恒为 enforce**，非法取值回落 `warn`；未登记路由在 enforce 下 403（fail-closed）。
- [x] **32.** `api/src/authz.rs`：`AuthPrincipal` + `(method, MatchedPath) → perms` 判定 + 60s 权限缓存 + 启动自检（未映射路由告警；**自检在 `start_http_server_with()` 内调用**，不 panic、不影响 Tauri）
  - 已实现：`AuthPrincipal`（`PrincipalKind::User/Service`）+ `matches_scope` 通配（`*` / `asset:*`）+ 每分钟限流；`audit_route_coverage()` 只输出 `tracing` 日志（`RouteCoverageReport` 统计 code-only / db-only 路由），不 panic。
  - 服务身份约束：`SERVICE_FORBIDDEN_PREFIXES`（`system:` / `upload:`）+ `SERVICE_FORBIDDEN_ROUTES`（强制 `UserContext` 的资产写接口）一律 403；`ops_routes` 三个写 handler 改为 `Option<Extension<UserContext>>`，使「采集上报」模板可被 API Key 调用（`created_by` 记 NULL）而不是 500。
  - 单测：`authz` 15 个 + `response` 3 个（403 携带 `scope` 与 `WWW-Authenticate`）。
- [x] **33.** API Key 管理接口（`api/src/api_key_routes.rs`，scopes ⊆ 创建者权限）+ 前端 Key 管理页
  - 已实现：`api_key_routes.rs` 4 个 handler（scopes ⊆ 创建者权限、禁止 `system:*` / `upload:*` / 用户角色类高危点、跨租户 404、API Key 自身不可管理 Key）+ `service/src/api_key_service.rs`（创建 / 列表 / 轮换（旧 key ≤24h 过期）/ 吊销 / 校验，30s 校验缓存、60s `last_used_at` 节流、DB 故障 fail-closed）。
  - 前端：`services/apiKeyService.ts` + `app/settings/api-keys/page.tsx`（一次性明文弹窗 + 复制、scope 模板、有效期 / 限流、轮换 / 吊销、桌面模式提示），`httpAdapter.ts` 补 4 条路由，设置首页加入口。


### Phase 2：OAuth 2.1 授权服务器（5–8 天，外部第三方接入前）
- [x] **34.** `/oauth/authorize`（方案 A：Bearer + 同意页）、`/oauth/token`（code + PKCE S256 + refresh 轮换）、`/oauth/introspect`、`/oauth/revoke`、`/.well-known/oauth-authorization-server`
  - 已实现：`service/src/oauth_service.rs`（授权码 / 令牌 / 内省 / 撤销 / 客户端 CRUD + PKCE 与回调地址校验的纯函数单测 10 个）、`api/src/oauth_routes.rs`（端点 + 客户端管理 + `client_secret_basic` 解析 + 查询参数编码单测）、`api/src/oauth_error.rs`（RFC 6749 §5.2 错误体，与 `ApiResponse` 隔离）。
  - 方案 A 落地形态：`GET /oauth/authorize` 返回**同意信息 JSON**（client_name / scopes / state / issuer），`POST /oauth/authorize` 提交 `approve` 后返回 `{redirect_to}`（由调用方 302）。不做 HTML 页面与浏览器重定向 —— Bearer 无法随浏览器跳转携带（§7.3 方案 A 的限制）。
  - PKCE：只支持 `S256`（`plain` 直接拒绝），`code_challenge` 必填；`code_verifier` 校验 43–128 位字符集，比较走常数时间；授权码只存 SHA-256、TTL 60s、一次性，PKCE 失败即作废该 code。
  - 令牌：`at_` / `rt_` 前缀（与 `ak_` / JWT 分流互不冲突），只存哈希；刷新轮换复用 `family_id` 语义（重放撤销整族）；授权码重放则撤销该 client + user 的全部未撤销令牌；`/oauth/token` 响应带 `Cache-Control: no-store`。
  - `at_` 接入 `auth.rs`：`PrincipalKind::OAuth`，主体 `u:<id>@client:<client_id>`，**不注入** `UserContext` / `Claims`，因此用户态接口与 `system:*` / `upload:*` 由 `authz` 一律 403（非用户主体始终 enforce）。
  - 缺省不挂载（§16 T-7）：需 `OAUTH_ENABLED=true`（或 `OAUTH_ALLOW_INSECURE_HTTP=true`）才注册 `/oauth/authorize`、`/oauth/token`、`/oauth/introspect`、`/oauth/revoke`、`/.well-known/oauth-authorization-server`；`/api/oauth-clients*` 管理接口始终挂载（`system:oauthclient:*` + 租户隔离 + scope ⊆ 创建者权限）。
  - DDL：`sys_oauth_client` / `sys_oauth_code` / `sys_oauth_token`（`public_migration.sql`，幂等；`family_id UUID` 读写用 `$n::uuid` / `family_id::text`，因 sqlx 未启用 `uuid` feature）；`sys_menu` 205–208 补 `http_method` / `http_path`，新增页面 id 49（`/settings/oauth-clients`）。
  - 前端：`services/oauthClientService.ts` + `app/settings/oauth-clients/page.tsx`（一次性密钥弹窗、scope 模板、启用/禁用、删除），`httpAdapter.ts` 登记 4 条路由，设置首页加入口。
  - 清理：`oauth_service::cleanup_expired_grants()` 供定时任务调用（授权码保留 24h、令牌过期后保留 30d），不在请求路径上自动执行。


### Phase 2.2：方案 B（会话 Cookie）+ 传输护栏 + JWT 加固
- [x] **39.** `sys_user_session` + `/oauth/authorize` 浏览器流程（httpOnly 会话 Cookie + 双提交 CSRF + HTML 同意页 + 302）、`/api/auth/session`、登录/登出 Cookie 桥接
  - 已实现：`public_migration.sql` 新增 `sys_user_session`（幂等；只存 `SHA-256`；令牌 `ss_<43>`、CSRF `cs_<43>`）；
    `service/src/session_service.rs`（`create_session` / `find_session`（`last_seen_at` 5 分钟节流）/ `revoke_session` / `revoke_all_user_sessions` / `cleanup_expired_sessions`）；
    `api/src/oauth_session.rs`（Cookie 序列化与解析、`x-www-form-urlencoded` 解析、HTML 转义、同意页 / 错误页渲染，含 XSS 与协议解析单测）；
    `api/src/oauth_browser.rs`（同一 URL 分流方案 A JSON / 方案 B HTML+302；`html_response` 带 CSP / `X-Frame-Options` / `no-store`；`issue_session_cookies` 供登录调用）。
  - 端点：`/oauth/authorize` 从受保护路由移到公开路由（Bearer 在 handler 内校验；API Key / `at_` 一律 `access_denied`），新增 `GET /api/auth/session`、`POST /api/auth/session/logout`；
    `POST /api/auth/login` 追加 `Set-Cookie`（失败只记 WARN，JWT 登录不受影响），`POST /api/auth/logout` 撤销会话并清 Cookie。
  - 会话失效：改密 / 删除用户 → `revoke_all_user_sessions`；授权缓存在用户资料更新、分配用户角色、分配角色菜单、改密、删除用户后立即失效（§6.8）。
- [x] **40.** 传输与运维护栏：`OAUTH_TRUSTED_CIDRS` 来源白名单（fail-closed）、安全响应头（HSTS / nosniff / X-Frame-Options / Referrer-Policy）、`GET /healthz`、过期数据定时清理
  - 已实现：`api/src/security.rs`（CIDR 解析与匹配 IPv4/IPv6、`ip_allowed` fail-closed、`trusted_cidr_guard` 中间件、`security_headers` 中间件、`TRUST_PROXY_HEADERS` 才采信转发头；CIDR 与安全头单测 7 个）；
    `api/src/health.rs`（`SELECT 1` + 2s 超时，正常 200 / 数据库不可达 503，附 `insecure_transport`，§8.2 补偿控制 5）；
    `api/src/lib.rs` 启动时 `spawn_cleanup_task()`（60s 后首次，之后每 `OAUTH_CLEANUP_INTERVAL_SECS`，默认 1 小时）清理授权码 / 令牌 / 会话；`axum::serve` 改为 `into_make_service_with_connect_info` 以取得 TCP 对端地址。
- [x] **41.** JWT 加固：签发 `iss` / `aud` 并在资源请求与续期两处校验，提供 `JWT_STRICT_ISS_AUD` 平滑迁移开关
  - 已实现：`service/src/user_service.rs` 的 `Claims` 增加 `iss` / `aud`（历史令牌缺省 `None`）、`check_scope()`（纯函数，4 个单测）/ `check_token_scope()`；
    `api/src/auth.rs::verify_token()` 与 `refresh_tokens()` 均校验；默认「存在即校验」，`JWT_STRICT_ISS_AUD=true` 时强制存在（迁移步骤见设计文档 §7.9）。



- [ ] **35.** 清空 `JWT_SECRET` 启动 → 桌面端登录/资产列表/上传全部正常，仅 HTTP 不可用
- [ ] **36.** 桌面端切换租户 → 数据随租户变化；再用 HTTP 以另一租户身份请求后回桌面查询 → 数据不受影响（HTTP 不再写 `GLOBAL_SCHEMA`）
- [ ] **37.** 不设置任何新环境变量（`AUTHZ_MODE` / `API_KEY_*` / `OAUTH_*`）→ 桌面端全功能可用
- [ ] **38.** 新增权限点未污染 `sys_menu.command_name`；Tauri `invoke` 错误提示与改造前一致

## 🔑 OIDC 单点登录（SSO）接入（设计见 `docs/OIDC单点登录（SSO）接入设计方案.md`）

> 定位：本系统作为 **RP** 接入企业 IdP（Keycloak / Entra ID / Okta），**不做** OP 侧签发 `id_token`；与 `OAUTH_ENABLED` 完全独立。

### Phase A：核心链路（3–5 天）
- [ ] **42.** DDL：`public.sys_user_identity`（`issuer` + `subject` 唯一）+ `public.sys_oidc_login_state`（state 只存 SHA-256、TTL 10 分钟、一次性），追加到 `public_migration.sql`（幂等，不改既有表）
- [ ] **43.** `service/src/oidc_service.rs`：discovery + JWKS 缓存（`DashMap` + TTL + 未知 `kid` 限频刷新）、`token_endpoint` 换码（`reqwest` 0.13.5 + rustls，工作区已有）、`validate_id_token`（纯函数：`alg`/签名/`iss`/`aud`/`azp`/`exp`/`iat`/`nbf`/`nonce`，时钟偏移默认 60s）、`cleanup_login_states`
- [ ] **44.** `api/src/oidc_routes.rs`：`GET /api/auth/oidc/login`（生成 state/nonce/PKCE S256 → 302）、`GET /api/auth/oidc/callback`（换码 → 验 `id_token` → 查绑定 → `ensure_user_active` → 签发 JWT 对 + 复用 `issue_session_cookies`）、`GET /api/auth/oidc/providers`
  - `create_router` 按 `OIDC_ENABLED` 条件挂载（缺省 404）；`authz.rs::PUBLIC_ROUTES_DECL` 同步 3 条，否则 `cargo test -p api authz` 拦截
  - 错误体沿用 `ApiResponse {code,message}`（自有登录接口，**不套** `oauth_error` 的 `{error,error_description}`）
- [ ] **45.** 身份绑定闭环：未绑定 → 403 `oidc_not_linked`（fail-closed）；`OIDC_AUTO_LINK_BY_EMAIL` / `OIDC_JIT_ENABLED` 默认均关；解绑 / 禁用 → `revoke_all_user_sessions` + 撤销刷新令牌族

### Phase B：管理界面与登出（2–3 天）
- [ ] **46.** 用户详情页「外部身份」绑定 / 解绑（复用 `system:user:edit`，不新增权限点）+ `POST /api/auth/oidc/logout`（RP-Initiated Logout，可选 `OIDC_END_SESSION_ENDPOINT`）

### Phase C：桌面端与前端入口（2 天）
- [ ] **47.** Tauri loopback 回调（RFC 8252 §7.3，匹配时忽略端口，单独函数 + 注释）、`apps/web` 登录页「企业账号登录」入口、`app/auth/oidc/callback/page.tsx`、`httpAdapter.ts` 登记公开路由、`/healthz` 增加 `oidc` 状态

## 🧵 trustgraph 集群消息总线（Pulsar）客户端基建（设计见 `docs/知识库模块/trustgraph集群消息总线（Pulsar）客户端基建设计方案.md`）

> 定位：只做客户端基建，**不接任何业务、不碰 gateway**；`trustgraph-lite` 保持零 IO（一行不改）。

### P0：契约层（0.75 天）
- [x] **48.** 新增 `crates/mq`（`default = ["memory"]`；P0 先占位 `pulsar = []`，P1 改为 `["dep:pulsar"]`）：`Envelope`（含 `partition_key`）/ `TopicName` / `MqError`（含 `AlreadySubscribed` / `SubscriptionConflict` / `Closed`）/ `MqConfig::from_env()`（含 `SubscriptionScope` / `instance_id` / `subscription_name()`）/ `init()` / `try_bus()` / `from_config()` / `Bus::close` / `MqStats` / `memory` 实现 / `retry` 退避 + 根 `Cargo.toml` 登记
  - 验收：`cargo test -p mq` 通过；`cargo tree -p mq` 不含 `pulsar` / `prost v0.13`；`subscription_name` 的 `instance` / `shared` 两分支单测通过

### P1：Pulsar 驱动（1.25 天）
- [ ] **49.** `crates/mq/src/pulsar.rs`：`PulsarBus`（token 认证 / producer 池 + single-flight / 订阅注册表 / KeyShared / DLQ / `initial_position` / `read_compacted` / `block_queue_if_full` / `Bus::close` 优雅退出）+ `examples/{publish,subscribe}` + `tests/pulsar_e2e`（`PULSAR_TEST_URL` 门控，含多客户端用例）+ `docker-compose.yml` 增 `pulsar`（profile `mq`）
  - 依赖形态：`pulsar = {version = "6.9.1", default-features = false, features = ["tokio-rustls-runtime-ring", "compression", "telemetry"]}`（禁 `native-tls` / `async-std` / `auth-oauth2` / `admin-api`）
  - 验收：`shared` 两 Bus 处理计数之和 = N；`instance` 两 Bus 各收 N；两 Bus producer 名不冲突

### P2：文档与索引（0.5 天）
- [x] **50.** 设计文档 v0.2（§5.2 多客户端 / 多实例语义）+ `docs/知识库模块/README.md` 索引 + 内核文档非目标补充引用 + 本条目
  - 待内核 Phase 2–5 完成后，另立《trustgraph 图集群设计方案》再接线集群节点

## 🧪 OpenShell 沙箱 Agent 遗留验证项（B6'/B4'，设计见 `docs/知识库模块/OpenShell沙箱Agent落地设计（Rust版）.md` §17）

> 代码已交付、单测全绿（`workflow --lib` 38 / `service sandbox` 21 / `agent-runner` 14 / `agent-core` 18）。
> 下列 3 项依赖 **Linux + Docker/K8s 真机** 或 **发版流程**，开发机无法闭环：先登记，后续逐项回填状态。
> 关闭时把结论同步到设计文档 §17「待确认」与 §19 变更记录，并保持本节 `[x]` + 日期。

### 端到端验收：建箱 → step → 审批 → resume

- [ ] **51.** 按 `apps/agent-sandbox/README.md` §5 在目标环境跑通全链路（`mode = "openshell"` 且 `agent_in_sandbox = true`）
  - 用例 1（本地工具）：`kind=tool` 在沙箱内由 `agent-runner` 执行 → 平台读 `/workspace/out/step.json` → `Completed`
  - 用例 2（审批续跑）：`before_final` 触发 `kind=interrupt` → 变量 `agent_interrupt` 落库 → 审批通过 → 下次调用按 `data.step + 1` 续跑到 `final`（不重复执行已批准的工具）
  - 用例 3（步数上限）：`agent_max_steps = 2` + 不收敛任务 → `Completed`（`answer = "Agent 达到最大步数 2，已停止。"`），**不是** `Failed`
  - 通过标准：`sys_oper_log` 有 `agent_step`×N、`agent_approval(status=requested)`、`agent_approval(status=approved)`，用例 3 另有 `agent_limit(status=exceeded, limit=2)`；两行审批 `client_info` 的 `scope` 相同（`wf:<execution_id>`）且 `oper_content` **不含** tool arguments / 提示词 / LLM 原文；`state.steps ≤ limit`
  - 环境前提：镜像已推 registry 且可拉取、gateway 可达、`agent_token` 的 scope 含 `sandbox:llm`、`allowed_ips` 已按集群收窄（见 #52）
  - 关闭条件：附一次完整执行记录（实例 ID + 上述审计行的 SQL 查询结果 + 最终输出 JSON）

### 策略网段收窄：`allowed_ips`

- [ ] **52.** 把 `apps/agent-sandbox/policies/agent.yaml` 的占位网段 `10.0.0.0/8` + `172.16.0.0/12` 收窄为目标集群实际 service CIDR
  - 取值：`kubectl -n <ns> get svc <assets-server-svc> -o jsonpath='{.spec.clusterIP}'`，或集群 `--service-cluster-ip-range`
  - 判定：收窄后沙箱内 `agent-runner` 调 `/internal/llm/v1/chat/completions` 仍 200；其它内网地址仍 403 `policy denied`（loopback / link-local 始终拒绝，与本字段无关）
  - 需同步更新：README §3 的取值命令与 §6 排障两行（host 不匹配 / SSRF 内网拦截）；compose 覆盖仍用 `172.16.0.0/12`
  - 备注：`allowed_ips` 是**策略侧**字段（`openshell policy set` 生效），平台代码无需改动

### 发布说明与告警口径

- [ ] **53.** v2.1 行为变更写入发布说明（仓库暂无 `CHANGELOG` 文件，随 release notes 输出）：**达到步数上限由 `Failed` 改为 `Completed`**
  - 影响 1：原「`max_steps` 失败」告警不再触发；旧行为还会经 `service.rs::fail_service_task(retry=1)` 重建沙箱、重复计费
  - 影响 2：仍需监控时，改为对 `sys_oper_log` 中 `agent_limit`（`status=exceeded`）计数告警；`agent_audit_steps = false` 不影响该事件
  - 落点：release notes + 运维告警规则；完成时回填本条 `[x]` 与发布日期


## 🧭 混合路由（Hybrid Routing）实施（设计见 `docs/知识库模块/混合路由（Hybrid Routing）架构设计方案.md`）

> 定位：在 V1.7 单通道检索**前面**加一层确定性路由（向量 + trustgraph-lite 图通道 + RRF 融合 + 信任重排）。
> 铁律：`route_enabled=false` 时检索结果与现状逐字段一致；`trustgraph-lite` 内核与 6 个检索调用点**一行不改**；只新增纯逻辑 crate 与 `service` 适配器。
> 关闭某条时把结论同步到设计文档 §16 变更记录，并保持本节 `[x]` + 日期。

### R0：契约冻结（2 人日）
- [x] **54.** 新增 `crates/retrieval`（`types` / `route` / `fusion` / `policy` / `port` / `retrieve` / `error`）+ 根 `Cargo.toml` 登记；依赖只允许 serde / serde_json / thiserror / async-trait
  - 验收：`cargo check -p retrieval` 通过；`cargo tree -d` 不新增 `sqlx` / `pgvector` / `opentelemetry` 副本
  - 2026-11-28 完成：`cargo test -p retrieval` → **25 passed**（`route_plan` 11 / `fusion_rrf` 9 / `retriever` 5）；`cargo clippy -p retrieval --all-targets` 零告警
  - 偏差：`plan_hash` 用 **FNV-1a 64**（16 字符）替代设计文档原稿的 `sha256`——依赖白名单里没有 `sha2` / `hex`，缓存判别不需要密码学强度；设计文档 §4.6 / §9.1 已同步

### R1：现状打平（3 人日）
- [x] **55.** `LegacyScanLane` 逐字复刻 `rag_service.rs:94` 现有 SQL（含 `0.0 AS similarity`、`ORDER BY dc.id`）；`RAGRetriever::retrieve` 委托 `HybridRetriever`，签名与返回类型不变
  - 验收：`conversation_service.rs`（4 处）、`workflow/agent.rs:543`、`rag_commands` 的返回结果与改造前逐字段一致（golden test）
  - 2026-11-28 完成：`crates/service/src/retrieval/`（`config` / `vector_lane` / `hydrate` / `mod`），`RAGRetriever::retrieve` 只剩一行委托 `crate::retrieval::hybrid()?.retrieve(params).await`（签名与 `Result<_, String>` 不变）
  - 验收口径：`cargo test -p service --lib retrieval` → **18 passed**；`cargo clippy -p service -p retrieval --all-targets` 零新增告警
  - golden：`mod.rs::route_disabled_matches_legacy_exactly` 逐字段比对（含 `similarity` 恒 0.0、`ORDER BY dc.id` 顺序、`token_count` 空值按 0），另有 `route_disabled_ignores_per_doc_cap`（基线不因 `per_doc_chunk_cap` 丢召回）与 `route_enabled_applies_per_doc_cap`（证明开关确实改变行为）
  - 落地细节：SQL 文本冻结在 `vector_lane.rs::LEGACY_SQL_TEMPLATE` / `hydrate.rs::HYDRATE_SQL_TEMPLATE`，单测断言 `0.0 AS similarity`、`ORDER BY dc.id`、`LIMIT $3`；`hydrate::assemble` 显式按融合顺序重排（`= ANY()` 行序不保证）
  - 已知差异（不影响基线）：`top_k <= 0` 提前返回空（改造前是 `LIMIT 0`）；`min_similarity` 仍不生效（改造前 SQL 里也没有该谓词，R2/R5 真实向量通道再启用）
  - 待办：`DocChunkPort` / `RagChunkLane` 待 embedding 服务就绪（`NoopDocChunkPort` 占位），图通道仍 `NoopGraphLane`（R3）

### R2：路由引擎 + 影子（4 人日）
- [x] **56.** `RouteEngine::plan()`（7 类信号 + 固定顺序规则）+ `policy.rs` 词表 + `route_shadow_enabled` 差异日志
  - 验收：同输入 1000 次 `plan` 序列化逐字节一致；影子差异可解释、无 panic，连续 3 天
  - 2026-11-28 完成（内核）：`crates/retrieval/src/route.rs`（§4.3 决策表顺序短路）+ `policy.rs`（关系/描述/模态词表、锚点发现），`tests/route_plan.rs::plan_is_deterministic_over_1000_runs` 已绿
  - 2026-11-28 完成（影子接线）：`crates/service/src/retrieval/shadow.rs`（`ShadowProbe` / `compare` / `ShadowDiff`）+ `RetrievalService::with_lanes`；`RetrievalSettings::shadow_active()` 只在 `route_shadow_enabled=true` **且** `route_enabled=false`（S1）时装配
  - 纯旁路四条保证：① 先回表、再投递影子任务，返回体与影子无关；② `tokio::spawn` 前快照 `database::current_schema_name()`，任务内 `with_schema` 重建租户作用域（`tokio::task_local!` 不跨 spawn 继承，跨租户红线）；③ 在途上限 `MAX_SHADOW_INFLIGHT=8`，超限跳过；④ 超时 = `route_latency_budget_ms`，失败只 `warn`
  - 差异可解释：`ShadowDiff`（`added` / `removed` / `rank_moved` / `kept` + id 样本 + 影子 `plan_hash` / `reasons`）；`rag_shadow_diff_total` 以结构化日志字段输出（仓库当前只有 OTel tracer、无 meter 抽象，接 meter 时只改 `ShadowDiff::emit`）
  - 验收口径：`cargo test -p service --lib retrieval` → **31 passed**；`cargo test -p service --lib` → **131 passed**；`cargo test -p retrieval` → **25 passed**（`route_plan` 11 / `fusion_rrf` 9 / `retriever` 5）
  - 已知缺口：① 图通道仍是 `NoopGraphLane`，S1 的影子计划恒为「冷启动回落单通道」，此时差异只来自 `per_doc_chunk_cap` / 预算，图通道带来的真实差异要等 R3；② `compare()` 只按 `chunk_id` 序列计数，`plan_hash` 变了但结果没变时 `diff_total = 0`（需另看日志里的 `plan_hash` / `reasons` 字段）；③ 未采延迟指标（影子耗时不计入任何 P95），接入 meter 时补

### R3：图通道（5 人日，依赖内核 Phase 2/3）
- [ ] **57.** `GraphLaneImpl`（构图 / moka 快照 / `k_hop` / `trust_scores` / 权限剪枝 / 降级）+ `NoopGraphLane` 兜底
  - 依赖未满足时只交付 `NoopGraphLane` + `MockGraphLane` 单测，图通道生产不启用
  - 验收：图降级时结果与 R1 一致；10 万边构图 < 3s；跨租户用例断言不串图

### R4：节点映射（3 人日）
- [ ] **58.** `doc_meta.node_id` / `asset_id` 幂等 DDL + 分批回填 + `doc_meta_orphan_total` 指标
  - 验收：回填跑两次 `node_id` 不变；未回填行被跳过并计数

### R5：融合与信任重排（4 人日）
- [x] **59.** RRF（k=60）+ doc 级 trust 加成（λ=0.2）+ `per_doc_chunk_cap=3` + 稳定排序 + 预算截断
  - 验收：单通道模式排序 == 向量原始序；cap / 去重 / 预算单测全绿
  - 2026-11-28 完成：`crates/retrieval/src/fusion.rs`，`fusion_rrf.rs` 9 条单测覆盖 §6.3.1 算例（A>B>C）、去重、`min_trust` 门槛、cap、预算与并列稳定
  - 注：生产放行仍需 R3/R4 就绪（图通道 + `doc_meta.node_id`），`route_enabled=false` 期间不改变线上行为

### R6：多模态 + 自动边 + 灰度（5 人日）
- [ ] **60.** `source_type` / 时间窗下推；`rag_doc_relation` 生成与评估；影子 → 白名单 → 全量三级灰度
  - 验收：离线集 `recall@10` 相对基线 +5%，`P95` 增量 ≤ 15%，`recall@5` 不下降；描述型问题结果与单通道一致

### S2 灰度就绪包（R2 收尾，2 人日）
- [x] **61.** S2 灰度就绪包：可观测性 + `explain` / `route_mode` 覆写 + `route_allowlist` 白名单 + 反向影子
  - [x] **61a.** 可观测性：内核按通道采 `LaneReport`（`top_k` / `hits` / `ms` / `degraded`），`RetrievalOutcome` 补 `elapsed_ms` / `rerank_moved`；service 侧 `retrieval::log_retrieval` 输出 `rag_retrieve_total`、`rag_lane_latency_ms_vector|graph`、`rag_rerank_moved_total`、`rag_truncated_total`（+ `truncated_by_cap` / `truncated_by_budget`）与 `degraded` 告警
    - 内核红线：`retrieval` 只多一个 `std::time::Instant`，**不引入任何聚合 / 依赖**；门槛判定与指标汇总留在 service
    - `rerank_moved` 只统计「向量通道与融合结果**都存在**的分片」，图通道新增召回不计入——否则「重排」与「新增召回」两个指标混在一起，无法判断是排序变差还是召回变好
    - 仓库当前只有 OTel tracer、没有 meter 抽象，指标以 tracing 字段输出；接 meter 时只改 `log_retrieval` / `ShadowDiff::emit`
  - [x] **61b.** `explain` / `route_mode`：`RetrieveParams` 加 `#[serde(default)] explain: bool` 与 `#[serde(default)] route_mode: Option<String>`（`impl Default` 兜住 6 个既有构造点）；`RetrievalQuery::with_mode` → `RouteEngine::plan_with_override`；新增 `explain::RouteExplain`（`engine` / `mode` / `plan_hash` / `policy_version` / `reasons` 中文短句 / `lanes` / `elapsed_ms` / `rerank_moved` / `merged` / 截断计数 / `degraded`）
    - 优先级红线：`route_enabled=false` 时覆写被忽略（内核先短路 `RouteDisabled`），`plan_hash` 与改造前逐字节一致（`route_disabled_matches_legacy_exactly` 仍绿）
    - 覆写改变 `mode` / `lanes` / `trust` ⇒ **必须**改变 `plan_hash`（缓存 key），归因记 `RouteReason::ExplicitMode`（未新增变体）
    - `explain` 只在 `explain=true` 时构造；`RAGRetriever::retrieve` 签名不变，新增 `RAGRetriever::retrieve_explain` → `RetrievalResponse { results, explanation }`
    - `route_mode` 非法值 fail-fast（`invalid_route_mode_is_rejected`）：A/B 对照时静默忽略会让运维误以为覆写生效
  - [x] **61c.** `route_allowlist` 白名单：`[rag] route_allowlist = "tenant_a,tenant_b"`（扁平字符串 → `RAG_ROUTE_ALLOWLIST`），解析期去空 / 去重 / 小写归一，校验期只允许 `[a-z0-9_]`、不以数字开头、≤63 字符（会拼进 `schema_prefix()`，必须启动期拦住）
    - 同一 `RetrievalService` 并存两个内核：`baseline`（`enabled=false` + `cap=usize::MAX`，**恒定不变**）与 `routed`（`enabled=true` + 配置 cap）；`select(schema)` 是唯一分发点（`allowlist_selects_routed_for_listed_schema` / `unlisted_schema_stays_baseline`）
    - 空白名单 = 不构造路由内核 = **瞬时回滚**（`clearing_allowlist_rolls_back`）；未列入租户的召回口径不受灰度影响（基线 `per_doc_chunk_cap = usize::MAX`）
    - 预算口径随租户切换：基线不按 token 截断（`i32::MAX`），路由租户用调用方预算（`budget_for(routed, …)`）
  - [x] **61d.** 反向影子：`ShadowProbe` 持有基线 / 路由**两个内核**（`Arc` 复用服务实例，避免影子跑另一份策略），每次只跑「真实执行的反面」；新增 `EngineKind::{Baseline,Routed}` + `opposite()`，日志补 `executed_engine` / `shadow_kind`
    - 名单内租户量「放开后丢了什么」，名单外租户仍量「若开启会怎样」（`shadow_runs_the_opposite_engine` / `shadow_direction_follows_selection`）
    - 纯旁路四条保证不变：先回表再投递、`spawn` 前快照 schema 并在任务内重建、在途上限 8、超时 = `route_latency_budget_ms`、失败只 `warn`
  - 验收口径（2026-11-28，全部实跑）：`cargo test -p retrieval` → **29 passed**（`route_plan` 13 / `fusion_rrf` 9 / `retriever` 7，较 S1 的 25 条 +4）；`cargo test -p service --lib retrieval` → **47 passed**（31 → 47）；`cargo test -p service --lib` → **147 passed**（131 → 147）；`cargo clippy -p service -p retrieval --all-targets` 零新增告警（`retrieval` / `service` 新代码 0 warning，其余为既有告警）；`cargo check -p workflow -p assets-platform --lib` 通过（证明 6 个 `RetrieveParams` 构造点 + `retrieve_explain` 接线可编译）
  - 已知缺口：① 图通道仍是 `NoopGraphLane`，影子计划仍恒为「冷启动回落单通道」，图通道真实差异等 R3；② 指标只有日志字段，没有 dashboard / 告警规则；③ `explain` 尚未接到 Tauri command（前端需要时把两个新字段透传即可）
