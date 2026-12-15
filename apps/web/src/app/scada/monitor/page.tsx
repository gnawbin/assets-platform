'use client';

import React, { useCallback, useEffect, useState } from 'react';
import Layout from '@/components/Layout';
import { Alert, Badge, Button, Card, Center, Group, Loader, Stack, Table, Text, TextInput, Title } from '@mantine/core';
import { IconRefresh } from '@tabler/icons-react';
import { getScadaPointsLive, type ScadaPointLiveView } from '@/services/scadaService';

export default function ScadaMonitorPage() {
    const [rows, setRows] = useState<ScadaPointLiveView[]>([]);
    const [filter, setFilter] = useState('');
    const [loading, setLoading] = useState(false);
    const [error, setError] = useState<string | null>(null);

    const load = useCallback(async () => {
        try {
            setLoading(true);
            setError(null);
            const ids = filter.split(',').map((s) => s.trim()).filter((s) => s.length > 0);
            setRows(await getScadaPointsLive(ids.length ? ids : undefined));
        } catch (err) {
            setError(err instanceof Error ? err.message : String(err));
        } finally {
            setLoading(false);
        }
    }, [filter]);

    useEffect(() => {
        void load();
        const timer = window.setInterval(() => { void load(); }, 2000);
        return () => window.clearInterval(timer);
    }, [load]);

    return (
        <Layout>
            <Stack gap="lg">
                <Group justify="space-between">
                    <Title order={3}>SCADA · 实时数据</Title>
                    <Group gap="xs">
                        <TextInput placeholder="按点位 ID 过滤（逗号分隔）" value={filter} onChange={(e) => setFilter(e.currentTarget.value)} w={260} />
                        <Button variant="default" leftSection={<IconRefresh size={16} />} loading={loading} onClick={load}>刷新</Button>
                    </Group>
                </Group>
                {error && <Alert color="red" title="加载失败">{error}</Alert>}
                <Card withBorder p="sm">
                    {rows.length === 0 ? (
                        <Center py="xl"><Text c="dimmed">暂无实时数据（需 EdgeCtrl 通过 ingest 推送点位值）</Text></Center>
                    ) : (
                        <Table.ScrollContainer minWidth={800}>
                            <Table striped highlightOnHover withTableBorder>
                                <Table.Thead><Table.Tr>
                                    <Table.Th>点位 ID</Table.Th><Table.Th>值</Table.Th><Table.Th>原始值</Table.Th>
                                    <Table.Th>质量码</Table.Th><Table.Th>时间戳</Table.Th>
                                </Table.Tr></Table.Thead>
                                <Table.Tbody>{rows.map((row) => (
                                    <Table.Tr key={row.point_id}>
                                        <Table.Td><Text size="xs" ff="monospace">{row.point_id}</Text></Table.Td>
                                        <Table.Td><Text size="xs" ff="monospace">{typeof row.value === 'object' ? JSON.stringify(row.value) : String(row.value)}</Text></Table.Td>
                                        <Table.Td><Text size="xs" ff="monospace">{row.raw ?? '—'}</Text></Table.Td>
                                        <Table.Td><Badge color={row.quality === 'good' ? 'green' : row.quality === 'bad' ? 'red' : 'yellow'} variant="light">{row.quality}</Badge></Table.Td>
                                        <Table.Td><Text size="xs" c="dimmed">{row.ts || '—'}</Text></Table.Td>
                                    </Table.Tr>
                                ))}</Table.Tbody>
                            </Table>
                        </Table.ScrollContainer>
                    )}
                </Card>
                {loading && <Loader size="xs" />}
            </Stack>
        </Layout>
    );
}