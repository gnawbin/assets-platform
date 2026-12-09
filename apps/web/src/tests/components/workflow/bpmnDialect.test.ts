/**
 * 方言转换契约测试（P1 / P1.5）。
 *
 * 这里不引入 bpmn-moddle（ESM-only，Jest 下不可用）：
 * - 纯逻辑（条件表达式、嗅探、校验）直接测 `helpers.ts`；
 * - 树转换测 `zeebeDialect.ts`，用最小 moddle 工厂替身（与 bpmnExtensions.test.ts 同一手法）。
 *
 * XML 的解析/序列化（`zeebeDialectIo.ts`）只是薄封装，靠 `pnpm build` + 浏览器手工验证覆盖。
 */

import {
    detectDialect,
    formatCondition,
    normalizeFeelExpression,
    parseConditionExpression,
    validateForDialect,
} from '@/components/workflow/bpmn/mapping/helpers';
import {
    applyAssetsDialect,
    applyZeebeDialect,
    findZeebeExtension,
    headersForEngine,
    topicForEngine,
} from '@/components/workflow/bpmn/mapping/zeebeDialect';
import type { WorkflowDefinition } from '@/services/workflowService';

const ENGINE_CONFIG = 'assets:EngineConfig';

/** 模拟 moddle 工厂：`create(type, attrs)` 直接产出带 `$type` 的对象 */
function createFakeFactory() {
    return {
        create(type: string, attrs: Record<string, unknown> = {}) {
            return { $type: type, $attrs: {}, ...attrs };
        },
    };
}

function engineConfig(attrs: Record<string, unknown>) {
    return { $type: ENGINE_CONFIG, $attrs: {}, ...attrs };
}

function flowElement(
    type: string,
    attrs: Record<string, unknown> = {},
    engine?: Record<string, unknown>
) {
    const element: any = { $type: type, $attrs: {}, ...attrs };
    if (engine) {
        element.extensionElements = {
            $type: 'bpmn:ExtensionElements',
            values: [engineConfig(engine)],
        };
    }
    return element;
}

function definitionsWith(flowElements: any[]) {
    return {
        $type: 'bpmn:Definitions',
        $attrs: {},
        rootElements: [{ $type: 'bpmn:Process', flowElements }],
    };
}

function baseDefinition(overrides: Partial<WorkflowDefinition> = {}): WorkflowDefinition {
    return {
        name: '方言测试',
        version: '1.0.0',
        nodes: [{ id: 'start', type: 'trigger', label: '开始', position: { x: 0, y: 0 } }],
        edges: [],
        ...overrides,
    };
}

describe('方言嗅探', () => {
    it('识别 assets 与 zeebe 方言', () => {
        expect(detectDialect('<?xml version="1.0"?><bpmn:definitions/>')).toBe('assets');
        expect(
            detectDialect(
                '<bpmn:definitions xmlns:zeebe="http://camunda.org/schema/zeebe/1.0"></bpmn:definitions>'
            )
        ).toBe('zeebe');
        expect(detectDialect('')).toBe('assets');
    });
});

describe('条件表达式：assets ⇄ FEEL', () => {
    it('按方言生成 conditionExpression', () => {
        expect(formatCondition('assets', 'amount', '>', 100)).toBe('${amount > 100}');
        expect(formatCondition('zeebe', 'amount', '>', 100)).toBe('= amount > 100');
        expect(formatCondition('zeebe', 'status', '==', 'done')).toBe('= status = "done"');
        expect(formatCondition('zeebe', 'tags', 'contains', 'urgent')).toBe('= contains(tags, "urgent")');
        expect(formatCondition('zeebe', 'remark', 'is_empty', '')).toBe('= remark = null');
        expect(formatCondition('zeebe', '', '>', 1)).toBe('');
    });

    it('把 FEEL 归一化后复用同一条解析路径', () => {
        expect(normalizeFeelExpression('= status = "done"')).toBe('status == "done"');
        expect(normalizeFeelExpression('= remark = null')).toBe('isEmpty(remark)');
        expect(normalizeFeelExpression("= contains(tags, 'urgent')")).toBe(
            "contains(tags, 'urgent')"
        );

        expect(parseConditionExpression('= amount > 100')).toEqual({
            field: 'amount',
            operator: '>',
            value: '100',
        });
        expect(parseConditionExpression('= status = "done"')).toEqual({
            field: 'status',
            operator: '==',
            value: 'done',
        });
        expect(parseConditionExpression('= contains(tags, "urgent")')).toEqual({
            field: 'tags',
            operator: 'contains',
            value: 'urgent',
        });
        expect(parseConditionExpression('= remark = null')).toEqual({
            field: 'remark',
            operator: 'is_empty',
            value: '',
        });
    });

    it('自由 FEEL 无法结构化 → 返回 null（导出时阻断）', () => {
        expect(parseConditionExpression('= a and b')).toBeNull();
        expect(parseConditionExpression('= sum(items) > 10')).toBeNull();
    });
});

describe('topic / headers 与后端语义对齐', () => {
    it('agent / llm / skill / 回退到节点 id', () => {
        expect(topicForEngine({ kind: 'agent' }, 'n1')).toBe('ai-agent-task');
        expect(topicForEngine({ kind: 'llm' }, 'n1')).toBe('ai-llm-task');
        expect(topicForEngine({ kind: 'skill', skillId: 'ocr' }, 'n1')).toBe('skill:ocr');
        expect(topicForEngine({ kind: 'skill' }, 'n1')).toBe('n1');
        expect(topicForEngine({ kind: 'skill', params: '{"topic":"custom-topic"}' }, 'n1')).toBe(
            'custom-topic'
        );
    });

    it('EngineConfig → taskHeaders（params 展开 + 已知字段）', () => {
        const headers = headersForEngine({
            kind: 'agent',
            prompt: '总结文档',
            temperature: 0.2,
            params: '{"region":"cn"}',
        });
        const byKey = Object.fromEntries(headers.map((header) => [header.key, header.value]));
        expect(byKey.prompt).toBe('总结文档');
        expect(byKey.temperature).toBe('0.2');
        expect(byKey.region).toBe('cn');
    });
});

describe('applyZeebeDialect：assets → Camunda 8', () => {
    it('ServiceTask 写入 taskDefinition + taskHeaders', () => {
        const factory = createFakeFactory();
        const serviceTask = flowElement(
            'bpmn:ServiceTask',
            { id: 'agent_1', name: 'AI Agent' },
            { kind: 'agent', prompt: '总结', temperature: 0.3 }
        );
        const report = applyZeebeDialect(definitionsWith([serviceTask]), factory);

        const taskDefinition = findZeebeExtension(serviceTask, 'zeebe:TaskDefinition');
        expect(taskDefinition.type).toBe('ai-agent-task');
        expect(taskDefinition.retries).toBe('3');

        const taskHeaders = findZeebeExtension(serviceTask, 'zeebe:TaskHeaders');
        const headers = Object.fromEntries(
            taskHeaders.values.map((header: any) => [header.key, header.value])
        );
        expect(headers.prompt).toBe('总结');
        expect(headers.temperature).toBe('0.3');
        expect(report.issues).toHaveLength(0);
    });

    it('UserTask 写入 assignmentDefinition；group: 前缀转 candidateGroups', () => {
        const factory = createFakeFactory();
        const single = flowElement('bpmn:UserTask', {
            id: 'u1',
            name: '单人会签',
            $attrs: { 'data-assignee': '101' },
        });
        const group = flowElement('bpmn:UserTask', {
            id: 'u2',
            name: '多人会签',
            $attrs: { 'data-assignee': 'group:finance' },
        });
        applyZeebeDialect(definitionsWith([single, group]), factory);

        expect(findZeebeExtension(single, 'zeebe:AssignmentDefinition').assignee).toBe('101');
        const groupDefinition = findZeebeExtension(group, 'zeebe:AssignmentDefinition');
        expect(groupDefinition.assignee).toBeUndefined();
        expect(groupDefinition.candidateGroups).toBe('finance');
    });

    it('SequenceFlow 条件转 FEEL；ScriptTask 阻断', () => {
        const factory = createFakeFactory();
        const flow = flowElement('bpmn:SequenceFlow', {
            id: 'f1',
            conditionExpression: { body: '${amount > 100}' },
        });
        const script = flowElement('bpmn:ScriptTask', { id: 's1', name: '脚本' });
        const report = applyZeebeDialect(definitionsWith([flow, script]), factory);

        expect(flow.conditionExpression.body).toBe('= amount > 100');
        expect(
            report.issues.some((issue) => issue.level === 'error' && issue.elementId === 's1')
        ).toBe(true);
    });

    it('幂等：重复转换不会追加重复扩展', () => {
        const factory = createFakeFactory();
        const serviceTask = flowElement('bpmn:ServiceTask', { id: 'n1' }, { kind: 'llm' });
        const definitions = definitionsWith([serviceTask]);

        applyZeebeDialect(definitions, factory);
        applyZeebeDialect(definitions, factory);

        const extensions = serviceTask.extensionElements.values.filter(
            (value: any) => value.$type === 'zeebe:TaskDefinition'
        );
        expect(extensions).toHaveLength(1);
    });
});

describe('applyAssetsDialect：Camunda 8 → assets', () => {
    it('ServiceTask：taskDefinition/headers 回填 data-topic 与 EngineConfig', () => {
        const factory = createFakeFactory();
        const serviceTask: any = {
            $type: 'bpmn:ServiceTask',
            id: 'svc_1',
            name: 'OCR',
            $attrs: {},
            extensionElements: {
                values: [
                    { $type: 'zeebe:TaskDefinition', type: 'skill:ocr', retries: '5' },
                    {
                        $type: 'zeebe:TaskHeaders',
                        values: [
                            { $type: 'zeebe:Header', key: 'prompt', value: '识别' },
                            { $type: 'zeebe:Header', key: 'region', value: 'cn' },
                        ],
                    },
                ],
            },
        };
        const report = applyAssetsDialect(definitionsWith([serviceTask]), factory);

        expect(serviceTask.$attrs['data-topic']).toBe('skill:ocr');
        expect(serviceTask.implementation).toBe('##Skill');
        const engineConfigValue = serviceTask.extensionElements.values.find(
            (value: any) => value.$type === ENGINE_CONFIG
        );
        expect(engineConfigValue.prompt).toBe('识别');
        expect(engineConfigValue.params).toBe('{"region":"cn"}');
        // zeebe 扩展必须清干净，否则 detectDialect 会一直判定为 zeebe
        expect(
            serviceTask.extensionElements.values.filter((value: any) =>
                String(value.$type).startsWith('zeebe:')
            )
        ).toHaveLength(0);
        expect(report.issues).toHaveLength(0);
    });

    it('UserTask：assignmentDefinition → data-assignee；多实例阻断', () => {
        const factory = createFakeFactory();
        const task: any = {
            $type: 'bpmn:UserTask',
            id: 'u1',
            $attrs: {},
            extensionElements: {
                values: [{ $type: 'zeebe:AssignmentDefinition', assignee: 'legal-team' }],
            },
        };
        const multi: any = {
            $type: 'bpmn:UserTask',
            id: 'u2',
            name: '多实例',
            $attrs: {},
            loopCharacteristics: { $type: 'bpmn:MultiInstanceLoopCharacteristics' },
        };
        const report = applyAssetsDialect(definitionsWith([task, multi]), factory);

        expect(task.$attrs['data-assignee']).toBe('legal-team');
        expect(
            report.issues.some((issue) => issue.level === 'error' && issue.elementId === 'u2')
        ).toBe(true);
    });

    it('缺少 taskDefinition / 自由 FEEL 条件都阻断', () => {
        const factory = createFakeFactory();
        const serviceTask: any = { $type: 'bpmn:ServiceTask', id: 'svc', $attrs: {} };
        const flow: any = {
            $type: 'bpmn:SequenceFlow',
            id: 'f1',
            conditionExpression: { body: '= a and b' },
        };
        const report = applyAssetsDialect(definitionsWith([serviceTask, flow]), factory);

        expect(report.issues.filter((issue) => issue.level === 'error')).toHaveLength(2);
    });
});

describe('往返：assets → zeebe → assets 语义等价', () => {
    it('topic / 审批人 / 条件都保持一致', () => {
        const factory = createFakeFactory();
        const serviceTask = flowElement(
            'bpmn:ServiceTask',
            { id: 'n1', name: 'LLM' },
            { kind: 'llm', prompt: '写摘要' }
        );
        const userTask = flowElement('bpmn:UserTask', {
            id: 'n2',
            name: '审批',
            $attrs: { 'data-assignee': '101' },
        });
        const flow = flowElement('bpmn:SequenceFlow', {
            id: 'f1',
            conditionExpression: { body: '${amount > 100}' },
        });
        const definitions = definitionsWith([serviceTask, userTask, flow]);

        applyZeebeDialect(definitions, factory);
        expect(findZeebeExtension(serviceTask, 'zeebe:TaskDefinition').type).toBe('ai-llm-task');

        const report = applyAssetsDialect(definitions, factory);

        expect(report.issues.filter((issue) => issue.level === 'error')).toHaveLength(0);
        expect(serviceTask.$attrs['data-topic']).toBe('ai-llm-task');
        expect(userTask.$attrs['data-assignee']).toBe('101');
        expect(flow.conditionExpression.body).toBe('${amount > 100}');
        const engineConfigValue = serviceTask.extensionElements.values.find(
            (value: any) => value.$type === ENGINE_CONFIG
        );
        expect(engineConfigValue.prompt).toBe('写摘要');
    });
});

describe('validateForDialect：导出前的 IR 级硬限制', () => {
    it('assets 方言不做额外限制', () => {
        expect(validateForDialect(baseDefinition(), 'assets')).toHaveLength(0);
    });

    it('zeebe 方言下 Rhai 脚本 / 缺 correlationKey 的消息事件报错', () => {
        const definition = baseDefinition({
            nodes: [
                {
                    id: 'start',
                    type: 'trigger',
                    label: 'Webhook',
                    position: { x: 0, y: 0 },
                    config: { trigger_type: 'webhook' },
                },
                { id: 'code', type: 'code', label: '脚本', position: { x: 0, y: 0 } },
            ],
        });
        const issues = validateForDialect(definition, 'zeebe');
        expect(issues.filter((issue) => issue.level === 'error')).toHaveLength(2);
    });

    it('会签/或签只给 warning（由平台审批组承担）', () => {
        const definition = baseDefinition({
            nodes: [
                {
                    id: 'approve',
                    type: 'approval',
                    label: '会签',
                    position: { x: 0, y: 0 },
                    config: { approval_type: 'all' },
                },
            ],
        });
        const issues = validateForDialect(definition, 'zeebe');
        expect(issues).toHaveLength(1);
        expect(issues[0].level).toBe('warning');
    });
});
