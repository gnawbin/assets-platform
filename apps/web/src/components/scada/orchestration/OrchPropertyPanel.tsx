'use client';

import React from 'react';
import {
    Alert, Badge, Button, Card, Divider, Group, NumberInput, Select, Stack, Text, TextInput,
} from '@mantine/core';
import {
    asNumber, asRecord, asString, ORCH_STEP_LABELS, type OrchStep, type OrchTrigger,
} from './orchMapping';

export interface OrchPropertyPanelProps {
    steps: OrchStep[];
    selectedId: string | null;
    trigger: OrchTrigger;
    timeoutMs?: number;
    onSelect: (id: string | null) => void;
    onChangeStep: (next: OrchStep, preserveLayout?: boolean) => void;
    onChangeGlobal: (patch: { timeout_ms?: number; trigger?: OrchTrigger }) => void;
    onMove: (dir: -1 | 1) => void;
    onDelete: () => void;
}

const OP_OPTIONS = [
    { value: 'eq', label: 'eq（等于）' },
    { value: 'neq', label: 'neq（不等于）' },
    { value: 'gt', label: 'gt（大于）' },
    { value: 'gte', label: 'gte（大于等于）' },
    { value: 'lt', label: 'lt（小于）' },
    { value: 'lte', label: 'lte（小于等于）' },
];

export function parseConstInput(text: string): unknown {
    const trimmed = text.trim();
    if (trimmed === '') return '';
    if (trimmed === 'true') return true;
    if (trimmed === 'false') return false;
    if (trimmed === 'null') return null;
    if (trimmed.startsWith('{') || trimmed.startsWith('[') || trimmed.startsWith('"')) {
        try { return JSON.parse(trimmed); } catch { return text; }
    }
    const n = Number(trimmed);
    if (!Number.isNaN(n) && Number.isFinite(n)) return n;
    return text;
}

export function stringifyConstValue(value: unknown): string {
    if (value === undefined || value === null) return '';
    if (typeof value === 'object') return JSON.stringify(value);
    return String(value);
}

function numValue(value: unknown): number | '' {
    const n = asNumber(value);
    return n === undefined ? '' : n;
}

function asNum(value: number | string): number | undefined {
    return typeof value === 'number' && Number.isFinite(value) ? value : asNumber(value);
}
export default function OrchPropertyPanel({
    steps, selectedId, trigger, timeoutMs, onSelect, onChangeStep, onChangeGlobal, onMove, onDelete,
}: OrchPropertyPanelProps) {
    const selected = steps.find((s) => s.id === selectedId) || null;
    const selectedIndex = selected ? steps.findIndex((s) => s.id === selected.id) : -1;

    const changeTriggerType = (value: string | null) => {
        if (!value) return;
        if (value === 'interval') {
            onChangeGlobal({ trigger: { type: 'interval', interval_ms: asNumber(trigger.interval_ms) ?? 60000, start_at: trigger.start_at, overlap_policy: asString(trigger.overlap_policy, 'skip') } });
        } else if (value === 'point_condition') {
            onChangeGlobal({ trigger: { type: 'point_condition', point_external_id: asString(trigger.point_external_id), op: asString(trigger.op, 'gt'), value: trigger.value ?? 0, debounce_ms: asNumber(trigger.debounce_ms) ?? 500, cooldown_ms: asNumber(trigger.cooldown_ms) ?? 60000 } });
        } else {
            onChangeGlobal({ trigger: { type: 'manual' } });
        }
    };

    const patchStep = (patch: Record<string, unknown>) => {
        if (!selected) return;
        onChangeStep({ ...selected, ...patch } as OrchStep);
    };

    const renderStepFields = (step: OrchStep) => {
        if (step.type === 'read_point') {
            const expect = asRecord(step.expect);
            const retry = asRecord(step.retry);
            return (
                <>
                    <TextInput label="点位 external_id" required value={asString(step.point_external_id)} onChange={(e) => patchStep({ point_external_id: e.currentTarget.value })} />
                    <Select label="expect.op" data={OP_OPTIONS} value={asString(expect.op, 'gte')} onChange={(v) => patchStep({ expect: { ...expect, op: v || 'gte' } })} />
                    <TextInput label="expect.value" value={stringifyConstValue(expect.value)} onChange={(e) => patchStep({ expect: { ...expect, value: parseConstInput(e.currentTarget.value) } })} />
                    <Group grow>
                        <NumberInput label="retry.max" min={0} value={numValue(retry.max)} onChange={(v) => patchStep({ retry: { ...retry, max: asNum(v) } })} />
                        <NumberInput label="retry.interval_ms" min={0} value={numValue(retry.interval_ms)} onChange={(v) => patchStep({ retry: { ...retry, interval_ms: asNum(v) } })} />
                    </Group>
                </>
            );
        }
        if (step.type === 'write_point') {
            const val = asRecord(step.value);
            const kind = typeof val.var === 'string' ? 'var' : 'const';
            const constVal = val.const !== undefined ? val.const : val.value;
            return (
                <>
                    <TextInput label="点位 external_id" required value={asString(step.point_external_id)} onChange={(e) => patchStep({ point_external_id: e.currentTarget.value })} />
                    <Select label="写入值类型" data={[{ value: 'const', label: '常量 const' }, { value: 'var', label: '变量 var' }]} value={kind} onChange={(v) => patchStep({ value: v === 'var' ? { var: '' } : { const: '' } })} />
                    {kind === 'var' ? (
                        <TextInput label="变量名 var" value={asString(val.var)} onChange={(e) => patchStep({ value: { var: e.currentTarget.value } })} />
                    ) : (
                        <TextInput label="常量值 const（数字/true/false/JSON/文本）" value={stringifyConstValue(constVal)} onChange={(e) => patchStep({ value: { const: parseConstInput(e.currentTarget.value) } })} />
                    )}
                    <Select label="失败策略 on_error" data={[{ value: 'fail', label: 'fail（失败终止）' }, { value: 'stop', label: 'stop（停止流程）' }]} value={asString(step.on_error, 'stop')} onChange={(v) => patchStep({ on_error: v || 'stop' })} />
                </>
            );
        }
        if (step.type === 'wait') {
            return <NumberInput label="等待时长 duration_ms" min={1} value={numValue(step.duration_ms)} onChange={(v) => patchStep({ duration_ms: asNum(v) })} />;
        }
        if (step.type === 'condition') {
            const when = asRecord(step.when);
            const left = asRecord(when.left);
            const right = asRecord(when.right);
            const leftKind = typeof left.var === 'string' ? 'var' : 'const';
            const rightKind = typeof right.var === 'string' ? 'var' : 'const';
            return (
                <>
                    <Select label="条件 op" data={OP_OPTIONS} value={asString(when.op, 'eq')} onChange={(v) => patchStep({ when: { ...when, op: v || 'eq' } })} />
                    <Select label="左值类型" data={[{ value: 'var', label: '变量 var' }, { value: 'const', label: '常量 const' }]} value={leftKind} onChange={(v) => patchStep({ when: { ...when, left: v === 'const' ? { const: '' } : { var: '' } } })} />
                    {leftKind === 'var' ? (
                        <TextInput label="左值变量 left.var" value={asString(left.var)} onChange={(e) => patchStep({ when: { ...when, left: { var: e.currentTarget.value } } })} />
                    ) : (
                        <TextInput label="左值常量 left.const" value={stringifyConstValue(left.const)} onChange={(e) => patchStep({ when: { ...when, left: { const: parseConstInput(e.currentTarget.value) } } })} />
                    )}
                    <Select label="右值类型" data={[{ value: 'const', label: '常量 const' }, { value: 'var', label: '变量 var' }]} value={rightKind} onChange={(v) => patchStep({ when: { ...when, right: v === 'var' ? { var: '' } : { const: '' } } })} />
                    {rightKind === 'var' ? (
                        <TextInput label="右值变量 right.var" value={asString(right.var)} onChange={(e) => patchStep({ when: { ...when, right: { var: e.currentTarget.value } } })} />
                    ) : (
                        <TextInput label="右值常量 right.const" value={stringifyConstValue(right.const)} onChange={(e) => patchStep({ when: { ...when, right: { const: parseConstInput(e.currentTarget.value) } } })} />
                    )}
                    <Select label="条件为假 on_false" data={[{ value: 'fail', label: 'fail（失败）' }, { value: 'stop', label: 'stop（中止）' }]} value={asString(step.on_false, 'fail')} onChange={(v) => patchStep({ on_false: v || 'fail' })} />
                </>
            );
        }
        if (step.type === 'notify') {
            return (
                <>
                    <Select label="级别 level" data={[{ value: 'info', label: 'info' }, { value: 'warning', label: 'warning' }, { value: 'error', label: 'error' }]} value={asString(step.level, 'info')} onChange={(v) => patchStep({ level: v || 'info' })} />
                    <TextInput label="通知内容 message" required value={asString(step.message)} onChange={(e) => patchStep({ message: e.currentTarget.value })} />
                </>
            );
        }
        if (step.type === 'join') {
            return <Select label="join_policy" data={[{ value: 'all', label: 'all' }, { value: 'any', label: 'any' }]} value={asString(step.join_policy, 'all')} onChange={(v) => patchStep({ join_policy: v || 'all' })} />;
        }
        return <Text size="xs" c="dimmed">该步骤无需额外配置。</Text>;
    };
    return (
        <Card withBorder p="sm" h="100%" style={{ overflow: 'auto' }}>
            <Stack gap="sm">
                <Text fw={600} size="sm">编排全局设置</Text>
                <NumberInput label="超时 timeout_ms" min={1} value={numValue(timeoutMs)} onChange={(v) => onChangeGlobal({ timeout_ms: asNum(v) })} />
                <Select
                    label="触发类型 trigger.type"
                    data={[
                        { value: 'manual', label: 'manual（手动）' },
                        { value: 'interval', label: 'interval（周期）' },
                        { value: 'point_condition', label: 'point_condition（点位条件）' },
                    ]}
                    value={trigger.type}
                    onChange={changeTriggerType}
                />
                {trigger.type === 'interval' && (
                    <>
                        <NumberInput label="周期 interval_ms" min={1} value={numValue(trigger.interval_ms)} onChange={(v) => onChangeGlobal({ trigger: { ...trigger, interval_ms: asNum(v) } })} />
                        <Select label="重叠策略 overlap_policy" data={[{ value: 'skip', label: 'skip' }, { value: 'queue', label: 'queue' }]} value={asString(trigger.overlap_policy, 'skip')} onChange={(v) => onChangeGlobal({ trigger: { ...trigger, overlap_policy: v || 'skip' } })} />
                    </>
                )}
                {trigger.type === 'point_condition' && (
                    <>
                        <TextInput label="条件点位 point_external_id" value={asString(trigger.point_external_id)} onChange={(e) => onChangeGlobal({ trigger: { ...trigger, point_external_id: e.currentTarget.value } })} />
                        <Select label="比较 op" data={OP_OPTIONS} value={asString(trigger.op, 'gt')} onChange={(v) => onChangeGlobal({ trigger: { ...trigger, op: v || 'gt' } })} />
                        <TextInput label="比较值 value" value={stringifyConstValue(trigger.value)} onChange={(e) => onChangeGlobal({ trigger: { ...trigger, value: parseConstInput(e.currentTarget.value) } })} />
                        <Group grow>
                            <NumberInput label="去抖 debounce_ms" min={0} value={numValue(trigger.debounce_ms)} onChange={(v) => onChangeGlobal({ trigger: { ...trigger, debounce_ms: asNum(v) } })} />
                            <NumberInput label="冷却 cooldown_ms" min={0} value={numValue(trigger.cooldown_ms)} onChange={(v) => onChangeGlobal({ trigger: { ...trigger, cooldown_ms: asNum(v) } })} />
                        </Group>
                    </>
                )}
                <Divider />
                <Group justify="space-between">
                    <Text fw={600} size="sm">步骤属性</Text>
                    {selected && <Badge size="xs" variant="light">{ORCH_STEP_LABELS[selected.type] || selected.type}</Badge>}
                </Group>
                <Select
                    label="选择步骤"
                    placeholder={steps.length ? '点击画布节点或在此选择' : '暂无步骤'}
                    clearable
                    value={selectedId}
                    onChange={onSelect}
                    data={steps.map((s, idx) => ({ value: s.id, label: `${idx + 1}. ${s.id} · ${ORCH_STEP_LABELS[s.type] || s.type}` }))}
                />
                {!selected ? (
                    <Alert color="blue" variant="light">点击画布节点，或在上方选择步骤后编辑属性。</Alert>
                ) : (
                    <Stack gap="xs">
                        <TextInput label="步骤 ID" value={selected.id} readOnly />
                        {renderStepFields(selected)}
                        <Group grow>
                            <Button size="xs" variant="default" disabled={selectedIndex <= 0} onClick={() => onMove(-1)}>上移</Button>
                            <Button size="xs" variant="default" disabled={selectedIndex < 0 || selectedIndex >= steps.length - 1} onClick={() => onMove(1)}>下移</Button>
                        </Group>
                        <Button size="xs" color="red" variant="light" onClick={onDelete}>删除步骤</Button>
                    </Stack>
                )}
            </Stack>
        </Card>
    );
}