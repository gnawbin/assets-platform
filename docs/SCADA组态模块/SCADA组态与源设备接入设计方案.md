# SCADA 组态与源设备接入设计方案（V1.0）

> **文档状态**：草案（评审稿，含 EdgeCtrl 对接修订 2） · **更新日期**：2026-12-15
> **落地形态**：在现有 `assets-platform` 上增量扩展；**不改** `assets` / `asset_category` 表结构
> **关联文档**：
> - [运维采集模块实施方案](../运维采集模块/运维采集模块实施方案.md)（连接注册 / 草稿探测 / 采集 / 凭证加密 / 权限菜单范式）
> - [AI 工作流编排器设计方案](../知识库模块/AI工作流编排器设计方案.md)（画布编辑 + 版本持久化范式）
> - [OAuth2.1 与 API Key 统一鉴权设计方案](../OAuth2.1与API%20Key统一鉴权设计方案.md)（权限点与角色授权）
> - [数据库表结构对齐与同步契约](./EdgeCtrl对接/数据库表结构对齐与同步契约.md)（平台 ↔ EdgeCtrl 表结构/枚举/投影/OPC UA 代理/HTTP 推送契约）
> - [SCADA 组态模块实施规划](./SCADA组态模块实施规划.md)（里程碑 / WBS / 验收 Gate）
>
> **一句话定位**：后端用 Rust 常驻采集「源设备」（PLC / RTU / 电表 / 网关 / MQTT 设备）的点位数据，前端用 Meta2d.js 2.0 画布把点位「绑定」到图元上，形成可编辑、可发布、可实时刷新、可控写审计的 SCADA 组态系统。

---

## 0. 文档定位与边界

### 0.1 目标场景

| 场景 | 说明 |
| --- | --- |
| 源设备注册 | 在页面上登记现场设备（协议、地址、认证、轮询周期），先探测再保存；可关联资产台账 |
| 测点管理 | 为每台设备定义点位（地址、数据类型、读写属性、量程换算、死区、单位、精度） |
| 组态画面编辑 | 类似组态王 / WinCC：拖拽图元、绑定点位、配置阈值变色与按钮动作，保存草稿、发布版本 |
| 实时监视 | 运行态页面按画面订阅点位，WS 推送实时值 / 质量码 / 设备在线状态，断线降级轮询 |
| 反向控制（可选、默认关闭） | 画面按钮写点位（如启停泵、设定阀位），经权限、开关、范围校验与审计落库 |
| 协议扩展 | V1.0 支持 Modbus TCP / 模拟器，V1.1 增加 MQTT；按需扩展 Modbus RTU、OPC UA、S7、IEC 104、DL/T 645 等 |

### 0.2 本方案做什么 / 不做什么

| 做 | 不做（归属） |
| --- | --- |
| 源设备注册、探测、启用停用、在线状态 | 复杂组态工程（多级工程 / 多人协同编辑）——后续迭代 |
| 测点定义、量程换算、死区、质量码 | 历史数据长期存储 / 趋势曲线（时序库）——后续单独对接 |
| 协议驱动 SDK（trait crate）+ V1 驱动 | 内嵌 MQTT Broker / Modbus Slave 服务——由外部 EMQX / Mosquitto / 现场设备提供 |
| 画面 CRUD、Meta2d 2.0 编辑 + 运行、发布版本 | 脚本引擎（JS / Python 脚本执行）——明确禁止，见 §9.3 |
| 点位实时推送（WS + 轮询降级）、声明式绑定 | 视频 / 3D 数字孪生、GIS 地图——独立模块 |
| 反向控制四道闸门 + 审计日志 | 网关固件 / 硬件驱动开发 |
| 权限点 / 菜单 / 审计 / 多租户隔离 | 报警短信 / 邮件通知（后续叠加告警模块） |

### 0.3 与现有模块的关系

- **复用 `ops` 模块范式**：连接注册（`auth_config_enc` 密文 + `credential_hint` + 草稿探测 `test_draft` + 立即采集）、软删 + Snowflake ID、`{schema}.` 多租户迁移、`sys_menu` 权限种子、`httpAdapter` 映射。
- **不修改资产台账**：`scada_device.asset_id` 仅作 `assets.id` 的软引用（不建外键，避免软删阻塞）。设备是人工注册而非扫描发现，因此不另设桥表（与 `asset_ops_link` 的场景不同）。
- **不重复造消息总线**：`crates/mq` 是面向 Pulsar 的进程间消息总线抽象（默认内存实现，`PULSAR_ENABLED=false`，当前未与 api/service 接线），**不是** MQTT 客户端；设备侧 MQTT 协议驱动在 Phase 4 作为独立驱动 crate 引入。进程内实时广播先用 `tokio::sync::broadcast`，跨副本再考虑接入 `mq`（KeyShared 分摊采集）。
- **前端纯 HTTP 单通道**：`apps/web/src/utils/adapters/index.ts` 已固定 `'http'`，**本模块不新增 Tauri 命令**；桌面版与 Web 版同样走 `crates/api` 的 REST + WS。
- **菜单 / 权限体系**：权限点遵守 `模块:资源:动作` 三段式；每个 `ROUTE_PERMS` 权限点必须有对应 `sys_menu` 行承载（见 §8.5）；大整数 ID 序列化沿用 `database/src/models.rs` 的 `i64_to_string` / `opt_i64_to_string`。
- **凭证加密**：复用全仓唯一入口 `utils::crypto::encrypt_api_key / decrypt_api_key`（AES-256-GCM，密钥 `LLM_KEY_ENCRYPT_KEY` 前 32 字节）；缺失该变量时保存凭证直接报错，禁止明文兜底。

### 0.4 验收口径（DoD）

- **后端**：设备 / 测点 / 画面 / 运行态 REST 全部通过 `cargo check`；`ROUTE_PERMS`、`sys_menu`、`httpAdapter`、`apidoc` 四处对齐；`authz` 启动自检无「code-only 路由」。
- **数据**：`scada_module_migration.sql` 幂等，新租户随 `init_tenant_tables` 建表、存量租户随 `migrate_all_tenant_scada_tables` 补表；凭证仅密文落库。
- **采集**：模拟器 + Modbus TCP 至少各一台设备可「探测 → 保存 → 立即采集 → 看到点位快照」；掉线在阈值周期内判定离线且可恢复，不误判。
- **画布**：`/scada/editor?id=` 可编辑保存发布；`/scada/view?id=` 只读展示且实时刷新；静态导出构建通过、StrictMode 双挂载不重复注册、卸载无 Worker 泄漏。
- **控制**：默认关闭；开启后写点必须同时通过环境变量、权限点、设备 `write_enabled`、测点 `access='rw'` + 范围校验，全部动作进 `scada_command_log`。
- **验证**：`cargo test -p device -p service scada -p api scada`、`pnpm -C apps/web exec tsc --noEmit`、Jest 单测、`pnpm --filter @assets/web build` 全绿。

---

## 1. 现状核查结论（实施前必须知道的硬事实）

1. **前端已无 Tauri IPC**：`apps/web/src/utils/adapters/index.ts` 恒返回 `'http'`，`invoke()` 调用点已全部下线；近期方案（远程桌面、AWX）均明确「不新增 Tauri 命令」。→ 本模块只做 HTTP + WS，不改 `src-tauri/src/lib.rs` 的 `invoke_handler`。
2. **浏览器 WS 带不了 `Authorization` 头**：仓库既有做法是「先 Bearer 调 POST 换一次性票据（60s TTL、单次消费、绑定用户 + 目标），再 `GET .../ws?ticket=...` 升级」（见 `api/src/ssh_routes.rs`、`desktop_routes.rs`）；SCADA 屏幕 WS 复用同一套流程，不发明第二套通道语义。
3. **Next.js 16 静态导出**：`next.config` 为 `output: 'export'`，不能使用动态路由段 / 服务端路由；页面用 `?id=` 传参（与 `/knowledge/workflow/editor?id=` 一致），所有页面 `'use client'`，`reactStrictMode: true` 要求初始化 / 销毁幂等。
4. **Meta2d 2.0 API 与 v1 教程不同**：npm 最新 `@meta2d/core@2.0.1`，README 快速开始为 `import { createMeta2d, Mode } from '@meta2d/core'; createMeta2d(); const m = document.querySelector('le5le-meta2d'); m.open(data);`；同时导出 `setMeta2dInitializer` / `DispatchEvent` / `DynamicComponentManager`。**具体 `setValue` / `updatePen` / `destroy` 等方法签名必须在 Phase 0 以安装后的 `index.d.ts` 为准**，禁止照抄 v1 博客。
5. **`meta2d.js@2.0.1` 浏览器整包约 16MB**（`@meta2d/core` 解包约 2.6MB，依赖 `mitt` / `mqtt` / `gifwarp` / `@lvcabral/upng` / `@zumer/snapdom`，使用 Web Worker）→ 只能在路由级动态 `import()` 按需加载，禁止在布局或公共入口静态引入。
6. **迁移挂载方式**：新表写在独立 `crates/database/src/sql/scada_module_migration.sql`（`{schema}` 占位、`IF NOT EXISTS`、`COMMENT ON`、软删 `deleted SMALLINT`、主键应用层 Snowflake 生成），在 `postgres.rs` 增加 `migrate_tenant_scada_tables` 并挂到 `init_tenant_tables`（新租户）与 `migrate_all_tenant_scada_tables`（存量租户）。
7. **菜单 ID 现状**：目录已占 1 / 7 / 8；菜单已占 48 / 49 / 60~66 / 70 / 71；按钮已占 160~325。→ SCADA 建议目录 `9`、菜单 `72 / 73 / 74`、按钮 `330~345`（实施前用 SQL 再校验一次未占用）。图标先复用 `ICON_MAP` 已有名称（`IconDashboard` / `IconServer` / `IconChartBar` / `IconStack2`），零新增图标依赖。
8. **`mq` crate 定位**：仅消息总线客户端契约 + 内存实现，`PULSAR_ENABLED=true` 时还没有 Pulsar 驱动（返回 `FeatureDisabled` 或 `DegradedBus`）→ 不能把它当作设备通讯协议实现来用。

---

## 2. 总体架构

> **修订 2（2026-12-15）**：总体架构新增 EdgeCtrl 节点。平台只做基础数据录入、编排定义、实时数据展示与审计；EdgeCtrl 负责现场协议采集、OPC UA 地址空间树（OPC UA Server 在 EdgeCtrl）与编排执行。平台 ↔ EdgeCtrl 仅 HTTP（平台 `config/apply`、`points/write`、`tasks`、`opcua/*`；EdgeCtrl 推送 `ingest/batch`），不使用 MQTT。详见 [数据库表结构对齐与同步契约](./EdgeCtrl对接/数据库表结构对齐与同步契约.md)。

### 2.1 分层与数据流

```mermaid
flowchart LR
    subgraph Field[现场设备 / 数据源]
        PLC[PLC<br/>Modbus TCP]
        RTU[RTU / 电表<br/>Modbus RTU]
        MQTTDEV[MQTT 设备 / 边缘网关]
        SIM[模拟器]
    end

    subgraph Backend[Rust 后端（桌面内嵌 axum 或 assets-gateway）]
        DRV[协议驱动层<br/>crates/device + device-*]
        SCH[采集调度器<br/>scada_runtime]
        CACHE[(PointCache<br/>最新值 + 质量码)]
        SNAP[(scada_point_snapshot<br/>低频快照)]
        HUB[事件广播 / WS Hub]
        SVC[设备 / 测点 / 画面 Service]
        API[REST + WS<br/>scada_routes]
        AUDIT[(scada_command_log)]
    end

    subgraph Frontend[Web 前端（Next.js 静态导出）]
        DEVUI[源设备注册 / 测点管理]
        EDITOR[Meta2d 2.0 编辑器]
        VIEWER[Meta2d 2.0 运行态]
    end

    PLC --> DRV
    RTU --> DRV
    MQTTDEV --> DRV
    SIM --> DRV
    SCH --> DRV
    DRV -->|读取 / 订阅结果| SCH
    SCH --> CACHE
    SCH --> SNAP
    CACHE --> HUB
    HUB --> API
    SVC --> API
    API --> DEVUI
    API --> EDITOR
    API -->|snapshot + WS| VIEWER
    VIEWER -->|POST /api/scada/actions| API
    API -->|四道闸门 + 校验| SVC
    SVC --> AUDIT
    SVC -->|写点位| SCH
    SCH -->|写请求| DRV
```

### 2.2 核心设计原则

| 编号 | 原则 | 含义 |
| --- | --- | --- |
| D1 | **采集与渲染解耦** | 浏览器不直连设备、不直连 MQTT Broker；实时数据由后端采集后经 WS / 轮询下发，凭证只存在后端 |
| D2 | **协议驱动插件化** | `crates/device` 只放 trait 与数据结构（零 HTTP / 零 DB / 零协议库）；每个协议一个 crate 各自持有依赖，参照仓库 `llm/llm-*`、`vector/vector-*` 模式 |
| D3 | **设备与台账解耦** | `scada_device.asset_id` 软引用 `assets.id`；不改 `assets` / `asset_category` 任何列 |
| D4 | **定义与绑定分离** | 画面 `graph_json`（Meta2d 图元）与 `bindings_json`（点位→图元属性 / 动作）分列存储；发布时剥离脚本与不可信外链 |
| D5 | **控制默认关闭** | 写点位需同时满足：环境开关 `SCADA_CONTROL_ENABLED=true`、权限 `scada:control:write`、设备 `write_enabled=1`、测点 `access='rw'` 且值在 `[min_value, max_value]`；全量落审计 |
| D6 | **范式复用** | 草稿探测、凭证密文、软删、Snowflake、`{schema}` 迁移、票据 WS、权限 / 菜单四处对齐全部沿用既有实现，不引入新惯例 |

### 2.3 运行形态

- **桌面版（Tauri）**：进程内同时跑 axum API + 采集调度器；关闭应用即停止采集，适合演示与单机现场站。
- **无头服务（`assets-gateway` / server bin）**：7×24 常驻采集，浏览器访问，适合生产。业务代码在 `service` / `api` 复用，两种形态无差异。
- **多副本约束**：同一台 `scada_device` 同一时刻只允许一个采集 owner（P1 可加数据库租约或 `mq` KeyShared 分摊）；V1 假设单实例采集。
- **采集并发**：设备级并发上限 `SCADA_DEVICE_MAX_CONCURRENCY`（默认 32），单设备内点位批量读取，串口 / RTU 设备天然串行。

---

## 3. 数据模型

> **修订 2（2026-12-15）**：新增 `scada_channel`（原 `scada_device` 的 `protocol/endpoint/auth_*` 上移到通道）；`scada_device.channel_id`；`scada_point` 增 `quantity`；新增 `scada_edge/scada_orchestration*/scada_edge_sync_log/scada_edge_ingest_batch/scada_edge_alarm/scada_edge_opcua_backup`；统一 `revision/deleted/deleted_at` 与 90 天软删清理；`scada_command_log` 增 `edge_task_id/source`。平台**不建** OPC UA 节点/映射主表（`opcua_node/tag_mapping` 为 EdgeCtrl 本地权威，平台代理 CRUD）。完整 DDL 与字段映射见契约文档 §3–§6。

约定：迁移文件 `apps/backend/src-tauri/crates/database/src/sql/scada_module_migration.sql`，`{schema}` 占位、`IF NOT EXISTS`、`COMMENT ON TABLE/COLUMN`、软删 `deleted SMALLINT NOT NULL DEFAULT 0`；主键由应用层 `utils::snowflake::next_id` 生成（不用 `BIGSERIAL`）；时间列用 `TIMESTAMPTZ`；JSONB 存非敏感结构化配置。Rust 模型追加到 `crates/database/src/models.rs` 并遵循 `i64_to_string` 序列化约定。

### 3.1 `scada_device`（源设备注册）

> **修订 2 提示**：最终表结构见契约文档 §3.3–§3.5：新增 `scada_channel` 持有原 `scada_device` 的 `protocol/endpoint/auth_type/auth_config_enc/credential_hint/hardware_path/baudrate` 等连接与认证字段；`scada_device` 增加 `edge_id/channel_id/timeout_ms/retry_count` 等；`scada_point` 增加 `quantity`；统一 `revision/deleted/deleted_at`。下列旧 DDL 仅作历史参考，以契约文档为准。

```sql
CREATE TABLE IF NOT EXISTS {schema}.scada_device (
    id BIGINT PRIMARY KEY,
    device_code VARCHAR(100) NOT NULL,
    device_name VARCHAR(200) NOT NULL,
    device_type VARCHAR(32) NOT NULL,
    protocol VARCHAR(32) NOT NULL,
    endpoint VARCHAR(255) NOT NULL,
    protocol_config JSONB,
    auth_type VARCHAR(32) NOT NULL DEFAULT 'none',
    auth_config_enc TEXT,
    credential_hint VARCHAR(255),
    parent_id BIGINT NOT NULL DEFAULT 0,
    location VARCHAR(255),
    description TEXT,
    poll_interval_ms INTEGER NOT NULL DEFAULT 1000,
    timeout_ms INTEGER NOT NULL DEFAULT 1000,
    retry_count SMALLINT NOT NULL DEFAULT 1,
    write_enabled SMALLINT NOT NULL DEFAULT 0,
    enabled SMALLINT NOT NULL DEFAULT 1,
    asset_id BIGINT,
    status VARCHAR(16) NOT NULL DEFAULT 'unknown',
    last_online_at TIMESTAMPTZ,
    last_offline_at TIMESTAMPTZ,
    last_collect_at TIMESTAMPTZ,
    last_error TEXT,
    created_by BIGINT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_by BIGINT,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    deleted SMALLINT NOT NULL DEFAULT 0
);

CREATE UNIQUE INDEX IF NOT EXISTS uk_scada_device_code
    ON {schema}.scada_device(device_code) WHERE deleted = 0;
CREATE INDEX IF NOT EXISTS idx_scada_device_protocol
    ON {schema}.scada_device(protocol) WHERE deleted = 0;
CREATE INDEX IF NOT EXISTS idx_scada_device_asset
    ON {schema}.scada_device(asset_id) WHERE deleted = 0;
CREATE INDEX IF NOT EXISTS idx_scada_device_enabled
    ON {schema}.scada_device(enabled, status) WHERE deleted = 0;
```

| 列 | 说明 |
| --- | --- |
| `device_code` | 业务编码，同租户内唯一（`deleted = 0`）；绑定与日志中以 `deviceCode` 便于人读，内部一律用 ID |
| `device_type` | `plc` / `rtu` / `meter` / `gateway` / `sensor` / `virtual`（仅分类展示，不驱动逻辑） |
| `protocol` | 驱动稳定编码：`modbus_tcp` / `modbus_rtu` / `mqtt` / `opc_ua` / `s7` / `iec104` / `dlt645` / `simulator` 等（见 §5.4） |
| `endpoint` | 规范化端点 URI（见 §4.3），如 `tcp://192.168.10.21:502`、`rtu:///dev/ttyUSB0?baud=9600&parity=N`、`mqtt://broker.local:1883` |
| `protocol_config` | 非敏感协议参数 JSONB：Modbus `unitId`、MQTT `topics`、OPC UA `securityPolicy`、模拟器 `pattern` 等；**禁止放密码 / Token** |
| `auth_type` | 认证方式稳定编码，与 `ops_connection.auth_type` 同风格：`none` / `basic` / `token` / `username_password` / `tls_ca` / `tls_mutual` / `kubeconfig` 不适用；具体见 §4.4 |
| `auth_config_enc` | 凭证 JSON 的 AES-256-GCM 密文（`utils::crypto::encrypt_api_key`）；无凭证为 NULL；任何接口不回传明文 |
| `credential_hint` | 仅提示「用户名 / 密码已保存」「TLS 证书已就绪」等，不含敏感内容 |
| `parent_id` | 设备分组 / 站点树（`0` 为根），V1 仅用于列表过滤与展示 |
| `poll_interval_ms` / `timeout_ms` | 设备级轮询周期与单次读写超时；测点可用 `poll_interval_ms` 覆盖（V1 先取设备级最小值） |
| `retry_count` | 单次读取失败后的重试次数（同轮询周期内） |
| `write_enabled` | 是否允许写点位，**默认 0**；与权限 `scada:control:write`、环境开关共同生效 |
| `asset_id` | 软引用 `assets.id`，可为 NULL；不建外键 |
| `status` | `unknown` / `online` / `offline`（`fault` 预留）；运行态由调度器维护 |
| `last_error` | 最近一次失败的截断错误文本（不含凭证） |

### 3.2 `scada_point`（测点定义）

```sql
CREATE TABLE IF NOT EXISTS {schema}.scada_point (
    id BIGINT PRIMARY KEY,
    device_id BIGINT NOT NULL,
    point_key VARCHAR(100) NOT NULL,
    point_name VARCHAR(200) NOT NULL,
    address VARCHAR(255) NOT NULL,
    address_meta JSONB,
    data_type VARCHAR(16) NOT NULL DEFAULT 'float64',
    access VARCHAR(8) NOT NULL DEFAULT 'r',
    scale NUMERIC(18,6) NOT NULL DEFAULT 1,
    "offset" NUMERIC(18,6) NOT NULL DEFAULT 0,  -- OFFSET 是 PG 保留字，列名必须加双引号（列名仍为小写 offset）
    min_value NUMERIC(18,6),
    max_value NUMERIC(18,6),
    deadband NUMERIC(18,6) NOT NULL DEFAULT 0,
    unit VARCHAR(32),
    precision SMALLINT NOT NULL DEFAULT 2,
    poll_interval_ms INTEGER,
    enabled SMALLINT NOT NULL DEFAULT 1,
    description TEXT,
    created_by BIGINT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_by BIGINT,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    deleted SMALLINT NOT NULL DEFAULT 0
);

CREATE UNIQUE INDEX IF NOT EXISTS uk_scada_point_key
    ON {schema}.scada_point(device_id, point_key) WHERE deleted = 0;
CREATE INDEX IF NOT EXISTS idx_scada_point_device
    ON {schema}.scada_point(device_id) WHERE deleted = 0;
```

| 列 | 说明 |
| --- | --- |
| `device_id` | 软引用 `scada_device.id`（不建外键，软删不阻塞） |
| `point_key` | 设备内唯一点位编码，如 `temp_in` / `pump1_run`；同租户完整标识 = `device_code + point_key` |
| `address` | 协议地址字符串，语法见 §5.4（Modbus `4x:40001`、MQTT `topic#$.value`、OPC UA `ns=2;s=...` 等） |
| `address_meta` | 地址附加参数（字节序 `byteOrder`、位偏移 `bit`、字符串长度等） |
| `data_type` | `bool` / `int16` / `uint16` / `int32` / `uint32` / `int64` / `float32` / `float64` / `string` |
| `access` | `r` 只读 / `rw` 读写 / `w` 只写；写点位要求 `access='rw'` 或 `'w'` 且设备 `write_enabled=1` |
| `scale` / `offset` | 工程量换算：`engineering = raw * scale + offset`；**统一在后端采集时换算一次**，前端绑定不再重复换算 |
| `min_value` / `max_value` | 写点位范围校验；NULL 表示不校验该侧；读值越限只标记 `quality='uncertain'`，不截断 |
| `deadband` | 变化死区：新值与前值差绝对值 ≤ deadband 时不推送（`bool` / `string` 类型只做相等比较） |
| `unit` / `precision` | 展示单位与默认小数位（前端可覆盖） |
| `poll_interval_ms` | 点位级轮询周期（NULL 用设备级）；V1 统一按设备级调度，列预留 |

### 3.3 `scada_point_snapshot`（最新值快照）

```sql
CREATE TABLE IF NOT EXISTS {schema}.scada_point_snapshot (
    point_id BIGINT PRIMARY KEY,
    device_id BIGINT NOT NULL,
    value_text TEXT,
    value_num DOUBLE PRECISION,
    value_bool BOOLEAN,
    raw_value TEXT,
    quality VARCHAR(16) NOT NULL DEFAULT 'unknown',
    collected_at TIMESTAMPTZ,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS idx_scada_point_snapshot_device
    ON {schema}.scada_point_snapshot(device_id);
```

- 运行时权威值在进程内 `PointCache`（`DashMap<point_id, PointState>`）；快照表由调度器按 `SCADA_POINT_SNAPSHOT_FLUSH_SECS`（默认 30s）或应用优雅退出时刷新，用于冷启动首屏与降级查询，**不做高频写库**。
- `quality`：`good` / `uncertain`（越限、陈旧） / `bad`（读取失败、解码失败） / `stale`（超 3 个周期未更新） / `unknown`（尚未采集）。
- 按 `data_type` 落入 `value_text` / `value_num` / `value_bool` 对应列，同时 `value_text` 保留统一字符串表示。

### 3.4 `scada_screen`（组态画面）

```sql
CREATE TABLE IF NOT EXISTS {schema}.scada_screen (
    id BIGINT PRIMARY KEY,
    screen_code VARCHAR(100) NOT NULL,
    screen_name VARCHAR(200) NOT NULL,
    width INTEGER NOT NULL DEFAULT 1920,
    height INTEGER NOT NULL DEFAULT 1080,
    graph_json JSONB,
    bindings_json JSONB,
    status VARCHAR(16) NOT NULL DEFAULT 'draft',
    current_version INTEGER NOT NULL DEFAULT 0,
    published_version INTEGER,
    published_at TIMESTAMPTZ,
    description TEXT,
    created_by BIGINT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_by BIGINT,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    deleted SMALLINT NOT NULL DEFAULT 0
);
CREATE UNIQUE INDEX IF NOT EXISTS uk_scada_screen_code
    ON {schema}.scada_screen(screen_code) WHERE deleted = 0;
```

- `graph_json`：Meta2d `open(data)` 接受的数据结构（`pens` 数组、`version`、`width`/`height` 等），原样保存；**不额外改写用户图元结构**。
- `bindings_json`：绑定数组（schema 见 §6.5），与图元通过 `penId` 关联。
- `status`：`draft`（已保存草稿）/ `published`（至少发布过一次）；`published_version` 指向 `scada_screen_version.version_no`。
- 编辑保存只改 `graph_json` / `bindings_json` / `current_version`，不影响已发布快照；运行态默认读 `published_version` 对应版本，未发布则返回 404 中文提示。

### 3.5 `scada_screen_version`（发布版本快照）

```sql
CREATE TABLE IF NOT EXISTS {schema}.scada_screen_version (
    id BIGINT PRIMARY KEY,
    screen_id BIGINT NOT NULL,
    version_no INTEGER NOT NULL,
    graph_json JSONB NOT NULL,
    bindings_json JSONB NOT NULL DEFAULT '[]'::jsonb,
    change_note VARCHAR(500),
    published_by BIGINT,
    published_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE UNIQUE INDEX IF NOT EXISTS uk_scada_screen_version
    ON {schema}.scada_screen_version(screen_id, version_no);
CREATE INDEX IF NOT EXISTS idx_scada_screen_version_screen
    ON {schema}.scada_screen_version(screen_id, version_no DESC);
```

- 发布动作：在同一事务内锁 `scada_screen` 行 → `version_no = current_version + 1` → 写入剥离脚本后的 `graph_json` / `bindings_json` → 更新 `scada_screen.published_version`、`status='published'`、`published_at`。
- 回滚（P1）：把旧版本的 `graph_json` / `bindings_json` 复制为新的发布版本，不删除历史版本。

### 3.6 `scada_command_log`（反向控制审计）

```sql
CREATE TABLE IF NOT EXISTS {schema}.scada_command_log (
    id BIGINT PRIMARY KEY,
    screen_id BIGINT,
    device_id BIGINT NOT NULL,
    point_id BIGINT NOT NULL,
    point_key VARCHAR(100),
    action VARCHAR(32) NOT NULL DEFAULT 'write_point',
    request_value JSONB NOT NULL,
    request_value_text VARCHAR(255),
    result VARCHAR(16) NOT NULL DEFAULT 'pending',
    error_message TEXT,
    operator_id BIGINT,
    operator_name VARCHAR(100),
    client_ip VARCHAR(64),
    trace_id VARCHAR(64),
    client_request_id VARCHAR(100),
    requested_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    completed_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS idx_scada_command_log_device
    ON {schema}.scada_command_log(device_id, requested_at DESC);
CREATE INDEX IF NOT EXISTS idx_scada_command_log_screen
    ON {schema}.scada_command_log(screen_id, requested_at DESC);
CREATE UNIQUE INDEX IF NOT EXISTS uk_scada_command_log_request
    ON {schema}.scada_command_log(client_request_id)
    WHERE client_request_id IS NOT NULL;
```

- `result`：`pending` / `success` / `failed` / `rejected`（被闸门或范围校验拒绝也落日志，`error_message` 记原因）。
- `operator_id` / `operator_name` 来自 `Extension<UserContext>`（服务身份 API Key 无用户上下文时可为 NULL，记 `operator_name='api_key'`）。
- 幂等：`client_request_id` 由前端生成（UUID），重复提交返回同一条日志结果。

### 3.7 设备在线状态机

```mermaid
stateDiagram-v2
    [*] --> unknown
    unknown --> online: 首次探测 / 首次采集成功
    online --> offline: 连续失败 ≥ max(3, retry_count+1) 个轮询周期
    offline --> online: 任意一次读取成功
    online --> unknown: 设备停用（enabled=0）
    offline --> unknown: 设备停用（enabled=0）
```

- 判离线只看「连续失败轮询周期数」，单次超时 / 偶发抖动不翻转状态（「不误判下线」纪律，与 ops 采集一致）。
- 全部点位失败与连接失败同样计入失败周期；部分点位失败时设备保持 `online`，失败点位 `quality='bad'`，不影响其它点位。
- `enabled=0` 时调度任务退出、不产生状态翻转；重新启用后先 `unknown` 再按首次结果迁移。

### 3.8 表关系

```mermaid
erDiagram
    scada_device ||--o{ scada_point : "device_id"
    scada_point ||--|| scada_point_snapshot : "point_id"
    scada_screen ||--o{ scada_screen_version : "screen_id"
    scada_device ||--o{ scada_command_log : "device_id"
    scada_point ||--o{ scada_command_log : "point_id"
    scada_screen ||--o{ scada_command_log : "screen_id"
    assets ||--o{ scada_device : "asset_id（软引用）"
```

---

## 4. 源设备注册流程

### 4.1 注册向导（4 步）

```mermaid
flowchart TD
    A[1. 基本信息<br/>编码/名称/类型/分组/关联资产] --> B[2. 协议与连接<br/>协议表单 + endpoint + 认证 + 轮询参数]
    B --> C[3. 探测<br/>POST /api/scada/devices/test（草稿，不落库）]
    C -->|ok| D[保存设备]
    C -->|失败| B
    D --> E[4. 配置测点<br/>手动新增 / 点表导入]
    E --> F[立即采集验证<br/>POST /api/scada/devices/{id}/collect]
```

- 协议表单由 `GET /api/scada/protocols` 返回的 `ProtocolDescriptor.configFields` 动态渲染，新增协议不需要改前端表单代码。
- 探测失败**不阻断**保存（现场可能暂时断电），但保存前必须通过参数与地址语法静态校验；前端明确提示「未探测通过」。
- `write_enabled` 默认关闭，开关旁固定提示「开启后画面按钮可向该设备写点位，所有写操作都会审计」。

### 4.2 端点 URI 规范

| 协议 | endpoint 示例 | 默认端口 | protocol_config 关键字段 |
| --- | --- | --- | --- |
| `modbus_tcp` | `tcp://192.168.10.21:502` | 502 | `unitId`（默认 1）、`maxRegistersPerRead`（默认 120） |
| `modbus_rtu` | `rtu:///dev/ttyUSB0` | — | `baudRate` / `dataBits` / `parity` / `stopBits` / `unitId` |
| `mqtt` | `mqtt://broker.local:1883` 或 `mqtts://broker.local:8883` | 1883 / 8883 | `clientId`、`topics[]`（最多 16 个过滤器）、`qos` |
| `opc_ua` | `opc.tcp://plc.local:4840` | 4840 | `securityPolicy`、`securityMode`、`sessionTimeoutMs` |
| `s7` | `s7://192.168.10.30:102` | 102 | `rack` / `slot` |
| `iec104` | `iec104://192.168.10.40:2404` | 2404 | `commonAddress` |
| `dlt645` | `rtu:///dev/ttyUSB1` | — | 串口参数 + `meterAddress` |
| `http_webhook` | `https://api.example.com/telemetry` | 443 | `headers`（仅非敏感头）；点位地址写 JSONPath；认证走 `auth` |
| `simulator` | `sim://local` | — | 无（数据模式写在点位地址里，见 §5.4） |

- 端点统一小写 scheme，保存前由驱动 `validate_endpoint` 归一化（补默认端口）。
- IPv6 用 `tcp://[fe80::1]:502` 形式；主机名解析失败在探测阶段报中文错误。

### 4.3 认证方式（`auth_type`）

| auth_type | 适用协议 | `auth_config_enc` 解密后 JSON 字段 | credential_hint 示例 |
| --- | --- | --- | --- |
| `none` | modbus_tcp / modbus_rtu / simulator | —（NULL） | NULL |
| `username_password` | mqtt / opc_ua / http_webhook | `{ "username", "password" }` | `用户名/密码已保存` |
| `token` | mqtt / http_webhook | `{ "token" }` | `访问令牌已保存` |
| `tls_ca` | mqtt / opc_ua / http_webhook | `{ "caPem" }` | `自定义 CA 证书已保存` |
| `tls_mutual` | mqtt / opc_ua / http_webhook | `{ "caPem", "certPem", "keyPem" }` | `CA/客户端证书/私钥已保存` |

- 只接受 **PEM 原文**，不接受后端主机文件路径（避免把「设备注册」变成任意文件读取入口）。
- 更新设备时 `auth` 传 `null` 表示沿用已存凭证（与 `ops_connection` 行为一致）；切换 `auth_type` 必须重新提交凭证。
- DTO 的 `Debug` 对凭证字段全掩码；`ScadaDeviceView` 永不包含明文。

### 4.4 探测与立即采集

- `POST /api/scada/devices/test`（草稿）：请求体为设备输入（含明文凭证），仅用于本次连接，不落库、不打日志、不回显；返回 `ScadaProbeResult { ok, message, latencyMs, protocol }`。
- `POST /api/scada/devices/{id}/test`：使用库内已存密文探测。
- `POST /api/scada/devices/{id}/collect`：立即执行一次采集，返回 `ScadaCollectResult { total, success, failed, durationMs }`，同时刷新 `PointCache` 与快照表；与调度器共用设备锁，避免串口 / 单连接并发。
- 探测只验证「能连上 + 协议握手 / 读一个默认地址」；点位地址正确性由「立即采集」按点位逐条验证，失败点位在返回中给出 `pointKey + 错误原因`（不泄凭证）。

### 4.5 测点管理与点表导入

- 测点 CRUD 内嵌在设备详情抽屉中（`/scada/devices` 页面右侧），也可独立页面 `/scada/points?deviceId=`。
- 地址格式在输入框实时校验（调用 `validate_address` 纯函数 / 后端校验），并展示当前协议的地址示例。
- **点表导入（P1，Phase 4）**：`POST /api/scada/points/import?deviceId=&dryRun=true|false`，接受 CSV 或 JSON 数组，列：`pointKey, pointName, address, dataType, access, scale, offset, minValue, maxValue, deadband, unit, precision`；单次上限 5000 行；`dryRun=true` 返回逐行校验报告（重复 key / 非法地址 / 类型非法），确认后再提交；导入在同事务内软删旧点？**不**——只做 upsert，不删除既有测点。
- 删除测点用软删；画面绑定引用已删点位时运行态显示占位文本（`--`），不报错、不白屏。

### 4.6 设备与资产台账关联

- 表单可选绑定资产（`assetId`），列表支持按资产过滤；后端仅存软引用，不做外键与级联。
- 列表返回 `assetId`（字符串化，遵循 `i64_to_string`），资产名称由前端按需拉取现有资产接口或后端 join 视图返回（Phase 1 先返回 `assetId`，Phase 2 视性能补名称）。

---

## 5. 通讯协议接入设计

> **修订 2（2026-12-15）**：平台**不做现场协议直采**（不实现 Modbus/RTU/CAN/EtherCAT 等驱动；OPC UA Server 在 EdgeCtrl）；`simulator` 仅作为开发/演示自测开关，默认关闭、生产不启用（可最终移除）。现场协议采集由 EdgeCtrl 插件承担，采集结果归一化为 OPC UA 地址空间树；平台通过 ingest 推送获取点位值并展示。

### 5.1 协议驱动模型（`crates/device`，零 IO）

```rust
// crates/device/src/lib.rs（示意，最终以实现为准）
#[async_trait]
pub trait ProtocolDriver: Send + Sync {
    fn descriptor(&self) -> ProtocolDescriptor;
    /// 探测：能建连并完成协议握手 / 一次最小读取
    async fn probe(&self, cfg: &DeviceConfig) -> Result<ProbeReport, DeviceError>;
    /// 批量读取（调度器按设备锁串行调用）
    async fn read_points(
        &self,
        cfg: &DeviceConfig,
        points: &[PointDef],
    ) -> Vec<PointReading>;
    /// 写单点（仅 access = rw/w 且设备 write_enabled = 1 时会被调用）
    async fn write_point(
        &self,
        cfg: &DeviceConfig,
        point: &PointDef,
        value: &PointValue,
    ) -> Result<(), DeviceError>;
    /// 纯函数地址校验，供 service 保存前调用，也供前端提示复用
    fn validate_address(
        &self,
        address: &str,
        meta: Option<&serde_json::Value>,
    ) -> Result<(), String>;
}
```

- `ProtocolDescriptor { code, label, transport, mode, defaultPort, addressExample, addressSyntax, configFields, authTypes, supportsWrite, stage }`：前端据此渲染协议表单与地址提示，等价于 ops 的 `GET /api/ops/providers`。
- 数据结构：`DeviceConfig`（含 `auth: Option<AuthPayload>`，`Debug` 掩码）、`PointDef`、`PointValue`（`Bool` / `I64` / `F64` / `Str`）、`PointReading { point_id, raw, value, quality, ts }`、`Quality`。
- 订阅型协议（MQTT / OPC UA Subscription）额外实现 `ProtocolSubscription`（长连接 + 回调通道）；`scada_runtime` 按 `descriptor.mode = poll | subscribe` 选择调度方式，V1 MQTT 用 subscribe，其余用 poll。

### 5.2 crate 划分与依赖约束

| crate | 职责 | 依赖约束 |
| --- | --- | --- |
| `crates/device` | trait / 类型 / 字节序与类型解码工具 / **内置模拟器驱动**（无第三方协议库） | 仅 `serde` / `thiserror` / `tokio` / `tracing` / `async-trait` 等基础依赖；零 DB / 零 HTTP |
| `crates/device-modbus` | Modbus TCP（V1.0）；Modbus RTU（Phase 4） | 仅在该 crate 引入 Modbus / 串口依赖 |
| `crates/device-mqtt` | MQTT 订阅采集（Phase 4） | 仅在该 crate 引入 MQTT 客户端依赖 |
| `device-opcua` / `device-s7` 等 | Phase 4 评估后再建 | 重依赖（如 OPC UA）用手册 feature 或独立编译单元，避免拖慢桌面构建 |

- 根 `Cargo.toml` 的 `[workspace.dependencies]` 统一登记内部 crate 与第三方协议驱动；候选第三方 crate（如 Modbus 的 `tokio-modbus`、MQTT 的 `rumqttc`、串口的 `serialport`、OPC UA 的 `opcua`、S7 的 `s7-client`）**必须在 Phase 0 联网核验版本、许可证、维护状态与编译体积后再定版**，未核验不写入依赖表。
- `service` 通过 `DriverRegistry`（`protocol code -> Arc<dyn ProtocolDriver>`）注册驱动；未启用对应 crate feature 时，协议列表不包含该协议，保存设备返回「当前构建不支持该协议」。

### 5.3 采集调度器（`service::scada_runtime`）

- 运行态结构：`ScadaRuntime { cache: DashMap<i64, PointState>, events: broadcast::Sender<ScadaEvent>, tasks: HashMap<i64, JoinHandle<()>>, device_locks: DashMap<i64, Arc<tokio::sync::Mutex<()>>> }`。
- 启动：读取 `scada_device.enabled=1` 的设备与 `scada_point.enabled=1` 的点位，按设备 spawn 采集任务；每个设备任务循环：
  1. 获取设备锁（与手动 `collect` / 写点位互斥）；
  2. `driver.read_points()`（协议内部按寄存器连续性分批，V1 简化为整批）；
  3. 归一化（§5.5）→ 更新缓存 → 发布 `ScadaEvent::PointChanged`（死区过滤后）；
  4. 计数成功 / 失败，按 §3.7 维护在线状态，写 `last_collect_at` / `last_error`；
  5. 按 `poll_interval_ms` 等待（可被 `CancelToken` 打断）；连续失败时退避到最多 30s，成功后恢复原周期；
  6. 按 `SCADA_POINT_SNAPSHOT_FLUSH_SECS` 周期落快照。
- 设备 / 测点变更：service 在事务提交后调用 `runtime.reload_device(device_id)`（先停旧任务再按新配置启动），不重启进程。
- 优雅退出：收到关停信号 → 取消所有任务 → 设备锁内等当前读写完成 → 落快照 → 结束；不留下孤儿连接 / 串口句柄。
- 上限保护：单设备测点 ≤ 2000、最小轮询周期 200ms、并发设备 ≤ `SCADA_DEVICE_MAX_CONCURRENCY`（默认 32）；超限在保存 / 启动时报中文错误。

### 5.4 协议清单、地址语法与分期

| 协议 | 模式 | 分期 | 地址语法示例 | 读写能力 |
| --- | --- | --- | --- | --- |
| `modbus_tcp` | poll | V1.0（Phase 1） | `4x:40001`（保持寄存器 40001=偏移 0）、`3x:30001`（输入寄存器）、`1x:10001`（离散输入）、`0x:00001`（线圈） | 读 FC01/02/03/04；写 FC05/06/15/16 |
| `simulator` | poll | V1.0（Phase 1，内置） | `sine:0..100:10s` / `counter` / `random:0..50` / `const:23.5`；写操作后返回写入值 | 读写均可，用于无硬件联调与审计测试 |
| `mqtt` | subscribe | V1.1（Phase 4） | `devices/pump1/state#$.sensors.temp`（`topic#JSONPath`，无路径时整段按数字解析） | 读（订阅）；写需协议支持命令主题（P2） |
| `modbus_rtu` | poll | P1（Phase 4） | 同 `modbus_tcp`（如 `4x:40001`） | 同 Modbus TCP |
| `opc_ua` | poll / subscribe | P1（Phase 4 评估） | `ns=2;s=Line1.Pump1.Speed` | 读；写（Write service）P2 |
| `s7` | poll | P2 | `DB1.DBW0` / `DB1.DBD4` / `M10.0` / `I0.0` / `Q0.0` | 读写（需评估库能力） |
| `iec104` | subscribe | P2 | `IOA:1001` + 类型标识配置 | 读；写（遥控）P2 |
| `dlt645` | poll | P2 | `DI:02010100`（正向有功总电能） | 读为主 |
| `http_webhook` | poll | P2 | `GET https://...` + JSONPath | 写不做 |

> 版本口径：**V1 = V1.0（Phase 1：Modbus TCP + 模拟器）+ V1.1（Phase 4：MQTT）**；其余协议按 P1 / P2 优先级在独立 crate 中逐步扩展。

- 多寄存器数值类型通过 `address_meta.byteOrder`（`ABCD` / `CDAB` / `BADC` / `DCBA`）+ `address_meta.wordCount` 解释；`int64` / `float64` 占 4 个寄存器。
- Modbus 批量读取合并连续地址、单次读取寄存器数不超过 `maxRegistersPerRead`（默认 120）；地址不连续时自动拆批。
- MQTT 一个设备可配置多个 topic 过滤器；点位解析失败置 `quality='bad'` 并记 `last_error`，不影响同设备其它点位。
- 协议实现不得在 `protocol_config` / 日志 / 错误文本中出现口令、Token、私钥。

### 5.5 数据归一化管线

```text
原始字节/JSON
  → 按 data_type + byteOrder 解码（bool / int16 / uint16 / int32 / uint32 / int64 / float32 / float64 / string）
  → 工程量换算：engineering = raw * scale + offset
  → 范围标记：超出 [min_value, max_value] 仅将 quality 置 uncertain（不截断数值）
  → 死区过滤：|new - last| <= deadband 且新 quality == 旧 quality 时，不更新缓存、不推送事件
  → 写入 PointCache：{ value, raw, quality, ts, lastAttemptAt }
  → 发布 ScadaEvent::PointChanged（供 WS Hub 批量推送）
```

- 读取失败：保留上一次 `good` 值不清零，`quality` 置 `bad`，更新 `lastAttemptAt`；超过 3 个轮询周期未成功 → `quality='stale'`（前端可显示灰化 / 删除线样式）。
- 换算只在后端做一次；绑定的 `transform` 默认禁用（避免双重 scale），仅保留展示精度 / 单位覆盖。

### 5.6 写点位（反向控制）链路

```mermaid
sequenceDiagram
    participant UI as 运行态画面
    participant API as API / scada_routes
    participant SVC as control_service
    participant RT as scada_runtime
    participant DRV as 协议驱动
    participant LOG as scada_command_log
    UI->>API: POST /api/scada/actions {screenId, pointId, value, clientRequestId}
    API->>SVC: 校验权限 scada:control:write
    SVC->>SVC: 闸门：SCADA_CONTROL_ENABLED / write_enabled / access / min-max
    SVC->>LOG: INSERT result = pending
    SVC->>RT: write_point(deviceId, pointId, value)
    RT->>DRV: 设备锁内 write_point（超时 + 重试）
    DRV-->>RT: Ok / Err
    RT-->>SVC: 结果 + 立即回读该点刷新缓存
    SVC->>LOG: UPDATE result = success / failed, completed_at
    SVC-->>UI: ScadaActionResult
```

- 幂等：`clientRequestId`（前端 UUID）唯一索引；重复请求直接返回已有日志结果，不重复下发。
- 频率限制：单用户默认 30 次/分钟（`SCADA_CONTROL_RATE_PER_MIN`），超限返回 429 中文提示，并记 `rejected` 日志。
- 拒绝也要落日志：`error_message` 记录被哪道闸门拒绝（中文），便于审计追溯。
- 写成功不直接伪造读值；写后触发一次该点读取刷新 `PointCache`，前端仍以实时推送为准。

### 5.7 协议接入安全

- 凭证只存 `auth_config_enc`（AES-256-GCM），接口只回 `credential_hint`；探测 / 采集错误统一脱敏函数处理后再返回。
- TLS 默认校验证书与主机名（`tlsVerifyHostname` 可从 `protocol_config` 显式关闭并在 UI 标注风险）；证书只收 PEM 原文。
- 端点准入：协议 scheme 白名单（拒绝 `file://` 等）；可选 `SCADA_ALLOWED_CIDRS` 限制允许连接的目标网段（留空 = 不限制；生产建议配置内网段，思路同 `DESKTOP_ALLOWED_CIDRS`）。
- 串口：`SCADA_SERIAL_ALLOWLIST` 默认 `/dev/ttyUSB*,/dev/ttyS*,/dev/ttyAMA*`，设备路径必须命中前缀白名单；空串表示禁用全部串口连接。
- 资源保护：默认超时 1s、单次响应 / 载荷大小上限（MQTT 单消息 256KB）、单设备测点数上限、轮询最小间隔 200ms、并发设备上限。
- 浏览器侧永远拿不到任何设备或 Broker 凭证；运行态所有实时数据都来自后端 WS / 快照接口。

---

## 6. Meta2d.js 2.0 组态画布

### 6.1 依赖与加载策略

- 依赖：`apps/web/package.json` **精确锁定** `"@meta2d/core": "2.0.1"`（不写 `^`）；`@meta2d/chart` / `@meta2d/form` 仅在明确需要图表 / 表单图元时再按需评估，不预先引入。
- 禁止引入 `meta2d.js@2.0.1` 浏览器整包（约 16MB）；只用 `@meta2d/core` 的 ESM 入口并做动态 `import()`。
- 加载入口唯一：`components/scada/meta2d/loader.ts`
  - 模块级 Promise 单例：`let loading: Promise<Meta2dModule> | null`；
  - 调用前判断 `customElements.get('le5le-meta2d')`，避免 StrictMode 双挂载 / 热更新重复注册自定义元素；
  - 首次加载时执行 `createMeta2d()`（幂等包装，若已有实例不重复创建），再取 `document.querySelector('le5le-meta2d')`；
  - 如 2.0 需要 `setMeta2dInitializer` 注入（自定义图元 / 资源路径），在同一处集中处理；
  - 所有方法签名（`open` / `setMode` / `destroy` / `resize` / 图元更新方法）在 Phase 0 以安装后的 `node_modules/@meta2d/core/index.d.ts` 为准核对后再写业务代码。
- 加载失败兜底顺序：① 默认动态 import → ② 配置 `transpilePackages: ['@meta2d/core']`（`next.config`）→ ③ 以本地静态脚本 / 动态 `<script>` 方式加载打包后的浏览器产物（仅最后手段，需同步评估 CSP）。
- 打包与运行时约束（Phase 0 必须验证）：
  - Next.js 16（Turbopack）+ `output: 'export'` 下 Worker 产物能否正确输出、路径是否带 basePath；
  - Tauri WebView CSP 需允许 `worker-src blob:`、`script-src` 所需来源、`connect-src 'self' ws: wss:`（具体在 `apps/backend/src-tauri` 的 CSP 配置 / capabilities 中核实）；
  - 路由级代码分割：仅 `/scada/editor` 与 `/scada/view` 引用画布组件，其它页面零加载。

### 6.2 `ScadaCanvas` 封装

文件：`apps/web/src/components/scada/ScadaCanvas.tsx`（`'use client'`）、`meta2d/loader.ts`、`meta2d/types.ts`、`meta2d/bindings.ts`、`meta2d/pens.ts`。

```ts
export interface ScadaCanvasProps {
    mode: 'edit' | 'view';
    graph?: Meta2dGraph | null;
    bindings?: ScadaBinding[];
    initialValues?: Map<string, PointSample>;
    onReady?: (handle: ScadaCanvasHandle) => void;
    onGraphChange?: (graph: Meta2dGraph) => void;
    onSelectionChange?: (penIds: string[]) => void;
    onPenAction?: (penId: string) => void;
    className?: string;
}

export interface ScadaCanvasHandle {
    open(graph: Meta2dGraph): Promise<void>;
    exportGraph(): Promise<Meta2dGraph>;
    setMode(mode: 'edit' | 'view'): void;
    applyBindings(bindings: ScadaBinding[], values: Map<string, PointSample>): void;
    resize(): void;
    destroy(): void;
}
```

实现要点（对齐 `BpmnCanvas.tsx` 既有范式）：

- `callbacksRef` 保存最新回调，避免回调变化触发画布重初始化；
- `useEffect` 内异步加载 → 挂载 `ResizeObserver` → `onReady(handle)`；cleanup 先置 `disposed` 标志、断开 observer、调用 `destroy()`、清空单例引用（若需）；React StrictMode 二次执行不得残留两个画布实例 / Worker；
- 运行态数值更新**不调用 `open()`**，只按绑定改图元属性（避免整画面重绘与闪烁）；切换画面 / 重新发布才 `open()`；
- `mode='view'` 时使用 Meta2d 的只读 / 预览模式（`Mode.View` 或等价 API，以 `index.d.ts` 为准），禁用拖动、缩放控制点与右键菜单；
- 画布容器尺寸随父容器自适应，`ResizeObserver` 回调里调用 `resize()`（节流到 rAF）。

### 6.3 编辑器 `/scada/editor?id=`

布局：顶部工具栏 + 左侧图元 / 数据点面板 + 中间画布 + 右侧属性与绑定面板。

| 区域 | 功能 |
| --- | --- |
| 工具栏 | 返回列表、保存（Ctrl+S）、发布、预览运行态、撤销 / 重做（Meta2d 内置能力）、缩放、网格 / 吸附开关、画布尺寸设置 |
| 图元面板 | 基础图元（矩形、圆、文本、图片、线）+ SCADA 图元库（§6.8）+ 自定义图片上传（P1） |
| 数据点面板 | 设备树（`scada_device`）→ 点位列表（`scada_point`）；支持按编码 / 名称搜索；拖拽 MIME 为 `application/scada-point`（与 `BpmnCanvas` 的 `application/assets-node` 同思路），拖到画布生成已绑定的图元，或拖到已选图元完成绑定 |
| 属性面板 | 选中图元的基础属性 + 绑定编辑（点位、属性、格式、阈值状态、动作按钮） |
| 画布 | Meta2d 编辑模式；选中图元高亮出现绑定角标（已绑定点位数量） |

- 打开流程：`GET /api/scada/screens/{id}` → `ScadaCanvas` `open(graphJson)` → 应用 `bindingsJson`（编辑态可展示最近快照值预览，可选）。
- 保存：`PUT /api/scada/screens/{id}`，请求体含 `screenName / width / height / graphJson / bindingsJson / expectedCurrentVersion`；服务端校验 JSON 大小与绑定合法性后 `current_version += 1`；版本冲突返回 409「画面已被他人修改，请刷新后重试」。
- 发布：`POST /api/scada/screens/{id}/publish`，请求体 `{ changeNote }`；服务端执行「脚本剥离 + 绑定校验（§6.5）+ 生成 `scada_screen_version`」；返回 `{ versionNo, warnings[] }`（绑定到已删点位等给 warning 不阻断）。
- 预览：新窗口打开 `/scada/view?id={id}&preview=1`，`preview=1` 读草稿（需要 `scada:screen:update` 权限），否则读已发布版本。
- 限制：`graph_json` ≤ 5MB、`bindings_json` ≤ 500 条、单画面图元 ≤ 2000；超限在保存前提示。
- 路由用查询参数而非动态段（静态导出约束）：`/scada/screens` → `/scada/editor?id=xxx`。

### 6.4 运行态 `/scada/view?id=`

- 只读加载已发布版本：`GET /api/scada/screens/{id}/runtime` 一次返回 `{ screen, graphJson, bindingsJson, points[], devices[] }`（`points` 来自 `PointCache` / 快照，只包含本画面绑定的点位）；未发布返回 404 中文提示「画面尚未发布」。
- 打开画布 → `open()` → `applyBindings()` 应用首屏值 → `POST /api/scada/screens/{id}/ws-ticket` 换票 → 建 WS → `useScadaRealtime` 增量应用。
- 画面适配：默认按容器等比缩放（fit），支持 1:1 / 适应宽度 / 全屏（Fullscreen API）；窗口变化 `ResizeObserver` 重算。
- 状态提示：右上角连接状态（实时 / 轮询 / 重连中 / 已断开）+ 最近更新时间；超过 3 个推送周期无数据加「数据已过期」标记（不隐藏旧值）。
- 收到 `screen_updated`（他人重新发布）时只显示可关闭提示条「画面已更新，点击刷新」，不自动强刷（避免操作员正在观察时画面跳变）。
- 控制按钮点击：若绑定含 `action`，先弹二次确认（显示设备、点位、写入值），确认后调用 `POST /api/scada/actions`；无权限或开关关闭时按钮直接不渲染（不是 disabled，避免暴露入口，与 ops 终端按钮处理一致）。

### 6.5 绑定 DSL（`bindings_json`）

```ts
export interface ScadaBinding {
    id: string;
    penId: string;
    pointId: string;
    property:
        | 'text'
        | 'value'
        | 'color'
        | 'background'
        | 'visible'
        | 'opacity'
        | 'rotate'
        | 'progress'
        | 'image'
        | 'active';
    format?: { precision?: number; unit?: string; prefix?: string; suffix?: string; nullText?: string };
    transform?: { scale?: number; offset?: number }; // 默认禁用（后端已做工程量换算），仅 UI 微调
    states?: Array<{
        when: {
            op: 'lt' | 'lte' | 'gt' | 'gte' | 'eq' | 'ne' | 'between' | 'outside' | 'bool';
            value?: number | string | boolean;
            min?: number;
            max?: number;
        };
        style: { color?: string; background?: string; opacity?: number; text?: string; image?: string };
    }>;
    action?: {
        type: 'write_point';
        pointId: string;
        value: string | number | boolean;
        valueFrom?: 'fixed' | 'input';
        confirmText?: string;
    };
}
```

| property | 作用对象（按图元类型映射） | 说明 |
| --- | --- | --- |
| `text` / `value` | 文本、数值、仪表盘文字 | 按 `format` 格式化（`precision` 缺省取测点 `precision`，`unit` 缺省取测点 `unit`，空值显示 `nullText` 默认 `--`） |
| `color` / `background` | 图元主色 / 填充色 | 由 `states` 首个命中项决定；支持十六进制色值 |
| `visible` / `opacity` | 显隐 / 透明度 | `visible` 接 bool（0 / 非 0 也可） |
| `rotate` | 旋转角度 | 经 `transform.scale` / `offset` 映射（如 0~100 → 0~360） |
| `progress` | 自定义图元液位 / 进度 | 0~1 或 0~100，按图元定义 |
| `image` | 图片图元 / 自定义图元状态图 | 仅允许站内上传资源 / data URL，禁止外链 http(s) |
| `active` | 指示灯、按钮激活态 | bool；按钮可同时挂 `action` |

- `states` 按数组顺序求值，**首个命中生效**；都不命中时用图元自身默认样式。`between` 为闭区间 `[min, max]`，`outside` 为区间外。
- 绑定目标属性名与 Meta2d 图元字段的映射集中在 `meta2d/bindings.ts` + `meta2d/types.ts`，**不得散落在页面组件中**；这样 Meta2d 升级时只改一处。
- 示例：

```json
[
  {
    "id": "b-1",
    "penId": "pen-temp-1",
    "pointId": "1930000000000000001",
    "property": "value",
    "format": { "precision": 1, "unit": "°C" },
    "states": [
      { "when": { "op": "gte", "value": 80 }, "style": { "color": "#e03131" } },
      { "when": { "op": "gte", "value": 60 }, "style": { "color": "#f08c00" } }
    ]
  },
  {
    "id": "b-2",
    "penId": "pen-pump1-btn",
    "pointId": "1930000000000000002",
    "property": "active",
    "action": {
      "type": "write_point",
      "pointId": "1930000000000000002",
      "value": true,
      "valueFrom": "fixed",
      "confirmText": "确认启动 1# 泵？"
    }
  }
]
```

- **发布时校验与净化**（服务端 `scada_screen_service::publish`）：
  1. 递归遍历 `graph_json`：删除 `scripts` / `script` / `events` / `actions` 中任何可执行脚本字段与 `javascript:` 等危险 URL；
  2. `bindings_json` 只允许上表字段，`property` / `op` / `action.type` 走白名单枚举；
  3. `action.type='write_point'` 的 `pointId` 必须存在且 `access` 允许写（否则 warning，运行时按钮不可用）；
  4. 图片资源只允许 `data:image/*` 或站内路径；
  5. 任意校验失败返回 400 中文原因，不生成版本。

### 6.6 实时通道协议

**票据与升级（沿用仓库既有「Bearer 换票 → 带 ticket 升级 WS」模式）**：

1. `POST /api/scada/screens/{id}/ws-ticket`（Bearer 鉴权，权限 `scada:screen:view`）→ `{ ticket, expiresIn }`；票据一次性、TTL 默认 60s（`SCADA_WS_TICKET_TTL_SECS`），绑定 `user_id + tenant schema + screen_id`，只进 query、不落日志。
2. `GET /api/scada/screens/{id}/ws?ticket=...` → 101 升级；校验票据后销毁票据。

**服务端推送帧（JSON 文本帧）**：

| type | 载荷 | 说明 |
| --- | --- | --- |
| `snapshot` | `{ screenId, publishedVersion, points: [{ pointId, value, quality, ts }], devices: [{ deviceId, status }] }` | 建连后首帧（或广播滞后补发） |
| `points` | `{ ts, items: [{ pointId, value, quality, ts }] }` | 按 `SCADA_WS_PUSH_INTERVAL_MS`（默认 200ms）批量推送；只含本画面绑定的点位 |
| `device_status` | `{ deviceId, status, ts }` | 设备在线状态变化 |
| `screen_updated` | `{ publishedVersion }` | 画面被重新发布（提示条用，不自动刷新） |
| `pong` | `{ ts }` | 回应客户端 `ping` |
| `error` | `{ code, message }` | 中文错误提示 |

**客户端发送帧**：`{"type":"ping"}`（每 25s，服务端回 `pong`；超时由客户端按断线处理）。

- WS Hub 实现：`api/src/scada_routes.rs` 内维护 `HashMap<screen_id, Vec<Sender>>` 或 `tokio::sync::broadcast` 订阅；从 `scada_runtime` 的 `broadcast` 接收 `PointChanged` / `DeviceStatusChanged`，按画面绑定点位过滤 + 定时批量发送；`broadcast` 接收滞后（`Lagged`）时直接补发一帧 `snapshot`，不静默丢数据。
- 轮询降级：`GET /api/scada/screens/{id}/snapshot` 返回与 `snapshot` 帧同构数据；前端在 WS 不可用 / 断开期间每 5s 轮询一次（`SCADA_VIEW_POLL_INTERVAL_MS` 可配）。
- 重连：指数退避 1s → 2s → 4s → 8s → 16s → 上限 30s（加 ±20% 抖动）；重连成功先应用 `snapshot` 再进入增量；组件卸载 / 路由切换立即关闭 WS 并清定时器。

### 6.7 前端 Hook 与绑定应用

- `apps/web/src/hooks/useScadaRealtime.ts`：

```ts
export type ScadaRealtimeStatus = 'idle' | 'connecting' | 'online' | 'polling' | 'offline';

export function useScadaRealtime(options: {
    screenId: string | null;
    enabled: boolean;
    onSnapshot: (data: ScadaSnapshot) => void;
    onPoints: (items: PointSample[]) => void;
    onDeviceStatus?: (item: DeviceStatusSample) => void;
    onScreenUpdated?: (publishedVersion: number) => void;
}): {
    status: ScadaRealtimeStatus;
    lastUpdateAt: number | null;
    reconnectCount: number;
    refresh: () => void;
};
```

  - 内部状态机：`idle → connecting`（POST 换票 → 建 WS）→ `online`（收到首帧 snapshot）→ WS 断开 / 失败 → `polling`（立即轮询 + 退避重连）→ 连续失败超阈值 → `offline`（继续慢速重试）；
  - `onSnapshot` / `onPoints` 用 ref 保存最新回调（避免依赖变化重连）；
  - cleanup：关闭 WS、`clearTimeout/clearInterval`、`AbortController.abort()` 所有在途请求；StrictMode 二次挂载不产生双连接。
- `components/scada/meta2d/bindings.ts`（**纯函数，Jest 直接单测，不依赖 Meta2d**）：
  - `indexBindings(bindings): Map<string, ScadaBinding[]>`（按 `penId` 分组）；
  - `formatPointValue(binding, sample): string`（含 `precision` / `unit` / `prefix` / `suffix` / `nullText`）；
  - `matchState(state.when, value): boolean`；
  - `resolveBinding(binding, sample): ResolvedBindingProps`（text / color / background / visible / opacity / rotate / progress / image / active）；
  - `mergeSamples(prev, next): Map<string, PointSample>`（按 `ts` 新值覆盖旧值，忽略乱序旧帧）；
  - `diffPointSamples(prev, next): PointSample[]`（死区由后端处理，前端只按引用 / ts 判断变化）。
- 帧调度：`useScadaRealtime` 回调用 ref 累积到 `pendingSamples: Map`，每个动画帧最多应用一次 `requestAnimationFrame` → `handle.applyBindings(bindings, merged)`；同一帧内同一点多帧只保留最新。
- 画布更新入口只有 `ScadaCanvasHandle.applyBindings`；页面不直接触碰 Meta2d 实例。

### 6.8 自定义图元（SCADA 图元库）

- 注册集中在一处：`components/scada/meta2d/pens.ts`，在 loader 解析完成后只注册一次（模块级 `registered` 标志，防 StrictMode 重复注册）；命名统一前缀 `scada-`，写入 `graph_json` 的 `name` 字段保持稳定。
- V1.0 首批图元：

| 图元 name | 用途 | 可绑定属性 |
| --- | --- | --- |
| `scada-indicator` | 指示灯（运行 / 停止 / 故障） | `active` / `color` |
| `scada-button` | 控制按钮（带确认动作） | `active` / `text` + `action.write_point` |
| `scada-gauge` | 数值 / 仪表盘 | `value` / `color` + `states` |
| `scada-tank` / `scada-pipe` / `scada-pump` / `scada-valve` | P1 工艺图元库 | `progress` / `color` / `rotate` / `active` |

- 图元绘制优先用 Meta2d 自定义 pen 接口做矢量绘制（不依赖外链图片，打包离线可用）；具体注册 API（`registerPen` 或 2.0 等价物）以安装包 `index.d.ts` 为准。
- 图元 ID 由 Meta2d 生成（或前端 `crypto.randomUUID()` 兜底），绑定通过 `penId` 关联，修改图元名称不影响绑定。

---

## 7. 后端分层与接口契约

### 7.1 分层与文件清单

| 层 | 文件 | 职责 |
| --- | --- | --- |
| 数据迁移 | `crates/database/src/sql/scada_module_migration.sql` | 6 张表 + 索引 + COMMENT（§3） |
| 数据迁移挂载 | `crates/database/src/postgres.rs` | 新增 `migrate_tenant_scada_tables` / `migrate_all_tenant_scada_tables`；挂到 `init_tenant_tables`（新租户）与存量租户批量迁移 |
| 数据模型 | `crates/database/src/models.rs` | `ScadaDevice` / `ScadaPoint` / `ScadaPointSnapshot` / `ScadaScreen` / `ScadaScreenVersion` / `ScadaCommandLog`（大整数列按既有 `i64_to_string` 约定） |
| 菜单种子 | `crates/database/src/sql/public_initial_data.sql` | §8.5 的目录 / 菜单 / 按钮种子（幂等 `WHERE NOT EXISTS`，由 `init_public_default_data` 启动执行） |
| 协议契约 | `crates/device/` | `ProtocolDriver` / 数据类型 / 解码工具 / 内置 `simulator` 驱动；零 DB、零 HTTP |
| 协议驱动 | `crates/device-modbus/`（V1.0）、`crates/device-mqtt/`（V1.1） | 各自持有协议库依赖；`device` crate 不反向依赖 |
| 服务 | `crates/service/src/scada_device_service.rs` | 设备 / 测点 CRUD、草稿与已存设备探测、立即采集、凭证加解密、参数与地址校验 |
| 服务 | `crates/service/src/scada_runtime.rs` | 采集调度器、`PointCache`、设备在线状态、事件广播、快照刷新、设备锁 |
| 服务 | `crates/service/src/scada_screen_service.rs` | 画面 CRUD、草稿保存（乐观锁）、发布净化与版本快照、运行态聚合查询 |
| 服务 | `crates/service/src/scada_control_service.rs` | 写点位四道闸门、范围校验、幂等与频率限制、审计日志 |
| 服务 | `crates/service/src/scada_ticket.rs` | 一次性 WS 票据签发 / 消费（参照 `ssh_ticket` / `desktop_ticket`） |
| API | `crates/api/src/scada_routes.rs` | REST 路由 + WS 升级 + WS Hub（按画面订阅、批量推送、降级快照） |
| 鉴权 | `crates/api/src/authz.rs` | `ROUTE_PERMS` 登记 SCADA 路由权限点；WS 路由按既有票据模式登记以满足覆盖自检 |
| 文档 | `crates/apidoc` | 注册 `scada_routes` 的 utoipa schema / paths（若既有模块需要手工登记，则同步登记） |
| 路由装配 | `crates/server`（桌面与无头共用） | 挂载 `scada_routes`，与 `ops_routes` 同处；**不新增 Tauri 命令** |

### 7.2 REST 接口契约（命令名 = HTTP 路径 = service 函数，逐字对齐）

> **修订 2 新增接口**：Edge 管理 `/api/scada/edges*`（CRUD/test/sync/status）；推送入口 `POST /api/scada/edges/ingest/batch`（API Key 服务鉴权，`scada:edge:ingest`）；编排 `/api/scada/orchestrations*`（定义 CRUD/发布/执行/runs/取消）；OPC UA 代理 `/api/scada/edges/{edgeId}/opcua/{tree,nodes,mappings,export,import}`。详见契约文档 §7–§9。

通用约定：响应包装 `ApiResponse<T>`；路径 ID 用 `parse_id` 解析；操作人取自 `Extension<UserContext>`（服务身份可为空）；所有返回的 Snowflake ID 字符串化。

**协议与源设备**

| # | 命令名 | 方法与路径 | service 函数 | 权限点 | 入参 → 出参 |
| --- | --- | --- | --- | --- | --- |
| 1 | `get_scada_protocols` | `GET /api/scada/protocols` | `list_protocols` | `scada:device:list` | — → `Vec<ScadaProtocolView>` |
| 2 | `get_scada_devices` | `GET /api/scada/devices` | `list_devices` | `scada:device:list` | `keyword? protocol? status? enabled? assetId? parentId?` → `Vec<ScadaDeviceView>` |
| 3 | `get_scada_device` | `GET /api/scada/devices/{id}` | `get_device` | `scada:device:list` | id → `ScadaDeviceDetailView`（含测点列表） |
| 4 | `create_scada_device` | `POST /api/scada/devices` | `create_device` | `scada:device:create` | `ScadaDeviceInput` → `ScadaDeviceView` |
| 5 | `update_scada_device` | `PUT /api/scada/devices/{id}` | `update_device` | `scada:device:update` | id + `ScadaDeviceInput`（`auth=null` 沿用凭证） → `ScadaDeviceView` |
| 6 | `delete_scada_device` | `DELETE /api/scada/devices/{id}` | `delete_device` | `scada:device:delete` | id → `()`（软删；先停采集任务） |
| 7 | `test_scada_device_draft` | `POST /api/scada/devices/test` | `test_draft` | `scada:device:test` | `ScadaDeviceInput` → `ScadaProbeResult`（不落库） |
| 8 | `test_scada_device` | `POST /api/scada/devices/{id}/test` | `test_device` | `scada:device:test` | id → `ScadaProbeResult` |
| 9 | `collect_scada_device` | `POST /api/scada/devices/{id}/collect` | `collect_now` | `scada:device:collect` | id → `ScadaCollectResult` |

**测点**

| # | 命令名 | 方法与路径 | service 函数 | 权限点 | 入参 → 出参 |
| --- | --- | --- | --- | --- | --- |
| 10 | `get_scada_points` | `GET /api/scada/points` | `list_points` | `scada:point:list` | `deviceId? keyword?` → `Vec<ScadaPointView>` |
| 11 | `create_scada_point` | `POST /api/scada/points` | `create_point` | `scada:point:create` | `ScadaPointInput` → `ScadaPointView` |
| 12 | `update_scada_point` | `PUT /api/scada/points/{id}` | `update_point` | `scada:point:update` | id + `ScadaPointInput` → `ScadaPointView` |
| 13 | `delete_scada_point` | `DELETE /api/scada/points/{id}` | `delete_point` | `scada:point:delete` | id → `()`（软删；运行态绑定显示占位） |
| 14 | `import_scada_points` | `POST /api/scada/points/import` | `import_points` | `scada:point:import` | `deviceId + dryRun + rows[]` → `ScadaPointImportResult`（P1） |
| 15 | `get_scada_point_snapshot` | `GET /api/scada/points/snapshot` | `get_point_snapshot` | `scada:point:list` | `ids=id1,id2` → `Vec<ScadaPointSampleView>` |

**画面**

| # | 命令名 | 方法与路径 | service 函数 | 权限点 | 入参 → 出参 |
| --- | --- | --- | --- | --- | --- |
| 16 | `get_scada_screens` | `GET /api/scada/screens` | `list_screens` | `scada:screen:list` | `keyword? status?` → `Vec<ScadaScreenView>` |
| 17 | `get_scada_screen` | `GET /api/scada/screens/{id}` | `get_screen` | `scada:screen:list` | id → `ScadaScreenDetailView`（meta + 草稿 graph/bindings） |
| 18 | `create_scada_screen` | `POST /api/scada/screens` | `create_screen` | `scada:screen:create` | `ScadaScreenInput` → `ScadaScreenView` |
| 19 | `update_scada_screen` | `PUT /api/scada/screens/{id}` | `update_screen` | `scada:screen:update` | id + `ScadaScreenUpdateInput`（含 `expectedCurrentVersion`） → `ScadaScreenView`；冲突 409 |
| 20 | `delete_scada_screen` | `DELETE /api/scada/screens/{id}` | `delete_screen` | `scada:screen:delete` | id → `()`（软删；版本表保留） |
| 21 | `publish_scada_screen` | `POST /api/scada/screens/{id}/publish` | `publish_screen` | `scada:screen:publish` | id + `{ changeNote? }` → `ScadaPublishResult { versionNo, warnings[] }` |
| 22 | `get_scada_screen_versions` | `GET /api/scada/screens/{id}/versions` | `list_versions` | `scada:screen:list` | id → `Vec<ScadaScreenVersionView>`（P1） |
| 23 | `rollback_scada_screen` | `POST /api/scada/screens/{id}/rollback` | `rollback_screen` | `scada:screen:publish` | id + `{ versionNo, changeNote? }` → `ScadaPublishResult`（P1） |

**运行态与实时**

| # | 命令名 | 方法与路径 | service 函数 | 权限点 | 入参 → 出参 |
| --- | --- | --- | --- | --- | --- |
| 24 | `get_scada_screen_runtime` | `GET /api/scada/screens/{id}/runtime` | `get_runtime` | `scada:screen:view` | id + `preview=1?` → `ScadaRuntimeView { screen, graphJson, bindingsJson, points[], devices[] }` |
| 25 | `get_scada_screen_snapshot` | `GET /api/scada/screens/{id}/snapshot` | `get_snapshot` | `scada:screen:view` | id → `ScadaSnapshotView`（与 WS `snapshot` 帧同构，轮询降级用） |
| 26 | `create_scada_ws_ticket` | `POST /api/scada/screens/{id}/ws-ticket` | `create_ws_ticket` | `scada:screen:view` | id → `ScadaWsTicket { ticket, expiresIn }` |
| 27 | （WS，无命令名） | `GET /api/scada/screens/{id}/ws?ticket=...` | `subscribe_screen_events` | 票据鉴权（`ROUTE_PERMS` 登记 `scada:screen:view` 供自检，与 ssh/desktop 一致） | 101 升级；帧协议见 §6.6 |

**反向控制**

| # | 命令名 | 方法与路径 | service 函数 | 权限点 | 入参 → 出参 |
| --- | --- | --- | --- | --- | --- |
| 28 | `create_scada_action` | `POST /api/scada/actions` | `write_point_action` | `scada:control:write` | `{ screenId?, pointId, value, clientRequestId }` → `ScadaActionResult` |
| 29 | `get_scada_actions` | `GET /api/scada/actions` | `get_action_logs` | `scada:control:list` | `deviceId? screenId? result? from? to? limit?` → `Vec<ScadaCommandLogView>` |

> 路由说明：axum 中静态段优先于路径参数，`POST /api/scada/devices/test` 不会与 `GET/PUT /api/scada/devices/{id}` 冲突；按上表实现并以 `authz` 自检确认四处对齐。

### 7.3 权限点与 authz 登记

> **修订 2 新增权限点**：`scada:edge:{list,create,update,delete,test,sync,ingest}`、`scada:opcua:{list,create,update,delete}`、`scada:orchestration:{list,create,update,delete,publish,execute}`（写步骤权限点待确认，见契约 §13）；全部在 `ROUTE_PERMS`、`sys_menu`、`apidoc`、`httpAdapter` 四处对齐。

- 权限点（3 段式 `scada:资源:动作`）：

| 资源 | 动作 |
| --- | --- |
| `scada:device` | `list` / `create` / `update` / `delete` / `test` / `collect` |
| `scada:point` | `list` / `create` / `update` / `delete` / `import` |
| `scada:screen` | `list` / `create` / `update` / `delete` / `publish` / `view` |
| `scada:control` | `write` / `list` |

- `crates/api/src/authz.rs`：
  - `ROUTE_PERMS` 追加 §7.2 全部路由（含 WS 路径），权限点逐字一致；
  - 参照 SSH / 桌面 WS 路由的既有处理方式登记票据路由，确保 `audit_route_coverage()` 无「code-only 路由」；
  - 前端 `httpAdapter.COMMAND_ROUTE_MAP` 与后端路径逐字一致（§8.2）；
  - 每个权限点必须在 `public_initial_data.sql` 有 `sys_menu` 行承载（§8.5），否则非超管角色无法授予。

### 7.4 环境变量

| 变量 | 默认 | 说明 |
| --- | --- | --- |
| `LLM_KEY_ENCRYPT_KEY` | 无（既有） | 凭证 AES-256-GCM 主密钥；缺失时保存凭证直接报错 |
| `SCADA_ENABLED` | `true` | 模块总开关；`false` 时 SCADA 接口统一 503（中文提示） |
| `SCADA_CONTROL_ENABLED` | `false` | 反向控制总开关；默认关闭，与权限点、`write_enabled`、`access` 共同生效 |
| `SCADA_CONTROL_RATE_PER_MIN` | `30` | 单用户写点位频率上限（次 / 分钟） |
| `SCADA_WS_TICKET_TTL_SECS` | `60` | WS 票据有效期（单次消费） |
| `SCADA_WS_PUSH_INTERVAL_MS` | `200` | WS 点位批量推送聚合间隔 |
| `SCADA_VIEW_POLL_INTERVAL_MS` | `5000` | 前端轮询降级间隔（前端读取 / 构建期注入，或后端下发于 runtime 响应） |
| `SCADA_DEVICE_MAX_CONCURRENCY` | `32` | 并发采集设备上限 |
| `SCADA_OFFLINE_FAIL_THRESHOLD` | `3` | 判定离线所需连续失败周期数（实际取 `max(阈值, retry_count+1)`） |
| `SCADA_POINT_SNAPSHOT_FLUSH_SECS` | `30` | 快照表刷新周期 |
| `SCADA_POINT_MAX_PER_DEVICE` | `2000` | 单设备测点上限 |
| `SCADA_ALLOWED_CIDRS` | 空（不限制） | 可选：允许连接的设备网段，逗号分隔（如 `10.0.0.0/8,192.168.0.0/16`） |
| `SCADA_SERIAL_ALLOWLIST` | `/dev/ttyUSB*,/dev/ttyS*,/dev/ttyAMA*` | 串口设备路径前缀白名单；空串 = 禁用串口驱动 |

- 环境变量读取方式沿用 `crates/gateway/src/config.rs` / `MqConfig::from_env()` 的「启动时读一次 → 传配置」风格，不在热路径反复 `std::env::var`。
- `.env.toml` / `.env.example.toml` 同步补充 `[scada]` 段（如项目采用分段配置映射）。

### 7.5 错误与状态码约定

| 场景 | HTTP | 说明 |
| --- | --- | --- |
| 参数 / 地址语法 / 测点上限校验失败 | 400 | 中文原因，指明字段或 `pointKey` |
| 未登录 / 无权限 / 控制开关关闭 | 401 / 403 | 控制开关关闭返回 `SCADA_CONTROL_DISABLED` 中文提示 |
| 设备 / 测点 / 画面不存在或未发布 | 404 | 画面未发布：「画面尚未发布」 |
| 草稿保存版本冲突 | 409 | 「画面已被他人修改，请刷新后重试」 |
| 写点位频率超限 | 429 | 「操作过于频繁，请稍后再试」 |
| 模块关闭 | 503 | `SCADA_ENABLED=false` |
| 设备探测失败 | 200 | `ScadaProbeResult.ok=false` + 中文 `message`（与 ops 探测一致，不视为接口错误） |

- 所有错误与 `last_error` / 审计 `error_message` 经过统一脱敏函数（去除凭证、认证串、PEM 内容），并截断长度（如 500 字符）。

---

## 8. 前端设计

### 8.1 路由与页面

> **修订 2 新增/调整页面**：`/scada/devices` 采用 Tabs（通道管理/从站设备/点位配置/历史数据/告警日志）+ 左树右表布局；新增 `/scada/edges`（Edge 节点/在线/版本漂移/同步）、`/scada/opcua`（OPC UA 地址空间树 + 节点/映射编辑代理）、`/scada/monitor`（实时数据树/点位值 + 事件流）、`/scada/orchestrations` + `/scada/orchestrations/editor?id=` + `/scada/orchestrations/runs`。参考 EdgeCtrl 旧 Web UI 的布局信息架构；技术栈仍为 Next.js 静态导出 + Mantine + 平台 Layout/Sidebar（菜单由 sys_menu 下发），不照搬单文件 HTML/React UMD/Babel，不调用旧 `/api/devices`、`/api/bus/*`、`/api/opcua/*`、`/api/mappings`、`/api/tags`。

沿用 Next.js 静态导出约束：全部 `'use client'`，查询参数传 id（`/scada/editor?id=`、`/scada/view?id=`），不使用动态路由段。

| 路由 | 页面文件（`apps/web/src/app`） | 用途 | 主要权限 |
| --- | --- | --- | --- |
| `/scada` | `scada/page.tsx` | 重定向到 `/scada/screens` | — |
| `/scada/devices` | `scada/devices/page.tsx` | 源设备列表 + 注册向导 + 测点抽屉 + 探测 / 立即采集 | `scada:device:list` |
| `/scada/points` | `scada/points/page.tsx` | 测点总览（`?deviceId=` 可选过滤），支持点表导入 | `scada:point:list` |
| `/scada/screens` | `scada/screens/page.tsx` | 组态画面列表（新建 / 复制？—复制为 P1 / 编辑 / 发布 / 删除 / 打开运行态） | `scada:screen:list` |
| `/scada/editor` | `scada/editor/page.tsx` | Meta2d 2.0 画面编辑（`?id=`） | `scada:screen:list` + 保存需 `scada:screen:update` |
| `/scada/view` | `scada/view/page.tsx` | 运行态监视（`?id=`，`preview=1` 需 `scada:screen:update`） | `scada:screen:view` |
| `/scada/poc` | `scada/poc/page.tsx` | Phase 0 验证页（验证通过后保留为开发自检或删除） | 开发环境 |

- 侧边栏二级 / 三级菜单由后端 `/api/auth/menus` 下发，前端 Sidebar 只按既有机制渲染，**不硬编码 SCADA 菜单项**。
- 页面内输入 / 输出 / 错误提示全部中文；日期、状态、质量码沿用现有页面风格（如 `ops` 设备页）。

### 8.2 service 与 httpAdapter 映射

- 新增 `apps/web/src/services/scadaService.ts`，函数名与 §7.2 命令名一致（驼峰调用名 → 命令名映射），例如：
  - `getScadaProtocols()`（`get_scada_protocols`）
  - `getScadaDevices(params)`（`get_scada_devices`）
  - `testScadaDeviceDraft(input)`（`test_scada_device_draft`）
  - `collectScadaDevice(id)`（`collect_scada_device`）
  - `getScadaScreenRuntime(id, preview?)`（`get_scada_screen_runtime`）
  - `createScadaWsTicket(id)`（`create_scada_ws_ticket`）
  - `createScadaAction(input)`（`create_scada_action`）
  - 其余按 §7.2 全量补齐（共 29 个命令）。
- `apps/web/src/utils/adapters/httpAdapter.ts` 的 `COMMAND_ROUTE_MAP` 追加 §7.2 全部键，`method + path` 逐字对齐（含 `{id}` 占位符）；查询参数与请求体沿用既有 `utils/api.ts` 的命名转换约定（后端 DTO 扁平 `snake_case`），**不另造第二套约定**。
- WS URL 构造：`buildScadaWsUrl(screenId, ticket)` 与既有 `buildSshWsUrl` 同风格，基于同一 `API_BASE_URL`（`ws://` / `wss://` 自动切换），**不要**在 service 之外硬编码地址。
- 轮询间隔与推送间隔可由 `get_scada_screen_runtime` 响应的 `pollIntervalMs` / `pushIntervalMs` 下发（后端取环境变量），前端留本地默认值兜底；避免前端构建期硬编码环境变量。

### 8.3 组件结构

> **修订 2 追加组件**：`ScadaPageLayout`（标题 + 状态 Badge + Tabs）、`ScadaNodeTree`（左树右详情，用于通道/设备/点位、OPC UA 地址空间与编排点位选择）、`EventStreamPanel`（实时/编排运行事件流）、`ScadaConfirmModal`（控制/编排执行二次确认 + 目标摘要）；树节点显示实时值/质量码/时间戳，数据源为平台 `/api/scada/*` 代理，不直连 EdgeCtrl。

```text
apps/web/src/
├── components/scada/
│   ├── ScadaCanvas.tsx          # Meta2d 画布封装（edit / view 双模式，唯一实例持有者）
│   ├── meta2d/
│   │   ├── loader.ts            # 动态 import 单例 + 自定义元素/实例幂等创建
│   │   ├── types.ts             # ScadaBinding / Meta2dGraph / 图元属性映射类型
│   │   ├── bindings.ts          # 纯函数：绑定索引、格式化、状态匹配、值合并（可单测）
│   │   └── pens.ts              # scada-* 自定义图元注册
│   ├── DeviceWizardModal.tsx    # 源设备注册向导（4 步）
│   ├── DeviceProtocolFields.tsx # 按 ProtocolDescriptor.configFields 动态渲染
│   ├── DeviceAuthFields.tsx     # 认证方式动态字段（PEM 原文 / 用户名密码 / Token）
│   ├── PointTable.tsx           # 测点表格（内嵌设备抽屉与 /scada/points）
│   ├── PointFormModal.tsx       # 测点编辑（地址语法提示 + 实时校验）
│   ├── PointImportModal.tsx     # 点表导入 dry-run 报告 → 提交（P1）
│   ├── PointPicker.tsx          # 数据点面板 / 绑定选择器（设备树 + 搜索）
│   ├── BindingPanel.tsx         # 选中图元的绑定编辑（属性 / 格式 / 阈值状态 / 动作）
│   ├── ScreenNameModal.tsx      # 新建 / 重命名 / 删除确认
│   ├── PublishModal.tsx         # 发布确认（变更说明 + warning 列表）
│   ├── RuntimeStatusBadge.tsx   # 实时 / 轮询 / 重连中 / 已断开 + 数据过期提示
│   ├── ControlConfirmModal.tsx  # 写点位二次确认（设备 / 点位 / 目标值）
│   └── ActionLogTable.tsx       # 控制审计日志（P1 / 与设备详情共享）
├── hooks/
│   └── useScadaRealtime.ts      # 换票 → WS → 增量 / 轮询降级 / 退避重连
└── services/
    └── scadaService.ts
```

- 组件遵守既有约定：`'use client'`、样式用 Tailwind/项目现有样式方案（与 `ops` 页面一致）、弹窗用项目现有 Modal 组件、无新增 UI 库。
- `ScadaCanvas` 只在 `editor` 与 `view` 两个页面引入（`next/dynamic` + `ssr: false` 或页面内条件渲染），保证画布依赖不进公共 chunk。

### 8.4 页面交互与降级

| 场景 | 处理 |
| --- | --- |
| 菜单无权限 | 后端菜单不下发该菜单，侧边栏自然不显示 |
| 直接访问无权限路由 | 接口 403 → 页面显示统一无权限占位（复用现有 403 处理） |
| 缺 `scada:device:create/update/delete/test/collect` | 对应按钮不渲染或禁用并 tooltip「无权限」（危险操作按现有 ops 页面习惯处理） |
| 缺 `scada:screen:update` | 编辑器只读提示「无编辑权限」并不提供保存 / 发布按钮 |
| 缺 `scada:control:write` 或 `SCADA_CONTROL_ENABLED=false` | 运行态按钮图元**不渲染**（不是禁用），避免暴露控制入口 |
| 设备探测失败 | 弹窗内显示中文原因（可重试），不阻断填写其它字段 |
| 立即采集部分点位失败 | 返回结果中列出失败 `pointKey` + 原因，表格对应行标红 |
| 测点绑定已被删除 | 运行态显示 `nullText`（默认 `--`），不报错、不白屏 |
| WS 失败 / 断开 | 顶部状态变为「重连中」→ 自动降级为 5s 轮询，继续展示数据；恢复后回到「实时」 |
| 画面被他人重新发布 | 顶部提示条「画面已更新，点击刷新」，不自动跳变 |
| 编辑草稿未保存离开 | `beforeunload` + 路由切换确认（与 workflow 编辑器一致） |
| 新增 / 编辑设备保存时凭证留空 | `auth=null` 沿用已存凭证；切换认证方式时必须重新填凭证（前端校验） |

### 8.5 权限点、菜单与图标种子（`public_initial_data.sql`）

> 所有 ID 为**待核实建议值**（现状：目录 1 / 7 / 8，菜单 48 / 49 / 60~66 / 70 / 71，按钮 160~325）；实施第一步用 SQL 复核后写入，插入语句使用 `WHERE NOT EXISTS` 保持幂等。

**目录与菜单**

| id | name | parent_id | menu_type | path | component | permission | icon | order |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 9 | SCADA 组态 | NULL | 1（目录） | `/scada` | — | NULL | `IconDashboard` | 9 |
| 72 | 源设备 | 9 | 2（菜单） | `/scada/devices` | `/scada/devices/page` | `scada:device:list` | `IconServer` | 1 |
| 73 | 组态画面 | 9 | 2（菜单） | `/scada/screens` | `/scada/screens/page` | `scada:screen:list` | `IconChartBar` | 2 |
| 74 | 数据点 | 9 | 2（菜单） | `/scada/points` | `/scada/points/page` | `scada:point:list` | `IconStack2` | 3 |

**按钮 / 权限点（`menu_type=3`，按既有 `sys_menu` 按钮行格式，绑定到对应路由，供 `httpAdapter → menu 权限` 的按钮级鉴权与角色授权使用）**

| id | name | parent_id | permission | 绑定命令（命令名 / 方法 + 路径） |
| --- | --- | --- | --- | --- |
| 330 | 新增设备 | 72 | `scada:device:create` | `create_scada_device` · `POST /api/scada/devices` |
| 331 | 编辑设备 | 72 | `scada:device:update` | `update_scada_device` · `PUT /api/scada/devices/{id}` |
| 332 | 删除设备 | 72 | `scada:device:delete` | `delete_scada_device` · `DELETE /api/scada/devices/{id}` |
| 333 | 测试设备 | 72 | `scada:device:test` | `test_scada_device_draft` / `test_scada_device` · `POST /api/scada/devices/test` / `POST /api/scada/devices/{id}/test` |
| 334 | 立即采集 | 72 | `scada:device:collect` | `collect_scada_device` · `POST /api/scada/devices/{id}/collect` |
| 335 | 新增测点 | 74 | `scada:point:create` | `create_scada_point` · `POST /api/scada/points` |
| 336 | 编辑测点 | 74 | `scada:point:update` | `update_scada_point` · `PUT /api/scada/points/{id}` |
| 337 | 删除测点 | 74 | `scada:point:delete` | `delete_scada_point` · `DELETE /api/scada/points/{id}` |
| 338 | 导入测点 | 74 | `scada:point:import` | `import_scada_points` · `POST /api/scada/points/import`（P1，可随 Phase 4 一起加种子） |
| 339 | 新增画面 | 73 | `scada:screen:create` | `create_scada_screen` · `POST /api/scada/screens` |
| 340 | 编辑画面 | 73 | `scada:screen:update` | `update_scada_screen` · `PUT /api/scada/screens/{id}` |
| 341 | 删除画面 | 73 | `scada:screen:delete` | `delete_scada_screen` · `DELETE /api/scada/screens/{id}` |
| 342 | 发布画面 | 73 | `scada:screen:publish` | `publish_scada_screen` · `POST /api/scada/screens/{id}/publish` |
| 343 | 写入控制 | 73 | `scada:control:write` | `create_scada_action` · `POST /api/scada/actions` |
| 344 | 控制日志 | 73 | `scada:control:list` | `get_scada_actions` · `GET /api/scada/actions` |
| 345 | 查看画面 | 73 | `scada:screen:view` | `get_scada_screen_runtime` / `get_scada_screen_snapshot` / `create_scada_ws_ticket` · `GET /api/scada/screens/{id}/runtime` 等 |

- 校验：把 §7.3 权限点逐条与上表 `permission` 列比对，确保 **16 个按钮权限 + 3 个菜单权限** 覆盖 §7.2 全部 29 个命令（其余只读命令复用 `scada:device:list` / `scada:point:list` / `scada:screen:list`，例如 `get_scada_protocols` / `get_scada_device` / `get_scada_points` / `get_scada_point_snapshot` / `get_scada_screens` / `get_scada_screen` / `get_scada_screen_versions`）。
- 图标全部复用 `apps/web/src/components/Sidebar.tsx` 现有 `ICON_MAP` 名称（`IconDashboard` / `IconServer` / `IconChartBar` / `IconStack2`），**不新增图标依赖**；若某图标名不在 `ICON_MAP`，实施时改用已存在图标并回写本文档。
- 默认角色授权：超级管理员全量；普通角色默认仅授予「查看」类（菜单 72 / 73 / 74 + 345 查看画面），写控制 343 需显式授予。种子只插菜单行，不自动改现有角色授权（与既有模块一致）。

---

## 9. 安全设计

### 9.1 信任模型与边界

- **浏览器 / 桌面前端是不可信端**：永远不直接连接 PLC / MQTT Broker，也拿不到设备凭证；所有现场数据由后端 `scada_runtime` 采集后再经 WS / 快照接口下发。
- **现场设备是半可信端**：返回的字节 / JSON 必须按配置类型严格解码并做长度与范围保护，解析失败只影响对应点位（`quality='bad'`），不得导致 panic 或任务退出。
- **后端是唯一执行点**：所有控制写入、权限校验、审计记录只在 `crates/api` + `crates/service` 完成，前端按钮显隐只是体验层，不是安全边界（改写请求仍会被四道闸门拦下并记 `rejected` 审计）。
- **多租户边界**：所有 SCADA 表在租户 schema 内；`scada_runtime` 的 `PointCache` 与 WS 订阅按当前租户 schema 隔离（缓存 key 需包含租户标识或运行时按租户持有独立 runtime，以现有租户上下文实现为准）。

### 9.2 凭证与密钥

- 设备认证信息只以密文存 `scada_device.auth_config_enc`（`encrypt_api_key` / `decrypt_api_key`，AES-256-GCM，密钥 `LLM_KEY_ENCRYPT_KEY`）；`LLM_KEY_ENCRYPT_KEY` 缺失时保存带凭证设备直接失败，**禁止明文兜底**。
- 只回传 `auth_type` 与 `credential_hint`；任何 DTO / 日志 / 错误信息不得包含明文凭证；`Debug` 实现全掩码。
- 更新设备时 `auth=null` 沿用旧凭证；清空凭证 / 切换 `auth_type` 必须显式提交新的凭证或 `none`。
- 探测（草稿）请求体含明文凭证：仅经 TLS（或本机回环）传输，不写日志、不进审计正文、不缓存、不回显；服务端处理完立即丢弃。
- 前端 localStorage / 内存中不持久化任何设备凭证；表单关闭即丢弃。

### 9.3 禁止脚本引擎与发布净化

- **明确不做脚本引擎**：画面中不允许 JS / Python / 表达式脚本执行，不存在 `eval` / `new Function` / 服务端脚本解释器。绑定能力全部为声明式（`format` / `states` / `action`，见 §6.5）。
- **发布净化（服务端强制）**：
  1. 递归扫描 `graph_json`，移除 `scripts` / `script` / `events` / `actions` 等任何可执行脚本字段，以及 `javascript:` / `data:text/html` 等危险 URL；
  2. `bindings_json` 字段与枚举值全白名单校验（`property`、`op`、`action.type`）；
  3. 图片只允许 `data:image/*` 或站内资源路径，拒绝外链（避免追踪 / SSRF / 资源失效）；
  4. 大小限制：`graph_json ≤ 5MB`、`bindings_json ≤ 500 条`（保存与发布均校验）；
  5. 校验失败返回 400 中文原因，不生成新版本。
- **运行态 CSP**：Tauri WebView / 生产静态站 CSP 保持禁止内联脚本；为 Meta2d Worker 放宽最小范围 `worker-src blob:`（必要时 `script-src` 所需来源），`connect-src 'self' ws: wss:` 仅用于同源 API 与 WS，具体值 Phase 0 实测后在 Tauri 配置中落地并回写文档。
- Meta2d 自身若暴露事件脚本能力（图元事件绑定），在 `ScadaCanvas` 打开与导出时做二次剥离（编辑态禁用事件 / 脚本面板，运行态以 `bindings` 为唯一数据驱动入口）。

### 9.4 WS 票据与实时通道

- 复用仓库既有模式：Bearer `POST /api/scada/screens/{id}/ws-ticket` 签发一次性票据（TTL 60s，绑定用户 + 租户 + `screen_id`），`GET .../ws?ticket=...` 升级后立即消费；票据不落日志、不可重放。
- WS Hub 只向订阅了某画面的连接推送该画面绑定的点位；不提供「订阅任意点位 / 全部点位」的接口。
- 单连接限流：发送队列有界（如 256 帧），慢消费者直接断开并让其走重连 / 轮询；服务端每 30s 发 ping 检测僵死连接。
- 鉴权失败 / 票据过期 / 票据已用返回 401 中文错误，不泄露内部细节。

### 9.5 采集与协议侧防护

- 端点 scheme 白名单；可选 `SCADA_ALLOWED_CIDRS` 限制目标网段（生产建议配置内网段，避免被利用扫描任意主机）。
- 串口路径白名单 `SCADA_SERIAL_ALLOWLIST`，空串表示禁用串口；仅接受白名单前缀的绝对路径。
- 资源上限：默认超时 1s、重试次数 ≤ 3、单设备测点 ≤ 2000、最小轮询周期 200ms、并发设备 ≤ 32、MQTT 单消息载荷 ≤ 256KB、单设备 topic 过滤器 ≤ 16。
- 协议库调用全部包裹 `tokio::time::timeout`；驱动内不 `unwrap()` 外部输入（lint / review 检查项）；所有错误统一脱敏 + 截断。
- 凭证不出现在驱动 `Debug` / `tracing` 字段中（`DeviceConfig` 自定义 `Debug` 掩码）。

### 9.6 审计与可追溯

- 设备 / 测点 / 画面 CRUD、发布均记录 `created_by` / `updated_by` / `published_by` + 时间；画面保留 `scada_screen_version` 历史（含 `change_note`）。
- 反向控制每次尝试（含被拒）写入 `scada_command_log`：操作人、设备、点位、目标值、来源画面、`client_request_id`、结果、错误原因、时间；日志只增不改（除 `pending` 完成状态更新）。
- 立即采集、探测为只读操作，不写 `scada_command_log`（避免噪音）；探测失败原因只进服务日志（脱敏）与响应。

---

## 10. 实施阶段与验收

### 10.1 阶段划分

> **修订 2 阶段调整**：Phase 1 = SCADA 数据层（`scada_channel/scada_edge` 等）+ 设备/点位 CRUD + `ingest/batch` 骨架（heartbeat/状态）+ `edgectrl-client` 的 `config/apply`；Phase 2 = EdgeCtrl 推送（points/heartbeat）+ 实时合并（PointCache/WS/快照）+ 编排定义 CRUD/发布同步 + OPC UA 代理树/节点/映射 CRUD；Phase 3 = 控制代理（points/write）+ 编排执行镜像/取消/写步骤审计；Phase 4 = 告警推送、历史补拉、编排触发扩展（如启用）；Phase 5 = 多副本跨实例广播/优化。

| 阶段 | 范围 | 主要交付物 | 退出标准（Gate） |
| --- | --- | --- | --- |
| **Phase 0：PoC 与依赖核验**（1~2 天） | `@meta2d/core@2.0.1` 在 Next 16 静态导出 + StrictMode 下可用性；协议候选 crate 版本 / 许可证 / 体积核验 | `loader.ts` / `ScadaCanvas.tsx` 骨架、`/scada/poc` 页面、`src/types/meta2d.d.ts`（如需）、依赖核验记录 | `pnpm --filter @assets/web build` 通过；dev 页面可初始化 / 销毁无报错；Worker 与 CSP 在 Tauri 可行；确认 Meta2d 关键 API 签名；若不可行给出替代方案并更新本文档 |
| **Phase 1：数据层 + 协议 SDK + 设备 / 测点** | 迁移 + 模型；`crates/device`（trait + 模拟器）、`crates/device-modbus`；`scada_runtime` 采集 + 缓存 + 快照；设备 / 测点 CRUD + 探测 + 立即采集接口；权限 / 菜单 / `httpAdapter`；`/scada/devices`、`/scada/points` 页面 | 后端全套接口 + 前端设备 / 测点页 | 模拟器与 Modbus TCP 各一台设备可「探测 → 保存 → 采集 → 快照」；`authz` 自检通过；`sys_menu` 种子生效且菜单可见；断线判定与恢复正确 |
| **Phase 2：画面编辑 + 发布 + 运行态实时** | 画面 / 版本表与服务、发布净化；`/scada/editor`、`/scada/screens`、`/scada/view`；`bindings.ts`、`pens.ts`、`useScadaRealtime.ts`；WS 票据 + Hub + 轮询降级 | 可编辑保存发布、可运行实时监视的完整闭环 | 编辑 → 保存 → 发布 → 运行态实时刷新通过；WS 断开自动降级轮询并恢复；StrictMode 双挂载无双实例 / 泄漏；绑定纯函数 Jest 单测通过；无脚本字段可发布 |
| **Phase 3：反向控制 + 审计** | 四道闸门、幂等、频率限制、写点位、审计日志查询；运行态按钮 + 二次确认；控制日志页 | 受控写点位闭环 | 默认关闭；逐道闸门单测 / 集成测试通过（含被拒仍落日志）；重复 `clientRequestId` 不重复下发；模拟器写后回读生效 |
| **Phase 4：协议扩展 + 点表导入 + P1 能力** | MQTT（V1.1）、Modbus RTU（串口白名单）、CSV/JSON 点表导入 dry-run；画面版本历史 / 回滚；`scada-tank/pipe/pump/valve` 图元库 | 扩展驱动与导入能力 | MQTT 订阅点位可实时刷新；点表导入 dry-run 报告与提交正确；串口路径白名单生效 |
| **Phase 5（按需）：更多协议与历史** | OPC UA / S7 / IEC 104 / DL/T 645；趋势 / 历史（需时序库）；告警通知；多副本采集（leader 选举 / `mq`） | 按优先级单列方案 | 每个协议独立方案评审通过 |

> **顺序说明**：Phase 2 内「运行态优先」还是「编辑器优先」取决于产品优先级——若先做运行态优先，可先用 §6.5 的 `bindings_json` 手写 JSON / 接口导入生成测试画面，再补编辑器；两种顺序不影响 Phase 1 与数据结构。

### 10.2 验收 Checklist（对应 §0.4 DoD）

- [ ] `cargo check -p device -p device-modbus -p database -p service -p api` 通过；新增 crate 已加入 workspace 依赖。
- [ ] `scada_module_migration.sql` 在空库与新租户 / 存量租户两种路径下均幂等通过（`migrate_tenant_scada_tables` 挂载正确）。
- [ ] `ROUTE_PERMS` ∩ `sys_menu` ∩ `COMMAND_ROUTE_MAP` ∩ `apidoc` 四处逐字一致；`authz` 自检无 code-only 路由。
- [ ] 凭证仅密文落库；接口 / 日志无明文；`LLM_KEY_ENCRYPT_KEY` 缺失时报错明确。
- [ ] 模拟器与 Modbus TCP 设备：探测、保存、立即采集、周期采集、在线 / 离线 / 恢复状态正确；点位质量码 `good / bad / stale` 随场景变化。
- [ ] `cargo test -p device -p service -p api` 中 SCADA 相关测试通过（含绑定校验、闸门、幂等、脱敏）。
- [ ] `pnpm -C apps/web exec tsc --noEmit` 通过；`bindings.ts` 纯函数 Jest 单测通过。
- [ ] `pnpm --filter @assets/web build` 静态导出通过；`/scada/editor` 与 `/scada/view` 可加载、刷新、卸载无报错（StrictMode 双挂载验证）。
- [ ] 运行态：WS 实时推送、断开降级轮询、重连恢复、`screen_updated` 提示条、数据过期标记均验证。
- [ ] 反向控制：默认关闭；开启后逐道闸门测试；每次（含拒绝）写入 `scada_command_log`；频率限制 429 生效。
- [ ] 菜单种子幂等；普通角色默认只能看到「查看」类入口，控制按钮不渲染。
- [ ] 发布净化：含 `scripts` / `javascript:` / 非法 `bindings` / 超限 JSON 的画面无法发布（400 中文原因）。

### 10.3 Phase 0 PoC 执行清单（实施前置 Gate）

Phase 0 只做两件事：**验证 Meta2d 2.0 在 `assets-platform` 前端形态（Next 16 静态导出 + StrictMode + Tauri WebView）下可用**、**核验协议驱动候选 crate**；不建表、不加后端路由、不改菜单、不引入协议依赖。产出的骨架文件供 Phase 2 继续使用。

**A. 文件清单（Phase 0 新增 / 修改）**

| 文件 | 作用 | 状态 |
| --- | --- | --- |
| `apps/web/package.json` | 精确锁定 `"@meta2d/core": "2.0.1"`（`pnpm --filter @assets/web add -E @meta2d/core@2.0.1`） | 已完成 |
| `apps/web/src/components/scada/meta2d/loader.ts` | 动态 `import()` 单例；`customElements.get('le5le-meta2d')` 幂等；`createMeta2d()` 包装；加载失败可重试 | 已完成 |
| `apps/web/src/components/scada/meta2d/types.ts` | PoC 最小类型（模块 / 实例 / 图元结构）；Phase 2 再补 §6.5 完整绑定类型 | 已完成 |
| `apps/web/src/components/scada/meta2d/pens.ts` | 最小自定义图元注册骨架（至少注册 1 个自检图元），验证注册 API | 已完成 |
| `apps/web/src/components/scada/ScadaCanvas.tsx` | 最小封装：edit / view 模式、`open` / `exportGraph` / `destroy`、`ResizeObserver`、StrictMode 清理 | 已完成 |
| `apps/web/src/types/meta2d.d.ts` | 仅当 `@meta2d/core` 类型缺失 / 不完整时补充 | 无需（包内置 `index.d.ts` 类型完整） |
| `apps/web/src/app/scada/poc/page.tsx` | 验证页：加载画布 / 打开示例 JSON / 导出 JSON / 销毁重建 / 切换只读 / 显示错误与耗时 | 已完成 |
| `apps/web/next.config.*` | 仅当 Turbopack 处理 `@meta2d/core` 异常时加 `transpilePackages: ['@meta2d/core']` | 无需（Turbopack 静态导出构建通过） |
| `apps/backend/src-tauri` 的 CSP / capabilities 配置 | 仅当 WebView 拦截 Worker 时调整，改后回写本文档 §6.1 与 §9.3 | 待 Tauri WebView 实机验证 |

**B. Meta2d 2.0 API 核对清单（以安装后的 `node_modules/@meta2d/core/index.d.ts` 为准，逐条填写「结论」列）**

| # | 能力 | 需核对的导出 / 方法 | 用途（对应章节） | 结论 |
| --- | --- | --- | --- | --- |
| B1 | 初始化 / 销毁 | `createMeta2d` / `setMeta2dInitializer` / `destroy`；`document.querySelector('le5le-meta2d')` 是否唯一实例 | `loader.ts`、`ScadaCanvas` 清理（§6.1 / §6.2） | 已完成：createMeta2d/setMeta2dInitializer 存在；无公开 destroy，元素移除由 disconnectedCallback 内部 dispose 清理 Worker/ResizeObserver |
| B2 | 打开 / 导出 | `open(data)`；导出当前图 JSON 的方法与图数据格式（`pens` / `width` / `height` / 版本字段） | 画面保存 / 发布（§6.3） | 已完成：open(data)/getData() 存在；Meta2dData{pens,width,height,background,grid,...} |
| B3 | 模式切换 | `Mode.Edit` / `Mode.View` 或等价 `setMode` | 编辑态 / 运行态（§6.2 / §6.4） | 已完成：Mode.Edit=1 / Mode.Run=0（无 Mode.View），setMode(mode) |
| B4 | 只读限制 | 如何禁用拖动、缩放控制点、框选、右键菜单 | 运行态只读（§6.4） | 已完成：Mode.Run 运行态；options.disableRotate/disableSize/scroll/anchorMode 可收敛交互（右键/框选细节待浏览器验证） |
| B5 | 图元属性更新 | 按图元 id 查 / 改属性并重绘的 API（如 `setValue` / `updatePen` / `findPenById` / 直接改 `pen` + 重绘） | 实时绑定刷新（§6.7，禁止用 `open()` 刷值） | 已完成：find/findOne、setValue(IValue 或 IValue[], {render,mode,...})；无 updatePen/findPenById，不调用 open 刷值 |
| B6 | 事件 | 选中变化、图元点击 / 双击事件订阅方式；与 `DispatchEvent` 的关系 | 属性面板选中、按钮动作（§6.3 / §6.4） | 已完成：meta2d.on/off（mitt）；opened/loaded/active/patch/valueUpdate/translate；图元事件 dispatchEvent/executeActions |
| B7 | 自定义图元 | `registerPen` 或等价注册接口的入参、绘制 / 命中 / 锚点签名 | SCADA 图元库（§6.8） | 已完成：顶层无 registerPen；公开 registerElement(DOM图元)/register(filePath)；registerSvgDraws 内部未导出；PoC 用 registerElement 注册 scada-probe |
| B8 | 缩放 / 适配 | 缩放设置、适应窗口 / 1:1 / 全屏配合方式、`resize` 行为 | 运行态适配（§6.4） | 已完成：resize()/fitView()/setViewPosition()/setOptions；ResizeObserver 外部驱动 resize |
| B9 | 资源与离线 | 字体 / 图片 / Worker 路径是否可配置；是否发起外网请求（Network 面板须无外部 CDN） | 离线可用（§6.1 / §9.3） | 已完成：Worker 使用 new URL 相对路径随包构建，字体/图片可 loadFonts/CSS；无外网 CDN（浏览器 Network 实机复核） |
| B10 | 打包形态 | 包入口（ESM / CJS）、是否引用 Node 内置模块、Worker 加载方式（blob / `new URL`） | Turbopack 静态导出兼容（§6.1） | 已完成：ESM（export *），无 Node 内置模块；Worker=new Worker(new URL("./workers/...",import.meta.url),{type:"module"})；Turbopack 静态导出通过 |

**C. 构建与运行时验证矩阵**

| # | 验证项 | 命令 / 操作 | 通过标准 | 结果 |
| --- | --- | --- | --- | --- |
| C1 | 类型检查 | `pnpm -C apps/web exec tsc --noEmit` | 无新增类型错误 | 待验证 |
| C2 | 静态导出构建 | `pnpm --filter @assets/web build` | 构建成功；`@meta2d/core` 只出现在 `/scada/*` 路由 chunk，公共入口 / 其它页面不引入 | 待验证 |
| C3 | StrictMode 双挂载 | `pnpm --filter @assets/web dev` 打开 `/scada/poc`，进入 / 离开 ≥ 3 次 | console 无重复注册 / 重复实例报错；无残留画布实例与 Worker | 待验证 |
| C4 | 生产静态预览 | 以项目现有静态预览方式打开 `out` 下 `/scada/poc` | 页面正常加载、打开 / 导出 JSON 正常 | 待验证 |
| C5 | 桌面 WebView | `tauri dev` 打开 `/scada/poc` | Worker 正常；无 CSP 拦截报错（若有则调整 CSP 后复测） | 待验证 |
| C6 | 离线性 | 打开页面后查看 Network | 无外部 CDN / 字体 / 图片请求 | 待验证 |
| C7 | 导出稳定性 | 打开示例 graph（矩形 / 文本 / 1 个自定义图元）→ 导出 → 再打开导出结果 | 二次打开结构一致、无报错 | 待验证 |
| C8 | 高频更新性能 | 模拟每 200ms 更新 1 个图元文本 × 100 次后销毁 | 不调用 `open()`；无明显掉帧；卸载后定时器 / Worker 释放 | 待验证 |

**D. 协议候选 crate 核验表（Phase 0 联网核对后填写；许可证需与项目现有依赖兼容）**

| 协议 | 候选 crate | 最新版本 | 许可证 | 维护状态 / 最近发布 | 编译耗时与体积 | 结论 |
| --- | --- | --- | --- | --- | --- | --- |
| `modbus_tcp` | `tokio-modbus` | 待核验 | 待核验 | 待核验 | 待核验 | 待核验 |
| `modbus_rtu` | `tokio-modbus` + `serialport` / `tokio-serial` | 待核验 | 待核验 | 待核验 | 待核验 | 待核验 |
| `mqtt` | `rumqttc` | 待核验 | 待核验 | 待核验 | 待核验 | 待核验 |
| `opc_ua` | `opcua` | 待核验 | 待核验 | 待核验 | 待核验 | 待核验 |
| `s7` | `s7-client` | 待核验 | 待核验 | 待核验 | 待核验 | 待核验 |
| `iec104` | 待评估（tokio 生态） | 待核验 | 待核验 | 待核验 | 待核验 | 待核验 |
| `dlt645` | 待评估（或自研帧编解码） | 待核验 | 待核验 | 待核验 | 待核验 | 待核验 |

> 未核验前不得写入 `Cargo.toml`；结论列写明「采用 / 备选 / 自研 / 放弃」及原因，作为 Phase 1 建 crate 的依据。

**E. Gate 判定与兜底**

- **通过条件**：B 表中 B1–B7 有明确签名结论，且 C 表 C1–C8 全部通过（C5 如受 WebView 限制，按「兜底」单独记录）。
- **Turbopack / 静态导出异常**：按 ① `transpilePackages: ['@meta2d/core']` → ② 将产物经 `public/` 以动态 `<script>` 按需加载（同步记录 CSP 变化）顺序兜底；均不可行则不得在 Phase 0 临场更换画布库，改为提交 §6 重新评审。
- **Tauri WebView 拦截 Worker**：优先最小化调整 CSP；若确认引擎能力限制，则 Web 端继续验收、桌面运行态挂风险项（§11.1）并明确排期。
- **结论记录**：B / C / D 三张表的「结论 / 结果」列填写完成并提交后，才可进入 Phase 1；任何「待核验 / 待验证」项不得带入 Phase 1。

**F. Phase 0 明确不做**：不写 `scada_module_migration.sql`、不新增后端路由 / 权限点 / 菜单种子、不引入任何协议驱动依赖、不实现绑定逻辑与业务页面。

---

## 11. 风险与未决问题

### 11.1 风险

| 风险 | 影响 | 应对 |
| --- | --- | --- |
| Meta2d 2.0 API 文档不全 / 与 v1 教程不一致 | 画布封装返工 | Phase 0 以 `index.d.ts` + 实测为准并记录 API 备忘；所有 Meta2d 调用集中在 `ScadaCanvas` + `pens.ts`，升级只改一处；锁定精确版本 2.0.1 |
| Next 16 Turbopack 静态导出 / Tauri CSP 与 Web Worker 不兼容 | 画布无法加载 | Phase 0 Gate 验证；兜底顺序：`transpilePackages` → 本地脚本加载；CSP 实测后最小化放开 |
| 画布依赖体积（`@meta2d/core` 解包约 2.6MB，整包约 16MB） | 首屏变慢 / 构建变慢 | 路由级动态 import，禁止整包；构建产物确认 chunk 分割 |
| 自定义图元 API 变动或复杂度过高 | 图元库延期 | V1.0 先用内置形状 + 最少的 `scada-indicator / scada-button / scada-gauge`，工艺图元推迟到 Phase 4；图形绘制与绑定逻辑解耦 |
| 协议驱动候选 crate 的许可证 / 维护状态 / 编译体积不合适 | 驱动返工 | Phase 0 逐个核验版本、许可证、近期提交与编译耗时；每协议独立 crate，可替换实现；重依赖不进入默认构建 |
| 现场串口 / 单连接设备并发访问冲突 | 采集与手动测试互相打断 | 设备级异步互斥锁；调度器、立即采集、写点位共用同一把锁 |
| 高频点位导致前端掉帧 | 运行态卡顿 | 后端死区过滤 + 200ms 批量推送；前端 rAF 合并；单画面绑定点位上限；WS 慢消费者断开 |
| 多副本部署时每个副本各自采集 | 设备连接翻倍、写控制重复 | V1 明确按单实例（桌面版 / 单后端副本）交付；多副本采集另立方案（leader 选举或接 `crates/mq` 分摊） |
| 写点位误操作造成现场风险 | 设备误动作 | 默认关闭控制；四道闸门 + 范围校验 + 二次确认弹窗 + 全量审计；先在模拟器验证控制链路 |
| 内存中 `PointCache` 与数据库快照不一致 | 重启后短暂显示旧值 / 空值 | 快照只作首屏兜底并带 `ts` 与质量码；前端显示「数据已过期」依据；运行态首帧以 `snapshot` 覆盖 |
| 菜单 ID 与现有种子冲突 | 迁移失败 / 菜单错乱 | 实施前 SQL 复核；种子使用 `WHERE NOT EXISTS` 幂等语句 |

### 11.2 未决问题（待确认，不阻塞 Phase 0 / 1）

1. **优先级**：Phase 2 内先做「编辑器优先」还是「运行态优先」？影响 Phase 2 内部顺序。**默认建议**：编辑器优先 → 发布 → 运行态（同一 Phase 内连续交付）；如需提前演示实时效果，可先用模拟器 + 手写 `bindings_json` 产出最小运行态。
2. 画面管理是否需要分组 / 文件夹、复制画面、跨环境导出导入 JSON？**默认建议**：V1 仅做列表 + 关键词搜索 + 软删；复制 / 分组 / 导入导出推迟到 P2。
3. 设备列表是否需要直接展示关联资产名称（后端 join 还是前端按需拉取）？**默认建议**：Phase 1 接口只返回 `assetId`，前端按需批量拉取现有资产信息展示；不做后端 join。
4. 反向控制是否需要双人复核 / 审批流？**默认建议**：V1 不做（权限点 + 二次确认弹窗 + 全量审计已足够）；若后续有合规要求再单独立项。
5. 是否近期需要历史趋势 / 报警？**默认建议**：不纳入 V1；若确认近期需要，则在 Phase 5 前先规划时序库与告警模块接口并更新本文档 §0.2。
6. Phase 4 的 MQTT 与 Modbus RTU 是否可在 V1 一起交付？**默认建议**：保持 Phase 4；若现场已有 MQTT 设备接入需求，可仅将 MQTT 前移至 Phase 2 之后（独立 crate，不影响其它阶段）。

> 以上「默认建议」为评审未反馈时的执行口径；评审确认或调整后，直接在对应条目后补记最终结论（如「结论：采用默认」或「结论：改为 …」），本节即作为决策记录。

---

## 12. 变更记录与术语

### 12.1 变更记录

| 版本 | 日期 | 说明 |
| --- | --- | --- |
| V1.0 草案 | 2026-12-14 | 初稿：现状结论、数据模型、源设备注册、协议驱动 SDK（模拟器 + Modbus TCP V1.0；MQTT V1.1；Modbus RTU 等按 P1 / P2 扩展）、Meta2d 2.0 画布与绑定 DSL、WS 实时通道、后端接口契约、权限菜单、安全与分阶段实施 |
| V1.0 草案（修订 1） | 2026-12-14 | 补充 §10.3 Phase 0 PoC 执行清单（文件清单 / Meta2d API 核对 / 构建验证矩阵 / 协议候选 crate 核验表 / Gate 与兜底）；§11.2 未决问题补充默认建议作为决策记录口径 |

### 12.2 术语

| 术语 | 含义 |
| --- | --- |
| 源设备 | 被采集的现场设备或数据源（PLC、RTU、电表、网关、MQTT 设备等） |
| 测点 / 点位 | 源设备上一个可读写的数据项（地址 + 数据类型 + 换算 + 权限） |
| 质量码 | `good` / `uncertain` / `bad` / `stale` / `unknown`，表示当前值可信程度 |
| 死区 | 相邻两次采集变化幅度阈值，小于等于死区不更新缓存也不推送 |
| 快照 | 点位在数据库中的低频落盘值，用于重启后首屏兜底与查询 |
| 组态画面 | 由 Meta2d 画布编辑、绑定数据点、发布后供运行态展示的画面 |
| 绑定 DSL | 声明式描述「点位 → 图元属性」映射的 JSON（`bindings_json`），不含脚本 |
| 票据 | 一次性短时效凭证，用于浏览器 WS 升级时替代无法携带的 Authorization 头 |
| 四道闸门 | 反向控制必须同时通过的四个条件：环境变量开关、权限点、设备 `write_enabled`、测点 `access` + 范围校验 |

---

## 13. EdgeCtrl 对接与修订 2 补录（2026-12-15）

> 完整表结构、字段映射、接口与契约细节见 [数据库表结构对齐与同步契约](./EdgeCtrl对接/数据库表结构对齐与同步契约.md) 与 [EdgeCtrl SQLite 对齐版基线](./EdgeCtrl对接/edgectrl_schema.sql)。

### 13.1 定位（覆盖前文冲突之处）

- **平台**：只做基础数据录入（通道/设备/点位）、编排定义与发布/触发、实时数据展示（含 OPC UA 树状结构）、执行记录展示、控制闸门与审计。**不做任何现场协议采集**；`simulator` 仅开发/演示自测开关（默认关闭，可最终移除）；平台不承载 OPC UA Server。
- **EdgeCtrl**：负责全部现场协议采集、OPC UA 地址空间树/OPC UA Server、按编排定义执行、历史/告警缓冲；不提供 Web UI 与配置 CRUD。
- **传输**：仅 HTTP（不使用 MQTT）。平台 → EdgeCtrl：`config/validate|apply`、`points/write`、`tasks*`、`opcua/*`（代理节点/映射 CRUD、树查询、可选导出/导入）；EdgeCtrl → 平台：`POST /api/scada/edges/ingest/batch`（心跳/点位/告警/编排任务事件）。
- **安全前提**：双向 HTTP 均需 HTTPS（`tls_verify` 默认开启）；设备凭证与 token 密文存储、禁止明文日志；Edge → 平台 API Key 每 Edge 一个租户级 `ak_`，仅授予 `scada:edge:ingest`。

### 13.2 数据模型调整（以契约文档 §3/§4 为准）

- 平台新增 `scada_channel`：持有 `bus_type/hardware_path/baudrate/cycle_us/terminal_resistor/auth_type/auth_config_enc/credential_hint`；`scada_device` 改持 `edge_id/channel_id/protocol_config/...`。
- 平台新增 `scada_edge`、`scada_orchestration`、`scada_orchestration_version`、`scada_orchestration_run/_run_step/_run_event`、`scada_edge_sync_log`、`scada_edge_ingest_batch`、`scada_edge_alarm`、`scada_edge_opcua_backup`。
- `scada_point` 增 `quantity`；统一 `revision/deleted/deleted_at`；`scada_command_log` 增 `edge_task_id/source`。
- 平台**不建** OPC UA 节点/映射主表；EdgeCtrl `opcua_node`/`tag_mapping` 为本地权威表（加 `revision` 支持代理乐观锁，不加 `external_id` 同步列），不随 `config/apply` 下发。
- `config/apply` 快照仅含 `channels/devices/points/orchestrations`（编排定义内嵌 `config_snapshot`，不建 `orch_definition`）；快照带分段 checksum，EdgeCtrl 只对变化段重载（仅编排变化不打断采集插件）。
- 软删保留：平台 `deleted=1` 默认保留 90 天（`SCADA_DELETED_RETENTION_DAYS`）；`scada_edge_ingest_batch` 默认 7 天；同步日志/备份每 Edge 最近 20 份；审计/快照/执行记录不随主数据清理。

### 13.3 接口与权限补充

- Edge 管理：`/api/scada/edges*`（CRUD/test/sync/status）；`scada:edge:{list,create,update,delete,test,sync,ingest}`。
- 推送入口：`POST /api/scada/edges/ingest/batch`（API Key 服务鉴权；登记 `ROUTE_PERMS`/`sys_menu`/`apidoc`，无需 `httpAdapter`）。
- 编排：`/api/scada/orchestrations*`（定义 CRUD/发布/版本/回滚/执行/runs/取消）；`scada:orchestration:{list,create,update,delete,publish,execute}`（写步骤权限点待确认）。
- OPC UA 代理：`/api/scada/edges/{edgeId}/opcua/{tree,nodes,mappings,export,import}`；`scada:opcua:{list,create,update,delete}`；平台服务调用 EdgeCtrl HTTP，树结构短时缓存（默认 5–10s，CRUD 后失效），值取 ingest 推送的 `PointCache`。
- 权限点/菜单/apidoc/`httpAdapter` 四处对齐；新菜单/按钮 ID 实施前 SQL 复核，`WHERE NOT EXISTS` 幂等。

### 13.4 前端页面与布局参考（源自 EdgeCtrl 旧 Web UI）

- 参考布局元素：顶部标题/状态、左侧功能导航、页面标题/说明、子标签、级联选择、表格+状态 Tag+行内操作、新增/编辑 Modal、空态、树+详情双栏、数据+事件流双栏。
- 平台适配：使用平台 `Layout`/后端 `sys_menu` 下发侧边栏 + Mantine 组件 + Tabler 图标；**不硬编码侧边栏、不照搬单文件 HTML/React UMD/Babel**；旧 `/api/devices`、`/api/bus/*`、`/api/opcua/*`、`/api/mappings`、`/api/tags` 全部废弃，统一 `/api/scada/*`。
- 页面：`/scada/devices`（Tabs：通道管理/从站设备/点位配置/历史数据/告警日志，左树右表）；`/scada/opcua`（OPC UA 地址空间树 + 节点/映射代理编辑 + 实时值/质量/时间戳）；`/scada/monitor`（实时数据树/点位值 + 事件流）；`/scada/edges`；`/scada/orchestrations`、`editor?id=`、`runs`；`/scada/screens` 及画布不变。
- 交互约束：写值/执行按钮按权限显隐，必须二次确认并落审计；不使用 `prompt()` 直接写值；`data_type`/`access`/`bus_type` 使用契约 §5 字典；OPC UA 节点 `data_type` 为独立字段（`Float/Double/Int32/...`），不与点位采集类型混用。

### 13.5 编排（平台定义、EdgeCtrl 解析执行）

- 平台：`scada_orchestration` + `scada_orchestration_version`（草稿/发布/版本/回滚）；IR `edgectrl.orchestration/v1`：步骤 `read_point/write_point/wait/condition/notify`；无脚本/复杂 DAG/BPMN。
- 任务：平台生成 `task-{snowflake}`，调用 EdgeCtrl `POST /api/v1/tasks`（`X-Request-Id = task_id` 幂等）；取消/查询走 EdgeCtrl API（平台镜像展示）。
- 执行镜像：`scada_orchestration_run/_run_step/_run_event` 与 EdgeCtrl `orch_task/_step/_event` 对齐；`orchestration_tasks` 由 ingest 推送，平台按 `task_id/step_id/event_id` 幂等；写步骤结果补 `scada_command_log`（`source='orchestration'`）。
- EdgeCtrl 重启不重放进行中的写步骤；Edge 离线时平台触发默认直接失败不排队；V1 触发默认仅 `manual`（周期/条件触发待确认）。
- 写步骤安全：EdgeCtrl 校验 `write_enabled/access/min-max/超时/并发`；平台发布前校验与权限提示；外部 OPC UA 写（`from_ua/both`）默认关闭，开启时必须 Edge 侧校验并回传审计。

### 13.6 已知约束与风险（必须随部署评审）

| 级别 | 项 | 缓解 |
| --- | --- | --- |
| P0 | 双向 HTTP 可达性 | 部署前确认防火墙/路由/TLS；仅单向上行需另立边缘拉取模式（不在 V1） |
| P0 | TLS 与凭证 | 强制 HTTPS，`tls_verify=1` 默认；Edge 安全存储凭证/API Key；禁止明文日志 |
| P0 | OPC UA 树灾备 | 平台 `opcua/export` 保存到 `scada_edge_opcua_backup`，支持 `opcua/import` 回灌；Edge 重装后先恢复树 |
| P0 | 点位删除→映射孤儿 | Edge 标记 `tag_mapping` 失效并在树/心跳暴露；平台提示并提供清理 |
| P0 | 外部 OPC UA 写绕闸门 | 默认只读；开启时 Edge 校验并推送审计，平台记 `scada_command_log(source='opcua_external')` |
| P1 | 配置 apply 重载范围 | 分段 checksum + 局部重载（仅编排变化不打断采集插件） |
| P1 | 平台停机数据缺口 | live 为最新值语义；历史缺口由平台调 Edge 历史接口补拉；告警/任务事件走 outbox |
| P1 | 多副本单活约束 | ingest+WS 同实例（leader/粘性路由）；桌面版不承载 ingest；跨副本广播后续 |
| P1 | 规模上限 | 单 Edge 设备 ≤2000、点位 ≤20000、编排 ≤200；快照默认 ≤8MiB；超限同步前拒绝 |
| P1 | 代理并发编辑 | EdgeCtrl 节点/映射接口带 `revision/expected_revision`（409）；平台透传并提示刷新 |
| P2 | 限流/存储/模拟器 | API Key 限流进程内不精确，Edge 退避+批次幂等；同步日志/批次保留清理；simulator 仅开发开关 |

### 13.7 已决与待确认

- **已决（第一轮）**：平台不做采集；`scada_channel` 上移连接/认证；EdgeCtrl 仅内嵌编排到 `config_snapshot`；EdgeCtrl apply 直接接受平台规范枚举；平台生成手动任务 `task_id`；平台软删保留 90 天；不使用 MQTT；OPC UA Server/节点树在 EdgeCtrl、节点与映射 CRUD 走平台代理→EdgeCtrl HTTP；树短时缓存 + 值走推送的只读镜像（不落平台主表）。
- **已决（第二轮，2026-12-15）**：
  - 远程 OPC UA 浏览**保留**：平台代理调用 EdgeCtrl HTTP（基线）；大数据量可走可选 gRPC（HTTP 回退，`ENABLE_GRPC` 默认关闭）；
  - 编排触发扩展支持 `manual` / `interval` / `point_condition`（EdgeCtrl 内部调度，`orch_trigger_state` 持久化；自动任务 `auto-{edge_code}-{seq}`）；
  - 编排写步骤使用独立权限点 `scada:orchestration:write`；含写步骤的定义发布/执行/自动触发均需满足，快照携带 `allow_write` 标志；
  - 告警推送**启用**（`alarms` item，active/recovered 落 `scada_edge_alarm`）；
  - 推送默认参数确认：live 合并 200ms–1s、心跳 10s、离线阈值 30s、单批 ≤2000 条/2MiB；多副本 V1 确认单活 SCADA 运行时（leader/粘性路由，桌面版不承载 ingest）。
- **仍待确认（非阻塞）**：Edge 离线时手动触发直接失败（默认）；OPC UA 树备份默认开启（变更后/每日导出）；短信/邮件等通知渠道不在 V1；v2 并行/DAG 细节在 Phase 4 方案中细化。

### 13.8 第二轮补充定稿（2026-12-15）

- **远程 OPC UA 浏览**：保留旧 UI 能力；平台 `/scada/opcua` 增加“远程浏览”入口，代理 `POST /api/scada/edges/{edgeId}/opcua/browse` → EdgeCtrl `POST /api/v1/opcua/browse`（HTTP 分页/扁平结果，`max_depth/limit/cursor`）；大地址空间/导出/历史批量可用 gRPC（`OpcUaService.BrowseRemote/GetTree/ExportTree/ImportTree/ReadValues/StreamValues`、`DataService.QueryHistory`，契约草案见 `EdgeCtrl对接/edgectrl.proto`）。gRPC 为可选通道：EdgeCtrl `ENABLE_GRPC` 默认关闭，缺 `grpc_cpp_plugin`/grpcpp 头时自动回退 HTTP；平台使用 `tonic` 客户端，gRPC/HTTP 的业务校验、权限、幂等与错误映射保持一致。
- **周期/条件触发**：`trigger.type` 支持 `manual`、`interval`（`interval_ms`、`start_at`、`overlap_policy: skip|queue`）、`point_condition`（`point_external_id`、`op`、`value`、`debounce_ms`、`cooldown_ms`）；EdgeCtrl 持久化触发状态到 `orch_trigger_state`，重启不重复触发；自动任务 `task_id = auto-{edge_code}-{seq}`，事件仍经 ingest 推送，平台按 `(edge_id, task_id)` 幂等镜像，`trigger_type` 区分来源；平台离线时自动触发仍可运行，写步骤受 `allow_write` 与 Edge 二级校验约束。
- **编排写步骤权限**：新增 `scada:orchestration:write`（独立于 `scada:control:write`）；平台发布/手动执行含 `write_point` 的定义时校验该权限；`config/apply` 快照为定义携带 `allow_write` 布尔值（按发布人权限计算）；EdgeCtrl 执行写步骤前校验 `allow_write`、`device.write_enabled`、点位 `access`、`min/max`、超时与并发；写结果可靠回传平台审计。
- **告警推送**：启用；随 ingest 推送通道上线（Phase 2 起 Edge 侧告警源就绪即推送）；item 字段 `event_id/device_external_id/point_external_id/level/message/state(active|recovered)/ts`，平台按 `(edge_id, event_id)` 幂等落 `scada_edge_alarm`，`/scada/devices` 告警日志 Tab 与 `/scada/monitor` 展示活动告警/恢复。
- **推送默认参数与多副本**：确认默认值（live 合并 200ms–1s、心跳 10s、离线阈值 30s、单批 ≤2000 条/2MiB，均可在 `.env.toml [scada]` 调整）；V1 采用单活 SCADA 运行时（`gateway::coord::try_become_leader` 选主或按 Edge/API Key 粘性路由），桌面版不承载 ingest；跨副本广播、MQTT 等不在 V1。
### 13.9 第三轮补充定稿：Meta2d 编排编辑器与 v2 并行路线（2026-12-15）

- **模块边界**：编排为 **SCADA 模块子模块**（前端 `/scada/orchestrations*` + `components/scada/orchestration/**`；后端 `scada_orchestration*` 表/路由/权限 `scada:orchestration:*`）；复用现有 `components/scada/ScadaCanvas.tsx`、`components/scada/meta2d/loader.ts`、`pens.ts`（新增 `scada-orch-*` 图元）、设备/点位树；`@meta2d/core@2.0.1` 仅 SCADA 相关路由级动态 import；**不依赖** `workflow`/BPMN 模块。
- **编排编辑器**：Meta2d.js 画布 + 结构化属性面板 + Graph↔IR 编译（`components/scada/orchestration/{OrchEditor.tsx,OrchNodePens.ts,OrchPropertyPanel.tsx,orchMapping.ts}`）。`graph_json`（图元/连线/布局）仅平台保存、不下发 EdgeCtrl；`definition_json`（IR）由纯函数 `graphToDefinition`/`definitionToGraph` 编译/还原并 Jest 单测；`definition_hash` 只对 IR 计算。平台保存 `scada_orchestration.graph_json`（草稿）与 `scada_orchestration_version.graph_json`/`ir_version`。
- **交付节奏**：**先 v1 线性+条件（Phase 2/3）**，**Phase 4 升级 v2 并行/DAG**；表结构与 IR 本次即预留：平台 `ir_version`/`graph_json`；EdgeCtrl `orch_task.definition_schema`/`orch_task.max_parallel`、`orch_task_step.attempt`。
- **v2 并行/DAG 预留语义**：`edgectrl.orchestration/v2` 使用 `nodes[]`（`id/type/next[]/on_error/retry`），新增 `start/end/join`，支持 `join_policy: all|any`、`cancel_siblings`、`max_parallel`；join 等待已激活入边、未激活分支不阻塞；任务取消/超时传播到所有并行分支；变量并行写需 join 汇合或只读；`definition_schema` 区分 v1/v2，EdgeCtrl 两种都接受。EdgeCtrl 引擎 Phase 4 增加 DAG 执行器（就绪队列、分支派发、join 屏障、并发上限、取消传播、超时/重试、死锁检测）与节点事件推送。
- **并行写冲突规则（已确认）**：同一 `point_external_id` 可能被并发分支 `write_point` 的定义，**平台发布校验直接拒绝**（要求加 join/合并串行化）；EdgeCtrl `config/validate` 复核并拒绝；运行时按点位/设备加锁串行化作为第二道保护；写步骤仍受 `scada:orchestration:write` + `allow_write` + `write_enabled/access/min-max` 约束。
- **编辑器阶段能力**：Phase 2/3 画布支持线性+条件（v1）；Phase 4 支持分支/合流（v2）与 `/scada/orchestrations/runs` 画布 view 模式状态高亮。
