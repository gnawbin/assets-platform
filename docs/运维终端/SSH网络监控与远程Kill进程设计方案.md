# SSH 网络监控 与 远程 kill 进程 设计方案

> 关联文档：`SSH主机监控实施方案.md`、`SSH终端实施方案.md`

## 0. 决策默认（评审采纳，可在实施中调整）

| 决策点 | 默认 |
| --- | --- |
| 网络指标 | 网卡(ip/状态/MAC/MTU) + 流量(rx/tx 字节·速率) + Top 连接 + 监听端口 + TCP 重传 |
| 网络趋势 | 落库 net_rx_bytes/net_tx_bytes 两个标量，history 一并返回 |
| kill 放行粒度 | 环境全局开关 + 按主机 ops_ssh_target.allow_process_kill（默认 0） |
| 是否允许 -9 | 允许但需二次确认 + 环境 SSH_PROCESS_KILL_ALLOW_KILL9（默认 false） |
| 可杀范围 | 拒绝 pid<=1、黑名单(systemd/init/sshd/kthreadd 等)、sshd 会话保护 |
| 审计落点 | 复用 sys_oper_log |

## 1. 网络监控（只读）

在 `ssh_monitor_service` 的固定采集脚本追加 NET 分节（只读、常量、无用户输入）：

```
echo '@@@NETADDR@@@'; ip -o addr 2>/dev/null || ip addr 2>/dev/null || ifconfig 2>/dev/null
echo '@@@NETDEV@@@'; cat /proc/net/dev 2>/dev/null
echo '@@@NETCONN@@@'; (ss -tunap 2>/dev/null || netstat -tunap 2>/dev/null) | head -n 41
echo '@@@NETSNMP@@@'; cat /proc/net/snmp 2>/dev/null
```

纯解析：parse_net_addrs / parse_net_dev / parse_net_conn / parse_net_snmp。

视图（SshMonitorOverview 增 network: SshNetInfo）：
- SshNetInterface { name, up, ip, mac, mtu }
- SshNetTraffic { name, rx_bytes, tx_bytes, rx_pkts, tx_pkts, rx_errs, tx_errs }
- SshNetConn { proto, local, remote, state, pid, process }
- SshNetInfo { interfaces[], traffic[], conns[], listen_count, tcp_retrans }

落库（terminal_module_migration.sql 幂等 ADD COLUMN IF NOT EXISTS，明细 TEXT 存 JSON）：
net_rx_bytes BIGINT / net_tx_bytes BIGINT / net_conn_count INTEGER / net_listen_count INTEGER / net_json TEXT。

API：复用 GET /api/ops/ssh/targets/{id}/monitor（返回体带 network）；history 增 net_rx_bytes/net_tx_bytes。
前端：SshMonitorPanel 增「网络」卡片（网卡 + 流量 + Top 连接表）。
权限：沿用 ssh:monitor:view。

## 2. 远程 kill 进程（写操作，默认关闭）

三重开关：环境 SSH_PROCESS_KILL_ENABLED(默认 false) + 主机 allow_process_kill + 权限点 ssh:process:kill。

接口：
POST /api/ops/ssh/targets/{id}/processes/{pid}/kill
body 字段：signal = TERM | KILL；confirm = bool

防注入：pid 仅 u32 校验(拒绝 0)，信号仅枚举；命令模板固定 kill -TERM/-KILL <pid>，绝不拼接用户字符串。

护栏（服务层顺序校验）：① pid<=1 拒绝；② comm 命中黑名单拒绝(可配 SSH_PROCESS_KILL_DENYLIST)；③ 拒绝 kill 承载的 sshd 及父链；④ KILL 需 confirm=true 且 SSH_PROCESS_KILL_ALLOW_KILL9=true；⑤ 可选只允许上次采集快照出现过的 pid（环境开关，默认关）。

审计：写 sys_oper_log（operator/target/host/pid/comm/signal/result/client_ip/ts）。

数据：ops_ssh_target 增 allow_process_kill SMALLINT NOT NULL DEFAULT 0（幂等 ADD COLUMN）。

权限/路由：authz ROUTE_PERMS 增 (POST,/api/ops/ssh/targets/{id}/processes/{pid}/kill,ssh:process:kill)；SERVICE_FORBIDDEN_ROUTES 登记（kill 需 UserContext 审计，服务身份禁止）。
菜单：按钮 184「强制结束进程」，parent=64。
前端：Top 进程表每行 Kill 按钮（受 allow_process_kill + 权限控制），确认弹窗（默认 TERM，-9 二次勾选）。

## 3. 变更文件清单

| 层 | 文件 | 变更 |
| --- | --- | --- |
| 迁移 | database/sql/terminal_module_migration.sql | 追加样本网络列 + ops_ssh_target.allow_process_kill |
| 模型 | database/src/models.rs | OpsSshMonitorSample 增网络列；OpsSshTarget 增 allow_process_kill |
| 传输 | remote-shell | 复用 exec（无需改） |
| 服务 | service/src/ssh_monitor_service.rs | NET 分节解析 + 视图 + 落库 + kill_process() |
| 服务 | service/src/ssh_service.rs | 目标视图/写入透出 allow_process_kill（如需要） |
| API | api/src/ssh_routes.rs | kill 路由 + monitor 返回 network |
| API | api/src/lib.rs / authz.rs / apidoc | 注册 + 权限 + 文档 |
| 种子 | database/sql/public_initial_data.sql | 按钮 184 |
| 前端 | hooks/useSshMonitor.ts、sshService.ts、httpAdapter.ts、SshMonitorPanel.tsx | 网络卡片 + kill 动作 + 命令映射 |

## 4. 测试与验收

- cargo check -p service -p api -p apidoc 全绿
- service 单测：parse_net_dev / parse_net_conn / kill 校验（pid 非法、黑名单、-9 需开关）
- 前端 jest：sshService/httpAdapter 增 kill 命令路由契约
- 手工：网络卡片显示网卡/流量/连接；kill 非关键进程成功、kill pid=1/sshd 被拒、-9 无开关被拒

## 5. 风险

- kill 误杀导致失联：黑名单 + pid<=1 拒绝 + KILL 二次确认 + 默认关闭 + 全审计。
- ss -p 需权限：非 root 拿不到进程名，降级展示。
- 后台 worker 与前台落库并发：沿用现有节流（每目标 30s）。

## 6. 分阶段

- 阶段1：网络只读（脚本+解析+视图+列+前端网络卡）——低风险。
- 阶段2：kill 最小闭环（环境开关+主机开关+权限点+审计+黑名单+TERM）。
- 阶段3：kill 增强（-9 二次确认+快照 PID 白名单+前端完善）。

## 7. 变更记录

| 日期 | 内容 |
| --- | --- |
| 2026-12-07 | **实施（阶段1 网络 + 阶段2 kill 最小闭环）**：后端 `ssh_monitor_service` 采集脚本增 NET 分节 + `parse_net_dev/parse_net_snmp/parse_net_conn/parse_net_addrs/build_network`，视图 `SshNetInfo`，落库 `net_rx_bytes/net_tx_bytes/net_conn_count/net_listen_count/net_json`，`history` 增 net_rx/net_tx；`kill_process()`（环境开关 `SSH_PROCESS_KILL_ENABLED` + 权限 `ssh:process:kill` + comm 黑名单 + `pid<=1` 拒绝 + 默认 TERM、KILL 需 `SSH_PROCESS_KILL_ALLOW_KILL9`+confirm，固定命令模板 + 数字 pid 防注入）。API `POST /api/ops/ssh/targets/{id}/processes/{pid}/kill` + `authz` 权限点 + `SERVICE_FORBIDDEN_ROUTES` + `apidoc` + 按钮 184；前端 `killSshProcess` + 映射 + 面板网络卡片/kill 按钮/确认弹窗；迁移幂等 ALTER（网络列 + `ops_ssh_target.allow_process_kill`）。验证：`cargo check -p service -p api -p apidoc` EXIT 0；`jest sshService httpAdapter` 2 suites / 39 用例全绿。 |
| 2026-12-07 | 阶段2 说明：`allow_process_kill` 列已建表但**暂未在代码中强制**（当前放行 = 环境开关 + 权限点 + 黑名单）；按主机放行、`sys_oper_log` 审计落库、-9 快照 PID 白名单留待**阶段3**。 |