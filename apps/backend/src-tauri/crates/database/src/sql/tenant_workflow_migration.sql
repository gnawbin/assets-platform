-- ==============================
-- 工作流引擎迁移（bpmninja + adk-graph）
-- 幂等脚本：新租户建表后执行，已有租户启动时重复执行。
-- ==============================

-- 1. workflow 表补充 BPMN 与引擎部署字段
ALTER TABLE {schema}.workflow ADD COLUMN IF NOT EXISTS bpmn_xml TEXT;

-- 引擎键直接建成最终类型 TEXT（P2）：新库一次到位；
-- 老库的列已存在（UUID）时本句跳过，由文件末尾第 6 节的 DO 块迁移类型。
ALTER TABLE {schema}.workflow ADD COLUMN IF NOT EXISTS engine_definition_key TEXT;

ALTER TABLE {schema}.workflow ADD COLUMN IF NOT EXISTS engine_version INT;

ALTER TABLE {schema}.workflow ADD COLUMN IF NOT EXISTS definition_hash TEXT;

COMMENT ON COLUMN {schema}.workflow.bpmn_xml IS '标准 BPMN 2.0 XML，编辑器与外部 BPMN 工具的无损交换格式';

COMMENT ON COLUMN {schema}.workflow.engine_definition_key IS '引擎内流程定义 key，与 definition_hash 一起用于复用部署版本';

COMMENT ON COLUMN {schema}.workflow.definition_hash IS 'BPMN + IR 的定义指纹，变化时才重新部署';

-- 2. workflow_execution 补充引擎实例与审批字段
-- 引擎键同样直接建成为 TEXT（见第 1 节注释）
ALTER TABLE {schema}.workflow_execution ADD COLUMN IF NOT EXISTS engine_instance_id TEXT;

ALTER TABLE {schema}.workflow_execution ADD COLUMN IF NOT EXISTS engine_definition_key TEXT;

ALTER TABLE {schema}.workflow_execution ADD COLUMN IF NOT EXISTS current_node_id VARCHAR(255);

ALTER TABLE {schema}.workflow_execution ADD COLUMN IF NOT EXISTS agent_thread_id TEXT;

ALTER TABLE {schema}.workflow_execution ADD COLUMN IF NOT EXISTS waiting_task_id TEXT;

ALTER TABLE {schema}.workflow_execution ADD COLUMN IF NOT EXISTS interrupt_payload JSONB;

ALTER TABLE {schema}.workflow_execution ADD COLUMN IF NOT EXISTS bpmn_status TEXT;

ALTER TABLE {schema}.workflow_execution ADD COLUMN IF NOT EXISTS updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW();

COMMENT ON COLUMN {schema}.workflow_execution.bpmn_status IS '引擎原始状态，保留 waiting_user_task 等细节';

COMMENT ON COLUMN {schema}.workflow_execution.interrupt_payload IS 'Agent 中断负载，审批弹窗展示待确认的工具与参数';

CREATE INDEX IF NOT EXISTS idx_wfe_instance ON {schema}.workflow_execution(engine_instance_id);

CREATE INDEX IF NOT EXISTS idx_wfe_waiting_task ON {schema}.workflow_execution(waiting_task_id);

-- 3. bpmninja 持久化表（引擎对象统一存 JSONB，按索引列过滤）
CREATE TABLE IF NOT EXISTS {schema}.bpmn_engine_object (
    kind TEXT NOT NULL,
    id UUID NOT NULL,
    instance_id UUID,
    definition_key UUID,
    business_key TEXT,
    topic TEXT,
    worker_id TEXT,
    lock_expiration TIMESTAMPTZ,
    data JSONB NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (kind, id)
);

CREATE INDEX IF NOT EXISTS idx_bpmn_obj_instance ON {schema}.bpmn_engine_object(instance_id);

CREATE INDEX IF NOT EXISTS idx_bpmn_obj_topic ON {schema}.bpmn_engine_object(kind, topic);

CREATE INDEX IF NOT EXISTS idx_bpmn_obj_lock ON {schema}.bpmn_engine_object(lock_expiration);

CREATE TABLE IF NOT EXISTS {schema}.bpmn_engine_history (
    id UUID PRIMARY KEY,
    instance_id UUID NOT NULL,
    event_type TEXT,
    node_id TEXT,
    timestamp TIMESTAMPTZ NOT NULL,
    data JSONB NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_bpmn_history_instance ON {schema}.bpmn_engine_history(instance_id, timestamp);

CREATE TABLE IF NOT EXISTS {schema}.bpmn_engine_file (
    object_key TEXT PRIMARY KEY,
    data BYTEA NOT NULL
);

CREATE TABLE IF NOT EXISTS {schema}.bpmn_engine_completed (
    instance_id UUID PRIMARY KEY,
    data JSONB NOT NULL
);

-- 4. 多用户审批组与投票
--    引擎键（instance_id / engine_task_id）直接建成 TEXT：新库一次到位，
--    老库由第 6 节的 DO 块把 UUID 迁成 TEXT。
CREATE TABLE IF NOT EXISTS {schema}.workflow_approval_group (
    id BIGINT PRIMARY KEY,
    execution_id BIGINT NOT NULL,
    instance_id TEXT NOT NULL,
    engine_task_id TEXT NOT NULL,
    node_id TEXT NOT NULL,
    approval_type TEXT NOT NULL,
    reject_action TEXT NOT NULL DEFAULT 'terminate',
    members JSONB NOT NULL,
    status TEXT NOT NULL DEFAULT 'open',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE UNIQUE INDEX IF NOT EXISTS uq_approval_group_task
ON {schema}.workflow_approval_group(engine_task_id);

CREATE INDEX IF NOT EXISTS idx_approval_group_execution
ON {schema}.workflow_approval_group(execution_id, node_id);

CREATE TABLE IF NOT EXISTS {schema}.workflow_approval_vote (
    id BIGINT PRIMARY KEY,
    group_id BIGINT NOT NULL,
    engine_task_id TEXT NOT NULL,
    user_id BIGINT NOT NULL,
    approved BOOLEAN NOT NULL,
    comment TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE UNIQUE INDEX IF NOT EXISTS uq_approval_vote_task_user
ON {schema}.workflow_approval_vote(engine_task_id, user_id);

CREATE INDEX IF NOT EXISTS idx_approval_vote_group
ON {schema}.workflow_approval_vote(group_id, created_at);

-- 5. Agent checkpoint（adk-graph Checkpointer）与运行记录
CREATE TABLE IF NOT EXISTS {schema}.workflow_agent_checkpoint (
    thread_id TEXT NOT NULL,
    checkpoint_id TEXT NOT NULL,
    data JSONB NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (thread_id, checkpoint_id)
);

COMMENT ON TABLE {schema}.workflow_agent_checkpoint IS 'adk-graph Agent 线程快照，支持进程重启后恢复中断';

CREATE INDEX IF NOT EXISTS idx_agent_checkpoint_thread ON {schema}.workflow_agent_checkpoint(thread_id, created_at DESC);

CREATE TABLE IF NOT EXISTS {schema}.workflow_agent_run (
    id BIGSERIAL PRIMARY KEY,
    execution_id BIGINT NOT NULL,
    node_id TEXT NOT NULL,
    engine_task_id TEXT,
    thread_id TEXT NOT NULL,
    checkpoint_id TEXT,
    status TEXT NOT NULL,
    config JSONB,
    state JSONB,
    interrupt JSONB,
    started_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    finished_at TIMESTAMPTZ
);

COMMENT ON TABLE {schema}.workflow_agent_run IS 'Agent 单次运行记录，engine_task_id 唯一用于 worker 幂等';

CREATE UNIQUE INDEX IF NOT EXISTS uq_agent_run_task ON {schema}.workflow_agent_run(engine_task_id);

CREATE INDEX IF NOT EXISTS idx_agent_run_execution ON {schema}.workflow_agent_run(execution_id, started_at DESC);

CREATE INDEX IF NOT EXISTS idx_agent_run_thread ON {schema}.workflow_agent_run(thread_id);

-- ==============================
-- 6. Camunda 8 互操作（P2，2026-12-09）
--    a) 引擎类型 / 方言 / 引擎作用域列；
--    b) 引擎键统一 TEXT（7 列）。
-- 幂等：新增列全部 IF NOT EXISTS；类型只在仍为 uuid 时改一次。
-- 注意：整个文件在**单个事务**中执行，故不能用 CREATE INDEX CONCURRENTLY；
--       ALTER COLUMN ... TYPE 会自动重建依赖索引，无需显式 DROP/CREATE INDEX。
-- ⚠️ UUID → TEXT 无法无损回退，执行前必须备份租户 schema（文档 §10 第 4 条）。
-- ==============================

-- 6.1 定义侧
ALTER TABLE {schema}.workflow
    ADD COLUMN IF NOT EXISTS engine_type   TEXT NOT NULL DEFAULT 'bpmninja',
    ADD COLUMN IF NOT EXISTS model_dialect TEXT NOT NULL DEFAULT 'assets';

COMMENT ON COLUMN {schema}.workflow.engine_type IS '声明的执行引擎：bpmninja / camunda8';
COMMENT ON COLUMN {schema}.workflow.model_dialect IS 'BPMN 扩展方言：assets（默认）/ zeebe';

-- 6.2 执行侧（engine_type 记录**实际**引擎，回退时为 bpmninja）
ALTER TABLE {schema}.workflow_execution
    ADD COLUMN IF NOT EXISTS engine_type  TEXT NOT NULL DEFAULT 'bpmninja',
    ADD COLUMN IF NOT EXISTS engine_scope TEXT;

COMMENT ON COLUMN {schema}.workflow_execution.engine_type IS '实际执行引擎：bpmninja / camunda8（回退场景写实际值）';
COMMENT ON COLUMN {schema}.workflow_execution.engine_scope IS 'bpmninja: 租户 schema；camunda8: tenantId';

-- 6.3 审批组 / 投票 / Agent 运行记录
ALTER TABLE {schema}.workflow_approval_group ADD COLUMN IF NOT EXISTS engine_type TEXT NOT NULL DEFAULT 'bpmninja';
ALTER TABLE {schema}.workflow_approval_vote  ADD COLUMN IF NOT EXISTS engine_type TEXT NOT NULL DEFAULT 'bpmninja';
ALTER TABLE {schema}.workflow_agent_run      ADD COLUMN IF NOT EXISTS engine_type TEXT NOT NULL DEFAULT 'bpmninja';

-- 6.4 引擎键统一 TEXT（7 列）；逐列判断，兼容「部分迁移过」的库
DO $mig$
BEGIN
    IF EXISTS (SELECT 1 FROM information_schema.columns
               WHERE table_schema = '{schema}' AND table_name = 'workflow'
                 AND column_name = 'engine_definition_key' AND data_type = 'uuid') THEN
        ALTER TABLE {schema}.workflow
            ALTER COLUMN engine_definition_key TYPE TEXT USING engine_definition_key::text;
    END IF;

    IF EXISTS (SELECT 1 FROM information_schema.columns
               WHERE table_schema = '{schema}' AND table_name = 'workflow_execution'
                 AND column_name = 'engine_instance_id' AND data_type = 'uuid') THEN
        ALTER TABLE {schema}.workflow_execution
            ALTER COLUMN engine_instance_id    TYPE TEXT USING engine_instance_id::text,
            ALTER COLUMN engine_definition_key TYPE TEXT USING engine_definition_key::text,
            ALTER COLUMN waiting_task_id       TYPE TEXT USING waiting_task_id::text;
    END IF;

    IF EXISTS (SELECT 1 FROM information_schema.columns
               WHERE table_schema = '{schema}' AND table_name = 'workflow_approval_group'
                 AND column_name = 'engine_task_id' AND data_type = 'uuid') THEN
        ALTER TABLE {schema}.workflow_approval_group
            -- instance_id 同样是引擎实例键（ensure_group 直接传引擎的 Uuid）
            ALTER COLUMN instance_id    TYPE TEXT USING instance_id::text,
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
END $mig$;

-- 唯一索引策略：保持单列形状（文档 §12.1 D4 方案 A），
-- ON CONFLICT (engine_task_id) 与单列查询都不需要改写。

