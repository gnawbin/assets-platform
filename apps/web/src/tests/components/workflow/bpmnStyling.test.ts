/**
 * AssetsStylingModule 的 marker 着色回归测试。
 *
 * 背景：着色服务监听 element.changed，而 diagram-js 会把「本次命令动作删掉的元素」
 * 也放进事件里（删除元素、清空名称移除外部标签、bpmnReplace 换类型、undo 回滚创建）。
 * 旧实现直接 canvas.removeMarker(element.id, …)，Canvas._resolveElement() 解析不到
 * 该 id 时会读 undefined.markers，抛 TypeError:
 * "Cannot read properties of undefined (reading 'markers')"。
 *
 * 这里用假的 eventBus / canvas / elementRegistry 固化四条契约：
 * - 画布上活着的节点：按业务语义加 marker，且传的是注册表中的元素对象；
 * - 已从注册表移除的元素：静默跳过，不抛错、不碰 canvas；
 * - 标签（type === 'label'）与连线：完全不参与着色；
 * - import.done 后按注册表全量重刷。
 */

import { AssetsStylingService } from '@/components/workflow/bpmn/modeler/AssetsStylingModule';

type Listener = (event: any) => void;

/** 与模块内部 KIND_MARKERS 对齐：每次刷新都会先清掉全部语义 marker */
const KIND_MARKER_COUNT = 7;

function createShape(id: string, type: string, businessObject: Record<string, any> = {}) {
    return { id, type, businessObject: { $type: type, ...businessObject } };
}

function createHarness(elements: any[] = []) {
    const listeners: Record<string, Listener[]> = {};
    const addMarkerCalls: Array<{ marker: string; element: any }> = [];
    const removeMarkerCalls: Array<{ marker: string; element: any }> = [];

    const canvas = {
        addMarker(element: any, marker: string) {
            addMarkerCalls.push({ marker, element });
        },
        removeMarker(element: any, marker: string) {
            removeMarkerCalls.push({ marker, element });
        },
    };

    const registry = new Map<string, any>(elements.map((element) => [element.id, element]));
    const elementRegistry = {
        get: (id: string) => registry.get(id),
        getAll: () => Array.from(registry.values()),
    };

    const eventBus = {
        on(name: string, listener: Listener) {
            (listeners[name] = listeners[name] ?? []).push(listener);
        },
        fire(name: string, event: any) {
            (listeners[name] ?? []).forEach((listener) => listener(event));
        },
    };

    // 构造函数即注册 import.done / shape.added / element.changed 三个监听
    new AssetsStylingService(eventBus, canvas, elementRegistry);

    return { eventBus, elementRegistry, registry, addMarkerCalls, removeMarkerCalls };
}

describe('AssetsStylingModule：marker 着色', () => {
    it('活着的 ServiceTask 按 assets:EngineConfig.kind 着色，且传的是元素对象', () => {
        const task = createShape('Activity_1', 'bpmn:ServiceTask', {
            implementation: '##Skill',
            extensionElements: {
                values: [{ $type: 'assets:EngineConfig', kind: 'llm', model: 'gpt-4o' }],
            },
        });
        const harness = createHarness([task]);

        harness.eventBus.fire('element.changed', { element: task });

        expect(harness.addMarkerCalls).toEqual([{ marker: 'assets-kind-llm', element: task }]);
        // 先清掉全部语义 marker，避免换类型（如 llm → code）后残留旧颜色
        expect(harness.removeMarkerCalls).toHaveLength(KIND_MARKER_COUNT);
        expect(harness.removeMarkerCalls.every((call) => call.element === task)).toBe(true);
    });

    it('已从注册表移除的元素（删除/替换/undo 后的事件）静默跳过，不抛错', () => {
        // 模拟 DeleteShapeHandler 已经把元素从画布移除，但 elements.changed 仍带着它
        const removed = createShape('Activity_2', 'bpmn:ServiceTask', { implementation: '##Skill' });
        const harness = createHarness([]);

        expect(harness.elementRegistry.get(removed.id)).toBeUndefined();
        expect(() => harness.eventBus.fire('element.changed', { element: removed })).not.toThrow();
        expect(harness.addMarkerCalls).toHaveLength(0);
        expect(harness.removeMarkerCalls).toHaveLength(0);
    });

    it('标签元素（businessObject 指向宿主节点）不参与着色', () => {
        const host = createShape('Event_1', 'bpmn:StartEvent', { name: '开始' });
        const label = {
            id: 'Event_1_label',
            type: 'label',
            businessObject: host.businessObject,
            labelTarget: host,
        };
        const harness = createHarness([host, label]);

        harness.eventBus.fire('element.changed', { element: label });

        expect(harness.addMarkerCalls).toHaveLength(0);
        expect(harness.removeMarkerCalls).toHaveLength(0);
    });

    it('连线与流程根节点不参与着色', () => {
        const flow = createShape('Flow_1', 'bpmn:SequenceFlow');
        const root = createShape('Process_1', 'bpmn:Process');
        const harness = createHarness([flow, root]);

        harness.eventBus.fire('element.changed', { element: flow });
        harness.eventBus.fire('element.changed', { element: root });

        expect(harness.addMarkerCalls).toHaveLength(0);
        expect(harness.removeMarkerCalls).toHaveLength(0);
    });

    it('import.done 后按注册表全量着色，import 报错时跳过', () => {
        const start = createShape('Event_2', 'bpmn:StartEvent');
        const harness = createHarness([start]);

        harness.eventBus.fire('import.done', { error: new Error('boom') });
        expect(harness.addMarkerCalls).toHaveLength(0);

        harness.eventBus.fire('import.done', {});
        expect(harness.addMarkerCalls).toEqual([{ marker: 'assets-kind-trigger', element: start }]);
    });
});
