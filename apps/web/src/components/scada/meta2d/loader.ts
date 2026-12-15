/**
 * Meta2d 2.0.1 动态加载单例（仅浏览器端使用，避免 SSR / 静态导出阶段触碰 customElements / Worker）。
 *
 * - 动态 import('@meta2d/core') 单例复用；
 * - customElements.get('le5le-meta2d') 幂等注册；
 * - 通过 setMeta2dInitializer 在每个实例挂载后注册 SCADA 自定义图元；
 * - 加载失败时清空 Promise，允许后续重试。
 */
import type { Meta2d } from './types';
import { registerScadaPens } from './pens';

export const SCADA_META2D_TAG = 'le5le-meta2d';

type Meta2dModule = typeof import('@meta2d/core');

let modulePromise: Promise<Meta2dModule> | null = null;

export function loadMeta2d(): Promise<Meta2dModule> {
    if (!modulePromise) {
        modulePromise = import('@meta2d/core')
            .then((mod) => {
                mod.setMeta2dInitializer((meta2d) => {
                    registerScadaPens(meta2d);
                });
                if (typeof customElements !== 'undefined' && !customElements.get(SCADA_META2D_TAG)) {
                    mod.createMeta2d(SCADA_META2D_TAG);
                }
                return mod;
            })
            .catch((err) => {
                modulePromise = null;
                throw err;
            });
    }
    return modulePromise;
}

/** 重置加载缓存（仅调试 / 加载失败重试场景） */
export function resetMeta2dLoaderForRetry(): void {
    modulePromise = null;
}

/** 创建已注册自定义元素的 Meta2d 实例（返回类型用 Meta2d 便于调用强类型 API） */
export async function createScadaMeta2dElement(): Promise<Meta2d> {
    await loadMeta2d();
    if (typeof customElements !== 'undefined' && !customElements.get(SCADA_META2D_TAG)) {
        const mod = await loadMeta2d();
        mod.createMeta2d(SCADA_META2D_TAG);
    }
    const el = document.createElement(SCADA_META2D_TAG);
    return el as unknown as Meta2d;
}