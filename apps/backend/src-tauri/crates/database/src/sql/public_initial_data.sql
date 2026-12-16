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
    7,
    '运维采集',
    NULL,
    NULL,
    NULL,
    'IconServer',
    7,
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
            id = 7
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
    60,
    '连接管理',
    7,
    '/ops/connections',
    '/ops/connections/page',
    'IconServer',
    1,
    true,
    'ops:connection:list',
    2,
    false,
    'get_ops_connections',
    'GET',
    '/api/ops/connections',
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
            id = 60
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
    61,
    '资源清单',
    7,
    '/ops/resources',
    '/ops/resources/page',
    'IconStack2',
    2,
    true,
    'ops:resource:list',
    2,
    false,
    'get_ops_links',
    'GET',
    '/api/ops/links',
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
            id = 61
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
    160,
    '新增连接',
    60,
    NULL,
    NULL,
    NULL,
    1,
    true,
    'ops:connection:create',
    3,
    true,
    'create_ops_connection',
    'POST',
    '/api/ops/connections',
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
            id = 160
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
    161,
    '编辑连接',
    60,
    NULL,
    NULL,
    NULL,
    2,
    true,
    'ops:connection:update',
    3,
    true,
    'update_ops_connection',
    'PUT',
    '/api/ops/connections/{id}',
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
            id = 161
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
    162,
    '删除连接',
    60,
    NULL,
    NULL,
    NULL,
    3,
    true,
    'ops:connection:delete',
    3,
    true,
    'delete_ops_connection',
    'DELETE',
    '/api/ops/connections/{id}',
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
            id = 162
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
    163,
    '测试连接',
    60,
    NULL,
    NULL,
    NULL,
    4,
    true,
    'ops:connection:test',
    3,
    true,
    'test_ops_connection',
    'POST',
    '/api/ops/connections/{id}/test',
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
            id = 163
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
    164,
    '立即采集',
    60,
    NULL,
    NULL,
    NULL,
    5,
    true,
    'ops:connection:collect',
    3,
    true,
    'collect_ops_resources',
    'POST',
    '/api/ops/connections/{id}/collect',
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
            id = 164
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
    165,
    '绑定资产',
    60,
    NULL,
    NULL,
    NULL,
    6,
    true,
    'ops:link:bind',
    3,
    true,
    'bind_ops_link',
    'POST',
    '/api/ops/links/{linkId}/bind',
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
            id = 165
    );

-- ==============================
-- 11.1 运维终端（SSH）菜单（菜单 + 按钮）
-- 说明：与运维采集共用目录 7；按钮行的 command_name / http_method / http_path
--       必须与 §5.1 逐字一致，否则 authz 启动自检会把它们算成「code-only 路由」。
-- ==============================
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
    62,
    'SSH 终端',
    7,
    '/ops/terminal',
    '/ops/terminal/page',
    'IconTerminal2',
    3,
    true,
    'ssh:target:list',
    2,
    false,
    'get_ssh_targets',
    'GET',
    '/api/ops/ssh/targets',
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
            id = 62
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
    166,
    '新增主机',
    62,
    NULL,
    NULL,
    NULL,
    1,
    true,
    'ssh:target:create',
    3,
    true,
    'create_ssh_target',
    'POST',
    '/api/ops/ssh/targets',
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
            id = 166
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
    167,
    '编辑主机',
    62,
    NULL,
    NULL,
    NULL,
    2,
    true,
    'ssh:target:update',
    3,
    true,
    'update_ssh_target',
    'PUT',
    '/api/ops/ssh/targets/{id}',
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
            id = 167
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
    168,
    '删除主机',
    62,
    NULL,
    NULL,
    NULL,
    3,
    true,
    'ssh:target:delete',
    3,
    true,
    'delete_ssh_target',
    'DELETE',
    '/api/ops/ssh/targets/{id}',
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
            id = 168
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
    169,
    '测试主机',
    62,
    NULL,
    NULL,
    NULL,
    4,
    true,
    'ssh:target:test',
    3,
    true,
    'probe_ssh_target',
    'POST',
    '/api/ops/ssh/targets/{id}/probe',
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
            id = 169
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
    170,
    '关闭会话',
    62,
    NULL,
    NULL,
    NULL,
    5,
    true,
    'ssh:session:close',
    3,
    true,
    'close_ssh_session',
    'DELETE',
    '/api/ops/ssh/sessions/{sessionId}',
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
            id = 170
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
    171,
    '会话接入(WS)',
    62,
    NULL,
    NULL,
    NULL,
    6,
    true,
    'ssh:session:attach',
    3,
    true,
    'attach_ssh_session',
    'GET',
    '/api/ops/ssh/sessions/{sessionId}/ws',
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
            id = 171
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
    172,
    '查看会话',
    62,
    NULL,
    NULL,
    NULL,
    7,
    true,
    'ssh:session:list',
    3,
    true,
    'get_ssh_sessions',
    'GET',
    '/api/ops/ssh/sessions',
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
            id = 172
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
    173,
    '打开会话',
    62,
    NULL,
    NULL,
    NULL,
    8,
    true,
    'ssh:session:open',
    3,
    true,
    'open_ssh_session',
    'POST',
    '/api/ops/ssh/sessions',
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
            id = 173
    );

-- 权限点改名（一次性修正）：SSH 权限点曾是 4 段 `ops:ssh:*`，不符合
-- 「模块:资源[:动作]」的 2–3 段约定（authz 自检用例会判非法），现统一为 `ssh:*`。
-- 存量库的菜单/按钮行已存在、上面的 INSERT 不会覆盖，所以这里就地改写；
-- 全部迁完后本语句可删除（第二次执行起是无害的空更新）。
UPDATE public.sys_menu
SET
    perms =
replace (perms, 'ops:ssh:', 'ssh:'),
    updated_at = NOW()
WHERE
    perms LIKE 'ops:ssh:%';

-- 菜单 62 的权限点语义调整：从「打开会话」改为「主机列表」（对齐菜单 60/61 的
-- list 口径），会话相关权限由按钮 172（会话列表）/ 173（打开会话）承载。
-- 仅修正仍是旧值 'ssh:session:open' 的存量行，已被运维调整过的不动。
UPDATE public.sys_menu
SET
    perms = 'ssh:target:list',
    command_name = 'get_ssh_targets',
    http_method = 'GET',
    http_path = '/api/ops/ssh/targets',
    updated_at = NOW()
WHERE
    id = 62
    AND perms = 'ssh:session:open';

-- ==============================
-- 11.2 容器运维（日志 / 性能 / 终端）菜单与按钮
-- 必须位于「12. 默认角色菜单关联」之前，否则 role_id=1 不会自动获得菜单 63。
-- ==============================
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
    63,
    '容器运维',
    7,
    '/ops/containers',
    '/ops/containers/page',
    'IconBox',
    4,
    true,
    'ops:resource:list',
    2,
    false,
    'get_ops_links',
    'GET',
    '/api/ops/links',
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
            id = 63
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
    174,
    '查看容器日志',
    63,
    NULL,
    NULL,
    NULL,
    1,
    true,
    'ops:container:logs',
    3,
    true,
    'get_ops_container_logs',
    'GET',
    '/api/ops/connections/{connectionId}/containers/{container}/logs',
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
            id = 174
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
    175,
    '查看容器性能',
    63,
    NULL,
    NULL,
    NULL,
    2,
    true,
    'ops:container:stats',
    3,
    true,
    'get_ops_container_stats',
    'GET',
    '/api/ops/connections/{connectionId}/containers/{container}/stats',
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
            id = 175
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
    176,
    '查看 Pod 日志',
    63,
    NULL,
    NULL,
    NULL,
    3,
    true,
    'ops:pod:logs',
    3,
    true,
    'get_ops_pod_logs',
    'GET',
    '/api/ops/connections/{connectionId}/namespaces/{namespace}/pods/{pod}/logs',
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
            id = 176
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
    177,
    '查看 Pod 指标',
    63,
    NULL,
    NULL,
    NULL,
    4,
    true,
    'ops:pod:metrics',
    3,
    true,
    'get_ops_pod_metrics',
    'GET',
    '/api/ops/connections/{connectionId}/namespaces/{namespace}/pods/{pod}/metrics',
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
            id = 177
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
    178,
    '打开容器终端',
    63,
    NULL,
    NULL,
    NULL,
    5,
    true,
    'ops:terminal:exec',
    3,
    true,
    'open_ops_terminal_session',
    'POST',
    '/api/ops/terminal/sessions',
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
            id = 178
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
    179,
    '关闭容器终端',
    63,
    NULL,
    NULL,
    NULL,
    6,
    true,
    'ops:terminal:exec',
    3,
    true,
    'close_ops_terminal_session',
    'DELETE',
    '/api/ops/terminal/sessions/{sessionId}',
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
            id = 179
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
    180,
    '终端接入(WS)',
    63,
    NULL,
    NULL,
    NULL,
    7,
    true,
    'ops:terminal:exec',
    3,
    true,
    'attach_ops_terminal_session',
    'GET',
    '/api/ops/terminal/sessions/{sessionId}/ws',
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
            id = 180
    );

-- ==============================
-- 11.3 运维终端：SSH 主机监控（内存 / 磁盘 / 系统 / 进程 + 趋势）
-- 菜单 64 不承载 http 映射（避免与 SSH 主机列表 /api/ops/ssh/targets 冲突），
-- 3 条监控接口由按钮 181-183 承载，且与 authz::ROUTE_PERMS 逐字一致。
-- 必须位于「12. 默认角色菜单关联」之前，否则 role_id=1 不会自动获得菜单 64。
-- ==============================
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
    64,
    '主机监控',
    7,
    '/ops/monitor',
    '/ops/monitor/page',
    'IconActivity',
    5,
    true,
    'ssh:monitor:view',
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
            id = 64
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
    181,
    '查看监控',
    64,
    NULL,
    NULL,
    NULL,
    1,
    true,
    'ssh:monitor:view',
    3,
    true,
    'get_ssh_monitor_overview',
    'GET',
    '/api/ops/ssh/targets/{id}/monitor',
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
            id = 181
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
    182,
    '查看趋势',
    64,
    NULL,
    NULL,
    NULL,
    2,
    true,
    'ssh:monitor:view',
    3,
    true,
    'get_ssh_monitor_history',
    'GET',
    '/api/ops/ssh/targets/{id}/monitor/history',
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
            id = 182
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
    183,
    '立即采集',
    64,
    NULL,
    NULL,
    NULL,
    3,
    true,
    'ssh:monitor:collect',
    3,
    true,
    'collect_ssh_monitor_now',
    'POST',
    '/api/ops/ssh/targets/{id}/monitor/collect',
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
            id = 183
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
    184,
    '强制结束进程',
    64,
    NULL,
    NULL,
    NULL,
    4,
    true,
    'ssh:process:kill',
    3,
    true,
    'kill_ssh_process',
    'POST',
    '/api/ops/ssh/targets/{id}/processes/{pid}/kill',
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
            id = 184
    );

-- ==============================
-- 11.4 运维终端：SFTP 文件传输（浏览 / 上传 / 下载 / 管理 + 操作审计）
-- 菜单 65 承载 `ssh:sftp:list`（与菜单 62 的 list 口径一致），
-- 5 个权限点 ssh:sftp:{list,write,delete,upload,download} 由菜单 + 按钮 185-192 承载，
-- 且与 authz::ROUTE_PERMS / httpAdapter 的 COMMAND_ROUTE_MAP 逐字一致。
-- 注意：下载流 GET .../files/download 不建按钮行（票据鉴权、公开路由），
--       其权限由 191 号 `create_sftp_download_ticket` 承载。
-- 必须位于「12. 默认角色菜单关联」之前，否则 role_id=1 不会自动获得菜单 65。
-- ==============================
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
    65,
    'SFTP 文件',
    7,
    '/ops/sftp',
    '/ops/sftp/page',
    'IconFolder',
    6,
    true,
    'ssh:sftp:list',
    2,
    false,
    'get_sftp_files',
    'GET',
    '/api/ops/ssh/targets/{id}/files',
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
            id = 65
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
    185,
    '浏览目录',
    65,
    NULL,
    NULL,
    NULL,
    1,
    true,
    'ssh:sftp:list',
    3,
    true,
    'get_sftp_files',
    'GET',
    '/api/ops/ssh/targets/{id}/files',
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
            id = 185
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
    186,
    '文件属性',
    65,
    NULL,
    NULL,
    NULL,
    2,
    true,
    'ssh:sftp:list',
    3,
    true,
    'get_sftp_file_stat',
    'GET',
    '/api/ops/ssh/targets/{id}/files/stat',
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
            id = 186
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
    187,
    '新建目录',
    65,
    NULL,
    NULL,
    NULL,
    3,
    true,
    'ssh:sftp:write',
    3,
    true,
    'create_sftp_dir',
    'POST',
    '/api/ops/ssh/targets/{id}/files/dirs',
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
            id = 187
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
    188,
    '重命名',
    65,
    NULL,
    NULL,
    NULL,
    4,
    true,
    'ssh:sftp:write',
    3,
    true,
    'rename_sftp_file',
    'POST',
    '/api/ops/ssh/targets/{id}/files/rename',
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
            id = 188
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
    189,
    '删除文件',
    65,
    NULL,
    NULL,
    NULL,
    5,
    true,
    'ssh:sftp:delete',
    3,
    true,
    'delete_sftp_files',
    'POST',
    '/api/ops/ssh/targets/{id}/files/delete',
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
            id = 189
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
    190,
    '上传文件',
    65,
    NULL,
    NULL,
    NULL,
    6,
    true,
    'ssh:sftp:upload',
    3,
    true,
    'upload_sftp_file',
    'POST',
    '/api/ops/ssh/targets/{id}/files/upload',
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
            id = 190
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
    191,
    '下载文件',
    65,
    NULL,
    NULL,
    NULL,
    7,
    true,
    'ssh:sftp:download',
    3,
    true,
    'create_sftp_download_ticket',
    'POST',
    '/api/ops/ssh/targets/{id}/files/download-ticket',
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
            id = 191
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
    192,
    '文件操作记录',
    65,
    NULL,
    NULL,
    NULL,
    8,
    true,
    'ssh:sftp:list',
    3,
    true,
    'get_sftp_file_ops',
    'GET',
    '/api/ops/ssh/file-ops',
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
            id = 192
    );

-- ==============================
-- 11.5 图形远程桌面（VNC / RDP）菜单（菜单 + 按钮）
-- 说明：与运维采集 / SSH 终端共用目录 7；按钮行的 command_name / http_method / http_path
--       必须与方案 §5.1 逐字一致，否则 authz 启动自检会把它们算成「code-only 路由」。
-- ==============================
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
    66,
    '远程桌面',
    7,
    '/ops/desktop',
    '/ops/desktop/page',
    'IconDeviceDesktop',
    7,
    true,
    'desktop:target:list',
    2,
    false,
    'get_desktop_targets',
    'GET',
    '/api/ops/desktop/targets',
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
            id = 66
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
    193,
    '新增桌面目标',
    66,
    NULL,
    NULL,
    NULL,
    1,
    true,
    'desktop:target:create',
    3,
    true,
    'create_desktop_target',
    'POST',
    '/api/ops/desktop/targets',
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
            id = 193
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
    194,
    '编辑桌面目标',
    66,
    NULL,
    NULL,
    NULL,
    2,
    true,
    'desktop:target:update',
    3,
    true,
    'update_desktop_target',
    'PUT',
    '/api/ops/desktop/targets/{id}',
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
            id = 194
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
    195,
    '删除桌面目标',
    66,
    NULL,
    NULL,
    NULL,
    3,
    true,
    'desktop:target:delete',
    3,
    true,
    'delete_desktop_target',
    'DELETE',
    '/api/ops/desktop/targets/{id}',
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
            id = 195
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
    196,
    '测试连通性',
    66,
    NULL,
    NULL,
    NULL,
    4,
    true,
    'desktop:target:test',
    3,
    true,
    'probe_desktop_target',
    'POST',
    '/api/ops/desktop/targets/{id}/probe',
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
            id = 196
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
    197,
    '打开桌面会话',
    66,
    NULL,
    NULL,
    NULL,
    5,
    true,
    'desktop:session:open',
    3,
    true,
    'open_desktop_session',
    'POST',
    '/api/ops/desktop/sessions',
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
            id = 197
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
    198,
    '桌面接入(WS)',
    66,
    NULL,
    NULL,
    NULL,
    6,
    true,
    'desktop:session:attach',
    3,
    true,
    'attach_desktop_session',
    'GET',
    '/api/ops/desktop/sessions/{sessionId}/ws',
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
            id = 198
    );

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
    240,
    '任务中心',
    6,
    '/tasks',
    '/tasks/page',
    'IconListCheck',
    9,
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
            id = 240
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
    241,
    '发起解析任务',
    6,
    NULL,
    NULL,
    NULL,
    20,
    true,
    'knowledge:edit',
    3,
    true,
    NULL,
    'POST',
    '/api/tasks/parse',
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
            id = 241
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
    242,
    '任务列表',
    6,
    NULL,
    NULL,
    NULL,
    21,
    true,
    'knowledge:list',
    3,
    true,
    NULL,
    'GET',
    '/api/tasks',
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
            id = 242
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
    243,
    '任务进度查询',
    6,
    NULL,
    NULL,
    NULL,
    22,
    true,
    'knowledge:list',
    3,
    true,
    NULL,
    'GET',
    '/api/tasks/{taskId}',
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
            id = 243
    );

-- ==============================
-- 任务中心菜单分配给「所有已有角色」（幂等）
-- 新菜单默认不属于任何角色，非超管用户会看不到；这里一次性补齐。
-- 真正的操作权限仍由 perms（knowledge:list / knowledge:edit）+ authz 中间件控制。
-- ==============================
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
        ORDER BY r.id, m.id
    ), r.id, m.id, 1, NOW(), 0
FROM public.sys_role r
    CROSS JOIN public.sys_menu m
WHERE
    m.id IN (240, 241, 242, 243)
    AND NOT EXISTS (
        SELECT 1
        FROM public.sys_role_menu rm
        WHERE
            rm.role_id = r.id
            AND rm.menu_id = m.id
            AND (
                rm.deleted IS NULL
                OR rm.deleted = 0
            )
    );

-- ==============================
-- 用户管理按钮（309–312）同样分配给「所有已有角色」（幂等）
-- 说明：240–243 归还任务中心后，原「新增用户 / 编辑用户 / 删除用户 / 重置密码」
--       迁到 309–312（见 public_migration.sql），这里补上角色授权，
--       否则非超管角色看不到这些按钮。
-- ==============================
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
        ORDER BY r.id, m.id
    ), r.id, m.id, 1, NOW(), 0
FROM public.sys_role r
    CROSS JOIN public.sys_menu m
WHERE
    m.id IN (309, 310, 311, 312)
    AND NOT EXISTS (
        SELECT 1
        FROM public.sys_role_menu rm
        WHERE
            rm.role_id = r.id
            AND rm.menu_id = m.id
            AND (
                rm.deleted IS NULL
                OR rm.deleted = 0
            )
    );

-- ==============================
-- 【全量基线补齐 · 2026-12-09】以下为原 public_migration.sql 中的菜单/权限点种子，
-- 并入本文件后，新库只跑 public_initial_data.sql 即可得到完整菜单与权限点。
-- 存量库仍由 public_migration.sql 重复执行（两侧都是 NOT EXISTS 幂等，谁先跑结果一致）。
-- ✅ 已修正（2026-12-09）：sys_menu.id 240–243 统一归「任务中心 / 发起解析任务 / 任务列表 /
--    任务进度查询」（本文件下方即这组定义）；原先占用这批 id 的「新增用户 / 编辑用户 /
--    删除用户 / 重置密码」已改到 309–312（见 public_migration.sql）。
--    注意：按「库已存在则跳过初始化」的新规则，**存量库不会自动执行本文件的 id 迁移**；
--    如需在存量库上统一，请手工执行（谨慎，先备份）：
--      UPDATE public.sys_menu SET id = 309 WHERE id = 240 AND perms = 'system:user:add';
--      UPDATE public.sys_menu SET id = 310 WHERE id = 241 AND perms = 'system:user:edit';
--      UPDATE public.sys_menu SET id = 311 WHERE id = 242 AND perms = 'system:user:delete';
--      UPDATE public.sys_menu SET id = 312 WHERE id = 243 AND perms = 'system:user:reset';
--      UPDATE public.sys_role_menu SET menu_id = menu_id + 69 WHERE menu_id IN (240,241,242,243);
-- ==============================

-- ==============================
-- 权限点补录（Phase 1，设计文档 §6.2 / §6.3）
-- 说明：
--   * 只填 perms / http_method / http_path，**不填 command_name**
--     （T-6：command_name 是 Tauri 命令 → 权限的映射，新接口没有 Tauri 命令）
--   * 全部为 menu_type = 3（按钮），hidden_button = true（不出现在侧边栏）
--   * 同一 perms 覆盖多条路由时只登记一条代表性记录，
--     其余路由由代码侧 api::authz::ROUTE_PERMS 兜底（设计文档 §6.3 手段 2）
--   * id 段 200–299 专用于 HTTP 鉴权权限点，避免与既有 1–165 冲突
-- ==============================

-- API Key 管理（system:apikey:*）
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
    200,
    'API Key 列表',
    5,
    NULL,
    NULL,
    NULL,
    1,
    true,
    'system:apikey:list',
    3,
    true,
    NULL,
    'GET',
    '/api/api-keys',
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
            id = 200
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
    201,
    '创建 API Key',
    5,
    NULL,
    NULL,
    NULL,
    2,
    true,
    'system:apikey:add',
    3,
    true,
    NULL,
    'POST',
    '/api/api-keys',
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
            id = 201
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
    202,
    '轮换 API Key',
    5,
    NULL,
    NULL,
    NULL,
    3,
    true,
    'system:apikey:edit',
    3,
    true,
    NULL,
    'POST',
    '/api/api-keys/{id}/rotate',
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
            id = 202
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
    203,
    '吊销 API Key',
    5,
    NULL,
    NULL,
    NULL,
    4,
    true,
    'system:apikey:delete',
    3,
    true,
    NULL,
    'DELETE',
    '/api/api-keys/{id}',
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
            id = 203
    );

-- OAuth 客户端管理（system:oauthclient:*，Phase 2 才挂路由，这里先落权限点）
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
    205,
    'OAuth 客户端列表',
    5,
    NULL,
    NULL,
    NULL,
    5,
    true,
    'system:oauthclient:list',
    3,
    true,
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
            id = 205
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
    206,
    '新增 OAuth 客户端',
    5,
    NULL,
    NULL,
    NULL,
    6,
    true,
    'system:oauthclient:add',
    3,
    true,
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
            id = 206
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
    207,
    '编辑 OAuth 客户端',
    5,
    NULL,
    NULL,
    NULL,
    7,
    true,
    'system:oauthclient:edit',
    3,
    true,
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
            id = 207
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
    208,
    '删除 OAuth 客户端',
    5,
    NULL,
    NULL,
    NULL,
    8,
    true,
    'system:oauthclient:delete',
    3,
    true,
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
            id = 208
    );

-- API Key 管理页面（侧边栏可见，perms 与列表权限点一致）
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
    48,
    'API Key 管理',
    5,
    '/settings/api-keys',
    '/settings/api-keys/page',
    'IconKey',
    9,
    true,
    'system:apikey:list',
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
            id = 48
    );

-- Agent Skill（/api/skills*，改造前挂在 auth 之外，Phase 1 一并纳入鉴权）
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
    210,
    '技能列表',
    5,
    NULL,
    NULL,
    NULL,
    10,
    true,
    'system:skill:list',
    3,
    true,
    NULL,
    'GET',
    '/api/skills',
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
            id = 210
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
    211,
    '执行技能',
    5,
    NULL,
    NULL,
    NULL,
    11,
    true,
    'system:skill:execute',
    3,
    true,
    NULL,
    'POST',
    '/api/skills/execute',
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
            id = 211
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
    212,
    '注册技能',
    5,
    NULL,
    NULL,
    NULL,
    12,
    true,
    'system:skill:add',
    3,
    true,
    NULL,
    'POST',
    '/api/skills/register',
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
            id = 212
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
    213,
    '注销技能',
    5,
    NULL,
    NULL,
    NULL,
    13,
    true,
    'system:skill:delete',
    3,
    true,
    NULL,
    'DELETE',
    '/api/skills/{skill_id}',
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
            id = 213
    );

-- 注册审核（/api/auth/registrations*，改造前无权限点）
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
    214,
    '注册申请列表',
    5,
    NULL,
    NULL,
    NULL,
    14,
    true,
    'system:registration:list',
    3,
    true,
    NULL,
    'GET',
    '/api/auth/registrations',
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
            id = 214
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
    215,
    '审核注册申请',
    5,
    NULL,
    NULL,
    NULL,
    15,
    true,
    'system:registration:approve',
    3,
    true,
    NULL,
    'POST',
    '/api/auth/registrations/{id}/approve',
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
            id = 215
    );

-- 大文件上传（/api/upload/*，改造前匿名可访问）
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
    220,
    '上传文件',
    5,
    NULL,
    NULL,
    NULL,
    16,
    true,
    'upload:file:add',
    3,
    true,
    NULL,
    'POST',
    '/api/upload/init',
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
            id = 220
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
    221,
    '上传进度',
    5,
    NULL,
    NULL,
    NULL,
    17,
    true,
    'upload:file:list',
    3,
    true,
    NULL,
    'GET',
    '/api/upload/{id}/progress',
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
            id = 221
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
    222,
    '中止上传',
    5,
    NULL,
    NULL,
    NULL,
    18,
    true,
    'upload:file:delete',
    3,
    true,
    NULL,
    'DELETE',
    '/api/upload/{id}',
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
            id = 222
    );

-- 智能问答（/api/chat/stream，改造前匿名可访问）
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
    230,
    '智能问答',
    52,
    NULL,
    NULL,
    NULL,
    1,
    true,
    'chat:completion:add',
    3,
    true,
    NULL,
    'POST',
    '/api/chat/stream',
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
            id = 230
    );

-- 会话管理（/api/conversations*，改造前仅 Tauri 命令可访问；归属校验以令牌 sub 为准）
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
    231,
    '会话列表',
    52,
    NULL,
    NULL,
    NULL,
    2,
    true,
    'chat:conversation:list',
    3,
    true,
    NULL,
    'GET',
    '/api/conversations',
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
            id = 231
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
    232,
    '会话历史消息',
    52,
    NULL,
    NULL,
    NULL,
    3,
    true,
    'chat:conversation:list',
    3,
    true,
    NULL,
    'GET',
    '/api/conversations/{convId}/messages',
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
            id = 232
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
    233,
    '新建会话',
    52,
    NULL,
    NULL,
    NULL,
    4,
    true,
    'chat:completion:add',
    3,
    true,
    NULL,
    'POST',
    '/api/conversations',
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
            id = 233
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
    234,
    '继续会话',
    52,
    NULL,
    NULL,
    NULL,
    5,
    true,
    'chat:completion:add',
    3,
    true,
    NULL,
    'POST',
    '/api/conversations/{convId}/messages',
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
            id = 234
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
    235,
    '修改会话标题',
    52,
    NULL,
    NULL,
    NULL,
    6,
    true,
    'chat:conversation:edit',
    3,
    true,
    NULL,
    'PUT',
    '/api/conversations/{convId}/title',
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
            id = 235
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
    236,
    '删除会话',
    52,
    NULL,
    NULL,
    NULL,
    7,
    true,
    'chat:conversation:delete',
    3,
    true,
    NULL,
    'DELETE',
    '/api/conversations/{convId}',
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
            id = 236
    );

-- 用户管理写操作（/api/users*）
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
    240,
    '新增用户',
    43,
    NULL,
    NULL,
    NULL,
    1,
    true,
    'system:user:add',
    3,
    true,
    NULL,
    'POST',
    '/api/users',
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
            id = 240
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
    241,
    '编辑用户',
    43,
    NULL,
    NULL,
    NULL,
    2,
    true,
    'system:user:edit',
    3,
    true,
    NULL,
    'PUT',
    '/api/users/{id}',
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
            id = 241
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
    242,
    '删除用户',
    43,
    NULL,
    NULL,
    NULL,
    3,
    true,
    'system:user:delete',
    3,
    true,
    NULL,
    'DELETE',
    '/api/users/{id}',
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
            id = 242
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
    243,
    '重置密码',
    43,
    NULL,
    NULL,
    NULL,
    4,
    true,
    'system:user:reset',
    3,
    true,
    NULL,
    'POST',
    '/api/users/{id}/reset-password',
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
            id = 243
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
    244,
    '分配用户角色',
    43,
    NULL,
    NULL,
    NULL,
    5,
    true,
    'system:user:assign',
    3,
    true,
    NULL,
    'POST',
    '/api/users/{id}/roles',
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
            id = 244
    );

-- 角色管理写操作（/api/roles*）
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
    245,
    '新增角色',
    41,
    NULL,
    NULL,
    NULL,
    1,
    true,
    'system:role:add',
    3,
    true,
    NULL,
    'POST',
    '/api/roles',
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
            id = 245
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
    246,
    '删除角色',
    41,
    NULL,
    NULL,
    NULL,
    2,
    true,
    'system:role:delete',
    3,
    true,
    NULL,
    'DELETE',
    '/api/roles/{id}',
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
            id = 246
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
    247,
    '分配角色权限',
    41,
    NULL,
    NULL,
    NULL,
    3,
    true,
    'system:role:assign',
    3,
    true,
    NULL,
    'POST',
    '/api/roles/{id}/menus',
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
            id = 247
    );

-- 部门管理写操作（/api/departments*）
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
    250,
    '新增部门',
    42,
    NULL,
    NULL,
    NULL,
    1,
    true,
    'system:department:add',
    3,
    true,
    NULL,
    'POST',
    '/api/departments',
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
            id = 250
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
    251,
    '编辑部门',
    42,
    NULL,
    NULL,
    NULL,
    2,
    true,
    'system:department:edit',
    3,
    true,
    NULL,
    'PUT',
    '/api/departments/{id}',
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
            id = 251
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
    252,
    '删除部门',
    42,
    NULL,
    NULL,
    NULL,
    3,
    true,
    'system:department:delete',
    3,
    true,
    NULL,
    'DELETE',
    '/api/departments/{id}',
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
            id = 252
    );

-- 租户分配 / 切换（租户切换是超管跨租户能力，独立权限点 + 审计）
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
    253,
    '分配用户租户',
    46,
    NULL,
    NULL,
    NULL,
    4,
    true,
    'system:tenant:assign',
    3,
    true,
    NULL,
    'POST',
    '/api/tenants/assign',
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
            id = 253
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
    254,
    '切换租户',
    46,
    NULL,
    NULL,
    NULL,
    5,
    true,
    'system:tenant:switch',
    3,
    true,
    NULL,
    'POST',
    '/api/tenants/switch',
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
            id = 254
    );

-- 知识库写操作（/api/knowledge*）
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
    260,
    '新增知识',
    50,
    NULL,
    NULL,
    NULL,
    1,
    true,
    'knowledge:add',
    3,
    true,
    NULL,
    'POST',
    '/api/knowledge',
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
            id = 260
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
    261,
    '编辑知识',
    50,
    NULL,
    NULL,
    NULL,
    2,
    true,
    'knowledge:edit',
    3,
    true,
    NULL,
    'PUT',
    '/api/knowledge/{id}',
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
            id = 261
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
    262,
    '删除知识',
    50,
    NULL,
    NULL,
    NULL,
    3,
    true,
    'knowledge:delete',
    3,
    true,
    NULL,
    'DELETE',
    '/api/knowledge/{id}',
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
            id = 262
    );

-- 流程列表 / 编辑（补齐原先只有 add / approve / delete 的缺口）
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
    270,
    '领用申请列表',
    20,
    NULL,
    NULL,
    NULL,
    1,
    true,
    'process:receive:list',
    3,
    true,
    NULL,
    'GET',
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
            id = 270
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
    271,
    '编辑领用申请',
    20,
    NULL,
    NULL,
    NULL,
    2,
    true,
    'process:receive:edit',
    3,
    true,
    NULL,
    'PUT',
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
            id = 271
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
    272,
    '编辑归还申请',
    21,
    NULL,
    NULL,
    NULL,
    2,
    true,
    'process:return:edit',
    3,
    true,
    NULL,
    'PUT',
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
            id = 272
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
    273,
    '编辑调拨申请',
    22,
    NULL,
    NULL,
    NULL,
    2,
    true,
    'process:transfer:edit',
    3,
    true,
    NULL,
    'PUT',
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
            id = 273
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
    274,
    '维修申请列表',
    23,
    NULL,
    NULL,
    NULL,
    1,
    true,
    'process:repair:list',
    3,
    true,
    NULL,
    'GET',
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
            id = 274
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
    275,
    '编辑维修申请',
    23,
    NULL,
    NULL,
    NULL,
    2,
    true,
    'process:repair:edit',
    3,
    true,
    NULL,
    'PUT',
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
            id = 275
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
    276,
    '编辑报废申请',
    24,
    NULL,
    NULL,
    NULL,
    2,
    true,
    'process:scrap:edit',
    3,
    true,
    NULL,
    'PUT',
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
            id = 276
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
    277,
    '采购申请列表',
    25,
    NULL,
    NULL,
    NULL,
    1,
    true,
    'process:purchase:list',
    3,
    true,
    NULL,
    'GET',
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
            id = 277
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
    278,
    '编辑采购申请',
    25,
    NULL,
    NULL,
    NULL,
    2,
    true,
    'process:purchase:edit',
    3,
    true,
    NULL,
    'PUT',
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
            id = 278
    );

-- OAuth 客户端管理页面（侧边栏可见，perms 与列表权限点一致）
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
    49,
    'OAuth 客户端',
    5,
    '/settings/oauth-clients',
    '/settings/oauth-clients/page',
    'IconApps',
    10,
    true,
    'system:oauthclient:list',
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
            id = 49
    );

-- ===== AI Agent 沙箱（CubeSandbox）：权限点，路由见 crates/api/src/sandbox_routes.rs =====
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
    280,
    '沙箱健康检查',
    5,
    NULL,
    NULL,
    NULL,
    20,
    true,
    'sandbox:health:read',
    3,
    true,
    NULL,
    'GET',
    '/api/sandbox/health',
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
            id = 280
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
    281,
    '创建沙箱会话',
    5,
    NULL,
    NULL,
    NULL,
    21,
    true,
    'sandbox:session:create',
    3,
    true,
    NULL,
    'POST',
    '/api/sandbox/sessions',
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
            id = 281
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
    282,
    '查询沙箱会话',
    5,
    NULL,
    NULL,
    NULL,
    22,
    true,
    'sandbox:session:list',
    3,
    true,
    NULL,
    'GET',
    '/api/sandbox/sessions/{scope}',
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
            id = 282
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
    283,
    '释放沙箱会话',
    5,
    NULL,
    NULL,
    NULL,
    23,
    true,
    'sandbox:session:delete',
    3,
    true,
    NULL,
    'DELETE',
    '/api/sandbox/sessions/{scope}',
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
            id = 283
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
    284,
    '沙箱执行代码',
    5,
    NULL,
    NULL,
    NULL,
    24,
    true,
    'sandbox:exec',
    3,
    true,
    NULL,
    'POST',
    '/api/sandbox/sessions/{scope}/exec',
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
            id = 284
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
    285,
    '沙箱执行命令',
    5,
    NULL,
    NULL,
    NULL,
    25,
    true,
    'sandbox:exec',
    3,
    true,
    NULL,
    'POST',
    '/api/sandbox/sessions/{scope}/command',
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
            id = 285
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
    286,
    '沙箱写文件',
    5,
    NULL,
    NULL,
    NULL,
    26,
    true,
    'sandbox:file:write',
    3,
    true,
    NULL,
    'POST',
    '/api/sandbox/sessions/{scope}/files',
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
            id = 286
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
    287,
    '沙箱读文件',
    5,
    NULL,
    NULL,
    NULL,
    27,
    true,
    'sandbox:file:read',
    3,
    true,
    NULL,
    'GET',
    '/api/sandbox/sessions/{scope}/files',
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
            id = 287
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
    288,
    '沙箱列目录',
    5,
    NULL,
    NULL,
    NULL,
    28,
    true,
    'sandbox:file:read',
    3,
    true,
    NULL,
    'GET',
    '/api/sandbox/sessions/{scope}/files/list',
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
            id = 288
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
    289,
    '暂停沙箱会话',
    5,
    NULL,
    NULL,
    NULL,
    29,
    true,
    'sandbox:session:update',
    3,
    true,
    NULL,
    'POST',
    '/api/sandbox/sessions/{scope}/pause',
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
            id = 289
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
    290,
    '恢复沙箱会话',
    5,
    NULL,
    NULL,
    NULL,
    30,
    true,
    'sandbox:session:update',
    3,
    true,
    NULL,
    'POST',
    '/api/sandbox/sessions/{scope}/resume',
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
            id = 290
    );

-- ============================================================
-- OKF 知识资产（新表 knowledge_asset）权限点补登路由
-- 与 ROUTE_PERMS 保持一致（DB 优先）；复用既有 knowledge:* 权限点
-- ============================================================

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
    291,
    '知识资产列表',
    5,
    NULL,
    NULL,
    NULL,
    31,
    true,
    'knowledge:list',
    3,
    true,
    NULL,
    'GET',
    '/api/knowledge/asset',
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
            id = 291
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
    292,
    '按节点查知识资产',
    5,
    NULL,
    NULL,
    NULL,
    32,
    true,
    'knowledge:list',
    3,
    true,
    NULL,
    'GET',
    '/api/knowledge/asset/by-tree-node/{treeNodeId}',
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
            id = 292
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
    293,
    '知识资产详情',
    5,
    NULL,
    NULL,
    NULL,
    33,
    true,
    'knowledge:list',
    3,
    true,
    NULL,
    'GET',
    '/api/knowledge/asset/{id}',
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
            id = 293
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
    294,
    '新增知识资产',
    5,
    NULL,
    NULL,
    NULL,
    34,
    true,
    'knowledge:add',
    3,
    true,
    NULL,
    'POST',
    '/api/knowledge/asset',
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
            id = 294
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
    295,
    '编辑知识资产',
    5,
    NULL,
    NULL,
    NULL,
    35,
    true,
    'knowledge:edit',
    3,
    true,
    NULL,
    'PUT',
    '/api/knowledge/asset/{id}',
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
            id = 295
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
    296,
    '删除知识资产',
    5,
    NULL,
    NULL,
    NULL,
    36,
    true,
    'knowledge:delete',
    3,
    true,
    NULL,
    'DELETE',
    '/api/knowledge/asset/{id}',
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
            id = 296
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
    297,
    '知识资产绑定文件',
    5,
    NULL,
    NULL,
    NULL,
    37,
    true,
    'knowledge:edit',
    3,
    true,
    NULL,
    'POST',
    '/api/knowledge/asset/{assetId}/attach',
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
            id = 297
    );

-- ============================================================
-- LLM 厂商 / 模型 权限点补登路由（与 ROUTE_PERMS 保持一致，DB 优先）
-- 读：knowledge:llm:list（既有，id 54）；写：knowledge:llm:edit（新增）
-- 用户偏好（/api/llm/user-setting）只需登录，登记在 authz::AUTH_ONLY_ROUTES，不设权限点
-- ============================================================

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
    298,
    'LLM 厂商列表',
    5,
    NULL,
    NULL,
    NULL,
    38,
    true,
    'knowledge:llm:list',
    3,
    true,
    NULL,
    'GET',
    '/api/llm/providers',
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
            id = 298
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
    299,
    'LLM 厂商详情',
    5,
    NULL,
    NULL,
    NULL,
    39,
    true,
    'knowledge:llm:list',
    3,
    true,
    NULL,
    'GET',
    '/api/llm/providers/{id}',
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
            id = 299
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
    300,
    '新增 LLM 厂商',
    5,
    NULL,
    NULL,
    NULL,
    40,
    true,
    'knowledge:llm:edit',
    3,
    true,
    NULL,
    'POST',
    '/api/llm/providers',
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
            id = 300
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
    301,
    '编辑 LLM 厂商',
    5,
    NULL,
    NULL,
    NULL,
    41,
    true,
    'knowledge:llm:edit',
    3,
    true,
    NULL,
    'PUT',
    '/api/llm/providers/{id}',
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
            id = 301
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
    302,
    '删除 LLM 厂商',
    5,
    NULL,
    NULL,
    NULL,
    42,
    true,
    'knowledge:llm:edit',
    3,
    true,
    NULL,
    'DELETE',
    '/api/llm/providers/{id}',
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
            id = 302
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
    303,
    'LLM 拉取模型',
    5,
    NULL,
    NULL,
    NULL,
    43,
    true,
    'knowledge:llm:edit',
    3,
    true,
    NULL,
    'POST',
    '/api/llm/providers/{providerId}/fetch-models',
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
            id = 303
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
    304,
    'LLM 模型列表',
    5,
    NULL,
    NULL,
    NULL,
    44,
    true,
    'knowledge:llm:list',
    3,
    true,
    NULL,
    'GET',
    '/api/llm/models',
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
            id = 304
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
    305,
    '新增 LLM 模型',
    5,
    NULL,
    NULL,
    NULL,
    45,
    true,
    'knowledge:llm:edit',
    3,
    true,
    NULL,
    'POST',
    '/api/llm/models',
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
            id = 305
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
    306,
    '编辑 LLM 模型',
    5,
    NULL,
    NULL,
    NULL,
    46,
    true,
    'knowledge:llm:edit',
    3,
    true,
    NULL,
    'PUT',
    '/api/llm/models/{id}',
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
            id = 306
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
    307,
    '删除 LLM 模型',
    5,
    NULL,
    NULL,
    NULL,
    47,
    true,
    'knowledge:llm:edit',
    3,
    true,
    NULL,
    'DELETE',
    '/api/llm/models/{id}',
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
            id = 307
    );

-- ============================================================
-- 文件版本历史（upload_get_version_history）路由权限点
-- ============================================================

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
    308,
    '文件版本历史',
    5,
    NULL,
    NULL,
    NULL,
    48,
    true,
    'upload:file:list',
    3,
    true,
    NULL,
    'GET',
    '/api/upload/versions/{fileGroupId}',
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
            id = 308
    );

-- ==============================
-- 任务中心（异步解析任务，apalis 队列）
-- 说明：240–243 的 4 条 INSERT 已在本文件前段定义（「1. 顶级目录/菜单」之后的资产台账段），
--       此处不重复插入；保留角色授权段（下方）以便新库/存量库都把任务中心派给所有角色。
-- ==============================

-- ==============================
-- 任务中心菜单分配给「所有已有角色」（幂等）
-- 新菜单默认不属于任何角色，非超管用户会看不到；这里一次性补齐。
-- 真正的操作权限仍由 perms（knowledge:list / knowledge:edit）+ authz 中间件控制。
-- ==============================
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
        ORDER BY r.id, m.id
    ), r.id, m.id, 1, NOW(), 0
FROM public.sys_role r
    CROSS JOIN public.sys_menu m
WHERE
    m.id IN (240, 241, 242, 243)
    AND NOT EXISTS (
        SELECT 1
        FROM public.sys_role_menu rm
        WHERE
            rm.role_id = r.id
            AND rm.menu_id = m.id
            AND (
                rm.deleted IS NULL
                OR rm.deleted = 0
            )
    );

-- ==============================
-- 13. MCP 资产治理模块菜单（目录 + 菜单 + 按钮）
-- 说明：P0 只落种子，页面在 P1 落地；因此页面行 visible=false（P1 改 true）。
--       按钮行的 command_name / http_method / http_path 必须与
--       docs/MCP资产治理/MCP资产化治理平台设计方案.md §6 逐字一致，
--       否则 authz 启动自检会把它们算成「code-only 路由」。
-- ==============================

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
    8,
    'MCP 治理',
    NULL,
    NULL,
    NULL,
    'IconPuzzle',
    8,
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
            id = 8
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
    70,
    'MCP 服务',
    8,
    '/mcp',
    '/mcp/page',
    'IconPuzzle',
    1,
    false,
    'mcp:service:list',
    2,
    false,
    'list_mcp_services',
    'GET',
    '/api/mcp/services',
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
            id = 70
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
    71,
    'MCP 队列',
    8,
    '/mcp/queue',
    '/mcp/queue/page',
    'IconListCheck',
    2,
    false,
    'mcp:task:list',
    2,
    false,
    'list_mcp_tasks',
    'GET',
    '/api/mcp/tasks',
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
            id = 71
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
    310,
    '新增服务',
    70,
    NULL,
    NULL,
    NULL,
    1,
    true,
    'mcp:service:create',
    3,
    true,
    'create_mcp_service',
    'POST',
    '/api/mcp/services',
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
            id = 310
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
    311,
    '编辑服务',
    70,
    NULL,
    NULL,
    NULL,
    2,
    true,
    'mcp:service:update',
    3,
    true,
    'update_mcp_service',
    'PUT',
    '/api/mcp/services/{serviceId}',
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
            id = 311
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
    312,
    '删除服务',
    70,
    NULL,
    NULL,
    NULL,
    3,
    true,
    'mcp:service:delete',
    3,
    true,
    'delete_mcp_service',
    'DELETE',
    '/api/mcp/services/{serviceId}',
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
            id = 312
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
    313,
    '测试连接',
    70,
    NULL,
    NULL,
    NULL,
    4,
    true,
    'mcp:service:test',
    3,
    true,
    'test_mcp_service',
    'POST',
    '/api/mcp/services/{serviceId}/test',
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
            id = 313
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
    314,
    '发现工具',
    70,
    NULL,
    NULL,
    NULL,
    5,
    true,
    'mcp:tool:discover',
    3,
    true,
    'discover_mcp_tools',
    'POST',
    '/api/mcp/services/{serviceId}/discover',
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
            id = 314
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
    315,
    '启动服务',
    70,
    NULL,
    NULL,
    NULL,
    6,
    true,
    'mcp:service:start',
    3,
    true,
    'start_mcp_service',
    'POST',
    '/api/mcp/services/{serviceId}/start',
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
            id = 315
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
    316,
    '停止服务',
    70,
    NULL,
    NULL,
    NULL,
    7,
    true,
    'mcp:service:start',
    3,
    true,
    'stop_mcp_service',
    'POST',
    '/api/mcp/services/{serviceId}/stop',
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
            id = 316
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
    317,
    '查看启动日志',
    70,
    NULL,
    NULL,
    NULL,
    8,
    true,
    'mcp:service:list',
    3,
    true,
    'get_mcp_service_logs',
    'GET',
    '/api/mcp/services/{serviceId}/logs',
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
            id = 317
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
    318,
    '保存变量',
    70,
    NULL,
    NULL,
    NULL,
    9,
    true,
    'mcp:service:update',
    3,
    true,
    'save_mcp_vars',
    'PUT',
    '/api/mcp/services/{serviceId}/vars',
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
            id = 318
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
    319,
    '执行工具',
    70,
    NULL,
    NULL,
    NULL,
    10,
    true,
    'mcp:tool:execute',
    3,
    true,
    'execute_mcp_tool',
    'POST',
    '/api/mcp/services/{serviceId}/tools/{toolName}/execute',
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
            id = 319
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
    320,
    '生成服务',
    70,
    NULL,
    NULL,
    NULL,
    11,
    true,
    'mcp:generate:create',
    3,
    true,
    'generate_mcp_service',
    'POST',
    '/api/mcp/generate',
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
            id = 320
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
    321,
    '回滚版本',
    70,
    NULL,
    NULL,
    NULL,
    12,
    true,
    'mcp:version:rollback',
    3,
    true,
    'rollback_mcp_version',
    'POST',
    '/api/mcp/services/{serviceId}/versions/{versionId}/rollback',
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
            id = 321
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
    322,
    '删除版本',
    70,
    NULL,
    NULL,
    NULL,
    13,
    true,
    'mcp:version:delete',
    3,
    true,
    'delete_mcp_version',
    'DELETE',
    '/api/mcp/versions/{versionId}',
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
            id = 322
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
    323,
    '重试任务',
    71,
    NULL,
    NULL,
    NULL,
    1,
    true,
    'mcp:task:retry',
    3,
    true,
    'retry_mcp_task',
    'POST',
    '/api/mcp/tasks/{taskId}/retry',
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
            id = 323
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
    324,
    '删除任务',
    71,
    NULL,
    NULL,
    NULL,
    2,
    true,
    'mcp:task:delete',
    3,
    true,
    'delete_mcp_task',
    'DELETE',
    '/api/mcp/tasks/{taskId}',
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
            id = 324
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
    325,
    '归档版本',
    70,
    NULL,
    NULL,
    NULL,
    14,
    true,
    'mcp:version:create',
    3,
    true,
    'create_mcp_version',
    'POST',
    '/api/mcp/services/{serviceId}/versions',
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
            id = 325
    );

-- ==============================
-- MCP 治理菜单分配给「所有已有角色」（幂等）
-- 与任务中心的授权段同款：新菜单默认不属于任何角色，这里一次性补齐。
-- 真正的操作权限仍由 perms（mcp:*）+ authz 中间件控制。
-- ==============================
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
        ORDER BY r.id, m.id
    ), r.id, m.id, 1, NOW(), 0
FROM public.sys_role r
    CROSS JOIN public.sys_menu m
WHERE
    m.id IN (
        8,
        70,
        71,
        310,
        311,
        312,
        313,
        314,
        315,
        316,
        317,
        318,
        319,
        320,
        321,
        322,
        323,
        324,
        325
    )
    AND NOT EXISTS (
        SELECT 1
        FROM public.sys_role_menu rm
        WHERE
            rm.role_id = r.id
            AND rm.menu_id = m.id
            AND (
                rm.deleted IS NULL
                OR rm.deleted = 0
            )
    );

-- ==============================
-- P1：MCP 服务页已落地，打开菜单入口（幂等）
-- 说明：P0 种子里页面行 visible=false；P1 页面（/mcp）上线后在这里翻真。
--       菜单 71「MCP 队列」随 P3 队列页一并打开。
-- ==============================
UPDATE public.sys_menu
SET
    visible = true,
    updated_at = NOW()
WHERE
    id = 70
    AND visible = false;

-- P3：MCP 队列页已落地，打开入口（幂等）
UPDATE public.sys_menu
SET
    visible = true,
    updated_at = NOW()
WHERE
    id = 71
    AND visible = false;

-- ==============================
-- SCADA 组态模块（Phase 1：基础数据：边缘节点/通道/设备/点位）
-- 页面尚未上线，菜单 visible=false；页面落地后 UPDATE 翻真。
-- ==============================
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
    9,
    'SCADA 组态',
    NULL,
    '/scada',
    NULL,
    'IconDashboard',
    9,
    false,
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
            id = 9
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
    72,
    '源设备',
    '9',
    '/scada/devices',
    '/scada/devices/page',
    'IconServer',
    1,
    false,
    'scada:device:list',
    2,
    false,
    'get_scada_devices',
    'GET',
    '/api/scada/devices',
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
            id = 72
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
    74,
    '数据点',
    '9',
    '/scada/points',
    '/scada/points/page',
    'IconStack2',
    2,
    false,
    'scada:point:list',
    2,
    false,
    'get_scada_points',
    'GET',
    '/api/scada/devices/{deviceId}/points',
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
            id = 74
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
    75,
    '边缘节点',
    '9',
    '/scada/edges',
    '/scada/edges/page',
    'IconPuzzle',
    3,
    false,
    'scada:edge:list',
    2,
    false,
    'get_scada_edges',
    'GET',
    '/api/scada/edges',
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
            id = 75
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
    330,
    '新增设备',
    72,
    NULL,
    NULL,
    NULL,
    1,
    true,
    'scada:device:create',
    3,
    true,
    'create_scada_device',
    'POST',
    '/api/scada/devices',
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
            id = 330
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
    331,
    '编辑设备',
    72,
    NULL,
    NULL,
    NULL,
    2,
    true,
    'scada:device:update',
    3,
    true,
    'update_scada_device',
    'PUT',
    '/api/scada/devices/{id}',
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
            id = 331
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
    332,
    '删除设备',
    72,
    NULL,
    NULL,
    NULL,
    3,
    true,
    'scada:device:delete',
    3,
    true,
    'delete_scada_device',
    'DELETE',
    '/api/scada/devices/{id}',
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
            id = 332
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
    333,
    '新增通道',
    72,
    NULL,
    NULL,
    NULL,
    4,
    true,
    'scada:device:create',
    3,
    true,
    'create_scada_channel',
    'POST',
    '/api/scada/channels',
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
            id = 333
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
    334,
    '编辑通道',
    72,
    NULL,
    NULL,
    NULL,
    5,
    true,
    'scada:device:update',
    3,
    true,
    'update_scada_channel',
    'PUT',
    '/api/scada/channels/{id}',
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
            id = 334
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
    335,
    '删除通道',
    72,
    NULL,
    NULL,
    NULL,
    6,
    true,
    'scada:device:delete',
    3,
    true,
    'delete_scada_channel',
    'DELETE',
    '/api/scada/channels/{id}',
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
            id = 335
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
    336,
    '新增点位',
    74,
    NULL,
    NULL,
    NULL,
    1,
    true,
    'scada:point:create',
    3,
    true,
    'create_scada_point',
    'POST',
    '/api/scada/points',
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
            id = 336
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
    337,
    '编辑点位',
    74,
    NULL,
    NULL,
    NULL,
    2,
    true,
    'scada:point:update',
    3,
    true,
    'update_scada_point',
    'PUT',
    '/api/scada/points/{id}',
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
            id = 337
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
    338,
    '删除点位',
    74,
    NULL,
    NULL,
    NULL,
    3,
    true,
    'scada:point:delete',
    3,
    true,
    'delete_scada_point',
    'DELETE',
    '/api/scada/points/{id}',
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
            id = 338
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
    339,
    '新增边缘节点',
    75,
    NULL,
    NULL,
    NULL,
    1,
    true,
    'scada:edge:create',
    3,
    true,
    'create_scada_edge',
    'POST',
    '/api/scada/edges',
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
            id = 339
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
    340,
    '编辑边缘节点',
    75,
    NULL,
    NULL,
    NULL,
    2,
    true,
    'scada:edge:update',
    3,
    true,
    'update_scada_edge',
    'PUT',
    '/api/scada/edges/{id}',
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
            id = 340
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
    341,
    '删除边缘节点',
    75,
    NULL,
    NULL,
    NULL,
    3,
    true,
    'scada:edge:delete',
    3,
    true,
    'delete_scada_edge',
    'DELETE',
    '/api/scada/edges/{id}',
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
            id = 341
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
    342,
    '测试边缘节点',
    75,
    NULL,
    NULL,
    NULL,
    4,
    true,
    'scada:edge:test',
    3,
    true,
    'test_scada_edge',
    'POST',
    '/api/scada/edges/{id}/test',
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
            id = 342
    );

-- SCADA Phase 1 页面已落地：目录/源设备/边缘节点菜单翻真（数据点页面后续落地再翻真）
UPDATE public.sys_menu
SET
    visible = true,
    updated_at = NOW()
WHERE
    id IN (9, 72, 75)
    AND visible = false;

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
    343,
    '同步边缘节点',
    75,
    NULL,
    NULL,
    NULL,
    5,
    true,
    'scada:edge:sync',
    3,
    true,
    'sync_scada_edge',
    'POST',
    '/api/scada/edges/{id}/sync',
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
            id = 343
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
    344,
    '边缘推送接入',
    75,
    NULL,
    NULL,
    NULL,
    6,
    true,
    'scada:edge:ingest',
    3,
    true,
    'ingest_scada_edge_batch',
    'POST',
    '/api/scada/edges/ingest/batch',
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
            id = 344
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
    76,
    '实时数据',
    9,
    '/scada/monitor',
    '/scada/monitor/page',
    'IconActivity',
    4,
    true,
    'scada:point:list',
    2,
    false,
    'get_scada_points_live',
    'GET',
    '/api/scada/points/live',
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
            id = 76
    );
-- SCADA OPC UA 代理（菜单暂隐藏，页面落地后翻真）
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
    77,
    'OPC UA 地址空间',
    9,
    '/scada/opcua',
    '/scada/opcua/page',
    'IconHierarchy',
    5,
    false,
    'scada:opcua:list',
    2,
    false,
    'get_scada_opcua_tree',
    'GET',
    '/api/scada/edges/{edgeId}/opcua/tree',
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
            id = 77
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
    345,
    '新增 OPC UA 节点',
    77,
    NULL,
    NULL,
    NULL,
    1,
    true,
    'scada:opcua:create',
    3,
    true,
    'create_scada_opcua_node',
    'POST',
    '/api/scada/edges/{edgeId}/opcua/nodes',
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
            id = 345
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
    346,
    '编辑 OPC UA 节点',
    77,
    NULL,
    NULL,
    NULL,
    2,
    true,
    'scada:opcua:update',
    3,
    true,
    'update_scada_opcua_node',
    'PUT',
    '/api/scada/edges/{edgeId}/opcua/nodes/{nodeId}',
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
            id = 346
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
    347,
    '删除 OPC UA 节点',
    77,
    NULL,
    NULL,
    NULL,
    3,
    true,
    'scada:opcua:delete',
    3,
    true,
    'delete_scada_opcua_node',
    'DELETE',
    '/api/scada/edges/{edgeId}/opcua/nodes/{nodeId}',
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
            id = 347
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
    348,
    '新增 OPC UA 映射',
    77,
    NULL,
    NULL,
    NULL,
    4,
    true,
    'scada:opcua:create',
    3,
    true,
    'create_scada_opcua_mapping',
    'POST',
    '/api/scada/edges/{edgeId}/opcua/mappings',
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
            id = 348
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
    349,
    '编辑 OPC UA 映射',
    77,
    NULL,
    NULL,
    NULL,
    5,
    true,
    'scada:opcua:update',
    3,
    true,
    'update_scada_opcua_mapping',
    'PUT',
    '/api/scada/edges/{edgeId}/opcua/mappings/{mappingId}',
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
            id = 349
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
    350,
    '删除 OPC UA 映射',
    77,
    NULL,
    NULL,
    NULL,
    6,
    true,
    'scada:opcua:delete',
    3,
    true,
    'delete_scada_opcua_mapping',
    'DELETE',
    '/api/scada/edges/{edgeId}/opcua/mappings/{mappingId}',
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
            id = 350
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
    351,
    '远程 OPC UA 浏览',
    77,
    NULL,
    NULL,
    NULL,
    7,
    true,
    'scada:opcua:list',
    3,
    true,
    'browse_scada_opcua_remote',
    'POST',
    '/api/scada/edges/{edgeId}/opcua/browse',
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
            id = 351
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
    352,
    '导出 OPC UA 树',
    77,
    NULL,
    NULL,
    NULL,
    8,
    true,
    'scada:opcua:list',
    3,
    true,
    'export_scada_opcua_tree',
    'POST',
    '/api/scada/edges/{edgeId}/opcua/export',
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
            id = 352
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
    353,
    '导入 OPC UA 树',
    77,
    NULL,
    NULL,
    NULL,
    9,
    true,
    'scada:opcua:create',
    3,
    true,
    'import_scada_opcua_tree',
    'POST',
    '/api/scada/edges/{edgeId}/opcua/import',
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
            id = 353
    );
-- SCADA OPC UA 地址空间页面已落地：菜单 77 翻真
UPDATE public.sys_menu
SET
    visible = true,
    updated_at = NOW()
WHERE
    id = 77
    AND visible = false;
-- SCADA 编排 v1（页面暂隐藏）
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
    78,
    '编排定义',
    9,
    '/scada/orchestrations',
    '/scada/orchestrations/page',
    'IconHierarchy',
    6,
    false,
    'scada:orchestration:list',
    2,
    false,
    'get_scada_orchestrations',
    'GET',
    '/api/scada/orchestrations',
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
            id = 78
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
    79,
    '执行记录',
    9,
    '/scada/orchestrations/runs',
    '/scada/orchestrations/runs/page',
    'IconListCheck',
    7,
    false,
    'scada:orchestration:list',
    2,
    false,
    'get_scada_orchestration_runs',
    'GET',
    '/api/scada/orchestrations/runs',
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
            id = 79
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
    354,
    '新增编排',
    78,
    NULL,
    NULL,
    NULL,
    1,
    true,
    'scada:orchestration:create',
    3,
    true,
    'create_scada_orchestration',
    'POST',
    '/api/scada/orchestrations',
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
            id = 354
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
    355,
    '编辑编排',
    78,
    NULL,
    NULL,
    NULL,
    2,
    true,
    'scada:orchestration:update',
    3,
    true,
    'update_scada_orchestration',
    'PUT',
    '/api/scada/orchestrations/{id}',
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
            id = 355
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
    356,
    '删除编排',
    78,
    NULL,
    NULL,
    NULL,
    3,
    true,
    'scada:orchestration:delete',
    3,
    true,
    'delete_scada_orchestration',
    'DELETE',
    '/api/scada/orchestrations/{id}',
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
            id = 356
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
    357,
    '发布编排',
    78,
    NULL,
    NULL,
    NULL,
    4,
    true,
    'scada:orchestration:publish',
    3,
    true,
    'publish_scada_orchestration',
    'POST',
    '/api/scada/orchestrations/{id}/publish',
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
            id = 357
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
    358,
    '回滚编排',
    78,
    NULL,
    NULL,
    NULL,
    5,
    true,
    'scada:orchestration:publish',
    3,
    true,
    'rollback_scada_orchestration',
    'POST',
    '/api/scada/orchestrations/{id}/rollback',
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
            id = 358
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
    359,
    '执行编排',
    78,
    NULL,
    NULL,
    NULL,
    6,
    true,
    'scada:orchestration:execute',
    3,
    true,
    'execute_scada_orchestration',
    'POST',
    '/api/scada/orchestrations/{id}/execute',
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
            id = 359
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
    360,
    '取消编排任务',
    79,
    NULL,
    NULL,
    NULL,
    1,
    true,
    'scada:orchestration:execute',
    3,
    true,
    'cancel_scada_orchestration_run',
    'POST',
    '/api/scada/orchestrations/runs/{taskId}/cancel',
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
            id = 360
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
    361,
    '编排写步骤权限',
    78,
    NULL,
    NULL,
    NULL,
    7,
    true,
    'scada:orchestration:write',
    3,
    true,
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
            id = 361
    );
-- SCADA 编排列表与执行记录页面已落地：菜单 78/79 翻真
UPDATE public.sys_menu
SET
    visible = true,
    updated_at = NOW()
WHERE
    id IN (78, 79)
    AND visible = false;
-- SCADA 反向控制（菜单暂隐藏）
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
    80,
    '控制审计',
    9,
    '/scada/actions',
    '/scada/actions/page',
    'IconListCheck',
    8,
    false,
    'scada:control:list',
    2,
    false,
    'get_scada_actions',
    'GET',
    '/api/scada/actions',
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
            id = 80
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
    362,
    '写入控制',
    80,
    NULL,
    NULL,
    NULL,
    1,
    true,
    'scada:control:write',
    3,
    true,
    'create_scada_action',
    'POST',
    '/api/scada/actions',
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
            id = 362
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
    363,
    '控制日志',
    80,
    NULL,
    NULL,
    NULL,
    2,
    true,
    'scada:control:list',
    3,
    true,
    'get_scada_actions',
    'GET',
    '/api/scada/actions',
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
            id = 363
    );
-- SCADA 控制审计页面已落地：菜单 80 翻真
UPDATE public.sys_menu
SET
    visible = true,
    updated_at = NOW()
WHERE
    id = 80
    AND visible = false;
-- SCADA 告警日志页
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
    81,
    '告警日志',
    9,
    '/scada/alarms',
    '/scada/alarms/page',
    'IconAlertTriangle',
    9,
    true,
    'scada:point:list',
    2,
    false,
    'get_scada_alarms',
    'GET',
    '/api/scada/alarms',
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
            id = 81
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
    364,
    '查看告警',
    81,
    NULL,
    NULL,
    NULL,
    1,
    true,
    'scada:point:list',
    3,
    true,
    'get_scada_alarms',
    'GET',
    '/api/scada/alarms',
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
            id = 364
    );