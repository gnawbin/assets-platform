/**
 * `@novnc/novnc@1.7` 的 `exports` 只有 `"./core/rfb.js"`，且包内不带 `.d.ts`
 * （上游是纯 JS + Mocha/karma，未发布类型）。
 *
 * 这里只声明本仓库实际用到的 API：
 * - 构造：`new RFB(target, url, options)`（`target` 是**容器元素**，noVNC 自己往里插 canvas；
 *   传 `<canvas>` 会拿不到 `appendChild` 而报错）
 * - 选项：`credentials`（VNC 密码）、`wsProtocols`（子协议；服务端只在客户端声明时才回显）
 * - 属性 / 方法：`viewOnly` / `scaleViewport` / `clipViewport` / `disconnect()` /
 *   `clipboardPasteFrom()` / `sendCredentials()`
 * - 事件：`connect` / `disconnect`（`detail.clean`）/ `securityfailure` / `credentialsrequired` /
 *   `clipboard`（`detail.text`）
 *
 * 供 `components/Ops/VncViewer.tsx` 使用（该组件只在客户端动态加载）。
 */
declare module '@novnc/novnc' {
    /** RFB 认证凭据（VNC 用密码；部分加固目标额外要用户名） */
    export interface RfbCredentials {
        password?: string;
        username?: string;
        target?: string;
    }

    /** `new RFB()` 选项（只列用到的） */
    export interface RfbOptions {
        /** 是否与其他客户端共享会话（默认 true） */
        shared?: boolean;
        /** 预置凭据：给了就不会触发 `credentialsrequired` */
        credentials?: RfbCredentials;
        /** WebSocket 子协议（平台中继要求声明 `binary` 才会被回显） */
        wsProtocols?: string[];
    }

    /** `disconnect` 事件 detail */
    export interface RfbDisconnectDetail {
        /** true = 对端或本端正常关闭；false = 异常断开（含建连失败） */
        clean: boolean;
    }

    /** `securityfailure` 事件 detail */
    export interface RfbSecurityFailureDetail {
        /** RFB 安全结果码（1 = 认证失败） */
        status: number;
        /** 部分版本附带原因文本 */
        reason?: string;
    }

    /** `clipboard` 事件 detail（远端剪贴板文本） */
    export interface RfbClipboardDetail {
        text: string;
    }

    export default class RFB {
        constructor(target: HTMLElement, url: string, options?: RfbOptions);

        /** 只读：关掉键盘/鼠标事件（前端承诺，非服务端强制） */
        viewOnly: boolean;
        /** 按容器大小缩放画面 */
        scaleViewport: boolean;
        /** 超出容器时裁剪而非滚动 */
        clipViewport: boolean;
        /** 拖拽平移视口 */
        dragViewport: boolean;
        /** 点击容器即聚焦（键盘事件需要） */
        focusOnClick: boolean;
        /** 本地指针用点的样式（远端不下发光标时有用） */
        showDotCursor: boolean;

        /** 主动断开（幂等） */
        disconnect(): void;
        /** 补交凭据（`credentialsrequired` 之后调用） */
        sendCredentials(credentials: RfbCredentials): void;
        /** 把本地文本送进远端剪贴板 */
        clipboardPasteFrom(text: string): void;

        addEventListener(name: string, handler: (event: Event) => void): void;
        removeEventListener(name: string, handler: (event: Event) => void): void;
    }
}
