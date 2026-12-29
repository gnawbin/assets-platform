/**
 * SCADA 编排自定义 Meta2d DOM 图元注册（scada-orch-node）。
 * 节点文字/类型来自 graphToDefinition 写入的 pen.stepType / pen.orchStep。
 */
import type { Meta2d, Pen } from '../meta2d/types';
import { ORCH_NODE_PEN_TYPE, ORCH_STEP_COLORS, ORCH_STEP_LABELS } from './orchMapping';

let registered = false;

export function registerOrchNodePens(meta2d: Meta2d): void {
    if (registered) return;
    registered = true;
    meta2d.registerElement([
        {
            type: ORCH_NODE_PEN_TYPE,
            create(this: Meta2d, pen: Pen): HTMLElement | undefined {
                if (!pen.id) return undefined;
                const existing = this.componentElementMap.get(pen.id);
                if (existing) return existing as HTMLElement;
                const stepType = String((pen as Pen & { stepType?: string }).stepType || 'notify');
                const palette = ORCH_STEP_COLORS[stepType] || { color: '#495057', bg: '#f1f3f5' };
                const el = document.createElement('div');
                el.dataset.orchPen = stepType;
                el.style.display = 'flex';
                el.style.flexDirection = 'column';
                el.style.justifyContent = 'center';
                el.style.gap = '2px';
                el.style.padding = '0 12px';
                el.style.boxSizing = 'border-box';
                el.style.overflow = 'hidden';
                el.style.border = `1px solid ${palette.color}`;
                el.style.borderRadius = '8px';
                el.style.background = palette.bg;
                el.style.color = palette.color;
                const typeEl = document.createElement('div');
                typeEl.textContent = ORCH_STEP_LABELS[stepType] || stepType;
                typeEl.style.fontSize = '11px';
                typeEl.style.fontWeight = '700';
                typeEl.style.opacity = '0.8';
                const titleEl = document.createElement('div');
                titleEl.textContent = pen.text || pen.id;
                titleEl.style.fontSize = '12px';
                titleEl.style.whiteSpace = 'nowrap';
                titleEl.style.overflow = 'hidden';
                titleEl.style.textOverflow = 'ellipsis';
                el.appendChild(typeEl);
                el.appendChild(titleEl);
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