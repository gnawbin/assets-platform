'use client';

import React, { useEffect, useState, useMemo } from 'react';
import {
    Stack,
    Group,
    Text,
    Select,
    Loader,
    Alert,
    ScrollArea,
    Divider,
    Button,
    Modal,
    TextInput,
} from '@mantine/core';
import {
    IconAlertCircle,
    IconBuilding,
    IconChevronDown,
    IconChevronRight,
    IconSearch,
    IconSelector,
    IconUsers,
} from '@tabler/icons-react';
import { getDepartments, type Department } from '@/services/departmentService';
import { getUsers, type User } from '@/services/userService';
import {
    buildDepartmentTree,
    departmentMatches,
    getDepartmentDescendantIds,
    getDepartmentPath,
    type DepartmentTreeNode,
} from '@/components/workflow/departmentTreeUtils';

// ======================== 类型定义 ========================

export interface DepartmentUserSelectProps {
    /** 当前选中的部门ID (null=ALL) */
    departmentId: string | null;
    /** 当前选中的用户ID (null=未选择) */
    userId: string | null;
    /** 部门选择变化回调 */
    onDepartmentChange: (departmentId: string | null) => void;
    /** 用户选择变化回调 */
    onUserChange: (userId: string | null) => void;
    /** 左侧面板标题 */
    departmentLabel?: string;
    /** 右侧面板标题 */
    userLabel?: string;
    /** 是否禁用 */
    disabled?: boolean;
    /** 按租户过滤部门（可选） */
    tenantId?: string;
    /**
     * 是否隐藏左侧部门树（只选用户）。
     * 归还 / 报废 / 确认人 等不保存部门的场景传 true。
     */
    hideDepartment?: boolean;
}

// ======================== 组件 ========================

const DepartmentUserSelect: React.FC<DepartmentUserSelectProps> = ({
    departmentId,
    userId,
    onDepartmentChange,
    onUserChange,
    departmentLabel = '部门选择',
    userLabel = '用户选择',
    disabled = false,
    tenantId,
    hideDepartment = false,
}) => {
    const [departments, setDepartments] = useState<Department[]>([]);
    const [users, setUsers] = useState<User[]>([]);
    const [loading, setLoading] = useState(true);
    const [error, setError] = useState<string | null>(null);
    const [opened, setOpened] = useState(false);
    const [deptKeyword, setDeptKeyword] = useState('');
    const [expandedIds, setExpandedIds] = useState<Set<string>>(new Set());

    // 加载部门列表和用户列表
    useEffect(() => {
        const loadData = async () => {
            setLoading(true);
            setError(null);
            try {
                const [deptData, userData] = await Promise.all([
                    getDepartments(tenantId),
                    getUsers(),
                ]);
                const deptList = Array.isArray(deptData) ? deptData : [];
                setDepartments(deptList);
                setUsers(Array.isArray(userData) ? userData : []);
                // 默认全部展开
                setExpandedIds(new Set(deptList.map((dept) => String(dept.id))));
            } catch (err) {
                console.error('加载部门/用户数据失败:', err);
                setError(typeof err === 'string' ? err : '加载数据失败');
            } finally {
                setLoading(false);
            }
        };
        loadData();
    }, [tenantId]);

    // 按 parent_id 构建部门树（复用 workflow 的 departmentTreeUtils）
    const deptTree = useMemo(() => buildDepartmentTree(departments), [departments]);

    // 根据选中的部门过滤用户：选中父部门时包含其所有子部门的用户
    const filteredUsers = useMemo(() => {
        if (!departmentId) {
            // ALL: 显示所有用户
            return users;
        }
        const allowed = getDepartmentDescendantIds(departments, departmentId);
        return users.filter(
            (u) => !!u.department_id && allowed.has(String(u.department_id))
        );
    }, [users, departments, departmentId]);

    // 获取部门名称
    const getDepartmentName = (deptId: string): string => {
        const dept = departments.find((d) => String(d.id) === String(deptId));
        return dept ? dept.department_name : `部门#${deptId}`;
    };

    // 用户 Select 数据
    const userSelectData = useMemo(() => {
        return filteredUsers.map((u) => ({
            value: String(u.id),
            label: `${u.real_name || u.username}${u.department_id ? ` (${getDepartmentName(u.department_id)})` : ''}`,
        }));
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [filteredUsers, departments]);

    // 已选部门全路径（A / B / C）
    const selectedDeptPath = departmentId
        ? getDepartmentPath(departments, String(departmentId)) || getDepartmentName(departmentId)
        : '';

    // 获取已选用户的显示文本
    const getSelectedLabel = (): string => {
        if (!userId) return userLabel;
        const user = users.find((u) => String(u.id) === String(userId));
        if (!user) return `${userLabel} (已选)`;
        const deptName = user.department_id
            ? ` (${getDepartmentName(user.department_id)})`
            : '';
        return `${user.real_name || user.username}${deptName}`;
    };

    const toggleExpanded = (id: string) => {
        setExpandedIds((prev) => {
            const next = new Set(prev);
            if (next.has(id)) next.delete(id);
            else next.add(id);
            return next;
        });
    };

    // 切换部门：清空已选用户。
    // 注意：这里会连续触发 onDepartmentChange + onUserChange 两个回调，消费方必须用函数式 setState，
    // 否则第二次 setForm({...form, user_id:''}) 会用旧闭包把 department_id 覆盖回空串。
    const selectDepartment = (deptId: string | null) => {
        if (disabled) return;
        onDepartmentChange(deptId);
        onUserChange(null);
    };

    const handleUserChange = (val: string | null) => {
        onUserChange(val ?? null);
        // 未选部门时（如停留在「全部部门」），选中用户自动带出其所属部门
        if (val && !departmentId) {
            const matched = users.find((u) => String(u.id) === val);
            if (matched?.department_id) {
                onDepartmentChange(String(matched.department_id));
            }
        }
    };

    // 搜索时保留命中节点及其祖先
    const nodeVisible = (node: DepartmentTreeNode): boolean => {
        if (!deptKeyword.trim()) return true;
        return (
            departmentMatches(departments, node, deptKeyword) ||
            node.children.some((child) => nodeVisible(child))
        );
    };

    const renderNode = (node: DepartmentTreeNode, depth = 0): React.ReactNode => {
        if (!nodeVisible(node)) return null;
        const id = String(node.id);
        const hasChildren = node.children.length > 0;
        const expanded = Boolean(deptKeyword.trim()) || expandedIds.has(id);
        const active = departmentId != null && String(departmentId) === id;
        return (
            <React.Fragment key={id}>
                <Group
                    gap={4}
                    wrap="nowrap"
                    onClick={() => selectDepartment(id)}
                    style={{
                        padding: `4px 6px 4px ${8 + depth * 16}px`,
                        borderRadius: 6,
                        cursor: disabled ? 'not-allowed' : 'pointer',
                        backgroundColor: active
                            ? 'var(--mantine-color-blue-light)'
                            : 'transparent',
                    }}
                >
                    {hasChildren ? (
                        <span
                            onClick={(e) => {
                                e.stopPropagation();
                                toggleExpanded(id);
                            }}
                            style={{ display: 'inline-flex', cursor: 'pointer' }}
                        >
                            {expanded ? (
                                <IconChevronDown size={12} />
                            ) : (
                                <IconChevronRight size={12} />
                            )}
                        </span>
                    ) : (
                        <span style={{ width: 12, display: 'inline-flex' }} />
                    )}
                    <IconBuilding size={14} />
                    <Text size="sm" fw={active ? 600 : 400} lineClamp={1}>
                        {node.department_name}
                    </Text>
                    {hasChildren && (
                        <Text size="xs" c="dimmed">
                            ({node.children.length})
                        </Text>
                    )}
                </Group>
                {hasChildren && expanded && (
                    <>{node.children.map((child) => renderNode(child, depth + 1))}</>
                )}
            </React.Fragment>
        );
    };

    // 弹窗内容
    const modalBody = loading ? (
        <Group justify="center" py="xl">
            <Loader />
            <Text c="dimmed">加载部门与用户数据...</Text>
        </Group>
    ) : error ? (
        <Alert icon={<IconAlertCircle size={16} />} title="加载失败" color="red">
            {error}
        </Alert>
    ) : (
        <Group align="flex-start" gap="md" wrap="nowrap">
            {/* ===== 左侧：部门树（hideDepartment 时不渲染） ===== */}
            {!hideDepartment && (
                <Stack gap="xs" w={260} style={{ flexShrink: 0 }}>
                    <Text size="sm" fw={600} mb={4}>
                        {departmentLabel}
                    </Text>
                    <TextInput
                        size="xs"
                        placeholder="搜索部门"
                        leftSection={<IconSearch size={14} />}
                        value={deptKeyword}
                        onChange={(e) => setDeptKeyword(e.currentTarget.value)}
                        disabled={disabled}
                    />
                    <ScrollArea h={320} type="auto">
                        <Stack gap={2}>
                            <Group
                                gap={6}
                                onClick={() => selectDepartment(null)}
                                style={{
                                    padding: '4px 6px',
                                    borderRadius: 6,
                                    cursor: disabled ? 'not-allowed' : 'pointer',
                                    backgroundColor:
                                        departmentId == null
                                            ? 'var(--mantine-color-blue-light)'
                                            : 'transparent',
                                }}
                            >
                                <IconUsers size={14} />
                                <Text size="sm" fw={departmentId == null ? 600 : 400}>
                                    全部部门
                                </Text>
                            </Group>
                            {deptTree.map((node) => renderNode(node))}
                            {deptKeyword.trim() &&
                                deptTree.every((node) => !nodeVisible(node)) && (
                                    <Text size="xs" c="dimmed" ta="center" py="sm">
                                        未找到匹配的部门
                                    </Text>
                                )}
                        </Stack>
                    </ScrollArea>
                </Stack>
            )}

            {!hideDepartment && <Divider orientation="vertical" />}

            {/* ===== 右侧：用户 Select ===== */}
            <Stack gap="xs" style={{ flex: 1, minWidth: 200 }}>
                <Text size="sm" fw={600} mb={4}>
                    {userLabel}
                </Text>
                <Select
                    placeholder={
                        departmentId
                            ? '请选择用户'
                            : '全部部门 - 请选择用户'
                    }
                    data={userSelectData}
                    value={userId}
                    onChange={handleUserChange}
                    searchable
                    clearable
                    disabled={disabled}
                    nothingFoundMessage="无匹配用户"
                />
                <Text size="xs" c="dimmed">
                    {departmentId
                        ? `当前部门: ${selectedDeptPath}`
                        : '当前: 全部部门'}
                    {' | '}
                    共 {filteredUsers.length} 位用户
                </Text>
            </Stack>
        </Group>
    );

    return (
        <>
            {/* 触发按钮 */}
            <Button
                variant="default"
                fullWidth
                rightSection={<IconSelector size={16} />}
                onClick={() => setOpened(true)}
                disabled={disabled}
                styles={{
                    root: {
                        justifyContent: 'space-between',
                        fontWeight: 400,
                        color: userId ? undefined : '#868e96',
                    },
                }}
            >
                {getSelectedLabel()}
            </Button>

            {/* 选择弹窗 */}
            <Modal
                opened={opened}
                onClose={() => setOpened(false)}
                title={userLabel}
                size="xl"
            >
                {modalBody}
            </Modal>
        </>
    );
};

export default DepartmentUserSelect;
