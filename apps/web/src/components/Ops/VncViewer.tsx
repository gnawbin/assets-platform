'use client';

/**
 * VNC 渲染器（实施方案 §6.3）
 *
 * - 只做一件事：把 `@novnc/novnc` 的 `RFB` 挂到容器上，并把它的事件翻译成中文状态。
 * - 连接目标永远是**平台中继**的 WS 地址（`buildDesktopWsUrl` 的结果），
 *   由中继原样转发 RFB 字节；本组件不认识目标机，也不持有票据以外的任何凭据。
 * - 通过 `next/dynamic(..., { ssr: false })` 从 `DesktopViewer` 懒加载；包本身在
 *   `useEffect` 里再 `await import()`，因此「noVNC 没装 / 加载失败」能被 catch 成提示，
 *   而不是把整页打崩（§6.5 的第四类降级）。
 * - `viewOnly` 是**前端承诺**：它只是不再往 WS 发输入事件，服务端字节透明（§10.3）。
 */

import React, { useEffect, useRef, useState } from 'react';
import { Alert, Button, Center, Group, Loader, Stack, Text } from '@mantine/core';
import type RFBType from '@novnc/novnc';

/** 与 `DesktopViewer` 约定的状态口径 */
export type DesktopConnectionStatus = 'connecting' | 'connected' | 'disconnected' | 'aborted';

export interface VncViewerProps {
    /** `buildDesktopWsUrl(sessionId, ticket)` 的结果 */
    wsUrl: string;
    /** 前端只读（不是服务端强制，见实施方案 §10.3） */
    viewOnly: boolean;
    /** 平台代管的 VNC 密码；`null` = 目标无密码或需要临时输入 */
    password?: string | null;
    /** 状态回调（connected / disconnected / aborted） */
    onStatus?: (status: DesktopConnectionStatus) => void;
}

/** noVNC 的事件都是 `CustomEvent`，这里只取需要的字段 */
interface RfbEvent<T> extends Event {
    detail?: T;
}

export default function VncViewer({ wsUrl, viewOnly, password, onStatus }: VncViewerProps) {
    const screenRef = useRef<HTMLDivElement | null>(null);
    const rfbRef = useRef<RFBType | null>(null);
    const onStatusRef = useRef(onStatus);
    onStatusRef.current = onStatus;

    const [error, setError] = useState<string | null>(null);
    const [loading, setLoading] = useState(true);
    const [remoteClipboard, setRemoteClipboard] = useState<string>('');

    useEffect(() => {
        let disposed = false;
        setError(null);
        setLoading(true);
        setRemoteClipboard('');
        onStatusRef.current?.('connecting');

        void (async () => {
            try {
                // 字面量说明符 → 交给打包器切块；只在真正建立会话时才加载
                const mod = await import('@novnc/novnc');
                const RFB = mod.default as unknown as new (
                    target: HTMLElement,
                    url: string,
                    options?: {
                        credentials?: { password?: string };
                        wsProtocols?: string[];
                    }
                ) => RFBType;

                if (disposed || !screenRef.current) return;

                // 注意：target 必须是容器元素（noVNC 自己往里插 canvas）
                const rfb = new RFB(screenRef.current, wsUrl, {
                    // 服务端（api/src/desktop_routes.rs）只在客户端声明时才回显 binary
                    wsProtocols: ['binary'],
                    credentials: password ? { password } : undefined,
                });
                rfbRef.current = rfb;
                rfb.viewOnly = viewOnly;
                rfb.scaleViewport = true;
                rfb.clipViewport = false;
                rfb.focusOnClick = true;

                rfb.addEventListener('connect', () => {
                    if (disposed) return;
                    setLoading(false);
                    setError(null);
                    onStatusRef.current?.('connected');
                });
                rfb.addEventListener('disconnect', (event: Event) => {
                    if (disposed) return;
                    setLoading(false);
                    const detail = (event as RfbEvent<{ clean?: boolean }>).detail;
                    onStatusRef.current?.(detail?.clean ? 'disconnected' : 'aborted');
                });
                rfb.addEventListener('securityfailure', (event: Event) => {
                    if (disposed) return;
                    const detail = (event as RfbEvent<{ status?: number; reason?: string }>).detail;
                    setLoading(false);
                    setError(
                        `VNC 认证失败：${detail?.reason ?? `安全握手被拒（status=${detail?.status ?? '未知'}）`}。请核对目标机 VNC 密码。`
                    );
                });
                rfb.addEventListener('credentialsrequired', () => {
                    if (disposed) return;
                    // 预置凭据时不会走到这里；走到这里说明平台没存密码
                    setError(
                        '该目标要求 VNC 密码，但当前会话没有携带密码。请为桌面目标配置 VNC 密码后重试。'
                    );
                    setLoading(false);
                });
                rfb.addEventListener('clipboard', (event: Event) => {
                    if (disposed) return;
                    const detail = (event as RfbEvent<{ text?: string }>).detail;
                    if (typeof detail?.text === 'string') setRemoteClipboard(detail.text);
                });
            } catch (err) {
                if (disposed) return;
                setLoading(false);
                setError(
                    `noVNC 加载失败：${(err as Error)?.message ?? String(err)}。请确认 apps/web 已安装 @novnc/novnc。`
                );
            }
        })();

        return () => {
            disposed = true;
            const rfb = rfbRef.current;
            rfbRef.current = null;
            try {
                rfb?.disconnect();
            } catch {
                // 忽略：连接可能已经断开
            }
        };
    }, [wsUrl, viewOnly, password]);

    /** 把本地剪贴板送进远端（RFB 只有文本剪贴板，二进制不支持） */
    const sendClipboard = async () => {
        if (viewOnly) return;
        try {
            const text = await navigator.clipboard.readText();
            if (!text) return;
            rfbRef.current?.clipboardPasteFrom(text);
        } catch (err) {
            setError(
                `读取本地剪贴板失败：${(err as Error)?.message ?? String(err)}（需要 HTTPS 与剪贴板权限）。`
            );
        }
    };

    /** 把远端剪贴板写进本地（浏览器要求用户手势，故用按钮触发） */
    const copyRemoteClipboard = async () => {
        if (!remoteClipboard) return;
        try {
            await navigator.clipboard.writeText(remoteClipboard);
        } catch (err) {
            setError(
                `写入本地剪贴板失败：${(err as Error)?.message ?? String(err)}（需要 HTTPS 与剪贴板权限）。`
            );
        }
    };

    return (
        <Stack gap="xs">
            {error && (
                <Alert color="red" variant="light" title="VNC 连接失败">
                    {error}
                </Alert>
            )}
            {loading && !error && (
                <Center h={40}>
                    <Loader size="sm" />
                </Center>
            )}
            {!viewOnly && (
                <Group gap="xs">
                    <Button size="xs" variant="light" onClick={() => void sendClipboard()}>
                        发送剪贴板到远端
                    </Button>
                    <Button
                        size="xs"
                        variant="light"
                        disabled={!remoteClipboard}
                        onClick={() => void copyRemoteClipboard()}
                    >
                        取回远端剪贴板
                    </Button>
                    {remoteClipboard && (
                        <Text size="xs" c="dimmed" lineClamp={1} style={{ maxWidth: 360 }}>
                            远端剪贴板：{remoteClipboard}
                        </Text>
                    )}
                </Group>
            )}
            <div
                ref={screenRef}
                style={{
                    background: '#000',
                    border: '1px solid var(--mantine-color-dark-4)',
                    height: 560,
                    width: '100%',
                    overflow: 'hidden',
                }}
            />
            <Text size="xs" c="dimmed">
                提示：只读是前端承诺，不是服务端强制（实施方案 §10.3）；命令级审计请使用 SSH 终端。
            </Text>
        </Stack>
    );
}

