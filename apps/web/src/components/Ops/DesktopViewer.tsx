'use client';

/**
 * 远程桌面容器（实施方案 §6.1 / §6.3）
 *
 * 职责只有两件：**按 `protocol` 选择渲染器**，以及**把渲染器按 `ssr: false` 懒加载**。
 * - VNC → `VncViewer`（`@novnc/novnc` 的 RFB）
 * - RDP → `RdpViewer`（`@devolutions/iron-remote-desktop` + `-rdp` 的 WASM 客户端）
 *
 * 三条硬性约束（§6.1）：
 * 1. 必须 `ssr: false`：`iron-remote-desktop` 是 Web Component（依赖 `document` /
 *    `customElements`），SSR 直接崩；noVNC 同样要 `ResizeObserver` / `WebSocket`。
 * 2. 路由级懒加载：`iron-remote-desktop-rdp` 的 JS 约 5.6 MB（内嵌 WASM），
 *    不进首屏；`VncViewer` / `RdpViewer` 内部还会再 `await import()` 一次，
 *    失败时能被 catch 成「组件加载失败」提示（§6.5 第四类降级）。
 * 3. 只读是前端承诺：`viewOnly` 只影响前端事件，服务端字节透明（§10.3）。
 */

import React from 'react';
import dynamic from 'next/dynamic';
import { Alert, Center, Loader } from '@mantine/core';
import type { DesktopConnectionStatus } from './VncViewer';

/** 懒加载占位：保持版面不跳，也说明正在下包 */
const ViewerLoading = () => (
    <Center h={120}>
        <Loader size="sm" />
    </Center>
);

const VncViewer = dynamic(() => import('./VncViewer'), {
    ssr: false,
    loading: ViewerLoading,
});

const RdpViewer = dynamic(() => import('./RdpViewer'), {
    ssr: false,
    loading: ViewerLoading,
});

export interface DesktopViewerProps {
    /** `buildDesktopWsUrl(sessionId, ticket)` 的结果（永远指向平台中继） */
    wsUrl: string;
    /** vnc / rdp */
    protocol: string;
    /** 前端只读 */
    viewOnly: boolean;
    /** 目标机地址（RDP 的 `withDestination` 用） */
    host: string;
    /** 目标机端口 */
    port: number;
    /** 平台代管的 VNC 密码（可选） */
    vncPassword?: string | null;
    /** RDP 用户名（只在本页内存；平台不存 RDP 凭证） */
    rdpUsername?: string | null;
    /** RDP 密码（同上） */
    rdpPassword?: string | null;
    /** RDP 域（可选） */
    rdpDomain?: string | null;
    /** RDP 代理令牌（`openDesktopSession` 返回的 `rdp_auth_token`，交给 `withAuthToken()`） */
    rdpAuthToken?: string | null;
    /** 状态回调（connecting / connected / disconnected / aborted） */
    onStatus?: (status: DesktopConnectionStatus) => void;
}

export default function DesktopViewer({
    wsUrl,
    protocol,
    viewOnly,
    host,
    port,
    vncPassword,
    rdpUsername,
    rdpPassword,
    rdpDomain,
    rdpAuthToken,
    onStatus,
}: DesktopViewerProps) {
    const normalized = (protocol ?? '').toLowerCase();

    if (normalized === 'vnc') {
        return (
            <VncViewer wsUrl={wsUrl} viewOnly={viewOnly} password={vncPassword ?? null} onStatus={onStatus} />
        );
    }

    if (normalized === 'rdp') {
        if (!rdpUsername || !rdpPassword) {
            return (
                <Alert color="yellow" variant="light" title="需要 RDP 登录凭据">
                    请在打开会话时填写 RDP 用户名与密码（平台不保存 RDP 凭证，见实施方案 §10.3）。
                </Alert>
            );
        }
        return (
            <RdpViewer
                wsUrl={wsUrl}
                destination={`${host}:${port}`}
                username={rdpUsername}
                password={rdpPassword}
                domain={rdpDomain ?? null}
                viewOnly={viewOnly}
                authToken={rdpAuthToken ?? ''}
                onStatus={onStatus}
            />
        );
    }

    return (
        <Alert color="red" variant="light" title="不支持的协议">
            目标协议 `{protocol}` 不在 vnc / rdp 之内，无法渲染。
        </Alert>
    );
}

