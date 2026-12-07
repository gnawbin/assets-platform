# SSH 主机监控实施方案（内存 / 磁盘 / 系统 / 进程 + 历史趋势）

> 关联文档：`SSH终端实施方案.md`（传输 / 凭证 / 权限口径）、`../运维采集模块/运维采集模块实施方案.md`（分层与只读纪律）
> 落地形态：在 `assets-platform` 上增量扩展，**不改** `ops_ssh_target` / `ops_ssh_session` 现有列
> 状态：方案已定稿（待实施） · 更新日期：2026-12-07

## 0. 目标与范围

新增独立页 `/ops/monitor`：左侧主机列表（复用 `getSshTargets`），右侧「实时」「趋势」两栏。

- 系统：发行版 / 内核 / 架构 / 主机名 / 运行时长 / 负载（1·5·15）
- 内存：Total / Used / Available / Buffers / Cached + Swap（含使用率）
- 磁盘：按挂载点 total / used / available / 使用率
- 进程：Top N（默认 15，按 CPU，另可看按内存）
- 历史：采样落库，趋势折线（mem% / disk% / load1）

纪律：只读；固定命令白名单，不做用户输入拼接（防注入）；凭证不出 service；日志正文不进 tracing；HTTP-only，不新增 Tauri 命令。

## 1. 现状与缺口（代码实测）

| 层 | 现状 | 证据 |
| --- | --- | --- |
| SSH 传输层 | 只有 `probe`（握手取指纹）与 `open`（PTY 交互流），无一次性命令执行 | `crates/remote-shell/src/lib.rs`、`imp.rs` |
| SSH 业务层 | 主机 CRUD、凭证解密、`spec_from_row`/`auth_from_row`、会话 hub、审计、回收 | `crates/service/src/ssh_service.rs` |
| SSH 路由层 | 10 条 REST + 1 条 WS | `crates/api/src/ssh_routes.rs`、`api/src/lib.rs` |
| 权限 | `ssh:target:*` / `ssh:session:*` | `crates/api/src/authz.rs:399-412` |
| 前端 | `/ops/terminal` 页 + `sshService.ts` + `httpAdapter.ts` 映射 | `apps/web/src/**` |
| 主机资源监控 | 完全没有 | 全仓检索无对应实现 |

关键可行性：russh 0.65 客户端 `Channel::exec(want_reply, command)` 存在（`russh-0.65.2/src/client/mod.rs:237`）；打开 session channel 后 `exec`，循环 `wait()` 收 `Data`(stdout) / `ExtendedData{ext=1}`(stderr) / `ExitStatus`。

## 2. 数据模型（历史落库）

改动文件：`crates/database/src/sql/terminal_module_migration.sql`（**追加**；由 `migrate_tenant_terminal_tables` 在 `init_tenant_tables`(900 行) 与启动步骤 11.3(1329 行) 对全部租户幂等执行，**无需改 `postgres.rs`**）。

```sql
CREATE TABLE IF NOT EXISTS {schema}.ops_ssh_monitor_sample (
    id BIGINT PRIMARY KEY,
    target_id BIGINT NOT NULL,           -- 软引用 ops_ssh_target.id（不建外键）
    collected_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    ok SMALLINT NOT NULL DEFAULT 1,
    error TEXT,
    hostname VARCHAR(255), os_name VARCHAR(128), os_version VARCHAR(128),
    kernel VARCHAR(128), arch VARCHAR(32),
    uptime_secs BIGINT, load1 REAL, load5 REAL, load15 REAL,
    mem_total_bytes BIGINT, mem_used_bytes BIGINT, mem_available_bytes BIGINT,
    mem_used_percent REAL, swap_total_bytes BIGINT, swap_used_bytes BIGINT,
    disk_total_bytes BIGINT, disk_used_bytes BIGINT, disk_used_percent REAL,
    disk_mounts TEXT,                    -- 各挂载点明细（JSON 数组字符串）
    process_count INTEGER, top_processes TEXT,
    latency_ms INTEGER
);
CREATE INDEX IF NOT EXISTS idx_ops_ssh_monitor_sample_target
    ON {schema}.ops_ssh_monitor_sample(target_id, collected_at DESC);
```

模型：`crates/database/src/models.rs` 追加 `OpsSshMonitorSample`（`FromRow`；`BIGINT` 主键沿用 `i64_to_string`；`disk_mounts`/`top_processes` 用 `String`（JSON 文本，sqlx 未启用 `json` feature）；`collected_at: DateTime<Utc>`）。明细用 JSON 文本，趋势只读标量列，避免列数爆炸且查询快。

## 3. 传输层：remote-shell 增加 exec

文件：`crates/remote-shell/src/spec.rs`、`imp.rs`、`lib.rs`。

- `spec.rs`（无 russh 类型，关 feature 也能编译）：新增 `ExecOutput { stdout, stderr, exit_status, truncated }` 与 `MAX_EXEC_BYTES = 1 MiB`。
- `imp.rs` 新增 `exec(spec, command)`：复用私有 `connect()` + `authenticate()` → `channel_open_session()` → `channel.exec(true, command)` → 循环 `wait()` 收流，超上限置 `truncated` 并结束 → `disconnect()`。
- `lib.rs` 双写 `pub async fn exec(...)`（ssh feature 开→`imp::exec`；关→`SshError::Disabled`），并 `pub use` `ExecOutput`/`MAX_EXEC_BYTES`。
- 单测：退出码解析、字节截断、feature 关返回 Disabled。**不改动** `open()`/`probe()`。

## 4. 监控 Service：ssh_monitor_service.rs（新建）

导出：`service/src/lib.rs` 加 `pub mod ssh_monitor_service;`。
复用凭证：把 `ssh_service.rs` 的 `load_target_row`/`auth_from_row`/`spec_from_row` 提为 `pub(crate)`（`verify_host_key = row.strict_host_key_check != 0`，与 `open_session` 同口径）。

采集脚本（固定常量，一次连接一条脚本，标记分节；某段缺失仅该段降级）：

```
echo '@@@SYS@@@'; uname -s; uname -r; uname -m; uname -n
echo '@@@OS@@@'; cat /etc/os-release 2>/dev/null || cat /usr/lib/os-release 2>/dev/null
echo '@@@UPTIME@@@'; cat /proc/uptime 2>/dev/null
echo '@@@LOAD@@@'; cat /proc/loadavg 2>/dev/null
echo '@@@CPUSTAT@@@'; cat /proc/stat 2>/dev/null | grep '^cpu '   # 可选：二次采样算 CPU%
echo '@@@MEM@@@'; cat /proc/meminfo 2>/dev/null || free -k
echo '@@@DISK@@@'; df -kP 2>/dev/null
echo '@@@PROC@@@'; ps -eo pid,ppid,user,pcpu,pmem,rss,stat,comm --sort=-pcpu 2>/dev/null | head -n 51
echo '@@@END@@@'
```

纯解析函数（全单测）：`parse_os_release` / `parse_uname` / `parse_uptime` / `parse_meminfo` / `parse_df`（过滤 tmpfs/devtmpfs/overlay 等伪文件系统）/ `parse_ps`（Top N）/ `parse_proc_stat_delta`。单位统一换算 bytes / % / 秒，前端不二次计算。

视图类型（`Serialize + ToSchema`）：`SshMonitorOverview`、`SshSystemInfo`、`SshMemoryInfo`、`SshDiskMount`、`SshProcessRow`、`SshMonitorSamplePoint`。

公开函数：
- `collect_overview(target_id)`：执行脚本→解析；`tokio::time::timeout(spec.timeout()+margin)` 包裹。
- `collect_and_store(target_id)`：采集后写一行 `ops_ssh_monitor_sample`（`id = utils::snowflake::next_id()`）。
- `history(target_id, minutes, limit)`：按 `collected_at DESC` 取区间并反转为升序。
- `spawn_monitor_worker()`：`AtomicBool` 守卫；按 `SSH_MONITOR_COLLECT_INTERVAL_SECS`（默认 300，0=关）循环：枚举租户 `SELECT schema_name FROM public.sys_tenant WHERE enable=true AND schema_name IS NOT NULL` → `database::with_schema(schema, ...)` 遍历该租户 enabled 的 ssh 主机 → `collect_and_store`；顺带清理 `SSH_MONITOR_RETENTION_DAYS`（默认 7）前样本。
- 错误枚举 `SshMonitorError { NotFound / BadRequest / Timeout / Upstream / Internal }`（对齐 `ContainerProbeError`）。

说明：后台 worker 与 SSH 会话同受单实例约束（`SSH终端实施方案.md` §10.1）；多实例会重复采集。MVP 亦可只保留「前台轮询落库（每目标最小采样间隔 30s 节流）」，worker 作可选增强 —— 两者写同一张表，趋势读取一致。

## 5. API 路由 + 权限

文件：`crates/api/src/ssh_routes.rs`（新增 handler）、`crates/api/src/lib.rs`（注册到 `protected_routes`）、`crates/api/src/authz.rs`（`ROUTE_PERMS`）。

| 方法 | 路径 | 命令名 | 权限点 |
| --- | --- | --- | --- |
| GET | `/api/ops/ssh/targets`（复用） | `get_ssh_targets` | `ssh:target:list` |
| GET | `/api/ops/ssh/targets/{id}/monitor` | `get_ssh_monitor_overview`（实时 + 节流落库） | `ssh:monitor:view` |
| GET | `/api/ops/ssh/targets/{id}/monitor/history` | `get_ssh_monitor_history` | `ssh:monitor:view` |
| POST | `/api/ops/ssh/targets/{id}/monitor/collect` | `collect_ssh_monitor_now` | `ssh:monitor:collect` |

错误映射：`Timeout→504`、`NotFound→404`、`BadRequest→400`（连接/认证失败归 400，与 SSH 现网一致）。`utoipa` 文档同步（`apidoc` 计数变化）。

## 6. 菜单 / 按钮 / 图标种子

文件：`crates/database/src/sql/public_initial_data.sql`（幂等 `SELECT ... WHERE NOT EXISTS`）。

- 菜单 **id 64**：`/ops/monitor`、component `/ops/monitor/page`、图标 `IconActivity`、`perms=ssh:monitor:view`、`command_name=get_ssh_monitor_overview`、`http GET /api/ops/ssh/targets`、order 5（父 7）。
- 按钮（避开已占用的 174-180 / 240-243）：**181 查看监控 / 182 查看趋势**（均 `ssh:monitor:view`）、**183 立即采集**（`ssh:monitor:collect`）。
- 前端 `apps/web/src/components/Sidebar.tsx` 的 `ICON_MAP` 增 `IconActivity`。

## 7. 前端

| 文件 | 改动 |
| --- | --- |
| `apps/web/src/services/sshService.ts` | 类型 + `getSshMonitorOverview` / `getSshMonitorHistory` / `collectSshMonitorNow` |
| `apps/web/src/utils/adapters/httpAdapter.ts` | `COMMAND_ROUTE_MAP` 追加 3 条（`{id}` 与 service 参数名一致） |
| `apps/web/src/hooks/useSshMonitor.ts` | 实时轮询（默认 15s，可关）+ 历史拉取 + 手动刷新 |
| `apps/web/src/components/Ops/SshMonitorPanel.tsx` | 实时卡片（系统 / 内存 Progress / 磁盘多挂载 Progress / 进程 Table，风格照 `ContainerStatsPanel`） |
| `apps/web/src/components/Ops/SshMonitorTrend.tsx` | `@mantine/charts` 的 `LineChart` 画 mem% / disk% / load1，范围 1h/6h/24h/7d |
| `apps/web/src/app/ops/monitor/page.tsx` | 新建页：左主机列表 + 右 Tabs（实时 / 趋势） |
| 测试 | `sshService.test.ts`、`httpAdapter.test.ts` 增命令→路由契约 |

图表现成：`@mantine/charts`（^9.8.1，recharts）已在 `apps/web/package.json`，无需新依赖。

## 8. 装配点清单

| 层 | 文件 | 改动 |
| --- | --- | --- |
| 传输 | `crates/remote-shell/src/{spec,imp,lib}.rs` | 新增 `exec` |
| 数据 | `crates/database/src/sql/terminal_module_migration.sql` | 追加 `ops_ssh_monitor_sample` |
| 数据 | `crates/database/src/models.rs` | `OpsSshMonitorSample` |
| 服务 | `crates/service/src/ssh_monitor_service.rs`（新）+ `lib.rs` | 采集/解析/落库/趋势/worker |
| 服务 | `crates/service/src/ssh_service.rs` | 三个辅助函数提 `pub(crate)` |
| API | `crates/api/src/ssh_routes.rs`、`lib.rs`、`authz.rs` | 3 条路由 + 权限点 + 注册 |
| API | `crates/api/src/lib.rs` | 启动 `ssh_monitor_service::spawn_monitor_worker()` |
| 种子 | `crates/database/src/sql/public_initial_data.sql` | 菜单 64 + 按钮 174/175 |
| 前端 | `sshService.ts` / `httpAdapter.ts` / `useSshMonitor.ts` / `SshMonitor*.tsx` / `app/ops/monitor/page.tsx` / `Sidebar.tsx` | 页面 + 映射 + 图标 |

## 9. 环境变量

| 变量 | 默认 | 作用 |
| --- | --- | --- |
| `SSH_MONITOR_COLLECT_INTERVAL_SECS` | 300 | 后台采集间隔（0=关闭后台，仅前台轮询落库） |
| `SSH_MONITOR_RETENTION_DAYS` | 7 | 样本保留天数 |
| `SSH_MONITOR_POLL_SECS` | 15 | 前端默认轮询间隔 |

## 10. 测试与验收（DoD）

- `cargo test -p remote-shell`（exec 单测）
- `cargo test -p service ssh`（os-release / meminfo / df / ps 解析、截断降级、CPU delta）
- `cargo test -p api ssh`、`cargo test -p api authz`、`cargo test -p apidoc`
- `cargo check -p api -p server -p bootstrap`
- `pnpm --filter web exec tsc --noEmit` + `pnpm --filter web test -- sshService httpAdapter`
- 手工冒烟：对本机 sshd `127.0.0.1:22` 采集，对照 `uname -a` / `free -m` / `df -h` / `top`；`/ops/monitor` 折线随时间增长；多租户各建表成功、重启幂等。

## 11. 风险与权衡

1. 后台多实例重复采集：与 SSH 会话单实例约束同源；建议单实例/sticky，或 `SSH_MONITOR_COLLECT_INTERVAL_SECS=0` 只走前台轮询落库。
2. ps/df 可移植性：以 Linux procps 为主、`ps aux`/`free -k` 兜底；极简镜像缺列时该段进 warnings 而非整体失败。
3. 存储增长：保留天数清理 + 索引；量大再改按天分区。
4. CPU%：需两次 `/proc/stat` 采样（+1s）；不想慢则用 load1 表征。

## 12. 分阶段落地

- T1 传输层 `exec` + 单测 → `cargo test -p remote-shell`
- T2 新表 + 模型 + 迁移（幂等验证）
- T3 `ssh_monitor_service`：采集 + 解析 + 单测 → `cargo test -p service ssh`
- T4 API 3 路由 + 权限 + 注册 → `cargo test -p api ssh authz apidoc`
- T5 种子菜单 64 + 按钮 + Sidebar 图标
- T6 前端 service / mapping / hook / 面板 / 趋势页 + 测试 → `tsc --noEmit` + jest
- T7 后台 worker + 保留期清理 + 环境变量
- T8 端到端冒烟 + 文档更新

## 13. 变更记录

| 日期 | 内容 |
| --- | --- |
| 2026-12-07 | 方案定稿：新表 ops_ssh_monitor_sample、remote-shell::exec、ssh_monitor_service、3 条 API、菜单 64、独立页 /ops/monitor、历史趋势、后台 worker |
| 2026-12-07 | **实施完成（T1–T7）**：`remote-shell::exec`（`ExecOutput`/`MAX_EXEC_BYTES`，兼容 ssh feature 开关）；`terminal_module_migration.sql` 追加 `ops_ssh_monitor_sample`（明细列 TEXT）；`models.rs` 加 `OpsSshMonitorSample`；`ssh_monitor_service`（分节解析 + 落库 + 趋势 + 多租户 worker）；`ssh_routes` 3 条路由 + `authz::ROUTE_PERMS` + `spawn_monitor_worker()`；`apidoc` 登记；种子菜单 64 + 按钮 181–183 + Sidebar `IconActivity`；前端 `sshService`/`httpAdapter`/`useSshMonitor`/`SshMonitorPanel`/`SshMonitorTrend`/`app/ops/monitor`。验证：`cargo check -p remote-shell`(无 ssh feature) EXIT 0、`cargo check -p database` Finished；`jest sshService httpAdapter` 2 suites / 38 用例全绿。**注**：本机未安装 MSVC C++ 工具链（无 link.exe），含 `russh` 的 service/api 端到端 `cargo check` 无法在本机执行，需在具备 MSVC 的机器上跑 `cargo check -p service -p api` 与 `cargo test -p service ssh` 复核。 |