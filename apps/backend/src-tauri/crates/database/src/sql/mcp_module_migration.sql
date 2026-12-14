-- ==============================
-- MCP 资产治理模块（P0）
-- 幂等脚本：新租户建表后执行，存量租户启动时重复执行。
--
-- 设计要点（docs/MCP资产治理/MCP资产化治理平台设计方案.md §4）：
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
COMMENT ON COLUMN {schema}.mcp_service_var.value_enc IS '变量值密文（AES-GCM），接口只回掩码';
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
COMMENT ON COLUMN {schema}.mcp_version.source IS '来源：manual 手动注册 / generated 生成器 / edit 修改现有服务';
COMMENT ON COLUMN {schema}.mcp_version.oss_prefix IS 'OSS 目录前缀：{MCP_OSS_PREFIX}/{服务名}/{版本号}/';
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
COMMENT ON COLUMN {schema}.mcp_runtime_session.log_excerpt IS '启动日志摘要（脱敏、截断 64KB）';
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
COMMENT ON COLUMN {schema}.mcp_tool_call.args_redacted IS '入参（token/password 等已脱敏）';
COMMENT ON COLUMN {schema}.mcp_tool_call.result_excerpt IS '结果摘要（截断，避免大对象入库）';
CREATE INDEX IF NOT EXISTS idx_mcp_tool_call_service
    ON {schema}.mcp_tool_call(service_id, created_at DESC);

-- 生成队列复用任务票据：MCP 任务用 ref_id 指向 service_id，asset_id 仍归知识解析
ALTER TABLE IF EXISTS {schema}.task_ticket ADD COLUMN IF NOT EXISTS ref_id BIGINT;
COMMENT ON COLUMN {schema}.task_ticket.ref_id IS 'MCP 生成任务关联的 mcp_service.id（知识解析任务仍用 asset_id）';
-- 生成任务的原始请求（JSON）：失败重试时按原参数重新入队
ALTER TABLE IF EXISTS {schema}.task_ticket ADD COLUMN IF NOT EXISTS payload JSONB;
COMMENT ON COLUMN {schema}.task_ticket.payload IS '生成任务原始请求（重试用）；不含任何凭证';
CREATE INDEX IF NOT EXISTS idx_task_ticket_ref
    ON {schema}.task_ticket(task_type, ref_id);

