/**
 * 方言转换的 XML 出入口（**仅浏览器端**）。
 *
 * 这里会 `import bpmn-moddle`（ESM-only），因此只允许被客户端组件动态引入；
 * 纯逻辑在 `zeebeDialect.ts`，单测直接测那边。
 *
 * 为什么不用画布上的 modeler 实例做转换：那样会把 `zeebe:*` 写进用户正在编辑的图，
 * 触发 dirty 并影响后续保存。这里对导出的 XML 副本做一次性转换，画布状态保持干净。
 *
 * 注意：`bpmn-moddle@10` 是纯 ESM 且**只有具名导出**
 * （`dist/index.js`: `export { SimpleBpmnModdle as BpmnModdle }`），没有 default export；
 * 写成 `import BpmnModdle from 'bpmn-moddle'` 能通过类型检查，但会让 Turbopack 报
 * 「Export default doesn't exist in target module」。请勿改回默认导入。
 */

import { BpmnModdle } from 'bpmn-moddle';

import type { BpmnDialect, ValidationIssue } from '../types';
import { assetsModdle } from '../moddle/assetsModdle';
import { zeebeModdle } from '../moddle/zeebeModdle';
import { applyAssetsDialect, applyZeebeDialect } from './zeebeDialect';

export interface XmlDialectResult {
    xml: string;
    dialect: BpmnDialect;
    issues: ValidationIssue[];
}

/** 把 BPMN XML 转换成目标方言（幂等） */
export async function convertDialectXml(xml: string, target: BpmnDialect): Promise<XmlDialectResult> {
    const moddle = new BpmnModdle({
        assets: assetsModdle,
        zeebe: zeebeModdle,
    }) as any;

    const { rootElement } = await moddle.fromXML(xml);
    const report =
        target === 'zeebe'
            ? applyZeebeDialect(rootElement, moddle)
            : applyAssetsDialect(rootElement, moddle);

    const { xml: converted } = await moddle.toXML(rootElement, { format: true });
    return {
        xml: typeof converted === 'string' && converted ? converted : xml,
        dialect: target,
        issues: report.issues,
    };
}

/** 是否有阻断性问题（有则禁止导出/导入） */
export function hasBlockingIssue(issues: ValidationIssue[]): boolean {
    return issues.some((issue) => issue.level === 'error');
}
