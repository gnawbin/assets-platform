'use client';

import React, { forwardRef, useCallback, useEffect, useImperativeHandle, useMemo, useRef, useState } from 'react';
import { Alert, Button, Card, Group, Select, Stack, Text } from '@mantine/core';
import { IconPlus, IconRefresh, IconTrash } from '@tabler/icons-react';
import ScadaCanvas from '../ScadaCanvas';
import type { Meta2dData, Pen, ScadaCanvasApi, ScadaCanvasEvent, ScadaCanvasHandle } from '../meta2d/types';
import OrchPropertyPanel from './OrchPropertyPanel';
import {
    ORCH_NODE_PEN_TYPE, ORCH_STEP_LABELS, createOrchStep, definitionToGraph, normalizeOrchDefinition,
    validateOrchDefinition,
    type OrchDefinition, type OrchGraphData, type OrchStep, type OrchStepType,
} from './orchMapping';

export interface OrchEditorHandle {
    getGraph: () => OrchGraphData;
    getDefinition: () => OrchDefinition;
}

export interface OrchEditorProps {
    value: OrchDefinition;
    graph?: unknown;
    height?: number;
    onChange: (definition: OrchDefinition, graph: OrchGraphData) => void;
}

const ADDABLE_STEP_TYPES: Array<{ value: OrchStepType; label: string }> = [
    { value: 'read_point', label: '读点位 read_point' },
    { value: 'write_point', label: '写点位 write_point' },
    { value: 'wait', label: '等待 wait' },
    { value: 'condition', label: '条件 condition' },
    { value: 'notify', label: '通知 notify' },
];

const OrchEditor = forwardRef<OrchEditorHandle, OrchEditorProps>(function OrchEditor(
    { value, graph, height = 520, onChange },
    ref,
) {
    const canvasRef = useRef<ScadaCanvasHandle | null>(null);
    const readyRef = useRef(false);
    const definitionRef = useRef<OrchDefinition>(normalizeOrchDefinition(value));
    const [definition, setDefinition] = useState<OrchDefinition>(() => normalizeOrchDefinition(value));
    const [initialGraph] = useState<OrchGraphData>(() => definitionToGraph(definitionRef.current, graph));
    const lastGraphRef = useRef<OrchGraphData>(initialGraph);
    const [selectedId, setSelectedId] = useState<string | null>(null);
    const [addType, setAddType] = useState<OrchStepType>('notify');

    const syncCanvas = useCallback((nextGraph: OrchGraphData) => {
        lastGraphRef.current = nextGraph;
        if (readyRef.current && canvasRef.current) {
            try { canvasRef.current.open(nextGraph); } catch { /* ignore */ }
        }
    }, []);

    useEffect(() => {
        const incoming = normalizeOrchDefinition(value);
        if (JSON.stringify(incoming) === JSON.stringify(definitionRef.current)) return;
        definitionRef.current = incoming;
        setDefinition(incoming);
        syncCanvas(definitionToGraph(incoming, lastGraphRef.current));
    }, [value, syncCanvas]);

    const emitChange = useCallback((nextInput: OrchDefinition, preserveLayout = true) => {
        const next = normalizeOrchDefinition(nextInput);
        definitionRef.current = next;
        setDefinition(next);
        const liveGraph = preserveLayout ? (lastGraphRef.current || undefined) : undefined;
        const nextGraph = definitionToGraph(next, liveGraph);
        syncCanvas(nextGraph);
        onChange(next, nextGraph);
    }, [onChange, syncCanvas]);

    const handleReady = useCallback((api: ScadaCanvasApi) => {
        readyRef.current = true;
        const graphData = lastGraphRef.current;
        if (graphData) {
            try { api.open(graphData); } catch { /* ignore */ }
        }
    }, []);

    const handleEvent = useCallback((event: ScadaCanvasEvent) => {
        if (event.type !== 'active') return;
        const pens = Array.isArray(event.payload) ? (event.payload as Array<Pen & { id?: string }>) : [];
        const node = pens.find((pen) => pen.type === ORCH_NODE_PEN_TYPE && pen.id);
        if (node?.id) setSelectedId(node.id);
    }, []);

    useImperativeHandle(ref, () => ({
        getGraph: () => {
            const live = canvasRef.current?.exportGraph() as OrchGraphData | undefined;
            const next = definitionToGraph(definitionRef.current, live || lastGraphRef.current || undefined);
            lastGraphRef.current = next;
            return next;
        },
        getDefinition: () => definitionRef.current,
    }), []);

    const errors = useMemo(() => validateOrchDefinition(definition).errors, [definition]);

    const handleChangeStep = useCallback((nextStep: OrchStep, preserveLayout = true) => {
        const steps = definitionRef.current.steps.map((s) => (s.id === nextStep.id ? nextStep : s));
        emitChange({ ...definitionRef.current, steps }, preserveLayout);
    }, [emitChange]);

    const handleChangeGlobal = useCallback((patch: { timeout_ms?: number; trigger?: OrchDefinition['trigger'] }) => {
        const base = definitionRef.current;
        const next: OrchDefinition = { ...base };
        if (patch.timeout_ms !== undefined) next.timeout_ms = patch.timeout_ms;
        if (patch.trigger) next.trigger = patch.trigger;
        emitChange(next, true);
    }, [emitChange]);

    const addStep = useCallback(() => {
        const base = definitionRef.current;
        const ids = new Set(base.steps.map((s) => s.id));
        const step = createOrchStep(addType, ids);
        const steps = [...base.steps];
        const endIdx = steps.findIndex((s) => s.type === 'end');
        if (endIdx >= 0) steps.splice(endIdx, 0, step);
        else steps.push(step);
        setSelectedId(step.id);
        emitChange({ ...base, steps }, false);
    }, [addType, emitChange]);

    const deleteSelected = useCallback(() => {
        if (!selectedId) return;
        const base = definitionRef.current;
        const steps = base.steps.filter((s) => s.id !== selectedId);
        setSelectedId(null);
        emitChange({ ...base, steps }, false);
    }, [emitChange, selectedId]);

    const moveSelected = useCallback((dir: -1 | 1) => {
        if (!selectedId) return;
        const base = definitionRef.current;
        const idx = base.steps.findIndex((s) => s.id === selectedId);
        const target = idx + dir;
        if (idx < 0 || target < 0 || target >= base.steps.length) return;
        const steps = [...base.steps];
        [steps[idx], steps[target]] = [steps[target], steps[idx]];
        emitChange({ ...base, steps }, false);
    }, [emitChange, selectedId]);

    const resetLayout = useCallback(() => {
        emitChange(definitionRef.current, false);
    }, [emitChange]);
    return (
        <Stack gap="sm">
            <Group gap="xs" wrap="wrap">
                <Text size="sm" fw={600}>编排画布（Meta2d · v1 线性+条件）</Text>
                <Select size="xs" w={180} value={addType} onChange={(v) => { if (v) setAddType(v as OrchStepType); }} data={ADDABLE_STEP_TYPES} allowDeselect={false} />
                <Button size="xs" leftSection={<IconPlus size={14} />} onClick={addStep}>添加步骤</Button>
                <Button size="xs" variant="default" leftSection={<IconTrash size={14} />} disabled={!selectedId} onClick={deleteSelected}>删除选中</Button>
                <Button size="xs" variant="default" leftSection={<IconRefresh size={14} />} onClick={resetLayout}>重置布局</Button>
            </Group>
            {errors.length > 0 && (
                <Alert color="orange" variant="light" title={`校验提示（${errors.length}）`}>
                    <Stack gap={2}>
                        {errors.slice(0, 8).map((err) => (
                            <Text key={err} size="xs">• {err}</Text>
                        ))}
                        {errors.length > 8 && <Text size="xs" c="dimmed">… 其余 {errors.length - 8} 项</Text>}
                    </Stack>
                </Alert>
            )}
            <div style={{ display: 'flex', gap: 12, alignItems: 'stretch', flexWrap: 'wrap' }}>
                <div style={{ flex: '1 1 420px', minWidth: 0 }}>
                    <Card withBorder p={0}>
                        <ScadaCanvas
                            ref={canvasRef}
                            data={initialGraph}
                            mode="edit"
                            height={height}
                            onReady={handleReady}
                            onEvent={handleEvent}
                        />
                    </Card>
                </div>
                <div style={{ flex: '0 0 300px', minWidth: 280 }}>
                    <OrchPropertyPanel
                        steps={definition.steps}
                        selectedId={selectedId}
                        trigger={definition.trigger || { type: 'manual' }}
                        timeoutMs={definition.timeout_ms}
                        onSelect={setSelectedId}
                        onChangeStep={handleChangeStep}
                        onChangeGlobal={handleChangeGlobal}
                        onMove={moveSelected}
                        onDelete={deleteSelected}
                    />
                </div>
            </div>
            <Text size="xs" c="dimmed">
                提示：拖拽节点可调整布局；保存时按画布当前位置写入 graph_json。步骤顺序即 v1 执行顺序；条件分支 false 走 on_false 中止/失败。
                当前步骤：{definition.steps.map((s) => `${s.id}(${ORCH_STEP_LABELS[s.type] || s.type})`).join(' → ')}
            </Text>
        </Stack>
    );
});

export default OrchEditor;