-- ==============================
-- 组织结构业务表（执行前替换 {schema} 为实际 schema 名）
-- ==============================

-- 1. 资产分类表
CREATE TABLE IF NOT EXISTS {schema}.asset_category (
    id BIGINT PRIMARY KEY,
    category_name VARCHAR(255) NOT NULL,
    asset_type VARCHAR(100) NOT NULL,
    parent_id BIGINT NOT NULL,
    sort SMALLINT NOT NULL,
    description TEXT,
    created_by BIGINT,
    created_at TIMESTAMP WITH TIME ZONE,
    updated_by BIGINT,
    updated_at TIMESTAMP WITH TIME ZONE,
    deleted SMALLINT
);

COMMENT ON TABLE {schema}.asset_category IS '资产分类表';

COMMENT ON COLUMN {schema}.asset_category.category_name IS '分类名称';

COMMENT ON COLUMN {schema}.asset_category.asset_type IS '资产类型';

COMMENT ON COLUMN {schema}.asset_category.parent_id IS '父分类ID';

COMMENT ON COLUMN {schema}.asset_category.sort IS '排序号';

-- 2. 资产主表
CREATE TABLE IF NOT EXISTS {schema}.assets (
    id BIGINT PRIMARY KEY,
    asset_no VARCHAR(100) NOT NULL,
    asset_type VARCHAR(50) NOT NULL,
    category_id BIGINT NOT NULL,
    asset_name VARCHAR(255) NOT NULL,
    manufacturer VARCHAR(255),
    model VARCHAR(255),
    department_ids BIGINT[],
    user_ids BIGINT[],
    status SMALLINT NOT NULL DEFAULT 0,
    purchase_date TIMESTAMP WITH TIME ZONE,
    purchase_price NUMERIC(12, 2) DEFAULT 0.00,
    quantity INTEGER NOT NULL DEFAULT 1,
    used_quantity INTEGER NOT NULL DEFAULT 0,
    expire_date TIMESTAMP WITH TIME ZONE,
    description TEXT,
    created_by BIGINT,
    created_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT NOW(),
    updated_by BIGINT,
    updated_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT NOW(),
    deleted SMALLINT NOT NULL DEFAULT 0,
    CONSTRAINT uk_asset_no UNIQUE (asset_no)
);

COMMENT ON TABLE {schema}.assets IS '资产主表';

COMMENT ON COLUMN {schema}.assets.id IS '主键ID';

COMMENT ON COLUMN {schema}.assets.asset_no IS '资产编号';

COMMENT ON COLUMN {schema}.assets.asset_type IS '资产类型：fixed=有形硬件 / intangible=无形资产';

COMMENT ON COLUMN {schema}.assets.category_id IS '资产分类ID';

COMMENT ON COLUMN {schema}.assets.asset_name IS '资产名称';

COMMENT ON COLUMN {schema}.assets.manufacturer IS '制造商/厂商';

COMMENT ON COLUMN {schema}.assets.model IS '型号';

COMMENT ON COLUMN {schema}.assets.department_ids IS '使用部门ID集合';

COMMENT ON COLUMN {schema}.assets.user_ids IS '使用人ID集合';

COMMENT ON COLUMN {schema}.assets.status IS '状态：0=正常 1=借用 2=维修 3=报废 4=过期';

COMMENT ON COLUMN {schema}.assets.purchase_date IS '购买日期';

COMMENT ON COLUMN {schema}.assets.purchase_price IS '购买金额';

COMMENT ON COLUMN {schema}.assets.quantity IS '总数量';

COMMENT ON COLUMN {schema}.assets.used_quantity IS '已使用数量';

COMMENT ON COLUMN {schema}.assets.expire_date IS '到期日';

COMMENT ON COLUMN {schema}.assets.description IS '备注说明';

COMMENT ON COLUMN {schema}.assets.created_by IS '创建人ID';

COMMENT ON COLUMN {schema}.assets.created_at IS '创建时间';

COMMENT ON COLUMN {schema}.assets.updated_by IS '更新人ID';

COMMENT ON COLUMN {schema}.assets.updated_at IS '更新时间';

COMMENT ON COLUMN {schema}.assets.deleted IS '删除标记：0=未删除 1=已删除';

-- 3. 硬件资产扩展表
CREATE TABLE IF NOT EXISTS {schema}.hard_assets (
    id BIGINT PRIMARY KEY,
    asset_id BIGINT NOT NULL REFERENCES {schema}.assets(id) ON DELETE CASCADE,
    sn VARCHAR(100),
    mac_address VARCHAR(100),
    location VARCHAR(255),
    hardware_config TEXT,
    use_start_date TIMESTAMP WITH TIME ZONE,
    maintenance_vendor VARCHAR(255),
    maintenance_type VARCHAR(100),
    maintenance_expire_date TIMESTAMP WITH TIME ZONE,
    fault_desc TEXT,
    created_by BIGINT,
    created_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT NOW(),
    updated_by BIGINT,
    updated_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT NOW(),
    deleted SMALLINT NOT NULL DEFAULT 0
);

COMMENT ON TABLE {schema}.hard_assets IS '硬件资产表';

COMMENT ON COLUMN {schema}.hard_assets.id IS '主键ID';

COMMENT ON COLUMN {schema}.hard_assets.asset_id IS '关联资产主表ID';

COMMENT ON COLUMN {schema}.hard_assets.sn IS '序列号SN';

COMMENT ON COLUMN {schema}.hard_assets.mac_address IS 'MAC地址';

COMMENT ON COLUMN {schema}.hard_assets.location IS '存放位置';

COMMENT ON COLUMN {schema}.hard_assets.hardware_config IS '硬件配置';

COMMENT ON COLUMN {schema}.hard_assets.use_start_date IS '使用开始日期';

COMMENT ON COLUMN {schema}.hard_assets.maintenance_vendor IS '维保厂商';

COMMENT ON COLUMN {schema}.hard_assets.maintenance_type IS '维保类型';

COMMENT ON COLUMN {schema}.hard_assets.maintenance_expire_date IS '维保到期日';

COMMENT ON COLUMN {schema}.hard_assets.fault_desc IS '故障描述';

COMMENT ON COLUMN {schema}.hard_assets.created_by IS '创建人ID';

COMMENT ON COLUMN {schema}.hard_assets.created_at IS '创建时间';

COMMENT ON COLUMN {schema}.hard_assets.updated_by IS '更新人ID';

COMMENT ON COLUMN {schema}.hard_assets.updated_at IS '更新时间';

COMMENT ON COLUMN {schema}.hard_assets.deleted IS '删除标记：0=未删除 1=已删除';

CREATE INDEX IF NOT EXISTS idx_hard_asset ON {schema}.hard_assets (asset_id);

-- 4. 无形资产扩展表
CREATE TABLE IF NOT EXISTS {schema}.intangible_assets (
    id BIGINT PRIMARY KEY,
    asset_id BIGINT NOT NULL REFERENCES {schema}.assets(id) ON DELETE CASCADE,
    register_no VARCHAR(100),
    register_owner VARCHAR(255),
    register_date TIMESTAMP WITH TIME ZONE,
    valid_start_date TIMESTAMP WITH TIME ZONE,
    valid_end_date TIMESTAMP WITH TIME ZONE,
    right_status VARCHAR(100),
    license_key VARCHAR(255),
    license_type VARCHAR(100),
    authorized_scope VARCHAR(255),
    bind_type VARCHAR(100),
    bind_info TEXT,
    version VARCHAR(100),
    download_link VARCHAR(255),
    amortization_method VARCHAR(50) DEFAULT 'straight_line',
    useful_life INTEGER,
    amortization_amount NUMERIC(12, 2) DEFAULT 0.00,
    residual_rate NUMERIC(5, 2) DEFAULT 0.05,
    created_by BIGINT,
    created_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT NOW(),
    updated_by BIGINT,
    updated_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT NOW(),
    deleted SMALLINT NOT NULL DEFAULT 0
);

COMMENT ON TABLE {schema}.intangible_assets IS '无形资产表';

COMMENT ON COLUMN {schema}.intangible_assets.id IS '主键ID';

COMMENT ON COLUMN {schema}.intangible_assets.asset_id IS '关联资产主表ID';

COMMENT ON COLUMN {schema}.intangible_assets.register_no IS '注册号/专利号/商标号';

COMMENT ON COLUMN {schema}.intangible_assets.register_owner IS '权利人';

COMMENT ON COLUMN {schema}.intangible_assets.register_date IS '申请/注册日期';

COMMENT ON COLUMN {schema}.intangible_assets.valid_start_date IS '生效开始日期';

COMMENT ON COLUMN {schema}.intangible_assets.valid_end_date IS '有效截止日期';

COMMENT ON COLUMN {schema}.intangible_assets.right_status IS '权利状态';

COMMENT ON COLUMN {schema}.intangible_assets.license_key IS '许可证密钥';

COMMENT ON COLUMN {schema}.intangible_assets.license_type IS '许可证类型：permanent/subscription/device/user';

COMMENT ON COLUMN {schema}.intangible_assets.authorized_scope IS '授权范围';

COMMENT ON COLUMN {schema}.intangible_assets.bind_type IS '绑定类型：设备/用户/IP';

COMMENT ON COLUMN {schema}.intangible_assets.bind_info IS '绑定信息';

COMMENT ON COLUMN {schema}.intangible_assets.version IS '版本号';

COMMENT ON COLUMN {schema}.intangible_assets.download_link IS '下载地址';

COMMENT ON COLUMN {schema}.intangible_assets.amortization_method IS '摊销方法：straight_line=直线摊销法';

COMMENT ON COLUMN {schema}.intangible_assets.useful_life IS '使用寿命（年）';

COMMENT ON COLUMN {schema}.intangible_assets.amortization_amount IS '月摊销额';

COMMENT ON COLUMN {schema}.intangible_assets.residual_rate IS '残值率';

COMMENT ON COLUMN {schema}.intangible_assets.created_by IS '创建人ID';

COMMENT ON COLUMN {schema}.intangible_assets.created_at IS '创建时间';

COMMENT ON COLUMN {schema}.intangible_assets.updated_by IS '更新人ID';

COMMENT ON COLUMN {schema}.intangible_assets.updated_at IS '更新时间';

COMMENT ON COLUMN {schema}.intangible_assets.deleted IS '删除标记：0=未删除 1=已删除';

CREATE INDEX IF NOT EXISTS idx_intangible_asset ON {schema}.intangible_assets (asset_id);

-- 5. 资产合同/文书/附件表
CREATE TABLE IF NOT EXISTS {schema}.asset_documents (
    id BIGINT PRIMARY KEY,
    asset_id BIGINT NOT NULL REFERENCES {schema}.assets(id) ON DELETE CASCADE,
    doc_type VARCHAR(50) NOT NULL,
    doc_name VARCHAR(255) NOT NULL,
    doc_no VARCHAR(100),
    party_a VARCHAR(255),
    party_b VARCHAR(255),
    sign_date TIMESTAMP WITH TIME ZONE,
    effective_date TIMESTAMP WITH TIME ZONE,
    expire_date TIMESTAMP WITH TIME ZONE,
    file_path TEXT,
    file_name VARCHAR(255),
    file_size BIGINT,
    remark TEXT,
    created_by BIGINT,
    created_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT NOW(),
    updated_by BIGINT,
    updated_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT NOW(),
    deleted SMALLINT NOT NULL DEFAULT 0
);

COMMENT ON TABLE {schema}.asset_documents IS '资产文书合同表';

COMMENT ON COLUMN {schema}.asset_documents.id IS '主键ID';

COMMENT ON COLUMN {schema}.asset_documents.asset_id IS '关联资产主表ID';

COMMENT ON COLUMN {schema}.asset_documents.doc_type IS '文档类型：contract/agreement/authorization/certificate/record';

COMMENT ON COLUMN {schema}.asset_documents.doc_name IS '文档名称';

COMMENT ON COLUMN {schema}.asset_documents.doc_no IS '合同编号/证书编号';

COMMENT ON COLUMN {schema}.asset_documents.party_a IS '甲方';

COMMENT ON COLUMN {schema}.asset_documents.party_b IS '乙方';

COMMENT ON COLUMN {schema}.asset_documents.sign_date IS '签订日期';

COMMENT ON COLUMN {schema}.asset_documents.effective_date IS '生效日期';

COMMENT ON COLUMN {schema}.asset_documents.expire_date IS '到期日期';

COMMENT ON COLUMN {schema}.asset_documents.file_path IS '文件存储路径';

COMMENT ON COLUMN {schema}.asset_documents.file_name IS '文件原名';

COMMENT ON COLUMN {schema}.asset_documents.file_size IS '文件大小（字节）';

COMMENT ON COLUMN {schema}.asset_documents.remark IS '备注';

COMMENT ON COLUMN {schema}.asset_documents.created_by IS '创建人ID';

COMMENT ON COLUMN {schema}.asset_documents.created_at IS '创建时间';

COMMENT ON COLUMN {schema}.asset_documents.updated_by IS '更新人ID';

COMMENT ON COLUMN {schema}.asset_documents.updated_at IS '更新时间';

COMMENT ON COLUMN {schema}.asset_documents.deleted IS '删除标记：0=未删除 1=已删除';

CREATE INDEX IF NOT EXISTS idx_document_asset ON {schema}.asset_documents (asset_id);

-- 6. 资产知识库表
CREATE TABLE IF NOT EXISTS {schema}.asset_knowledge (
    id BIGINT PRIMARY KEY,
    asset_id BIGINT,
    doc_source VARCHAR(50) NOT NULL DEFAULT 'manual',
    knowledge_type VARCHAR(50) NOT NULL DEFAULT 'basic',
    title VARCHAR(255) NOT NULL,
    content TEXT NOT NULL,
    chunk_index INTEGER NOT NULL DEFAULT 0,
    vector_data BYTEA,
    permission_level VARCHAR(50) NOT NULL DEFAULT 'internal',
    owner_type VARCHAR(50),
    owner_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT NOW(),
    updated_by BIGINT,
    updated_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT NOW(),
    deleted SMALLINT NOT NULL DEFAULT 0
);

COMMENT ON TABLE {schema}.asset_knowledge IS '资产知识库表（RAG检索 + 大模型微调专用）';

COMMENT ON COLUMN {schema}.asset_knowledge.id IS '主键ID';

COMMENT ON COLUMN {schema}.asset_knowledge.asset_id IS '关联资产主表ID（可选，知识条目可不关联资产）';

COMMENT ON COLUMN {schema}.asset_knowledge.doc_source IS '数据来源：manual=手动创建 / asset=主表 / hardware=硬件 / intangible=无形资产 / document=合同文书';

COMMENT ON COLUMN {schema}.asset_knowledge.knowledge_type IS '知识类型：basic=基础信息 / contract=合同 / hardware=硬件 / intangible=无形资产';

COMMENT ON COLUMN {schema}.asset_knowledge.title IS '知识标题';

COMMENT ON COLUMN {schema}.asset_knowledge.content IS '知识内容（用于向量化检索 + 模型微调）';

COMMENT ON COLUMN {schema}.asset_knowledge.chunk_index IS '文本分块序号（大文本自动拆分用）';

COMMENT ON COLUMN {schema}.asset_knowledge.vector_data IS '向量数据';

COMMENT ON COLUMN {schema}.asset_knowledge.permission_level IS '权限等级：public=公开 / internal=内部 / secret=机密';

COMMENT ON COLUMN {schema}.asset_knowledge.owner_type IS '归属类型：user=用户 / dept=部门 / role=角色';

COMMENT ON COLUMN {schema}.asset_knowledge.owner_id IS '归属ID（用户ID/部门ID/角色ID）';

COMMENT ON COLUMN {schema}.asset_knowledge.created_by IS '创建人ID';

COMMENT ON COLUMN {schema}.asset_knowledge.created_at IS '创建时间';

COMMENT ON COLUMN {schema}.asset_knowledge.updated_by IS '更新人ID';

COMMENT ON COLUMN {schema}.asset_knowledge.updated_at IS '更新时间';

COMMENT ON COLUMN {schema}.asset_knowledge.deleted IS '删除标记：0=未删除 1=已删除';

CREATE INDEX IF NOT EXISTS idx_knowledge_asset ON {schema}.asset_knowledge (asset_id);

CREATE INDEX IF NOT EXISTS idx_knowledge_type ON {schema}.asset_knowledge (knowledge_type);

CREATE INDEX IF NOT EXISTS idx_knowledge_permission ON {schema}.asset_knowledge (permission_level);

-- 7. 知识树节点表（AIFlowy 风格树形导航）
CREATE TABLE IF NOT EXISTS {schema}.knowledge_tree (
    id BIGINT PRIMARY KEY,
    knowledge_id BIGINT REFERENCES {schema}.asset_knowledge(id) ON DELETE CASCADE,
    parent_id BIGINT REFERENCES {schema}.knowledge_tree(id),
    node_type VARCHAR(20) NOT NULL DEFAULT 'document',
    title VARCHAR(255) NOT NULL,
    icon VARCHAR(50),
    sort_order INTEGER NOT NULL DEFAULT 0,
    is_expanded BOOLEAN NOT NULL DEFAULT true,
    created_by BIGINT,
    created_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT NOW(),
    updated_by BIGINT,
    updated_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT NOW(),
    deleted SMALLINT NOT NULL DEFAULT 0
);

COMMENT ON TABLE {schema}.knowledge_tree IS '知识树节点表（AIFlowy 风格树形导航）';

COMMENT ON COLUMN {schema}.knowledge_tree.knowledge_id IS '关联知识条目ID（folder 类型可为空）';

COMMENT ON COLUMN {schema}.knowledge_tree.parent_id IS '父节点ID（顶级节点为空）';

COMMENT ON COLUMN {schema}.knowledge_tree.node_type IS '节点类型：folder=文件夹 document=文档 link=链接';

COMMENT ON COLUMN {schema}.knowledge_tree.title IS '节点显示名称';

COMMENT ON COLUMN {schema}.knowledge_tree.icon IS '自定义图标';

COMMENT ON COLUMN {schema}.knowledge_tree.sort_order IS '同级排序号（越小越靠前）';

COMMENT ON COLUMN {schema}.knowledge_tree.is_expanded IS '是否展开（保存用户展开状态）';

CREATE INDEX IF NOT EXISTS idx_knowledge_tree_parent ON {schema}.knowledge_tree (parent_id);

CREATE INDEX IF NOT EXISTS idx_knowledge_tree_knowledge ON {schema}.knowledge_tree (knowledge_id);

-- 8. 资产领用申请表
CREATE TABLE IF NOT EXISTS {schema}.asset_receive (
    id BIGINT PRIMARY KEY,
    receive_no VARCHAR(100) NOT NULL,
    asset_id BIGINT NOT NULL,
    user_id BIGINT NOT NULL,
    department_id BIGINT NOT NULL,
    receive_date TIMESTAMP WITH TIME ZONE NOT NULL,
    reason TEXT NOT NULL,
    status SMALLINT NOT NULL,
    approve_by BIGINT,
    approve_time TIMESTAMP WITH TIME ZONE,
    approve_remark TEXT,
    created_by BIGINT,
    created_at TIMESTAMP WITH TIME ZONE,
    updated_by BIGINT,
    updated_at TIMESTAMP WITH TIME ZONE,
    deleted SMALLINT NOT NULL
);

COMMENT ON TABLE {schema}.asset_receive IS '资产领用申请表';

-- 12. 资产归还确认表
CREATE TABLE IF NOT EXISTS {schema}.asset_return (
    id BIGINT PRIMARY KEY,
    return_no VARCHAR(100) NOT NULL,
    receive_id BIGINT NOT NULL,
    asset_id BIGINT NOT NULL,
    user_id BIGINT NOT NULL,
    return_date TIMESTAMP WITH TIME ZONE NOT NULL,
    asset_status SMALLINT NOT NULL,
    remark TEXT,
    confirm_by BIGINT NOT NULL,
    confirm_time TIMESTAMP WITH TIME ZONE NOT NULL,
    created_by BIGINT,
    created_at TIMESTAMP WITH TIME ZONE,
    updated_by BIGINT,
    updated_at TIMESTAMP WITH TIME ZONE,
    deleted SMALLINT NOT NULL
);

COMMENT ON TABLE {schema}.asset_return IS '资产归还确认表';

-- 13. 资产调拨表
CREATE TABLE IF NOT EXISTS {schema}.asset_transfer (
    id BIGINT PRIMARY KEY,
    transfer_no VARCHAR(100) NOT NULL,
    asset_id BIGINT NOT NULL,
    out_dept_id BIGINT NOT NULL,
    in_dept_id BIGINT NOT NULL,
    out_user_id BIGINT NOT NULL,
    in_user_id BIGINT NOT NULL,
    transfer_date TIMESTAMP WITH TIME ZONE NOT NULL,
    reason TEXT NOT NULL,
    status SMALLINT NOT NULL,
    approve_by BIGINT,
    approve_time TIMESTAMP WITH TIME ZONE,
    created_by BIGINT,
    created_at TIMESTAMP WITH TIME ZONE,
    updated_by BIGINT,
    updated_at TIMESTAMP WITH TIME ZONE,
    deleted SMALLINT NOT NULL
);

COMMENT ON TABLE {schema}.asset_transfer IS '资产调拨表';

-- 14. 资产维修表
CREATE TABLE IF NOT EXISTS {schema}.asset_repair (
    id BIGINT PRIMARY KEY,
    repair_no VARCHAR(100) NOT NULL,
    asset_id BIGINT NOT NULL,
    fault_desc TEXT NOT NULL,
    repair_desc TEXT,
    repair_user_id BIGINT,
    repair_dept_id BIGINT,
    repair_file_url TEXT,
    repair_type SMALLINT NOT NULL,
    vendor VARCHAR(255),
    cost NUMERIC(12, 2),
    apply_date TIMESTAMP WITH TIME ZONE NOT NULL,
    repair_date TIMESTAMP WITH TIME ZONE,
    finish_date TIMESTAMP WITH TIME ZONE,
    status SMALLINT NOT NULL,
    created_by BIGINT,
    created_at TIMESTAMP WITH TIME ZONE,
    updated_by BIGINT,
    updated_at TIMESTAMP WITH TIME ZONE,
    deleted SMALLINT NOT NULL
);

COMMENT ON TABLE {schema}.asset_repair IS '资产维修表';

-- 15. 资产报废表
CREATE TABLE IF NOT EXISTS {schema}.asset_scrap (
    id BIGINT PRIMARY KEY,
    scrap_no VARCHAR(100) NOT NULL,
    asset_id BIGINT NOT NULL,
    reason TEXT NOT NULL,
    scrap_date TIMESTAMP WITH TIME ZONE NOT NULL,
    status SMALLINT NOT NULL,
    approve_by BIGINT,
    approve_time TIMESTAMP WITH TIME ZONE,
    handle_user BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP WITH TIME ZONE,
    updated_by BIGINT,
    updated_at TIMESTAMP WITH TIME ZONE,
    deleted SMALLINT NOT NULL
);

COMMENT ON TABLE {schema}.asset_scrap IS '资产报废表';

-- 16. 资产采购申请表
CREATE TABLE IF NOT EXISTS {schema}.asset_purchase (
    id BIGINT PRIMARY KEY,
    purchase_no VARCHAR(100) NOT NULL,
    asset_name VARCHAR(255) NOT NULL,
    category_id BIGINT NOT NULL,
    model VARCHAR(255),
    manufacturer VARCHAR(255),
    quantity INTEGER NOT NULL,
    unit_price NUMERIC(12, 2),
    total_price NUMERIC(12, 2),
    apply_user BIGINT NOT NULL,
    dept_id BIGINT NOT NULL,
    reason TEXT NOT NULL,
    status SMALLINT NOT NULL,
    supplier VARCHAR(255),
    purchase_date TIMESTAMP WITH TIME ZONE,
    arrive_date TIMESTAMP WITH TIME ZONE,
    created_by BIGINT,
    created_at TIMESTAMP WITH TIME ZONE,
    updated_by BIGINT,
    updated_at TIMESTAMP WITH TIME ZONE,
    deleted SMALLINT NOT NULL
);

COMMENT ON TABLE {schema}.asset_purchase IS '资产采购申请表';

-- 17. 文件上传记录表（大文件分片上传，支持附件版本管理）
CREATE TABLE IF NOT EXISTS {schema}.file_uploads (
    id BIGINT PRIMARY KEY,

-- 版本管理字段
file_group_id VARCHAR(36) NOT NULL,
version INTEGER NOT NULL DEFAULT 1,
is_latest BOOLEAN NOT NULL DEFAULT true,
change_reason VARCHAR(500),
file_md5 VARCHAR(64),

-- S3 分片上传字段
upload_id VARCHAR(255),
    bucket VARCHAR(255),
    object_key VARCHAR(1024),
    original_filename VARCHAR(512) NOT NULL,
    file_size BIGINT NOT NULL,
    mime_type VARCHAR(255),
    chunk_size INTEGER NOT NULL DEFAULT 5242880,
    total_chunks INTEGER NOT NULL,
    received_chunks INTEGER[] NOT NULL DEFAULT '{}',
    received_etags TEXT[] NOT NULL DEFAULT '{}',
    status VARCHAR(20) NOT NULL DEFAULT 'pending',
    file_url VARCHAR(2048),
    etag VARCHAR(255),

-- 业务上下文


context_type VARCHAR(50),
    context_id BIGINT,
    commit_at TIMESTAMP WITH TIME ZONE,

    created_by BIGINT,
    created_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT NOW(),
    updated_by BIGINT,
    updated_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT NOW(),
    deleted SMALLINT NOT NULL DEFAULT 0,

    CONSTRAINT uk_file_group_version UNIQUE (file_group_id, version)
);

COMMENT ON TABLE {schema}.file_uploads IS '大文件分片上传记录表（支持附件版本管理）';

COMMENT ON COLUMN {schema}.file_uploads.file_group_id IS '版本分组UUID，同一文件的不同版本共用此ID';

COMMENT ON COLUMN {schema}.file_uploads.version IS '版本号，从1开始递增';

COMMENT ON COLUMN {schema}.file_uploads.is_latest IS '是否为当前最新版本';

COMMENT ON COLUMN {schema}.file_uploads.change_reason IS '变更原因说明';

COMMENT ON COLUMN {schema}.file_uploads.file_md5 IS '文件 MD5 哈希，用于判断是否真的发生变更';

COMMENT ON COLUMN {schema}.file_uploads.upload_id IS 'S3 Multipart Upload ID（pending 状态时可为空）';

COMMENT ON COLUMN {schema}.file_uploads.bucket IS 'S3 存储桶';

COMMENT ON COLUMN {schema}.file_uploads.object_key IS 'S3 对象键';

COMMENT ON COLUMN {schema}.file_uploads.chunk_size IS '分片大小（字节），默认 5MB';

COMMENT ON COLUMN {schema}.file_uploads.total_chunks IS '总分片数';

COMMENT ON COLUMN {schema}.file_uploads.received_chunks IS '已接收的分片序号数组';

COMMENT ON COLUMN {schema}.file_uploads.received_etags IS '已接收的分片对应的真实 ETag 数组（与 received_chunks 一一对应）';

COMMENT ON COLUMN {schema}.file_uploads.status IS '状态：pending=待上传(占位) / uploading=上传中 / completed=已合并(待提交) / committed=已提交(已关联业务) / cancelled=已取消 / failed=失败';

COMMENT ON COLUMN {schema}.file_uploads.context_type IS '业务上下文类型：knowledge/asset/document';

COMMENT ON COLUMN {schema}.file_uploads.context_id IS '业务实体 ID';

COMMENT ON COLUMN {schema}.file_uploads.commit_at IS '正式提交到业务实体的时间';

CREATE INDEX IF NOT EXISTS idx_file_uploads_status ON {schema}.file_uploads (status);

CREATE INDEX IF NOT EXISTS idx_file_uploads_created_by ON {schema}.file_uploads (created_by);

CREATE INDEX IF NOT EXISTS idx_file_uploads_context ON {schema}.file_uploads (context_type, context_id);

CREATE INDEX IF NOT EXISTS idx_file_uploads_file_group ON {schema}.file_uploads (file_group_id);

-- 18. OKF 知识资产表（不与现有 asset_knowledge 冲突）
CREATE TABLE IF NOT EXISTS {schema}.knowledge_asset (
    id BIGINT PRIMARY KEY GENERATED ALWAYS AS IDENTITY,
    tree_node_id BIGINT NOT NULL REFERENCES {schema}.knowledge_tree(id) ON DELETE CASCADE,
    title VARCHAR(512) NOT NULL,
    content TEXT,
    content_html TEXT,
    okf_type VARCHAR(30) NOT NULL DEFAULT 'raw_source',
    summary TEXT,
    source VARCHAR(512),
    confidence FLOAT DEFAULT 1.0,
    status VARCHAR(20) NOT NULL DEFAULT 'draft',
    effective_at TIMESTAMP WITH TIME ZONE,
    expire_at TIMESTAMP WITH TIME ZONE,
    relation_ids BIGINT[],
    tags TEXT[],
    file_url VARCHAR(1024),
    file_name VARCHAR(512),
    file_size BIGINT,
    file_mime VARCHAR(100),
    file_md5 VARCHAR(64),
    editor_mode VARCHAR(20) NOT NULL DEFAULT 'wysiwyg',
    created_by BIGINT,
    created_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT NOW(),
    updated_by BIGINT,
    updated_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT NOW(),
    deleted SMALLINT NOT NULL DEFAULT 0
);

COMMENT ON TABLE {schema}.knowledge_asset IS 'OKF 标准化知识资产表';

COMMENT ON COLUMN {schema}.knowledge_asset.okf_type IS 'OKF知识类型：raw_source=原始素材 concept=概念 fact=事实 rule=规则 param=参数 process=流程 case=案例';

COMMENT ON COLUMN {schema}.knowledge_asset.status IS '状态：draft=草稿 valid=有效 outdated=过期 banned=禁用';

COMMENT ON COLUMN {schema}.knowledge_asset.tree_node_id IS '关联知识树节点ID';

COMMENT ON COLUMN {schema}.knowledge_asset.confidence IS '可信度 0.0~1.0';

COMMENT ON COLUMN {schema}.knowledge_asset.file_md5 IS '文件 MD5 防重复上传';

CREATE INDEX IF NOT EXISTS idx_knowledge_asset_tree_node ON {schema}.knowledge_asset (tree_node_id);

CREATE INDEX IF NOT EXISTS idx_knowledge_asset_okf_type ON {schema}.knowledge_asset (okf_type);

CREATE INDEX IF NOT EXISTS idx_knowledge_asset_status ON {schema}.knowledge_asset (status);

-- ==============================
-- 19. 单据编号规则配置表
-- ==============================
CREATE TABLE IF NOT EXISTS {schema}.doc_numbering_rule (
    id BIGINT PRIMARY KEY,
    biz_type VARCHAR(50) NOT NULL UNIQUE,
    biz_name VARCHAR(100) NOT NULL,
    prefix VARCHAR(50),
    date_format VARCHAR(20) DEFAULT 'yyyyMMdd',
    date_position VARCHAR(100) DEFAULT 'after_prefix',
    serial_length INT NOT NULL DEFAULT 4,
    separator VARCHAR(5) DEFAULT '-',
    reset_mode VARCHAR(20) DEFAULT 'yearly',
    sample_output VARCHAR(100),
    is_active BOOLEAN NOT NULL DEFAULT true,
    created_by BIGINT,
    created_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT NOW(),
    updated_by BIGINT,
    updated_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT NOW(),
    deleted SMALLINT NOT NULL DEFAULT 0
);

COMMENT ON TABLE {schema}.doc_numbering_rule IS '单据编号规则配置表';

COMMENT ON COLUMN {schema}.doc_numbering_rule.biz_type IS '业务类型：asset/receive/return/transfer/repair/scrap/purchase';

COMMENT ON COLUMN {schema}.doc_numbering_rule.biz_name IS '业务名称：资产编号/领用单号/归还单号/调拨单号/维修单号/报废单号/采购单号';

COMMENT ON COLUMN {schema}.doc_numbering_rule.prefix IS '前缀，如 ZC/LY/GH/DB/WX/BF/CG';

COMMENT ON COLUMN {schema}.doc_numbering_rule.date_format IS '日期格式：yyyyMMdd/yyMMdd/yyyyMM/yyyy/空（无日期）';

COMMENT ON COLUMN {schema}.doc_numbering_rule.date_position IS '日期位置：after_prefix（前缀后）/before_serial（流水号前）';

COMMENT ON COLUMN {schema}.doc_numbering_rule.serial_length IS '流水号位数，如4→0001';

COMMENT ON COLUMN {schema}.doc_numbering_rule.separator IS '分隔符，如"-"';

COMMENT ON COLUMN {schema}.doc_numbering_rule.reset_mode IS '重置模式：yearly（按年）/monthly（按月）/never（永不）';

COMMENT ON COLUMN {schema}.doc_numbering_rule.sample_output IS '示例输出，如"ZC-202607-0001"';

COMMENT ON COLUMN {schema}.doc_numbering_rule.is_active IS '是否启用';

-- ==============================
-- 20. 单据编号流水号计数表
-- ==============================
CREATE TABLE IF NOT EXISTS {schema}.doc_numbering_sequence (
    id BIGINT PRIMARY KEY,
    biz_type VARCHAR(50) NOT NULL,
    reset_key VARCHAR(50) NOT NULL DEFAULT '',
    current_seq INT NOT NULL DEFAULT 0,
    updated_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT NOW(),
    CONSTRAINT uk_numbering_seq UNIQUE (biz_type, reset_key)
);

COMMENT ON TABLE {schema}.doc_numbering_sequence IS '单据编号流水号计数表';

COMMENT ON COLUMN {schema}.doc_numbering_sequence.biz_type IS '业务类型';

COMMENT ON COLUMN {schema}.doc_numbering_sequence.reset_key IS '重置键：如"202607"（年月）或"2026"（年）';

COMMENT ON COLUMN {schema}.doc_numbering_sequence.current_seq IS '当前流水号值';

CREATE INDEX IF NOT EXISTS idx_numbering_seq_biz ON {schema}.doc_numbering_sequence (biz_type);

-- ==============================
-- 21. llm_provider 大模型服务商配置（多组织）
-- ==============================
CREATE TABLE IF NOT EXISTS {schema}.llm_provider (
    id BIGSERIAL PRIMARY KEY,
    provider_code VARCHAR(50) NOT NULL UNIQUE,
    provider_name VARCHAR(100) NOT NULL,
    base_url VARCHAR(1024),
    api_key TEXT,
    secret_key TEXT,
    extra_config JSONB,
    weight INT NOT NULL DEFAULT 10,
    is_local BOOLEAN NOT NULL DEFAULT false,
    enable BOOLEAN NOT NULL DEFAULT true,
    created_by BIGINT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    deleted SMALLINT NOT NULL DEFAULT 0
);

COMMENT ON TABLE {schema}.llm_provider IS '大模型服务商配置（多组织）';

COMMENT ON COLUMN {schema}.llm_provider.api_key IS 'AES-256-GCM 加密存储，前端永不返回明文';

COMMENT ON COLUMN {schema}.llm_provider.weight IS '负载均衡权重，越高优先被选择';

CREATE INDEX IF NOT EXISTS idx_llm_provider_code ON {schema}.llm_provider (provider_code, deleted);

CREATE INDEX IF NOT EXISTS idx_llm_provider_enable ON {schema}.llm_provider (enable, deleted);

-- ==============================
-- 22. llm_model 模型明细表（多组织）
-- ==============================
CREATE TABLE IF NOT EXISTS {schema}.llm_model (
    id BIGSERIAL PRIMARY KEY,
    provider_id BIGINT NOT NULL REFERENCES {schema}.llm_provider (id) ON DELETE CASCADE,
    model_code VARCHAR(100) NOT NULL,
    model_name VARCHAR(100) NOT NULL,
    model_type VARCHAR(30) NOT NULL,
    context_window INT,
    temperature_default FLOAT DEFAULT 0.7,
    max_tokens_default INT DEFAULT 2048,
    price_input NUMERIC(10, 6) DEFAULT 0,
    price_output NUMERIC(10, 6) DEFAULT 0,
    enable BOOLEAN NOT NULL DEFAULT true,
    created_by BIGINT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    deleted SMALLINT NOT NULL DEFAULT 0,
    UNIQUE (provider_id, model_code)
);

COMMENT ON TABLE {schema}.llm_model IS '模型明细表（多组织）';

COMMENT ON COLUMN {schema}.llm_model.model_type IS 'chat=对话 embedding=向量 asr=语音识别 tts=语音合成';

COMMENT ON COLUMN {schema}.llm_model.price_input IS '输入价格（每1K tokens，单位：元）';

COMMENT ON COLUMN {schema}.llm_model.price_output IS '输出价格（每1K tokens，单位：元）';

CREATE INDEX IF NOT EXISTS idx_llm_model_provider ON {schema}.llm_model (provider_id, deleted);

CREATE INDEX IF NOT EXISTS idx_llm_model_type ON {schema}.llm_model (model_type, enable, deleted);

-- ==============================
-- 23. user_llm_setting 用户模型偏好（多组织）
-- ==============================
CREATE TABLE IF NOT EXISTS {schema}.user_llm_setting (
    id BIGSERIAL PRIMARY KEY,
    user_id BIGINT NOT NULL UNIQUE,
    default_provider_id BIGINT REFERENCES {schema}.llm_provider (id),
    default_chat_model_id BIGINT REFERENCES {schema}.llm_model (id),
    default_embed_model_id BIGINT REFERENCES {schema}.llm_model (id),
    custom_temp FLOAT,
    custom_max_token INT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    deleted SMALLINT NOT NULL DEFAULT 0
);

COMMENT ON TABLE {schema}.user_llm_setting IS '用户模型偏好配置（多组织）';

COMMENT ON COLUMN {schema}.user_llm_setting.custom_temp IS '用户自定义温度，覆盖模型默认值';

COMMENT ON COLUMN {schema}.user_llm_setting.custom_max_token IS '用户自定义最大输出Token';

CREATE INDEX IF NOT EXISTS idx_user_llm_uid ON {schema}.user_llm_setting (user_id, deleted);

-- ==============================
-- 24. llm_call_record LLM调用用量日志（多组织）
-- ==============================
CREATE TABLE IF NOT EXISTS {schema}.llm_call_record (
    id BIGSERIAL PRIMARY KEY,
    user_id BIGINT,
    conv_id BIGINT,
    provider_id BIGINT NOT NULL,
    model_id BIGINT NOT NULL,
    call_type VARCHAR(30) NOT NULL,
    input_tokens INT NOT NULL DEFAULT 0,
    output_tokens INT NOT NULL DEFAULT 0,
    total_cost NUMERIC(10, 6) DEFAULT 0,
    duration_ms INT DEFAULT 0,
    status VARCHAR(20) NOT NULL,
    error_msg TEXT,
    request_id VARCHAR(255),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

COMMENT ON TABLE {schema}.llm_call_record IS 'LLM 调用全链路日志（多组织）';

COMMENT ON COLUMN {schema}.llm_call_record.total_cost IS '费用=price_input*(输入tokens/1000) + price_output*(输出tokens/1000)';

COMMENT ON COLUMN {schema}.llm_call_record.duration_ms IS '调用耗时，用于性能监控';

CREATE INDEX IF NOT EXISTS idx_llm_call_user ON {schema}.llm_call_record (user_id);

CREATE INDEX IF NOT EXISTS idx_llm_call_conv ON {schema}.llm_call_record (conv_id);

CREATE INDEX IF NOT EXISTS idx_llm_call_time ON {schema}.llm_call_record (created_at);

CREATE INDEX IF NOT EXISTS idx_llm_call_status ON {schema}.llm_call_record (status);

-- ==============================
-- 25. document_chunk 向量分片检索表
-- ==============================
CREATE TABLE IF NOT EXISTS {schema}.document_chunk (
    id BIGSERIAL PRIMARY KEY,
    asset_id BIGINT NOT NULL REFERENCES {schema}.knowledge_asset(id) ON DELETE CASCADE,
    chunk_index INT NOT NULL,
    chunk_text TEXT NOT NULL,
    token_count INT,
    embedding vector(1536),
    title VARCHAR(512),
    okf_type VARCHAR(30),
    tags TEXT[],
    tree_node_id BIGINT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    deleted SMALLINT NOT NULL DEFAULT 0
);

COMMENT ON TABLE {schema}.document_chunk IS 'RAG向量分片检索表';

COMMENT ON COLUMN {schema}.document_chunk.embedding IS '1536维pgvector向量，HNSW索引加速';

COMMENT ON COLUMN {schema}.document_chunk.title IS '来源资产标题（冗余，避免每次关联查询）';

COMMENT ON COLUMN {schema}.document_chunk.tree_node_id IS '来源目录ID（冗余，用于限定目录检索）';

CREATE INDEX IF NOT EXISTS idx_chunk_asset ON {schema}.document_chunk(asset_id, deleted);

CREATE INDEX IF NOT EXISTS idx_chunk_tree ON {schema}.document_chunk(tree_node_id, deleted);

-- ==============================
-- 26. conversation 对话会话表
-- ==============================
CREATE TABLE IF NOT EXISTS {schema}.conversation (
    id BIGSERIAL PRIMARY KEY,
    user_id BIGINT NOT NULL,
    title VARCHAR(255),
    bind_knowledge_tree_id BIGINT REFERENCES {schema}.knowledge_tree(id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    deleted SMALLINT NOT NULL DEFAULT 0
);

COMMENT ON TABLE {schema}.conversation IS '多轮对话会话';

COMMENT ON COLUMN {schema}.conversation.title IS '首次提问截取前30字，用户可重命名';

COMMENT ON COLUMN {schema}.conversation.bind_knowledge_tree_id IS '绑定知识树目录ID，NULL=全部知识库，非NULL=仅检索该目录';

CREATE INDEX IF NOT EXISTS idx_conv_user ON {schema}.conversation(user_id, deleted);

CREATE INDEX IF NOT EXISTS idx_conv_tree ON {schema}.conversation(bind_knowledge_tree_id, deleted);

CREATE INDEX IF NOT EXISTS idx_conv_time ON {schema}.conversation(created_at DESC);

-- ==============================
-- 27. message 会话消息表
-- ==============================
CREATE TABLE IF NOT EXISTS {schema}.message (
    id BIGSERIAL PRIMARY KEY,
    conv_id BIGINT NOT NULL REFERENCES {schema}.conversation(id) ON DELETE CASCADE,
    role VARCHAR(20) NOT NULL,
    content TEXT NOT NULL,
    audio_url VARCHAR(1024),
    reference_asset_ids BIGINT[],
    reference_text VARCHAR(2048),
    metadata JSONB,
    input_tokens INT DEFAULT 0,
    output_tokens INT DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    deleted SMALLINT NOT NULL DEFAULT 0
);

COMMENT ON TABLE {schema}.message IS '会话消息记录';

COMMENT ON COLUMN {schema}.message.role IS '消息角色：user=用户 assistant=AI system=系统提示词';

COMMENT ON COLUMN {schema}.message.reference_asset_ids IS '本次回答引用的 knowledge_asset.id 数组，前端可点击跳转';

COMMENT ON COLUMN {schema}.message.reference_text IS '引用原文快照，返回相关文档片段的原文';

COMMENT ON COLUMN {schema}.message.input_tokens IS '本次请求消耗的输入Token数';

COMMENT ON COLUMN {schema}.message.output_tokens IS '本次回复消耗的输出Token数';

CREATE INDEX IF NOT EXISTS idx_msg_conv ON {schema}.message(conv_id, deleted);

CREATE INDEX IF NOT EXISTS idx_msg_conv_time ON {schema}.message(conv_id, created_at ASC);

-- ==============================
-- 28. memory 用户长期记忆表
-- ==============================
CREATE TABLE IF NOT EXISTS {schema}.memory (
    id BIGSERIAL PRIMARY KEY,
    user_id BIGINT NOT NULL,
    content TEXT NOT NULL,
    category VARCHAR(50),
    importance FLOAT DEFAULT 0.5,
    source_conv_id BIGINT REFERENCES {schema}.conversation(id),
    next_review_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    deleted SMALLINT NOT NULL DEFAULT 0
);

COMMENT ON TABLE {schema}.memory IS '用户长期记忆，遗忘曲线间隔重复复习';

COMMENT ON COLUMN {schema}.memory.next_review_at IS '下次复习时间，遗忘曲线调度';

CREATE INDEX IF NOT EXISTS idx_memory_user_review ON {schema}.memory(user_id, next_review_at, deleted);

-- ==============================
-- 29. skill_execution 技能执行日志表
-- ==============================
CREATE TABLE IF NOT EXISTS {schema}.skill_execution (
    id BIGSERIAL PRIMARY KEY,
    asset_id BIGINT REFERENCES {schema}.knowledge_asset(id),
    trigger_type VARCHAR(30),
    input_params JSONB,
    output_result JSONB,
    status VARCHAR(20) NOT NULL,
    error_msg TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

COMMENT ON TABLE {schema}.skill_execution IS 'Skill规则/流程执行日志';

CREATE INDEX IF NOT EXISTS idx_skill_asset ON {schema}.skill_execution(asset_id);

CREATE INDEX IF NOT EXISTS idx_skill_status ON {schema}.skill_execution(status);

CREATE TABLE IF NOT EXISTS {schema}.workflow (
    id BIGSERIAL PRIMARY KEY,
    user_id BIGINT NOT NULL,
    name VARCHAR(255) NOT NULL,
    description TEXT,
    version VARCHAR(20) DEFAULT '1.0.0',
    definition JSONB NOT NULL,
    node_types TEXT[] DEFAULT '{}',
    status VARCHAR(20) DEFAULT 'draft',
    use_count INT DEFAULT 0,
    last_executed_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    deleted SMALLINT NOT NULL DEFAULT 0,
    -- ===== 工作流引擎字段（原 tenant_workflow_migration.sql，基线全量直接建出）=====
    bpmn_xml TEXT,
    -- 引擎键统一 TEXT：bpmninja 写 UUID 串，Camunda 8 写 int64 串
    engine_definition_key TEXT,
    engine_version INT,
    definition_hash TEXT,
    -- 声明的执行引擎 / BPMN 扩展方言（默认 bpmninja + assets）
    engine_type TEXT NOT NULL DEFAULT 'bpmninja',
    model_dialect TEXT NOT NULL DEFAULT 'assets'
);

COMMENT ON TABLE {schema}.workflow IS 'AI 工作流模板定义';

COMMENT ON COLUMN {schema}.workflow.definition IS '完整工作流定义 JSON';

COMMENT ON COLUMN {schema}.workflow.node_types IS '节点类型数组';

COMMENT ON COLUMN {schema}.workflow.status IS 'draft/published/archived';

CREATE INDEX IF NOT EXISTS idx_wf_user ON {schema}.workflow(user_id, deleted);

CREATE INDEX IF NOT EXISTS idx_wf_status ON {schema}.workflow(status, deleted);

CREATE INDEX IF NOT EXISTS idx_wf_node_types ON {schema}.workflow USING GIN(node_types);

CREATE INDEX IF NOT EXISTS idx_wf_time ON {schema}.workflow(created_at DESC);

-- 2. workflow_execution 执行记录表
CREATE TABLE IF NOT EXISTS {schema}.workflow_execution (
    id BIGSERIAL PRIMARY KEY,
    workflow_id BIGINT NOT NULL REFERENCES {schema}.workflow(id) ON DELETE CASCADE,
    user_id BIGINT NOT NULL,
    trigger_type VARCHAR(30) DEFAULT 'manual',
    input_data JSONB,
    result_data JSONB,
    error_message TEXT,
    node_results JSONB,
    status VARCHAR(20) DEFAULT 'running',
    total_duration_ms INT,
    total_tokens INT,
    total_cost DECIMAL(12,6),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    finished_at TIMESTAMPTZ,
    deleted SMALLINT NOT NULL DEFAULT 0,
    -- ===== 工作流引擎字段（原 tenant_workflow_migration.sql，基线全量直接建出）=====
    engine_instance_id TEXT,
    engine_definition_key TEXT,
    current_node_id VARCHAR(255),
    agent_thread_id TEXT,
    waiting_task_id TEXT,
    interrupt_payload JSONB,
    bpmn_status TEXT,
    engine_scope TEXT,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    -- 实际执行引擎（回退场景写实际值）与声明引擎区分
    engine_type TEXT NOT NULL DEFAULT 'bpmninja'
);

COMMENT ON TABLE {schema}.workflow_execution IS 'AI 工作流执行记录';

COMMENT ON COLUMN {schema}.workflow_execution.node_results IS '每个节点的执行详情';

COMMENT ON COLUMN {schema}.workflow_execution.status IS 'running/waiting/success/failed/rejected/cancelled';

CREATE INDEX IF NOT EXISTS idx_wfe_workflow ON {schema}.workflow_execution(workflow_id, deleted);

CREATE INDEX IF NOT EXISTS idx_wfe_user ON {schema}.workflow_execution(user_id, deleted);

CREATE INDEX IF NOT EXISTS idx_wfe_status ON {schema}.workflow_execution(status, created_at DESC);

CREATE INDEX IF NOT EXISTS idx_wfe_time ON {schema}.workflow_execution(created_at DESC);

-- ==============================
-- 【全量基线补齐 · 2026-12-09】
-- 以下表原先只存在于增量脚本（tenant_workflow_migration.sql / ops_module_migration.sql /
-- terminal_module_migration.sql / task_queue_migration.sql）；补全后**新建租户只跑
-- tenant_tables.sql 即可得到完整结构**。存量租户升级仍由对应 migration 脚本负责。
-- 全部 IF NOT EXISTS，重复执行安全；引擎键统一 TEXT，bpmn_engine_* 保持 UUID。
-- ==============================

-- 30. 工作流引擎持久化（bpmninja 私有，按索引列过滤；引擎对象统一存 JSONB）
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

-- 31. 多用户审批组与投票（引擎键 TEXT：bpmninja UUID 串 / Camunda 8 int64 串）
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
    engine_type TEXT NOT NULL DEFAULT 'bpmninja',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE UNIQUE INDEX IF NOT EXISTS uq_approval_group_task ON {schema}.workflow_approval_group(engine_task_id);

CREATE INDEX IF NOT EXISTS idx_approval_group_execution ON {schema}.workflow_approval_group(execution_id, node_id);

CREATE TABLE IF NOT EXISTS {schema}.workflow_approval_vote (
    id BIGINT PRIMARY KEY,
    group_id BIGINT NOT NULL,
    engine_task_id TEXT NOT NULL,
    user_id BIGINT NOT NULL,
    approved BOOLEAN NOT NULL,
    comment TEXT,
    engine_type TEXT NOT NULL DEFAULT 'bpmninja',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE UNIQUE INDEX IF NOT EXISTS uq_approval_vote_task_user ON {schema}.workflow_approval_vote(engine_task_id, user_id);

CREATE INDEX IF NOT EXISTS idx_approval_vote_group ON {schema}.workflow_approval_vote(group_id, created_at);

-- 32. Agent checkpoint（adk-graph Checkpointer）与运行记录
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
    engine_type TEXT NOT NULL DEFAULT 'bpmninja',
    started_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    finished_at TIMESTAMPTZ
);

COMMENT ON TABLE {schema}.workflow_agent_run IS 'Agent 单次运行记录，engine_task_id 唯一用于 worker 幂等';

CREATE UNIQUE INDEX IF NOT EXISTS uq_agent_run_task ON {schema}.workflow_agent_run(engine_task_id);

CREATE INDEX IF NOT EXISTS idx_agent_run_execution ON {schema}.workflow_agent_run(execution_id, started_at DESC);

CREATE INDEX IF NOT EXISTS idx_agent_run_thread ON {schema}.workflow_agent_run(thread_id);

-- 33. 运维采集（Docker / Swarm / Kubernetes，原 ops_module_migration.sql）
--     不修改 assets / asset_category 任何列，采集资源与台账通过 asset_ops_link 关联。
CREATE TABLE IF NOT EXISTS {schema}.ops_connection (
    id BIGINT PRIMARY KEY,
    connection_name VARCHAR(100) NOT NULL,
    provider VARCHAR(32) NOT NULL,
    endpoint VARCHAR(255) NOT NULL,
    auth_type VARCHAR(32) NOT NULL,
    auth_config_enc TEXT,
    credential_hint VARCHAR(255),
    namespace VARCHAR(128),
    timeout_secs INTEGER NOT NULL DEFAULT 15,
    docker_api_version VARCHAR(16),
    max_items INTEGER NOT NULL DEFAULT 20000,
    poll_interval_secs INTEGER NOT NULL DEFAULT 300,
    enabled SMALLINT NOT NULL DEFAULT 1,
    last_collect_at TIMESTAMPTZ,
    last_error TEXT,
    -- 容器终端连接级开关（默认关闭；需同时满足环境开关与 ops:terminal:exec 权限点）
    exec_enabled SMALLINT NOT NULL DEFAULT 0,
    created_by BIGINT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_by BIGINT,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    deleted SMALLINT NOT NULL DEFAULT 0
);

COMMENT ON TABLE {schema}.ops_connection IS '运维采集连接配置（凭证为 AES-256-GCM 密文，密钥来自 LLM_KEY_ENCRYPT_KEY）';

COMMENT ON COLUMN {schema}.ops_connection.provider IS '采集来源：docker / swarm / k8s';

COMMENT ON COLUMN {schema}.ops_connection.endpoint IS '端点：local:// / tcp://host:2375 / https://host:2376 / https://apiserver:6443';

COMMENT ON COLUMN {schema}.ops_connection.auth_type IS '认证方式稳定编码：local_socket/plain_tcp/mutual_tls/mutual_tls_inline/kubeconfig_file/kubeconfig_inline/direct';

COMMENT ON COLUMN {schema}.ops_connection.auth_config_enc IS '凭证密文（AuthKind 的 JSON 序列化后 AES-GCM 加密），无凭证的认证方式为 NULL';

COMMENT ON COLUMN {schema}.ops_connection.credential_hint IS '凭证提示（如 CA/证书/私钥已就绪），绝不含明文';

COMMENT ON COLUMN {schema}.ops_connection.max_items IS '单类资源采集上限，防止超大集群拖垮进程';

COMMENT ON COLUMN {schema}.ops_connection.poll_interval_secs IS '轮询间隔（秒），供后续调度器使用';

COMMENT ON COLUMN {schema}.ops_connection.exec_enabled IS '是否允许容器终端（0=禁止 1=允许；默认 0）';

CREATE UNIQUE INDEX IF NOT EXISTS uk_ops_connection_name
    ON {schema}.ops_connection(connection_name) WHERE deleted = 0;

CREATE INDEX IF NOT EXISTS idx_ops_connection_provider
    ON {schema}.ops_connection(provider) WHERE deleted = 0;

CREATE TABLE IF NOT EXISTS {schema}.asset_ops_link (
    id BIGINT PRIMARY KEY,
    connection_id BIGINT NOT NULL,
    provider VARCHAR(32) NOT NULL,
    resource_uid VARCHAR(255) NOT NULL,
    resource_kind VARCHAR(50) NOT NULL,
    display_name VARCHAR(255),
    asset_id BIGINT,
    status_snapshot VARCHAR(32),
    raw_state VARCHAR(64),
    parent_uid VARCHAR(255),
    attributes JSONB,
    first_seen_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    last_seen_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    created_by BIGINT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    deleted SMALLINT NOT NULL DEFAULT 0
);

COMMENT ON TABLE {schema}.asset_ops_link IS '采集资源与资产台账的关联（唯一键 connection_id + resource_uid；asset_id 为空表示尚未归档）';

COMMENT ON COLUMN {schema}.asset_ops_link.resource_uid IS '资源唯一字符串，对应 ops::ResourceRecord::uid()';

COMMENT ON COLUMN {schema}.asset_ops_link.resource_kind IS '归一化资源类型：container/image/pod/node/...';

COMMENT ON COLUMN {schema}.asset_ops_link.asset_id IS '关联的资产台账主键，未归档为 NULL（台账表结构不做任何变更）';

COMMENT ON COLUMN {schema}.asset_ops_link.status_snapshot IS '最近一次采集的归一化状态；完整采集后本次未出现的资源置 gone';

COMMENT ON COLUMN {schema}.asset_ops_link.attributes IS '采集到的关键属性（端口、镜像摘要、副本数等）';

CREATE UNIQUE INDEX IF NOT EXISTS uk_asset_ops_link_uid
    ON {schema}.asset_ops_link(connection_id, resource_uid);

CREATE INDEX IF NOT EXISTS idx_asset_ops_link_asset
    ON {schema}.asset_ops_link(asset_id);

CREATE INDEX IF NOT EXISTS idx_asset_ops_link_seen
    ON {schema}.asset_ops_link(last_seen_at DESC);

CREATE TABLE IF NOT EXISTS {schema}.ops_terminal_session (
    id             BIGINT PRIMARY KEY,
    provider       VARCHAR(16) NOT NULL,
    connection_id  BIGINT NOT NULL,
    target_kind    VARCHAR(16) NOT NULL,
    container_uid  VARCHAR(255),
    namespace      VARCHAR(255),
    pod_name       VARCHAR(255),
    container_name VARCHAR(255),
    shell          VARCHAR(64),
    user_id        BIGINT NOT NULL,
    state          VARCHAR(16) NOT NULL,
    client_ip      VARCHAR(64),
    started_at     TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    ended_at       TIMESTAMPTZ,
    bytes_in       BIGINT NOT NULL DEFAULT 0,
    bytes_out      BIGINT NOT NULL DEFAULT 0,
    exit_code      INT,
    error          TEXT,
    created_at     TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at     TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

COMMENT ON TABLE {schema}.ops_terminal_session IS '容器终端会话审计（谁 / 何时 / 哪个连接与容器 / shell / 字节数 / 退出码）；真正的 exec 会话只存在于持有它的进程内';

COMMENT ON COLUMN {schema}.ops_terminal_session.provider IS '来源：docker / k8s';

COMMENT ON COLUMN {schema}.ops_terminal_session.connection_id IS '软引用 ops_connection.id（不建外键，避免软删阻塞）';

COMMENT ON COLUMN {schema}.ops_terminal_session.target_kind IS '目标类型：docker_container / k8s_pod';

COMMENT ON COLUMN {schema}.ops_terminal_session.container_uid IS 'Docker 容器 Id（与 asset_ops_link.resource_uid 同口径）';

COMMENT ON COLUMN {schema}.ops_terminal_session.namespace IS 'K8s 命名空间';

COMMENT ON COLUMN {schema}.ops_terminal_session.pod_name IS 'K8s Pod 名';

COMMENT ON COLUMN {schema}.ops_terminal_session.container_name IS '容器名（Docker / K8s 都有；K8s 多容器必填）';

COMMENT ON COLUMN {schema}.ops_terminal_session.shell IS '实际使用的 shell（白名单命中项）';

COMMENT ON COLUMN {schema}.ops_terminal_session.state IS '会话状态：opening / active / closed / failed';

COMMENT ON COLUMN {schema}.ops_terminal_session.bytes_in IS '客户端 → 容器 的累计字节数';

COMMENT ON COLUMN {schema}.ops_terminal_session.bytes_out IS '容器 → 客户端 的累计字节数';

COMMENT ON COLUMN {schema}.ops_terminal_session.error IS '失败原因（不含终端输出）';

CREATE INDEX IF NOT EXISTS idx_ops_terminal_session_conn
    ON {schema}.ops_terminal_session(connection_id, started_at DESC);

CREATE INDEX IF NOT EXISTS idx_ops_terminal_session_user
    ON {schema}.ops_terminal_session(user_id, started_at DESC);

-- 34. 运维终端 SSH（原 terminal_module_migration.sql）
--     不修改 ops_connection / assets / asset_category 任何列（SSH 主机与采集连接是两套生命周期）。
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
    -- 1 = 允许对该主机远程 kill 进程（默认 0，配合 SSH_PROCESS_KILL_ENABLED 与权限点 ssh:process:kill）
    allow_process_kill SMALLINT NOT NULL DEFAULT 0,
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

-- 34.3 主机监控历史采样（内存 / 磁盘 / 系统 / 进程 / 网络趋势）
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
    latency_ms INTEGER,
    -- 网络（原 terminal_module_migration.sql 的幂等 ALTER，这里直接建出）
    net_rx_bytes BIGINT,
    net_tx_bytes BIGINT,
    net_conn_count INTEGER,
    net_listen_count INTEGER,
    net_json TEXT
);

COMMENT ON TABLE {schema}.ops_ssh_monitor_sample IS 'SSH 主机监控历史采样：内存 / 磁盘 / 系统 / 进程 / 网络，趋势只读标量列，明细以 JSON 文本存放';

COMMENT ON COLUMN {schema}.ops_ssh_monitor_sample.target_id IS '软引用 ops_ssh_target.id（不建外键，避免软删阻塞）';

COMMENT ON COLUMN {schema}.ops_ssh_monitor_sample.ok IS '1 = 采集成功；0 = 失败（error 记原因）';

COMMENT ON COLUMN {schema}.ops_ssh_monitor_sample.disk_mounts IS '各挂载点明细的 JSON 数组字符串（[{filesystem,mount,total_bytes,used_bytes,available_bytes,used_percent}]）';

COMMENT ON COLUMN {schema}.ops_ssh_monitor_sample.top_processes IS 'Top 进程明细的 JSON 数组字符串（[{pid,user,cpu_percent,mem_percent,rss_bytes,comm}]）';

CREATE INDEX IF NOT EXISTS idx_ops_ssh_monitor_sample_target
    ON {schema}.ops_ssh_monitor_sample(target_id, collected_at DESC);

-- 34.4 SFTP 文件操作审计（与 ops_ssh_session 分开：会话是长连接，文件操作是一请求一连接）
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

-- 34.5 图形远程桌面（VNC / RDP）：目标配置 + 会话审计
--      平台只做「WebSocket 与 TCP 字节中继」，协议服务端由目标机自带（xrdp / tigervnc-server / Windows RDP）。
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

-- 35. 异步任务队列业务进度表（原 task_queue_migration.sql）
--     apalis.jobs 是全局基础设施表（不放进租户 schema）；task_ticket 按租户隔离，前端只查它。
CREATE TABLE IF NOT EXISTS {schema}.task_ticket (
    id VARCHAR(64) PRIMARY KEY,
    task_type VARCHAR(32) NOT NULL,
    queue VARCHAR(64) NOT NULL,
    asset_id BIGINT,
    tenant_schema VARCHAR(64) NOT NULL,
    status VARCHAR(16) NOT NULL DEFAULT 'pending',
    stage VARCHAR(32),
    progress SMALLINT NOT NULL DEFAULT 0,
    attempts INTEGER NOT NULL DEFAULT 0,
    error TEXT,
    trace_id VARCHAR(64),
    dedupe_key VARCHAR(160),
    created_by BIGINT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    started_at TIMESTAMPTZ,
    finished_at TIMESTAMPTZ,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

COMMENT ON TABLE {schema}.task_ticket IS '异步任务进度票据：前端轮询 / SSE 进度都读它，与 apalis 任务 id 一一对应';

COMMENT ON COLUMN {schema}.task_ticket.id IS '任务 id（UUID，由生产者生成，同时作为 apalis 任务 id）';

COMMENT ON COLUMN {schema}.task_ticket.task_type IS '任务类型：parse / vectorize';

COMMENT ON COLUMN {schema}.task_ticket.queue IS 'apalis 队列名：parse / parse-video / vectorize';

COMMENT ON COLUMN {schema}.task_ticket.asset_id IS '软引用 knowledge_asset.id（不建外键，避免软删阻塞）';

COMMENT ON COLUMN {schema}.task_ticket.tenant_schema IS '冗余的租户 schema 名，便于跨表排查（与所在 schema 一致）';

COMMENT ON COLUMN {schema}.task_ticket.status IS '状态：pending / running / completed / failed';

COMMENT ON COLUMN {schema}.task_ticket.stage IS '阶段：queued / downloading / parsing / chunking / done（仅展示用）';

COMMENT ON COLUMN {schema}.task_ticket.progress IS '进度百分比 0~100（粗粒度，按阶段推进）';

COMMENT ON COLUMN {schema}.task_ticket.attempts IS '已尝试次数（worker 侧自增，便于判断是否在重试）';

COMMENT ON COLUMN {schema}.task_ticket.error IS '最近一次失败原因（截断到 4KB，不含凭证 / 绝对路径）';

COMMENT ON COLUMN {schema}.task_ticket.dedupe_key IS '幂等键（与 apalis 任务的 idempotency_key 相同）';

CREATE INDEX IF NOT EXISTS idx_task_ticket_status
    ON {schema}.task_ticket(status, created_at DESC);

CREATE INDEX IF NOT EXISTS idx_task_ticket_asset
    ON {schema}.task_ticket(asset_id);

CREATE INDEX IF NOT EXISTS idx_task_ticket_dedupe
    ON {schema}.task_ticket(dedupe_key) WHERE dedupe_key IS NOT NULL;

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