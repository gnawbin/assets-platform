/**
 * `bpmn-moddle@10` 没有为入口 `dist/index.js` 提供可解析的类型声明
 * （`exports["."]` 无 `types` 条件；`bpmn-moddle/types` 只导出 BPMN schema 接口，不含 Moddle 类）。
 *
 * 这里只声明本仓库实际用到的 API（方言转换的 XML 出入口）：
 * - `fromXML` / `toXML`：解析与序列化；
 * - `create(type, attrs)`：作为 `ModdleFactory` 使用（见 `mapping/zeebeDialect.ts`）。
 *
 * 导出形态必须与运行时一致：`bpmn-moddle@10` 是纯 ESM，且只有**具名导出**
 * （`export { SimpleBpmnModdle as BpmnModdle }`），没有 default export。
 * 因此这里声明的是具名 `class`，不提供 `default` 别名——写默认导入应当直接类型报错，
 * 而不是拖到打包阶段才失败。
 *
 * 只被 `mapping/zeebeDialectIo.ts`（客户端动态引入）使用，不参与 Jest。
 */
declare module 'bpmn-moddle' {
    export class BpmnModdle {
        constructor(
            packages?: Record<string, unknown>,
            options?: Record<string, unknown>
        );

        create(type: string, attrs?: Record<string, unknown>): any;

        fromXML(
            xml: string,
            typeName?: string,
            options?: Record<string, unknown>
        ): Promise<{ rootElement: any; references: any[]; warnings: any[] }>;

        toXML(
            element: any,
            options?: Record<string, unknown>
        ): Promise<{ xml?: string }>;
    }
}
