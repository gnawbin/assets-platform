'use client';

import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import Layout from '@/components/Layout';
import {
    Alert, Badge, Button, Card, Center, Group, Loader, Modal, Select, Stack, Switch,
    Table, Text, Textarea, TextInput, Title,
} from '@mantine/core';
import { notifications } from '@mantine/notifications';
import { IconPencil, IconPlayerPlay, IconPlus, IconRefresh, IconTrash } from '@tabler/icons-react';
import { getScadaEdges, type ScadaEdgeView } from '@/services/scadaEdgeService';
import {
    createScadaOrchestration, deleteScadaOrchestration, executeScadaOrchestration,
    getScadaOrchestrationVersions, getScadaOrchestrations, publishScadaOrchestration,
    rollbackScadaOrchestration, updateScadaOrchestration,
    type ScadaOrchestrationInput, type ScadaOrchestrationVersionView, type ScadaOrchestrationView,
} from '@/services/scadaOrchestrationService';
import OrchEditor, { type OrchEditorHandle } from '@/components/scada/orchestration/OrchEditor';
import {
    createDefaultOrchDefinition, graphToDefinition, normalizeOrchDefinition, ORCH_SCHEMA_V1, validateOrchDefinition,
    type OrchDefinition,
} from '@/components/scada/orchestration/orchMapping';

interface OrchForm {
    orch_code: string;
    orch_name: string;
    edge_id: string;
    description: string;
    definition: OrchDefinition;
    graph_json: unknown;
    enabled: boolean;
    expected_revision: string;
}
const emptyForm = (edgeId: string): OrchForm => ({
    orch_code: '', orch_name: '', edge_id: edgeId, description: '', definition: createDefaultOrchDefinition('', ''),
    graph_json: null, enabled: true, expected_revision: '',
});

export default function ScadaOrchestrationsPage() {
    const editorRef = useRef<OrchEditorHandle | null>(null);
    const [edges, setEdges] = useState<ScadaEdgeView[]>([]);
    const [edgeId, setEdgeId] = useState<string | null>(null);
    const [rows, setRows] = useState<ScadaOrchestrationView[]>([]);
    const [loading, setLoading] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const [busy, setBusy] = useState<string | null>(null);

    const [formModal, setFormModal] = useState(false);
    const [editingId, setEditingId] = useState<string | null>(null);
    const [form, setForm] = useState<OrchForm>(emptyForm(''));
    const [publishModal, setPublishModal] = useState(false);
    const [publishId, setPublishId] = useState<string | null>(null);
    const [publishText, setPublishText] = useState('');
    const [publishNote, setPublishNote] = useState('');
    const [versionsModal, setVersionsModal] = useState(false);
    const [versionsTarget, setVersionsTarget] = useState<ScadaOrchestrationView | null>(null);
    const [versions, setVersions] = useState<ScadaOrchestrationVersionView[]>([]);

    const edgeOptions = useMemo(() => edges.map((e) => ({ value: e.id, label: e.edge_name + ' (' + e.edge_code + ')' })), [edges]);
    const edgeName = (id: string) => edges.find((e) => e.id === id)?.edge_name || id;

    const loadEdges = useCallback(async () => {
        try {
            const list = await getScadaEdges();
            setEdges(list);
            setEdgeId((prev) => prev || list[0]?.id || null);
        } catch (err) { setError(err instanceof Error ? err.message : String(err)); }
    }, []);

    const loadRows = useCallback(async (filterEdge?: string | null) => {
        try {
            setLoading(true);
            setError(null);
            setRows(await getScadaOrchestrations(filterEdge || null));
        } catch (err) { setError(err instanceof Error ? err.message : String(err)); }
        finally { setLoading(false); }
    }, []);

    useEffect(() => { void loadEdges(); }, [loadEdges]);
    useEffect(() => { void loadRows(edgeId); }, [edgeId, loadRows]);    const numOrNull = (v: string): number | null => {
        if (!v.trim()) return null;
        const n = Number(v);
        return Number.isFinite(n) ? n : null;
    };

    const openCreate = () => {
        setEditingId(null);
        setForm(emptyForm(edgeId || edges[0]?.id || ''));
        setFormModal(true);
    };
    const openEdit = (row: ScadaOrchestrationView) => {
        setEditingId(row.id);
        const definition = row.draft_definition_json != null
            ? normalizeOrchDefinition(row.draft_definition_json)
            : row.graph_json != null
                ? graphToDefinition(row.graph_json)
                : createDefaultOrchDefinition(row.orch_code, row.orch_name);
        setForm({
            orch_code: row.orch_code,
            orch_name: row.orch_name,
            edge_id: row.edge_id,
            description: row.description || '',
            definition,
            graph_json: row.graph_json ?? null,
            enabled: row.enabled !== 0,
            expected_revision: row.revision != null ? String(row.revision) : '',
        });
        setFormModal(true);
    };
    const saveForm = async () => {
        if (!form.orch_code.trim() || !form.orch_name.trim() || !form.edge_id) {
            notifications.show({ color: 'red', title: '请填写编码、名称和边缘节点', message: '' }); return;
        }
        const definition: OrchDefinition = {
            ...form.definition,
            schema: ORCH_SCHEMA_V1,
            code: form.orch_code.trim(),
            name: form.orch_name.trim(),
        };
        if (!definition.steps.length) {
            notifications.show({ color: 'red', title: '编排至少需要一个步骤', message: '' }); return;
        }
        const graph = editorRef.current?.getGraph() ?? form.graph_json;
        const input: ScadaOrchestrationInput = {
            orch_code: form.orch_code.trim(),
            orch_name: form.orch_name.trim(),
            edge_id: form.edge_id,
            description: form.description.trim() || null,
            graph_json: graph,
            definition_json: definition,
            enabled: form.enabled ? 1 : 0,
            expected_revision: numOrNull(form.expected_revision),
        };
        try {
            setBusy('save');
            if (editingId) await updateScadaOrchestration(editingId, input);
            else await createScadaOrchestration(input);
            notifications.show({ color: 'green', title: editingId ? '编排已更新' : '编排已创建', message: '' });
            setFormModal(false);
            await loadRows(edgeId);
        } catch (err) {
            notifications.show({ color: 'red', title: '保存编排失败', message: err instanceof Error ? err.message : String(err) });
        } finally { setBusy(null); }
    };
    const removeRow = async (row: ScadaOrchestrationView) => {
        if (!window.confirm('确认删除编排「' + row.orch_name + '」？')) return;
        try {
            setBusy('del-' + row.id);
            await deleteScadaOrchestration(row.id);
            notifications.show({ color: 'green', title: '编排已删除', message: '' });
            await loadRows(edgeId);
        } catch (err) {
            notifications.show({ color: 'red', title: '删除编排失败', message: err instanceof Error ? err.message : String(err) });
        } finally { setBusy(null); }
    };
    const openPublish = (row: ScadaOrchestrationView) => {
        setPublishId(row.id);
        const def = row.draft_definition_json != null
            ? row.draft_definition_json
            : row.graph_json != null
                ? graphToDefinition(row.graph_json)
                : null;
        setPublishText(def != null ? JSON.stringify(def, null, 2) : '');
        setPublishNote('');
        setPublishModal(true);
    };
    const doPublish = async () => {
        if (!publishId) return;
        if (!publishText.trim()) { notifications.show({ color: 'red', title: '请填写编排定义 JSON', message: '' }); return; }
        let def: unknown;
        try { def = JSON.parse(publishText); }
        catch (err) { notifications.show({ color: 'red', title: 'JSON 解析失败', message: err instanceof Error ? err.message : String(err) }); return; }
        const validation = validateOrchDefinition(def);
        if (!validation.ok) {
            notifications.show({ color: 'orange', title: '发布前校验未通过', message: validation.errors.slice(0, 3).join('；') });
            return;
        }
        const targetRow = rows.find((r) => r.id === publishId);
        try {
            setBusy('publish');
            const ver = await publishScadaOrchestration(publishId, { definition_json: def, graph_json: targetRow?.graph_json ?? undefined, change_note: publishNote.trim() || null });
            notifications.show({ color: 'green', title: '编排已发布', message: '版本 v' + ver.version_no + ' / ' + ver.definition_hash });
            setPublishModal(false);
            await loadRows(edgeId);
        } catch (err) {
            notifications.show({ color: 'red', title: '发布失败', message: err instanceof Error ? err.message : String(err) });
        } finally { setBusy(null); }
    };
    const executeRow = async (row: ScadaOrchestrationView) => {
        if (!window.confirm('确认执行编排「' + row.orch_name + '」？')) return;
        try {
            setBusy('exec-' + row.id);
            const run = await executeScadaOrchestration(row.id, {});
            notifications.show({ color: 'green', title: '任务已创建', message: 'task_id=' + run.task_id + ' / status=' + (run.status || 'queued') });
            await loadRows(edgeId);
        } catch (err) {
            notifications.show({ color: 'red', title: '执行失败', message: err instanceof Error ? err.message : String(err) });
        } finally { setBusy(null); }
    };
    const openVersions = async (row: ScadaOrchestrationView) => {
        setVersionsTarget(row);
        setVersions([]);
        setVersionsModal(true);
        try {
            setVersions(await getScadaOrchestrationVersions(row.id));
        } catch (err) {
            notifications.show({ color: 'red', title: '加载版本失败', message: err instanceof Error ? err.message : String(err) });
        }
    };
    const rollbackVersion = async (version: ScadaOrchestrationVersionView) => {
        if (!versionsTarget) return;
        if (!window.confirm('确认回滚到 v' + version.version_no + '？（将生成一个新版本）')) return;
        try {
            setBusy('rollback-' + version.version_no);
            await rollbackScadaOrchestration(versionsTarget.id, version.version_no);
            notifications.show({ color: 'green', title: '已回滚', message: '已从 v' + version.version_no + ' 生成新版本' });
            setVersions(await getScadaOrchestrationVersions(versionsTarget.id));
            await loadRows(edgeId);
        } catch (err) {
            notifications.show({ color: 'red', title: '回滚失败', message: err instanceof Error ? err.message : String(err) });
        } finally { setBusy(null); }
    };    return (
        <Layout>
            <Stack gap="lg">
                <Group justify="space-between">
                    <Title order={3}>SCADA · 编排定义</Title>
                    <Group gap="xs">
                        <Select placeholder="全部边缘节点" clearable value={edgeId} onChange={setEdgeId} data={edgeOptions} w={240} />
                        <Button variant="default" leftSection={<IconRefresh size={16} />} loading={loading} onClick={() => loadRows(edgeId)}>刷新</Button>
                        <Button leftSection={<IconPlus size={16} />} onClick={openCreate}>新增编排</Button>
                    </Group>
                </Group>
                {error && <Alert color="red" title="加载失败">{error}</Alert>}
                <Alert color="blue" title="编排编辑器（Meta2d 画布）">已接入 Meta2d 画布编辑器（v1 线性步骤 + condition 中止）：保存同时写入 `graph_json` 与 `draft_definition_json`；发布前会校验步骤/点位/条件/通知配置；含 `write_point` 步骤需 `scada:orchestration:write` 权限。</Alert>
                <Card withBorder p="sm">
                    {loading ? (
                        <Center py="xl"><Loader size="sm" /></Center>
                    ) : rows.length === 0 ? (
                        <Center py="xl"><Text c="dimmed">暂无编排定义，点击右上角「新增编排」开始</Text></Center>
                    ) : (
                        <Table.ScrollContainer minWidth={1200}>
                            <Table striped highlightOnHover withTableBorder>
                                <Table.Thead><Table.Tr>
                                    <Table.Th>编码</Table.Th><Table.Th>名称</Table.Th><Table.Th>边缘节点</Table.Th>
                                    <Table.Th>状态</Table.Th><Table.Th>版本</Table.Th><Table.Th>启用</Table.Th><Table.Th>操作</Table.Th>
                                </Table.Tr></Table.Thead>
                                <Table.Tbody>{rows.map((row) => (
                                    <Table.Tr key={row.id}>
                                        <Table.Td><Text size="xs" ff="monospace">{row.orch_code}</Text></Table.Td>
                                        <Table.Td>{row.orch_name}</Table.Td>
                                        <Table.Td><Text size="xs">{edgeName(row.edge_id)}</Text></Table.Td>
                                        <Table.Td><Badge size="xs" variant="light" color={row.status === 'published' ? 'green' : 'gray'}>{row.status || 'draft'}</Badge></Table.Td>
                                        <Table.Td><Text size="xs">v{row.published_version ?? row.current_version ?? 0}</Text></Table.Td>
                                        <Table.Td><Badge size="xs" variant="light" color={row.enabled !== 0 ? 'green' : 'gray'}>{row.enabled !== 0 ? '启用' : '禁用'}</Badge></Table.Td>
                                        <Table.Td><Group gap={4} wrap="nowrap">
                                            <Button size="compact-xs" variant="light" color="teal" leftSection={<IconPlayerPlay size={14} />} disabled={!row.published_version} loading={busy === 'exec-' + row.id} onClick={() => executeRow(row)}>执行</Button>
                                            <Button size="compact-xs" variant="light" onClick={() => openPublish(row)} loading={busy === 'publish'}>发布</Button>
                                            <Button size="compact-xs" variant="subtle" onClick={() => openVersions(row)}>版本</Button>
                                            <Button size="compact-xs" variant="subtle" leftSection={<IconPencil size={14} />} onClick={() => openEdit(row)}>编辑</Button>
                                            <Button size="compact-xs" variant="subtle" color="red" leftSection={<IconTrash size={14} />} loading={busy === 'del-' + row.id} onClick={() => removeRow(row)}>删除</Button>
                                        </Group></Table.Td>
                                    </Table.Tr>
                                ))}</Table.Tbody>
                            </Table>
                        </Table.ScrollContainer>
                    )}
                </Card>

                <Modal
                    opened={formModal}
                    onClose={() => setFormModal(false)}
                    size="1200px"
                    title={editingId ? '编辑编排定义' : '新增编排定义'}
                    styles={{ body: { maxHeight: '82vh', overflowY: 'auto', paddingTop: 8 } }}
                >
                    <Stack gap="sm">
                        <Group grow>
                            <TextInput label="编排编码" required value={form.orch_code} onChange={(e) => setForm({ ...form, orch_code: e.currentTarget.value })} placeholder="pump1_start_seq" />
                            <TextInput label="编排名称" required value={form.orch_name} onChange={(e) => setForm({ ...form, orch_name: e.currentTarget.value })} placeholder="1#泵启动流程" />
                        </Group>
                        <Group grow>
                            <Select label="边缘节点" required value={form.edge_id || null} onChange={(v) => setForm({ ...form, edge_id: v || '' })} data={edgeOptions} />
                            <TextInput label="描述" value={form.description} onChange={(e) => setForm({ ...form, description: e.currentTarget.value })} />
                        </Group>
                        <OrchEditor
                            ref={editorRef}
                            value={form.definition}
                            graph={form.graph_json}
                            height={480}
                            onChange={(definition, graph_json) => setForm((prev) => ({ ...prev, definition, graph_json }))}
                        />
                        <Group gap="lg">
                            <Switch label="启用" checked={form.enabled} onChange={(e) => setForm({ ...form, enabled: e.currentTarget.checked })} />
                            <TextInput label="expected_revision（编辑时乐观锁）" value={form.expected_revision} onChange={(e) => setForm({ ...form, expected_revision: e.currentTarget.value })} />
                        </Group>
                        <Group justify="flex-end"><Button variant="default" onClick={() => setFormModal(false)}>取消</Button><Button loading={busy === 'save'} onClick={saveForm}>保存</Button></Group>
                    </Stack>
                </Modal>
                <Modal opened={publishModal} onClose={() => setPublishModal(false)} size="xl" title="发布编排">
                    <Stack gap="sm">
                        <Textarea label="编排定义 IR（JSON）" minRows={12} value={publishText} onChange={(e) => setPublishText(e.currentTarget.value)} />
                        <TextInput label="变更说明（可选）" value={publishNote} onChange={(e) => setPublishNote(e.currentTarget.value)} />
                        <Text size="xs" c="dimmed">发布将生成不可变版本；含 write_point 步骤需要 scada:orchestration:write 权限；发布后需对目标 Edge 执行「同步」才会下发到 EdgeCtrl。</Text>
                        <Group justify="flex-end"><Button variant="default" onClick={() => setPublishModal(false)}>取消</Button><Button loading={busy === 'publish'} onClick={doPublish}>发布版本</Button></Group>
                    </Stack>
                </Modal>

                <Modal opened={versionsModal} onClose={() => setVersionsModal(false)} size="lg" title={'版本历史' + (versionsTarget ? ' · ' + versionsTarget.orch_name : '')}>
                    <Stack gap="sm">
                        {versions.length === 0 ? (
                            <Center py="xl"><Text c="dimmed">暂无发布版本</Text></Center>
                        ) : (
                            <Table.ScrollContainer minWidth={600}>
                                <Table striped withTableBorder>
                                    <Table.Thead><Table.Tr><Table.Th>版本</Table.Th><Table.Th>Hash</Table.Th><Table.Th>变更说明</Table.Th><Table.Th>发布时间</Table.Th><Table.Th>操作</Table.Th></Table.Tr></Table.Thead>
                                    <Table.Tbody>{versions.map((v) => (
                                        <Table.Tr key={v.id}>
                                            <Table.Td><Badge size="xs" variant="light">v{v.version_no}</Badge></Table.Td>
                                            <Table.Td><Text size="xs" ff="monospace">{v.definition_hash}</Text></Table.Td>
                                            <Table.Td><Text size="xs">{v.change_note || '—'}</Text></Table.Td>
                                            <Table.Td><Text size="xs" c="dimmed">{v.published_at || '—'}</Text></Table.Td>
                                            <Table.Td><Button size="compact-xs" variant="subtle" loading={busy === 'rollback-' + v.version_no} onClick={() => rollbackVersion(v)}>回滚</Button></Table.Td>
                                        </Table.Tr>
                                    ))}</Table.Tbody>
                                </Table>
                            </Table.ScrollContainer>
                        )}
                        <Group justify="flex-end"><Button variant="default" onClick={() => setVersionsModal(false)}>关闭</Button></Group>
                    </Stack>
                </Modal>
            </Stack>
        </Layout>
    );
}