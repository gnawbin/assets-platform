-- ============================================================================
-- EdgeCtrl SQLite 对齐版表结构基线（V1.0）
-- 更新时间：2026-12-15
-- 关联文档：./数据库表结构对齐与同步契约.md
--
-- 说明：
--   1. 平台 PostgreSQL 是通道/设备/点位/编排定义的真源；EdgeCtrl 本库为投影 + 运行时态。
--   2. 仅 HTTP 对接（无 MQTT）；平台通过 config/apply 下发基础数据与编排定义（内嵌 config_snapshot），
--      EdgeCtrl 通过 /api/scada/edges/ingest/batch 推送心跳/点位/告警/编排任务事件。
--   3. OPC UA Server 在 EdgeCtrl；opcua_node / tag_mapping 为本地权威表，
--      由平台代理调用 EdgeCtrl HTTP 接口管理，不随 config/apply 同步。
--   4. 时间列：运行/历史用 INTEGER（epoch ms）；配置同步元数据可用 INTEGER（epoch s/ms，按实现统一）。
--   5. 软删：deleted INTEGER DEFAULT 0；external_id 关联平台 Snowflake ID 字符串（唯一）。
--   6. 旧 bus_channel/bus_device/bus_point 已 DEPRECATED，不再作为投影目标（仅旧数据迁移来源）。
-- ============================================================================

PRAGMA foreign_keys = ON;

-- ---------------------------------------------------------------------------
-- 迁移元数据
-- ---------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS schema_migrations (
    version INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    applied_at INTEGER NOT NULL
);

-- ---------------------------------------------------------------------------
-- 运行时配置投影（平台 config/apply 写入）
-- 逻辑 channel 合并进 device.type + device.config
-- ---------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS device (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    external_id TEXT,                              -- 平台 scada_device.id 字符串（UNIQUE）
    device_code TEXT,
    name TEXT NOT NULL,
    type TEXT NOT NULL,                            -- = 平台 scada_channel.bus_type
    config TEXT NOT NULL DEFAULT '{}',             -- JSON: 合并通道+设备参数与授权（auth 不写日志）
    enabled INTEGER NOT NULL DEFAULT 1,
    revision INTEGER NOT NULL DEFAULT 1,
    deleted INTEGER NOT NULL DEFAULT 0,
    deleted_at INTEGER,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE UNIQUE INDEX IF NOT EXISTS uk_device_external_id
    ON device(external_id) WHERE external_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS idx_device_enabled ON device(enabled, deleted);

CREATE TABLE IF NOT EXISTS device_tag (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    device_id INTEGER NOT NULL,
    external_id TEXT,                              -- 平台 scada_point.id 字符串（UNIQUE）
    tag_key TEXT,                                  -- 平台 point_key
    name TEXT NOT NULL,
    address TEXT NOT NULL,                         -- 平台投影前已完成规范地址转换
    address_meta TEXT,                             -- JSON 字符串（byteOrder/wordCount/bit/length）
    data_type TEXT NOT NULL,                       -- bool/int16/uint16/int32/uint32/int64/float32/float64/string
    quantity INTEGER NOT NULL DEFAULT 1,
    access TEXT NOT NULL DEFAULT 'r' CHECK (access IN ('r', 'rw', 'w')),
    scale REAL NOT NULL DEFAULT 1,
    offset REAL NOT NULL DEFAULT 0,
    min_value REAL,
    max_value REAL,
    deadband REAL NOT NULL DEFAULT 0,
    period_ms INTEGER NOT NULL DEFAULT 1000,
    enabled INTEGER NOT NULL DEFAULT 1,
    revision INTEGER NOT NULL DEFAULT 1,
    deleted INTEGER NOT NULL DEFAULT 0,
    deleted_at INTEGER,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE UNIQUE INDEX IF NOT EXISTS uk_device_tag_external_id
    ON device_tag(external_id) WHERE external_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS idx_device_tag_device ON device_tag(device_id, deleted);
-- ---------------------------------------------------------------------------
-- 配置同步元数据
-- ---------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS config_state (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    active_version INTEGER NOT NULL DEFAULT 0,
    active_checksum TEXT,
    section_checksums TEXT,                        -- JSON: {channels,devices,points,orchestrations}
    runtime_status TEXT NOT NULL DEFAULT 'unknown',-- pending/ok/reload_failed
    last_sync_at INTEGER,
    last_error TEXT
);

CREATE TABLE IF NOT EXISTS config_snapshot (
    version INTEGER PRIMARY KEY,
    checksum TEXT NOT NULL,
    section_checksums TEXT,
    config_json TEXT NOT NULL,                     -- { channels, devices, points, orchestrations }
    created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS config_apply_log (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    version INTEGER,
    request_id TEXT,
    base_version INTEGER,
    applied_version INTEGER,
    checksum TEXT,
    runtime_status TEXT,
    error TEXT,
    created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS idempotency_keys (
    request_id TEXT PRIMARY KEY,
    method TEXT NOT NULL,
    path TEXT NOT NULL,
    request_hash TEXT NOT NULL,
    response_status INTEGER,
    response_body TEXT,
    expires_at INTEGER NOT NULL,
    created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS external_id_map (
    entity_type TEXT NOT NULL,                     -- device/device_tag/...
    external_id TEXT NOT NULL,
    local_id INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (entity_type, external_id)
);

CREATE TABLE IF NOT EXISTS plugin_runtime_state (
    plugin_name TEXT PRIMARY KEY,
    loaded_version INTEGER NOT NULL DEFAULT 0,
    status TEXT NOT NULL DEFAULT 'unknown',        -- ok/reloading/reload_failed/disabled
    last_error TEXT,
    updated_at INTEGER NOT NULL
);

-- ---------------------------------------------------------------------------
-- OPC UA 地址空间（EdgeCtrl 本地权威；平台代理 HTTP CRUD；不随 config/apply 同步）
-- ---------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS opcua_node (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    parent_id INTEGER NOT NULL DEFAULT 0,
    browse_name TEXT NOT NULL,
    display_name TEXT NOT NULL,
    node_class TEXT NOT NULL DEFAULT 'Object',     -- Object/Variable/Method
    data_type TEXT,                                -- Boolean/Int16/Int32/Int64/UInt16/UInt32/Float/Double/String/DateTime
    description TEXT,
    sort_order INTEGER NOT NULL DEFAULT 0,
    enabled INTEGER NOT NULL DEFAULT 1,
    revision INTEGER NOT NULL DEFAULT 1,           -- 平台代理编辑乐观锁（expected_revision / If-Match）
    deleted INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE UNIQUE INDEX IF NOT EXISTS uk_opcua_node_browse
    ON opcua_node(parent_id, browse_name) WHERE deleted = 0;
CREATE INDEX IF NOT EXISTS idx_opcua_node_parent ON opcua_node(parent_id, deleted);

CREATE TABLE IF NOT EXISTS tag_mapping (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    point_external_id TEXT NOT NULL,               -- 平台 scada_point.id 字符串（内部解析为 device_tag.id）
    node_id INTEGER NOT NULL,
    direction TEXT NOT NULL DEFAULT 'to_ua' CHECK (direction IN ('to_ua', 'from_ua', 'both')),
    invalidated INTEGER NOT NULL DEFAULT 0,        -- 点位软删后标记失效（保留记录）
    invalid_reason TEXT,
    revision INTEGER NOT NULL DEFAULT 1,
    deleted INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_tag_mapping_node ON tag_mapping(node_id, deleted);
CREATE INDEX IF NOT EXISTS idx_tag_mapping_point ON tag_mapping(point_external_id, deleted);
-- ---------------------------------------------------------------------------
-- 历史 / 告警 / 断网补传（时间 epoch ms；保留 point_external_id 快照）
-- ---------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS bus_data_history (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    point_external_id TEXT,
    point_id INTEGER,
    real_value REAL,
    raw_value TEXT,
    quality TEXT NOT NULL DEFAULT 'unknown',
    collect_ts INTEGER NOT NULL,
    created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_bus_data_history_point ON bus_data_history(point_external_id, collect_ts DESC);

CREATE TABLE IF NOT EXISTS bus_alarm_log (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    edge_alarm_id TEXT,                            -- 推送幂等 event_id
    device_external_id TEXT,
    point_external_id TEXT,
    level TEXT NOT NULL,
    msg TEXT NOT NULL,
    state TEXT NOT NULL DEFAULT 'active',          -- active/recovered
    alarm_ts INTEGER NOT NULL,
    recover_ts INTEGER,
    created_at INTEGER NOT NULL
);
CREATE UNIQUE INDEX IF NOT EXISTS uk_bus_alarm_edge_id
    ON bus_alarm_log(edge_alarm_id) WHERE edge_alarm_id IS NOT NULL;

CREATE TABLE IF NOT EXISTS event_outbox (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    event_id TEXT UNIQUE NOT NULL,
    event_type TEXT NOT NULL,                      -- alarm/orchestration_task/command_result/...
    payload_json TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending',        -- pending/sent/failed
    retry_count INTEGER NOT NULL DEFAULT 0,
    next_try_at INTEGER,
    last_error TEXT,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_event_outbox_retry ON event_outbox(status, next_try_at);

-- ---------------------------------------------------------------------------
-- 编排执行态（与平台 scada_orchestration_run* 镜像对齐）
-- 编排定义内嵌 config_snapshot.config_json.orchestrations，不建 orch_definition
-- ---------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS orch_task (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    task_id TEXT UNIQUE NOT NULL,                  -- 手动: task-{snowflake}（平台生成）；自动触发: auto-{edge_code}-{seq}
    orchestration_code TEXT NOT NULL,
    definition_schema TEXT NOT NULL DEFAULT 'v1',  -- v1 线性+条件；v2 并行/DAG（Phase 4）
    max_parallel INTEGER NOT NULL DEFAULT 1,       -- v2 并行上限（v1 为 1）
    definition_version INTEGER,
    definition_hash TEXT,
    definition_json TEXT,                          -- 创建时冻结的 IR
    status TEXT NOT NULL,                          -- queued/running/success/failed/cancelled/timeout
    params_json TEXT,
    trigger_type TEXT NOT NULL DEFAULT 'manual',
    triggered_by TEXT,
    started_at INTEGER,
    finished_at INTEGER,
    error TEXT,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_orch_task_status ON orch_task(status, created_at DESC);

CREATE TABLE IF NOT EXISTS orch_task_step (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    task_id TEXT NOT NULL,
    step_id TEXT NOT NULL,
    step_index INTEGER NOT NULL DEFAULT 0,
    step_type TEXT NOT NULL,
    attempt INTEGER NOT NULL DEFAULT 1,            -- 重试次数（同一步骤行更新）
    status TEXT NOT NULL,
    input_json TEXT,
    output_json TEXT,
    started_at INTEGER,
    finished_at INTEGER,
    error TEXT,
    UNIQUE(task_id, step_id)
);

CREATE TABLE IF NOT EXISTS orch_task_event (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    task_id TEXT NOT NULL,
    event_id TEXT UNIQUE NOT NULL,
    seq INTEGER NOT NULL DEFAULT 0,
    event_type TEXT NOT NULL,
    payload_json TEXT,
    ts INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_orch_task_event_task ON orch_task_event(task_id, seq);

-- ---------------------------------------------------------------------------
-- 推送进度（EdgeCtrl → 平台 HTTP ingest；重启后 seq/batch_id 不重复）
-- ---------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS push_state (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    last_seq INTEGER NOT NULL DEFAULT 0,
    last_batch_id TEXT,
    last_ack_at INTEGER,
    last_push_error TEXT
);

-- 自动触发（interval/point_condition）调度状态（重启不重复触发/不重复 task_id）
CREATE TABLE IF NOT EXISTS orch_trigger_state (
    orchestration_code TEXT PRIMARY KEY,
    trigger_type TEXT NOT NULL DEFAULT 'manual',   -- manual/interval/point_condition
    last_fire_at INTEGER,
    last_task_id TEXT,
    last_condition_value TEXT,
    updated_at INTEGER NOT NULL
);

-- ---------------------------------------------------------------------------
-- 已废弃（DEPRECATED）：仅旧数据迁移来源，不再作为投影目标
--   bus_channel / bus_device / bus_point
-- 旧库升级通过版本化迁移：为 device / device_tag 补 external_id 等列，
-- 保留历史表；新库不创建旧 bus_* 表。
-- ---------------------------------------------------------------------------