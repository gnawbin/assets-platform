-- ==============================
-- public schema 公共表
-- ==============================

-- 1. 组织结构配置表（树状结构）
CREATE TABLE IF NOT EXISTS public.sys_tenant (
    id BIGINT PRIMARY KEY,
    tenant_name VARCHAR(100) NOT NULL,
    parent_id BIGINT REFERENCES public.sys_tenant (id),
    is_leaf BOOLEAN NOT NULL DEFAULT false,
    schema_name VARCHAR(50) UNIQUE,
    enable BOOLEAN DEFAULT true,
    create_at TIMESTAMP
    WITH
        TIME ZONE DEFAULT CURRENT_TIMESTAMP,
        updated_at TIMESTAMP
    WITH
        TIME ZONE
);

COMMENT ON TABLE public.sys_tenant IS '组织结构配置表（树状结构）';

COMMENT ON COLUMN public.sys_tenant.tenant_name IS '组织结构名称';

COMMENT ON COLUMN public.sys_tenant.parent_id IS '父组织ID';

COMMENT ON COLUMN public.sys_tenant.is_leaf IS '是否末级节点（末级才有 schema）';

COMMENT ON COLUMN public.sys_tenant.schema_name IS '对应 PostgreSQL schema 名，如 factory_a（仅末级节点需要）';

COMMENT ON COLUMN public.sys_tenant.enable IS '是否启用';

-- 2. 全局登录用户表
CREATE TABLE IF NOT EXISTS public.sys_user (
    id BIGINT PRIMARY KEY,
    username VARCHAR(100) NOT NULL UNIQUE,
    passwd VARCHAR(255) NOT NULL,
    domain VARCHAR(100),
    real_name VARCHAR(255) NOT NULL,
    email VARCHAR(255),
    phone VARCHAR(50),
    department_id BIGINT,
    is_super_admin BOOLEAN NOT NULL DEFAULT false,
    status SMALLINT NOT NULL DEFAULT 1,
    nickname VARCHAR(255),
    avatar VARCHAR(500),
    person_id VARCHAR(50),
    person_code VARCHAR(50),
    super_user_id BIGINT,
    tenant_id BIGINT REFERENCES public.sys_tenant (id),
    created_by BIGINT,
    created_at TIMESTAMP
    WITH
        TIME ZONE DEFAULT CURRENT_TIMESTAMP,
        updated_by BIGINT,
        updated_at TIMESTAMP
    WITH
        TIME ZONE,
        deleted SMALLINT DEFAULT 0
);

COMMENT ON TABLE public.sys_user IS '全局登录用户表';

COMMENT ON COLUMN public.sys_user.tenant_id IS '所属组织ID';

COMMENT ON COLUMN public.sys_user.email IS '邮箱';

COMMENT ON COLUMN public.sys_user.phone IS '电话';

COMMENT ON COLUMN public.sys_user.department_id IS '部门ID';

COMMENT ON COLUMN public.sys_user.is_super_admin IS '是否超级管理员';

COMMENT ON COLUMN public.sys_user.status IS '状态：1=正常，0=禁用';

COMMENT ON COLUMN public.sys_user.nickname IS '昵称';

COMMENT ON COLUMN public.sys_user.avatar IS '头像';

COMMENT ON COLUMN public.sys_user.person_id IS '身份证号';

COMMENT ON COLUMN public.sys_user.person_code IS '工号';

COMMENT ON COLUMN public.sys_user.super_user_id IS '上级用户ID';

COMMENT ON COLUMN public.sys_user.deleted IS '删除标志：0=未删除，1=已删除';

-- 3. 全局菜单表（结构不变，仅加 public. 前缀）
CREATE TABLE IF NOT EXISTS public.sys_menu (
    id BIGINT PRIMARY KEY,
    menu_name VARCHAR(255) NOT NULL,
    parent_id BIGINT,
    path VARCHAR(255),
    component VARCHAR(255),
    icon VARCHAR(255),
    order_num SMALLINT NOT NULL,
    visible BOOLEAN NOT NULL,
    perms VARCHAR(255),
    menu_type SMALLINT NOT NULL,
    hidden_button BOOLEAN NOT NULL,
    command_name VARCHAR(255),
    http_method VARCHAR(10),
    http_path VARCHAR(255),
    created_by BIGINT,
    created_at TIMESTAMP
    WITH
        TIME ZONE,
        updated_by BIGINT,
        updated_at TIMESTAMP
    WITH
        TIME ZONE,
        deleted SMALLINT NOT NULL
);

COMMENT ON
TABLE public.sys_menu IS '系统菜单&权限表（同时存储 Tauri 命令名 → HTTP 路由映射）';

-- 4. 全局角色表
CREATE TABLE IF NOT EXISTS public.sys_role (
    id BIGINT PRIMARY KEY,
    role_key VARCHAR(100) NOT NULL,
    role_name VARCHAR(100) NOT NULL,
    description TEXT,
    is_super_admin BOOLEAN NOT NULL DEFAULT false,
    tenant_id BIGINT REFERENCES public.sys_tenant (id),
    created_by BIGINT,
    created_at TIMESTAMP
    WITH
        TIME ZONE,
        updated_by BIGINT,
        updated_at TIMESTAMP
    WITH
        TIME ZONE,
        deleted SMALLINT DEFAULT 0
);

COMMENT ON TABLE public.sys_role IS '全局角色表';

COMMENT ON COLUMN public.sys_role.role_key IS '角色标识';

COMMENT ON COLUMN public.sys_role.role_name IS '角色名称';

COMMENT ON COLUMN public.sys_role.is_super_admin IS '是否超级管理员角色';

COMMENT ON COLUMN public.sys_role.tenant_id IS '所属组织ID（超级管理员角色为空）';

-- 5. 用户角色关联表
CREATE TABLE IF NOT EXISTS public.sys_user_role (
    id BIGINT PRIMARY KEY,
    user_id BIGINT NOT NULL,
    role_id BIGINT NOT NULL,
    created_by BIGINT,
    created_at TIMESTAMP
    WITH
        TIME ZONE,
        updated_by BIGINT,
        updated_at TIMESTAMP
    WITH
        TIME ZONE,
        deleted SMALLINT DEFAULT 0
);

COMMENT ON TABLE public.sys_user_role IS '用户角色关联表';

-- 6. 角色菜单关联表
CREATE TABLE IF NOT EXISTS public.sys_role_menu (
    id BIGINT PRIMARY KEY,
    role_id BIGINT NOT NULL,
    menu_id BIGINT NOT NULL,
    created_by BIGINT,
    created_at TIMESTAMP
    WITH
        TIME ZONE,
        updated_by BIGINT,
        updated_at TIMESTAMP
    WITH
        TIME ZONE,
        deleted SMALLINT DEFAULT 0
);

COMMENT ON TABLE public.sys_role_menu IS '角色菜单关联表';

-- 7. 全局部门表（多组织共享，通过 tenant_id 区分）
CREATE TABLE IF NOT EXISTS public.sys_department (
    id BIGINT PRIMARY KEY,
    tenant_id BIGINT NOT NULL REFERENCES public.sys_tenant (id),
    department_name VARCHAR(255) NOT NULL,
    parent_id BIGINT,
    leader_id BIGINT,
    description TEXT,
    created_by BIGINT,
    created_at TIMESTAMP
    WITH
        TIME ZONE,
        updated_by BIGINT,
        updated_at TIMESTAMP
    WITH
        TIME ZONE,
        deleted SMALLINT
);

COMMENT ON TABLE public.sys_department IS '全局部门表（多组织共享）';

COMMENT ON COLUMN public.sys_department.tenant_id IS '所属组织ID';

COMMENT ON COLUMN public.sys_department.department_name IS '部门名称';

COMMENT ON COLUMN public.sys_department.parent_id IS '父部门ID';

COMMENT ON COLUMN public.sys_department.leader_id IS '部门负责人用户ID';

COMMENT ON COLUMN public.sys_department.description IS '部门描述';

-- 5. 用户注册申请表
CREATE TABLE IF NOT EXISTS public.sys_user_register (
    id BIGINT PRIMARY KEY,
    username VARCHAR(100) NOT NULL UNIQUE,
    passwd VARCHAR(255) NOT NULL,
    real_name VARCHAR(255) NOT NULL,
    email VARCHAR(255),
    phone VARCHAR(50),
    department_name VARCHAR(255),
    company_name VARCHAR(255),
    reason TEXT,
    status SMALLINT NOT NULL DEFAULT 0,
    approve_by BIGINT,
    approve_time TIMESTAMP
    WITH
        TIME ZONE,
        approve_remark TEXT,
        created_at TIMESTAMP
    WITH
        TIME ZONE DEFAULT CURRENT_TIMESTAMP,
        updated_at TIMESTAMP
    WITH
        TIME ZONE
);

COMMENT ON TABLE public.sys_user_register IS '用户注册申请表';

COMMENT ON COLUMN public.sys_user_register.status IS '状态：0=待审核、1=已通过、2=已驳回';

COMMENT ON COLUMN public.sys_user_register.approve_by IS '审核人ID';

COMMENT ON COLUMN public.sys_user_register.approve_time IS '审核时间';

COMMENT ON COLUMN public.sys_user_register.approve_remark IS '审核备注';

-- 8. 用户-组织关联表（多对多）
CREATE TABLE IF NOT EXISTS public.sys_user_tenant (
    id BIGINT PRIMARY KEY,
    user_id BIGINT NOT NULL REFERENCES public.sys_user (id) ON DELETE CASCADE,
    tenant_id BIGINT NOT NULL REFERENCES public.sys_tenant (id) ON DELETE CASCADE,
    created_by BIGINT,
    created_at TIMESTAMP
    WITH
        TIME ZONE DEFAULT CURRENT_TIMESTAMP,
        UNIQUE (user_id, tenant_id)
);

COMMENT ON TABLE public.sys_user_tenant IS '用户-组织关联表（多对多）';

COMMENT ON COLUMN public.sys_user_tenant.user_id IS '用户ID';

COMMENT ON COLUMN public.sys_user_tenant.tenant_id IS '组织ID';

-- 索引
CREATE INDEX IF NOT EXISTS idx_public_sys_user_username ON public.sys_user (username);

CREATE INDEX IF NOT EXISTS idx_public_sys_user_tenant_id ON public.sys_user (tenant_id);

CREATE INDEX IF NOT EXISTS idx_public_sys_menu_parent_id ON public.sys_menu (parent_id);

CREATE INDEX IF NOT EXISTS idx_public_sys_user_register_status ON public.sys_user_register (status);

CREATE INDEX IF NOT EXISTS idx_public_sys_user_tenant_user_id ON public.sys_user_tenant (user_id);

CREATE INDEX IF NOT EXISTS idx_public_sys_user_tenant_tenant_id ON public.sys_user_tenant (tenant_id);

-- ==============================
-- 刷新令牌表（JWT refresh token 白名单 / 轮换链 / 重放检测）
-- ==============================
CREATE TABLE IF NOT EXISTS public.sys_user_refresh_token (
    jti BIGINT PRIMARY KEY,
    user_id BIGINT NOT NULL,
    family_id BIGINT NOT NULL,
    issued_at TIMESTAMP WITH TIME ZONE DEFAULT CURRENT_TIMESTAMP,
    expires_at TIMESTAMP WITH TIME ZONE NOT NULL,
    revoked_at TIMESTAMP WITH TIME ZONE,
    replaced_by BIGINT
);

COMMENT ON TABLE public.sys_user_refresh_token IS '刷新令牌白名单（每次刷新轮换，支持重放检测）';

COMMENT ON COLUMN public.sys_user_refresh_token.jti IS '令牌唯一ID（雪花ID，写入 JWT 的 jti）';

COMMENT ON COLUMN public.sys_user_refresh_token.user_id IS '所属用户ID';

COMMENT ON COLUMN public.sys_user_refresh_token.family_id IS '轮换族ID（同一次登录派生，检测到重放时整族撤销）';

COMMENT ON COLUMN public.sys_user_refresh_token.issued_at IS '签发时间';

COMMENT ON COLUMN public.sys_user_refresh_token.expires_at IS '过期时间';

COMMENT ON COLUMN public.sys_user_refresh_token.revoked_at IS '撤销时间（非空表示已失效）';

COMMENT ON COLUMN public.sys_user_refresh_token.replaced_by IS '轮换后的新 jti';

CREATE INDEX IF NOT EXISTS idx_public_sys_user_refresh_token_user ON public.sys_user_refresh_token (user_id);

CREATE INDEX IF NOT EXISTS idx_public_sys_user_refresh_token_family ON public.sys_user_refresh_token (family_id);

-- ==============================
-- 【全量基线补齐 · 2026-12-09】
-- 以下表/函数原先只存在于增量脚本（public_migration.sql / knowledge_module_migration.sql /
-- gateway_migration.sql），老库靠它们建；本基线文件补全后，**新建库只跑 public_tables.sql
-- 即可得到完整 public 结构**。存量库升级仍由对应 migration 脚本负责。
-- 全部 IF NOT EXISTS / CREATE OR REPLACE，重复执行安全。
-- ==============================

-- 9. 外部系统 API Key（原 public_migration.sql §9.1）
--    key_hash = SHA-256(完整 key) 的十六进制，单向哈希；key_prefix 为明文定位段。
--    主键由应用层 Snowflake 生成（utils::snowflake::next_id），不用 BIGSERIAL。
CREATE TABLE IF NOT EXISTS public.sys_api_key (
    id BIGINT PRIMARY KEY,
    tenant_id BIGINT,
    name VARCHAR(100) NOT NULL,
    description VARCHAR(500),
    key_prefix VARCHAR(32) NOT NULL,
    key_hash CHAR(64) NOT NULL,
    scopes TEXT[] NOT NULL DEFAULT '{}',
    rate_limit_per_min INT NOT NULL DEFAULT 600,
    expires_at TIMESTAMP WITH TIME ZONE,
    last_used_at TIMESTAMP WITH TIME ZONE,
    revoked_at TIMESTAMP WITH TIME ZONE,
    created_by BIGINT,
    created_at TIMESTAMP WITH TIME ZONE DEFAULT now(),
    updated_by BIGINT,
    updated_at TIMESTAMP WITH TIME ZONE DEFAULT now(),
    enable BOOLEAN NOT NULL DEFAULT TRUE,
    deleted SMALLINT NOT NULL DEFAULT 0
);

COMMENT ON TABLE public.sys_api_key IS '外部系统 API Key（只存哈希，明文仅创建/轮换响应出现一次）';

COMMENT ON COLUMN public.sys_api_key.tenant_id IS '所属租户（空表示 public 全局 key）';

COMMENT ON COLUMN public.sys_api_key.key_prefix IS '定位段（明文，用于展示与日志定位，不参与校验）';

COMMENT ON COLUMN public.sys_api_key.key_hash IS '完整 key 的 SHA-256 十六进制（等值查找，禁止可逆加密）';

COMMENT ON COLUMN public.sys_api_key.scopes IS '权限点集合（必须 ⊆ 创建者当前权限，禁止 system:* 与 upload:*）';

COMMENT ON COLUMN public.sys_api_key.rate_limit_per_min IS '每分钟请求数上限（默认 600）';

COMMENT ON COLUMN public.sys_api_key.revoked_at IS '吊销时间（非空即失效，行保留用于审计）';

CREATE UNIQUE INDEX IF NOT EXISTS uk_sys_api_key_hash ON public.sys_api_key (key_hash);

CREATE INDEX IF NOT EXISTS idx_sys_api_key_tenant ON public.sys_api_key (tenant_id, enable, deleted);

CREATE INDEX IF NOT EXISTS idx_sys_api_key_prefix ON public.sys_api_key (key_prefix);

-- 10. OAuth 2.1 授权服务器（原 public_migration.sql §9.2）
CREATE TABLE IF NOT EXISTS public.sys_oauth_client (
    id BIGINT PRIMARY KEY,
    client_id VARCHAR(64) NOT NULL,
    client_name VARCHAR(100) NOT NULL,
    client_secret_hash CHAR(64),
    client_type SMALLINT NOT NULL DEFAULT 1,
    redirect_uris TEXT[] NOT NULL DEFAULT '{}',
    allowed_scopes TEXT[] NOT NULL DEFAULT '{}',
    grant_types TEXT[] NOT NULL DEFAULT '{authorization_code,refresh_token}',
    access_token_ttl INT NOT NULL DEFAULT 900,
    refresh_token_ttl INT NOT NULL DEFAULT 2592000,
    tenant_id BIGINT,
    enable BOOLEAN NOT NULL DEFAULT TRUE,
    deleted SMALLINT NOT NULL DEFAULT 0,
    created_by BIGINT,
    created_at TIMESTAMPTZ DEFAULT now(),
    updated_by BIGINT,
    updated_at TIMESTAMPTZ DEFAULT now()
);

CREATE UNIQUE INDEX IF NOT EXISTS uk_sys_oauth_client_id ON public.sys_oauth_client (client_id);

CREATE INDEX IF NOT EXISTS idx_sys_oauth_client_tenant ON public.sys_oauth_client (tenant_id, enable, deleted);

CREATE TABLE IF NOT EXISTS public.sys_oauth_code (
    id BIGINT PRIMARY KEY,
    code_hash CHAR(64) NOT NULL,
    client_id VARCHAR(64) NOT NULL,
    user_id BIGINT NOT NULL,
    tenant_id BIGINT,
    redirect_uri TEXT NOT NULL,
    scopes TEXT[] NOT NULL DEFAULT '{}',
    code_challenge VARCHAR(128) NOT NULL,
    code_challenge_method VARCHAR(10) NOT NULL DEFAULT 'S256',
    expires_at TIMESTAMPTZ NOT NULL,
    used_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ DEFAULT now()
);

CREATE UNIQUE INDEX IF NOT EXISTS uk_sys_oauth_code_hash ON public.sys_oauth_code (code_hash);

CREATE INDEX IF NOT EXISTS idx_sys_oauth_code_expires ON public.sys_oauth_code (expires_at);

CREATE TABLE IF NOT EXISTS public.sys_oauth_token (
    id BIGINT PRIMARY KEY,
    token_hash CHAR(64) NOT NULL,
    token_type SMALLINT NOT NULL,
    client_id VARCHAR(64) NOT NULL,
    user_id BIGINT,
    tenant_id BIGINT,
    scopes TEXT[] NOT NULL DEFAULT '{}',
    family_id UUID NOT NULL,
    expires_at TIMESTAMPTZ NOT NULL,
    revoked_at TIMESTAMPTZ,
    replaced_by VARCHAR(64),
    created_at TIMESTAMPTZ DEFAULT now()
);

CREATE UNIQUE INDEX IF NOT EXISTS uk_sys_oauth_token_hash ON public.sys_oauth_token (token_hash);

CREATE INDEX IF NOT EXISTS idx_sys_oauth_token_family ON public.sys_oauth_token (family_id);

CREATE INDEX IF NOT EXISTS idx_sys_oauth_token_user ON public.sys_oauth_token (user_id, revoked_at);

-- 11. 浏览器会话（OAuth 方案 B：httpOnly Cookie 的 authorize 流程，只存哈希）
CREATE TABLE IF NOT EXISTS public.sys_user_session (
    id BIGINT PRIMARY KEY,
    session_hash CHAR(64) NOT NULL,
    user_id BIGINT NOT NULL,
    tenant_id BIGINT,
    csrf_hash CHAR(64) NOT NULL,
    ip INET,
    user_agent VARCHAR(512),
    expires_at TIMESTAMPTZ NOT NULL,
    revoked_at TIMESTAMPTZ,
    last_seen_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ DEFAULT now()
);

COMMENT ON TABLE public.sys_user_session IS '浏览器会话（OAuth 方案 B：httpOnly Cookie 的 authorize 流程，只存哈希）';

COMMENT ON COLUMN public.sys_user_session.session_hash IS '会话令牌的 SHA-256 十六进制（Cookie 里的明文不落库）';

COMMENT ON COLUMN public.sys_user_session.csrf_hash IS '同意页 CSRF 令牌的 SHA-256（双提交 Cookie 校验）';

COMMENT ON COLUMN public.sys_user_session.revoked_at IS '撤销时间（登出 / 改密 / 封禁，非空即失效）';

CREATE UNIQUE INDEX IF NOT EXISTS uk_sys_user_session_hash ON public.sys_user_session (session_hash);

CREATE INDEX IF NOT EXISTS idx_sys_user_session_user ON public.sys_user_session (user_id, revoked_at);

CREATE INDEX IF NOT EXISTS idx_sys_user_session_expires ON public.sys_user_session (expires_at);

-- 12. 知识库模块全局表（原 knowledge_module_migration.sql「一、public 全局表」）

-- 12.1 用户个性化配置
CREATE TABLE IF NOT EXISTS public.sys_user_profile (
    id BIGSERIAL PRIMARY KEY,
    user_id BIGINT NOT NULL UNIQUE,
    theme VARCHAR(20) DEFAULT 'light',
    language VARCHAR(20) DEFAULT 'zh-CN',
    upload_max_size BIGINT DEFAULT 104857600,
    editor_default_mode VARCHAR(20) DEFAULT 'wysiwyg',
    auto_summary BOOLEAN DEFAULT true,
    auto_vectorize BOOLEAN DEFAULT true,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

COMMENT ON TABLE public.sys_user_profile IS '用户个性化配置：界面、上传、编辑器偏好';

COMMENT ON COLUMN public.sys_user_profile.upload_max_size IS '上传文件大小上限（字节），默认100MB';

COMMENT ON COLUMN public.sys_user_profile.auto_summary IS '上传文件后是否自动生成摘要';

COMMENT ON COLUMN public.sys_user_profile.auto_vectorize IS '上传文件后是否自动向量化';

-- 12.2 平台全局参数
CREATE TABLE IF NOT EXISTS public.sys_system_config (
    id BIGSERIAL PRIMARY KEY,
    config_key VARCHAR(100) NOT NULL UNIQUE,
    config_value TEXT,
    config_desc VARCHAR(255),
    config_type VARCHAR(20) NOT NULL DEFAULT 'string',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    deleted SMALLINT NOT NULL DEFAULT 0
);

COMMENT ON
TABLE public.sys_system_config IS '平台全局参数：RustFS地址/向量维度/文件白名单等';

-- 12.3 文件解析规则
CREATE TABLE IF NOT EXISTS public.sys_file_type_parse (
    id BIGSERIAL PRIMARY KEY,
    suffix VARCHAR(20) NOT NULL UNIQUE,
    parse_type VARCHAR(30) NOT NULL,
    enable_ocr BOOLEAN DEFAULT false,
    enable_asr BOOLEAN DEFAULT false,
    parse_order INT DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- 12.4 定时任务配置
CREATE TABLE IF NOT EXISTS public.sys_scheduled_task (
    id BIGSERIAL PRIMARY KEY,
    task_key VARCHAR(50) NOT NULL UNIQUE,
    task_name VARCHAR(100),
    cron_expr VARCHAR(50),
    task_handler VARCHAR(100),
    task_params JSONB,
    task_status SMALLINT NOT NULL DEFAULT 1,
    last_exec_at TIMESTAMPTZ,
    next_exec_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- 12.5 分片上传任务
CREATE TABLE IF NOT EXISTS public.sys_upload_task (
    id BIGSERIAL PRIMARY KEY,
    user_id BIGINT NOT NULL,
    task_id VARCHAR(100) NOT NULL UNIQUE,
    file_name VARCHAR(512) NOT NULL,
    file_mime VARCHAR(100),
    total_size BIGINT,
    total_chunk INT,
    finished_chunk INT DEFAULT 0,
    file_md5 VARCHAR(64),
    status VARCHAR(20) NOT NULL,
    file_url VARCHAR(1024),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    deleted SMALLINT NOT NULL DEFAULT 0
);

COMMENT ON
TABLE public.sys_upload_task IS '分片上传任务记录（替代旧 file_uploads 表）';

CREATE INDEX IF NOT EXISTS idx_upload_task_uid ON public.sys_upload_task (user_id, deleted);

CREATE INDEX IF NOT EXISTS idx_upload_task_taskid ON public.sys_upload_task (task_id);

-- 12.6 用户操作日志
CREATE TABLE IF NOT EXISTS public.sys_oper_log (
    id BIGSERIAL PRIMARY KEY,
    user_id BIGINT,
    oper_module VARCHAR(50),
    oper_type VARCHAR(30),
    oper_content TEXT,
    target_id BIGINT,
    ip VARCHAR(100),
    client_info TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_oper_log_uid ON public.sys_oper_log (user_id);

CREATE INDEX IF NOT EXISTS idx_oper_log_time ON public.sys_oper_log (created_at);

-- 12.7 系统异常日志
CREATE TABLE IF NOT EXISTS public.sys_error_log (
    id BIGSERIAL PRIMARY KEY,
    error_type VARCHAR(50),
    error_msg TEXT,
    stack TEXT,
    related_id BIGINT,
    user_id BIGINT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- 12.8 全局公共标签
CREATE TABLE IF NOT EXISTS public.sys_tag (
    id BIGSERIAL PRIMARY KEY,
    tag_name VARCHAR(50) NOT NULL UNIQUE,
    tag_color VARCHAR(20),
    category VARCHAR(50),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    deleted SMALLINT NOT NULL DEFAULT 0
);

-- 13. 用户注册自动初始化函数（原 knowledge_module_migration.sql「三、触发器函数」）
--     注意：仓库内**没有** CREATE TRIGGER（见 docs 说明），这里只保证函数存在；
--     不要在此处补触发器，否则会与 Rust 侧 upsert_user_llm_setting 的行为叠加。

-- 13.1 按租户 schema 初始化 user_llm_setting（触发器函数不能声明参数，schema 由 NEW.tenant_id 查）
CREATE OR REPLACE FUNCTION public.init_user_llm_setting()
RETURNS TRIGGER AS $$
DECLARE
    v_provider_id BIGINT;
    v_chat_model_id BIGINT;
    v_embed_model_id BIGINT;
    v_schema TEXT;
BEGIN
    SELECT quote_ident(schema_name) INTO v_schema
    FROM public.sys_tenant
    WHERE id = NEW.tenant_id;

    IF v_schema IS NULL THEN
        RETURN NEW;
    END IF;

    EXECUTE format('SELECT id FROM %I.llm_provider WHERE enable = true AND deleted = 0 ORDER BY weight DESC LIMIT 1', v_schema)
        INTO v_provider_id;

    IF v_provider_id IS NOT NULL THEN
        EXECUTE format('SELECT id FROM %I.llm_model WHERE provider_id = $1 AND model_type = ''chat'' AND enable = true ORDER BY id LIMIT 1', v_schema)
            INTO v_chat_model_id
            USING v_provider_id;

        EXECUTE format('SELECT id FROM %I.llm_model WHERE model_type = ''embedding'' AND enable = true ORDER BY id LIMIT 1', v_schema)
            INTO v_embed_model_id;
    END IF;

    EXECUTE format('INSERT INTO %I.user_llm_setting (user_id, default_provider_id, default_chat_model_id, default_embed_model_id) VALUES ($1, $2, $3, $4) ON CONFLICT (user_id) DO NOTHING', v_schema)
        USING NEW.id, v_provider_id, v_chat_model_id, v_embed_model_id;

    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

-- 13.2 初始化 sys_user_profile
CREATE OR REPLACE FUNCTION public.init_user_profile()
RETURNS TRIGGER AS $$
BEGIN
    INSERT INTO public.sys_user_profile (user_id)
    VALUES (NEW.id)
    ON CONFLICT (user_id) DO NOTHING;

    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

-- 14. 网关多实例协调表（原 gateway_migration.sql，设计文档附录 D.2）
--     只用 PostgreSQL（LISTEN/NOTIFY + advisory lock），不引入 Redis。

-- 14.1 worker id 租约：保证同一时刻只有一个实例使用某个 SNOWFLAKE_WORKER_ID
CREATE TABLE IF NOT EXISTS public.sys_gateway_instance (
    worker_id   SMALLINT PRIMARY KEY CHECK (worker_id BETWEEN 0 AND 31),
    instance_id TEXT NOT NULL,
    expires_at  TIMESTAMPTZ NOT NULL,
    updated_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- 14.2 SSE 一次性票据：EventSource 不能带 Header，建流时用 query 传票
CREATE TABLE IF NOT EXISTS public.sys_gateway_sse_ticket (
    token      TEXT PRIMARY KEY,
    tenant_id  BIGINT,
    principal  JSONB NOT NULL,
    expires_at TIMESTAMPTZ NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_gw_sse_ticket_exp ON public.sys_gateway_sse_ticket (expires_at);

-- 14.3 SSE 事件日志：BIGSERIAL 全局单调，天然就是 Last-Event-ID 游标
CREATE TABLE IF NOT EXISTS public.sys_gateway_event (
    id         BIGSERIAL PRIMARY KEY,
    tenant_id  BIGINT NOT NULL,
    kind       VARCHAR(32) NOT NULL,
    payload    JSONB NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS idx_gw_event_tenant_id ON public.sys_gateway_event (tenant_id, id);

CREATE INDEX IF NOT EXISTS idx_gw_event_created  ON public.sys_gateway_event (created_at);

-- 14.4 共享限流计数：固定窗口，单语句 UPSERT 原子累加（跨实例总额准确）
CREATE TABLE IF NOT EXISTS public.sys_gateway_rate_limit (
    bucket_key   TEXT NOT NULL,
    window_start TIMESTAMPTZ NOT NULL,
    counter      INTEGER NOT NULL,
    PRIMARY KEY (bucket_key, window_start)
);

CREATE INDEX IF NOT EXISTS idx_gw_rate_limit_window ON public.sys_gateway_rate_limit (window_start);