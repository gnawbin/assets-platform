'use client';

import React, { useCallback, useEffect, useState } from 'react';
import Layout from '@/components/Layout';
import { Alert, Badge, Button, Card, Center, Group, Loader, Select, Stack, Table, Text, Title } from '@mantine/core';
import { IconRefresh } from '@tabler/icons-react';
import { getScadaAlarms, type ScadaEdgeAlarmView } from '@/services/scadaAlarmService';

function levelColor(level?: string | null): string {
    switch ((level || '').toLowerCase()) {
        case 'critical': case 'emergency': return 'red';
        case 'high': case 'major': return 'orange';
        case 'warning': case 'warn': return 'yellow';
        default: return 'blue';
    }
}

export default function ScadaAlarmsPage() {
    const [rows, setRows] = useState<ScadaEdgeAlarmView[]>([]);
    const [stateFilter, setStateFilter] = useState<string | null>('active');
    const [levelFilter, setLevelFilter] = useState<string | null>(null);
    const [loading, setLoading] = useState(false);
    const [error, setError] = useState<string | null>(null);

    const loadRows = useCallback(async (silent = false) => {
        try {
            if (!silent) setLoading(true);
            setError(null);
            setRows(await getScadaAlarms({
                state: stateFilter || undefined,
                level: levelFilter || undefined,
                limit: 200,
            }));
        } catch (err) { setError(err instanceof Error ? err.message : String(err)); }
        finally { if (!silent) setLoading(false); }
    }, [stateFilter, levelFilter]);

    useEffect(() => {
        void loadRows();
        const timer = setInterval(() => { void loadRows(true); }, 4000);
        return () => clearInterval(timer);
    }, [loadRows]);

    return (
        <Layout>
            <Stack gap="lg">
                <Group justify="space-between">
                    <Title order={3}>SCADA · 告警日志</Title>
                    <Group gap="xs">
                        <Select placeholder="全部状态" clearable value={stateFilter} onChange={setStateFilter} data={[{ value: 'active', label: 'active（未恢复）' }, { value: 'recovered', label: 'recovered（已恢复）' }]} w={190} />
                        <Select placeholder="全部级别" clearable value={levelFilter} onChange={setLevelFilter} data={[{ value: 'critical', label: 'critical' }, { value: 'high', label: 'high' }, { value: 'warning', label: 'warning' }, { value: 'info', label: 'info' }]} w={150} />
                        <Button variant="default" leftSection={<IconRefresh size={16} />} loading={loading} onClick={() => loadRows()}>刷新</Button>
                    </Group>
                </Group>
                {error && <Alert color="red" title="加载失败">{error}</Alert>}
                <Alert color="blue" title="告警来源">由 EdgeCtrl ingest 推送的告警事件落库 `scada_edge_alarm`（按 event_id 幂等 upsert，恢复事件回填 state/recovered_at）。页面每 4 秒轮询，筛选条件变化立即刷新。</Alert>
                <Card withBorder p="sm">
                    {loading ? (
                        <Center py="xl"><Loader size="sm" /></Center>
                    ) : rows.length === 0 ? (
                        <Center py="xl"><Text c="dimmed">暂无告警记录</Text></Center>
                    ) : (
                        <Table.ScrollContainer minWidth={1100}>
                            <Table striped highlightOnHover withTableBorder>
                                <Table.Thead><Table.Tr>
                                    <Table.Th>事件 ID</Table.Th><Table.Th>级别</Table.Th><Table.Th>状态</Table.Th><Table.Th>告警内容</Table.Th>
                                    <Table.Th>设备</Table.Th><Table.Th>点位</Table.Th><Table.Th>发生时间</Table.Th><Table.Th>恢复时间</Table.Th>
                                </Table.Tr></Table.Thead>
                                <Table.Tbody>{rows.map((row) => (
                                    <Table.Tr key={row.id}>
                                        <Table.Td><Text size="xs" ff="monospace">{row.event_id}</Text></Table.Td>
                                        <Table.Td><Badge size="xs" variant="light" color={levelColor(row.level)}>{(row.level || 'info').toUpperCase()}</Badge></Table.Td>
                                        <Table.Td><Badge size="xs" variant="light" color={row.state === 'recovered' ? 'green' : 'red'}>{row.state || 'active'}</Badge></Table.Td>
                                        <Table.Td><Text size="xs">{row.message || '—'}</Text></Table.Td>
                                        <Table.Td><Text size="xs" ff="monospace">{row.device_id || '—'}</Text></Table.Td>
                                        <Table.Td><Text size="xs" ff="monospace">{row.point_id || '—'}</Text></Table.Td>
                                        <Table.Td><Text size="xs" c="dimmed">{row.occurred_at || '—'}</Text></Table.Td>
                                        <Table.Td><Text size="xs" c="dimmed">{row.recovered_at || '—'}</Text></Table.Td>
                                    </Table.Tr>
                                ))}</Table.Tbody>
                            </Table>
                        </Table.ScrollContainer>
                    )}
                </Card>
            </Stack>
        </Layout>
    );
}