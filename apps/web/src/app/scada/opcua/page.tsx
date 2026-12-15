'use client';

import React, { useCallback, useEffect, useMemo, useState } from 'react';
import Layout from '@/components/Layout';
import {
    Alert, Badge, Button, Card, Center, Group, Loader, Modal, Select, SimpleGrid,
    Stack, Table, Text, Textarea, TextInput, Title,
} from '@mantine/core';
import { notifications } from '@mantine/notifications';
import { IconPencil, IconPlus, IconRefresh, IconTrash, IconWorld } from '@tabler/icons-react';
import { getScadaEdges, type ScadaEdgeView } from '@/services/scadaEdgeService';
import { getScadaPointsLive, type ScadaPointLiveView } from '@/services/scadaService';
import {
    browseScadaOpcuaRemote, createScadaOpcuaMapping, createScadaOpcuaNode, deleteScadaOpcuaMapping,
    deleteScadaOpcuaNode, exportScadaOpcuaTree, getScadaOpcuaMappings, getScadaOpcuaTree,
    importScadaOpcuaTree, updateScadaOpcuaMapping, updateScadaOpcuaNode,
    type ScadaOpcuaMappingInput, type ScadaOpcuaNodeInput, type ScadaOpcuaNodeView,
} from '@/services/scadaOpcuaService';

function normalizeTree(nodes: ScadaOpcuaNodeView[]): ScadaOpcuaNodeView[] {
    if (nodes.some((n) => (n.children?.length ?? 0) > 0)) return nodes;
    const map = new Map<string, ScadaOpcuaNodeView>();
    nodes.forEach((n) => map.set(n.id, { ...n, children: [] }));
    const roots: ScadaOpcuaNodeView[] = [];
    map.forEach((n) => {
        const pid = n.parent_id;
        if (pid && pid !== '0' && map.has(pid)) {
            map.get(pid)!.children!.push(n);
        } else {
            roots.push(n);
        }
    });
    return roots;
}

function normalizeMappings(raw: unknown): Array<Record<string, unknown>> {
    if (Array.isArray(raw)) return raw as Array<Record<string, unknown>>;
    if (raw && typeof raw === 'object') {
        const obj = raw as Record<string, unknown>;
        for (const key of ['mappings', 'items', 'list']) {
            if (Array.isArray(obj[key])) return obj[key] as Array<Record<string, unknown>>;
        }
    }
    return [];
}

interface NodeForm {
    parent_id: string;
    browse_name: string;
    display_name: string;
    node_class: string;
    data_type: string;
    description: string;
    sort_order: string;
    expected_revision: string;
}
const emptyNodeForm = (parentId: string): NodeForm => ({
    parent_id: parentId, browse_name: '', display_name: '', node_class: 'Object', data_type: '', description: '', sort_order: '', expected_revision: '',
});

interface MappingForm {
    point_external_id: string;
    node_id: string;
    direction: string;
    expected_revision: string;
}
const emptyMappingForm = (nodeId: string): MappingForm => ({
    point_external_id: '', node_id: nodeId, direction: 'to_ua', expected_revision: '',
});

function optNum(v: string): number | null {
    if (!v.trim()) return null;
    const n = Number(v);
    return Number.isFinite(n) ? n : null;
}
export default function ScadaOpcuaPage() {
    const [edges, setEdges] = useState<ScadaEdgeView[]>([]);
    const [edgeId, setEdgeId] = useState<string | null>(null);
    const [nodesRaw, setNodesRaw] = useState<ScadaOpcuaNodeView[]>([]);
    const [expanded, setExpanded] = useState<Set<string>>(new Set());
    const [selected, setSelected] = useState<ScadaOpcuaNodeView | null>(null);
    const [liveMap, setLiveMap] = useState<Record<string, ScadaPointLiveView>>({});
    const [mappings, setMappings] = useState<Array<Record<string, unknown>>>([]);
    const [loading, setLoading] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const [busy, setBusy] = useState<string | null>(null);

    const [nodeModal, setNodeModal] = useState(false);
    const [editNodeId, setEditNodeId] = useState<string | null>(null);
    const [nodeForm, setNodeForm] = useState<NodeForm>(emptyNodeForm(''));
    const [mappingModal, setMappingModal] = useState(false);
    const [editMappingId, setEditMappingId] = useState<string | null>(null);
    const [mappingForm, setMappingForm] = useState<MappingForm>(emptyMappingForm(''));
    const [browseModal, setBrowseModal] = useState(false);
    const [browseForm, setBrowseForm] = useState({ endpoint: 'opc.tcp://localhost:4840', parent_node_id: '', max_depth: '3', limit: '200' });
    const [browseResult, setBrowseResult] = useState<unknown>(null);
    const [importModal, setImportModal] = useState(false);
    const [importText, setImportText] = useState('');

    const tree = useMemo(() => normalizeTree(nodesRaw), [nodesRaw]);
    const edgeOptions = useMemo(() => edges.map((e) => ({ value: e.id, label: e.edge_name + ' (' + e.edge_code + ')' })), [edges]);

    const loadEdges = useCallback(async () => {
        try {
            const list = await getScadaEdges();
            setEdges(list);
            setEdgeId((prev) => prev || list[0]?.id || null);
        } catch (err) {
            setError(err instanceof Error ? err.message : String(err));
        }
    }, []);

    const loadLive = useCallback(async () => {
        try {
            const live = await getScadaPointsLive();
            const map: Record<string, ScadaPointLiveView> = {};
            live.forEach((item) => { map[item.point_id] = item; });
            setLiveMap(map);
        } catch {
            // 实时缓存失败不阻断树展示
        }
    }, []);

    const loadData = useCallback(async (eid: string | null, force = false) => {
        if (!eid) {
            setNodesRaw([]);
            setMappings([]);
            setSelected(null);
            return;
        }
        try {
            setLoading(true);
            setError(null);
            const treeResp = await getScadaOpcuaTree(eid, force ? { refresh: true } : undefined);
            const rawNodes = treeResp.nodes || [];
            setNodesRaw(rawNodes);
            const normalized = normalizeTree(rawNodes);
            setExpanded((prev) => { const next = new Set(prev); normalized.forEach((n) => next.add(n.id)); return next; });
            const mappingRaw = await getScadaOpcuaMappings(eid);
            setMappings(normalizeMappings(mappingRaw));
            await loadLive();
        } catch (err) {
            setError(err instanceof Error ? err.message : String(err));
        } finally {
            setLoading(false);
        }
    }, [loadLive]);

    useEffect(() => { void loadEdges(); }, [loadEdges]);
    useEffect(() => { setSelected(null); void loadData(edgeId); }, [edgeId, loadData]);
    useEffect(() => {
        const timer = window.setInterval(() => { if (edgeId) void loadLive(); }, 2000);
        return () => window.clearInterval(timer);
    }, [edgeId, loadLive]);

    const toggle = (id: string) => {
        setExpanded((prev) => { const next = new Set(prev); if (next.has(id)) next.delete(id); else next.add(id); return next; });
    };

    const openCreateNode = (parentId: string) => {
        setEditNodeId(null);
        setNodeForm(emptyNodeForm(parentId));
        setNodeModal(true);
    };
    const openEditNode = (node: ScadaOpcuaNodeView) => {
        setEditNodeId(node.id);
        setNodeForm({
            parent_id: node.parent_id || '', browse_name: node.browse_name || '', display_name: node.display_name || '',
            node_class: node.node_class || 'Object', data_type: node.data_type || '', description: node.description || '',
            sort_order: '', expected_revision: node.revision != null ? String(node.revision) : '',
        });
        setNodeModal(true);
    };
    const saveNode = async () => {
        if (!edgeId || !nodeForm.browse_name.trim()) {
            notifications.show({ color: 'red', title: '请填写 Browse Name', message: '' }); return;
        }
        const input: ScadaOpcuaNodeInput = {
            parent_id: nodeForm.parent_id.trim() || null,
            browse_name: nodeForm.browse_name.trim(),
            display_name: nodeForm.display_name.trim() || nodeForm.browse_name.trim(),
            node_class: nodeForm.node_class,
            data_type: nodeForm.node_class === 'Variable' ? (nodeForm.data_type.trim() || null) : null,
            description: nodeForm.description.trim() || null,
            sort_order: optNum(nodeForm.sort_order),
            expected_revision: optNum(nodeForm.expected_revision),
        };
        try {
            setBusy('node');
            if (editNodeId) await updateScadaOpcuaNode(edgeId, editNodeId, input);
            else await createScadaOpcuaNode(edgeId, input);
            notifications.show({ color: 'green', title: editNodeId ? '节点已更新' : '节点已创建', message: '' });
            setNodeModal(false);
            await loadData(edgeId, true);
        } catch (err) {
            notifications.show({ color: 'red', title: '保存节点失败', message: err instanceof Error ? err.message : String(err) });
        } finally { setBusy(null); }
    };
    const removeNode = async (node: ScadaOpcuaNodeView) => {
        if (!edgeId) return;
        if (!window.confirm('确认删除节点「' + (node.display_name || node.browse_name || node.id) + '」及其子节点/映射？')) return;
        try {
            setBusy('del-node');
            await deleteScadaOpcuaNode(edgeId, node.id);
            notifications.show({ color: 'green', title: '节点已删除', message: '' });
            setSelected(null);
            await loadData(edgeId, true);
        } catch (err) {
            notifications.show({ color: 'red', title: '删除节点失败', message: err instanceof Error ? err.message : String(err) });
        } finally { setBusy(null); }
    };    const openCreateMapping = (nodeId?: string) => {
        setEditMappingId(null);
        setMappingForm(emptyMappingForm(nodeId || selected?.id || ''));
        setMappingModal(true);
    };
    const openEditMapping = (m: Record<string, unknown>) => {
        setEditMappingId(String(m.id ?? m.mapping_id ?? ''));
        setMappingForm({
            point_external_id: String(m.point_external_id ?? ''),
            node_id: String(m.node_id ?? ''),
            direction: String(m.direction ?? 'to_ua'),
            expected_revision: m.revision != null ? String(m.revision) : '',
        });
        setMappingModal(true);
    };
    const saveMapping = async () => {
        if (!edgeId || !mappingForm.point_external_id.trim() || !mappingForm.node_id.trim()) {
            notifications.show({ color: 'red', title: '请填写点位外部 ID 和节点 ID', message: '' }); return;
        }
        const input: ScadaOpcuaMappingInput = {
            point_external_id: mappingForm.point_external_id.trim(),
            node_id: mappingForm.node_id.trim(),
            direction: mappingForm.direction,
            expected_revision: optNum(mappingForm.expected_revision),
        };
        try {
            setBusy('mapping');
            if (editMappingId) await updateScadaOpcuaMapping(edgeId, editMappingId, input);
            else await createScadaOpcuaMapping(edgeId, input);
            notifications.show({ color: 'green', title: editMappingId ? '映射已更新' : '映射已创建', message: '' });
            setMappingModal(false);
            await loadData(edgeId, true);
        } catch (err) {
            notifications.show({ color: 'red', title: '保存映射失败', message: err instanceof Error ? err.message : String(err) });
        } finally { setBusy(null); }
    };
    const removeMapping = async (m: Record<string, unknown>) => {
        if (!edgeId) return;
        const id = String(m.id ?? m.mapping_id ?? '');
        if (!id) return;
        if (!window.confirm('确认删除该 OPC UA 映射？')) return;
        try {
            setBusy('del-map-' + id);
            await deleteScadaOpcuaMapping(edgeId, id);
            notifications.show({ color: 'green', title: '映射已删除', message: '' });
            await loadData(edgeId, true);
        } catch (err) {
            notifications.show({ color: 'red', title: '删除映射失败', message: err instanceof Error ? err.message : String(err) });
        } finally { setBusy(null); }
    };
    const runBrowse = async () => {
        if (!edgeId || !browseForm.endpoint.trim()) return;
        try {
            setBusy('browse');
            const result = await browseScadaOpcuaRemote(edgeId, {
                endpoint: browseForm.endpoint.trim(),
                parent_node_id: browseForm.parent_node_id.trim() || null,
                max_depth: optNum(browseForm.max_depth),
                limit: optNum(browseForm.limit),
            });
            setBrowseResult(result);
        } catch (err) {
            notifications.show({ color: 'red', title: '远程浏览失败', message: err instanceof Error ? err.message : String(err) });
        } finally { setBusy(null); }
    };
    const handleExport = async () => {
        if (!edgeId) return;
        try {
            setBusy('export');
            const result = await exportScadaOpcuaTree(edgeId);
            notifications.show({ color: 'green', title: 'OPC UA 树已备份', message: JSON.stringify(result) });
        } catch (err) {
            notifications.show({ color: 'red', title: '导出失败', message: err instanceof Error ? err.message : String(err) });
        } finally { setBusy(null); }
    };
    const handleImport = async () => {
        if (!edgeId) return;
        let parsed: unknown;
        try {
            parsed = JSON.parse(importText);
        } catch (err) {
            notifications.show({ color: 'red', title: 'JSON 解析失败', message: err instanceof Error ? err.message : String(err) });
            return;
        }
        try {
            setBusy('import');
            await importScadaOpcuaTree(edgeId, parsed);
            notifications.show({ color: 'green', title: 'OPC UA 树已导入', message: '' });
            setImportModal(false);
            await loadData(edgeId, true);
        } catch (err) {
            notifications.show({ color: 'red', title: '导入失败', message: err instanceof Error ? err.message : String(err) });
        } finally { setBusy(null); }
    };    const renderNode = (node: ScadaOpcuaNodeView, depth: number): React.ReactNode => {
        const hasChildren = (node.children?.length ?? 0) > 0;
        const isOpen = expanded.has(node.id);
        const isSelected = selected?.id === node.id;
        const live = node.mapped_point_external_id ? liveMap[node.mapped_point_external_id] : undefined;
        const liveText = live ? String(typeof live.value === 'object' ? JSON.stringify(live.value) : live.value) : '--';
        return (
            <div key={node.id}>
                <Group
                    gap={4}
                    wrap="nowrap"
                    style={{ paddingLeft: depth * 14 + 4, cursor: 'pointer', borderRadius: 4, paddingTop: 2, paddingBottom: 2, background: isSelected ? 'var(--mantine-color-blue-light)' : undefined }}
                    onClick={() => setSelected(node)}
                >
                    <Button size="compact-xs" variant="subtle" px={4} onClick={(e) => { e.stopPropagation(); if (hasChildren) toggle(node.id); }}>
                        {hasChildren ? (isOpen ? '▾' : '▸') : '·'}
                    </Button>
                    <Badge size="xs" variant="light" color={node.node_class === 'Variable' ? 'blue' : 'gray'}>{node.node_class || 'Object'}</Badge>
                    <Text size="xs" fw={600}>{node.display_name || node.browse_name || node.id}</Text>
                    {node.mapped_point_external_id && <Text size="xs" c="dimmed">= {liveText}</Text>}
                    {live && <Badge size="xs" variant="light" color={live.quality === 'good' ? 'green' : live.quality === 'bad' ? 'red' : 'yellow'}>{live.quality}</Badge>}
                </Group>
                {isOpen && node.children?.map((child) => renderNode(child, depth + 1))}
            </div>
        );
    };

    return (
        <Layout>
            <Stack gap="lg">
                <Group justify="space-between">
                    <Title order={3}>SCADA · OPC UA 地址空间</Title>
                    <Group gap="xs">
                        <Select placeholder="选择边缘节点" value={edgeId} onChange={setEdgeId} data={edgeOptions} w={240} />
                        <Button variant="default" leftSection={<IconRefresh size={16} />} loading={loading} onClick={() => { if (edgeId) void loadData(edgeId, true); }}>刷新</Button>
                        <Button variant="light" leftSection={<IconWorld size={16} />} disabled={!edgeId} onClick={() => setBrowseModal(true)}>远程浏览</Button>
                        <Button variant="light" disabled={!edgeId} loading={busy === 'export'} onClick={handleExport}>导出备份</Button>
                        <Button variant="light" disabled={!edgeId} onClick={() => { setImportText(''); setImportModal(true); }}>导入恢复</Button>
                    </Group>
                </Group>
                {error && <Alert color="red" title="加载失败">{error}</Alert>}
                <SimpleGrid cols={{ base: 1, md: 2 }}>
                    <Card withBorder p="sm">
                        <Group justify="space-between" mb="sm">
                            <Text fw={600}>节点树（来自 EdgeCtrl OPC UA Server）</Text>
                            <Button size="xs" leftSection={<IconPlus size={14} />} disabled={!edgeId} onClick={() => openCreateNode('')}>新增根节点</Button>
                        </Group>
                        {loading ? <Center py="xl"><Loader size="sm" /></Center> : tree.length === 0 ? (
                            <Center py="xl"><Text c="dimmed">暂无节点（请确认 EdgeCtrl 已配置 OPC UA 节点树）</Text></Center>
                        ) : tree.map((node) => renderNode(node, 0))}
                    </Card>

                    <Card withBorder p="sm">
                        <Text fw={600} mb="sm">节点详情</Text>
                        {!selected ? (
                            <Center py="xl"><Text c="dimmed">选择左侧节点查看详情</Text></Center>
                        ) : (
                            <Stack gap="xs">
                                <Group gap="xs">
                                    <Button size="xs" variant="light" leftSection={<IconPencil size={14} />} onClick={() => openEditNode(selected)}>编辑</Button>
                                    <Button size="xs" variant="light" color="red" leftSection={<IconTrash size={14} />} loading={busy === 'del-node'} onClick={() => removeNode(selected)}>删除</Button>
                                    <Button size="xs" variant="light" leftSection={<IconPlus size={14} />} onClick={() => openCreateNode(selected.id)}>添加子节点</Button>
                                    <Button size="xs" variant="light" color="teal" leftSection={<IconPlus size={14} />} onClick={() => openCreateMapping(selected.id)}>新增映射</Button>
                                </Group>
                                <Table withTableBorder>
                                    <Table.Tbody>
                                        <Table.Tr><Table.Td w={130}><Text size="xs" c="dimmed">节点 ID</Text></Table.Td><Table.Td><Text size="xs" ff="monospace">{selected.id}</Text></Table.Td></Table.Tr>
                                        <Table.Tr><Table.Td><Text size="xs" c="dimmed">Parent ID</Text></Table.Td><Table.Td><Text size="xs" ff="monospace">{selected.parent_id || '—'}</Text></Table.Td></Table.Tr>
                                        <Table.Tr><Table.Td><Text size="xs" c="dimmed">Browse Name</Text></Table.Td><Table.Td>{selected.browse_name || '—'}</Table.Td></Table.Tr>
                                        <Table.Tr><Table.Td><Text size="xs" c="dimmed">Display Name</Text></Table.Td><Table.Td>{selected.display_name || '—'}</Table.Td></Table.Tr>
                                        <Table.Tr><Table.Td><Text size="xs" c="dimmed">Node Class</Text></Table.Td><Table.Td><Badge size="xs" variant="light">{selected.node_class || '—'}</Badge></Table.Td></Table.Tr>
                                        <Table.Tr><Table.Td><Text size="xs" c="dimmed">Data Type</Text></Table.Td><Table.Td>{selected.data_type || '—'}</Table.Td></Table.Tr>
                                        <Table.Tr><Table.Td><Text size="xs" c="dimmed">映射点位</Text></Table.Td><Table.Td><Text size="xs" ff="monospace">{selected.mapped_point_external_id || '—'}</Text></Table.Td></Table.Tr>
                                        <Table.Tr><Table.Td><Text size="xs" c="dimmed">方向</Text></Table.Td><Table.Td>{selected.direction || '—'}</Table.Td></Table.Tr>
                                        <Table.Tr><Table.Td><Text size="xs" c="dimmed">Revision</Text></Table.Td><Table.Td>{selected.revision ?? '—'}</Table.Td></Table.Tr>
                                        <Table.Tr><Table.Td><Text size="xs" c="dimmed">描述</Text></Table.Td><Table.Td>{selected.description || '—'}</Table.Td></Table.Tr>
                                    </Table.Tbody>
                                </Table>
                            </Stack>
                        )}
                    </Card>
                </SimpleGrid>                <Card withBorder p="sm">
                    <Group justify="space-between" mb="sm">
                        <Text fw={600}>点位映射（{mappings.length}）</Text>
                        <Button size="xs" leftSection={<IconPlus size={14} />} disabled={!edgeId} onClick={() => openCreateMapping()}>新增映射</Button>
                    </Group>
                    {mappings.length === 0 ? (
                        <Center py="xl"><Text c="dimmed">暂无映射</Text></Center>
                    ) : (
                        <Table.ScrollContainer minWidth={700}>
                            <Table striped highlightOnHover withTableBorder>
                                <Table.Thead><Table.Tr>
                                    <Table.Th>映射 ID</Table.Th><Table.Th>点位外部 ID</Table.Th>
                                    <Table.Th>节点 ID</Table.Th><Table.Th>方向</Table.Th><Table.Th>操作</Table.Th>
                                </Table.Tr></Table.Thead>
                                <Table.Tbody>{mappings.map((m, idx) => {
                                    const mid = String(m.id ?? m.mapping_id ?? idx);
                                    return (
                                        <Table.Tr key={mid}>
                                            <Table.Td><Text size="xs" ff="monospace">{mid}</Text></Table.Td>
                                            <Table.Td><Text size="xs" ff="monospace">{String(m.point_external_id ?? '—')}</Text></Table.Td>
                                            <Table.Td><Text size="xs" ff="monospace">{String(m.node_id ?? '—')}</Text></Table.Td>
                                            <Table.Td><Badge size="xs" variant="light" color={String(m.direction) === 'to_ua' ? 'green' : 'blue'}>{String(m.direction ?? 'to_ua')}</Badge></Table.Td>
                                            <Table.Td><Group gap={4} wrap="nowrap">
                                                <Button size="compact-xs" variant="subtle" leftSection={<IconPencil size={14} />} onClick={() => openEditMapping(m)}>编辑</Button>
                                                <Button size="compact-xs" variant="subtle" color="red" leftSection={<IconTrash size={14} />} loading={busy === 'del-map-' + mid} onClick={() => removeMapping(m)}>删除</Button>
                                            </Group></Table.Td>
                                        </Table.Tr>
                                    );
                                })}</Table.Tbody>
                            </Table>
                        </Table.ScrollContainer>
                    )}
                </Card>

                <Modal opened={nodeModal} onClose={() => setNodeModal(false)} size="lg" title={editNodeId ? '编辑 OPC UA 节点' : '新增 OPC UA 节点'}>
                    <Stack gap="sm">
                        <Group grow>
                            <TextInput label="Browse Name" required value={nodeForm.browse_name} onChange={(e) => setNodeForm({ ...nodeForm, browse_name: e.currentTarget.value })} placeholder="Pump1" />
                            <TextInput label="Display Name" value={nodeForm.display_name} onChange={(e) => setNodeForm({ ...nodeForm, display_name: e.currentTarget.value })} placeholder="留空则使用 Browse Name" />
                        </Group>
                        <Group grow>
                            <Select label="Node Class" value={nodeForm.node_class} onChange={(v) => setNodeForm({ ...nodeForm, node_class: v || 'Object' })} data={[{ value: 'Object', label: 'Object' }, { value: 'Variable', label: 'Variable' }, { value: 'Method', label: 'Method' }]} />
                            {nodeForm.node_class === 'Variable' && (
                                <Select label="OPC UA Data Type" clearable value={nodeForm.data_type || null} onChange={(v) => setNodeForm({ ...nodeForm, data_type: v || '' })} data={['Boolean', 'Int16', 'Int32', 'Int64', 'UInt16', 'UInt32', 'Float', 'Double', 'String', 'DateTime'].map((v) => ({ value: v, label: v }))} />
                            )}
                        </Group>
                        <Group grow>
                            <TextInput label="Parent ID" value={nodeForm.parent_id} onChange={(e) => setNodeForm({ ...nodeForm, parent_id: e.currentTarget.value })} placeholder="留空为根节点" />
                            <TextInput label="排序" value={nodeForm.sort_order} onChange={(e) => setNodeForm({ ...nodeForm, sort_order: e.currentTarget.value })} />
                        </Group>
                        <TextInput label="描述" value={nodeForm.description} onChange={(e) => setNodeForm({ ...nodeForm, description: e.currentTarget.value })} />
                        <TextInput label="expected_revision（编辑时必填，用于乐观锁）" value={nodeForm.expected_revision} onChange={(e) => setNodeForm({ ...nodeForm, expected_revision: e.currentTarget.value })} />
                        <Text size="xs" c="dimmed">节点/树由 EdgeCtrl OPC UA Server 持有，平台代理调用 EdgeCtrl HTTP 接口。</Text>
                        <Group justify="flex-end"><Button variant="default" onClick={() => setNodeModal(false)}>取消</Button><Button loading={busy === 'node'} onClick={saveNode}>保存</Button></Group>
                    </Stack>
                </Modal>

                <Modal opened={mappingModal} onClose={() => setMappingModal(false)} title={editMappingId ? '编辑 OPC UA 映射' : '新增 OPC UA 映射'}>
                    <Stack gap="sm">
                        <TextInput label="点位外部 ID（平台 scada_point.id）" required value={mappingForm.point_external_id} onChange={(e) => setMappingForm({ ...mappingForm, point_external_id: e.currentTarget.value })} />
                        <TextInput label="节点 ID" required value={mappingForm.node_id} onChange={(e) => setMappingForm({ ...mappingForm, node_id: e.currentTarget.value })} />
                        <Select label="方向" value={mappingForm.direction} onChange={(v) => setMappingForm({ ...mappingForm, direction: v || 'to_ua' })} data={[{ value: 'to_ua', label: 'to_ua（采集 → OPC UA 只读）' }, { value: 'from_ua', label: 'from_ua（外部 UA 写点位）' }, { value: 'both', label: 'both（双向）' }]} />
                        <TextInput label="expected_revision（编辑时可选）" value={mappingForm.expected_revision} onChange={(e) => setMappingForm({ ...mappingForm, expected_revision: e.currentTarget.value })} />
                        <Group justify="flex-end"><Button variant="default" onClick={() => setMappingModal(false)}>取消</Button><Button loading={busy === 'mapping'} onClick={saveMapping}>保存</Button></Group>
                    </Stack>
                </Modal>

                <Modal opened={browseModal} onClose={() => setBrowseModal(false)} size="lg" title="远程 OPC UA 浏览">
                    <Stack gap="sm">
                        <TextInput label="Endpoint" required value={browseForm.endpoint} onChange={(e) => { const v = e.currentTarget.value; setBrowseForm({ ...browseForm, endpoint: v }); }} placeholder="opc.tcp://192.168.1.100:4840" />
                        <Group grow>
                            <TextInput label="Parent Node ID（可选）" value={browseForm.parent_node_id} onChange={(e) => setBrowseForm({ ...browseForm, parent_node_id: e.currentTarget.value })} />
                            <TextInput label="Max Depth" value={browseForm.max_depth} onChange={(e) => setBrowseForm({ ...browseForm, max_depth: e.currentTarget.value })} />
                            <TextInput label="Limit" value={browseForm.limit} onChange={(e) => setBrowseForm({ ...browseForm, limit: e.currentTarget.value })} />
                        </Group>
                        <Group justify="flex-end"><Button variant="default" onClick={() => setBrowseModal(false)}>关闭</Button><Button loading={busy === 'browse'} onClick={runBrowse}>开始浏览</Button></Group>
                        {browseResult != null && (
                            <pre style={{ maxHeight: 260, overflow: 'auto', fontSize: 11, background: 'var(--mantine-color-gray-0)', padding: 8 }}>{JSON.stringify(browseResult, null, 2)}</pre>
                        )}
                    </Stack>
                </Modal>

                <Modal opened={importModal} onClose={() => setImportModal(false)} size="lg" title="导入 OPC UA 树（灾备恢复）">
                    <Stack gap="sm">
                        <Textarea label="导出 JSON" minRows={10} value={importText} onChange={(e) => setImportText(e.currentTarget.value)} placeholder="粘贴 opcua/export 返回的 JSON" />
                        <Group justify="flex-end"><Button variant="default" onClick={() => setImportModal(false)}>取消</Button><Button loading={busy === 'import'} onClick={handleImport}>导入</Button></Group>
                    </Stack>
                </Modal>
            </Stack>
        </Layout>
    );
}