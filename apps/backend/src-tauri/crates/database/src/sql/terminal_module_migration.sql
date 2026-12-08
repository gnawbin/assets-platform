-- ==============================
-- 运维终端（SSH）模块迁移
-- 幂等脚本：新租户建表后执行，存量租户启动时重复执行。
-- 注意：本模块**不修改** ops_connection / assets / asset_category 任何列，
--       SSH 主机与采集连接是两套生命周期（方案 D1）。
-- ==============================

-- =====================
-- 1. ops_ssh_target SSH 主机配置
-- =====================
CREATE TABLE IF NOT EXISTS {schema}.ops_ssh_target (
    id BIGINT PRIMARY KEY,
    target_name VARCHAR(100) NOT NULL,
    host VARCHAR(255) NOT NULL,
    port INTEGER NOT NULL DEFAULT 22,
    username VARCHAR(128) NOT NULL,
    auth_type VARCHAR(32) NOT NULL,
    auth_config_enc TEXT,
    credential_hint VARCHAR(128),
    host_key_fingerprint VARCHAR(128),
    strict_host_key_check SMALLINT NOT NULL DEFAULT 1,
    asset_id BIGINT,
    description TEXT,
    connect_timeout_secs INTEGER NOT NULL DEFAULT 10,
    enabled SMALLINT NOT NULL DEFAULT 1,
    last_connected_at TIMESTAMPTZ,
    last_error TEXT,
    created_by BIGINT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_by BIGINT,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    deleted SMALLINT NOT NULL DEFAULT 0
);

COMMENT ON TABLE {schema}.ops_ssh_target IS 'SSH 主机配置（凭证为 AES-256-GCM 密文，密钥来自 LLM_KEY_ENCRYPT_KEY）';
COMMENT ON COLUMN {schema}.ops_ssh_target.target_name IS '主机别名，同租户内唯一（deleted = 0）';
COMMENT ON COLUMN {schema}.ops_ssh_target.host IS '主机名或 IP，不含 scheme / 端口';
COMMENT ON COLUMN {schema}.ops_ssh_target.auth_type IS '认证方式稳定编码：password / private_key';
COMMENT ON COLUMN {schema}.ops_ssh_target.auth_config_enc IS '凭证密文（{"password"} 或 {"private_key_pem","passphrase"} 的 AES-GCM 密文），只进不出';
COMMENT ON COLUMN {schema}.ops_ssh_target.credential_hint IS '凭证提示（如「密码（已配置）」），绝不含明文';
COMMENT ON COLUMN {schema}.ops_ssh_target.host_key_fingerprint IS 'TOFU 固定的主机指纹，形如 SHA256:xxxx；为空表示只扫描不校验';
COMMENT ON COLUMN {schema}.ops_ssh_target.strict_host_key_check IS '1 = 必须与 host_key_fingerprint 逐字匹配；0 = 允许首连记录';
COMMENT ON COLUMN {schema}.ops_ssh_target.asset_id IS '软引用资产台账，未绑定为 NULL（不建外键）';
COMMENT ON COLUMN {schema}.ops_ssh_target.connect_timeout_secs IS '连接 / 握手超时（秒），服务层再夹到 3..=60';

CREATE UNIQUE INDEX IF NOT EXISTS uk_ops_ssh_target_name
    ON {schema}.ops_ssh_target(target_name) WHERE deleted = 0;

CREATE INDEX IF NOT EXISTS idx_ops_ssh_target_asset
    ON {schema}.ops_ssh_target(asset_id) WHERE deleted = 0;

-- =====================
-- 2. ops_ssh_session 会话审计
-- =====================
CREATE TABLE IF NOT EXISTS {schema}.ops_ssh_session (
    id BIGINT PRIMARY KEY,
    target_id BIGINT NOT NULL,
    user_id BIGINT NOT NULL,
    state VARCHAR(16) NOT NULL,
    client_ip VARCHAR(64),
    started_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    ended_at TIMESTAMPTZ,
    bytes_in BIGINT NOT NULL DEFAULT 0,
    bytes_out BIGINT NOT NULL DEFAULT 0,
    exit_code INTEGER,
    error TEXT
);

COMMENT ON TABLE {schema}.ops_ssh_session IS 'SSH 会话审计（谁 / 何时 / 哪台 / 字节数 / 退出码）；真正的连接只存在于持有它的进程内';
COMMENT ON COLUMN {schema}.ops_ssh_session.target_id IS '软引用 ops_ssh_target.id（不建外键，避免软删阻塞）';
COMMENT ON COLUMN {schema}.ops_ssh_session.state IS '会话状态：opening / active / closed / failed';
COMMENT ON COLUMN {schema}.ops_ssh_session.bytes_in IS '客户端 → 目标主机 的累计字节数';
COMMENT ON COLUMN {schema}.ops_ssh_session.bytes_out IS '目标主机 → 客户端 的累计字节数';
COMMENT ON COLUMN {schema}.ops_ssh_session.error IS '失败原因（主机不可达 / 认证失败 / 指纹不匹配等），不含凭证';

CREATE INDEX IF NOT EXISTS idx_ops_ssh_session_user
    ON {schema}.ops_ssh_session(user_id, started_at DESC);

CREATE INDEX IF NOT EXISTS idx_ops_ssh_session_target
    ON {schema}.ops_ssh_session(target_id, started_at DESC);

-- =====================
-- 3. ops_ssh_monitor_sample 主机监控历史采样（内存 / 磁盘 / 系统 / 进程趋势）
-- =====================
CREATE TABLE IF NOT EXISTS {schema}.ops_ssh_monitor_sample (
    id BIGINT PRIMARY KEY,
    target_id BIGINT NOT NULL,              -- 软引用 ops_ssh_target.id（不建外键）
    collected_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    ok SMALLINT NOT NULL DEFAULT 1,
    error TEXT,
    -- 系统
    hostname VARCHAR(255),
    os_name VARCHAR(128),
    os_version VARCHAR(128),
    kernel VARCHAR(128),
    arch VARCHAR(32),
    uptime_secs BIGINT,
    load1 REAL,
    load5 REAL,
    load15 REAL,
    -- 内存 / Swap（字节）
    mem_total_bytes BIGINT,
    mem_used_bytes BIGINT,
    mem_available_bytes BIGINT,
    mem_used_percent REAL,
    swap_total_bytes BIGINT,
    swap_used_bytes BIGINT,
    -- 磁盘聚合（明细存 TEXT，内容为 JSON 数组字符串）
    disk_total_bytes BIGINT,
    disk_used_bytes BIGINT,
    disk_used_percent REAL,
    disk_mounts TEXT,
    -- 进程（明细存 TEXT，内容为 JSON 数组字符串）
    process_count INTEGER,
    top_processes TEXT,
    latency_ms INTEGER
);

COMMENT ON TABLE {schema}.ops_ssh_monitor_sample IS 'SSH 主机监控历史采样：内存 / 磁盘 / 系统 / 进程，趋势只读标量列，明细以 JSON 文本存放';
COMMENT ON COLUMN {schema}.ops_ssh_monitor_sample.target_id IS '软引用 ops_ssh_target.id（不建外键，避免软删阻塞）';
COMMENT ON COLUMN {schema}.ops_ssh_monitor_sample.ok IS '1 = 采集成功；0 = 失败（error 记原因）';
COMMENT ON COLUMN {schema}.ops_ssh_monitor_sample.disk_mounts IS '各挂载点明细的 JSON 数组字符串（[{filesystem,mount,total_bytes,used_bytes,available_bytes,used_percent}]）';
COMMENT ON COLUMN {schema}.ops_ssh_monitor_sample.top_processes IS 'Top 进程明细的 JSON 数组字符串（[{pid,user,cpu_percent,mem_percent,rss_bytes,comm}]）';

CREATE INDEX IF NOT EXISTS idx_ops_ssh_monitor_sample_target
    ON {schema}.ops_ssh_monitor_sample(target_id, collected_at DESC);

-- =====================
-- 4. 网络监控列 + 主机 kill 放行开关（幂等 ALTER，存量库安全）
-- =====================
ALTER TABLE {schema}.ops_ssh_monitor_sample ADD COLUMN IF NOT EXISTS net_rx_bytes BIGINT;
ALTER TABLE {schema}.ops_ssh_monitor_sample ADD COLUMN IF NOT EXISTS net_tx_bytes BIGINT;
ALTER TABLE {schema}.ops_ssh_monitor_sample ADD COLUMN IF NOT EXISTS net_conn_count INTEGER;
ALTER TABLE {schema}.ops_ssh_monitor_sample ADD COLUMN IF NOT EXISTS net_listen_count INTEGER;
ALTER TABLE {schema}.ops_ssh_monitor_sample ADD COLUMN IF NOT EXISTS net_json TEXT;
-- 1 = 允许对该主机远程 kill 进程（默认 0，配合环境开关 SSH_PROCESS_KILL_ENABLED 与权限点 ssh:process:kill）
ALTER TABLE {schema}.ops_ssh_target ADD COLUMN IF NOT EXISTS allow_process_kill SMALLINT NOT NULL DEFAULT 0;

-- =====================
-- 5. ops_ssh_file_op SFTP 文件操作审计
--    与 ops_ssh_session 分开：会话是长连接，文件操作是一请求一连接（方案 §2 D1）
-- =====================
CREATE TABLE IF NOT EXISTS {schema}.ops_ssh_file_op (
    id          BIGINT PRIMARY KEY,
    target_id   BIGINT      NOT NULL,           -- 软引用 ops_ssh_target.id（不建外键）
    user_id     BIGINT      NOT NULL,
    op          VARCHAR(16) NOT NULL,           -- mkdir / rename / delete / upload / download
    path        TEXT        NOT NULL,
    new_path    TEXT,                           -- rename 的目标路径
    bytes       BIGINT      NOT NULL DEFAULT 0, -- 实际传输字节数
    state       VARCHAR(16) NOT NULL,           -- running / success / failed / aborted
    error       TEXT,
    client_ip   VARCHAR(64),
    started_at  TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    ended_at    TIMESTAMPTZ
);

COMMENT ON TABLE {schema}.ops_ssh_file_op IS 'SFTP 文件操作审计（谁 / 何时 / 哪台机 / 什么操作 / 哪个路径 / 字节数 / 结果）';
COMMENT ON COLUMN {schema}.ops_ssh_file_op.target_id IS '软引用 ops_ssh_target.id（不建外键，避免软删阻塞）';
COMMENT ON COLUMN {schema}.ops_ssh_file_op.op IS '操作类型：mkdir / rename / delete / upload / download';
COMMENT ON COLUMN {schema}.ops_ssh_file_op.state IS '操作状态：running / success / failed / aborted（客户端中途断开）';
COMMENT ON COLUMN {schema}.ops_ssh_file_op.error IS '失败原因（不含凭证 / 不含文件内容）';

CREATE INDEX IF NOT EXISTS idx_ops_ssh_file_op_target
    ON {schema}.ops_ssh_file_op(target_id, started_at DESC);

CREATE INDEX IF NOT EXISTS idx_ops_ssh_file_op_user
    ON {schema}.ops_ssh_file_op(user_id, started_at DESC);

-- =====================
-- 6. 图形远程桌面（VNC / RDP）：目标配置 + 会话审计
--    归属：docs/运维终端/远程桌面（RDP+VNC）实施方案.md
--    形态：平台只做「WebSocket 与 TCP 字节中继」，协议服务端由目标机自带
--          （xrdp / tigervnc-server / Windows RDP），因此这里没有任何协议字段。
-- =====================
CREATE TABLE IF NOT EXISTS {schema}.ops_desktop_target (
    id                   BIGINT PRIMARY KEY,
    target_name          VARCHAR(100) NOT NULL,
    protocol             VARCHAR(16)  NOT NULL,            -- vnc / rdp
    host                 VARCHAR(255) NOT NULL,            -- 目标 IP 或主机名（不含 scheme）
    port                 INTEGER      NOT NULL,            -- vnc 默认 5900 / rdp 默认 3389
    asset_id             BIGINT,                           -- 软引用 assets.id（不建外键）
    credential_hint      VARCHAR(128),                     -- 只放「VNC 密码（已配置）」这类提示
    auth_config_enc      TEXT,                             -- base64(nonce + ciphertext)，只进不出
    view_only            SMALLINT     NOT NULL DEFAULT 0,  -- 1=前端强制只读（服务端字节透明，不强制）
    max_sessions         INTEGER      NOT NULL DEFAULT 3,  -- 单目标并发上限
    connect_timeout_secs INTEGER      NOT NULL DEFAULT 10,
    description          TEXT,
    enabled              SMALLINT     NOT NULL DEFAULT 1,
    last_connected_at    TIMESTAMPTZ,
    last_error           TEXT,
    created_by           BIGINT,
    created_at           TIMESTAMPTZ,
    updated_by           BIGINT,
    updated_at           TIMESTAMPTZ,
    deleted              SMALLINT     NOT NULL DEFAULT 0
);

COMMENT ON TABLE {schema}.ops_desktop_target IS '图形远程桌面目标（VNC / RDP）；凭证为 AES-256-GCM 密文，密钥来自 LLM_KEY_ENCRYPT_KEY';
COMMENT ON COLUMN {schema}.ops_desktop_target.protocol IS '协议：vnc / rdp（决定默认端口与前端渲染组件）';
COMMENT ON COLUMN {schema}.ops_desktop_target.asset_id IS '软引用 assets.id（不建外键，避免软删阻塞）';
COMMENT ON COLUMN {schema}.ops_desktop_target.auth_config_enc IS '凭证密文（base64(nonce + ciphertext)），只进不出';
COMMENT ON COLUMN {schema}.ops_desktop_target.view_only IS '1=前端强制只读；服务端只做字节中继，无法强制（方案 §10.3）';
COMMENT ON COLUMN {schema}.ops_desktop_target.deleted IS '软删除标记：0=未删除 1=已删除';

CREATE UNIQUE INDEX IF NOT EXISTS uk_ops_desktop_target_name
    ON {schema}.ops_desktop_target(target_name) WHERE deleted = 0;

CREATE INDEX IF NOT EXISTS idx_ops_desktop_target_asset
    ON {schema}.ops_desktop_target(asset_id) WHERE deleted = 0;

CREATE TABLE IF NOT EXISTS {schema}.ops_desktop_session (
    id           BIGINT PRIMARY KEY,
    target_id    BIGINT      NOT NULL,           -- 软引用 ops_desktop_target.id（不建外键）
    user_id      BIGINT      NOT NULL,
    protocol     VARCHAR(16) NOT NULL,           -- vnc / rdp
    state        VARCHAR(16) NOT NULL,           -- opening / active / closed / failed
    client_ip    VARCHAR(64),
    started_at   TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    ended_at     TIMESTAMPTZ,
    bytes_in     BIGINT      NOT NULL DEFAULT 0, -- 客户端 → 目标机
    bytes_out    BIGINT      NOT NULL DEFAULT 0, -- 目标机 → 客户端
    close_reason VARCHAR(64),                    -- client_closed / target_closed / idle_timeout / forced / error
    error        TEXT
);

COMMENT ON TABLE {schema}.ops_desktop_session IS '图形远程桌面会话审计（谁 / 何时 / 哪台 / 协议 / 字节数 / 关闭原因）；字节泵只存在于持有它的进程内';
COMMENT ON COLUMN {schema}.ops_desktop_session.target_id IS '软引用 ops_desktop_target.id（不建外键，避免软删阻塞）';
COMMENT ON COLUMN {schema}.ops_desktop_session.state IS '会话状态：opening / active / closed / failed';
COMMENT ON COLUMN {schema}.ops_desktop_session.close_reason IS '关闭原因：client_closed / target_closed / idle_timeout / forced / error';

CREATE INDEX IF NOT EXISTS idx_ops_desktop_session_user
    ON {schema}.ops_desktop_session(user_id, started_at DESC);

CREATE INDEX IF NOT EXISTS idx_ops_desktop_session_target
    ON {schema}.ops_desktop_session(target_id, started_at DESC);

