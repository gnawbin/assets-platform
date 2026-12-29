# SCADA 组态模块实施规划（V1.0）

> 状态：执行中 · 更新日期：2026-12-15
> 关联文档：
> - [SCADA 组态与源设备接入设计方案](./SCADA组态与源设备接入设计方案.md)
> - [数据库表结构对齐与同步契约](./EdgeCtrl对接/数据库表结构对齐与同步契约.md)
> - [EdgeCtrl SQLite 对齐版基线](./EdgeCtrl对接/edgectrl_schema.sql)
> - [EdgeCtrl 可选 gRPC 契约](./EdgeCtrl对接/edgectrl.proto)

---

## 1. 目标与边界

**目标**：在 assets-platform 内交付独立的 SCADA 组态模块：
- 平台侧基础数据录入（逻辑通道 → 设备 → 点位）与 OPC UA 地址空间展示/管理代理；
- 平台侧编排定义（Meta2d 画布 + 结构化属性面板 + Graph↔IR 编译）、发布、执行记录查看；
- 实时数据展示（点位/树状结构/WS/轮询降级/告警）；
- 控制闸门与审计（`scada_command_log`）、编排执行镜像与写步骤审计。

**明确不做**（由 EdgeCtrl 承担）：
- 现场协议采集（Modbus/RTU/CAN/EtherCAT/OPC UA 现场驱动）；平台 `simulator` 仅开发/演示开关，默认关闭；
- OPC UA Server；`opcua_node`/`tag_mapping` 由 EdgeCtrl 本地权威，平台只代理与展示；
- 编排执行引擎（平台只定义、EdgeCtrl 解析执行）；
- MQTT；仅 HTTP 基线，大数据量可选 gRPC（默认关闭、HTTP 回退）。

**模块归属**：SCADA 为独立模块（`/scada/**`、`components/scada/**`、`scada_*` 表、`scada:*` 权限）；编排为其子模块，复用 `components/scada/ScadaCanvas` + `@meta2d/core@2.0.1`，不依赖 `workflow`/BPMN。

---

## 2. 已锁定关键决策

| 项 | 定稿 |
|---|---|
| 数据真源 | 平台是通道/设备/点位/编排定义唯一真源；EdgeCtrl 为投影 + 运行时 |
| 表结构 | 平台 `scada_channel/device/point/edge/orchestration*/edge_sync_log/edge_ingest_batch/edge_alarm/edge_opcua_backup`；EdgeCtrl `device/device_tag` 增列、`config_snapshot` 内嵌编排、`orch_task*`、`push_state`、`orch_trigger_state`；`opcua_node/tag_mapping` 本地权威 |
| 配置同步 | `config/apply` 全量快照 + 分段 checksum + 局部重载 + 幂等/409/回滚；平台 `scada_edge_sync_log.snapshot_json` |
| 数据推送 | EdgeCtrl → 平台仅 HTTP `POST /api/scada/edges/ingest/batch`（心跳/points/alarms/orchestration_tasks）；API Key 租户级 `scada:edge:ingest` |
| OPC UA | Server 与树在 EdgeCtrl；平台代理节点/映射 CRUD（`revision` 乐观锁）与树查询；树短时缓存 + 值走推送；保留远程浏览，HTTP 分页基线 + 可选 gRPC |
| 编排 | v1 线性+条件先上线（Phase 2/3），Phase 4 升级 v2 并行/DAG；Meta2d 画布 + `graph_json`（仅平台）+ `definition_json`（IR 下发）；触发 `manual/interval/point_condition`；独立写权限 `scada:orchestration:write` |
| 安全 | 双向 HTTPS + `tls_verify=1`；token/凭证 AES-256-GCM 密文；日志脱敏；写步骤 `allow_write` + Edge 二级校验 |
| 规模与保留 | 单 Edge 设备 ≤2000、点位 ≤20000、编排 ≤200；软删 90 天；ingest 批 7 天；同步日志/备份每 Edge 最近 20 份 |
| 部署约束 | V1 SCADA 运行时单活（leader 锁/粘性路由）；桌面版不承载 ingest |

---

## 3. 总体里程碑

> 工期为参考人日（不含 EdgeCtrl 侧独立排期）；可按团队并行度压缩。

| 阶段 | 目标 | 平台后端 | 平台前端 | EdgeCtrl 侧 | 退出 Gate |
|---|---|---|---|---|---|
| **M0 / Phase 0**（3–5 人日） | PoC + 契约冻结 | SQL 基线评审、菜单 ID 复核、迁移 SQL 草稿 | `@meta2d/core@2.0.1` PoC：静态导出/StrictMode/CSP/Worker/自定义 pen/连线/选择/导出；`/scada/poc` | 确认 apply/ingest/tasks/opcua/* 接口样例与错误码 | build 通过；PoC 无泄漏/重复实例；契约与 `edgectrl_schema.sql` 定稿 |
| **M1 / Phase 1**（8–12 人日） | 数据层 + 基础数据 | 迁移 + 挂载 + models；`scada_channel/device/point` CRUD/校验；Edge CRUD/test 骨架；`edgectrl-client` crate | `/scada/devices`（Tabs：通道/设备/点位/历史/告警占位）+ 左树右表 + Modal；选择器 | `device/device_tag` 增列、`external_id` 映射；`config/validate`/`apply` 基础实现 | 迁移幂等；CRUD 校验/唯一性/权限/菜单四处对齐；可保存基础数据并生成快照 |
| **M2a / Phase 2**（10–15 人日） | 配置同步 + 推送实时 + OPC UA 代理 | `ScadaEdgeSync`（分段 checksum/apply/409/回滚）；`ScadaIngestService`（批次幂等/PointCache/WS/快照/心跳/离线）；`ScadaOpcuaProxyService`（树缓存/CRUD/浏览/备份） | `/scada/edges`、`/scada/opcua`、`/scada/monitor` | Push Worker（live 合并/心跳/outbox）；ingest 对接；`opcua/*` 管理 HTTP | 改动自动同步；实时值上树/WS；离线判定；CRUD 经代理 + 乐观锁；导出/导入备份 |
| **M2b / Phase 2**（8–12 人日） | 编排 v1 + 触发 | `scada_orchestration*` 服务（草稿/发布/版本/回滚/IR 校验）；执行/取消/runs；`orchestration_tasks` 镜像 | `/scada/orchestrations` + Meta2d 编辑器（v1）+ `/runs` | `config_snapshot.orchestrations` 解析；v1 执行器；`orch_task*`；tasks API；触发调度 | 发布→同步→执行→事件镜像闭环；触发幂等；重启不重放写步骤 |
| **M3 / Phase 3**（4–6 人日） | 控制 + 审计 + 写权限 | `/api/scada/actions` 四道闸门 + `scada_command_log`；`points/write` 代理；`scada:orchestration:write` + `allow_write` | 控制/执行二次确认；控制日志/运行详情 | `points/write` 校验/幂等；写步骤校验与审计 outbox | 拒绝/成功均落审计；重复请求不重复下发；权限 403 |
| **M4 / Phase 4**（10–15 人日） | v2 并行/DAG + 告警/历史 + 可选 gRPC | IR v2 校验/发布（`ir_version`/`graph_json`）；并行写冲突拒绝；告警/历史；gRPC 客户端；备份任务 | 画布分支/合流/join 与 view 高亮；告警/历史页面 | DAG 执行器；alarms 推送；历史查询；gRPC 服务（`ENABLE_GRPC`） | 并行/合流/取消/超时/写冲突测试；告警推送；历史补拉；gRPC 关闭时 HTTP 可用 |
| **M5 / Phase 5**（4–6 人日） | 收尾与加固 | leader 选主与清理任务；指标/日志；安全审计；性能压测 | UI 一致性/权限显隐/构建体积 | 指标上报；部署文档 | E2E/性能/安全/断网恢复/清理任务全绿 |
---

## 4. 详细工作分解（WBS）

### 4.1 平台后端（Rust）

| 工作包 | 主要文件 | 说明 |
| --- | --- | --- |
| 数据层 | `crates/database/src/sql/tenant_scada_migration.sql`、`postgres.rs`、`models.rs` | 全部 `scada_*` 表；`migrate_tenant_scada_tables` + 批量循环；`i64_to_string` 模型 |
| 契约客户端 | `crates/edgectrl-client/{Cargo.toml,types.rs,client.rs,mapping.rs,error.rs}` | apply/validate/runtime/points/tasks/opcua/browse DTO；地址/类型/质量码映射 + 单测；统一超时/错误映射 |
| Edge 与同步 | `scada_edge_service.rs`、`scada_edge_sync.rs` | Edge CRUD、token 加密、API Key 创建/绑定、连通测试；快照生成/分段 checksum/apply/409/回滚/漂移重同步/backup |
| 推送接收 | `scada_ingest_service.rs`、`scada_runtime.rs` | API Key 反查 edge；批次幂等；points→PointCache/WS/快照；心跳→设备/edge 状态/离线判定；alarms/orchestration_tasks 分发 |
| OPC UA 代理 | `scada_opcua_proxy_service.rs` | 树缓存 TTL/失效；节点/映射 CRUD（透传 revision/If-Match）；远程浏览；export/import 备份表 |
| 控制与审计 | `scada_control_service.rs` | 四道闸门、幂等、频控、本地/Edge 分派、`scada_command_log`、编排写结果审计幂等 |
| 编排 | `scada_orchestration_service.rs`、`scada_orchestration_run_service.rs` | 草稿/发布/版本/回滚、IR 校验（v1/v2 路由）、执行/取消/触发、执行镜像/事件/步骤、并行写冲突检查 |
| API 与权限 | `crates/api/src/scada_edge_routes.rs`、`scada_ingest_routes.rs`、`scada_opcua_routes.rs`、`scada_orchestration_routes.rs`、`scada_routes.rs`、`authz.rs` | 路由注册、`ROUTE_PERMS`、请求封装/错误码、body limit；`apidoc` 注册 |
| 种子与配置 | `public_initial_data.sql`、`.env.toml`（`[scada]`） | 菜单/按钮权限种子（SQL 复核 ID，`WHERE NOT EXISTS`）；`SCADA_EDGE_*`、`SCADA_DELETED_RETENTION_DAYS` 等 |
| 后台任务 | leader 清理/离线判定/备份/漂移对账 | 复用 `gateway::coord::try_become_leader`；桌面版不启动 |

### 4.2 平台前端（Next.js + Mantine + Meta2d）

| 工作包 | 主要文件 | 说明 |
| --- | --- | --- |
| 页面壳与公共 | `components/scada/ScadaPageLayout.tsx`、`ScadaNodeTree.tsx`、`EventStreamPanel.tsx`、`ScadaConfirmModal.tsx` | 标题+状态 Badge+Tabs；左树右表；事件流；权限显隐 |
| 基础数据页 | `app/scada/devices/page.tsx`、`components/scada/{DeviceWizardModal,PointTable,PointFormModal,PointPicker}.tsx` | Tabs：通道/设备/点位/历史/告警；级联选择；枚举用契约字典 |
| Edge/监控/OPC UA | `app/scada/edges/page.tsx`、`app/scada/opcua/page.tsx`、`app/scada/monitor/page.tsx`、`services/scadaEdgeService.ts`、`scadaOpcuaService.ts` | Edge 状态/同步；OPC UA 树+节点/映射/远程浏览；实时树+值+事件流 |
| 编排编辑器 | `app/scada/orchestrations/{page.tsx,editor/page.tsx,runs/page.tsx}`、`components/scada/orchestration/{OrchEditor.tsx,OrchNodePens.ts,OrchPropertyPanel.tsx,orchMapping.ts}`、`services/scadaOrchestrationService.ts` | 复用 `ScadaCanvas` + `meta2d/{loader,pens}`；`graph_json`↔IR 纯函数；Phase 2/3 v1，Phase 4 v2 分支/合流 + view 高亮 |
| 映射与权限 | `utils/adapters/httpAdapter.ts` 的 `COMMAND_ROUTE_MAP`、`Sidebar.tsx` 图标复用 | 所有命令登记；不硬编码菜单 |
| 单测 | Jest：`bindings.ts`、`orchMapping.ts`、service 契约测试 | 纯函数优先；含 graph↔IR、条件/join/写冲突校验 |

### 4.3 EdgeCtrl 侧（C++，协作工作流）

| 工作包 | 说明 |
| --- | --- |
| 投影与 apply | `device/device_tag` 增列映射；`config_snapshot` 内嵌 orchestrations；分段 checksum/局部重载；地址/枚举规范；`validate` 错误明细 |
| OPC UA 管理 HTTP | `/api/v1/opcua/{tree,nodes,mappings,browse,export,import}`；`revision` 乐观锁；失效映射标记；外部写默认关闭 |
| Push Worker | live 合并/心跳/outbox；`push_state`；seq/batch_id；429/5xx 退避；指标上报 |
| 编排 v1 | tasks API；`orch_task*`；`interval/point_condition` 调度 `orch_trigger_state`；重启不重放写步骤；事件推送 |
| 编排 v2（Phase 4） | DAG 执行器（fan-out/join/并发/取消/超时/重试/死锁检测）；`definition_schema/max_parallel`；`attempt` |
| 可选 gRPC | `OpcUaService/DataService`（`ENABLE_GRPC` 默认 OFF，缺工具链自动回退 HTTP）；proto 按 `edgectrl.proto` |

---

## 5. 横切工作与工程约束

- **四处对齐**：涉及前端命令的路由必须同步 `ROUTE_PERMS`、`sys_menu` 种子、`apidoc`、`httpAdapter.COMMAND_ROUTE_MAP`；`authz` 启动自检无漏网路由。
- **权限点清单**：`scada:device:*`、`scada:point:*`、`scada:screen:*`、`scada:control:{write,list}`、`scada:edge:{list,create,update,delete,test,sync,ingest}`、`scada:opcua:{list,create,update,delete}`、`scada:orchestration:{list,create,update,delete,publish,execute,write}`。
- **环境变量（`.env.toml [scada]` → `SCADA_*`）**：`ENABLED`、`CONTROL_ENABLED`、`CONTROL_RATE_PER_MIN`、`WS_*`、`DEVICE_MAX_CONCURRENCY`、`OFFLINE_FAIL_THRESHOLD`、`POINT_SNAPSHOT_FLUSH_SECS`、`DELETED_RETENTION_DAYS`、`EDGE_SYNC_*`、`EDGE_HEARTBEAT_TIMEOUT_SECS`、`EDGE_INGEST_MAX_*`、`OPCUA_TREE_CACHE_TTL_SECS`、`OPCUA_PROXY_TIMEOUT_SECS` 等。
- **安全**：强制 HTTPS、`tls_verify=1`；token/凭证密文；API Key 最小 scope；日志脱敏；写步骤 `allow_write` + Edge 校验；外部 OPC UA 写默认关闭。
- **测试策略**：Rust 单测（`mapping.rs`、迁移幂等、状态机/冲突/权限）；集成测试（mock EdgeCtrl：apply 409/幂等、ingest 批次幂等/乱序/401/429、树 CRUD/409、tasks 幂等/事件）；前端 Jest（orchMapping/bindings/service 契约）、`tsc --noEmit`、静态导出 build；E2E（基础数据→apply→推送→画面/树→控制→编排→v2 并行→告警/历史→离线恢复）。
- **可观测性**：同步失败/漂移、ingest 延迟/拒绝项、心跳/离线、`outbox_depth`/`dropped_live_count`、任务耗时/失败率、清理任务结果。
- **文档维护**：契约/表结构为唯一事实来源；schema/接口变更同步更新契约与 SCADA 文档修订记录。

---

## 6. 关键路径与风险

| 风险/依赖 | 影响 | 应对 |
| --- | --- | --- |
| EdgeCtrl 侧接口与工期（apply/opcua/tasks/push/DAG） | 阻塞 M2/M4 | 先冻结契约 + mock 服务，平台并行开发 |
| 双向 HTTP 可达性/TLS（现场防火墙） | 同步/控制/树代理不可用 | M0 现场确认；部署清单含端口/证书；单向上行另评估拉取模式 |
| Meta2d 2.0 API/Worker/CSP/打包 | 编辑器/画布不可用 | Phase 0 PoC 先过 Gate；调用集中在 `ScadaCanvas`/loader/pens；锁 2.0.1 |
| 并行/DAG 引擎复杂度（Phase 4） | 死锁/取消/写冲突 | v2 单列 Phase 4；预留字段；join 屏障/并发写锁/死锁检测专项测试 |
| 平台多副本单活 | 实时推送不一致 | V1 leader/粘性路由；桌面版不承载 ingest |
| OPC UA 树仅存 EdgeCtrl | 重装丢失 | 默认 export 备份到 `scada_edge_opcua_backup` + import 恢复 |
| 数据规模/存储增长 | apply 体大/库膨胀 | 规模上限校验；批次/日志/备份保留清理；分段 checksum 局部重载 |

---

## 7. 阶段验收 Gate（摘要）

- **M0**：Meta2d PoC 通过；SQLite 基线执行通过；契约/表/权限/菜单 ID 复核完成。
- **M1**：迁移幂等；基础数据 CRUD + 权限/菜单/apidoc/httpAdapter 对齐；快照可生成。
- **M2a**：apply 409/幂等/局部重载/回滚；推送批次幂等/乱序/401/429/离线；树/节点/映射代理与备份。
- **M2b**：编排发布→执行→事件镜像闭环；触发（manual/interval/point_condition）幂等；任务重启安全。
- **M3**：四道闸门/写权限/审计幂等；`clientRequestId` 不重复下发；编排写步骤审计可对账。
- **M4**：v2 并行/join/取消/超时/写冲突测试；告警推送；历史补拉；gRPC 默认关闭时 HTTP 全功能。
- **M5**：E2E/性能/安全/断网恢复/清理任务/文档全部通过。

---

## 8. 交付物清单

1. 设计与契约：`SCADA组态与源设备接入设计方案.md`、`EdgeCtrl对接/数据库表结构对齐与同步契约.md`、`edgectrl_schema.sql`、`edgectrl.proto`。
2. 本规划：`SCADA组态模块实施规划.md`。
3. 平台代码：迁移/模型/服务/API/权限/种子/前端页面/测试（按 §4）。
4. EdgeCtrl 侧变更清单与契约样例（其仓库实施，平台提供 mock 与验收用例）。
5. 验收记录与部署说明（环境变量、TLS、单活约束、备份恢复、监控指标）。
---

## 9. 实施进度记录（2026-12-15）

### 已完成
- Meta2d Phase 0 PoC：安装并锁定 `@meta2d/core@2.0.1`；新增 `components/scada/meta2d/{loader.ts,types.ts,pens.ts}`、`components/scada/ScadaCanvas.tsx`、`/scada/poc` 验证页；核对了初始化/销毁/open/getData/setMode/find/setValue/on/off/registerElement/ready/Worker 加载等 API；`tsc --noEmit` 与 `next build`（静态导出）通过（Tauri WebView CSP/Worker 待实机复核）。
- 编排画布（v1）：新增 `components/scada/orchestration/{orchMapping.ts,OrchNodePens.ts,OrchPropertyPanel.tsx,OrchEditor.tsx}`；`/scada/orchestrations` 保存同时写 `graph_json` 与 `draft_definition_json`，发布前校验 IR；`orchMapping` Jest 单测 8/8，`tsc --noEmit` 与静态导出 build 通过。
- Phase 1 数据层与基础数据：迁移/模型、Edge/通道/设备/点位 CRUD、权限/菜单/路由/适配器对齐、`/scada/edges`、`/scada/devices`。
- Phase 2 同步与实时：`config/apply` 快照 + 分段 checksum + 同步日志、ingest 批次幂等 + `scada_runtime` PointCache + `/api/scada/points/live` + `/scada/monitor` 轮询兜底。
- OPC UA 代理：树缓存/节点与映射 CRUD/远程浏览/导出导入 + `/scada/opcua`。
- 编排 v1：定义 CRUD/发布/版本/回滚/执行/取消/runs；`orchestration_tasks` 事件镜像；`/scada/orchestrations` 与 `/runs`（当前 JSON 草稿编辑）。
- 反向控制与审计：`POST/GET /api/scada/actions` 四道闸门、频控、`client_request_id` 幂等、EdgeCtrl `points/write`、`scada_command_log`、`/scada/actions` 页面。
- 编排写步骤审计：ingest `write_result` 事件幂等补写 `scada_command_log(source='orchestration', edge_task_id=...)`。
- 告警查询：`scada_alarm_service` + `GET /api/scada/alarms` + `/scada/alarms` 页面（默认展示 active）。
- 后台任务：`scada_health_service` 心跳超时离线判定（级联设备 offline，advisory lock 防多实例）；`scada_maintenance_service` 清理 ingest 批次/同步日志/已恢复告警。相关环境变量：`SCADA_HEARTBEAT_TIMEOUT_SECS`（兼容 `EDGE_HEARTBEAT_TIMEOUT_SECS`）、`SCADA_HEARTBEAT_SWEEP_SECS`、`SCADA_MAINTENANCE_INTERVAL_SECS`、`SCADA_RETENTION_INGEST_BATCH_DAYS`、`SCADA_RETENTION_SYNC_LOG_DAYS`、`SCADA_RETENTION_ALARM_DAYS`。

### 待完成
- 画面运行时/画面级 WebSocket（当前实时监控为 2s 轮询降级）。
- 设备/点位历史数据补拉、OPC UA 树值上树 WS、orchestration v2 并行/DAG、`interval`/`point_condition` 触发。
- 真实 PostgreSQL 迁移执行与 mock EdgeCtrl 端到端集成测试。
- Tauri WebView 实机复核 CSP / Worker 与浏览器 Network 无外链。