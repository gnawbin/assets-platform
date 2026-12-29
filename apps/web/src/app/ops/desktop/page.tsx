'use client';

/**
 * 运维终端 · 图形远程桌面（VNC / RDP）
 *
 * 归属：docs/运维终端/远程桌面（RDP+VNC）实施方案.md §6.3
 *
 * 形态：左侧目标列表 + 右侧渲染区。平台只做字节中继，
 * 渲染与协议握手全在浏览器（noVNC / IronRDP WASM）。
 */

import React, { useCallback, useEffect, useState } from 'react';
import {
    Alert,
    Badge,
    Button,
    Center,
    Group,
    Loader,
    Modal,
    NumberInput,
    PasswordInput,
    ScrollArea,
    Select,
    Stack,
    Switch,
    Table,
    Text,
    TextInput,
    Title,
} from '@mantine/core';
import { notifications } from '@mantine/notifications';
import Layout from '@/components/Layout';
import DesktopViewer from '@/components/Ops/DesktopViewer';
import {
    buildDesktopWsUrl,
    closeDesktopSession,
    createDesktopTarget,
    deleteDesktopTarget,
    getDesktopTargets,
    openDesktopSession,
    probeDesktopTarget,
    updateDesktopTarget,
    type DesktopTargetInput,
    type DesktopTargetView,
    type OpenDesktopSessionResult,
} from '@/services/desktopService';

/** 新建表单初值（协议切到 rdp 时端口自动改 3389） */
const EMPTY_FORM: DesktopTargetInput = {
    name: '',
    protocol: 'vnc',
    host: '',
    port: 5900,
    view_only: false,
    max_sessions: 3,
    enabled: true,
    connect_timeout_secs: 10,
    description: '',
};

export default function DesktopPage() {
    const [targets, setTargets] = useState<DesktopTargetView[]>([]);
    const [loading, setLoading] = useState(true);
    const [selected, setSelected] = useState<DesktopTargetView | null>(null);
    const [session, setSession] = useState<OpenDesktopSessionResult | null>(null);
    const [wsUrl, setWsUrl] = useState('');
    const [status, setStatus] = useState('');
    const [busy, setBusy] = useState(false);

    const [dialogOpen, setDialogOpen] = useState(false);
    const [editing, setEditing] = useState<DesktopTargetView | null>(null);
    const [form, setForm] = useState<DesktopTargetInput>(EMPTY_FORM);
    const [pwdOpen, setPwdOpen] = useState(false);
    const [pwd, setPwd] = useState('');
    /** RDP 登录凭据弹框（平台不保存 RDP 凭证，见实施方案 §10.3） */
    const [rdpCredOpen, setRdpCredOpen] = useState(false);
    const [rdpUser, setRdpUser] = useState('');
    const [rdpPwd, setRdpPwd] = useState('');
    const [rdpDomain, setRdpDomain] = useState('');
    /** 当前会话用到的 RDP 凭据：只存在本页内存，断开即清空 */
    const [sessionCreds, setSessionCreds] = useState<{
        username: string;
        password: string;
        domain: string;
    } | null>(null);
    const refresh = useCallback(async () => {
        setLoading(true);
        try {
            const list = await getDesktopTargets();
            setTargets(list);
        } catch (err) {
            notifications.show({
                color: 'red',
                title: '读取目标失败',
                message: (err as Error)?.message ?? '请稍后重试',
            });
        } finally {
            setLoading(false);
        }
    }, []);

    useEffect(() => {
        void refresh();
    }, [refresh]);

    /** `?target=<id>` 直达（不用 useSearchParams，避免需要 Suspense 边界） */
    useEffect(() => {
        const targetId = new URLSearchParams(window.location.search).get('target');
        if (!targetId) return;
        void (async () => {
            const list = await getDesktopTargets().catch(() => [] as DesktopTargetView[]);
            const hit = list.find((item) => item.id === targetId) ?? null;
            if (hit) setSelected(hit);
        })();
    }, []);

    const disconnect = useCallback(async () => {
        const current = session;
        setSession(null);
        setWsUrl('');
        setStatus('');
        setSessionCreds(null);
        if (current) {
            // 幂等：服务端在 WS 断开时同样会收尾审计
            await closeDesktopSession(current.session_id).catch(() => undefined);
        }
    }, [session]);

    /** 开会话（`vncPassword` = 用户临时输入的 VNC 密码；`rdp` = RDP 登录凭据） */
    const doOpen = useCallback(
        async (
            target: DesktopTargetView,
            input?: {
                vncPassword?: string;
                rdp?: { username: string; password: string; domain?: string };
            }
        ) => {
            setBusy(true);
            try {
                const opened = await openDesktopSession(target.id);
                setSelected(target);
                setSession({ ...opened, vnc_password: opened.vnc_password ?? input?.vncPassword ?? null });
                setSessionCreds(
                    opened.protocol === 'rdp' && input?.rdp
                        ? {
                              username: input.rdp.username,
                              password: input.rdp.password,
                              domain: input.rdp.domain ?? '',
                          }
                        : null
                );
                setWsUrl(buildDesktopWsUrl(opened.session_id, opened.ticket));
                setStatus('connecting');
            } catch (err) {
                notifications.show({
                    color: 'red',
                    title: '打开会话失败',
                    message: (err as Error)?.message ?? '请稍后重试',
                });
            } finally {
                setBusy(false);
            }
        },
        []
    );

    const connect = useCallback(
        async (target: DesktopTargetView) => {
            await disconnect();
            if (target.protocol === 'rdp') {
                // RDP 必填登录凭据：平台不存（§10.3），每次由用户输入（保留上次输入便于重连）
                setSelected(target);
                setRdpCredOpen(true);
                return;
            }
            if (target.protocol === 'vnc' && !target.has_credential) {
                setSelected(target);
                setPwd('');
                setPwdOpen(true);
                return;
            }
            await doOpen(target);
        },
        [disconnect, doOpen]
    );

    const probe = useCallback(async (target: DesktopTargetView) => {
        try {
            const report = await probeDesktopTarget(target.id);
            notifications.show({
                color: report.detected === target.protocol ? 'green' : 'yellow',
                title: '连通性正常',
                message: `${report.addr} · 期望 ${report.expected} · 实际 ${report.detected ?? '未识别'} · ${report.latency_ms}ms`,
            });
        } catch (err) {
            notifications.show({
                color: 'red',
                title: '目标不可达',
                message: (err as Error)?.message ?? '请检查目标机与防火墙',
            });
        }
    }, []);

    const remove = useCallback(
        async (target: DesktopTargetView) => {
            try {
                await deleteDesktopTarget(target.id);
                notifications.show({ color: 'green', message: `已删除「${target.name}」` });
                if (selected?.id === target.id) {
                    await disconnect();
                    setSelected(null);
                }
                await refresh();
            } catch (err) {
                notifications.show({
                    color: 'red',
                    title: '删除失败',
                    message: (err as Error)?.message ?? '请稍后重试',
                });
            }
        },
        [disconnect, refresh, selected]
    );

    const openDialog = useCallback((target?: DesktopTargetView) => {
        if (target) {
            setEditing(target);
            setForm({
                name: target.name,
                protocol: target.protocol,
                host: target.host,
                port: target.port,
                asset_id: target.asset_id ?? null,
                view_only: target.view_only,
                max_sessions: target.max_sessions,
                description: target.description ?? '',
                connect_timeout_secs: target.connect_timeout_secs,
                enabled: target.enabled,
            });
        } else {
            setEditing(null);
            setForm(EMPTY_FORM);
        }
        setDialogOpen(true);
    }, []);

    const save = useCallback(async () => {
        setBusy(true);
        try {
            if (editing) {
                await updateDesktopTarget(editing.id, form);
                notifications.show({ color: 'green', message: '已保存' });
            } else {
                await createDesktopTarget(form);
                notifications.show({ color: 'green', message: '已新增' });
            }
            setDialogOpen(false);
            await refresh();
        } catch (err) {
            notifications.show({
                color: 'red',
                title: '保存失败',
                message: (err as Error)?.message ?? '请检查参数',
            });
        } finally {
            setBusy(false);
        }
    }, [editing, form, refresh]);
    return (
        <Layout>
            <Stack gap="md">
                <Group justify="space-between">
                    <Title order={4}>远程桌面</Title>
                    <Group gap="xs">
                        <Button variant="default" onClick={() => void refresh()} loading={loading}>
                            刷新
                        </Button>
                        <Button onClick={() => openDialog()}>新增目标</Button>
                    </Group>
                </Group>

                <Alert color="blue" variant="light">
                    平台只做字节中继：目标机需已装并启动 xrdp / tigervnc-server（见《远程桌面目标机安装与安全配置清单》）；
                    3389 / 590x 只允许平台后端访问，不要暴露公网。
                </Alert>

                <Group align="flex-start" gap="md" wrap="nowrap">
                    <ScrollArea w={380} h={540} type="auto">
                        {loading ? (
                            <Center h={120}>
                                <Loader size="sm" />
                            </Center>
                        ) : targets.length === 0 ? (
                            <Text size="sm" c="dimmed">
                                暂无目标，点右上角「新增目标」。
                            </Text>
                        ) : (
                            <Table highlightOnHover verticalSpacing="xs">
                                <Table.Thead>
                                    <Table.Tr>
                                        <Table.Th>名称</Table.Th>
                                        <Table.Th>协议</Table.Th>
                                        <Table.Th>地址</Table.Th>
                                        <Table.Th>操作</Table.Th>
                                    </Table.Tr>
                                </Table.Thead>
                                <Table.Tbody>
                                    {targets.map((target) => (
                                        <Table.Tr
                                            key={target.id}
                                            onClick={() => setSelected(target)}
                                            style={{
                                                cursor: 'pointer',
                                                background:
                                                    selected?.id === target.id
                                                        ? 'var(--mantine-color-dark-6)'
                                                        : undefined,
                                            }}
                                        >
                                            <Table.Td>
                                                <Stack gap={2}>
                                                    <Text size="sm" fw={500}>
                                                        {target.name}
                                                    </Text>
                                                    <Group gap={4}>
                                                        {target.view_only && (
                                                            <Badge size="xs" color="gray">
                                                                只读
                                                            </Badge>
                                                        )}
                                                        {!target.enabled && (
                                                            <Badge size="xs" color="red">
                                                                已停用
                                                            </Badge>
                                                        )}
                                                        {target.has_credential && (
                                                            <Badge size="xs" color="blue">
                                                                已存凭证
                                                            </Badge>
                                                        )}
                                                    </Group>
                                                </Stack>
                                            </Table.Td>
                                            <Table.Td>
                                                <Badge
                                                    size="xs"
                                                    color={target.protocol === 'rdp' ? 'indigo' : 'teal'}
                                                >
                                                    {target.protocol.toUpperCase()}
                                                </Badge>
                                            </Table.Td>
                                            <Table.Td>
                                                <Text size="xs">
                                                    {target.host}:{target.port}
                                                </Text>
                                            </Table.Td>
                                            <Table.Td>
                                                <Group gap={4} wrap="nowrap">
                                                    <Button
                                                        size="compact-xs"
                                                        loading={busy}
                                                        onClick={(event) => {
                                                            event.stopPropagation();
                                                            void connect(target);
                                                        }}
                                                    >
                                                        连接
                                                    </Button>
                                                    <Button
                                                        size="compact-xs"
                                                        variant="default"
                                                        onClick={(event) => {
                                                            event.stopPropagation();
                                                            void probe(target);
                                                        }}
                                                    >
                                                        测试
                                                    </Button>
                                                    <Button
                                                        size="compact-xs"
                                                        variant="subtle"
                                                        onClick={(event) => {
                                                            event.stopPropagation();
                                                            openDialog(target);
                                                        }}
                                                    >
                                                        编辑
                                                    </Button>
                                                </Group>
                                            </Table.Td>
                                        </Table.Tr>
                                    ))}
                                </Table.Tbody>
                            </Table>
                        )}
                    </ScrollArea>
                    <Stack style={{ flex: 1, minWidth: 0 }} gap="xs">
                        <Group justify="space-between">
                            <Text size="sm" c="dimmed">
                                {selected ? `${selected.name} · ${selected.host}:${selected.port}` : '未选择目标'}
                            </Text>
                            <Group gap="xs">
                                <Badge
                                    size="sm"
                                    color={
                                        status === 'connected'
                                            ? 'green'
                                            : status === 'connecting'
                                              ? 'yellow'
                                              : 'gray'
                                    }
                                >
                                    {status || 'idle'}
                                </Badge>
                                <Button
                                    size="compact-sm"
                                    variant="default"
                                    disabled={!session}
                                    onClick={() => void disconnect()}
                                >
                                    断开
                                </Button>
                            </Group>
                        </Group>
                        {session && wsUrl ? (
                            <DesktopViewer
                                wsUrl={wsUrl}
                                protocol={session.protocol}
                                viewOnly={session.view_only}
                                host={session.host}
                                port={session.port}
                                vncPassword={session.vnc_password ?? null}
                                rdpUsername={sessionCreds?.username ?? null}
                                rdpPassword={sessionCreds?.password ?? null}
                                rdpDomain={sessionCreds?.domain ?? null}
                                rdpAuthToken={session.rdp_auth_token ?? null}
                                onStatus={setStatus}
                            />
                        ) : (
                            <Center
                                h={540}
                                style={{ border: '1px dashed var(--mantine-color-dark-4)' }}
                            >
                                <Text size="sm" c="dimmed">
                                    从左侧选择目标并点击「连接」
                                </Text>
                            </Center>
                        )}
                    </Stack>
                </Group>
            </Stack>
            <Modal
                opened={dialogOpen}
                onClose={() => setDialogOpen(false)}
                title={editing ? '编辑远程桌面目标' : '新增远程桌面目标'}
                size="lg"
            >
                <Stack gap="sm">
                    <TextInput
                        label="目标别名"
                        required
                        value={form.name ?? ''}
                        onChange={(event) => setForm({ ...form, name: event.currentTarget.value })}
                    />
                    <Select
                        label="协议"
                        data={[
                            { value: 'vnc', label: 'VNC（noVNC 渲染）' },
                            { value: 'rdp', label: 'RDP（IronRDP WASM）' },
                        ]}
                        value={String(form.protocol ?? 'vnc')}
                        onChange={(value) => {
                            const protocol = value ?? 'vnc';
                            setForm({ ...form, protocol, port: protocol === 'rdp' ? 3389 : 5900 });
                        }}
                    />
                    <Group grow>
                        <TextInput
                            label="目标地址"
                            required
                            placeholder="10.20.1.31"
                            value={form.host ?? ''}
                            onChange={(event) => setForm({ ...form, host: event.currentTarget.value })}
                        />
                        <NumberInput
                            label="端口"
                            min={1}
                            max={65535}
                            value={form.port ?? undefined}
                            onChange={(value) =>
                                setForm({ ...form, port: typeof value === 'number' ? value : null })
                            }
                        />
                    </Group>
                    <PasswordInput
                        label="VNC 密码（可选，平台代管）"
                        description="留空表示不保存，打开会话时由用户输入"
                        value={form.password ?? ''}
                        onChange={(event) =>
                            setForm({ ...form, password: event.currentTarget.value })
                        }
                    />
                    <Group grow>
                        <NumberInput
                            label="单目标并发上限"
                            min={1}
                            max={50}
                            value={form.max_sessions ?? 3}
                            onChange={(value) =>
                                setForm({
                                    ...form,
                                    max_sessions: typeof value === 'number' ? value : 3,
                                })
                            }
                        />
                        <NumberInput
                            label="连接超时（秒）"
                            min={1}
                            max={120}
                            value={form.connect_timeout_secs ?? 10}
                            onChange={(value) =>
                                setForm({
                                    ...form,
                                    connect_timeout_secs: typeof value === 'number' ? value : 10,
                                })
                            }
                        />
                    </Group>
                    <Group gap="lg">
                        <Switch
                            label="只读（前端承诺）"
                            checked={Boolean(form.view_only)}
                            onChange={(event) =>
                                setForm({ ...form, view_only: event.currentTarget.checked })
                            }
                        />
                        <Switch
                            label="启用"
                            checked={form.enabled !== false}
                            onChange={(event) =>
                                setForm({ ...form, enabled: event.currentTarget.checked })
                            }
                        />
                    </Group>
                    <TextInput
                        label="备注"
                        value={form.description ?? ''}
                        onChange={(event) =>
                            setForm({ ...form, description: event.currentTarget.value })
                        }
                    />
                    <Group justify="space-between">
                        <Group>
                            {editing && (
                                <Button
                                    color="red"
                                    variant="subtle"
                                    onClick={() => {
                                        const target = editing;
                                        setDialogOpen(false);
                                        if (target) void remove(target);
                                    }}
                                >
                                    删除
                                </Button>
                            )}
                        </Group>
                        <Group gap="xs">
                            <Button variant="default" onClick={() => setDialogOpen(false)}>
                                取消
                            </Button>
                            <Button loading={busy} onClick={() => void save()}>
                                保存
                            </Button>
                        </Group>
                    </Group>
                </Stack>
            </Modal>
            <Modal opened={pwdOpen} onClose={() => setPwdOpen(false)} title="输入 VNC 密码" size="sm">
                <Stack gap="sm">
                    <Text size="xs" c="dimmed">
                        该目标未在平台保存凭证；密码只在本次连接使用，不落库、不进日志。
                    </Text>
                    <PasswordInput
                        label="VNC 密码"
                        value={pwd}
                        onChange={(event) => setPwd(event.currentTarget.value)}
                        data-autofocus
                    />
                    <Group justify="flex-end">
                        <Button variant="default" onClick={() => setPwdOpen(false)}>
                            取消
                        </Button>
                        <Button
                            loading={busy}
                            onClick={() => {
                                const target = selected;
                                setPwdOpen(false);
                                if (target) void doOpen(target, { vncPassword: pwd || undefined });
                            }}
                        >
                            连接
                        </Button>
                    </Group>
                </Stack>
            </Modal>
            <Modal
                opened={rdpCredOpen}
                onClose={() => setRdpCredOpen(false)}
                title="输入 RDP 登录凭据"
                size="sm"
            >
                <Stack gap="sm">
                    <Text size="xs" c="dimmed">
                        平台不保存 RDP 凭证（实施方案 §10.3）：用户名 / 密码只留在本页内存，随会话结束丢弃，
                        不落库、不进日志、不经后端转发。
                    </Text>
                    <TextInput
                        label="用户名"
                        required
                        value={rdpUser}
                        onChange={(event) => setRdpUser(event.currentTarget.value)}
                        data-autofocus
                    />
                    <PasswordInput
                        label="密码"
                        required
                        value={rdpPwd}
                        onChange={(event) => setRdpPwd(event.currentTarget.value)}
                    />
                    <TextInput
                        label="域（可选）"
                        value={rdpDomain}
                        onChange={(event) => setRdpDomain(event.currentTarget.value)}
                    />
                    <Group justify="flex-end">
                        <Button variant="default" onClick={() => setRdpCredOpen(false)}>
                            取消
                        </Button>
                        <Button
                            loading={busy}
                            disabled={!rdpUser || !rdpPwd}
                            onClick={() => {
                                const target = selected;
                                setRdpCredOpen(false);
                                if (target) {
                                    void doOpen(target, {
                                        rdp: { username: rdpUser, password: rdpPwd, domain: rdpDomain },
                                    });
                                }
                            }}
                        >
                            连接
                        </Button>
                    </Group>
                </Stack>
            </Modal>
        </Layout>
    );
}
