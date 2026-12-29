'use client';

import React, { useCallback, useEffect, useMemo, useState } from 'react';
import Layout from '@/components/Layout';
import {
    Alert, Badge, Button, Card, Center, Group, Loader, Modal, Select, Stack, Table, Text, Title,
} from '@mantine/core';
import { notifications } from '@mantine/notifications';
import { IconRefresh, IconTrash } from '@tabler/icons-react';
import { getScadaEdges, type ScadaEdgeView } from '@/services/scadaEdgeService';
import {
    cancelScadaOrchestrationRun, getScadaOrchestrationRun, getScadaOrchestrationRuns,
    type ScadaOrchestrationRunDetailView, type ScadaOrchestrationRunView,
} from '@/services/scadaOrchestrationService';

const STATUS_OPTIONS = [
    { value: 'queued', label: 'queued' },
    { value: 'running', label: 'running' },
    { value: 'success', label: 'success' },
    { value: 'failed', label: 'failed' },
    { value: 'cancelled', label: 'cancelled' },
    { value: 'timeout', label: 'timeout' },
];

function statusColor(status?: string | null): string {
    switch (status) {
        case 'success': return 'green';
        case 'failed': case 'timeout': return 'red';
        case 'running': return 'blue';
        case 'queued': return 'yellow';
        default: return 'gray';
    }
}

export default function ScadaOrchestrationRunsPage() {
    const [edges, setEdges] = useState<ScadaEdgeView[]>([]);
    const [edgeId, setEdgeId] = useState<string | null>(null);
    const [status, setStatus] = useState<string | null>(null);
    const [rows, setRows] = useState<ScadaOrchestrationRunView[]>([]);
    const [loading, setLoading] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const [busy, setBusy] = useState<string | null>(null);
    const [detailOpen, setDetailOpen] = useState(false);
    const [detail, setDetail] = useState<ScadaOrchestrationRunDetailView | null>(null);

    const edgeOptions = useMemo(() => edges.map((e) => ({ value: e.id, label: e.edge_name + ' (' + e.edge_code + ')' })), [edges]);
    const edgeName = (id: string) => edges.find((e) => e.id === id)?.edge_name || id;

    const loadEdges = useCallback(async () => {
        try { setEdges(await getScadaEdges()); } catch (err) { setError(err instanceof Error ? err.message : String(err)); }
    }, []);
    const loadRows = useCallback(async () => {
        try {
            setLoading(true);
            setError(null);
            setRows(await getScadaOrchestrationRuns({
                edgeId: edgeId || undefined,
                status: status || undefined,
                limit: 100,
            }));
        } catch (err) { setError(err instanceof Error ? err.message : String(err)); }
        finally { setLoading(false); }
    }, [edgeId, status]);

    useEffect(() => { void loadEdges(); }, [loadEdges]);
    useEffect(() => {
        void loadRows();
        const timer = window.setInterval(() => { void loadRows(); }, 3000);
        return () => window.clearInterval(timer);
    }, [loadRows]);

    const openDetail = async (taskId: string) => {
        try {
            setBusy('detail-' + taskId);
            const data = await getScadaOrchestrationRun(taskId);
            setDetail(data);
            setDetailOpen(true);
        } catch (err) {
            notifications.show({ color: 'red', title: '加载执行详情失败', message: err instanceof Error ? err.message : String(err) });
        } finally { setBusy(null); }
    };
    const cancelRun = async (taskId: string) => {
        if (!window.confirm('确认取消任务 ' + taskId + '？')) return;
        try {
            setBusy('cancel-' + taskId);
            await cancelScadaOrchestrationRun(taskId);
            notifications.show({ color: 'green', title: '已请求取消', message: taskId });
            await loadRows();
            if (detail?.run.task_id === taskId) setDetail(await getScadaOrchestrationRun(taskId));
        } catch (err) {
            notifications.show({ color: 'red', title: '取消失败', message: err instanceof Error ? err.message : String(err) });
        } finally { setBusy(null); }
    };    return (
        <Layout>
            <Stack gap="lg">
                <Group justify="space-between">
                    <Title order={3}>SCADA · 编排执行记录</Title>
                    <Group gap="xs">
                        <Select placeholder="全部边缘节点" clearable value={edgeId} onChange={setEdgeId} data={edgeOptions} w={220} />
                        <Select placeholder="全部状态" clearable value={status} onChange={setStatus} data={STATUS_OPTIONS} w={160} />
                        <Button variant="default" leftSection={<IconRefresh size={16} />} loading={loading} onClick={loadRows}>刷新</Button>
                    </Group>
                </Group>
                {error && <Alert color="red" title="加载失败">{error}</Alert>}
                <Card withBorder p="sm">
                    {rows.length === 0 ? (
                        <Center py="xl"><Text c="dimmed">暂无执行记录</Text></Center>
                    ) : (
                        <Table.ScrollContainer minWidth={1100}>
                            <Table striped highlightOnHover withTableBorder>
                                <Table.Thead><Table.Tr>
                                    <Table.Th>Task ID</Table.Th><Table.Th>编排编码</Table.Th><Table.Th>边缘节点</Table.Th>
                                    <Table.Th>状态</Table.Th><Table.Th>版本</Table.Th><Table.Th>开始</Table.Th><Table.Th>结束</Table.Th><Table.Th>操作</Table.Th>
                                </Table.Tr></Table.Thead>
                                <Table.Tbody>{rows.map((row) => (
                                    <Table.Tr key={row.id}>
                                        <Table.Td><Text size="xs" ff="monospace">{row.task_id}</Text></Table.Td>
                                        <Table.Td><Text size="xs" ff="monospace">{row.orchestration_code}</Text></Table.Td>
                                        <Table.Td><Text size="xs">{edgeName(row.edge_id)}</Text></Table.Td>
                                        <Table.Td><Badge size="xs" variant="light" color={statusColor(row.status)}>{row.status || 'unknown'}</Badge></Table.Td>
                                        <Table.Td><Text size="xs">v{row.definition_version ?? '—'}</Text></Table.Td>
                                        <Table.Td><Text size="xs" c="dimmed">{row.started_at || '—'}</Text></Table.Td>
                                        <Table.Td><Text size="xs" c="dimmed">{row.finished_at || '—'}</Text></Table.Td>
                                        <Table.Td><Group gap={4} wrap="nowrap">
                                            <Button size="compact-xs" variant="subtle" loading={busy === 'detail-' + row.task_id} onClick={() => openDetail(row.task_id)}>详情</Button>
                                            {row.status === 'running' || row.status === 'queued' ? (
                                                <Button size="compact-xs" variant="subtle" color="red" leftSection={<IconTrash size={14} />} loading={busy === 'cancel-' + row.task_id} onClick={() => cancelRun(row.task_id)}>取消</Button>
                                            ) : null}
                                        </Group></Table.Td>
                                    </Table.Tr>
                                ))}</Table.Tbody>
                            </Table>
                        </Table.ScrollContainer>
                    )}
                </Card>

                <Modal opened={detailOpen} onClose={() => setDetailOpen(false)} size="xl" title={'执行详情' + (detail ? ' · ' + detail.run.task_id : '')}>
                    {!detail ? (
                        <Center py="xl"><Loader size="sm" /></Center>
                    ) : (
                        <Stack gap="md">
                            <Table withTableBorder>
                                <Table.Tbody>
                                    <Table.Tr><Table.Td w={140}><Text size="xs" c="dimmed">任务 ID</Text></Table.Td><Table.Td><Text size="xs" ff="monospace">{detail.run.task_id}</Text></Table.Td></Table.Tr>
                                    <Table.Tr><Table.Td><Text size="xs" c="dimmed">编排编码</Text></Table.Td><Table.Td>{detail.run.orchestration_code}</Table.Td></Table.Tr>
                                    <Table.Tr><Table.Td><Text size="xs" c="dimmed">状态</Text></Table.Td><Table.Td><Badge variant="light" color={statusColor(detail.run.status)}>{detail.run.status || 'unknown'}</Badge></Table.Td></Table.Tr>
                                    <Table.Tr><Table.Td><Text size="xs" c="dimmed">定义 Hash</Text></Table.Td><Table.Td><Text size="xs" ff="monospace">{detail.run.definition_hash || '—'}</Text></Table.Td></Table.Tr>
                                    <Table.Tr><Table.Td><Text size="xs" c="dimmed">触发来源</Text></Table.Td><Table.Td>{detail.run.trigger_type || '—'}</Table.Td></Table.Tr>
                                    <Table.Tr><Table.Td><Text size="xs" c="dimmed">错误</Text></Table.Td><Table.Td><Text size="xs" c="red">{detail.run.error || '—'}</Text></Table.Td></Table.Tr>
                                </Table.Tbody>
                            </Table>
                            <Text fw={600} size="sm">步骤（{detail.steps.length}）</Text>
                            {detail.steps.length === 0 ? <Text size="xs" c="dimmed">暂无步骤事件（由 EdgeCtrl 推送）</Text> : (
                                <Table withTableBorder>
                                    <Table.Thead><Table.Tr><Table.Th>Step</Table.Th><Table.Th>类型</Table.Th><Table.Th>状态</Table.Th><Table.Th>输出/错误</Table.Th></Table.Tr></Table.Thead>
                                    <Table.Tbody>{detail.steps.map((s) => (
                                        <Table.Tr key={s.id}>
                                            <Table.Td><Text size="xs" ff="monospace">{s.step_id}</Text></Table.Td>
                                            <Table.Td><Text size="xs">{s.step_type || '—'}</Text></Table.Td>
                                            <Table.Td><Badge size="xs" variant="light" color={statusColor(s.status)}>{s.status}</Badge></Table.Td>
                                            <Table.Td><Text size="xs" ff="monospace">{s.error || (s.output_json != null ? JSON.stringify(s.output_json) : '—')}</Text></Table.Td>
                                        </Table.Tr>
                                    ))}</Table.Tbody>
                                </Table>
                            )}
                            <Text fw={600} size="sm">事件（{detail.events.length}）</Text>
                            {detail.events.length === 0 ? <Text size="xs" c="dimmed">暂无事件</Text> : (
                                <Table withTableBorder>
                                    <Table.Thead><Table.Tr><Table.Th>Seq</Table.Th><Table.Th>类型</Table.Th><Table.Th>Payload</Table.Th><Table.Th>时间</Table.Th></Table.Tr></Table.Thead>
                                    <Table.Tbody>{detail.events.map((ev) => (
                                        <Table.Tr key={ev.id}>
                                            <Table.Td><Text size="xs">{ev.seq ?? '—'}</Text></Table.Td>
                                            <Table.Td><Text size="xs" ff="monospace">{ev.event_type}</Text></Table.Td>
                                            <Table.Td><Text size="xs" ff="monospace">{ev.payload != null ? JSON.stringify(ev.payload) : '—'}</Text></Table.Td>
                                            <Table.Td><Text size="xs" c="dimmed">{ev.ts || '—'}</Text></Table.Td>
                                        </Table.Tr>
                                    ))}</Table.Tbody>
                                </Table>
                            )}
                            <Group justify="flex-end">
                                {(detail.run.status === 'running' || detail.run.status === 'queued') && (
                                    <Button variant="light" color="red" leftSection={<IconTrash size={16} />} loading={busy === 'cancel-' + detail.run.task_id} onClick={() => cancelRun(detail.run.task_id)}>取消任务</Button>
                                )}
                                <Button variant="default" onClick={() => setDetailOpen(false)}>关闭</Button>
                            </Group>
                        </Stack>
                    )}
                </Modal>
            </Stack>
        </Layout>
    );
}