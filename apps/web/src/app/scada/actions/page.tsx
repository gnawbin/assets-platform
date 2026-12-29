'use client';

import React, { useCallback, useEffect, useState } from 'react';
import Layout from '@/components/Layout';
import {
    Alert, Badge, Button, Card, Center, Group, Loader, Modal, Select, Stack, Table, Text, Textarea, TextInput, Title,
} from '@mantine/core';
import { notifications } from '@mantine/notifications';
import { IconPencil, IconRefresh } from '@tabler/icons-react';
import {
    createScadaAction, getScadaActions, type ScadaActionLogView,
} from '@/services/scadaActionService';

function parseValue(text: string): unknown {
    const trimmed = text.trim();
    if (trimmed === '') return '';
    if (trimmed === 'true') return true;
    if (trimmed === 'false') return false;
    if (trimmed.startsWith('{') || trimmed.startsWith('[')) {
        try { return JSON.parse(trimmed); } catch { return trimmed; }
    }
    const n = Number(trimmed);
    if (!Number.isNaN(n) && Number.isFinite(n)) return n;
    return trimmed;
}

function resultColor(result?: string | null): string {
    switch (result) {
        case 'success': return 'green';
        case 'failed': case 'rejected': return 'red';
        case 'pending': return 'yellow';
        default: return 'gray';
    }
}

function newRequestId(): string {
    try {
        if (typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function') return crypto.randomUUID();
    } catch { /* ignore */ }
    return 'ui-' + Date.now() + '-' + Math.floor(Math.random() * 10000);
}

export default function ScadaActionsPage() {
    const [rows, setRows] = useState<ScadaActionLogView[]>([]);
    const [resultFilter, setResultFilter] = useState<string | null>(null);
    const [loading, setLoading] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const [busy, setBusy] = useState<string | null>(null);
    const [modalOpen, setModalOpen] = useState(false);
    const [form, setForm] = useState({ point_id: '', screen_id: '', value_text: '', client_request_id: '' });

    const loadRows = useCallback(async (filter?: string | null) => {
        try {
            setLoading(true);
            setError(null);
            setRows(await getScadaActions({ result: filter || undefined, limit: 150 }));
        } catch (err) { setError(err instanceof Error ? err.message : String(err)); }
        finally { setLoading(false); }
    }, []);

    useEffect(() => { void loadRows(resultFilter); }, [resultFilter, loadRows]);

    const openCreate = () => {
        setForm({ point_id: '', screen_id: '', value_text: '', client_request_id: newRequestId() });
        setModalOpen(true);
    };
    const submit = async () => {
        if (!form.point_id.trim()) {
            notifications.show({ color: 'red', title: '请填写点位 ID', message: '' }); return;
        }
        try {
            setBusy('submit');
            const res = await createScadaAction({
                point_id: form.point_id.trim(),
                screen_id: form.screen_id.trim() || null,
                value: parseValue(form.value_text),
                client_request_id: form.client_request_id.trim() || null,
            });
            notifications.show({
                color: res.result === 'success' ? 'green' : res.result === 'failed' ? 'red' : 'yellow',
                title: '控制结果：' + res.result,
                message: res.message || ('log_id=' + res.log_id),
            });
            setModalOpen(false);
            await loadRows(resultFilter);
        } catch (err) {
            notifications.show({ color: 'red', title: '控制被拒绝或失败', message: err instanceof Error ? err.message : String(err) });
            await loadRows(resultFilter);
        } finally { setBusy(null); }
    };    return (
        <Layout>
            <Stack gap="lg">
                <Group justify="space-between">
                    <Title order={3}>SCADA · 控制审计</Title>
                    <Group gap="xs">
                        <Select placeholder="全部结果" clearable value={resultFilter} onChange={setResultFilter} data={[{ value: 'success', label: 'success' }, { value: 'failed', label: 'failed' }, { value: 'rejected', label: 'rejected' }, { value: 'pending', label: 'pending' }]} w={160} />
                        <Button variant="default" leftSection={<IconRefresh size={16} />} loading={loading} onClick={() => loadRows(resultFilter)}>刷新</Button>
                        <Button leftSection={<IconPencil size={16} />} onClick={openCreate}>发起控制</Button>
                    </Group>
                </Group>
                {error && <Alert color="red" title="加载失败">{error}</Alert>}
                <Alert color="blue" title="控制闸门">写点需同时满足：环境开关 `SCADA_CONTROL_ENABLED=true`、权限 `scada:control:write`、设备 `write_enabled=1`、点位 `access=rw/w`、值在 `[min_value, max_value]`；全部尝试（含拒绝）写入 `scada_command_log`。</Alert>
                <Card withBorder p="sm">
                    {loading ? (
                        <Center py="xl"><Loader size="sm" /></Center>
                    ) : rows.length === 0 ? (
                        <Center py="xl"><Text c="dimmed">暂无控制审计记录</Text></Center>
                    ) : (
                        <Table.ScrollContainer minWidth={1200}>
                            <Table striped highlightOnHover withTableBorder>
                                <Table.Thead><Table.Tr>
                                    <Table.Th>Log ID</Table.Th><Table.Th>点位</Table.Th><Table.Th>设备</Table.Th><Table.Th>请求值</Table.Th>
                                    <Table.Th>结果</Table.Th><Table.Th>操作人</Table.Th><Table.Th>请求 ID</Table.Th><Table.Th>时间</Table.Th><Table.Th>错误/备注</Table.Th>
                                </Table.Tr></Table.Thead>
                                <Table.Tbody>{rows.map((row) => (
                                    <Table.Tr key={row.id}>
                                        <Table.Td><Text size="xs" ff="monospace">{row.id}</Text></Table.Td>
                                        <Table.Td><Text size="xs" ff="monospace">{row.point_key || row.point_id}</Text></Table.Td>
                                        <Table.Td><Text size="xs" ff="monospace">{row.device_id}</Text></Table.Td>
                                        <Table.Td><Text size="xs" ff="monospace">{row.request_value_text || (row.request_value != null ? JSON.stringify(row.request_value) : '—')}</Text></Table.Td>
                                        <Table.Td><Badge size="xs" variant="light" color={resultColor(row.result)}>{row.result || 'unknown'}</Badge></Table.Td>
                                        <Table.Td><Text size="xs">{row.operator_name || row.operator_id || '—'}</Text></Table.Td>
                                        <Table.Td><Text size="xs" ff="monospace">{row.client_request_id || '—'}</Text></Table.Td>
                                        <Table.Td><Text size="xs" c="dimmed">{row.requested_at || '—'}</Text></Table.Td>
                                        <Table.Td><Text size="xs" c={row.error_message ? 'red' : 'dimmed'}>{row.error_message || '—'}</Text></Table.Td>
                                    </Table.Tr>
                                ))}</Table.Tbody>
                            </Table>
                        </Table.ScrollContainer>
                    )}
                </Card>

                <Modal opened={modalOpen} onClose={() => setModalOpen(false)} size="lg" title="发起控制（写点位）">
                    <Stack gap="sm">
                        <TextInput label="点位 ID（平台 scada_point.id）" required value={form.point_id} onChange={(e) => setForm({ ...form, point_id: e.currentTarget.value })} />
                        <TextInput label="来源画面 ID（可选）" value={form.screen_id} onChange={(e) => setForm({ ...form, screen_id: e.currentTarget.value })} />
                        <Textarea label="写入值（数字/true/false/文本/JSON）" required minRows={3} value={form.value_text} onChange={(e) => setForm({ ...form, value_text: e.currentTarget.value })} placeholder="例如 50.0 或 true" />
                        <TextInput label="client_request_id（幂等键，重复提交不会重复下发）" value={form.client_request_id} onChange={(e) => setForm({ ...form, client_request_id: e.currentTarget.value })} />
                        <Text size="xs" c="dimmed">提交前请确认现场安全；控制是否放行取决于环境开关、权限、设备 write_enabled、点位 access 与范围校验。</Text>
                        <Group justify="flex-end"><Button variant="default" onClick={() => setModalOpen(false)}>取消</Button><Button color="red" loading={busy === 'submit'} onClick={submit}>确认写入</Button></Group>
                    </Stack>
                </Modal>
            </Stack>
        </Layout>
    );
}