/**
 * SCADA 自定义图元注册骨架（Phase 0 PoC）。
 *
 * Meta2d 2.0.1 的 @meta2d/core 顶层未导出 registerPen；
 * 公开注册入口为实例方法 registerElement(HTML DOM 图元) / register(filePath 模块)。
 * 这里用 registerElement 注册一个最小自检图元，验证自定义图元注册与清理 API。
 */
import type { Meta2d, Pen } from './types';
import { registerOrchNodePens } from '../orchestration/OrchNodePens';

export const SCADA_PROBE_PEN_TYPE = 'scada-probe';

let penRegistered = false;

export function registerScadaPens(meta2d: Meta2d): void {
    if (penRegistered) return;
    penRegistered = true;
    registerOrchNodePens(meta2d);
    meta2d.registerElement([
        {
            type: SCADA_PROBE_PEN_TYPE,
            create(this: Meta2d, pen: Pen): HTMLElement | undefined {
                if (!pen.id) return undefined;
                const existing = this.componentElementMap.get(pen.id);
                if (existing) return existing as HTMLElement;
                const el = document.createElement('div');
                el.dataset.scadaPen = SCADA_PROBE_PEN_TYPE;
                el.textContent = pen.text || 'SCADA Probe';
                el.style.display = 'flex';
                el.style.alignItems = 'center';
                el.style.justifyContent = 'center';
                el.style.border = '1px solid #228be6';
                el.style.borderRadius = '4px';
                el.style.background = '#e7f5ff';
                el.style.color = '#1864ab';
                el.style.fontSize = '12px';
                el.style.fontWeight = '600';
                this.topElement?.appendChild(el);
                this.componentElementMap.set(pen.id, el);
                return el;
            },
            destroy(this: Meta2d, pen: Pen): void {
                if (!pen.id) return;
                const el = this.componentElementMap.get(pen.id) as HTMLElement | undefined;
                el?.remove();
                this.componentElementMap.delete(pen.id);
            },
        },
    ]);
}