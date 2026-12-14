/**
 * `zeebe` BPMN 扩展命名空间的**最小自维护子集**。
 *
 * 为什么不用 `zeebe-bpmn-moddle` 包：
 * - 该包的 peer 是 `moddle >= 8.2.0`，本项目 `bpmn-moddle 10.3.1` 虽然兼容，但它是 ESM-only，
 *   Jest（CJS + next/jest 默认不 transform node_modules）里无法直接引入；
 * - 本方案只需要「写/读」8 个扩展，自维护子集零依赖、可完全覆盖，且命名与
 *   `zeebe-bpmn-moddle@2.0.1/resources/zeebe.json` 一致，导出的 XML 与官方一致。
 *
 * 注意：这里的类型只用于序列化/反序列化，不参与执行；执行侧要么是 bpmninja（`assets` 方言），
 * 要么是 Camunda 8 集群（`zeebe` 方言）。
 */

export const ZEEBE_PREFIX = 'zeebe';
export const ZEEBE_URI = 'http://camunda.org/schema/zeebe/1.0';

export const zeebeModdle = {
    name: 'Zeebe',
    uri: ZEEBE_URI,
    prefix: ZEEBE_PREFIX,
    xml: {
        tagAlias: 'lowerCase',
    },
    associations: [],
    types: [
        {
            name: 'TaskDefinition',
            superClass: ['Element'],
            meta: {
                allowedIn: ['bpmn:ServiceTask', 'bpmn:BusinessRuleTask', 'bpmn:ScriptTask', 'bpmn:SendTask'],
            },
            properties: [
                { name: 'type', isAttr: true, type: 'String' },
                { name: 'retries', isAttr: true, type: 'String' },
            ],
        },
        {
            name: 'TaskHeaders',
            superClass: ['Element'],
            meta: {
                allowedIn: ['bpmn:ServiceTask', 'bpmn:BusinessRuleTask', 'bpmn:ScriptTask', 'bpmn:SendTask'],
            },
            properties: [{ name: 'values', type: 'Header', isMany: true }],
        },
        {
            name: 'Header',
            superClass: ['Element'],
            properties: [
                { name: 'key', isAttr: true, type: 'String' },
                { name: 'value', isAttr: true, type: 'String' },
            ],
        },
        {
            name: 'AssignmentDefinition',
            superClass: ['Element'],
            meta: { allowedIn: ['bpmn:UserTask'] },
            properties: [
                { name: 'assignee', isAttr: true, type: 'String' },
                { name: 'candidateGroups', isAttr: true, type: 'String' },
                { name: 'candidateUsers', isAttr: true, type: 'String' },
            ],
        },
        {
            name: 'CalledElement',
            superClass: ['Element'],
            meta: { allowedIn: ['bpmn:CallActivity'] },
            properties: [
                { name: 'processId', isAttr: true, type: 'String' },
                { name: 'propagateAllChildVariables', isAttr: true, type: 'Boolean' },
                { name: 'propagateAllParentVariables', isAttr: true, type: 'Boolean' },
                { name: 'bindingType', isAttr: true, type: 'String' },
                { name: 'versionTag', isAttr: true, type: 'String' },
            ],
        },
        {
            name: 'FormDefinition',
            superClass: ['Element'],
            meta: { allowedIn: ['bpmn:UserTask', 'bpmn:StartEvent'] },
            properties: [
                // Camunda 8.6 起用 formId；formKey 为 8.5 及更早的字段，保留以兼容导入
                { name: 'formId', isAttr: true, type: 'String' },
                { name: 'formKey', isAttr: true, type: 'String' },
                { name: 'bindingType', isAttr: true, type: 'String' },
                { name: 'versionTag', isAttr: true, type: 'String' },
            ],
        },
        {
            name: 'Subscription',
            superClass: ['Element'],
            meta: { allowedIn: ['bpmn:Message', 'bpmn:StartEvent', 'bpmn:IntermediateCatchEvent', 'bpmn:BoundaryEvent'] },
            properties: [{ name: 'correlationKey', isAttr: true, type: 'String' }],
        },
        {
            name: 'LoopCharacteristics',
            superClass: ['Element'],
            meta: { allowedIn: ['bpmn:MultiInstanceLoopCharacteristics'] },
            properties: [
                { name: 'inputCollection', isAttr: true, type: 'String' },
                { name: 'inputElement', isAttr: true, type: 'String' },
                { name: 'outputCollection', isAttr: true, type: 'String' },
                { name: 'outputElement', isAttr: true, type: 'String' },
            ],
        },
    ],
};

/** 本方案写入的 zeebe 扩展类型（用于清理/识别） */
export const ZEEBE_TYPES = [
    'zeebe:TaskDefinition',
    'zeebe:TaskHeaders',
    'zeebe:AssignmentDefinition',
    'zeebe:CalledElement',
    'zeebe:FormDefinition',
    'zeebe:Subscription',
    'zeebe:LoopCharacteristics',
] as const;

/** Camunda 8 任务类型常量（与后端 `TOPIC_AGENT` / `TOPIC_AGENT_RESUME` 对齐） */
export const CAMUNDA8_TOPIC_AGENT = 'ai-agent-task';
export const CAMUNDA8_TOPIC_AGENT_RESUME = 'ai-agent-resume';
export const CAMUNDA8_TOPIC_LLM = 'ai-llm-task';
