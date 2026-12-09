/**
 * `bpmn-moddle@10` 未随包提供类型声明（`dist/index.js` 隐式 any）。
 *
 * 这里只声明本仓库实际用到的 API（方言转换的 XML 出入口）：
 * - `fromXML` / `toXML`：解析与序列化；
 * - `create(type, attrs)`：作为 `ModdleFactory` 使用（见 `mapping/zeebeDialect.ts`）。
 *
 * 只被 `mapping/zeebeDialectIo.ts`（客户端动态引入）使用，不参与 Jest。
 */
declare module 'bpmn-moddle' {
    export default class BpmnModdle {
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
