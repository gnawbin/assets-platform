/**
 * 通过 diagram-js marker 给标准 BPMN 元素着色，区分业务语义。
 *
 * 只影响渲染，不改变 BPMN XML；颜色规则见 bpmn.css。
 * 使用 class + $inject，避免生产构建压缩参数名后依赖注入失败。
 *
 * 关于 marker 的入参（勿改回 element.id）：
 * diagram-js 的 Canvas._updateMarker() 先调用 _resolveElement()，传字符串 id 时走
 * elementRegistry.get(id)，查不到就直接读 undefined.markers，抛出
 * "Cannot read properties of undefined (reading 'markers')"。
 * 而 element.changed 是命令动作结束后按 dirty 列表逐个补发的，dirty 里包含本次
 * 动作删掉的元素：删除元素（DeleteShapeHandler 返回已移除的 shape）、清空名称
 * （UpdateLabelHandler 移除外部标签）、bpmnReplace 换类型、undo 回滚创建等。
 * 因此这里必须：先确认元素仍在注册表里，再把「注册表中的元素对象」传给 canvas。
 */

import { classifyBpmnElement } from '../mapping/nodeKinds';
import { readEngineFields } from '../mapping/helpers';
import type { ElementKind } from '../types';

const KIND_MARKERS = [
    'assets-kind-trigger',
    'assets-kind-skill',
    'assets-kind-llm',
    'assets-kind-condition',
    'assets-kind-code',
    'assets-kind-workflow',
    'assets-kind-output',
];

/** 不参与着色的业务类型：流程/协作根节点，以及连线（连线没有 KIND_MARKERS 语义） */
const SKIPPED_TYPES = new Set([
    'bpmn:Process',
    'bpmn:Collaboration',
    'bpmn:SequenceFlow',
    'bpmn:MessageFlow',
    'bpmn:Association',
]);

function markerClass(kind: ElementKind): string | null {
    return kind === 'other' ? null : `assets-kind-${kind}`;
}

export class AssetsStylingService {
    static $inject = ['eventBus', 'canvas', 'elementRegistry'];

    private readonly canvas: any;
    private readonly elementRegistry: any;

    constructor(eventBus: any, canvas: any, elementRegistry: any) {
        this.canvas = canvas;
        this.elementRegistry = elementRegistry;

        eventBus.on('import.done', (event: any) => {
            if (event?.error) return;
            this.elementRegistry.getAll().forEach((element: any) => this.decorate(element));
        });
        eventBus.on('shape.added', (event: any) => this.decorate(event.element));
        eventBus.on('element.changed', (event: any) => this.decorate(event.element));
    }

    private decorate(element: any): void {
        if (!element?.businessObject) return;

        // 标签与连线不是独立节点：标签的 businessObject 指向宿主节点，
        // 必须先按 element.type 排除，否则标签会被当成宿主节点重复着色。
        if (element.type === 'label' || element.type === 'connection') return;

        const type: string = element.businessObject.$type || element.type;
        if (!type || SKIPPED_TYPES.has(type)) return;

        // element.changed 可能带着已从画布删除/替换掉的元素，此时注册表里查不到；
        // 继续调用 canvas.*Marker 会抛 TypeError（原因见文件头）。
        const target = this.elementRegistry.get(element.id);
        if (!target) return;

        const engine = readEngineFields(target.businessObject);
        const kind = classifyBpmnElement(type, target.businessObject.implementation, engine.kind);
        const marker = markerClass(kind);

        // 传元素对象而不是 id：Canvas 解析对象时同样走注册表，但对象来自注册表本身，
        // 不会出现「查不到 → 读 undefined.markers」的崩溃。
        KIND_MARKERS.forEach((name) => this.canvas.removeMarker(target, name));
        if (marker) this.canvas.addMarker(target, marker);
    }
}

const AssetsStylingModule = {
    __init__: ['assetsStyling'],
    assetsStyling: ['type', AssetsStylingService],
};

export default AssetsStylingModule;
