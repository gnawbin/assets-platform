# 桌面与 Web 双形态部署指南

> 状态：**M1 已落地**（无头服务入口 + 共享初始化 + 监听地址可配置）；**M2~M6 施工清单已定稿**（2026-11-13）。
> 拓扑决策：**T2 远程服务端** —— 桌面退化为纯 WebView 壳，数据全走 HTTP。
> 逐条路由 / 逐文件删改 / 验收用例见 **`docs/桌面与Web全HTTP改造清单.md`**。


同一份仓库同时交付两种形态，**不需要维护两条代码分支**：

| 形态 | 前端 | 后端入口 | 依赖图形环境 |
| --- | --- | --- | --- |
| 桌面版 | 内嵌进 Tauri 壳（`apps/web/dist`） | `apps/backend/src-tauri/src/main.rs`（`assets-platform`） | 是（WebView2 / webkit2gtk） |
| Web 版 | nginx 托管静态产物 | `apps/backend/src-tauri/crates/server/src/main.rs`（`assets-server`） | **否** |

两者共用 `crates/*`（database / service / api / workflow …）与 `crates/bootstrap` 的启动初始化，
业务逻辑只有一份实现。

---

## 1. 代码结构（M1 新增）

```text
apps/backend/src-tauri/
├─ src/main.rs                        # [既有] 桌面 Tauri 入口
├─ src/lib.rs                         # [改] 初始化改为调用 bootstrap（行为等价）
└─ crates/
   ├─ bootstrap/                      # [新增] 桌面与无头服务共用的启动初始化
   │  ├─ src/config.rs                #   .env.toml → 环境变量（候选路径由调用方传入）
   │  └─ src/lib.rs                   #   数据库/租户 schema、LLM Router、HTTP 服务
   └─ server/                         # [新增] 无头 HTTP 服务（bin: assets-server）
      └─ src/main.rs
```

`bootstrap` **不依赖 tauri**，因此 `cargo build -p server` 不会编译根包：
不需要 `apps/web/dist`、不需要 WebKit / WebView2、不需要 CMake（`crates/ast` 仅被根包依赖）。

---

## 2. 构建

```bash
# 桌面版（产物：apps/backend/src-tauri/target/release/bundle/**）
pnpm build:backend

# Web 版后端（产物：apps/backend/src-tauri/target/release/assets-server[.exe]）
pnpm build:server

# Web 版前端（产物：apps/web/dist）
pnpm build:web
```

> 桌面版构建仍会执行 `tauri.conf.json` 的 `beforeBuildCommand`（`pnpm --prefix ../web build`），
> 因此 `apps/web` 与 `packages/shared` 必须在工作区内可用；服务端构建没有这个约束。

---

## 3. 运行

### 3.0 本地开发快速启动（2026-11-13 实测通过）

前置：PostgreSQL（5432）与 S3/MinIO（9000）已运行，`apps/backend/.env.toml` 已存在。

> 一键启动：`pnpm dev`（= `turbo run dev:web dev:server`）会同时启动后端 HTTP（3001）与前端 Web（1480），
> 等价于下面步骤 1)+2)。它**不启动** Tauri 桌面壳；桌面请用 `pnpm tauri-dev`。
> ⚠️ `pnpm dev` / `pnpm dev:web` 与 `pnpm tauri-dev` 不可同时运行：三者都依赖 1480
> （Tauri 的 `beforeDevCommand` 会自动再起一份 Next.js，导致 `EADDRINUSE`）。

```bash
# 0) 一次性：创建 .env.toml 里 [postgres] database 指定的库（本例 ceshi8）
#    库不存在时后端会自动 CREATE DATABASE（要求该角色有 CREATEDB 权限）；
#    库内表结构与种子数据同样由后端自动创建
PGPASSWORD=123456 psql -h 127.0.0.1 -U postgres -c 'CREATE DATABASE ceshi8'

# 1) 后端 HTTP（终端 A）——所有 /api/* 由它提供，后台形态无需图形环境
pnpm dev:server
#    配置自动发现：cargo 的 cwd 是 src-tauri，候选表包含上一级 ../.env.toml，
#    即 apps/backend/.env.toml（与桌面 tauri dev 用的是同一份），无需任何环境变量。
#    配置在别处 / 并排多实例时再显式指定：ASSETS_CONFIG_DIR="$PWD/apps/backend" pnpm dev:server（见 §3.2）

# 2) 前端 Web（终端 B）——浏览器里自动选 http 适配器（非 Tauri 环境）
pnpm dev:web                                  # http://localhost:1480
#    指向其它后端：NEXT_PUBLIC_API_BASE_URL=http://<host>:3001/api pnpm dev:web
#    也可以先启动再改：浏览器打开 http://localhost:1480/settings/server 填地址并保存（免重启）

# 3) 桌面壳（可选，终端 C）—— 同一份前端，走 HTTP 到内置的 127.0.0.1:3001
#    会通过 beforeDevCommand 自动启动 1480 的前端；不要同时运行 pnpm dev / pnpm dev:web
pnpm tauri-dev
```

首次启动会自动执行建表 / 迁移 / 种子数据（`crates/database/src/sql/*.sql`，`include_str!` 进二进制），
默认账号 `admin` / `admin123`。启动成功的关键日志：

```text
数据库初始化完成 → 已设置默认租户 schema → LLM Router 初始化完成
→ HTTP API 服务启动于 http://0.0.0.0:3001
```

冒烟（三条都应返回 200，第 2 条返回规则数组）：

```bash
curl -s -X POST http://127.0.0.1:3001/api/auth/login \
     -H 'Content-Type: application/json' -d '{"username":"admin","password":"admin123"}'
curl -s -H "Authorization: Bearer <token>" http://127.0.0.1:3001/api/numbering/rules
curl -s -o /dev/null -w '%{http_code}\n' http://127.0.0.1:1480/login
```

#### RDP 需要 Devolutions Gateway（拓扑 B，VNC 不需要）

RDP 目标按《远程桌面（RDP+VNC）实施方案》§9.3.3 的**拓扑 B** 接入：
浏览器 → 平台 `session_ws` → 平台 WS 客户端 → Devolutions Gateway `/jet/rdp` → 目标 3389。
三项配置写在 `apps/backend/.env.toml` 的 `[desktop]` 段（键名 → 环境变量见该文档 §10.4）：

```toml
[desktop]
# 网关的 HTTP/WS 口 + /jet/rdp（不是 8181 那个 TCP 口）；http:// 会自动按 ws:// 处理
gateway_url = "ws://127.0.0.1:7171/jet/rdp"
# 网关的 provisioner 私钥（与网关侧 PROVISIONER_PRIVATE_KEY_B64 同一把）；也可写内联 PEM（以 ----- 开头）
gateway_provisioner_key = "/etc/assets-deploy/gateway/provisioner.key"
gateway_token_ttl_secs = 60
```

改完必须**重启后端**（`OnceLock` 缓存）。自查口径：

| 现象 | 结论 |
|---|---|
| RDP 目标 `POST /api/ops/desktop/sessions` → **503**「RDP 需要 Devolutions Gateway（… 未配置）」 | 三项里缺了 `gateway_url` / `gateway_provisioner_key`，或私钥文件读不到 / 不是 RSA PEM（VNC 目标不受影响） |
| 开会话 **200** 拿到票据，但 WS 升级 **502**「连接 Devolutions Gateway 失败…」 | 平台连不上网关：网关没起、端口不通、`gateway_url` 不是 `/jet/rdp` 入口 |
| WS 101 之后浏览器报 `kind()=4/5` + `代理 HTTP 401`，网关日志 `bad token: failed to verify token signature using main provisioner key` | 私钥不是网关那把 provisioner 私钥（delegation / sub-provisioner 公钥均不可用，§9.3.3 G3） |

平台签的 RDP 关联令牌（RS256 ASSOCIATION JWT）**不进任何日志**，只随响应 `rdp_auth_token` 交给前端，由 IronRDP 放进 RDCleanPath PDU 的 `proxy_auth`。

停止：各终端 `Ctrl+C`；后台残留可 `pkill -f target/debug/assets-server`。

#### 端口占用与多实例

`pnpm dev:server` 报 `绑定 TCP 监听地址 0.0.0.0:3001 失败: 端口已被占用` 时，说明已有实例在跑
（常见于自己之前 `nohup`/`setsid` 起的、或 IDE 里没关掉的旧进程）：

```bash
pnpm dev:kill                         # 一键收掉本项目残留：assets-server(:3001) + next dev(:1480) + 卡锁的 cargo
ss -ltnp | grep -E ':(3001|1480)'     # 看占用进程与 pid
pkill -f target/debug/assets-server   # 只停后端残留实例
```

`pnpm dev:kill`（`script/dev-clean.cjs`）收尾会**同时复核 3001 与 1480 是否都已释放**；
后端端口按 `apps/backend/.env.toml` 的 `[api] port` 取（与 `bootstrap::config` 覆盖
`API_PORT` 的语义一致，取不到才回落 `API_PORT` 环境变量 → 3001），前端端口仍可用 `DEV_PORT` 覆盖。

启动器**只在绑定成功之后**才打印 `HTTP API 服务启动于 …`，看到该行即代表端口确实拿到了；
绑定失败时只有上面那条带排查命令的报错，不会再出现误导性的「启动于」日志。
**绑定失败的新进程也不再启动任何后台 worker**（SSH 主机监控 / SCADA 心跳判定 / 各类清理
全部排在 bind 成功之后才 spawn），抢端口失败的实例不会写库、不会对 SSH 目标建连。

想并排跑第二个实例：`API_PORT=3002 pnpm dev:server` **不生效**——`bootstrap::config` 读
`.env.toml` 时对每个键无条件 `set_var`，`[api] port = 3001` 会把环境变量盖回去。正确做法：

```bash
mkdir -p /tmp/assets-dev2 && cp apps/backend/.env.toml /tmp/assets-dev2/.env.toml
sed -i 's/^port = 3001/port = 3002/' /tmp/assets-dev2/.env.toml       # [api] port
sed -i 's/^worker_id = 1/worker_id = 2/' /tmp/assets-dev2/.env.toml   # [snowflake] 必须唯一
ASSETS_CONFIG_DIR=/tmp/assets-dev2 pnpm dev:server
```

⚠️ 两个实例连同一个库时 `[snowflake] worker_id` 必须不同，否则并发写会撞主键。
前端指向第二个实例：`NEXT_PUBLIC_API_BASE_URL=http://127.0.0.1:3002/api pnpm dev:web`。

#### 3.0.1 运行中切换后端地址（`/settings/server`）

不想重启前端 / 重新构建时，直接改地址即可（保存后整页重载生效）：

| 场景 | 操作 |
|---|---|
| Web / 桌面同进程调试 | 打开 `/settings/server` → 填 `http://192.168.1.10:3001` → 「测试连接」→「保存并重载」 |
| 桌面端首次启动连不上内置服务 | 首屏直接出现「先连接服务器」表单（Gate），填好即进系统 |
| 只想看当前连的是谁 | 同页「连接诊断」：`/healthz` 可达性、`db` 状态、往返延迟、`openapi` 版本、地址**来源** |
| 排查远程不可达 | 点「复制诊断信息」贴给运维（含 Origin / UA / 延迟 / 状态码） |

注意：
1. 保存会清掉本地 `auth_token` / `refresh_token` / 用户与租户缓存（跨服务器的令牌无意义），需要重新登录；
2. 非 `localhost` / `127.0.0.1` 的 `http://` 地址会先弹**二次确认**（令牌明文传输风险），确认后才保存；
3. `NEXT_PUBLIC_API_BASE_URL` / `window.__API_BASE__` / 同源反代属于**部署固定**地址，页面保存只覆盖当前浏览器；
4. 浏览器的 `fetch` 无法区分「端口不通 / DNS 失败 / 证书无效 / CORS 被拒」，诊断页统一显示「网络不可达 / CORS」，
   需结合服务端日志与 `curl -v http://<host>:3001/healthz` 进一步定位。

#### 3.0.2 启动即退出：`数据库初始化失败`（本质是配置没被加载）

典型日志（2026-11-16 修复前，`pnpm dev:server` 必现）：

```text
WARN  bootstrap::config: 未找到 .env TOML 配置文件，将使用环境变量与各模块默认值
WARN  database::postgres: 自动创建数据库失败: …password authentication failed for user "postgres"
ERROR assets_server: 数据库初始化失败，服务终止: Failed to create PostgreSQL pool: …
```

成因不在数据库：cargo 的 cwd 是 `apps/backend/src-tauri`，唯一配置在上一级 `apps/backend/.env.toml`，
而候选表当时没有 `../.env.toml` → 配置整体没加载 → PG 账号密码回落默认值 → 无头形态「失败即退出」。

现在候选表已包含 `../.env.toml`（§3.2），正常情况下启动日志里能看到：

```text
INFO bootstrap::config: 已加载 .env TOML 配置文件 config=../.env.toml
```

若仍失败，按启动日志里的两条新提示逐项核对：

| 检查 | 命令 / 判据 |
|---|---|
| 配置到底有没有加载 | `grep -a '已加载 .env TOML' <日志>`；无此行即配置没找到 |
| 强制指定配置目录 | `ASSETS_CONFIG_DIR="$PWD/apps/backend" pnpm dev:server` |
| 库是否存在 | `[postgres] database` 指定的库必须先建好（见本节第 0 步） |
| PG 是否可达 | `PGPASSWORD=123456 psql -h 127.0.0.1 -U postgres -c 'select 1'` |

> 失败时 `assets-server` 会额外打印一行 `排查顺序：① 是否加载 .env.toml（含当前 cwd）② PG 主机/端口/库名/密码 ③ 库是否已创建 ④ 服务端是否可达`，
> 以及所有尝试过的候选路径（`tried=…`），排查时可直接复制。

#### 3.0.3 启动约 30s 后退出：`pool timed out while waiting for an open connection`

典型日志（2026-11-30 实测：Windows + WSL 里的 PostgreSQL 18）：

```text
ERROR assets_server: 数据库初始化失败，服务终止: Failed to create PostgreSQL pool（主库 localhost:5432/ceshi15，min_connections=2，acquire_timeout=30s）: pool timed out while waiting for an open connection
```

同一时刻 PostgreSQL 日志里会出现一对 `SSL error: unexpected eof while reading` +
`could not receive data from client: Connection reset by peer`（与客户端报错只差几十毫秒，
是 sqlx 到达 deadline 后丢弃在途连接）。

成因是三个条件叠加：

1. Windows 上 `localhost` 优先解析为 IPv6 `::1`，而 WSL（或任何只监听 IPv4 的实例）在 `::1` 上是**黑洞**：
   每次建连要先白等约 21s 才回落到 `127.0.0.1`（实测 `psql -h localhost` 21.2s，`psql -h ::1` 直接 `10060` 超时）；
2. sqlx 0.9 的 `PoolOptions::connect_with` 按 `min_connections` **串行**建连，总预算就是 `acquire_timeout`
   （2 × 21s ≈ 42s > 默认 30s），超时即返回 `PoolTimedOut`；
3. 此前 `PostgresConfig::from_env()` 没读 `.env.toml` 的连接池参数，把 `connect_timeout` 调成 300 也**不生效**（永远走默认 30s）。

修复（2026-11-30 已内置）：

| 层面 | 措施 |
|---|---|
| 配置 | `[postgres] host = "127.0.0.1"`（不要用 `localhost`）；`connect_timeout` 保持 30s 左右 |
| 代码 | 主机名能解析出 IPv4 时自动用 `PgConnectOptions::hostaddr` 固定到 IPv4；IPv6-only 环境不改变原行为 |
| 代码 | `PG_MAX_CONNECTIONS / PG_MIN_CONNECTIONS / PG_CONNECT_TIMEOUT / PG_IDLE_TIMEOUT` 真正生效，配错直接报 `Invalid PG_…` |

自查命令：

```bash
# 1) localhost 的解析顺序（Windows）
powershell -c "Resolve-DnsName localhost | Select-Object Name,Type,IPAddress"
# 2) 用 IPv4 直连，确认服务端/账号/库没问题
PGPASSWORD=123456 psql -h 127.0.0.1 -U postgres -d postgres -c 'select 1'
# 3) 目标库是否存在（不存在时启动会自动建，需要 CREATEDB 权限）
PGPASSWORD=123456 psql -h 127.0.0.1 -U postgres -lqt | cut -d'|' -f1 | grep -w <database>
```

#### 3.0.4 运行期 panic：`Could not automatically determine the process-level CryptoProvider`

典型日志（`pnpm dev:server` 复现，2026-11-30）：

```text
thread 'tokio-rt-worker' panicked at rustls-0.23.40/src/crypto/mod.rs:249:14:
Could not automatically determine the process-level CryptoProvider from Rustls crate features.
Call CryptoProvider::install_default() before this point to select a provider manually,
or make sure exactly one of the 'aws-lc-rs' and 'ring' features is enabled.
```

成因：依赖图里 `ring` 与 `aws-lc-rs` **同时**被启用——`reqwest 0.13` 的 `rustls` feature 会启用
`rustls/aws-lc-rs`，而工作区又把 rustls 固定为 `ring`（sqlx / tonic / aws-smithy / kube /
bollard 同源）。rustls 无法自动判定默认 provider，于是**第一次构造 `reqwest::Client`**
（LLM 调用 / 文档解析 / sandbox / 更新检查）就在 worker 线程 panic。

修复（2026-11-30 已内置）：

| 层面 | 措施 |
|---|---|
| 依赖 | 工作区 `reqwest` 改用 `rustls-no-provider`；`jsonwebtoken` 改用 `rust_crypto`（JWT 只用 HS256）——`aws-lc-rs` 已从依赖图彻底移除，`aws-lc-sys` 不再需要 NASM/CMake |
| 代码 | 各入口第一行安装 ring provider：`assets-server` / `assets-gateway` / 桌面 `run()` 调 `utils::tls::install_rustls_crypto_provider()`；`agent-runner` 直接调 `rustls` |

自查：

```bash
# 应为空 —— 全仓已无任何 crate 依赖 aws-lc-rs（rustls 只剩 ring，JWT 走 rust_crypto）
cargo tree -i aws-lc-rs
```

### 3.1 生产 / 手动启动

```bash
# 开发
pnpm dev:server            # = cd apps/backend && cd src-tauri && cargo run -p server

# 生产（示例）
ASSETS_CONFIG_DIR=/etc/assets-platform \
API_BIND=127.0.0.1 \
API_PORT=3001 \
./assets-server
```

### 3.2 配置文件查找顺序

`assets-server` 依次尝试（命中第一个可读文件即停止）：

1. `$ASSETS_CONFIG_DIR/.env.toml`
2. `./.env.toml`（当前工作目录 / 部署目录）
3. `./src-tauri/.env.toml`
4. `../.env.toml`（**仓库开发布局**：cwd = `apps/backend/src-tauri` → `apps/backend/.env.toml`）
5. `apps/backend/.env.toml`（从仓库根启动时）
6. `/etc/assets-platform/.env.toml`

> 服务端**刻意不使用** `CARGO_MANIFEST_DIR`：编译期绝对路径在换机器 / 容器后必然失效。
> 桌面入口保持原有三条候选路径不变（含 `apps/backend/.env.toml`）。
>
> 第 4 条是 2026-11-16 补的：此前候选表只有 1/2/3/6，`pnpm dev:server`（cwd = `src-tauri`）
> 读不到上一级的 `apps/backend/.env.toml`，会静默回落默认值并在数据库认证处退出
> （详见 §3.0.2）。`[api] port` 等键由 `.env.toml` **无条件覆盖**同名环境变量，所以并排多实例
> 也必须靠换配置文件（或 `ASSETS_CONFIG_DIR`）而非 `API_PORT=…`。

文件格式见 `apps/backend/.env.example.toml`，`[section] key` 会映射为环境变量 `SECTION_KEY`
（例如 `[api] bind` → `API_BIND`）。也可以完全不写配置文件，直接用环境变量注入。

### 3.3 关键环境变量

| 变量 | 缺省 | 说明 |
| --- | --- | --- |
| `API_BIND` | `0.0.0.0` | HTTP 监听网卡地址。**生产建议 `127.0.0.1` + nginx 反代**；非回环地址会打印告警 |
| `API_PORT` | `3001` | HTTP 端口 |
| `API_DOCS_ENABLED` | `true` | 是否暴露 `/swagger-ui`、`/api-docs/openapi.json`；生产建议 `false` |
| `JWT_SECRET` | 代码内默认值 | **必须替换**，否则签名保护形同虚设 |
| `PG_HOST/PG_PORT/PG_DATABASE/PG_USERNAME/PG_PASSWORD` | `localhost/5432/assets_platform/postgres/postgres` | PostgreSQL（schema 多租户）。`PG_HOST` **建议写 `127.0.0.1`**（Windows 上 `localhost` 会先撞 `::1` 黑洞，见 §3.0.3） |
| `PG_MAX_CONNECTIONS` / `PG_MIN_CONNECTIONS` | `10` / `2` | 连接池上限 / 下限；建池时会串行建立 `min_connections` 条连接 |
| `PG_CONNECT_TIMEOUT` / `PG_IDLE_TIMEOUT` | `30` / `300` | 取连接总超时（秒，含重试，对应 sqlx `acquire_timeout`）/ 空闲连接回收时间（秒） |
| `PG_READ_HOSTS` | 空 | 只读从库，格式 `host:port:weight,...`（由 `[postgres] read_replicas` 自动生成） |
| `S3_ENDPOINT/S3_REGION/S3_ACCESS_KEY/S3_SECRET_KEY/S3_BUCKET/S3_PUBLIC_URL` | 无 | **缺少时 HTTP 服务启动即失败**（`S3Config::from_env` 报错） |
| `DOC_PARSER_ENABLED` | `true` | 是否拉起 Python 侧车；独立部署 doc-parser 时设为 `false` |
| `DOC_PARSER_BACKEND` | `remote` | `local` = 进程内 Rust 解析；`remote` = Python 侧车 |
| `OTEL_ENABLED` 等 | `true` / `localhost:4317` | 后端 OpenTelemetry 导出（`docker-compose.yml` 提供 collector）；前端变量见 §3.3.1 |

#### 3.3.1 前端（`apps/web`）OpenTelemetry

前端产物是 `next build` 的**静态导出**（`apps/web/dist`），`NEXT_PUBLIC_*` 会在构建时
**内联进 JS 文件**——改值必须重新构建，同一份产物也无法按环境切换端点。
因此前端 OTel 有两层配置，优先级：**运行期注入 > 构建期 env > 默认**。

| 变量 | 缺省 | 说明 |
| --- | --- | --- |
| `NEXT_PUBLIC_OTEL_ENABLED` | 代码默认开发 `true` / 生产 `false`；**`apps/web/.env.development` 显式设为 `false`** | 是否上报。多环境复用同一份产物时请改用下面的运行期注入 |
| `NEXT_PUBLIC_OTEL_EXPORTER_OTLP_ENDPOINT` | `http://localhost:4318` | OTLP/HTTP 端点，**不带** `/v1/traces` 后缀（末尾 `/` 会自动去掉） |
| `NEXT_PUBLIC_OTEL_SERVICE_NAME` | `assets-platform-web` | 写入 `service.name`，与后端 `assets-platform` 区分 |
| `NEXT_PUBLIC_OTEL_DEBUG` | `false` | 打印 OTel SDK 诊断日志（DEBUG 级），排查导出失败时临时开启 |
| `NEXT_PUBLIC_APP_VERSION` | `unknown` | 写入 `service.version` |

示例文件：`apps/web/.env.example`（复制为 `.env.local`）、`apps/web/.env.development`
（`next dev` 自动加载，**默认 `NEXT_PUBLIC_OTEL_ENABLED=false`**）。生产构建默认关闭，
开发也默认关闭：没起 collector 时浏览器每 5s（trace / log）/ 60s（metric）都会 POST
失败，控制台周期出现 `Fetch request encountered a network error`
（`@opentelemetry/core` 的 `loggingErrorHandler` → `diag.error` 输出）。
需要看链路时先 `docker compose up -d otel-collector`，再把 `.env.development` 里的
`NEXT_PUBLIC_OTEL_ENABLED` 改成 `true` 并重启 dev server。
即使误开：非 debug 模式也会用 `createQuietDiagLogger` 去重，只打印一条
`[OTel][error] …（collector 是否已启动？端点 …）`，不会刷屏。

**运行期注入（推荐生产）**：在 `index.html` 的 `<head>` 里内联一段脚本，静态产物即可跨环境复用：

```html
<script>
  window.__OTEL_CONFIG__ = {
    enabled: true,
    endpoint: 'https://otel.example.com:4318',
    serviceName: 'assets-platform-web'
  };
</script>
```

- 也支持注入 JSON 字符串（nginx `sub_filter` / envsubst 模板场景），`utils/telemetry.ts` 会 `JSON.parse`
- 只写 `endpoint` 不写 `enabled` 时，开关仍按 env / 默认策略决定
- ⚠️ collector 的 CORS 白名单必须包含页面来源（`otel-collector-config.yaml` 的
  `cors.allowed_origins`；`docker-compose.yml` 里用 `OTEL_CORS_EXTRA_ORIGINS` 追加一个域名）。
  漏配时浏览器会拦掉上报，且 **collector 日志里看不到任何请求**——表现为「前端提示已初始化但没有 trace」

### 3.4 运行期外部依赖

PostgreSQL（必需）、S3/MinIO（必需）、SurrealDB（知识库向量，按需）、
doc-parser（按需）、OTel Collector（可选）。

**沙箱为可选项（默认不启用）**：`[sandbox] mode = "in_process"`（缺省）时不需要 CubeSandbox 或 OpenShell gateway；
只有显式配置 `mode = "cube"` 或 `"openshell"` 时才引入对应服务
（详见 `docs/知识库模块/OpenShell沙箱Agent落地设计（Rust版）.md`）。

数据库建表 / 迁移 SQL 以 `include_str!` 编译进二进制（`crates/database/src/sql/*.sql`），
**部署机不需要额外的 SQL 文件**。

---

## 4. 验证清单

```bash
# 1. 服务起来了（非 404 即说明路由已挂载）
curl -i http://127.0.0.1:3001/api-docs/openapi.json      # API_DOCS_ENABLED=true 时
# 2. 登录拿 JWT
curl -s -X POST http://127.0.0.1:3001/api/auth/login \
     -H 'Content-Type: application/json' \
     -d '{"username":"admin","password":"admin123"}'
# 3. 带 token 调受保护接口
curl -s http://127.0.0.1:3001/api/users/me -H "Authorization: Bearer <token>"
# 4. 优雅退出：Ctrl+C / SIGTERM 应打印「收到关闭信号，HTTP 服务正在关闭...」
```

桌面侧回归（重构后必须跑）：

```bash
pnpm dev:backend     # 窗口正常打开、登录、资产列表、上传、切租户
```

前端 OTel 上报（改过 `utils/telemetry.ts` 或 collector 配置后跑）：

```bash
# 1) 起 collector（前端默认关闭上报；没起 collector 时不要开启，否则每 5s 刷失败请求）
docker compose up -d otel-collector
# 2) 打开开关：apps/web/.env.development 里 NEXT_PUBLIC_OTEL_ENABLED=true（改完重启 dev server）
pnpm dev:web
# 3) 浏览器打开 http://localhost:1480，Console 应出现：
#    [OTel] 初始化 OpenTelemetry，端点: http://localhost:4318
#    [OTel] OpenTelemetry 初始化完成
# 4) Network 里 /v1/traces、/v1/logs 回 200；collector 日志出现 resourceSpans
docker compose logs -f otel-collector
# 5) 反例 A：NEXT_PUBLIC_OTEL_ENABLED=false（仓库默认），Console 只有「已禁用」且无上报请求
# 6) 反例 B：开着开关但停掉 collector（docker compose stop otel-collector），
#    Console 只应出现一条 `[OTel][error] …（collector 是否已启动？端点 http://localhost:4318）`，
#    不再出现周期性 `Fetch request encountered a network error` JSON
```

---

## 5. 已知限制（M1 之后仍需处理，**不要直接暴露到公网**）

1. **多租户并发串数据（P0-2）**：`GLOBAL_SCHEMA` 是进程级单例，HTTP 鉴权中间件每个请求都会覆盖它
   （`crates/api/src/auth.rs`）。桌面单用户场景可用，**Web 多用户场景必须先做 schema `task_local` 化**。
2. **上传 / SSE 未鉴权（P0-1）**：`/api/upload/*` 与 `/api/chat/stream` 在 `auth_middleware` 之外，
   `created_by` 硬编码为 `1`；前端 `HttpUploadAdapter` 与 `useChatStream` 也未带 `Authorization` 头。
3. **CORS / CSP / JWT 默认密钥（P0-3）**：`CorsLayer` 为 `Any`，需收敛白名单。
4. **HTTP 路由未覆盖全部功能（缺 42 条）**：`TAURI_ONLY_COMMANDS` 登记 32 条，另有 20 条
   **既无映射也不在名单**（工作流 10 + 沙箱 10），Web 端访问工作流会直接报「未找到命令」。
   反向还有 10 条映射无对应 Tauri 命令（API Key 4、OAuth 客户端 4、`logout`、`refresh_token`），
   即**桌面 invoke 模式下这些功能当前不可用**。清单见 `docs/桌面与Web全HTTP改造清单.md` §1。
5. **前端 API 基址是构建期常量**：`httpAdapter.ts:36` / `uploadService.ts:190,353` / `useChatStream.ts:39`
   硬编码 `http://127.0.0.1:3001`，浏览器访问远程部署时必须改造成运行时推导（`utils/apiBase.ts`）。
6. **静态资源无托管方**：`crates/server` 不托管 SPA（全仓库无 `ServeDir`），Web 版必须由 nginx 提供
   `apps/web/dist` 与 `/api` 反代，SSE 需 `proxy_buffering off`。
7. **`jsonwebtoken` 11 的 aud 校验导致 HTTP 全站 401（已修复）**：签发侧自 Phase 3 起固定写
   `iss` / `aud`，而 `crates/api/src/auth.rs::verify_token` 用的是 `Validation::default()`
   （`validate_aud = true` 且 `aud = None`）。`jsonwebtoken` 11 在「令牌带 `aud` 而校验未设 audience」时
   直接返回 `InvalidAudience`，表现为**登录成功、随后每个受保护接口都 401「无效的认证令牌」**——
   桌面 invoke 不经过该校验，所以此前只在 Web/HTTP 形态暴露。
   修复：新增 `jwt_validation()`，用 `set_audience` / `set_issuer` 与签发侧共用
   `service::user_service::jwt_audience()` / `jwt_issuer()`；历史无 `aud` 令牌仍宽容放行，
   `JWT_STRICT_ISS_AUD` 语义不变。回归用例见 `auth.rs` 的 `tests::token_with_audience_passes_verification`。


---

## 6. 与桌面形态的隔离原则

- 桌面命令层（123 个 `#[tauri::command]`）与 HTTP 路由层（`crates/api`）共用 `crates/service`，
  新增业务逻辑只写在 service 层，两边都只做「参数转换 + 错误映射」。
- `bootstrap` 只放**与 UI 框架无关**的初始化；Tauri 专属部分（Builder / 插件 / `manage` / `invoke_handler`）
  留在 `src/lib.rs`。
- **过渡期**（当前）：桌面形态下 HTTP 服务仍会启动（上传分片、SSE 依赖它）；若只想跑桌面、不开放任何端口，
  可设 `API_BIND=127.0.0.1` 收敛到本机。
- **终态（T2 全 HTTP）**：桌面退化为纯 WebView 壳，**不再启动任何 HTTP 服务、不连本地数据库、不拉 doc-parser**，
  数据一律来自用户配置的远端地址（`apps/web/src/utils/apiBase.ts`）。删改清单见
  `docs/桌面与Web全HTTP改造清单.md` §3、§5。


---

## 7. 后续里程碑

| 阶段 | 内容 | 桌面影响 |
| --- | --- | --- |
| **M2** | 补齐 42 条 HTTP 路由（`crates/api/*_routes.rs`）+ `ROUTE_PERMS` + `sys_menu` + 前端映射 | 无（桌面/Web 同时受益） |
| **M3** | `GET /livez` + 版本接口 + CORS 白名单（api 与 gateway）；上传/SSE 纳入鉴权 + token 透传 | 需回归登录/切租户/上传 |
| **M4** | 前端 `utils/apiBase.ts` + `ServerConfigGate` + `settings/server` 诊断页；删除 tauri/http 双适配器 | 桌面开始需要配置服务器地址 |
| **M5** | 桌面瘦身（T2）：删除内嵌 axum / DB / LLM / doc-parser / 154 个 invoke 命令 | **与 M4 同版本发布** |
| **M6** | 部署交付物（nginx / Dockerfile / compose / MinIO CORS / systemd / env 拆分）+ `GLOBAL_SCHEMA` → `task_local` fail-closed | 需回归 |

施工级清单（逐条路由、逐文件删改、验收用例）见 **`docs/桌面与Web全HTTP改造清单.md`**。


详细缺陷条目与验收标准见 `docs/架构问题与缺陷分析及整改排期.md`（P0-1 ~ P0-4、B0-1 ~ B0-3）。
