import {
    createDefaultOrchDefinition, definitionToGraph, graphToDefinition, normalizeOrchDefinition,
    ORCH_NODE_PEN_TYPE, validateOrchDefinition, validateOrchGraph,
    type OrchDefinition,
} from '@/components/scada/orchestration/orchMapping';

const sampleDefinition: OrchDefinition = {
    schema: 'edgectrl.orchestration/v1',
    code: 'pump1_start_seq',
    name: '1#泵启动流程',
    edge_code: 'edge-001',
    timeout_ms: 30000,
    trigger: { type: 'manual' },
    vars: [{ name: 'target_speed', type: 'float64', default: 50 }],
    steps: [
        { id: 's1', type: 'condition', when: { op: 'eq', left: { var: 'mode' }, right: { const: 'auto' } }, on_false: 'fail' },
        { id: 's2', type: 'write_point', point_external_id: 'p1', value: { var: 'target_speed' }, on_error: 'stop' },
        { id: 's3', type: 'wait', duration_ms: 500 },
        { id: 's4', type: 'read_point', point_external_id: 'p2', expect: { op: 'gte', value: 90 }, retry: { max: 3, interval_ms: 200 } },
        { id: 's5', type: 'notify', level: 'info', message: '启动完成' },
    ],
};

describe('SCADA orchestration mapping', () => {
    it('definitionToGraph generates node pens and linear edges', () => {
        const graph = definitionToGraph(sampleDefinition);
        const nodePens = (graph.pens || []).filter((p) => p.type === ORCH_NODE_PEN_TYPE);
        const edgePens = (graph.pens || []).filter((p) => (p as { orchEdge?: unknown }).orchEdge);
        expect(nodePens).toHaveLength(5);
        expect(edgePens).toHaveLength(4);
        expect(nodePens.map((p) => p.id)).toEqual(['s1', 's2', 's3', 's4', 's5']);
        expect(edgePens[0].id).toBe('edge:s1->s2');
        expect(graph.orchMeta?.code).toBe('pump1_start_seq');
        expect(graph.orchMeta?.timeout_ms).toBe(30000);
    });

    it('round-trips definition through graph', () => {
        const graph = definitionToGraph(sampleDefinition);
        const back = graphToDefinition(graph);
        expect(back.schema).toBe('edgectrl.orchestration/v1');
        expect(back.code).toBe('pump1_start_seq');
        expect(back.name).toBe('1#泵启动流程');
        expect(back.edge_code).toBe('edge-001');
        expect(back.timeout_ms).toBe(30000);
        expect(back.trigger).toEqual({ type: 'manual' });
        expect(back.vars).toEqual([{ name: 'target_speed', type: 'float64', default: 50 }]);
        expect(back.steps).toEqual(sampleDefinition.steps);
    });

    it('preserves existing node positions when recompiling definition', () => {
        const graph = definitionToGraph(sampleDefinition);
        const moved = JSON.parse(JSON.stringify(graph));
        const node = moved.pens.find((p: { id: string }) => p.id === 's2');
        node.x = 640;
        node.y = 360;
        const next = definitionToGraph({ ...sampleDefinition, timeout_ms: 45000 }, moved);
        const nextNode = (next.pens || []).find((p) => p.id === 's2');
        expect(nextNode?.x).toBe(640);
        expect(nextNode?.y).toBe(360);
        expect(next.orchMeta?.timeout_ms).toBe(45000);
    });

    it('uses edge chain order even when node positions are out of order', () => {
        const graph = definitionToGraph(sampleDefinition);
        const shuffled = JSON.parse(JSON.stringify(graph));
        const node = shuffled.pens.find((p: { id: string }) => p.id === 's1');
        node.y = 9999;
        const back = graphToDefinition(shuffled);
        expect(back.steps.map((s) => s.id)).toEqual(['s1', 's2', 's3', 's4', 's5']);
    });

    it('normalizes definition and defaults trigger/schema', () => {
        const normalized = normalizeOrchDefinition({ steps: [{ type: 'wait', duration_ms: 10 }] });
        expect(normalized.schema).toBe('edgectrl.orchestration/v1');
        expect(normalized.trigger).toEqual({ type: 'manual' });
        expect(normalized.steps[0].id).toBe('step-1');
    });

    it('createDefaultOrchDefinition has start/end and is valid', () => {
        const def = createDefaultOrchDefinition('demo', '示例');
        expect(def.steps.map((s) => s.type)).toEqual(['start', 'end']);
        expect(validateOrchDefinition(def).ok).toBe(true);
    });

    it('validates required fields and duplicate ids', () => {
        const bad: OrchDefinition = {
            schema: 'edgectrl.orchestration/v1',
            trigger: { type: 'manual' },
            steps: [
                { id: 's1', type: 'write_point', point_external_id: '', value: {} },
                { id: 's1', type: 'wait', duration_ms: 0 },
                { id: 's3', type: 'condition', when: {}, on_false: '' },
                { id: 's4', type: 'notify', message: '' },
            ],
        };
        const result = validateOrchDefinition(bad);
        expect(result.ok).toBe(false);
        expect(result.errors.some((e) => e.includes('重复'))).toBe(true);
        expect(result.errors.some((e) => e.includes('point_external_id'))).toBe(true);
        expect(result.errors.some((e) => e.includes('duration_ms'))).toBe(true);
        expect(result.errors.some((e) => e.includes('when'))).toBe(true);
        expect(result.errors.some((e) => e.includes('message'))).toBe(true);
    });

    it('rejects multi-outgoing edges in v1 graph validation', () => {
        const graph = definitionToGraph(sampleDefinition);
        const mutated = JSON.parse(JSON.stringify(graph));
        mutated.pens.push({
            id: 'edge:s1->s5', type: 'line', x: 0, y: 0, width: 1, height: 1,
            anchors: [{ id: '0', x: 0, y: 0 }, { id: '1', x: 1, y: 1 }],
            orchEdge: { from: 's1', to: 's5' },
        });
        const result = validateOrchGraph(mutated);
        expect(result.ok).toBe(false);
        expect(result.errors.some((e) => e.includes('多条出边'))).toBe(true);
    });
});