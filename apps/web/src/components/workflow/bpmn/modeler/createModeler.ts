/**
 * 创建 bpmn-js Modeler 实例（客户端专用）。
 */

import BpmnModeler from 'bpmn-js/lib/Modeler';
import { assetsModdle } from '../moddle/assetsModdle';
import { zeebeModdle } from '../moddle/zeebeModdle';
import { AssetsPaletteModule } from './AssetsPaletteProvider';
import AssetsStylingModule from './AssetsStylingModule';

export function createModeler(container: HTMLElement): any {
    return new BpmnModeler({
        container,
        moddleExtensions: {
            assets: assetsModdle,
            // 注册 zeebe 子集后，导入外部 Camunda 8 文件时 `zeebe:*` 会被解析成结构化对象，
            // 导出时也能按官方命名序列化（不注册也能导出，但属性会落 $attrs 且读不到）。
            zeebe: zeebeModdle,
        },
        additionalModules: [AssetsPaletteModule, AssetsStylingModule as any],
    });
}
