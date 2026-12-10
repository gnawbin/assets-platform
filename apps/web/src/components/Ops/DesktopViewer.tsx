'use client';

/**
 * 远程桌面渲染器（实施方案 §6.1 / §6.3）
 *
 * - VNC：动态加载 `@novnc/novnc`（RFB over WebSocket），失败时给出安装提示；
 * - RDP：IronRDP WASM 渲染器按方案 §9.3 的 spike 结论接入，这里先给明确提示，
 *       避免"看起来能用其实没接"的假象。
 *
 * 注意：动态 import 用变量做说明符，避免打包器在依赖未安装时直接报错
 * （安装后无需改代码即可生效）。
 */

import React, { useEffect, useRef, useState } from 'react';
import { Alert, Center, Loader, Stack, Text } from '@mantine/core';

/** 与实施方案 §6.1 保持一致的包名 */
const NOVNC_PKG = '@novnc/novnc';

/** 动态加载 noVNC（返回 RFB 构造器） */
async function loadNoVnc(): Promise<unknown> {
    const spec = NOVNC_PKG;
    const mod = (await import(/* webpackIgnore: true */ /* @vite-ignore */ spec)) as Record<string, unknown>;
    return mod?.default ?? mod;
}

/** noVNC `RFB` 实例用到的最小接口（避免为可选依赖引入类型包） */
interface RfbLike {
    viewOnly: boolean;
    scaleViewport: boolean;
    disconnect: () => void;
    addEventListener: (name: string, handler: (event: unknown) => void) => void;
}

export interface DesktopViewerProps {
    /** `buildDesktopWsUrl(sessionId, ticket)` 的结果 */
    wsUrl: string;
    /** vnc / rdp */
    protocol: string;
    /** 前端只读 */
    viewOnly: boolean;
    /** 平台代管的 VNC 密码（可选） */
    vncPassword?: string | null;
    /** 状态回调（connected / disconnected / aborted） */
    onStatus?: (status: string) => void;
}

export default function DesktopViewer({
    wsUrl,
    protocol,
    viewOnly,
    vncPassword,
    onStatus,
}: DesktopViewerProps) {
    const canvasRef = useRef<HTMLCanvasElement | null>(null);
    const [error, setError] = useState<string | null>(null);
    const [loading, setLoading] = useState(true);

    useEffect(() => {
        let disposed = false;
        let rfb: RfbLike | null = null;
        setError(null);
        setLoading(true);

        if (protocol !== 'vnc') {
            setLoading(false);
            setError(
                'RDP 渲染器尚未接入：需安装 @devolutions/iron-remote-desktop 与 @devolutions/iron-remote-desktop-rdp@0.8.0（实施方案 §6.1 / §9.3）'
            );
            return () => {
                disposed = true;
            };
        }

        void (async () => {
            try {
                const RFB = (await loadNoVnc()) as new (
                    target: HTMLElement,
                    url: string,
                    options?: Record<string, unknown>
                ) => RfbLike;
                if (disposed || !canvasRef.current) return;
                rfb = new RFB(canvasRef.current, wsUrl, {
                    credentials: { password: vncPassword ?? undefined },
                });
                rfb.viewOnly = viewOnly;
                rfb.scaleViewport = true;
                rfb.addEventListener('connect', () => {
                    setLoading(false);
                    onStatus?.('connected');
                });
                rfb.addEventListener('disconnect', (event: unknown) => {
                    setLoading(false);
                    const detail = (event as { detail?: { clean?: boolean } }).detail;
                    onStatus?.(detail?.clean ? 'disconnected' : 'aborted');
                });
                rfb.addEventListener('securityfailure', (event: unknown) => {
                    const detail = (event as { detail?: { reason?: string } }).detail;
                    setError(`VNC 认证失败：${detail?.reason ?? '密码错误或目标拒绝'}`);
                });
            } catch (err) {
                setLoading(false);
                setError(
                    `noVNC 加载失败：${(err as Error)?.message ?? String(err)}。请先在 apps/web 安装 @novnc/novnc。`
                );
            }
        })();

        return () => {
            disposed = true;
            try {
                rfb?.disconnect();
            } catch {
                // 忽略：连接可能已经断开
            }
        };
    }, [wsUrl, protocol, viewOnly, vncPassword, onStatus]);

    return (
        <Stack gap="xs">
            {error && (
                <Alert color="red" variant="light" title="连接失败">
                    {error}
                </Alert>
            )}
            {loading && !error && (
                <Center h={40}>
                    <Loader size="sm" />
                </Center>
            )}
            <div
                style={{
                    background: '#000',
                    border: '1px solid var(--mantine-color-dark-4)',
                    minHeight: 480,
                    overflow: 'hidden',
                }}
            >
                <canvas ref={canvasRef} style={{ display: 'block', width: '100%' }} />
            </div>
            <Text size="xs" c="dimmed">
                提示：只读是前端承诺，不是服务端强制（实施方案 §10.3）；命令级审计请使用 SSH 终端。
            </Text>
        </Stack>
    );
}
