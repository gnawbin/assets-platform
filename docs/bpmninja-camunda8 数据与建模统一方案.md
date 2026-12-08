# bpmninja 与 Camunda 8 数据与建模统一方案

> 状态：设计评审稿（已完成与代码核对，待 §12.1 决策批准；尚未实施任何代码）
> 日期：2026-12-08
> 适用模块：`apps/backend/src-tauri/crates/workflow`、`apps/backend/src-tauri/crates/database`、`apps/web/src/components/workflow`、`apps/web/src/services/workflowService.ts`
> 关联文档：[bpmninja-adk-graph 工作流引擎改造方案.md](./bpmninja-adk-graph%20工作流引擎改造方案.md)（引擎改造）、[BPMN工作流编辑器迁移方案.md](./知识库模块/BPMN工作流编辑器迁移方案.md)（编辑器迁移）、[工作流-用户与部门选择及会签设计方案.md](./工作流-用户与部门选择及会签设计方案.md)（审批与会签）
> **核心结论：流程创建（建模）可以统一，而且统一点已经存在——`workflow.bpmn_xml` + `assets:EngineConfig`；引擎内部数据不能统一，只能在平台侧用「统一业务表 + `engine_type` 泛化 + 引擎端口适配」实现对外数据统一。运行时不做统一。**

---

## 0. 路径约定

本文路径均相对仓库根目录 `c:\project\assets-platform`：

- 前端工作流编辑器：`apps/web/src/components/workflow`
- 前端工作流 API：`apps/web/src/services/workflowService.ts`
- 后端工作流 crate：`apps/backend/src-tauri/crates/workflow`
- 后端租户/工作流 DDL：`apps/backend/src-tauri/crates/database/src/sql`
- 外部引擎依赖：`apps/backend/src-tauri/Cargo.toml`（bpmninja git rev `74a0d0ee865af4215255d9fed5ce61a0c5a2bcbb`）

---

## 1. 背景与目标

### 1.1 问题

1. 平台执行层已切换到 **bpmninja**（`engine-core` + `bpmn-parser`），进程内嵌、PostgreSQL 持久化；
2. 业界标准流程引擎是 **Camunda 8（Zeebe）**，评审方与客户常问「能否与 Camunda 8 互通、能不能统一」；
3. 目前仓库内**没有任何 Camunda 8 相关代码或配置**，也没有 `zeebe` 命名空间处理，仅在文档里出现两处「Camunda Modeler 可打开」的兼容性说明；
4. 若不提前把「统一」的边界说清楚，后续容易出现两种错误倾向：**要么以为「换引擎就行」，要么以为「完全无法互通」**。

### 1.2 目标

1. 明确「统一」的三层含义与可行边界（建模 / 数据 / 运行时）；
2. 固化一个**引擎无关的统一业务数据模型**，使同一套前端、API、表可以承载 bpmninja 与 Camunda 8 两种引擎；
3. 固化 **BPMN 方言编译层**，让「一次建模、多引擎部署」成为可实现的能力；
4. 给出分阶段实施路线、验收方式与风险，**不改动现有 bpmninja 主链路**。

### 1.3 非目标

- **不**把 Camunda 8 集群作为默认依赖打进桌面端（与 `bpmninja-adk-graph 工作流引擎改造方案.md` §1.3「单机 Tauri 进程内 worker、可离线」冲突）；
- **不**统一引擎内部存储（bpmninja 的 `bpmn_engine_*` 与 Zeebe 的 exporter 数据）；
- **不**实现 FEEL / Rhai 之间完整的自动表达式翻译；
- **不**在本期引入 DMN、表单引擎、Operate/Tasklist 前端嵌入。

---

## 2. 现状盘点（代码事实）

### 2.1 分层与关键文件

| 层 | 现状 | 位置 |
|---|---|---|
| 建模 | bpmn-js 18.31.1，**只画标准 BPMN 2.0**；执行参数走 `bpmn:extensionElements / assets:EngineConfig` | `apps/web/src/components/workflow/bpmn/**`、`bpmn/moddle/assetsModdle.ts` |
| 业务模板 | 9 种预置（trigger / agent / approval / skill / llm / condition / code / workflow / output），**都是标准 BPMN 元素**，不是私有节点 | `bpmn/mapping/nodeKinds.ts:22-113` |
| 语义归类 | `classifyBpmnElement()`：元素类型优先，`ServiceTask` 再看 `implementation` / `assets:kind` | `bpmn/mapping/nodeKinds.ts:176-204` |
| 交换格式 | 标准 BPMN XML 入库独立列 `workflow.bpmn_xml TEXT`，注释写明「编辑器与外部 BPMN 工具的无损交换格式」 | `crates/database/src/sql/tenant_workflow_migration.sql:7,15` |
| 执行 IR | `WorkflowDefinition{name,nodes,edges,variables?,config?,bpmn_xml?}` | `crates/workflow/src/types.rs:73-93`、`apps/web/src/services/workflowService.ts:121-136` |
| 编译 | `BpmnCompiler::compile(xml, ir)`：`parse_bpmn_xml` 后**用 IR 覆盖** ServiceTask topic、UserTask assignee、条件与拒绝分支 | `crates/workflow/src/bpmn.rs:19-104,110-162` |
| 定义指纹 | `FNV-1a(xml + IR.nodes + IR.edges)`，仅做变更检测 | `crates/workflow/src/bpmn.rs:186-208` |
| 引擎 | bpmninja `engine-core` + `bpmn-parser`，git commit 固定，进程内嵌 | `apps/backend/src-tauri/Cargo.toml:295-296` |
| 引擎数据 | `bpmn_engine_object(kind,id,instance_id,definition_key,topic,worker_id,lock_expiration,data)`、`bpmn_engine_history`、`bpmn_engine_file`、`bpmn_engine_completed` | `tenant_workflow_migration.sql:46-87` |
| 业务数据 | `workflow`、`workflow_execution`、`workflow_approval_group`、`workflow_approval_vote`、`workflow_agent_run`、`workflow_agent_checkpoint` | `tenant_tables.sql:990-1040`、`tenant_workflow_migration.sql:89-160` |
| 引擎键类型 | `engine_definition_key UUID`、`engine_instance_id UUID`、`waiting_task_id UUID`、`approval_group.engine_task_id UUID`、`agent_run.engine_task_id UUID` | 同上 |
| 状态投影 | `map_instance_state(InstanceState) → MappedStatus{status,bpmn_status}` | `crates/workflow/src/types.rs:362-416` |
| 服务面 | Tauri 命令与 HTTP 路由**共享** `WorkflowService` | `crates/workflow/src/workflow_service.rs`、`crates/api/src/workflow_routes.rs` |

### 2.2 关键事实（决定方案走向）

1. **当前 IR 才是真源**：`BpmnCompiler::compile(xml, ir)` 会用 IR 重写 XML 解析结果（`bpmn.rs:33-99`），说明执行契约实际来自 `definition`，`bpmn_xml` 只是「交换格式」。
2. **业务表已经是「双键」模式**：业务主键 `BIGSERIAL` + 引擎 ID 独立列（`engine_instance_id` 等），说明「引擎可插拔」的抽象缝已经存在，只缺 `engine_type` 与键类型泛化。
3. **会签/或签在平台侧实现**：bpmninja 的 `BpmnElement::UserTask(String)` **没有** `multi_instance`（只有 `ServiceTask` / `ScriptTask` / `SendTask` 有，见 `engine-core/src/domain/element.rs`），会签靠 `workflow_approval_group` + `workflow_approval_vote` 自己算票。**这张表本身就是引擎无关的**，Camunda 8 可直接复用。
4. **bpmninja 已经兼容 Camunda 7 的属性**：`bpmn-parser` 中 `ServiceTask` topic 取值顺序为 `data-topic → data-handler → camunda:topic → 节点 id`（`parser.rs:653`），`UserTask` assignee 为 `data-assignee → camunda:assignee → "unassigned"`（`parser.rs:175-176`、`models.rs:400-423`）。**但它完全不认 `zeebe:*`**（`bpmn-parser` 源码无任何 `zeebe` 引用）。
5. **Camunda 8 的键是 int64**：`processInstanceKey` / `processDefinitionKey` / `userTaskKey` / `jobKey` 均为数值；bpmninja 是 `Uuid`（`engine-core/src/domain/definition.rs:12`、`engine-core/src/runtime/pending.rs:11,29,31`）。这是数据层唯一的硬性类型冲突。
6. **DTO 层的引擎键其实已经是 `String`**：`WorkflowExecution.engine_instance_id / engine_definition_key / waiting_task_id`（`types.rs:156-168`）与 `StoredWorkflow.engine_definition_key`（`types.rs:318`）都是 `Option<String>`，查询也已用 `::text` 取值（`workflow_service.rs:311-313,373`）。`Uuid` 只残留在四处：`approval_group.rs` 的函数签名（`:21,44,84,150,174,354`）、`projection.rs:124` 的 `try_get::<Option<Uuid>>`、`workflow_service.rs` 的 `Uuid::parse_str`（`:725-756,939`）与 bind（`:816,975,1160-1188`）。因此 §9 Phase 1 里「`types.rs` 引擎键改 `String`」**已经完成**，真正要做的是 SQL 列类型 + 上述四处代码。
7. **迁移脚本每次启动都会执行**：`migrate_tenant_workflow_tables()` 既在租户建表后调用（`postgres.rs:896`），也在启动时对全部启用租户调用（`postgres.rs:944-961`）。因此 §5.2 的 DDL **不能**裸写 `DROP INDEX / CREATE INDEX` —— 否则每次开机都会重建 `workflow_execution` 的索引。脚本用 `DO` 块判断 `information_schema.columns.data_type` 后才执行「改类型 + 重建索引」；`split_sql_statements()` 已支持 dollar-quoting（`postgres.rs:760-773`），`DO $$ ... $$;` 可用。

---

## 3. 「统一」的三层判断

```text
┌────────────────────────────────────────────────────────────────┐
│ 第 1 层  流程创建（建模）        ✅ 可以统一，统一点已存在         │
│   公共资产：标准 BPMN 2.0 XML + assets:EngineConfig              │
│   差异：方言（data-* / camunda:* vs zeebe:*）+ 表达式（${} vs FEEL）│
│   手段：方言编译器（一次建模 → 多方言部署）                       │
├────────────────────────────────────────────────────────────────┤
│ 第 2 层  业务数据                ✅ 可以统一（需泛化键类型）       │
│   workflow / workflow_execution / approval_group / vote          │
│   / agent_run 五个实体本就是引擎无关概念                         │
│   手段：engine_type + engine_ref(TEXT) + 统一投影                │
├────────────────────────────────────────────────────────────────┤
│ 第 3 层  运行时与引擎内部存储     ❌ 不统一，也不该统一            │
│   bpmninja：进程内库 + 同库 JSONB                                │
│   Camunda 8：独立集群 + exporter(ES / OpenSearch / RDBMS)         │
│   手段：只在「读模型 / 待办 / 状态」上收敛                       │
└────────────────────────────────────────────────────────────────┘
```

### 3.1 第 1 层：流程创建可以统一

- **统一点 1**：BPMN 2.0 XML 本身。两边都能消费；导出的 `.bpmn` 在 bpmn.io / Camunda Modeler 可打开（已在 `BPMN工作流编辑器迁移方案.md` §7 列为待验收项）。
- **统一点 2**：`assets:EngineConfig`（`assetsModdle.ts:19-63`）承载的是**引擎无关语义**：`kind / skillId / prompt / field / operator / value / assignee / approvalType / …`。它可以编译成 bpmninja 的 `data-*`，也可以编译成 Camunda 8 的 `zeebe:*`。
- **统一点 3**：结构化条件（`field / operator / value`）—— FEEL 可以**生成**，不需要「翻译」。

结论：**「创建流程」这一层不只是「有统一点」，而是「统一已经是当前架构的自然延伸」**，缺的只是一个 `dialect` 出口。

### 3.2 第 2 层：业务数据可以统一，引擎内部数据不行

- **可以统一**：定义、执行记录、待办、会签投票、Agent 运行记录 —— 这些都是**平台概念**，字段绝大多数与引擎无关，只需把 3 类 `UUID` 引擎键泛化为 `TEXT` 并加 `engine_type`。
- **不能统一**：`bpmn_engine_object / history / file / completed`（bpmninja 私有持久化）与 Zeebe 记录 / Operate 数据（在集群里，只能通过 API 或 exporter 读）。

### 3.3 第 3 层：运行时不统一

| 维度 | bpmninja | Camunda 8 |
|---|---|---|
| 形态 | Rust 库，进程内嵌 | 独立集群（Zeebe + Gateway + ES/OpenSearch + Operate/Tasklist/Identity + Keycloak） |
| 离线 | ✅ 桌面端可离线 | ❌ 必须联网 |
| 租户 | schema-per-tenant（每租户独立 engine / worker / persistence） | `tenantId`（8.3+） |
| 表达式 | `${...}` + `contains()` / `isEmpty()` + Rhai 脚本 | FEEL（`= amount > 100`） |
| 工具 | 无 | Operate（可观测）、Tasklist（待办）、表单、DMN |

---

## 4. 建模方言差异与统一规则

### 4.1 属性映射表（本方案的核心表）

| 语义 | 现状（bpmninja 侧写入/识别） | Camunda 8（Zeebe 方言） | 转换方式 |
|---|---|---|---|
| ServiceTask 任务类型 | `data-topic` / `data-handler` / `camunda:topic`（`parser.rs:653`） | `zeebe:taskDefinition type="..." retries="3"` | 属性搬移，值取 `topic ?? skill:<skillId> ?? ai-agent-task` |
| 任务参数 / 请求头 | `assets:EngineConfig.params`（JSON 字符串） | `zeebe:taskHeaders`（`zeebe:header key/value`） | JSON 展开为多个 header |
| UserTask 审批人 | `data-assignee`（同时兼容 `camunda:assignee`，`parser.rs:175`） | `zeebe:assignmentDefinition assignee="..."` | 属性搬移 |
| 会签 / 或签 | `data-assignee="group:<id>"` + `workflow_approval_group`（成员投票） | `candidateGroups`，或直接用平台表（引擎无原生多用户投票） | 统一走平台表，不依赖引擎多实例 |
| 表单 | `assets:EngineConfig.approvalTitle / approvalDescription / params` | `zeebe:formDefinition`（字段名 8.6 起由 `formKey` 改为 `formId`，需按目标版本核对） | 本期不生成表单，仅在 `taskHeaders` 透传 |
| 条件分支 | `bpmn:FormalExpression` body = `${field op value}`（`modelerApi.ts:198-210`） | FEEL：`= field > 100` | 由 `field / operator / value` **生成** FEEL，不翻译自由表达式 |
| 脚本任务 | `bpmn:ScriptTask` + **Rhai** | 需 job worker 或表达式（按目标版本核对支持度） | 标记「仅 bpmninja」，导出时硬校验告警 |
| 子流程 | `bpmn:CallActivity` + `calledElement` | `zeebe:calledElement processId propagateAllChildVariables` | 属性搬移 |
| 消息事件 | `message_name`，**无 correlationKey**（signal 明确无 business key，`runtime/pending.rs:86-89`） | `zeebe:subscription correlationKey="= orderId"` | 需新增结构化 `correlationKey` 字段，禁止自由表达式 |
| 定时器 | `TimerDefinition` | ISO-8601 duration，或 `= date and time(...)` FEEL | 结构化 duration 优先 |
| 输入输出映射 | 平台变量直接读写实例变量（扁平 `HashMap`） | `zeebe:ioMapping`（FEEL source / target） | 本期不生成，变量名约定为 `平台命名空间.变量` |

### 4.2 统一规则（必须遵守）

1. **唯一真源是 BPMN XML + `assets:EngineConfig`**，IR 降级为「派生 + 校验产物」（见 §5.3）。
2. **UI 只允许结构化条件**（`field / operator / value`）；自由表达式输入框标注「仅 bpmninja 可执行」，导出 Camunda 8 时给出校验错误而非静默丢弃。
3. **脚本任务、无 correlationKey 的消息事件、Rhai 专属能力**一律显式标注引擎限制。
4. 方言转换是**幂等函数**：`assets → zeebe → assets` 往返必须保留 `assets:*` 与 `data-*`（未知扩展在 bpmn-js 中进 `$attrs`，可原样序列化）。

---

## 5. 统一数据模型

### 5.1 设计原则

1. **引擎键一律 `TEXT`**（bpmninja 写 UUID 字符串，Camunda 8 写 int64 字符串）；
2. **每张引擎相关表加 `engine_type`**；唯一索引形状按 §12.1 D4 定为**方案 A：保持不变**（现状 `engine_task_id` 单列已能满足幂等，且 UUID 串与 int64 串不会相撞），`engine_type` 本期只作过滤 / 统计维度，不进唯一键；
3. **业务键与引擎键分离**（现状已如此，保持不变）；
4. **引擎内部表不加 `engine_type`**（`bpmn_engine_*` 是 bpmninja 私有，Camunda 8 侧不落这些表）。

### 5.2 DDL 增量（幂等，追加进 `tenant_workflow_migration.sql`）

```sql
-- ===== 5.2.1 定义侧 =====
ALTER TABLE {schema}.workflow
    ADD COLUMN IF NOT EXISTS engine_type   TEXT NOT NULL DEFAULT 'bpmninja',
    ADD COLUMN IF NOT EXISTS model_dialect TEXT NOT NULL DEFAULT 'assets';

COMMENT ON COLUMN {schema}.workflow.engine_type IS '执行引擎：bpmninja / camunda8';
COMMENT ON COLUMN {schema}.workflow.model_dialect IS 'BPMN 扩展方言：assets（默认）/ zeebe';

-- 引擎键统一 TEXT：只在列类型仍为 uuid 时执行一次（见 §2.2 事实 7）
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM information_schema.columns
               WHERE table_schema = '{schema}' AND table_name = 'workflow'
                 AND column_name = 'engine_definition_key' AND data_type = 'uuid') THEN
        ALTER TABLE {schema}.workflow
            ALTER COLUMN engine_definition_key TYPE TEXT USING engine_definition_key::text;
    END IF;
END $$;

-- ===== 5.2.2 执行侧 =====
ALTER TABLE {schema}.workflow_execution
    ADD COLUMN IF NOT EXISTS engine_type  TEXT NOT NULL DEFAULT 'bpmninja',
    ADD COLUMN IF NOT EXISTS engine_scope TEXT;

COMMENT ON COLUMN {schema}.workflow_execution.engine_scope
    IS 'bpmninja: 租户 schema；camunda8: tenantId';

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM information_schema.columns
               WHERE table_schema = '{schema}' AND table_name = 'workflow_execution'
                 AND column_name = 'engine_instance_id' AND data_type = 'uuid') THEN
        ALTER TABLE {schema}.workflow_execution
            ALTER COLUMN engine_instance_id    TYPE TEXT USING engine_instance_id::text,
            ALTER COLUMN engine_definition_key TYPE TEXT USING engine_definition_key::text,
            ALTER COLUMN waiting_task_id       TYPE TEXT USING waiting_task_id::text;

        -- ALTER COLUMN ... TYPE 会自动重建依赖索引（idx_wfe_instance:42、idx_wfe_waiting_task:44），
        -- 无需显式 DROP/CREATE INDEX；索引形状按 §12.1 D4 方案 A 保持不变。
    END IF;
END $$;

-- ===== 5.2.3 审批组 / 投票 / Agent 运行记录 =====
-- 三张表必须一起改：group 与 vote 共用同一 engine_task_id，类型不一致会导致写入冲突。
ALTER TABLE {schema}.workflow_approval_group
    ADD COLUMN IF NOT EXISTS engine_type TEXT NOT NULL DEFAULT 'bpmninja';
ALTER TABLE {schema}.workflow_approval_vote
    ADD COLUMN IF NOT EXISTS engine_type TEXT NOT NULL DEFAULT 'bpmninja';
ALTER TABLE {schema}.workflow_agent_run
    ADD COLUMN IF NOT EXISTS engine_type TEXT NOT NULL DEFAULT 'bpmninja';

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM information_schema.columns
               WHERE table_schema = '{schema}' AND table_name = 'workflow_approval_group'
                 AND column_name = 'engine_task_id' AND data_type = 'uuid') THEN
        ALTER TABLE {schema}.workflow_approval_group
            ALTER COLUMN engine_task_id TYPE TEXT USING engine_task_id::text;
    END IF;

    IF EXISTS (SELECT 1 FROM information_schema.columns
               WHERE table_schema = '{schema}' AND table_name = 'workflow_approval_vote'
                 AND column_name = 'engine_task_id' AND data_type = 'uuid') THEN
        ALTER TABLE {schema}.workflow_approval_vote
            ALTER COLUMN engine_task_id TYPE TEXT USING engine_task_id::text;
    END IF;

    IF EXISTS (SELECT 1 FROM information_schema.columns
               WHERE table_schema = '{schema}' AND table_name = 'workflow_agent_run'
                 AND column_name = 'engine_task_id' AND data_type = 'uuid') THEN
        ALTER TABLE {schema}.workflow_agent_run
            ALTER COLUMN engine_task_id TYPE TEXT USING engine_task_id::text;
    END IF;
END $$;

-- 唯一索引策略见 §12.1 D4。方案 A（推荐）：保持现有唯一索引形状，只改列类型。
-- 方案 B（复合键）时改为：
--   DROP INDEX IF EXISTS {schema}.uq_approval_group_task;
--   CREATE UNIQUE INDEX uq_approval_group_task
--       ON {schema}.workflow_approval_group(engine_type, engine_task_id);
--   DROP INDEX IF EXISTS {schema}.uq_approval_vote_task_user;
--   CREATE UNIQUE INDEX uq_approval_vote_task_user
--       ON {schema}.workflow_approval_vote(engine_type, engine_task_id, user_id);
--   DROP INDEX IF EXISTS {schema}.uq_agent_run_task;
--   CREATE UNIQUE INDEX uq_agent_run_task
--       ON {schema}.workflow_agent_run(engine_type, engine_task_id);
--   （并同步改写 approval_group.rs:59-70 的 ON CONFLICT (engine_task_id) 与全部单列查询）
```

> 注意：
> 1. `ALTER COLUMN ... TYPE TEXT USING ...::text` 方向安全（UUID → TEXT 无损），但会**重建依赖索引**，且**无法无损回退**（见 §10 第 4 条）；
> 2. 迁移入口已存在且**每次启动都会执行**：`migrate_tenant_workflow_tables()` 在租户建表后（`crates/database/src/postgres.rs:896`）与启动时对全部启用租户（`:944-961`）各执行一次。因此本文 DDL 一律用 `DO $$` 判断 `information_schema.columns.data_type` 后才执行 `ALTER COLUMN ... TYPE`（依赖索引由 PostgreSQL 自动重建），避免每次开机重复改类型、重建索引；`{schema}` 占位符是整文件字符串替换（`postgres.rs:860`），写进 dollar-quoted 块里的 `'{schema}'` 同样会被替换；
> 3. `split_sql_statements()` 已支持 dollar-quoting（`postgres.rs:760-773`），`DO $$ ... $$;` 可安全写入 SQL 文件；整个文件在**单个事务**中执行（`postgres.rs:808-843`），因此不能用 `CREATE INDEX CONCURRENTLY`；
> 4. `workflow_approval_vote.engine_task_id` **必须与 `workflow_approval_group.engine_task_id` 一起改**：`approval_group.rs:230-237` 会用同一个 task id 同时写 group 与 vote，类型不一致直接写入失败（原稿漏项，见 §14-1）；
> 5. 唯一索引策略二选一（§12.1 D4）：**方案 A（推荐）**保持现有索引形状不变（`uq_approval_group_task(engine_task_id)` :104、`uq_approval_vote_task_user(engine_task_id, user_id)` :120、`uq_agent_run_task(engine_task_id)` :156），`ON CONFLICT (engine_task_id)`（`approval_group.rs:62`）与 5 处单列查询无需改动；**方案 B** 改复合键，则必须同步改写 `ON CONFLICT` 与全部单列查询，否则复合索引对单列查询不可用（PostgreSQL 不会用 `(a,b)` 索引的 `b` 列单独查找）；
> 6. 代码侧连带改动（属 Phase 1，本文档只登记清单）：`approval_group.rs` 的 `Uuid` 签名（`:21,44,84,150,174,354`）、`projection.rs:124` 的 `try_get::<Option<Uuid>>`、`workflow_service.rs:725-756,939` 的 `Uuid::parse_str`、`:816,975,1160-1188` 的 `Uuid` bind —— 列改成 `TEXT` 后 bind 必须改用 `.to_string()`，否则报 `column is of type text but expression is of type uuid`。

### 5.3 真源反转（配套的架构变更）

| 项 | 现状 | 目标 |
|---|---|---|
| 真源 | `definition`（IR） | `bpmn_xml`（BPMN + `assets:EngineConfig`） |
| IR 角色 | 执行契约 | 派生视图 + 校验产物（列表展示、`node_types`、兼容旧数据） |
| `BpmnCompiler` | `compile(xml, ir)` 用 IR 覆盖 | `compile(xml)` 产出 `ProcessDefinition`；IR 仅在缺扩展时兜底 |
| `definition_hash` | `FNV(xml + IR)` | `FNV(规范化后的 xml)`（保证两引擎指纹一致），实现时**加 `v2:` 前缀**标明算法版本 |
| 旧数据 | 均有 `definition`，`bpmn_xml` 可能为空 | 启动迁移时用 `definitionToBpmn` 回填（函数已存在：`mapping/definitionToBpmn.ts`） |

> **指纹算法变更的运维影响（必须在实施说明里写明）**：`definition_hash` 从 `FNV(xml + IR)` 改为 `FNV(规范化 xml)` 后，所有存量 `workflow.definition_hash` 都会与新算法不匹配，
> `ensure_deployed()`（`workflow_service.rs:1161`）会判定「定义已变化」而**重新部署一次**。这是预期行为，不是故障；
> 加 `v2:` 前缀的作用是让日志/排查能一眼区分「算法版本变了」和「流程真的改了」。

### 5.4 字段映射（统一模型 ↔ 两引擎）

| 平台统一字段 | bpmninja 来源 | Camunda 8 来源（REST v2 / Operate 读模型，按目标版本核对） |
|---|---|---|
| `workflow.engine_definition_key` | `ProcessDefinition.key`（UUID） | `processDefinitionKey`（int64）/ `bpmnProcessId` |
| `workflow.engine_version` | `ProcessDefinition.version`（i32） | `processDefinitionVersion` |
| `workflow.definition_hash` | `FNV(xml)` | 平台自算（引擎无对应概念） |
| `workflow.model_dialect` | `assets` | `zeebe` |
| `execution.engine_instance_id` | `ProcessInstance.id`（UUID） | `processInstanceKey`（int64） |
| `execution.engine_scope` | 租户 schema | `tenantId` |
| `execution.current_node_id` | token 的 `node_id` | `elementId` |
| `execution.status` | `map_instance_state()` | `ACTIVE / COMPLETED / TERMINATED` + incident |
| `execution.bpmn_status` | `waiting_user_task` / `waiting_service_task` / … | element state + `incident.errorType` |
| 待办 `task_id` | `PendingUserTask.task_id`（UUID） | `userTaskKey`（int64） |
| 待办 `assignee` | `UserTask(String)` | `assignmentDefinition.assignee` |
| 待办 `approval_type / members` | `workflow_approval_group`（平台表） | 同左（平台表，不依赖引擎） |
| ServiceTask | `PendingServiceTask{topic, worker_id, lock_expiration, retries, error_message}` | job：`type / worker / timeout / retries / state` |
| 失败重试 | `fail_service_task(..., retries, error_*)` → `CompletedWithError` | incident（`errorType / errorMessage / retries`） |
| 变量 | 扁平 `HashMap<String, Value>` | 带 scope 的变量树 → 拍平为 `平台命名空间.变量` |
| 历史 | `bpmn_engine_history(event_type,node_id,timestamp,data)` | Operate 的 element instance / 审计记录 |

---

## 6. 引擎端口抽象

### 6.1 目录结构（目标）

```text
apps/backend/src-tauri/crates/workflow/src/
  engine/
    mod.rs        # trait WorkflowEnginePort + EngineRegistry（按租户返回实现）
    bpmninja.rs   # 包住现有 engine-core 调用（把 service.rs 的调用平移进来）
    camunda8.rs   # 可选 feature "camunda8"：REST v2 / Zeebe gRPC
  bpmn/
    mod.rs        # 解析 + 校验
    dialect/
      mod.rs      # trait BpmnDialect { to_target(xml, ir) -> Result<String, String> }
      assets.rs   # 现状：data-* + assets:EngineConfig（默认）
      zeebe.rs    # zeebe:taskDefinition / assignmentDefinition / ioMapping + FEEL 生成
```

### 6.2 平台层枚举（trait 的前置类型）

现状 `map_instance_state()` 直接吃 `engine_core::runtime::InstanceState`（`types.rs:363-415`），
camunda8 侧没有这个类型可映射 —— 所以端口抽象必须先引入平台层枚举，两端各自 `match` 到它：

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EngineType {
    Bpmninja,
    Camunda8,
}

impl EngineType {
    /// 与 `workflow.engine_type` 列取值一致（bpmninja / camunda8）
    pub fn as_str(self) -> &'static str { /* ... */ }
    /// 反序列化；未知取值报错而不是静默回退
    pub fn parse(raw: &str) -> Result<Self, String> { /* ... */ }
}

/// 引擎无关的实例运行态，字段与 §5.4 的统一状态口径一一对应。
#[derive(Debug, Clone)]
pub struct EngineInstanceState {
    pub status: String,      // running / waiting / success / failed / suspended
    pub bpmn_status: String, // waiting_user_task / waiting_service_task / ...
    pub current_node_id: Option<String>,
    pub variables: HashMap<String, Value>,
    /// camunda8 的 incident（errorType / errorMessage / retries）；bpmninja 侧恒为 None
    pub incident: Option<EngineIncident>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineIncident {
    pub error_type: String,
    pub error_message: String,
    pub retries: Option<i32>,
}
```

`map_instance_state()` 的职责随之拆成两个实现：`engine/bpmninja.rs` 保留现有 `match`
（`types.rs:363-415`）把 `engine_core` 状态拍平为 `EngineInstanceState`；`engine/camunda8.rs`
把 `ACTIVE / COMPLETED / TERMINATED` + incident 映射到同一口径。

### 6.3 Trait 草案

```rust
/// 引擎无关的部署与运行契约。bpmninja 与 camunda8 各自实现。
#[async_trait::async_trait]
pub trait WorkflowEnginePort: Send + Sync {
    fn engine_type(&self) -> EngineType;

    async fn deploy(&self, xml: &str) -> Result<DeployedDefinition, String>;
    async fn start(
        &self,
        def: &DeployedDefinition,
        vars: HashMap<String, Value>,
    ) -> Result<String, String>;
    async fn cancel(&self, instance_ref: &str) -> Result<(), String>;
    async fn get_instance(&self, instance_ref: &str) -> Result<EngineInstanceState, String>;

    /// ServiceTask 拉取（bpmninja: fetch_and_lock；camunda8: activate jobs）
    async fn fetch_service_tasks(
        &self,
        worker: &str,
        topics: &[String],
        max: usize,
    ) -> Result<Vec<EngineJob>, String>;
    async fn complete_service_task(
        &self,
        job: &EngineJob,
        vars: HashMap<String, Value>,
    ) -> Result<(), String>;
    async fn fail_service_task(
        &self,
        job: &EngineJob,
        retries: i32,
        message: &str,
    ) -> Result<(), String>;

    /// 人工任务
    async fn list_user_tasks(&self, filter: UserTaskFilter) -> Result<Vec<EngineUserTask>, String>;
    async fn complete_user_task(
        &self,
        task_ref: &str,
        vars: HashMap<String, Value>,
    ) -> Result<(), String>;
}
```

要点：

1. `instance_ref / task_ref / job_ref` 一律 `String`，与 §5 的 `TEXT` 键对齐；
2. `EngineRegistry` 复用现有按租户的 runtime 注册表（`service.rs` 的 `TenantWorkflowRuntime`），按 `engine_type` 选择实现；
3. **默认只编译 `bpmninja`**；`camunda8` 走 Cargo feature + 运行时配置（URL / ClientId / Secret / TenantId），桌面端默认关闭；
4. `get_instance()` 返回 §6.2 的 `EngineInstanceState`（**不是** `engine_core::runtime::InstanceState`），否则 camunda8 实现无处映射；
5. `UserTaskFilter` 要能表达「待我审批」这个平台语义：bpmninja 侧是 `assignee` 精确比较 + `group:` 分组展开（`workflow_service.rs:838-897`），camunda8 侧是 `assignee` / `candidateGroup` + `tenantId` 过滤 —— 两侧口径必须写进 trait 文档注释，否则会退化成两个私有实现。

### 6.4 依赖变更（实施前需确认）

| 位置 | 现状 | 需新增 | 说明 |
|---|---|---|---|
| 后端 `crates/workflow` | 无直接 XML 操作库（解析走 `bpmn-parser`） | `quick-xml` | `dialect/zeebe.rs` 需要改写 XML；`quick-xml` 已在 `apps/backend/src-tauri/Cargo.lock`（0.39.4 / 0.42.0，目前是传递依赖），提升为直接依赖不会引入新版本 |
| 前端 `apps/web` | `bpmn-js 18.31.1`、`bpmn-moddle 10.3.1` | `camunda-bpmn-moddle` | 不加也能导出：`zeebe:*` 会落 `$attrs` 并原样序列化，但**没有 schema 校验**，属性面板也读不到结构化字段；§7 的 `applyZeebeFields()` 依赖它 |
| 后端 camunda8 适配器 | 无 | REST v2 复用现有 `reqwest 0.13.5`；gRPC 需 `tonic` + `prost` | 若决策 D3 定为「暂不接入」，本期**不引入** `tonic`，避免为空能力付编译时长 |

---

## 7. 前端统一属性面

| 项 | 现状 | 变更 |
|---|---|---|
| Moddle 扩展 | `assets:EngineConfig`（35 个属性，`assetsModdle.ts:19-63`） | 增加 `candidateGroups / formKey / correlationKey / retries / timeout / dialect` |
| 写入方式 | `businessObject.set('data-assignee', …)` → 进 `$attrs`（`modelerApi.ts:163-186`） | 保持；另加 `applyZeebeFields()`，仅在「目标引擎 = camunda8」时写 `zeebe:*`（需引入 `camunda-bpmn-moddle`，否则 `zeebe:*` 会落 `$attrs`：仍可原样导出，但无校验） |
| 条件编辑 | `field / operator / value` → 生成 `${...}`（`modelerApi.ts:190-228`） | 抽出 `formatCondition(dialect, …)`：`assets` 出 `${}`，`zeebe` 出 `= …`（FEEL） |
| 导出菜单 | 「导出 BPMN XML (.bpmn)」/「导出工作流 JSON」（`WorkflowEditor.tsx:592-595`） | 增加「导出 Camunda 8 BPMN (.bpmn)」；导入时自动嗅探方言（存在 `zeebe:` 命名空间 → `model_dialect = zeebe`） |
| 校验 | `validateDefinition()`（`mapping/helpers.ts`） | 增加方言校验：目标为 zeebe 时禁止 Rhai 脚本、自由表达式、无 `correlationKey` 的消息事件 |

---

## 8. 三条路线与取舍

| 路线 | 内容 | 成本 | 收益 | 风险 |
|---|---|---|---|---|
| **A. 建模方言统一** | 后端 `dialect/zeebe.rs` + 前端导出入口 + 方言校验；数据层不动 | 低（1~2 周） | `.bpmn` 可移植；与 Camunda 7/8 工具链互通；不改执行链路 | 表达式 / 脚本能力受限，需 UI 明确提示 |
| **B. 业务数据统一 + 引擎端口**（推荐长期） | A + `engine_type` 泛化 + `WorkflowEnginePort` + camunda8 适配器（可选启用）+ 统一投影 | 中高（4~6 周） | 同套 UI / 表 / API 双引擎；未来可平移 Zeebe | UUID → TEXT 迁移；变量作用域拍平；incident 语义映射；新增运维面 |
| **C. 整体替换 Camunda 8** | 去掉进程内引擎 | 高 | 直接用 Operate / Tasklist / DMN / 表单 | 与「桌面单机可离线」目标冲突；需 ES / Keycloak / 集群；授权与运维成本 |

**推荐：先 A，再按需 B；不做 C。**

判断依据：

- A 的产出（可在 Camunda Modeler 打开并部署的 `.bpmn`）本身就是「流程创建统一」的证明，且零风险；
- B 的价值在「一套后台管两种引擎」，只有在确实要接 Camunda 8 执行时才需要；
- C 会牺牲桌面端离线能力，且与既有引擎改造方案的非目标直接冲突。

---

## 9. 实施阶段

| 阶段 | 内容 | 交付物 | 验收 |
|---|---|---|---|
| **Phase 0** | 本文档定稿 + 决策记录（§12.1） | 本文档 | 评审通过 |
| **Phase 1** | 数据泛化：§5.2 DDL + `approval_group.rs` / `projection.rs` / `workflow_service.rs` 的 `Uuid` → `String`（§2.2 事实 6：DTO 已是 `String`，**无需**再改 `types.rs`） | 迁移脚本、引擎键 DTO | 同一 schema 连续迁移 3 次：第 2/3 次不再执行 `ALTER COLUMN`、`idx_wfe_instance` 未被重建；`cargo test -p workflow` 通过；旧数据可读写 |
| **Phase 2** | 真源反转：`bpmn.rs` 改为 XML 优先；`definition_hash` 只算 XML；旧数据用 `definitionToBpmn` 回填 | `bpmn.rs` 改造 | 同一流程重复保存不重复部署；旧记录可正常加载 |
| **Phase 3** | 引擎端口：`engine/mod.rs` trait + `bpmninja.rs` 实现；`workflow_service.rs` 只依赖 trait | trait、实现 | 现有 E2E（设计 → 保存 → 执行 → 审批 → 完成）不回归 |
| **Phase 4** | BPMN 方言：`bpmn/dialect/zeebe.rs` + 前端导出/导入 + 方言校验 | 方言模块、UI 菜单 | 同一 `.bpmn` 在 bpmninja 可解析、在 Camunda Modeler 可打开并部署（人工验证） |
| **Phase 5** | `camunda8` 适配器（feature 开关，默认关） | `engine/camunda8.rs` | 配置自建 / SaaS 后跑通：部署 → 启动 → job → user task → 完成 / 取消 |
| **Phase 6** | 前端结构化字段扩展（`candidateGroups / formKey / correlationKey`）+ 面板提示 | `assetsModdle.ts`、`EngineFieldsPanel.tsx` | `pnpm test -- bpmnMapping` 通过；面板回显正确 |

**统一验证命令**

```bash
cd apps/backend/src-tauri
cargo check -p workflow
cargo test -p workflow
```

```bash
cd apps/web
pnpm test -- bpmnMapping
pnpm build
```

> Phase 1 的迁移验收**不在上述命令内**：`docker-compose.yml` 没有 postgres 服务，需先自备一个 PG，再对同一 tenant schema 连续执行迁移 3 次（第 2/3 次不应再出现 `ALTER COLUMN`），执行前先备份（见 §11）。

**新增测试建议**

| 测试 | 覆盖点 |
|---|---|
| `crates/workflow/tests/bpmn_dialect.rs` | `assets → zeebe → assets` 往返、FEEL 生成、非法脚本告警 |
| `apps/web/src/tests/components/workflow/bpmnDialect.test.ts` | 前端方言嗅探与导出 |
| fixtures：`crates/workflow/tests/fixtures/{agent_approval.assets.bpmn, agent_approval.zeebe.bpmn}` | 双方言等价性基线 |

---

## 10. 迁移与兼容

1. **不做破坏式改名**：只加列 + 改类型，不改列名；`workflowService.ts` 契约不变（`engine_instance_id` 仍是字符串，前端无感）。
2. **可选影子列过渡**：若要求零停机，先加 `engine_instance_ref TEXT` 双写，回填完成后再切读路径，最后删除旧列。本方案默认直接 `UUID → TEXT`，理由是租户级单机数据量可控。
3. **旧数据回填**：`bpmn_xml IS NULL` 的记录由 `definitionToBpmn` 生成；该函数目前在前端（`apps/web/src/components/workflow/bpmn/mapping/definitionToBpmn.ts`），后端回填需镜像一份实现或提供一次性脚本，二选一在 Phase 2 决定。
4. **回滚策略**：`UUID → TEXT` 无法无损回退，上线前必须备份租户 schema；因 `engine_type` 有默认值 `bpmninja`，旧行语义不变，回滚只需恢复备份。

---

## 11. 风险与前置检查

| 风险 | 影响 | 处理 |
|---|---|---|
| `UUID → TEXT` 重建索引 | 大表迁移慢、锁表 | 租户级逐个迁移，数据量可控；必要时用影子列 |
| FEEL / Rhai 无法互译 | 导出的 Camunda 8 流程语义漂移 | UI 只允许结构化条件；自由表达式标「仅 bpmninja」 |
| Camunda 8 无 Rhai | `bpmn:ScriptTask` 无法部署 | 导出时硬校验失败，提示改为 job worker |
| 消息关联键缺失 | Zeebe 无法部署消息事件 | 新增结构化 `correlationKey` 字段 |
| 会签语义不同 | 两引擎票数口径不一致 | 统一走 `workflow_approval_group`，引擎只负责单人 UserTask |
| 变量作用域差异 | 变量互相覆盖 | 约定命名空间前缀；本期不做 FEEL ioMapping |
| 多租户映射 | Camunda `tenantId` ≠ schema | `engine_scope` 显式记录；camunda8 侧按租户建 `tenantId` |
| Camunda 8 授权 / 运维 | 自建需 license、ES、Keycloak | 仅作可选后端，默认不引入 |
| 桌面端离线 | 无法内置 Camunda 8 | 明确「Camunda 8 为服务端可选能力」 |
| 前端 mock 掩盖错误 | 双引擎 E2E 假成功 | 沿用改造方案 §2.5：mock 必须显式开关 |
| 本地无 PG 可验证迁移 | §5.2 DDL 的幂等性只能靠 review | `docker-compose.yml` 只有 otel / gateway / agent-runner，**没有 postgres 服务**；Phase 1 验收需自备 PG（或临时 `docker run postgres`）跑「连续迁移 3 次」，且执行前必须备份租户 schema（§10 第 4 条） |

**前置检查清单**

- [ ] 目标 Camunda 8 版本与形态已确定（自建 8.7 / 8.8 或 SaaS）→ 决定 REST v2 还是 Zeebe gRPC
- [ ] 目标版本的 `zeebe:*` 扩展字段名已核对（`formKey` vs `formId`、user task 支持度）
- [ ] 测试租户 schema 可执行迁移并已备份（可回滚）
- [ ] `cargo test -p workflow` 基线全绿
- [ ] `pnpm test -- bpmnMapping` 基线全绿
- [ ] 「Rhai 脚本仅 bpmninja」这一限制已被产品接受

---

## 12. 待确认决策

| 编号 | 决策 | 选项 |
|---|---|---|
| D1 | 范围 | **A 只做建模方言** / **A+B 数据也统一（推荐）** / 先只定稿文档（当前状态） |
| D2 | 真源 | **BPMN XML 为唯一真源，IR 降级（推荐）** / 保持 IR 为真源（则需两套并行维护） |
| D3 | Camunda 8 形态 | 自建集群（REST v2 + gRPC） / SaaS（REST v2） / 暂不接入 |
| D4 | 键类型 | **引擎键统一 `TEXT`（推荐）** / 影子列双写过渡（唯一索引形状与回滚方式见 §12.1） |
| D5 | 脚本任务 | 仅 bpmninja，导出时校验失败 / 转 job worker（成本高） |

### 12.1 决策记录

> 下表是**建议值**与依据。状态为 `待批准` 的条目在评审会上一次性批准后即可转入实施；
> 批准后请把状态改为 `已批准（日期 / 批准人）`，并把结论同步进 §9 对应阶段。

| 编号 | 建议决策 | 依据 | 状态 | 影响面 | 回滚方式 |
|---|---|---|---|---|---|
| D1 | **先 A 后 B**：先做建模方言（A），需要接 Camunda 8 执行时再做数据泛化 + 引擎端口（B）；**不做 C** | §8 路线对比；A 的产物「可在 Camunda Modeler 打开并部署的 `.bpmn`」本身就是「建模统一」的证据，且零风险 | 待批准 | 只做 A：不碰 DB、不碰执行链路；做 B：需要 PG 迁移窗口 | 只做 A 时无迁移，无回滚需求 |
| D2 | **BPMN XML 为唯一真源，IR 降级为派生视图** | §2.2 事实 1（`compile(xml, ir)` 用 IR 覆盖解析结果，说明真源在 IR，与「一次建模、多引擎部署」目标冲突） | 待批准 | `BpmnCompiler::compile` 签名变更；`definition_hash` 算法变更（§5.3 注：首次执行会全量重部署一次） | 旧签名 `compile(xml, ir)` 保留一个版本，用 feature 开关切换 |
| D3 | **本期不接入 Camunda 8 集群**，只交付「可被 Camunda 8 部署的 `.bpmn`」 | §1.3 非目标；桌面端离线要求；自建需 license / ES / Keycloak | 待批准 | 不引入 `tonic` / `prost`（§6.4），不新增运维面 | 不接入即无回滚 |
| D4 | **引擎键统一 `TEXT`；唯一索引保持单列 `(engine_task_id)`（方案 A）** | `ON CONFLICT (engine_task_id)`（`approval_group.rs:62`）与 5 处 `WHERE engine_task_id = $1` 无需改写；UUID 串与 int64 串不会相撞；复合索引对单列查询不可用（方案 B 需连锁改写） | 待批准 | 6 列：`workflow.engine_definition_key`、`workflow_execution.{engine_instance_id, engine_definition_key, waiting_task_id}`、`workflow_approval_group/vote/agent_run.engine_task_id` | `UUID → TEXT` **无法无损回退**，只能恢复备份（§10 第 4 条）；建议放在上线前的最后一个窗口一次性执行 |
| D5 | **脚本任务（Rhai）仅 bpmninja**；导出 Camunda 8 时**硬校验失败**并提示改 job worker | Camunda 8 无 Rhai，FEEL / Rhai 无法互译（§11） | 待批准（需产品确认） | 前端导出会「失败」而非「仅警告」，需配套 UI 文案 | 改为「警告 + 允许导出」只需下调校验等级，无数据影响 |

---

## 13. 变更记录

| 日期 | 内容 |
|---|---|
| 2026-12-08 | 初稿：三层统一判断、BPMN 方言映射表、统一数据模型 DDL、引擎端口 trait、三路线取舍与分阶段实施 |
| 2026-12-08 | 修订（代码核对后）：§2.2 增补事实 6/7（DTO 已是 `String`、迁移每次启动执行）；§5.2 DDL 重写（补 `workflow_approval_vote`、`DO` 块守护、索引策略取舍）；§5.3 增补指纹算法变更的运维影响；§6.2 新增平台层枚举、§6.3 重编号、§6.4 新增依赖变更；§9 Phase 1 验收与 §11 风险行更新；新增 §12.1 决策记录与 §14 与代码核对记录 |

> 说明：本文档是设计评审稿，**未包含任何代码改动**。实施前请先确认 §12.1 的决策项。

---

## 14. 与代码核对记录（2026-12-08）

> 逐条核对「本文档 vs 仓库实际代码」后发现的偏差，**均已回写进正文**，此处保留证据链与处理结论。

| # | 偏差 | 代码证据 | 处理 |
|---|---|---|---|
| 1 | §5.2 原稿漏了 `workflow_approval_vote.engine_task_id`（同样是 `UUID` + 唯一索引 `uq_approval_vote_task_user`） | `tenant_workflow_migration.sql:110-124`；`approval_group.rs:230-237` 用同一个 task id 同时写 group 与 vote | 已补进 §5.2.3：三张表（group / vote / agent_run）一起改成 `TEXT` |
| 2 | §9 Phase 1 写「`types.rs` 引擎键改 `String`」，该项**其实已完成** | `types.rs:156-168,318` 已是 `Option<String>`；查询已用 `::text`（`workflow_service.rs:311-313,373`）；`Uuid` 仅残留在 `approval_group.rs:21,44,84,150,174,354`、`projection.rs:124`、`workflow_service.rs:725-756,939,816,975,1160-1188` | 已改为如实清单（§2.2 事实 6、§5.2 注意 6、§9 Phase 1） |
| 3 | §5.2 原稿在**每次启动都执行**的脚本里裸写 `DROP INDEX / CREATE INDEX`，等于每次开机重建索引 | `postgres.rs:896`（建表后）、`postgres.rs:944-961`（启动时遍历全部启用租户） | 已改为 `DO $$` + `information_schema.columns.data_type` 守护，只在类型真正为 `uuid` 时执行一次；`split_sql_statements()` 支持 dollar-quoting（`postgres.rs:760-773`），且整文件单事务（`:808-843`）故不可用 `CONCURRENTLY` |
| 4 | §5.3 未说明 `definition_hash` 换算法会让**存量 hash 全部失配** | `bpmn.rs:186-208`；`workflow_service.rs:1161` 用 hash 判断是否复用部署 | 已加 `v2:` 前缀建议 + §5.3 运维影响说明（首次执行全量重部署一次属预期） |
| 5 | §6 未给出平台层实例状态类型，也未登记新增依赖 | `types.rs:363-415` 直接用 `engine_core::runtime::InstanceState`；工作区根 `Cargo.toml` 无直接 XML 库（`quick-xml` 仅在 `Cargo.lock` 作传递依赖）；`apps/web/package.json` 只有 `bpmn-js` / `bpmn-moddle`，无 `camunda-bpmn-moddle` | 已新增 §6.2 平台层枚举（`EngineType` / `EngineInstanceState` / `EngineIncident`）与 §6.4 依赖变更表 |
| 6 | 验收命令「`cargo test` / `pnpm test`」隐含本地有数据库 | `docker-compose.yml` 只有 otel-collector / gateway / agent-runner，无 postgres 服务 | 已补 §11 风险行：Phase 1 迁移验收需自备 PG（或临时 `docker run postgres`）并先备份租户 schema |
