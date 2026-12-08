-- ==============================
-- public schema 初始数据
-- ==============================

-- 1. 默认组织结构
INSERT INTO
    public.sys_tenant (
        id,
        tenant_name,
        schema_name,
        enable
    )
SELECT 1, '默认厂区', 'single', true
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_tenant
        WHERE
            id = 1
    );

-- ==============================
-- 2. 默认管理员（超级管理员）
-- ==============================
INSERT INTO
    public.sys_user (
        id,
        username,
        passwd,
        "domain",
        real_name,
        email,
        phone,
        department_id,
        is_super_admin,
        status,
        nickname,
        avatar,
        person_id,
        person_code,
        super_user_id,
        tenant_id,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    1,
    'admin',
    '$argon2id$v=19$m=19456,t=2,p=1$S7zOnvLNvJiMnyJLjiy2RQ$LQqh8tWo5DFucqeoMktGKOvmcGDM2jh10Yu/H6PJOg4',
    NULL,
    '超级管理员',
    NULL,
    NULL,
    NULL,
    true,
    1,
    NULL,
    NULL,
    NULL,
    NULL,
    NULL,
    NULL,
    NULL,
    '2026-06-22 09:25:24.470',
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_user
        WHERE
            id = 1
    );

-- ==============================
-- 系统菜单种子数据
-- 对应 public.sys_menu 表结构
-- menu_type: 1=目录 2=菜单 3=按钮
-- ==============================

-- =====================
-- 1. 顶级目录/菜单
-- =====================
INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    1,
    '仪表盘',
    NULL,
    '/',
    '/Dashboard',
    'IconDashboard',
    1,
    true,
    NULL,
    2,
    false,
    NULL,
    NULL,
    NULL,
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 1
    );

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    2,
    '资产台账',
    NULL,
    NULL,
    NULL,
    'IconBooks',
    2,
    true,
    NULL,
    1,
    false,
    NULL,
    NULL,
    NULL,
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 2
    );

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    3,
    '流程管理',
    NULL,
    NULL,
    NULL,
    'IconListCheck',
    3,
    true,
    NULL,
    1,
    false,
    NULL,
    NULL,
    NULL,
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 3
    );

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    4,
    '统计分析',
    NULL,
    NULL,
    NULL,
    'IconChartBar',
    4,
    true,
    NULL,
    1,
    false,
    NULL,
    NULL,
    NULL,
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 4
    );

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    5,
    '系统配置',
    NULL,
    NULL,
    NULL,
    'IconSettings',
    5,
    true,
    NULL,
    1,
    false,
    NULL,
    NULL,
    NULL,
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 5
    );

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    6,
    '知识库',
    NULL,
    NULL,
    NULL,
    'IconBrain',
    6,
    true,
    NULL,
    1,
    false,
    NULL,
    NULL,
    NULL,
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 6
    );

-- =====================
-- 2. 资产台账 子菜单
-- =====================
INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    10,
    '资产分类',
    2,
    '/categories',
    '/categories/page',
    NULL,
    1,
    true,
    'asset:category:list',
    2,
    false,
    NULL,
    NULL,
    NULL,
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 10
    );

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    11,
    '固定资产',
    2,
    '/hardware',
    '/hardware/page',
    NULL,
    2,
    true,
    'asset:hardware:list',
    2,
    false,
    NULL,
    NULL,
    NULL,
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 11
    );

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    12,
    '无形资产',
    2,
    '/software',
    '/software/page',
    NULL,
    3,
    true,
    'asset:software:list',
    2,
    false,
    NULL,
    NULL,
    NULL,
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 12
    );

-- =====================
-- 3. 流程管理 子菜单
-- =====================
INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    20,
    '领用审批',
    3,
    '/process/receive',
    '/process/receive/page',
    NULL,
    1,
    true,
    'process:approval:list',
    2,
    false,
    NULL,
    NULL,
    NULL,
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 20
    );

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    21,
    '归还确认',
    3,
    '/process/return',
    '/process/return/page',
    NULL,
    2,
    true,
    'process:return:list',
    2,
    false,
    NULL,
    NULL,
    NULL,
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 21
    );

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    22,
    '调拨流程',
    3,
    '/process/transfer',
    '/process/transfer/page',
    NULL,
    3,
    true,
    'process:transfer:list',
    2,
    false,
    NULL,
    NULL,
    NULL,
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 22
    );

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    23,
    '维修流程',
    3,
    '/process/maintenance',
    '/process/maintenance/page',
    NULL,
    4,
    true,
    'process:maintenance:list',
    2,
    false,
    NULL,
    NULL,
    NULL,
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 23
    );

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    24,
    '报废流程',
    3,
    '/process/scrap',
    '/process/scrap/page',
    NULL,
    5,
    true,
    'process:scrap:list',
    2,
    false,
    NULL,
    NULL,
    NULL,
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 24
    );

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    25,
    '所有流程',
    3,
    '/process/all',
    '/process/all/page',
    NULL,
    6,
    true,
    'process:all:list',
    2,
    false,
    NULL,
    NULL,
    NULL,
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 25
    );

-- =====================
-- 4. 统计分析 子菜单
-- =====================
INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    30,
    '资产统计',
    4,
    '/statistics/assets',
    '/statistics/assets/page',
    NULL,
    1,
    true,
    'statistics:assets:list',
    2,
    false,
    NULL,
    NULL,
    NULL,
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 30
    );

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    31,
    '部门分布',
    4,
    '/statistics/department',
    '/statistics/department/page',
    NULL,
    2,
    true,
    'statistics:department:list',
    2,
    false,
    NULL,
    NULL,
    NULL,
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 31
    );

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    32,
    '状态分析',
    4,
    '/statistics/status',
    '/statistics/status/page',
    NULL,
    3,
    true,
    'statistics:status:list',
    2,
    false,
    NULL,
    NULL,
    NULL,
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 32
    );

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    33,
    '维保统计',
    4,
    '/statistics/maintenance',
    '/statistics/maintenance/page',
    NULL,
    4,
    true,
    'statistics:maintenance:list',
    2,
    false,
    NULL,
    NULL,
    NULL,
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 33
    );

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    34,
    '授权统计',
    4,
    '/statistics/license',
    '/statistics/license/page',
    NULL,
    5,
    true,
    'statistics:license:list',
    2,
    false,
    NULL,
    NULL,
    NULL,
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 34
    );

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    35,
    '报表导出',
    4,
    '/statistics/export',
    '/statistics/export/page',
    NULL,
    6,
    true,
    'statistics:export:list',
    2,
    false,
    NULL,
    NULL,
    NULL,
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 35
    );

-- =====================
-- 5. 知识库 子菜单
-- =====================
INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    50,
    '知识库管理',
    6,
    '/knowledge',
    '/knowledge/page',
    NULL,
    1,
    true,
    'knowledge:list',
    2,
    false,
    NULL,
    NULL,
    NULL,
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 50
    );

-- =====================
-- 6. 知识库 子菜单（续）
-- =====================

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    52,
    '智能问答',
    6,
    '/chat',
    '/chat/page',
    NULL,
    3,
    true,
    'knowledge:chat',
    2,
    false,
    NULL,
    NULL,
    NULL,
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 52
    );

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    54,
    'LLM厂商管理',
    6,
    '/settings/llm',
    '/settings/llm/page',
    NULL,
    2,
    true,
    'knowledge:llm:list',
    2,
    false,
    NULL,
    NULL,
    NULL,
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 54
    );

-- =====================
-- AI 工作流目录及其子菜单
-- =====================
INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    56,
    'AI 工作流',
    6,
    NULL,
    NULL,
    'IconHierarchy',
    4,
    true,
    NULL,
    1,
    false,
    NULL,
    NULL,
    NULL,
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 56
    );

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    57,
    '工作流管理',
    56,
    '/knowledge/workflow',
    '/knowledge/workflow/page',
    NULL,
    1,
    true,
    'workflow:list',
    2,
    false,
    NULL,
    NULL,
    NULL,
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 57
    );

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    58,
    '新建工作流',
    56,
    '/knowledge/workflow/new',
    '/knowledge/workflow/new/page',
    NULL,
    2,
    true,
    'workflow:create',
    2,
    false,
    NULL,
    NULL,
    NULL,
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 58
    );

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    59,
    '执行历史',
    56,
    '/knowledge/workflow/runs',
    '/knowledge/workflow/runs/page',
    NULL,
    3,
    true,
    'workflow:history',
    2,
    false,
    NULL,
    NULL,
    NULL,
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 59
    );

-- =====================
-- 7. 系统配置 子菜单
-- =====================

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    41,
    '权限管理',
    5,
    '/settings/permissions',
    '/settings/permissions/page',
    NULL,
    2,
    true,
    'system:permission:list',
    2,
    false,
    NULL,
    NULL,
    NULL,
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 41
    );

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    42,
    '部门管理',
    5,
    '/settings/departments',
    '/settings/departments/page',
    NULL,
    2,
    true,
    'system:department:list',
    2,
    false,
    NULL,
    NULL,
    NULL,
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 42
    );

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    43,
    '用户管理',
    5,
    '/settings/users',
    '/settings/users/page',
    NULL,
    3,
    true,
    'system:user:list',
    2,
    false,
    NULL,
    NULL,
    NULL,
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 43
    );

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    45,
    '系统日志',
    5,
    '/settings/logs',
    '/settings/logs/page',
    NULL,
    4,
    true,
    'system:log:list',
    2,
    false,
    NULL,
    NULL,
    NULL,
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 45
    );

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    46,
    '组织结构管理',
    5,
    '/settings/tenants',
    '/settings/tenants/page',
    NULL,
    5,
    true,
    'system:tenant:list',
    2,
    false,
    NULL,
    NULL,
    NULL,
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 46
    );

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    47,
    '编号规则',
    5,
    '/settings/numbering',
    '/settings/numbering/page',
    NULL,
    6,
    true,
    'system:numbering:list',
    2,
    false,
    NULL,
    NULL,
    NULL,
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 47
    );

-- =====================
-- 6. 按钮级权限
-- =====================

-- 6.1 资产分类按钮
INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    100,
    '新增分类',
    10,
    NULL,
    NULL,
    NULL,
    1,
    true,
    'asset:category:add',
    3,
    false,
    'insert_category',
    'POST',
    '/api/categories',
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 100
    );

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    101,
    '编辑分类',
    10,
    NULL,
    NULL,
    NULL,
    2,
    true,
    'asset:category:edit',
    3,
    false,
    'update_category',
    'PUT',
    '/api/categories/{id}',
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 101
    );

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    102,
    '删除分类',
    10,
    NULL,
    NULL,
    NULL,
    3,
    true,
    'asset:category:delete',
    3,
    false,
    'delete_category',
    'DELETE',
    '/api/categories/{id}',
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 102
    );

-- 6.2 硬资产按钮
INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    110,
    '新增固定资产',
    11,
    NULL,
    NULL,
    NULL,
    1,
    true,
    'asset:hardware:add',
    3,
    false,
    'insert_hardware_asset',
    'POST',
    '/api/assets/hardware',
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 110
    );

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    111,
    '编辑固定资产',
    11,
    NULL,
    NULL,
    NULL,
    2,
    true,
    'asset:hardware:edit',
    3,
    false,
    'update_hardware_asset',
    'PUT',
    '/api/assets/hardware/{id}',
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 111
    );

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    112,
    '删除固定资产',
    11,
    NULL,
    NULL,
    NULL,
    3,
    true,
    'asset:hardware:delete',
    3,
    false,
    'delete_hardware_asset',
    'DELETE',
    '/api/assets/hardware/{id}',
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 112
    );

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    113,
    '导出固定资产',
    11,
    NULL,
    NULL,
    NULL,
    4,
    true,
    'asset:hardware:export',
    3,
    false,
    NULL,
    NULL,
    NULL,
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 113
    );

-- 6.3 软资产按钮
INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    120,
    '新增无形资产',
    12,
    NULL,
    NULL,
    NULL,
    1,
    true,
    'asset:software:add',
    3,
    false,
    'insert_intangible_asset',
    'POST',
    '/api/assets/intangible',
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 120
    );

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    121,
    '编辑无形资产',
    12,
    NULL,
    NULL,
    NULL,
    2,
    true,
    'asset:software:edit',
    3,
    false,
    'update_intangible_asset',
    'PUT',
    '/api/assets/intangible/{id}',
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 121
    );

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    122,
    '删除无形资产',
    12,
    NULL,
    NULL,
    NULL,
    3,
    true,
    'asset:software:delete',
    3,
    false,
    'delete_intangible_asset',
    'DELETE',
    '/api/assets/intangible/{id}',
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 122
    );

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    123,
    '导出无形资产',
    12,
    NULL,
    NULL,
    NULL,
    4,
    true,
    'asset:software:export',
    3,
    false,
    NULL,
    NULL,
    NULL,
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 123
    );

-- 6.4 流程管理按钮
INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    130,
    '新增领用',
    20,
    NULL,
    NULL,
    NULL,
    1,
    true,
    'process:receive:add',
    3,
    false,
    'insert_receive',
    'POST',
    '/api/process/receive',
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 130
    );

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    131,
    '审批领用',
    20,
    NULL,
    NULL,
    NULL,
    2,
    true,
    'process:receive:approve',
    3,
    false,
    'approve_receive',
    'PUT',
    '/api/process/receive/{id}/approve',
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 131
    );

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    132,
    '删除领用',
    20,
    NULL,
    NULL,
    NULL,
    3,
    true,
    'process:receive:delete',
    3,
    false,
    'delete_receive',
    'DELETE',
    '/api/process/receive/{id}',
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 132
    );

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    133,
    '新增归还',
    21,
    NULL,
    NULL,
    NULL,
    1,
    true,
    'process:return:add',
    3,
    false,
    'insert_return',
    'POST',
    '/api/process/return',
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 133
    );

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    134,
    '确认归还',
    21,
    NULL,
    NULL,
    NULL,
    2,
    true,
    'process:return:confirm',
    3,
    false,
    'confirm_return',
    'PUT',
    '/api/process/return/{id}/confirm',
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 134
    );

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    135,
    '删除归还',
    21,
    NULL,
    NULL,
    NULL,
    3,
    true,
    'process:return:delete',
    3,
    false,
    'delete_return',
    'DELETE',
    '/api/process/return/{id}',
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 135
    );

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    136,
    '新增调拨',
    22,
    NULL,
    NULL,
    NULL,
    1,
    true,
    'process:transfer:add',
    3,
    false,
    'insert_transfer',
    'POST',
    '/api/process/transfer',
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 136
    );

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    137,
    '审批调拨',
    22,
    NULL,
    NULL,
    NULL,
    2,
    true,
    'process:transfer:approve',
    3,
    false,
    'approve_transfer',
    'PUT',
    '/api/process/transfer/{id}/approve',
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 137
    );

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    138,
    '删除调拨',
    22,
    NULL,
    NULL,
    NULL,
    3,
    true,
    'process:transfer:delete',
    3,
    false,
    'delete_transfer',
    'DELETE',
    '/api/process/transfer/{id}',
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 138
    );

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    139,
    '新增维修',
    23,
    NULL,
    NULL,
    NULL,
    1,
    true,
    'process:repair:add',
    3,
    false,
    'insert_repair',
    'POST',
    '/api/process/repair',
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 139
    );

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    140,
    '维修完成',
    23,
    NULL,
    NULL,
    NULL,
    2,
    true,
    'process:repair:complete',
    3,
    false,
    'complete_repair',
    'PUT',
    '/api/process/repair/{id}/complete',
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 140
    );

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    141,
    '删除维修',
    23,
    NULL,
    NULL,
    NULL,
    3,
    true,
    'process:repair:delete',
    3,
    false,
    'delete_repair',
    'DELETE',
    '/api/process/repair/{id}',
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 141
    );

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    142,
    '新增报废',
    24,
    NULL,
    NULL,
    NULL,
    1,
    true,
    'process:scrap:add',
    3,
    false,
    'insert_scrap',
    'POST',
    '/api/process/scrap',
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 142
    );

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    143,
    '审批报废',
    24,
    NULL,
    NULL,
    NULL,
    2,
    true,
    'process:scrap:approve',
    3,
    false,
    'approve_scrap',
    'PUT',
    '/api/process/scrap/{id}/approve',
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 143
    );

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    144,
    '删除报废',
    24,
    NULL,
    NULL,
    NULL,
    3,
    true,
    'process:scrap:delete',
    3,
    false,
    'delete_scrap',
    'DELETE',
    '/api/process/scrap/{id}',
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 144
    );

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    145,
    '新增采购',
    25,
    NULL,
    NULL,
    NULL,
    1,
    true,
    'process:purchase:add',
    3,
    false,
    'insert_purchase',
    'POST',
    '/api/process/purchase',
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 145
    );

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    146,
    '审批采购',
    25,
    NULL,
    NULL,
    NULL,
    2,
    true,
    'process:purchase:approve',
    3,
    false,
    'approve_purchase',
    'PUT',
    '/api/process/purchase/{id}/approve',
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 146
    );

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    147,
    '删除采购',
    25,
    NULL,
    NULL,
    NULL,
    3,
    true,
    'process:purchase:delete',
    3,
    false,
    'delete_purchase',
    'DELETE',
    '/api/process/purchase/{id}',
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 147
    );

-- 6.5 系统配置按钮

-- 组织结构管理按钮
INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    148,
    '新增组织结构',
    46,
    NULL,
    NULL,
    NULL,
    1,
    true,
    'system:tenant:add',
    3,
    false,
    'insert_tenant',
    'POST',
    '/api/tenants',
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 148
    );

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    149,
    '编辑组织结构',
    46,
    NULL,
    NULL,
    NULL,
    2,
    true,
    'system:tenant:edit',
    3,
    false,
    'update_tenant',
    'PUT',
    '/api/tenants/{id}',
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 149
    );

INSERT INTO
    public.sys_menu (
        id,
        menu_name,
        parent_id,
        path,
        component,
        icon,
        order_num,
        visible,
        perms,
        menu_type,
        hidden_button,
        command_name,
        http_method,
        http_path,
        created_by,
        created_at,
        updated_by,
        updated_at,
        deleted
    )
SELECT
    150,
    '禁用组织结构',
    46,
    NULL,
    NULL,
    NULL,
    3,
    true,
    'system:tenant:delete',
    3,
    false,
    'delete_tenant',
    'DELETE',
    '/api/tenants/{id}',
    1,
    NOW(),
    NULL,
    NULL,
    0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_menu
        WHERE
            id = 150
    );

-- ==============================
-- 7. 默认角色
-- ==============================
INSERT INTO
    public.sys_role (
        id,
        role_key,
        role_name,
        description,
        is_super_admin,
        tenant_id,
        created_by,
        created_at,
        deleted
    )
SELECT 1, 'super_admin', '超级管理员', '超级管理员角色，拥有所有权限', true, NULL, 1, NOW(), 0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_role
        WHERE
            id = 1
    );

-- ==============================
-- 8. 默认角色菜单关联（super_admin 角色 → 所有菜单）
-- ==============================
-- 该语句依赖「所有菜单已插入」，因此移动到文件末尾执行：
-- 运维采集等菜单是后续追加在文件末尾的，若放在这里会漏授权
-- （表现为 sys_menu 75 条、sys_role_menu 只有 66 条）。
-- 见文件末尾「12. 默认角色菜单关联」。

-- ==============================
-- 9. 默认用户角色关联（admin 用户 → super_admin 角色）
-- ==============================
INSERT INTO
    public.sys_user_role (
        id,
        user_id,
        role_id,
        created_by,
        created_at,
        deleted
    )
SELECT 1, 1, 1, 1, NOW(), 0
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_user_role
        WHERE
            user_id = 1
            AND role_id = 1
    );

-- ==============================
-- 10. 默认用户组织关联（admin 用户 → 所有启用组织）
-- ==============================
INSERT INTO
    public.sys_user_tenant (
        id,
        user_id,
        tenant_id,
        created_by
    )
-- 同 sys_role_menu：主键从现有最大值续编，避免增量重跑时重复分配 2001
SELECT (
        SELECT COALESCE(MAX(id), 2000)
        FROM public.sys_user_tenant
    ) + row_number() OVER (
        ORDER BY t.id
    ), 1, t.id, 1
FROM public.sys_tenant t
WHERE
    t.enable = true
    AND NOT EXISTS (
        SELECT 1
        FROM public.sys_user_tenant ut
        WHERE
            ut.user_id = 1
            AND ut.tenant_id = t.id
    );
-- ==============================
-- 11. 运维采集模块菜单（目录 + 菜单 + 按钮）
-- 说明：不改 assets / asset_category，仅新增菜单与权限点
-- ==============================

INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 7, '运维采集', NULL, NULL, NULL, 'IconServer', 7, true, NULL, 1, false, NULL, NULL, NULL, 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 7);

INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 60, '连接管理', 7, '/ops/connections', '/ops/connections/page', 'IconServer', 1, true, 'ops:connection:list', 2, false, 'get_ops_connections', 'GET', '/api/ops/connections', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 60);

INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 61, '资源清单', 7, '/ops/resources', '/ops/resources/page', 'IconStack2', 2, true, 'ops:resource:list', 2, false, 'get_ops_links', 'GET', '/api/ops/links', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 61);

INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 160, '新增连接', 60, NULL, NULL, NULL, 1, true, 'ops:connection:create', 3, true, 'create_ops_connection', 'POST', '/api/ops/connections', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 160);
INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 161, '编辑连接', 60, NULL, NULL, NULL, 2, true, 'ops:connection:update', 3, true, 'update_ops_connection', 'PUT', '/api/ops/connections/{id}', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 161);
INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 162, '删除连接', 60, NULL, NULL, NULL, 3, true, 'ops:connection:delete', 3, true, 'delete_ops_connection', 'DELETE', '/api/ops/connections/{id}', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 162);
INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 163, '测试连接', 60, NULL, NULL, NULL, 4, true, 'ops:connection:test', 3, true, 'test_ops_connection', 'POST', '/api/ops/connections/{id}/test', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 163);
INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 164, '立即采集', 60, NULL, NULL, NULL, 5, true, 'ops:connection:collect', 3, true, 'collect_ops_resources', 'POST', '/api/ops/connections/{id}/collect', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 164);
INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 165, '绑定资产', 60, NULL, NULL, NULL, 6, true, 'ops:link:bind', 3, true, 'bind_ops_link', 'POST', '/api/ops/links/{linkId}/bind', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 165);

-- ==============================
-- 11.1 运维终端（SSH）菜单（菜单 + 按钮）
-- 说明：与运维采集共用目录 7；按钮行的 command_name / http_method / http_path
--       必须与 §5.1 逐字一致，否则 authz 启动自检会把它们算成「code-only 路由」。
-- ==============================
INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 62, 'SSH 终端', 7, '/ops/terminal', '/ops/terminal/page', 'IconTerminal2', 3, true, 'ssh:target:list', 2, false, 'get_ssh_targets', 'GET', '/api/ops/ssh/targets', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 62);

INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 166, '新增主机', 62, NULL, NULL, NULL, 1, true, 'ssh:target:create', 3, true, 'create_ssh_target', 'POST', '/api/ops/ssh/targets', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 166);
INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 167, '编辑主机', 62, NULL, NULL, NULL, 2, true, 'ssh:target:update', 3, true, 'update_ssh_target', 'PUT', '/api/ops/ssh/targets/{id}', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 167);
INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 168, '删除主机', 62, NULL, NULL, NULL, 3, true, 'ssh:target:delete', 3, true, 'delete_ssh_target', 'DELETE', '/api/ops/ssh/targets/{id}', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 168);
INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 169, '测试主机', 62, NULL, NULL, NULL, 4, true, 'ssh:target:test', 3, true, 'probe_ssh_target', 'POST', '/api/ops/ssh/targets/{id}/probe', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 169);
INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 170, '关闭会话', 62, NULL, NULL, NULL, 5, true, 'ssh:session:close', 3, true, 'close_ssh_session', 'DELETE', '/api/ops/ssh/sessions/{sessionId}', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 170);
INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 171, '会话接入(WS)', 62, NULL, NULL, NULL, 6, true, 'ssh:session:attach', 3, true, 'attach_ssh_session', 'GET', '/api/ops/ssh/sessions/{sessionId}/ws', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 171);
INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 172, '查看会话', 62, NULL, NULL, NULL, 7, true, 'ssh:session:list', 3, true, 'get_ssh_sessions', 'GET', '/api/ops/ssh/sessions', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 172);
INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 173, '打开会话', 62, NULL, NULL, NULL, 8, true, 'ssh:session:open', 3, true, 'open_ssh_session', 'POST', '/api/ops/ssh/sessions', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 173);

-- 权限点改名（一次性修正）：SSH 权限点曾是 4 段 `ops:ssh:*`，不符合
-- 「模块:资源[:动作]」的 2–3 段约定（authz 自检用例会判非法），现统一为 `ssh:*`。
-- 存量库的菜单/按钮行已存在、上面的 INSERT 不会覆盖，所以这里就地改写；
-- 全部迁完后本语句可删除（第二次执行起是无害的空更新）。
UPDATE public.sys_menu
   SET perms = replace(perms, 'ops:ssh:', 'ssh:'),
       updated_at = NOW()
 WHERE perms LIKE 'ops:ssh:%';

-- 菜单 62 的权限点语义调整：从「打开会话」改为「主机列表」（对齐菜单 60/61 的
-- list 口径），会话相关权限由按钮 172（会话列表）/ 173（打开会话）承载。
-- 仅修正仍是旧值 'ssh:session:open' 的存量行，已被运维调整过的不动。
UPDATE public.sys_menu
   SET perms = 'ssh:target:list',
       command_name = 'get_ssh_targets',
       http_method = 'GET',
       http_path = '/api/ops/ssh/targets',
       updated_at = NOW()
 WHERE id = 62
   AND perms = 'ssh:session:open';

-- ==============================
-- 11.2 容器运维（日志 / 性能 / 终端）菜单与按钮
-- 必须位于「12. 默认角色菜单关联」之前，否则 role_id=1 不会自动获得菜单 63。
-- ==============================
INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 63, '容器运维', 7, '/ops/containers', '/ops/containers/page', 'IconBox', 4, true, 'ops:resource:list', 2, false, 'get_ops_links', 'GET', '/api/ops/links', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 63);

INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 174, '查看容器日志', 63, NULL, NULL, NULL, 1, true, 'ops:container:logs', 3, true, 'get_ops_container_logs', 'GET', '/api/ops/connections/{connectionId}/containers/{container}/logs', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 174);

INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 175, '查看容器性能', 63, NULL, NULL, NULL, 2, true, 'ops:container:stats', 3, true, 'get_ops_container_stats', 'GET', '/api/ops/connections/{connectionId}/containers/{container}/stats', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 175);

INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 176, '查看 Pod 日志', 63, NULL, NULL, NULL, 3, true, 'ops:pod:logs', 3, true, 'get_ops_pod_logs', 'GET', '/api/ops/connections/{connectionId}/namespaces/{namespace}/pods/{pod}/logs', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 176);

INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 177, '查看 Pod 指标', 63, NULL, NULL, NULL, 4, true, 'ops:pod:metrics', 3, true, 'get_ops_pod_metrics', 'GET', '/api/ops/connections/{connectionId}/namespaces/{namespace}/pods/{pod}/metrics', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 177);

INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 178, '打开容器终端', 63, NULL, NULL, NULL, 5, true, 'ops:terminal:exec', 3, true, 'open_ops_terminal_session', 'POST', '/api/ops/terminal/sessions', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 178);

INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 179, '关闭容器终端', 63, NULL, NULL, NULL, 6, true, 'ops:terminal:exec', 3, true, 'close_ops_terminal_session', 'DELETE', '/api/ops/terminal/sessions/{sessionId}', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 179);

INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 180, '终端接入(WS)', 63, NULL, NULL, NULL, 7, true, 'ops:terminal:exec', 3, true, 'attach_ops_terminal_session', 'GET', '/api/ops/terminal/sessions/{sessionId}/ws', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 180);

-- ==============================
-- 11.3 运维终端：SSH 主机监控（内存 / 磁盘 / 系统 / 进程 + 趋势）
-- 菜单 64 不承载 http 映射（避免与 SSH 主机列表 /api/ops/ssh/targets 冲突），
-- 3 条监控接口由按钮 181-183 承载，且与 authz::ROUTE_PERMS 逐字一致。
-- 必须位于「12. 默认角色菜单关联」之前，否则 role_id=1 不会自动获得菜单 64。
-- ==============================
INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 64, '主机监控', 7, '/ops/monitor', '/ops/monitor/page', 'IconActivity', 5, true, 'ssh:monitor:view', 2, false, NULL, NULL, NULL, 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 64);

INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 181, '查看监控', 64, NULL, NULL, NULL, 1, true, 'ssh:monitor:view', 3, true, 'get_ssh_monitor_overview', 'GET', '/api/ops/ssh/targets/{id}/monitor', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 181);

INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 182, '查看趋势', 64, NULL, NULL, NULL, 2, true, 'ssh:monitor:view', 3, true, 'get_ssh_monitor_history', 'GET', '/api/ops/ssh/targets/{id}/monitor/history', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 182);

INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 183, '立即采集', 64, NULL, NULL, NULL, 3, true, 'ssh:monitor:collect', 3, true, 'collect_ssh_monitor_now', 'POST', '/api/ops/ssh/targets/{id}/monitor/collect', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 183);

INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 184, '强制结束进程', 64, NULL, NULL, NULL, 4, true, 'ssh:process:kill', 3, true, 'kill_ssh_process', 'POST', '/api/ops/ssh/targets/{id}/processes/{pid}/kill', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 184);

-- ==============================
-- 11.4 运维终端：SFTP 文件传输（浏览 / 上传 / 下载 / 管理 + 操作审计）
-- 菜单 65 承载 `ssh:sftp:list`（与菜单 62 的 list 口径一致），
-- 5 个权限点 ssh:sftp:{list,write,delete,upload,download} 由菜单 + 按钮 185-192 承载，
-- 且与 authz::ROUTE_PERMS / httpAdapter 的 COMMAND_ROUTE_MAP 逐字一致。
-- 注意：下载流 GET .../files/download 不建按钮行（票据鉴权、公开路由），
--       其权限由 191 号 `create_sftp_download_ticket` 承载。
-- 必须位于「12. 默认角色菜单关联」之前，否则 role_id=1 不会自动获得菜单 65。
-- ==============================
INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 65, 'SFTP 文件', 7, '/ops/sftp', '/ops/sftp/page', 'IconFolder', 6, true, 'ssh:sftp:list', 2, false, 'get_sftp_files', 'GET', '/api/ops/ssh/targets/{id}/files', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 65);

INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 185, '浏览目录', 65, NULL, NULL, NULL, 1, true, 'ssh:sftp:list', 3, true, 'get_sftp_files', 'GET', '/api/ops/ssh/targets/{id}/files', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 185);

INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 186, '文件属性', 65, NULL, NULL, NULL, 2, true, 'ssh:sftp:list', 3, true, 'get_sftp_file_stat', 'GET', '/api/ops/ssh/targets/{id}/files/stat', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 186);

INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 187, '新建目录', 65, NULL, NULL, NULL, 3, true, 'ssh:sftp:write', 3, true, 'create_sftp_dir', 'POST', '/api/ops/ssh/targets/{id}/files/dirs', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 187);

INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 188, '重命名', 65, NULL, NULL, NULL, 4, true, 'ssh:sftp:write', 3, true, 'rename_sftp_file', 'POST', '/api/ops/ssh/targets/{id}/files/rename', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 188);

INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 189, '删除文件', 65, NULL, NULL, NULL, 5, true, 'ssh:sftp:delete', 3, true, 'delete_sftp_files', 'POST', '/api/ops/ssh/targets/{id}/files/delete', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 189);

INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 190, '上传文件', 65, NULL, NULL, NULL, 6, true, 'ssh:sftp:upload', 3, true, 'upload_sftp_file', 'POST', '/api/ops/ssh/targets/{id}/files/upload', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 190);

INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 191, '下载文件', 65, NULL, NULL, NULL, 7, true, 'ssh:sftp:download', 3, true, 'create_sftp_download_ticket', 'POST', '/api/ops/ssh/targets/{id}/files/download-ticket', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 191);

INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 192, '文件操作记录', 65, NULL, NULL, NULL, 8, true, 'ssh:sftp:list', 3, true, 'get_sftp_file_ops', 'GET', '/api/ops/ssh/file-ops', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 192);


-- ==============================
-- 11.5 图形远程桌面（VNC / RDP）菜单（菜单 + 按钮）
-- 说明：与运维采集 / SSH 终端共用目录 7；按钮行的 command_name / http_method / http_path
--       必须与方案 §5.1 逐字一致，否则 authz 启动自检会把它们算成「code-only 路由」。
-- ==============================
INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 66, '远程桌面', 7, '/ops/desktop', '/ops/desktop/page', 'IconDeviceDesktop', 7, true, 'desktop:target:list', 2, false, 'get_desktop_targets', 'GET', '/api/ops/desktop/targets', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 66);

INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 193, '新增桌面目标', 66, NULL, NULL, NULL, 1, true, 'desktop:target:create', 3, true, 'create_desktop_target', 'POST', '/api/ops/desktop/targets', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 193);

INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 194, '编辑桌面目标', 66, NULL, NULL, NULL, 2, true, 'desktop:target:update', 3, true, 'update_desktop_target', 'PUT', '/api/ops/desktop/targets/{id}', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 194);

INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 195, '删除桌面目标', 66, NULL, NULL, NULL, 3, true, 'desktop:target:delete', 3, true, 'delete_desktop_target', 'DELETE', '/api/ops/desktop/targets/{id}', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 195);

INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 196, '测试连通性', 66, NULL, NULL, NULL, 4, true, 'desktop:target:test', 3, true, 'probe_desktop_target', 'POST', '/api/ops/desktop/targets/{id}/probe', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 196);

INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 197, '打开桌面会话', 66, NULL, NULL, NULL, 5, true, 'desktop:session:open', 3, true, 'open_desktop_session', 'POST', '/api/ops/desktop/sessions', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 197);

INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 198, '桌面接入(WS)', 66, NULL, NULL, NULL, 6, true, 'desktop:session:attach', 3, true, 'attach_desktop_session', 'GET', '/api/ops/desktop/sessions/{sessionId}/ws', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 198);


-- ==============================
-- 12. 默认角色菜单关联（super_admin 角色 → 所有菜单）
-- ==============================
-- 必须放在**所有** sys_menu INSERT 之后执行，否则后续追加的菜单
-- （如运维采集 7/60/61/160-165）不会被授权，超级管理员看不到这些菜单。
--
-- 主键必须从当前最大 id 续编，不能直接用 row_number() + 1000：
-- 窗口函数在 WHERE 之后求值，只对「尚未授权」的菜单重新从 1 编号，
-- 老库增量重跑时会把 1001 等已存在的 id 再分配一次，触发
-- duplicate key value violates unique constraint "sys_role_menu_pkey"。
INSERT INTO
    public.sys_role_menu (
        id,
        role_id,
        menu_id,
        created_by,
        created_at,
        deleted
    )
SELECT (
        SELECT COALESCE(MAX(id), 1000)
        FROM public.sys_role_menu
    ) + row_number() OVER (
        ORDER BY m.id
    ), 1, m.id, 1, NOW(), 0
FROM public.sys_menu m
WHERE
    NOT EXISTS (
        SELECT 1
        FROM public.sys_role_menu rm
        WHERE
            rm.role_id = 1
            AND rm.menu_id = m.id
    );

-- ==============================
-- 任务中心（异步解析任务，apalis 队列）
-- 页面 + 权限点；超级管理员立即可见，普通角色需在「设置 → 权限」里勾选
-- ==============================
INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 240, '任务中心', 6, '/tasks', '/tasks/page', 'IconListCheck', 9, true, NULL, 2, false, NULL, NULL, NULL, 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 240);

INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 241, '发起解析任务', 6, NULL, NULL, NULL, 20, true, 'knowledge:edit', 3, true, NULL, 'POST', '/api/tasks/parse', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 241);

INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 242, '任务列表', 6, NULL, NULL, NULL, 21, true, 'knowledge:list', 3, true, NULL, 'GET', '/api/tasks', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 242);

INSERT INTO public.sys_menu (id, menu_name, parent_id, path, component, icon, order_num, visible, perms, menu_type, hidden_button, command_name, http_method, http_path, created_by, created_at, updated_by, updated_at, deleted)
SELECT 243, '任务进度查询', 6, NULL, NULL, NULL, 22, true, 'knowledge:list', 3, true, NULL, 'GET', '/api/tasks/{taskId}', 1, NOW(), NULL, NULL, 0
WHERE NOT EXISTS (SELECT 1 FROM public.sys_menu WHERE id = 243);

-- ==============================
-- 任务中心菜单分配给「所有已有角色」（幂等）
-- 新菜单默认不属于任何角色，非超管用户会看不到；这里一次性补齐。
-- 真正的操作权限仍由 perms（knowledge:list / knowledge:edit）+ authz 中间件控制。
-- ==============================
INSERT INTO public.sys_role_menu (id, role_id, menu_id, created_by, created_at, deleted)
SELECT (
        SELECT COALESCE(MAX(id), 1000)
        FROM public.sys_role_menu
    ) + row_number() OVER (ORDER BY r.id, m.id),
    r.id, m.id, 1, NOW(), 0
FROM public.sys_role r
CROSS JOIN public.sys_menu m
WHERE m.id IN (240, 241, 242, 243)
  AND NOT EXISTS (
      SELECT 1
      FROM public.sys_role_menu rm
      WHERE rm.role_id = r.id
        AND rm.menu_id = m.id
        AND (rm.deleted IS NULL OR rm.deleted = 0)
  );

