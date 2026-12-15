'use client';

import React, { useCallback, useEffect, useState } from 'react';
import Layout from '@/components/Layout';
import {
    Alert, Badge, Button, Card, Center, Group, Loader, Modal, Stack, Switch,
    Table, Text, TextInput, Title,
} from '@mantine/core';
import { notifications } from '@mantine/notifications';
import {
    IconPencil, IconPlugConnected, IconPlus, IconRefresh, IconTrash,
} from '@tabler/icons-react';
import {
    createScadaEdge, deleteScadaEdge, getScadaEdges, syncScadaEdge, testScadaEdge, updateScadaEdge,
    type ScadaEdgeInput, type ScadaEdgeView,
} from '@/services/scadaEdgeService';

interface EdgeForm {
    edge_code: string;
    edge_name: string;
    base_url: string;
    edge_token: string;
    tls_verify: boolean;
    enabled: boolean;
}

const emptyForm = (): EdgeForm => ({
    edge_code: '',
    edge_name: '',
    base_url: 'https://',
    edge_token: '',
    tls_verify: true,
    enabled: true,
});

function toInput(form: EdgeForm): ScadaEdgeInput {
    const input: ScadaEdgeInput = {
        edge_code: form.edge_code.trim(),
        edge_name: form.edge_name.trim(),
        base_url: form.base_url.trim(),
        tls_verify: form.tls_verify ? 1 : 0,
        enabled: form.enabled ? 1 : 0,
    };
    if (form.edge_token.trim()) {
        input.edge_token = form.edge_token.trim();
    }
    return input;
}

export default function ScadaEdgesPage() {
    const [edges, setEdges] = useState<ScadaEdgeView[]>([]);
    const [loading, setLoading] = useState(true);
    const [error, setError] = useState<string | null>(null);
    const [modalOpen, setModalOpen] = useState(false);
    const [editingId, setEditingId] = useState<string | null>(null);
    const [form, setForm] = useState<EdgeForm>(emptyForm());
    const [busy, setBusy] = useState<string | null>(null);

    const loadData = useCallback(async () => {
        try {
            setLoading(true);
            setError(null);
            setEdges(await getScadaEdges());
        } catch (err) {
            setError(err instanceof Error ? err.message : String(err));
        } finally {
            setLoading(false);
        }
    }, []);

    useEffect(() => {
        void loadData();
    }, [loadData]);

    const openCreate = () => {
        setEditingId(null);
        setForm(emptyForm());
        setModalOpen(true);
    };

    const openEdit = (row: ScadaEdgeView) => {
        setEditingId(row.id);
        setForm({
            edge_code: row.edge_code,
            edge_name: row.edge_name,
            base_url: row.base_url,
            edge_token: '',
            tls_verify: row.tls_verify !== 0,
            enabled: row.enabled !== 0,
        });
        setModalOpen(true);
    };

    const handleSave = async () => {
        if (!form.edge_code.trim() || !form.edge_name.trim() || !form.base_url.trim()) {
            notifications.show({ color: 'red', title: '请填写编码、名称和 Base URL', message: '' });
            return;
        }
        try {
            setBusy('save');
            if (editingId) {
                await updateScadaEdge(editingId, toInput(form));
            } else {
                await createScadaEdge(toInput(form));
            }
            notifications.show({ color: 'green', title: editingId ? '边缘节点已更新' : '边缘节点已创建', message: '' });
            setModalOpen(false);
            await loadData();
        } catch (err) {
            notifications.show({ color: 'red', title: '保存失败', message: err instanceof Error ? err.message : String(err) });
        } finally {
            setBusy(null);
        }
    };

    const handleDelete = async (row: ScadaEdgeView) => {
        if (!window.confirm('确认删除边缘节点「' + row.edge_name + '」？')) return;
        try {
            setBusy('delete-' + row.id);
            await deleteScadaEdge(row.id);
            notifications.show({ color: 'green', title: '边缘节点已删除', message: '' });
            await loadData();
        } catch (err) {
            notifications.show({ color: 'red', title: '删除失败', message: err instanceof Error ? err.message : String(err) });
        } finally {
            setBusy(null);
        }
    };

    const handleTest = async (row: ScadaEdgeView) => {
        try {
            setBusy('test-' + row.id);
            const result = await testScadaEdge(row.id);
            notifications.show({
                color: result.ok ? 'green' : 'red',
                title: result.ok ? 'EdgeCtrl 连接正常' : 'EdgeCtrl 连接失败',
                message: result.message + (result.active_version != null ? '（配置版本 ' + result.active_version + '）' : ''),
            });
        } catch (err) {
            notifications.show({ color: 'red', title: '测试失败', message: err instanceof Error ? err.message : String(err) });
        } finally {
            setBusy(null);
        }
    };

    const handleSync = async (row: ScadaEdgeView) => {
        try {
            setBusy('sync-' + row.id);
            const result = await syncScadaEdge(row.id);
            notifications.show({
                color: result.runtime_status === 'reload_failed' ? 'red' : 'green',
                title: '配置同步完成',
                message: '版本 ' + (result.applied_version ?? '?') + ' / 状态 ' + (result.runtime_status || 'ok'),
            });
            await loadData();
        } catch (err) {
            notifications.show({ color: 'red', title: '配置同步失败', message: err instanceof Error ? err.message : String(err) });
        } finally {
            setBusy(null);
        }
    };
    return (
        <Layout>
            <Stack gap="lg">
                <Group justify="space-between">
                    <Title order={3}>SCADA · 边缘节点</Title>
                    <Group gap="xs">
                        <Button variant="default" leftSection={<IconRefresh size={16} />} onClick={loadData} loading={loading}>刷新</Button>
                        <Button leftSection={<IconPlus size={16} />} onClick={openCreate}>新增边缘节点</Button>
                    </Group>
                </Group>
                {error && <Alert color="red" title="加载失败">{error}</Alert>}
                <Card withBorder p="sm">
                    {loading ? (
                        <Center py="xl"><Loader size="sm" /></Center>
                    ) : edges.length === 0 ? (
                        <Center py="xl"><Text c="dimmed">暂无边缘节点，点击右上角「新增边缘节点」开始</Text></Center>
                    ) : (
                        <Table.ScrollContainer minWidth={1100}>
                            <Table striped highlightOnHover withTableBorder>
                                <Table.Thead>
                                    <Table.Tr>
                                        <Table.Th>编码</Table.Th>
                                        <Table.Th>名称</Table.Th>
                                        <Table.Th>Base URL</Table.Th>
                                        <Table.Th>启用</Table.Th>
                                        <Table.Th>配置版本</Table.Th>
                                        <Table.Th>运行态</Table.Th>
                                        <Table.Th>最近心跳</Table.Th>
                                        <Table.Th>操作</Table.Th>
                                    </Table.Tr>
                                </Table.Thead>
                                <Table.Tbody>
                                    {edges.map((row) => (
                                        <Table.Tr key={row.id}>
                                            <Table.Td><Text size="xs" ff="monospace">{row.edge_code}</Text></Table.Td>
                                            <Table.Td>{row.edge_name}</Table.Td>
                                            <Table.Td><Text size="xs" ff="monospace">{row.base_url}</Text></Table.Td>
                                            <Table.Td><Badge color={row.enabled ? 'green' : 'gray'} variant="light">{row.enabled ? '启用' : '禁用'}</Badge></Table.Td>
                                            <Table.Td>{row.active_version ?? 0}</Table.Td>
                                            <Table.Td><Badge color={row.runtime_status === 'ok' ? 'green' : row.runtime_status === 'reload_failed' ? 'red' : 'gray'} variant="light">{row.runtime_status || 'unknown'}</Badge></Table.Td>
                                            <Table.Td><Text size="xs" c="dimmed">{row.last_heartbeat_at || '—'}</Text></Table.Td>
                                            <Table.Td>
                                                <Group gap={4} wrap="nowrap">
                                                    <Button size="compact-xs" variant="light" leftSection={<IconPlugConnected size={14} />} loading={busy === 'test-' + row.id} onClick={() => handleTest(row)}>测试</Button>                                                    <Button size="compact-xs" variant="light" color="teal" leftSection={<IconRefresh size={14} />} loading={busy === 'sync-' + row.id} onClick={() => handleSync(row)}>同步</Button>
                                                    <Button size="compact-xs" variant="subtle" leftSection={<IconPencil size={14} />} onClick={() => openEdit(row)}>编辑</Button>
                                                    <Button size="compact-xs" variant="subtle" color="red" leftSection={<IconTrash size={14} />} loading={busy === 'delete-' + row.id} onClick={() => handleDelete(row)}>删除</Button>
                                                </Group>
                                            </Table.Td>
                                        </Table.Tr>
                                    ))}
                                </Table.Tbody>
                            </Table>
                        </Table.ScrollContainer>
                    )}
                </Card>

                <Modal opened={modalOpen} onClose={() => setModalOpen(false)} size="lg" title={editingId ? '编辑边缘节点' : '新增边缘节点'}>
                    <Stack gap="sm">
                        <TextInput label="编码" required value={form.edge_code} onChange={(e) => setForm({ ...form, edge_code: e.currentTarget.value })} placeholder="edge-001" />
                        <TextInput label="名称" required value={form.edge_name} onChange={(e) => setForm({ ...form, edge_name: e.currentTarget.value })} placeholder="1号产线边缘网关" />
                        <TextInput label="Base URL" required value={form.base_url} onChange={(e) => setForm({ ...form, base_url: e.currentTarget.value })} placeholder="https://192.168.1.50:8443" />
                        <TextInput label="Edge Token" type="password" value={form.edge_token} onChange={(e) => setForm({ ...form, edge_token: e.currentTarget.value })} placeholder={editingId ? '留空沿用已存 token' : '平台→EdgeCtrl Bearer token'} />
                        <Group gap="lg">
                            <Switch label="校验 TLS 证书" checked={form.tls_verify} onChange={(e) => setForm({ ...form, tls_verify: e.currentTarget.checked })} />
                            <Switch label="启用" checked={form.enabled} onChange={(e) => setForm({ ...form, enabled: e.currentTarget.checked })} />
                        </Group>
                        <Text size="xs" c="dimmed">凭据仅以 AES-256-GCM 密文保存，不会在接口响应中返回。</Text>
                        <Group justify="flex-end">
                            <Button variant="default" onClick={() => setModalOpen(false)}>取消</Button>
                            <Button onClick={handleSave} loading={busy === 'save'}>保存</Button>
                        </Group>
                    </Stack>
                </Modal>
            </Stack>
        </Layout>
    );
}