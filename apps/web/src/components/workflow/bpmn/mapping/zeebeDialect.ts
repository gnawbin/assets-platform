/**
 * BPMN 方言转换核心（纯逻辑，不依赖 bpmn-moddle / bpmn-js）。
 *
 * 为什么这里不 `import bpmn-moddle`：bpmn-moddle@10 是 ESM-only，Jest（CJS）下无法直接引入。
 * 因此本模块只操作**已解析的业务对象树**，由调用方传入 `factory`（moddle 实例本身即实现
 * `create(type, attrs)`），XML 的解析/序列化交给 `zeebeDialectIo.ts`（仅浏览器端使用）。
 *
 * 两个方向：
 * - `applyZeebeDialect`：`assets` → Camunda 8（`zeebe:*`），供「导出 Camunda 8 BPMN」；
 * - `applyAssetsDialect`：Camunda 8（`zeebe:*`）→ `assets`，供「导入外部 BPMN」与
 *   D6「回退 bpmninja 前先降方言」。
 */

import type { EngineFields, ValidationIssue } from '../types';
import { ENGINE_CONFIG_TYPE } from '../moddle/assetsModdle';
import {
    CAMUNDA8_TOPIC_AGENT,
    CAMUNDA8_TOPIC_AGENT_RESUME,
    CAMUNDA8_TOPIC_LLM,
    ZEEBE_PREFIX,
} from '../moddle/zeebeModdle';
import {
    asNumber,
    asString,
    formatCondition,
    parseConditionExpression,
    parseJsonObject,
    parseLiteral,
    readEngineFields,
    readUserTaskAssignee,
} from './helpers';

/** moddle 工厂的最小契约（`bpmn-moddle` 的 Moddle 实例天然满足） */
export interface ModdleFactory {
    create(type: string, attrs?: Record<string, unknown>): any;
}

export interface DialectReport {
    issues: ValidationIssue[];
    /** 实际改写的元素数量，便于日志与断言 */
    changed: number;
}

/** 遍历流程中的全部 flowElement（含子流程递归） */
export function flowElementsOf(definitions: any): any[] {
    const collected: any[] = [];
    const visit = (elements: any[] | undefined): void => {
        (elements || []).forEach((element) => {
            if (!element) return;
            collected.push(element);
            if (Array.isArray(element.flowElements)) visit(element.flowElements);
        });
    };
    (definitions?.rootElements || []).forEach((root: any) => {
        if (Array.isArray(root?.flowElements)) visit(root.flowElements);
    });
    return collected;
}

/** 读取 zeebe 扩展（按 `$type` 精确匹配） */
export function findZeebeExtension(businessObject: any, type: string): any | undefined {
    const values = businessObject?.extensionElements?.values;
    if (!Array.isArray(values)) return undefined;
    return values.find((value: any) => value?.$type === type);
}

/** 读取 zeebe 扩展属性：兼容「已注册描述符（直接属性）」与「未知扩展（`$attrs`）」两种形态 */
export function readZeebeAttr(extension: any, name: string): string {
    if (!extension) return '';
    const direct = extension[name];
    if (direct !== undefined && direct !== null && direct !== '') return asString(direct);
    return asString(extension.$attrs?.[name]);
}

function ensureExtensions(businessObject: any, factory: ModdleFactory): any[] {
    if (!businessObject.extensionElements) {
        businessObject.extensionElements = factory.create('bpmn:ExtensionElements', { values: [] });
    }
    if (!Array.isArray(businessObject.extensionElements.values)) {
        businessObject.extensionElements.values = [];
    }
    return businessObject.extensionElements.values;
}

function setExtension(
    businessObject: any,
    type: string,
    attrs: Record<string, unknown>,
    factory: ModdleFactory
): void {
    ensureExtensions(businessObject, factory);
    businessObject.extensionElements.values = businessObject.extensionElements.values.filter(
        (value: any) => value?.$type !== type
    );
    const clean = Object.fromEntries(
        Object.entries(attrs).filter(([, value]) => value !== undefined && value !== null && value !== '')
    );
    businessObject.extensionElements.values.push(factory.create(type, clean));
}

/** 移除元素上的全部 zeebe 扩展（导入时把外部文件「洗干净」） */
export function removeZeebeExtensions(businessObject: any): number {
    const values = businessObject?.extensionElements?.values;
    if (!Array.isArray(values)) return 0;
    const kept = values.filter((value: any) => !asString(value?.$type).startsWith(`${ZEEBE_PREFIX}:`));
    const removed = values.length - kept.length;
    if (removed > 0) businessObject.extensionElements.values = kept;
    return removed;
}

/** 写入未知属性（bpmn-moddle 会放进 `$attrs` 并原样序列化） */
function setAttr(businessObject: any, name: string, value: string): void {
    if (!businessObject.$attrs || typeof businessObject.$attrs !== 'object') {
        businessObject.$attrs = {};
    }
    businessObject.$attrs[name] = value;
}

/** 写入 `assets:EngineConfig`（存在则合并，不存在则创建） */
function upsertEngineConfig(
    businessObject: any,
    attrs: Record<string, unknown>,
    factory: ModdleFactory
): void {
    const clean = Object.fromEntries(
        Object.entries(attrs).filter(([, value]) => value !== undefined && value !== null && value !== '')
    );
    if (Object.keys(clean).length === 0) return;
    const values = ensureExtensions(businessObject, factory);
    const existing = values.find((value: any) => value?.$type === ENGINE_CONFIG_TYPE);
    if (existing) {
        Object.assign(existing, clean);
        return;
    }
    values.push(factory.create(ENGINE_CONFIG_TYPE, clean));
}

/**
 * ServiceTask 的任务类型（topic）。
 *
 * 与后端 `BpmnCompiler::compile` 的语义保持一致：
 * `agent → ai-agent-task`、`llm → ai-llm-task`、`skill:<skillId>`，否则回退到节点 id
 * （与 bpmn-parser 的 `service_task_topic()` 一致）。
 */
export function topicForEngine(engine: EngineFields, nodeId: string): string {
    if (engine.kind === 'agent') return CAMUNDA8_TOPIC_AGENT;
    if (engine.kind === 'llm') return CAMUNDA8_TOPIC_LLM;
    if (asString(engine.skillId)) return `skill:${asString(engine.skillId)}`;
    const params = parseJsonObject(engine.params);
    const explicit = asString(params.topic) || asString(params.handler);
    return explicit || nodeId;
}

/** EngineConfig → `zeebe:taskHeaders`（job worker 靠它拿到 prompt / 模型参数等） */
export function headersForEngine(engine: EngineFields): { key: string; value: string }[] {
    const merged = new Map<string, string>();
    const params = parseJsonObject(engine.params);
    Object.entries(params).forEach(([key, value]) => {
        if (value === undefined || value === null) return;
        merged.set(key, typeof value === 'string' ? value : JSON.stringify(value));
    });

    const wellKnown: [string, unknown][] = [
        ['prompt', engine.prompt],
        ['model', engine.model],
        ['temperature', engine.temperature],
        ['maxTokens', engine.maxTokens],
        ['tools', engine.tools],
        ['maxIterations', engine.maxIterations],
        ['interruptPolicy', engine.interruptPolicy],
        ['outputSchema', engine.outputSchema],
        ['skillId', engine.skillId],
        ['timeout', engine.timeout],
    ];
    wellKnown.forEach(([key, value]) => {
        if (value === undefined || value === null || value === '') return;
        merged.set(key, typeof value === 'string' ? value : JSON.stringify(value));
    });

    return Array.from(merged, ([key, value]) => ({ key, value }));
}

/**
 * `assets` → Camunda 8（`zeebe:*`）。
 *
 * 幂等：重复调用只替换同名 zeebe 扩展，不会重复追加。
 * 返回的 `issues` 中 `level === 'error'` 的项必须阻止导出。
 */
export function applyZeebeDialect(definitions: any, factory: ModdleFactory): DialectReport {
    const issues: ValidationIssue[] = [];
    let changed = 0;

    flowElementsOf(definitions).forEach((element) => {
        const elementId = asString(element.id);
        const label = asString(element.name) || elementId;

        switch (element.$type) {
            case 'bpmn:ServiceTask': {
                const engine = readEngineFields(element);
                const topic = topicForEngine(engine, elementId);
                const retries = asNumber(engine.retries) ?? 3;
                setExtension(
                    element,
                    'zeebe:TaskDefinition',
                    { type: topic, retries: String(retries) },
                    factory
                );
                const headers = headersForEngine(engine);
                if (headers.length > 0) {
                    setExtension(
                        element,
                        'zeebe:TaskHeaders',
                        {
                            values: headers.map((header) =>
                                factory.create('zeebe:Header', { key: header.key, value: header.value })
                            ),
                        },
                        factory
                    );
                }
                changed += 1;
                break;
            }

            case 'bpmn:UserTask': {
                const engine = readEngineFields(element);
                const rawAssignee = readUserTaskAssignee(element) || asString(engine.assignee);
                const groups = asString(engine.candidateGroups)
                    .split(',')
                    .map((item) => item.trim())
                    .filter(Boolean);
                let assignee = rawAssignee;
                if (rawAssignee.startsWith('group:')) {
                    // 平台会签：引擎侧只落 candidateGroups，投票仍走 workflow_approval_group
                    groups.unshift(rawAssignee.slice('group:'.length));
                    assignee = '';
                }
                const candidateUsers = asString(engine.assigneeIds)
                    .split(',')
                    .map((item) => item.trim())
                    .filter(Boolean);

                setExtension(
                    element,
                    'zeebe:AssignmentDefinition',
                    {
                        assignee: assignee || undefined,
                        candidateGroups: groups.length > 0 ? groups.join(',') : undefined,
                        candidateUsers: candidateUsers.length > 0 ? candidateUsers.join(',') : undefined,
                    },
                    factory
                );
                if (asString(engine.formKey)) {
                    setExtension(element, 'zeebe:FormDefinition', { formId: asString(engine.formKey) }, factory);
                }
                if (!assignee && groups.length === 0 && candidateUsers.length === 0) {
                    issues.push({
                        level: 'warning',
                        elementId,
                        message: `人工审批「${label}」没有指定审批人/候选组，导出到 Camunda 8 后任务将无人认领。`,
                    });
                }
                changed += 1;
                break;
            }

            case 'bpmn:CallActivity': {
                const engine = readEngineFields(element);
                const processId = asString(element.calledElement) || asString(engine.wfType);
                if (!processId) {
                    issues.push({
                        level: 'error',
                        elementId,
                        message: `子流程「${label}」缺少 calledElement，Camunda 8 无法解析调用目标。`,
                    });
                    break;
                }
                setExtension(
                    element,
                    'zeebe:CalledElement',
                    { processId, propagateAllChildVariables: true },
                    factory
                );
                changed += 1;
                break;
            }

            case 'bpmn:StartEvent': {
                const isMessage =
                    Array.isArray(element.eventDefinitions) &&
                    element.eventDefinitions.some(
                        (definition: any) => definition?.$type === 'bpmn:MessageEventDefinition'
                    );
                if (!isMessage) break;
                const engine = readEngineFields(element);
                const correlationKey = asString(engine.correlationKey);
                if (!correlationKey) {
                    issues.push({
                        level: 'error',
                        elementId,
                        message: `消息开始事件「${label}」缺少 correlationKey，Camunda 8 无法部署消息订阅。`,
                    });
                    break;
                }
                setExtension(element, 'zeebe:Subscription', { correlationKey }, factory);
                changed += 1;
                break;
            }

            case 'bpmn:ScriptTask':
                issues.push({
                    level: 'error',
                    elementId,
                    message: `脚本任务「${label}」使用 Rhai，仅 bpmninja 可执行；Camunda 8 需改为 job worker 节点。`,
                });
                break;

            case 'bpmn:SequenceFlow': {
                const body = asString(element.conditionExpression?.body);
                if (!body) break;
                const parsed = parseConditionExpression(body);
                if (!parsed) {
                    issues.push({
                        level: 'error',
                        elementId,
                        message: `连线「${label}」的条件（${body}）不是结构化条件，无法生成 FEEL；请改用 field / operator / value 编辑。`,
                    });
                    break;
                }
                const feel = formatCondition(
                    'zeebe',
                    parsed.field,
                    parsed.operator,
                    parseLiteral(parsed.value)
                );
                element.conditionExpression = factory.create('bpmn:FormalExpression', { body: feel });
                changed += 1;
                break;
            }

            default:
                break;
        }
    });

    return { issues, changed };
}

/** 移除 `definitions` 上的 zeebe 命名空间声明，使 `detectDialect` 判定为 assets */
function stripZeebeNamespace(definitions: any): void {
    const attrs = definitions?.$attrs;
    if (attrs && typeof attrs === 'object') {
        Object.keys(attrs).forEach((key) => {
            if (key === 'xmlns:zeebe') delete attrs[key];
        });
    }
    if (definitions?.$ns && typeof definitions.$ns === 'object') {
        delete definitions.$ns[ZEEBE_PREFIX];
    }
}

/**
 * Camunda 8（`zeebe:*`）→ `assets` 方言。
 *
 * 用于两处：① 导入外部 Camunda 8 文件；② D6「声明 camunda8 但不可用时回退 bpmninja」。
 * blocking 项（无法在 bpmninja 等价执行）返回 `level === 'error'`，调用方**必须中止**。
 */
export function applyAssetsDialect(definitions: any, factory: ModdleFactory): DialectReport {
    const issues: ValidationIssue[] = [];
    let changed = 0;

    flowElementsOf(definitions).forEach((element) => {
        const elementId = asString(element.id);
        const label = asString(element.name) || elementId;

        switch (element.$type) {
            case 'bpmn:ServiceTask': {
                const taskDefinition = findZeebeExtension(element, 'zeebe:TaskDefinition');
                const topic = readZeebeAttr(taskDefinition, 'type');
                if (!topic) {
                    issues.push({
                        level: 'error',
                        elementId,
                        message: `服务任务「${label}」缺少 zeebe:taskDefinition@type，bpmninja 会把 topic 退化为节点 id，无法等价执行。`,
                    });
                } else {
                    setAttr(element, 'data-topic', topic);
                    element.implementation =
                        topic === CAMUNDA8_TOPIC_AGENT || topic === CAMUNDA8_TOPIC_AGENT_RESUME
                            ? '##Agent'
                            : topic === CAMUNDA8_TOPIC_LLM
                              ? '##LLM'
                              : '##Skill';
                    changed += 1;
                }

                const taskHeaders = findZeebeExtension(element, 'zeebe:TaskHeaders');
                const headers: any[] = Array.isArray(taskHeaders?.values) ? taskHeaders.values : [];
                if (headers.length > 0) {
                    const params: Record<string, string> = {};
                    const engineAttrs: Record<string, unknown> = {};
                    headers.forEach((header: any) => {
                        const key = readZeebeAttr(header, 'key');
                        const value = readZeebeAttr(header, 'value');
                        if (!key) return;
                        const engineKey = KNOWN_HEADER_KEYS.get(key);
                        if (engineKey) engineAttrs[engineKey] = value;
                        else params[key] = value;
                    });
                    if (Object.keys(params).length > 0) {
                        engineAttrs.params = JSON.stringify(params);
                    }
                    upsertEngineConfig(element, engineAttrs, factory);
                    changed += 1;
                }
                removeZeebeExtensions(element);
                break;
            }

            case 'bpmn:UserTask': {
                if (element.loopCharacteristics) {
                    issues.push({
                        level: 'error',
                        elementId,
                        message: `人工审批「${label}」是多实例 UserTask，bpmninja 解析器直接拒绝（reject_multi_instance），请改为平台会签（approvalType=all/any）。`,
                    });
                }
                const assignment = findZeebeExtension(element, 'zeebe:AssignmentDefinition');
                const assignee = readZeebeAttr(assignment, 'assignee');
                const candidateGroups = readZeebeAttr(assignment, 'candidateGroups');
                const candidateUsers = readZeebeAttr(assignment, 'candidateUsers');

                const resolvedAssignee =
                    assignee || (candidateGroups ? `group:${candidateGroups.split(',')[0].trim()}` : '');
                if (resolvedAssignee) {
                    setAttr(element, 'data-assignee', resolvedAssignee);
                    changed += 1;
                }
                if (candidateUsers) {
                    setAttr(element, 'data-assignee-ids', candidateUsers);
                    changed += 1;
                }
                if (candidateGroups) {
                    issues.push({
                        level: 'warning',
                        elementId,
                        message: `人工审批「${label}」的 candidateGroups 已映射为平台会签组（group:…）；候选组语义由 workflow_approval_group 接管。`,
                    });
                }
                const formDefinition = findZeebeExtension(element, 'zeebe:FormDefinition');
                const formId = readZeebeAttr(formDefinition, 'formId') || readZeebeAttr(formDefinition, 'formKey');
                if (formId) {
                    upsertEngineConfig(element, { formKey: formId }, factory);
                    issues.push({
                        level: 'warning',
                        elementId,
                        message: `人工审批「${label}」的表单 ${formId} 已记录到 assets:EngineConfig.formKey；bpmninja 不渲染 Camunda 表单。`,
                    });
                }
                removeZeebeExtensions(element);
                break;
            }

            case 'bpmn:CallActivity': {
                const calledElement = findZeebeExtension(element, 'zeebe:CalledElement');
                const processId = readZeebeAttr(calledElement, 'processId');
                if (processId) {
                    element.calledElement = processId;
                    upsertEngineConfig(element, { kind: 'workflow', wfType: processId }, factory);
                    changed += 1;
                }
                removeZeebeExtensions(element);
                break;
            }

            case 'bpmn:StartEvent': {
                const subscription = findZeebeExtension(element, 'zeebe:Subscription');
                const correlationKey = readZeebeAttr(subscription, 'correlationKey');
                if (correlationKey) {
                    upsertEngineConfig(element, { correlationKey }, factory);
                    issues.push({
                        level: 'warning',
                        elementId,
                        message: `消息开始事件「${label}」的 correlationKey（${correlationKey}）已保存到 EngineConfig；bpmninja 不按业务键关联消息，仅作记录。`,
                    });
                }
                removeZeebeExtensions(element);
                break;
            }

            case 'bpmn:ScriptTask':
                issues.push({
                    level: 'warning',
                    elementId,
                    message: `脚本任务「${label}」来自 Camunda 8 文件，脚本语言/语义需人工核对（bpmninja 只执行 Rhai）。`,
                });
                removeZeebeExtensions(element);
                break;

            case 'bpmn:SequenceFlow': {
                const body = asString(element.conditionExpression?.body);
                if (!body) break;
                const parsed = parseConditionExpression(body);
                if (!parsed) {
                    issues.push({
                        level: 'error',
                        elementId,
                        message: `连线「${label}」的条件是自由 FEEL 表达式（${body}），无法转换为平台结构化条件，bpmninja 无法执行。`,
                    });
                    break;
                }
                element.conditionExpression = factory.create('bpmn:FormalExpression', {
                    body: formatCondition('assets', parsed.field, parsed.operator, parseLiteral(parsed.value)),
                });
                changed += 1;
                break;
            }

            default:
                break;
        }
    });

    stripZeebeNamespace(definitions);
    return { issues, changed };
}

/** `zeebe:taskHeaders` 中与 EngineConfig 同名的键（其余键落到 `params` JSON） */
const KNOWN_HEADER_KEYS = new Map<string, string>([
    ['prompt', 'prompt'],
    ['model', 'model'],
    ['temperature', 'temperature'],
    ['maxTokens', 'maxTokens'],
    ['tools', 'tools'],
    ['maxIterations', 'maxIterations'],
    ['interruptPolicy', 'interruptPolicy'],
    ['outputSchema', 'outputSchema'],
    ['skillId', 'skillId'],
    ['skillName', 'skillName'],
    ['timeout', 'timeout'],
    ['correlationKey', 'correlationKey'],
]);






