'use client';

/**
 * RDP 渲染器（实施方案 §6.3 / §9.3）
 *
 * 实机核对（node_modules 里 `@devolutions/iron-remote-desktop@0.12.1` +
 * `@devolutions/iron-remote-desktop-rdp@0.8.0` 的真实产物）：
 * - 自定义元素名：`<iron-remote-desktop>`；它派发 `ready` 事件，
 *   `event.detail.irgUserInteraction` 才是 API（`configBuilder()` / `connect()` /
 *   `setEnableClipboard()` / `resize()` / `shutdown()`）；
 * - 后端模块走元素属性 `module = rdp.Backend`（`{ DesktopSize, InputTransaction,
 *   SessionBuilder, ClipboardData, DeviceEvent }`），WASM 要先 `await rdp.init('INFO')`；
 * - `ConfigBuilder` 的真实字段是 `withDestination` / `withProxyAddress` / `withAuthToken`
 *   （三者**必填**，缺一个 `build()` 直接抛）+ `withUsername` / `withPassword` /
 *   `withServerDomain`（已标 deprecated，但 0.8.0 没导出 credentials 回调扩展，暂用它们）+
 *   `withDesktopSize` / `withWebSocketProtocols` / `withExtension`；
 * - **没有** `withServerUrl`（早期文档里的写法不存在）。
 *
 * ⚠️ 必读：`withProxyAddress` 语义是 **RDCleanPath 代理（Devolutions Gateway）**，
 * 不是「任意 WS ↔ TCP 桥」。所以平台按 **拓扑 B（§9.3.3）** 做中继：
 * 浏览器 → 平台 `session_ws` → 平台 WS 客户端 → Gateway `/jet/rdp` → 目标 3389。
 * 这张票（`authToken`）是平台签的 RS256 ASSOCIATION JWT，由 `withAuthToken()` 放进
 * RDCleanPath PDU 的 `proxy_auth`，网关解析 PDU 时才验签（不是握手层）。
 *
 * ⚠️ 另一条实机结论（§9.3.3 G5）：`connect()` resolve **之后必须调 `ui.setVisibility(true)`**，
 * 否则 `<iron-remote-desktop>` 的 canvas 一直 `hidden`，界面是一片黑。
 *
 * 报错翻译在 `./ironError`：`IronError` 没有 `message` 字段（只有 `kind()` /
 * `backtrace()` / `rdcleanpathDetails()`），直接 `String(err)` 会渲染成
 * `代理连接失败（[object Object]）`（已修）。本文件只负责把结论与 `hint` 一起显示。
 */

import React, { useEffect, useRef, useState } from 'react';
import { Alert, Center, Loader, Stack, Text } from '@mantine/core';
import type { DesktopConnectionStatus } from './VncViewer';
import { describeIronError, ironErrorSnapshot } from './ironError';

export interface RdpViewerProps {
    /** `buildDesktopWsUrl(sessionId, ticket)` 的结果 */
    wsUrl: string;
    /** 目标机地址（`host:port`，`withDestination` 用） */
    destination: string;
    /** RDP 登录用户名（只留在浏览器内存，不落库、不进日志） */
    username: string;
    /** RDP 登录密码（同上） */
    password: string;
    /** 可选的域 */
    domain?: string | null;
    /** 前端只读：IronRDP 无 view-only 能力，这里只屏蔽指针/键盘事件 */
    viewOnly: boolean;
    /** RDP 代理令牌（平台签的 ASSOCIATION JWT，`withAuthToken()` 送进 `proxy_auth`） */
    authToken: string;
    /** 状态回调 */
    onStatus?: (status: DesktopConnectionStatus) => void;
}

/** `<iron-remote-desktop>` 暴露的交互接口（0.12.1 的 `UserInteraction` 子集） */
interface RdpUserInteraction {
    setEnableClipboard(enable: boolean): void;
    configBuilder(): RdpConfigBuilder;
    connect(config: unknown): Promise<{ sessionId: number; run: () => Promise<unknown> }>;
    resize(width: number, height: number, scale?: number): void;
    shutdown(): void;
    setVisibility(state: boolean): void;
}

/** `ConfigBuilder` 子集（字段名为实机核对结果，见文件头注释） */
interface RdpConfigBuilder {
    withDestination(destination: string): RdpConfigBuilder;
    withProxyAddress(proxyAddress: string): RdpConfigBuilder;
    withAuthToken(authToken: string): RdpConfigBuilder;
    withUsername(username: string): RdpConfigBuilder;
    withPassword(password: string): RdpConfigBuilder;
    withServerDomain(serverDomain: string): RdpConfigBuilder;
    withDesktopSize(desktopSize: { width: number; height: number }): RdpConfigBuilder;
    withWebSocketProtocols(protocols: readonly string[]): RdpConfigBuilder;
    build(): unknown;
}

/** `<iron-remote-desktop>` 元素（自带 module / scale / flexcenter 属性） */
interface IronRemoteDesktopElement extends HTMLElement {
    module?: unknown;
    scale?: number;
    flexcenter?: boolean;
}

/** 建立会话的超时（秒）：超时说明代理握手没走通，避免界面一直转圈 */
const CONNECT_TIMEOUT_MS = 15000;

/** 失败后保留的结论性提示（实施方案 §9.3.3 拓扑 B：失败点在平台 ↔ Gateway 或 Gateway ↔ 目标） */
const IRON_GATEWAY_HINT =
    'RDP 走「平台 → Devolutions Gateway → 目标 3389」（实施方案 §9.3.3 拓扑 B）：先看服务端日志是 502（平台连不上 Gateway）还是网关日志（验签 / 连目标失败），也可先用「测试」探活目标，或改用 VNC 目标。';

/** 展示用中继地址：去掉 `?ticket=`（票据不能进界面 / 日志，§6.4） */
function displayEndpoint(wsUrl: string): string {
    try {
        const url = new URL(wsUrl);
        return `${url.protocol}//${url.host}${url.pathname}`;
    } catch {
        return '（中继地址无法解析）';
    }
}

/** `SessionTerminationInfo.reason()`（`index.d.ts:333-335`）：会话结束原因 */
function readTerminationReason(info: unknown): string {
    const candidate = info as { reason?: () => unknown } | null | undefined;
    try {
        const reason = candidate && typeof candidate.reason === 'function' ? candidate.reason() : undefined;
        return typeof reason === 'string' ? reason : '';
    } catch {
        return '';
    }
}

export default function RdpViewer({
    wsUrl,
    destination,
    username,
    password,
    domain,
    viewOnly,
    authToken,
    onStatus,
}: RdpViewerProps) {
    const hostRef = useRef<HTMLDivElement | null>(null);
    const uiRef = useRef<RdpUserInteraction | null>(null);
    const onStatusRef = useRef(onStatus);
    onStatusRef.current = onStatus;

    const [error, setError] = useState<string | null>(null);
    const [hint, setHint] = useState<string | null>(null);
    const [loading, setLoading] = useState(true);

    useEffect(() => {
        let disposed = false;
        let element: IronRemoteDesktopElement | null = null;
        setError(null);
        setHint(null);
        setLoading(true);
        onStatusRef.current?.('connecting');

        void (async () => {
            try {
                // 1) 注册自定义元素（模块带副作用）；2) 初始化 WASM 后端
                await import('@devolutions/iron-remote-desktop');
                const rdp = await import('@devolutions/iron-remote-desktop-rdp');
                await rdp.init('INFO');
                if (disposed || !hostRef.current) return;

                const el = document.createElement('iron-remote-desktop') as IronRemoteDesktopElement;
                element = el;
                el.style.display = 'block';
                el.style.width = '100%';
                el.style.height = '560px';
                // 只读 = 屏蔽指针/键盘事件（前端承诺，非服务端强制，§10.3）
                el.style.pointerEvents = viewOnly ? 'none' : 'auto';
                el.module = rdp.Backend;

                el.addEventListener('ready', (event: Event) => {
                    if (disposed) return;
                    const detail = (event as CustomEvent<{ irgUserInteraction?: RdpUserInteraction }>)
                        .detail;
                    const ui = detail?.irgUserInteraction;
                    if (!ui) {
                        setLoading(false);
                        setError('RDP 组件未返回交互接口（iron-remote-desktop 版本不匹配）。');
                        return;
                    }
                    uiRef.current = ui;
                    ui.setEnableClipboard(true);

                    const config = ui
                        .configBuilder()
                        .withDestination(destination)
                        // 语义是 RDCleanPath 代理地址（Gateway），见文件头注释
                        .withProxyAddress(wsUrl)
                        .withAuthToken(authToken)
                        .withUsername(username)
                        .withPassword(password)
                        .withServerDomain(domain ?? '')
                        .withDesktopSize({ width: 1280, height: 800 })
                        .build();

                    void (async () => {
                        try {
                            const session = await Promise.race([
                                ui.connect(config),
                                new Promise<never>((_, reject) =>
                                    setTimeout(
                                        () => reject(new Error('CONNECT_TIMEOUT')),
                                        CONNECT_TIMEOUT_MS
                                    )
                                ),
                            ]);
                            if (disposed) return;
                            // 实机结论（§9.3.3 G5）：canvas 默认藏在视口外，不调这一步界面是一片黑
                            ui.setVisibility(true);
                            setLoading(false);
                            setError(null);
                            setHint(null);
                            onStatusRef.current?.('connected');
                            // run() 才持续泵事件：resolve = 会话结束（正常断开 / 服务端 4408 空闲回收），
                            // reject = 会话中期出错（此前被静默吞掉，界面上没有任何反馈）
                            void session
                                .run()
                                .then((info: unknown) => {
                                    if (disposed) return;
                                    const reason = readTerminationReason(info);
                                    console.warn('[RdpViewer] RDP 会话结束', {
                                        destination,
                                        relay: displayEndpoint(wsUrl),
                                        reason,
                                    });
                                    setLoading(false);
                                    onStatusRef.current?.('disconnected');
                                    if (reason && !/closed? by user/i.test(reason)) {
                                        setError(`RDP 会话已结束：${reason}`);
                                    }
                                })
                                .catch((err: unknown) => {
                                    if (disposed) return;
                                    console.warn('[RdpViewer] RDP 会话异常结束', {
                                        destination,
                                        relay: displayEndpoint(wsUrl),
                                        ...ironErrorSnapshot(err),
                                    });
                                    setLoading(false);
                                    setError(`RDP 会话异常结束：${describeIronError(err, { relayUrl: wsUrl })}`);
                                    onStatusRef.current?.('aborted');
                                });
                        } catch (err) {
                            if (disposed) return;
                            setLoading(false);
                            const timedOut =
                                (err as { message?: unknown } | null)?.message === 'CONNECT_TIMEOUT';
                            if (timedOut) {
                                setError(
                                    `RDP 握手超时（${CONNECT_TIMEOUT_MS / 1000}s）：平台已按拓扑 B 中继到 Devolutions Gateway，超时多为网关连不上目标 3389（网关日志），或平台到 Gateway 的这一跳不通（服务端 502）。`
                                );
                                console.warn('[RdpViewer] RDP 握手超时', {
                                    destination,
                                    relay: displayEndpoint(wsUrl),
                                });
                            } else {
                                console.warn('[RdpViewer] IronRDP 连接失败', {
                                    destination,
                                    relay: displayEndpoint(wsUrl),
                                    ...ironErrorSnapshot(err),
                                });
                                setError(
                                    `RDP 连接失败（目标 ${destination} · 中继 ${displayEndpoint(wsUrl)}）：${describeIronError(
                                        err,
                                        { relayUrl: wsUrl }
                                    )}。点「断开」后重新「连接」可换新票据重试（票据 60s 单次有效）。`
                                );
                            }
                            setHint(IRON_GATEWAY_HINT);
                            onStatusRef.current?.('aborted');
                        }
                    })();
                });

                hostRef.current.appendChild(el);
                setHint('正在初始化 IronRDP WASM 客户端…');
            } catch (err) {
                if (disposed) return;
                setLoading(false);
                setError(
                    `远程桌面组件加载失败，请刷新重试（RDP 需支持 WebAssembly 的浏览器）：${describeIronError(
                        err
                    )}`
                );
            }
        })();

        return () => {
            disposed = true;
            try {
                uiRef.current?.shutdown();
            } catch {
                // 忽略：会话可能已经结束
            }
            uiRef.current = null;
            element?.remove();
            element = null;
        };
    }, [wsUrl, destination, username, password, domain, viewOnly, authToken]);


    return (
        <Stack gap="xs">
            {error && (
                <Alert
                    color="red"
                    variant="light"
                    title={error.startsWith('RDP 会话') ? 'RDP 会话异常' : 'RDP 连接失败'}
                >
                    {error}
                </Alert>
            )}
            {/*
              hint 必须和 error 同时可见：出错时唯一可操作的结论（「需 Devolutions Gateway」）
              就在 hint 里，早先写成 `hint && !error` 把这条提示整个藏掉了（§6.5 降级口径）。
            */}
            {hint && (
                <Alert color={error ? 'gray' : 'blue'} variant="light">
                    {hint}
                </Alert>
            )}
            {loading && !error && (
                <Center h={40}>
                    <Loader size="sm" />
                </Center>
            )}
            <div
                ref={hostRef}
                style={{
                    background: '#000',
                    border: '1px solid var(--mantine-color-dark-4)',
                    minHeight: 560,
                    width: '100%',
                    overflow: 'hidden',
                }}
            />
            <Text size="xs" c="dimmed">
                提示：RDP 用户名 / 密码只保存在本页内存，不落库、不进日志；只读是前端承诺（实施方案 §10.3）。
            </Text>
        </Stack>
    );
}


