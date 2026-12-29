/**
 * SCADA 编排 v1 图↔IR 纯函数映射。
 *
 * - IR：edgectrl.orchestration/v1（平台保存 draft、发布版本、下发 EdgeCtrl）
 * - Graph：Meta2d 图元/连线/布局（仅平台保存 graph_json）
 * - v1 为线性步骤链 + condition on_false 中止；节点 pen 的 orchStep 字段保存完整步骤配置
 */
import type { Meta2dData, Pen } from '../meta2d/types';

export const ORCH_SCHEMA_V1 = 'edgectrl.orchestration/v1';
export const ORCH_NODE_PEN_TYPE = 'scada-orch-node';
export const ORCH_EDGE_PEN_TYPE = 'line';
export const ORCH_STEP_TYPES = ['start', 'read_point', 'write_point', 'wait', 'condition', 'notify', 'end', 'join'] as const;
export type OrchStepType = (typeof ORCH_STEP_TYPES)[number];

export interface OrchStep {
    id: string;
    type: string;
    [key: string]: unknown;
}

export interface OrchTrigger {
    type: string;
    [key: string]: unknown;
}

export interface OrchDefinition {
    schema?: string;
    code?: string;
    name?: string;
    edge_code?: string;
    timeout_ms?: number;
    trigger?: OrchTrigger;
    vars?: unknown[];
    steps: OrchStep[];
    [key: string]: unknown;
}

export interface OrchGraphMeta {
    schema?: string;
    code?: string;
    name?: string;
    edge_code?: string;
    timeout_ms?: number;
    trigger?: OrchTrigger;
    vars?: unknown[];
    [key: string]: unknown;
}

export interface OrchGraphData extends Meta2dData {
    orchMeta?: OrchGraphMeta;
}

export interface OrchEdgeMeta {
    from: string;
    to: string;
    kind?: string;
}

type OrchPen = Pen & {
    stepType?: string;
    orchStep?: OrchStep;
    orchEdge?: OrchEdgeMeta;
};

export const ORCH_STEP_LABELS: Record<string, string> = {
    start: '开始',
    read_point: '读点位',
    write_point: '写点位',
    wait: '等待',
    condition: '条件判断',
    notify: '通知',
    end: '结束',
    join: '合流',
};

export const ORCH_STEP_COLORS: Record<string, { color: string; bg: string }> = {
    start: { color: '#2b8a3e', bg: '#ebfbee' },
    end: { color: '#495057', bg: '#f1f3f5' },
    read_point: { color: '#1864ab', bg: '#e7f5ff' },
    write_point: { color: '#c92a2a', bg: '#fff5f5' },
    wait: { color: '#e67700', bg: '#fff9db' },
    condition: { color: '#5f3dc4', bg: '#f3f0ff' },
    notify: { color: '#0b7285', bg: '#e3fafc' },
    join: { color: '#862e9c', bg: '#f8f0fc' },
};

const NODE_WIDTH = 240;
const NODE_HEIGHT = 72;
const START_X = 280;
const START_Y = 60;
const GAP_Y = 118;
const CANVAS_WIDTH = 800;

export function asRecord(value: unknown): Record<string, unknown> {
    return value && typeof value === 'object' && !Array.isArray(value) ? (value as Record<string, unknown>) : {};
}

export function asString(value: unknown, fallback = ''): string {
    return typeof value === 'string' ? value : value == null ? fallback : String(value);
}

export function asNumber(value: unknown): number | undefined {
    if (typeof value === 'number' && Number.isFinite(value)) return value;
    if (typeof value === 'string' && value.trim() !== '') {
        const n = Number(value);
        if (Number.isFinite(n)) return n;
    }
    return undefined;
}

function cloneJson<T>(value: T): T {
    try { return JSON.parse(JSON.stringify(value)) as T; } catch { return value; }
}
export function normalizeOrchDefinition(input: unknown): OrchDefinition {
    const obj = asRecord(input);
    const rawSteps = Array.isArray(obj.steps) ? obj.steps : Array.isArray(obj.nodes) ? obj.nodes : [];
    const steps: OrchStep[] = rawSteps
        .map((item, index) => {
            const s = asRecord(item);
            const id = asString(s.id).trim() || `step-${index + 1}`;
            const type = asString(s.type).trim() || 'notify';
            return { ...s, id, type } as OrchStep;
        });
    const triggerRaw = asRecord(obj.trigger);
    const trigger: OrchTrigger = { ...triggerRaw, type: asString(triggerRaw.type).trim() || 'manual' };
    const timeout = asNumber(obj.timeout_ms);
    const result: OrchDefinition = {
        ...obj,
        schema: asString(obj.schema).trim() || ORCH_SCHEMA_V1,
        trigger,
        steps,
    };
    if (typeof obj.code === 'string') result.code = obj.code;
    if (typeof obj.name === 'string') result.name = obj.name;
    if (typeof obj.edge_code === 'string') result.edge_code = obj.edge_code;
    if (timeout !== undefined) result.timeout_ms = timeout;
    if (Array.isArray(obj.vars)) result.vars = obj.vars;
    delete result.nodes;
    return result;
}

export function createDefaultOrchDefinition(code = '', name = ''): OrchDefinition {
    return {
        schema: ORCH_SCHEMA_V1,
        code,
        name,
        timeout_ms: 30000,
        trigger: { type: 'manual' },
        steps: [
            { id: 'start', type: 'start' },
            { id: 'end', type: 'end' },
        ],
    };
}

function generateStepId(type: string, existing: Set<string>): string {
    if ((type === 'start' || type === 'end' || type === 'join') && !existing.has(type)) return type;
    let n = 1;
    while (existing.has(`s${n}`)) n += 1;
    return `s${n}`;
}

export function createOrchStep(type: OrchStepType, existingIds: Set<string>): OrchStep {
    const id = generateStepId(type, existingIds);
    switch (type) {
        case 'start':
        case 'end':
            return { id, type };
        case 'read_point':
            return { id, type, point_external_id: '', expect: { op: 'gte', value: 0 }, retry: { max: 3, interval_ms: 200 } };
        case 'write_point':
            return { id, type, point_external_id: '', value: { var: '' }, on_error: 'stop' };
        case 'wait':
            return { id, type, duration_ms: 500 };
        case 'condition':
            return { id, type, when: { op: 'eq', left: { var: '' }, right: { const: '' } }, on_false: 'fail' };
        case 'notify':
            return { id, type, level: 'info', message: '' };
        case 'join':
            return { id, type, join_policy: 'all' };
        default:
            return { id, type };
    }
}

function describeOperand(value: unknown): string {
    const obj = asRecord(value);
    if (typeof obj.var === 'string' && obj.var) return `var(${obj.var})`;
    if (obj.const !== undefined) return String(obj.const);
    return '?';
}

export function buildOrchNodeLabel(step: OrchStep): string {
    switch (step.type) {
        case 'start':
            return '开始';
        case 'end':
            return '结束';
        case 'read_point':
            return `读点位 ${asString(step.point_external_id) || '未配置'}`;
        case 'write_point': {
            const v = asRecord(step.value);
            const val = v.var ? `$${asString(v.var)}` : String(v.const ?? v.value ?? '?');
            return `写点位 ${asString(step.point_external_id) || '未配置'} = ${val}`;
        }
        case 'wait':
            return `等待 ${asString(step.duration_ms, '0')} ms`;
        case 'condition': {
            const w = asRecord(step.when);
            return `条件 ${describeOperand(w.left)} ${asString(w.op, 'eq')} ${describeOperand(w.right)}`;
        }
        case 'notify':
            return `通知[${asString(step.level, 'info')}] ${asString(step.message) || '(空)'}`;
        case 'join':
            return `合流(${asString(step.join_policy, 'all')})`;
        default:
            return `${ORCH_STEP_LABELS[step.type] || step.type} ${step.id}`;
    }
}
interface NodePosition {
    x: number;
    y: number;
}

function collectPositions(graph: unknown): Map<string, NodePosition> {
    const positions = new Map<string, NodePosition>();
    const pens = Array.isArray(asRecord(graph).pens) ? (asRecord(graph).pens as unknown[]) : [];
    for (const item of pens) {
        const pen = asRecord(item);
        const id = asString(pen.id);
        if (!id || pen.type !== ORCH_NODE_PEN_TYPE) continue;
        const x = asNumber(pen.x);
        const y = asNumber(pen.y);
        if (x !== undefined && y !== undefined) positions.set(id, { x, y });
    }
    return positions;
}

function layoutSteps(steps: OrchStep[], existing?: Map<string, NodePosition>): Map<string, NodePosition> {
    const result = new Map<string, NodePosition>();
    let nextY = START_Y;
    for (const step of steps) {
        const prev = existing?.get(step.id);
        if (prev) {
            result.set(step.id, { x: prev.x, y: prev.y });
            nextY = Math.max(nextY, prev.y + GAP_Y);
        } else {
            result.set(step.id, { x: START_X, y: nextY });
            nextY += GAP_Y;
        }
    }
    return result;
}

function makeEdgePen(fromId: string, toId: string, layout: Map<string, NodePosition>): Pen {
    const from = layout.get(fromId) || { x: START_X, y: START_Y };
    const to = layout.get(toId) || { x: START_X, y: START_Y + GAP_Y };
    const x1 = from.x + NODE_WIDTH / 2;
    const y1 = from.y + NODE_HEIGHT;
    const x2 = to.x + NODE_WIDTH / 2;
    const y2 = to.y;
    const pen: OrchPen = {
        id: `edge:${fromId}->${toId}`,
        type: ORCH_EDGE_PEN_TYPE,
        x: Math.min(x1, x2),
        y: Math.min(y1, y2),
        width: Math.abs(x2 - x1) || 1,
        height: Math.abs(y2 - y1) || 1,
        anchors: [
            { id: '0', x: x1, y: y1 },
            { id: '1', x: x2, y: y2 },
        ],
        color: '#868e96',
        lineWidth: 1.5,
        toArrow: 'triangle',
        orchEdge: { from: fromId, to: toId, kind: 'next' },
    } as unknown as OrchPen;
    return pen as unknown as Pen;
}

/** IR → Meta2d 图数据（保留 existingGraph 中同 id 节点的位置） */
export function definitionToGraph(definitionInput: unknown, existingGraph?: unknown): OrchGraphData {
    const def = normalizeOrchDefinition(definitionInput);
    const existingPositions = existingGraph ? collectPositions(existingGraph) : undefined;
    const layout = layoutSteps(def.steps, existingPositions);
    const pens: Pen[] = [];
    for (const step of def.steps) {
        const pos = layout.get(step.id) || { x: START_X, y: START_Y };
        const pen: OrchPen = {
            id: step.id,
            type: ORCH_NODE_PEN_TYPE,
            x: pos.x,
            y: pos.y,
            width: NODE_WIDTH,
            height: NODE_HEIGHT,
            text: buildOrchNodeLabel(step),
            stepType: step.type,
            orchStep: cloneJson(step),
        } as unknown as OrchPen;
        pens.push(pen as unknown as Pen);
    }
    for (let i = 0; i < def.steps.length - 1; i += 1) {
        pens.push(makeEdgePen(def.steps[i].id, def.steps[i + 1].id, layout));
    }
    let maxY = START_Y + NODE_HEIGHT;
    for (const pos of layout.values()) maxY = Math.max(maxY, pos.y + NODE_HEIGHT);
    const { steps: _steps, ...meta } = def;
    const graph: OrchGraphData = {
        id: asString(def.code) || 'scada-orchestration',
        name: asString(def.name) || 'SCADA 编排',
        width: CANVAS_WIDTH,
        height: Math.max(420, maxY + 100),
        background: '#ffffff',
        grid: { enable: true, size: 20, color: '#e9ecef' },
        pens,
        orchMeta: meta as OrchGraphMeta,
    };
    return graph;
}

function extractStepFromPen(pen: OrchPen, index: number): OrchStep {
    const stored = asRecord(pen.orchStep);
    const fallbackType = asString(pen.stepType, '').trim()
        || (typeof pen.type === 'string' && pen.type.startsWith('scada-orch-') ? pen.type.slice('scada-orch-'.length) : 'notify');
    const id = asString(stored.id, asString(pen.id, `step-${index + 1}`));
    return { ...stored, id, type: asString(stored.type, fallbackType) } as OrchStep;
}

/** Meta2d 图数据 → IR（按 orchEdge 链顺序，否则按 y/x 排序） */
export function graphToDefinition(graphInput: unknown): OrchDefinition {
    const graph = asRecord(graphInput);
    if (Array.isArray(graph.steps) && !Array.isArray(graph.pens)) {
        return normalizeOrchDefinition(graph);
    }
    const rawPens = Array.isArray(graph.pens) ? graph.pens.map((p) => asRecord(p) as OrchPen) : [];
    const nodePens = rawPens.filter((p) => p.type === ORCH_NODE_PEN_TYPE || (typeof p.type === 'string' && p.type.startsWith('scada-orch-')));
    const stepMap = new Map<string, OrchStep>();
    const orderByPos = [...nodePens].sort((a, b) => (asNumber(a.y) ?? 0) - (asNumber(b.y) ?? 0) || (asNumber(a.x) ?? 0) - (asNumber(b.x) ?? 0));
    orderByPos.forEach((pen, index) => {
        const step = extractStepFromPen(pen, index);
        if (step.id) stepMap.set(step.id, step);
    });
    const adjacency = new Map<string, string[]>();
    for (const pen of rawPens) {
        const edge = asRecord(pen.orchEdge);
        const from = asString(edge.from);
        const to = asString(edge.to);
        if (!from || !to || !stepMap.has(from) || !stepMap.has(to)) continue;
        const list = adjacency.get(from) || [];
        if (!list.includes(to)) list.push(to);
        adjacency.set(from, list);
    }
    const incoming = new Set<string>();
    adjacency.forEach((targets) => targets.forEach((t) => incoming.add(t)));
    const starts = [...stepMap.keys()].filter((id) => !incoming.has(id));
    const ordered: OrchStep[] = [];
    const visited = new Set<string>();
    const walk = (startId: string) => {
        let current: string | undefined = startId;
        while (current && stepMap.has(current) && !visited.has(current)) {
            visited.add(current);
            ordered.push(stepMap.get(current) as OrchStep);
            const next: string | undefined = adjacency.get(current)?.[0];
            current = next;
        }
    };
    if (starts.includes('start')) walk('start');
    for (const id of starts) if (!visited.has(id)) walk(id);
    for (const pen of orderByPos) {
        const id = asString(pen.id);
        if (id && !visited.has(id) && stepMap.has(id)) {
            visited.add(id);
            ordered.push(stepMap.get(id) as OrchStep);
        }
    }
    const meta = asRecord(graph.orchMeta);
    const definition = normalizeOrchDefinition({
        ...meta,
        schema: asString(meta.schema).trim() || ORCH_SCHEMA_V1,
        trigger: asRecord(meta.trigger).type ? meta.trigger : { type: 'manual' },
        steps: ordered.map((s) => cloneJson(s)),
    });
    return definition;
}
export interface OrchValidationResult {
    ok: boolean;
    errors: string[];
}

const ORCH_OPS = ['eq', 'neq', 'gt', 'gte', 'lt', 'lte'];
const ORCH_TRIGGER_TYPES = ['manual', 'interval', 'point_condition'];

function isOperandConfigured(value: unknown): boolean {
    const obj = asRecord(value);
    if (typeof obj.var === 'string' && obj.var.trim() !== '') return true;
    return obj.const !== undefined && obj.const !== null && String(obj.const).trim() !== '';
}

export function validateOrchDefinition(input: unknown): OrchValidationResult {
    const errors: string[] = [];
    const def = normalizeOrchDefinition(input);
    if (!def.steps.length) {
        errors.push('编排至少需要一个步骤');
        return { ok: false, errors };
    }
    if (def.steps.length > 200) errors.push('编排步骤数不能超过 200');
    const schema = asString(def.schema);
    if (schema && !schema.startsWith('edgectrl.orchestration/')) errors.push(`不支持的编排 schema: ${schema}`);
    const timeout = asNumber(def.timeout_ms);
    if (def.timeout_ms !== undefined && (timeout === undefined || timeout <= 0)) errors.push('timeout_ms 必须为正数');
    const trigger = asRecord(def.trigger);
    const triggerType = asString(trigger.type, 'manual');
    if (!ORCH_TRIGGER_TYPES.includes(triggerType)) errors.push(`不支持的触发类型: ${triggerType}`);
    if (triggerType === 'interval' && (asNumber(trigger.interval_ms) ?? 0) <= 0) errors.push('interval 触发必须配置 interval_ms > 0');
    if (triggerType === 'point_condition') {
        if (!asString(trigger.point_external_id).trim()) errors.push('point_condition 触发必须配置 point_external_id');
        if (!asString(trigger.op).trim()) errors.push('point_condition 触发必须配置 op');
    }
    const seen = new Set<string>();
    let startIndex = -1;
    let endIndex = -1;
    def.steps.forEach((step, index) => {
        const label = `步骤 ${index + 1}(${step.id || '?'})`;
        if (!step.id || !step.id.trim()) errors.push(`${label} 缺少 id`);
        else if (seen.has(step.id)) errors.push(`步骤 id 重复: ${step.id}`);
        else seen.add(step.id);
        if (!ORCH_STEP_TYPES.includes(step.type as OrchStepType)) {
            errors.push(`${label} 类型不支持: ${step.type}`);
            return;
        }
        if (step.type === 'start') {
            if (startIndex >= 0) errors.push('只允许一个 start 步骤');
            startIndex = index;
        }
        if (step.type === 'end') {
            if (endIndex >= 0) errors.push('只允许一个 end 步骤');
            endIndex = index;
        }
        if (startIndex >= 0 && startIndex !== 0) errors.push('start 必须是第一步');
        if (endIndex >= 0 && endIndex !== def.steps.length - 1) errors.push('end 必须是最后一步');
        if (step.type === 'read_point' || step.type === 'write_point') {
            if (!asString(step.point_external_id).trim()) errors.push(`${label} 必须配置 point_external_id`);
        }
        if (step.type === 'read_point') {
            const expect = asRecord(step.expect);
            if (expect.op !== undefined && !ORCH_OPS.includes(asString(expect.op))) errors.push(`${label} expect.op 不支持: ${asString(expect.op)}`);
            const retry = asRecord(step.retry);
            if (retry.max !== undefined && (asNumber(retry.max) ?? -1) < 0) errors.push(`${label} retry.max 不能为负数`);
            if (retry.interval_ms !== undefined && (asNumber(retry.interval_ms) ?? -1) < 0) errors.push(`${label} retry.interval_ms 不能为负数`);
        }
        if (step.type === 'write_point') {
            const value = asRecord(step.value);
            if (!('const' in value) && !('value' in value) && !(typeof value.var === 'string' && value.var.trim() !== '')) {
                errors.push(`${label} 必须配置写入值（变量或常量）`);
            }
        }
        if (step.type === 'wait' && (asNumber(step.duration_ms) ?? 0) <= 0) errors.push(`${label} duration_ms 必须大于 0`);
        if (step.type === 'condition') {
            const when = asRecord(step.when);
            if (!when || Object.keys(when).length === 0) errors.push(`${label} 缺少 when 条件`);
            if (!ORCH_OPS.includes(asString(when.op))) errors.push(`${label} when.op 不支持: ${asString(when.op) || '(空)'}`);
            if (!isOperandConfigured(when.left)) errors.push(`${label} when.left 未配置`);
            if (!isOperandConfigured(when.right)) errors.push(`${label} when.right 未配置`);
            if (!asString(step.on_false).trim()) errors.push(`${label} 必须配置 on_false`);
        }
        if (step.type === 'notify' && !asString(step.message).trim()) errors.push(`${label} 通知 message 不能为空`);
    });
    return { ok: errors.length === 0, errors };
}

export function validateOrchGraph(graphInput: unknown): OrchValidationResult {
    const graph = asRecord(graphInput);
    const errors: string[] = [];
    const rawPens = Array.isArray(graph.pens) ? graph.pens.map((p) => asRecord(p) as OrchPen) : [];
    const nodeIds = new Set<string>();
    for (const pen of rawPens) {
        if (pen.type !== ORCH_NODE_PEN_TYPE) continue;
        const id = asString(pen.id);
        if (!id) errors.push('存在缺少 id 的编排节点');
        else if (nodeIds.has(id)) errors.push(`编排节点 id 重复: ${id}`);
        else nodeIds.add(id);
    }
    const outgoing = new Map<string, number>();
    const incoming = new Map<string, number>();
    for (const pen of rawPens) {
        const edge = asRecord(pen.orchEdge);
        if (!edge.from && !edge.to) continue;
        const from = asString(edge.from);
        const to = asString(edge.to);
        if (!nodeIds.has(from) || !nodeIds.has(to)) {
            errors.push(`连线引用不存在的节点: ${from || '?'} -> ${to || '?'}`);
            continue;
        }
        outgoing.set(from, (outgoing.get(from) || 0) + 1);
        incoming.set(to, (incoming.get(to) || 0) + 1);
    }
    outgoing.forEach((count, id) => { if (count > 1) errors.push(`v1 仅支持线性链，节点 ${id} 存在多条出边`); });
    incoming.forEach((count, id) => { if (count > 1) errors.push(`v1 仅支持线性链，节点 ${id} 存在多条入边`); });
    const defValidation = validateOrchDefinition(graphToDefinition(graph));
    for (const err of defValidation.errors) if (!errors.includes(err)) errors.push(err);
    return { ok: errors.length === 0, errors };
}