-- ============================================================================
-- SCADA 组态模块迁移（PostgreSQL，租户 schema）
-- 幂等脚本：新租户随 init_tenant_tables 执行，存量租户启动时重复执行。
-- 关联文档：docs/SCADA组态模块/EdgeCtrl对接/数据库表结构对齐与同步契约.md
-- 约定：{schema} 占位；主键应用层 Snowflake BIGINT；时间 TIMESTAMPTZ；软删 deleted SMALLINT
-- ============================================================================

-- =====================
-- 1. scada_edge 边缘节点
-- =====================
CREATE TABLE IF NOT EXISTS {schema}.scada_edge (
    id BIGINT PRIMARY KEY,
    edge_code VARCHAR(100) NOT NULL,
    edge_name VARCHAR(200) NOT NULL,
    base_url VARCHAR(255) NOT NULL,
    edge_token_enc TEXT,
    tls_verify SMALLINT NOT NULL DEFAULT 1,
    api_key_id BIGINT,
    enabled SMALLINT NOT NULL DEFAULT 1,
    active_version BIGINT NOT NULL DEFAULT 0,
    checksum VARCHAR(100),
    runtime_status VARCHAR(32) NOT NULL DEFAULT 'unknown',
    last_heartbeat_at TIMESTAMPTZ,
    last_seq BIGINT NOT NULL DEFAULT 0,
    last_error TEXT,
    created_by BIGINT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_by BIGINT,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    deleted SMALLINT NOT NULL DEFAULT 0
);
COMMENT ON TABLE {schema}.scada_edge IS 'SCADA 边缘节点（EdgeCtrl）；token 为 AES-256-GCM 密文';
COMMENT ON COLUMN {schema}.scada_edge.edge_token_enc IS '平台→EdgeCtrl Bearer token 密文（utils::crypto）';
COMMENT ON COLUMN {schema}.scada_edge.api_key_id IS 'Edge→平台推送 API Key 绑定（sys_api_key.id）';
CREATE UNIQUE INDEX IF NOT EXISTS uk_scada_edge_code ON {schema}.scada_edge(edge_code) WHERE deleted = 0;
CREATE UNIQUE INDEX IF NOT EXISTS uk_scada_edge_apikey ON {schema}.scada_edge(api_key_id)
    WHERE api_key_id IS NOT NULL AND deleted = 0;

-- =====================
-- 2. scada_channel 逻辑通道（连接/认证字段上移自原设备模型）
-- =====================
CREATE TABLE IF NOT EXISTS {schema}.scada_channel (
    id BIGINT PRIMARY KEY,
    channel_code VARCHAR(100) NOT NULL,
    channel_name VARCHAR(200) NOT NULL,
    edge_id BIGINT NOT NULL,
    bus_type VARCHAR(32) NOT NULL,
    hardware_path VARCHAR(255) NOT NULL,
    baudrate INTEGER NOT NULL DEFAULT 0,
    data_bits SMALLINT,
    parity VARCHAR(8),
    stop_bits SMALLINT,
    cycle_us INTEGER NOT NULL DEFAULT 0,
    terminal_resistor SMALLINT NOT NULL DEFAULT 0,
    protocol_config JSONB,
    auth_type VARCHAR(32) NOT NULL DEFAULT 'none',
    auth_config_enc TEXT,
    credential_hint VARCHAR(255),
    enabled SMALLINT NOT NULL DEFAULT 1,
    revision BIGINT NOT NULL DEFAULT 1,
    deleted SMALLINT NOT NULL DEFAULT 0,
    deleted_at TIMESTAMPTZ,
    created_by BIGINT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_by BIGINT,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
COMMENT ON TABLE {schema}.scada_channel IS 'SCADA 逻辑通道（对应 EdgeCtrl config/apply channels）';
COMMENT ON COLUMN {schema}.scada_channel.edge_id IS '归属 Edge 节点（scada_edge.id）';
COMMENT ON COLUMN {schema}.scada_channel.auth_config_enc IS '通道认证凭据密文（AES-256-GCM）';
CREATE UNIQUE INDEX IF NOT EXISTS uk_scada_channel_code ON {schema}.scada_channel(channel_code) WHERE deleted = 0;
CREATE INDEX IF NOT EXISTS idx_scada_channel_edge ON {schema}.scada_channel(edge_id) WHERE deleted = 0;

-- =====================
-- 3. scada_device 设备
-- =====================
CREATE TABLE IF NOT EXISTS {schema}.scada_device (
    id BIGINT PRIMARY KEY,
    device_code VARCHAR(100) NOT NULL,
    device_name VARCHAR(200) NOT NULL,
    device_type VARCHAR(32) NOT NULL,
    edge_id BIGINT NOT NULL,
    channel_id BIGINT NOT NULL,
    protocol_config JSONB,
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
    revision BIGINT NOT NULL DEFAULT 1,
    deleted SMALLINT NOT NULL DEFAULT 0,
    deleted_at TIMESTAMPTZ,
    created_by BIGINT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_by BIGINT,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
COMMENT ON TABLE {schema}.scada_device IS 'SCADA 设备（对应 EdgeCtrl config/apply devices）';
COMMENT ON COLUMN {schema}.scada_device.edge_id IS '采集归属 Edge（0=本地开发/演示 simulator）';
COMMENT ON COLUMN {schema}.scada_device.protocol_config IS '非敏感协议参数 JSON（unit_id/timeout_ms/retry_count 等）';
CREATE UNIQUE INDEX IF NOT EXISTS uk_scada_device_code ON {schema}.scada_device(device_code) WHERE deleted = 0;
CREATE INDEX IF NOT EXISTS idx_scada_device_edge ON {schema}.scada_device(edge_id, status) WHERE deleted = 0;
CREATE INDEX IF NOT EXISTS idx_scada_device_channel ON {schema}.scada_device(channel_id) WHERE deleted = 0;

-- =====================
-- 4. scada_point 测点
-- =====================
CREATE TABLE IF NOT EXISTS {schema}.scada_point (
    id BIGINT PRIMARY KEY,
    device_id BIGINT NOT NULL,
    point_key VARCHAR(100) NOT NULL,
    point_name VARCHAR(200) NOT NULL,
    address VARCHAR(255) NOT NULL,
    address_meta JSONB,
    data_type VARCHAR(16) NOT NULL DEFAULT 'float64',
    quantity SMALLINT NOT NULL DEFAULT 1,
    access VARCHAR(8) NOT NULL DEFAULT 'r',
    scale NUMERIC(18,6) NOT NULL DEFAULT 1,
    -- OFFSET 是 PostgreSQL 保留字（pg_get_keywords().catcode = 'R'），列名必须加双引号；
    -- 加引号后列名仍是小写 offset，Rust 侧 FROM/INSERT/UPDATE 引用同样要写成 "offset"
    "offset" NUMERIC(18,6) NOT NULL DEFAULT 0,
    min_value NUMERIC(18,6),
    max_value NUMERIC(18,6),
    deadband NUMERIC(18,6) NOT NULL DEFAULT 0,
    unit VARCHAR(32),
    precision SMALLINT NOT NULL DEFAULT 2,
    poll_interval_ms INTEGER,
    enabled SMALLINT NOT NULL DEFAULT 1,
    description TEXT,
    revision BIGINT NOT NULL DEFAULT 1,
    deleted SMALLINT NOT NULL DEFAULT 0,
    deleted_at TIMESTAMPTZ,
    created_by BIGINT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_by BIGINT,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
COMMENT ON TABLE {schema}.scada_point IS 'SCADA 点位（对应 EdgeCtrl config/apply points / device_tag）';
COMMENT ON COLUMN {schema}.scada_point.data_type IS 'bool/int16/uint16/int32/uint32/int64/float32/float64/string';
COMMENT ON COLUMN {schema}.scada_point.access IS 'r/rw/w';
CREATE UNIQUE INDEX IF NOT EXISTS uk_scada_point_key ON {schema}.scada_point(device_id, point_key) WHERE deleted = 0;
CREATE INDEX IF NOT EXISTS idx_scada_point_device ON {schema}.scada_point(device_id) WHERE deleted = 0;
-- =====================
-- 5. 组态画面 / 版本
-- =====================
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
CREATE UNIQUE INDEX IF NOT EXISTS uk_scada_screen_code ON {schema}.scada_screen(screen_code) WHERE deleted = 0;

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
CREATE UNIQUE INDEX IF NOT EXISTS uk_scada_screen_version ON {schema}.scada_screen_version(screen_id, version_no);
CREATE INDEX IF NOT EXISTS idx_scada_screen_version_screen ON {schema}.scada_screen_version(screen_id, version_no DESC);

-- =====================
-- 6. 点位快照（首屏兜底）
-- =====================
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
CREATE INDEX IF NOT EXISTS idx_scada_point_snapshot_device ON {schema}.scada_point_snapshot(device_id);

-- =====================
-- 7. 控制审计
-- =====================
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
ALTER TABLE {schema}.scada_command_log ADD COLUMN IF NOT EXISTS edge_task_id VARCHAR(100);
ALTER TABLE {schema}.scada_command_log ADD COLUMN IF NOT EXISTS source VARCHAR(16) NOT NULL DEFAULT 'screen';
CREATE INDEX IF NOT EXISTS idx_scada_command_log_device ON {schema}.scada_command_log(device_id, requested_at DESC);
CREATE INDEX IF NOT EXISTS idx_scada_command_log_screen ON {schema}.scada_command_log(screen_id, requested_at DESC);
CREATE UNIQUE INDEX IF NOT EXISTS uk_scada_command_log_request ON {schema}.scada_command_log(client_request_id)
    WHERE client_request_id IS NOT NULL;

-- =====================
-- 8. 编排定义 / 版本 / 执行镜像
-- =====================
CREATE TABLE IF NOT EXISTS {schema}.scada_orchestration (
    id BIGINT PRIMARY KEY,
    orch_code VARCHAR(100) NOT NULL,
    orch_name VARCHAR(200) NOT NULL,
    edge_id BIGINT NOT NULL,
    description TEXT,
    graph_json JSONB,
    draft_definition_json JSONB,
    status VARCHAR(16) NOT NULL DEFAULT 'draft',
    current_version INTEGER NOT NULL DEFAULT 0,
    published_version INTEGER,
    published_at TIMESTAMPTZ,
    enabled SMALLINT NOT NULL DEFAULT 1,
    revision BIGINT NOT NULL DEFAULT 1,
    deleted SMALLINT NOT NULL DEFAULT 0,
    deleted_at TIMESTAMPTZ,
    created_by BIGINT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_by BIGINT,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE UNIQUE INDEX IF NOT EXISTS uk_scada_orch_code ON {schema}.scada_orchestration(orch_code) WHERE deleted = 0;
CREATE INDEX IF NOT EXISTS idx_scada_orch_edge ON {schema}.scada_orchestration(edge_id) WHERE deleted = 0;

CREATE TABLE IF NOT EXISTS {schema}.scada_orchestration_version (
    id BIGINT PRIMARY KEY,
    orchestration_id BIGINT NOT NULL,
    version_no INTEGER NOT NULL,
    ir_version VARCHAR(16) NOT NULL DEFAULT 'v1',
    graph_json JSONB NOT NULL DEFAULT '{}'::jsonb,
    definition_json JSONB NOT NULL,
    definition_hash VARCHAR(100) NOT NULL,
    change_note VARCHAR(500),
    published_by BIGINT,
    published_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE UNIQUE INDEX IF NOT EXISTS uk_scada_orch_ver ON {schema}.scada_orchestration_version(orchestration_id, version_no);

CREATE TABLE IF NOT EXISTS {schema}.scada_orchestration_run (
    id BIGINT PRIMARY KEY,
    edge_id BIGINT NOT NULL,
    task_id VARCHAR(100) NOT NULL,
    orchestration_id BIGINT,
    orchestration_code VARCHAR(100) NOT NULL,
    definition_version INTEGER,
    definition_hash VARCHAR(100),
    status VARCHAR(16) NOT NULL DEFAULT 'queued',
    params_json JSONB,
    trigger_type VARCHAR(16) NOT NULL DEFAULT 'manual',
    triggered_by BIGINT,
    started_at TIMESTAMPTZ,
    finished_at TIMESTAMPTZ,
    error TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE UNIQUE INDEX IF NOT EXISTS uk_scada_orch_run ON {schema}.scada_orchestration_run(edge_id, task_id);
CREATE INDEX IF NOT EXISTS idx_scada_orch_run_status ON {schema}.scada_orchestration_run(status, created_at DESC);

CREATE TABLE IF NOT EXISTS {schema}.scada_orchestration_run_step (
    id BIGINT PRIMARY KEY,
    run_id BIGINT NOT NULL,
    step_id VARCHAR(64) NOT NULL,
    step_index INTEGER NOT NULL DEFAULT 0,
    step_type VARCHAR(32) NOT NULL,
    status VARCHAR(16) NOT NULL,
    input_json JSONB,
    output_json JSONB,
    started_at TIMESTAMPTZ,
    finished_at TIMESTAMPTZ,
    error TEXT
);
CREATE UNIQUE INDEX IF NOT EXISTS uk_scada_orch_run_step ON {schema}.scada_orchestration_run_step(run_id, step_id);

CREATE TABLE IF NOT EXISTS {schema}.scada_orchestration_run_event (
    id BIGINT PRIMARY KEY,
    run_id BIGINT NOT NULL,
    event_id VARCHAR(100) NOT NULL,
    seq BIGINT NOT NULL DEFAULT 0,
    event_type VARCHAR(64) NOT NULL,
    payload JSONB,
    ts TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE UNIQUE INDEX IF NOT EXISTS uk_scada_orch_run_evt ON {schema}.scada_orchestration_run_event(run_id, event_id);

-- =====================
-- 9. EdgeCtrl 同步 / 推送 / 告警 / OPC UA 备份
-- =====================
CREATE TABLE IF NOT EXISTS {schema}.scada_edge_sync_log (
    id BIGINT PRIMARY KEY,
    edge_id BIGINT NOT NULL,
    request_id VARCHAR(120) NOT NULL,
    base_version BIGINT,
    applied_version BIGINT,
    checksum VARCHAR(100),
    section_checksums JSONB,
    runtime_status VARCHAR(32),
    snapshot_json JSONB,
    status VARCHAR(16) NOT NULL,
    error TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS idx_scada_edge_sync ON {schema}.scada_edge_sync_log(edge_id, created_at DESC);

CREATE TABLE IF NOT EXISTS {schema}.scada_edge_ingest_batch (
    id BIGINT PRIMARY KEY,
    edge_id BIGINT NOT NULL,
    batch_id VARCHAR(120) NOT NULL,
    seq BIGINT,
    item_count INTEGER NOT NULL DEFAULT 0,
    received_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE UNIQUE INDEX IF NOT EXISTS uk_scada_ingest_batch ON {schema}.scada_edge_ingest_batch(edge_id, batch_id);

CREATE TABLE IF NOT EXISTS {schema}.scada_edge_alarm (
    id BIGINT PRIMARY KEY,
    edge_id BIGINT NOT NULL,
    event_id VARCHAR(120) NOT NULL,
    device_id BIGINT,
    point_id BIGINT,
    level VARCHAR(16) NOT NULL,
    message TEXT,
    state VARCHAR(16) NOT NULL DEFAULT 'active',
    occurred_at TIMESTAMPTZ NOT NULL,
    recovered_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE UNIQUE INDEX IF NOT EXISTS uk_scada_edge_alarm ON {schema}.scada_edge_alarm(edge_id, event_id);

CREATE TABLE IF NOT EXISTS {schema}.scada_edge_opcua_backup (
    id BIGINT PRIMARY KEY,
    edge_id BIGINT NOT NULL,
    backup_checksum VARCHAR(100) NOT NULL,
    tree_json JSONB NOT NULL,
    exported_at TIMESTAMPTZ NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS idx_scada_edge_opcua_backup ON {schema}.scada_edge_opcua_backup(edge_id, exported_at DESC);

-- 编排草稿 IR（已有库补列）
ALTER TABLE {schema}.scada_orchestration ADD COLUMN IF NOT EXISTS draft_definition_json JSONB;
