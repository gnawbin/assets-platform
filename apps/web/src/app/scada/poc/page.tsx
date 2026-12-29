'use client';

import React, { useCallback, useEffect, useRef, useState } from 'react';
import Layout from '@/components/Layout';
import { Alert, Badge, Button, Card, Group, List, Stack, Text, Title } from '@mantine/core';
import { IconBraces, IconPlayerPlay, IconRefresh, IconTrash } from '@tabler/icons-react';
import ScadaCanvas from '@/components/scada/ScadaCanvas';
import { SCADA_PROBE_PEN_TYPE } from '@/components/scada/meta2d/pens';
import type { Meta2dData, ScadaCanvasApi, ScadaCanvasEvent, ScadaCanvasHandle, ScadaCanvasMode } from '@/components/scada/meta2d/types';

const SAMPLE_GRAPH: Meta2dData = {
    id: 'scada-poc',
    name: 'SCADA Meta2d PoC',
    version: '2.0.1',
    width: 800,
    height: 480,
    background: '#ffffff',
    grid: { enable: true, size: 20, color: '#e9ecef' },
    pens: [
        {
            id: 'valve-v101',
            type: 'rectangle',
            x: 80,
            y: 90,
            width: 190,
            height: 80,
            text: '阀门 V-101',
            color: '#1c7ed6',
            background: '#e7f5ff',
            borderWidth: 1,
            borderRadius: 6,
            textColor: '#1864ab',
            fontSize: 14,
        },
        {
            id: 'pump-p201',
            type: 'rectangle',
            x: 430,
            y: 90,
            width: 190,
            height: 80,
            text: '泵 P-201',
            color: '#2f9e44',
            background: '#ebfbee',
            borderWidth: 1,
            borderRadius: 6,
            textColor: '#2b8a3e',
            fontSize: 14,
        },
        {
            id: 'probe-1',
            type: SCADA_PROBE_PEN_TYPE,
            x: 250,
            y: 280,
            width: 220,
            height: 70,
            text: '自定义 DOM 图元 scada-probe',
        },
    ],
};

export default function ScadaPocPage() {
    const canvasRef = useRef<ScadaCanvasHandle | null>(null);
    const mountedAtRef = useRef<number | null>(null);
    const [mode, setMode] = useState<ScadaCanvasMode>('edit');
    const [canvasKey, setCanvasKey] = useState(0);
    const [ready, setReady] = useState(false);
    const [api, setApi] = useState<ScadaCanvasApi | null>(null);
    const [error, setError] = useState<string | null>(null);
    const [events, setEvents] = useState<ScadaCanvasEvent[]>([]);
    const [output, setOutput] = useState('');
    const [initMs, setInitMs] = useState<number | null>(null);

    useEffect(() => {
        // 记录页面挂载起始时间（effect 内允许调用 Date.now()，避免渲染阶段触发 react-hooks impure 规则）
        if (mountedAtRef.current === null) {
            mountedAtRef.current = Date.now();
        }
    }, []);

    const handleReady = useCallback((next: ScadaCanvasApi) => {
        const now = Date.now();
        if (mountedAtRef.current === null) {
            mountedAtRef.current = now;
        }
        setApi(next);
        setReady(true);
        setError(null);
        setInitMs(now - mountedAtRef.current);
        setEvents((prev) => [{ type: 'ready', at: now }, ...prev].slice(0, 30));
    }, []);
    const handleEvent = useCallback((evt: ScadaCanvasEvent) => {
        setEvents((prev) => [evt, ...prev].slice(0, 30));
    }, []);
    const handleError = useCallback((message: string) => {
        setError(message);
        setReady(false);
    }, []);
    const handleOpenSample = () => {
        setError(null);
        canvasRef.current?.open(SAMPLE_GRAPH);
        setEvents((prev) => [{ type: 'manual-open-sample', at: Date.now() }, ...prev].slice(0, 30));
    };
    const handleExport = () => {
        const graph = canvasRef.current?.exportGraph();
        setOutput(JSON.stringify(graph ?? { pens: [] }, null, 2));
    };
    const handleToggleMode = () => {
        setMode((prev) => (prev === 'edit' ? 'view' : 'edit'));
    };
    const handleRebuild = () => {
        setReady(false);
        setApi(null);
        setError(null);
        setOutput('');
        mountedAtRef.current = Date.now();
        setCanvasKey((k) => k + 1);
        setEvents((prev) => [{ type: 'manual-rebuild', at: Date.now() }, ...prev].slice(0, 30));
    };
    const handleDestroy = () => {
        api?.destroy();
        setReady(false);
        setApi(null);
        setEvents((prev) => [{ type: 'manual-destroy', at: Date.now() }, ...prev].slice(0, 30));
    };

    return (
        <Layout>
            <Stack gap="lg">
                <Group justify="space-between">
                    <Title order={3}>SCADA · Meta2d Phase 0 PoC</Title>
                    <Group gap="xs">
                        <Badge color={ready ? 'green' : 'gray'} variant="light">{ready ? 'ready' : 'not-ready'}</Badge>
                        <Badge color={mode === 'edit' ? 'blue' : 'grape'} variant="light">mode: {mode}</Badge>
                        {initMs !== null && <Badge color="cyan" variant="light">init {initMs} ms</Badge>}
                    </Group>
                </Group>
                <Alert color="blue" title="Phase 0 API 核验结论（@meta2d/core@2.0.1）">
                    <List size="sm" spacing={2}>
                        <List.Item>B1 初始化/销毁：`createMeta2d(name?)` 幂等注册自定义元素；`setMeta2dInitializer(fn)`；元素移除触发 `disconnectedCallback` 内部 `dispose()` 释放 Worker/ResizeObserver。</List.Item>
                        <List.Item>B2 打开/导出：`open(data?)`、`getData()`；图数据格式 `Meta2dData &#123; pens, width, height, background, grid, ... &#125;`。</List.Item>
                        <List.Item>B3/B4 模式：`Mode.Edit=1` / `Mode.Run=0`，`setMode(mode)`；只读由 `Mode.Run` 控制交互。</List.Item>
                        <List.Item>B5/B6/B8：`find/findOne`、`setValue`、`resize()`、`fitView()`；事件 `on/off`（mitt：opened/loaded/active/patch/valueUpdate/translate）。</List.Item>
                        <List.Item>B7 自定义图元：顶层未导出 `registerPen`；使用实例方法 `registerElement([])`（DOM 图元）或 `register(filePath)`；内部 SVG draw 注册器 `registerSvgDraws` 未从包入口导出。</List.Item>
                        <List.Item>B9/B10：Worker 通过 `new Worker(new URL(&apos;./workers/...&apos;, import.meta.url), &#123; type: &apos;module&apos; &#125;)` 创建；需在 Next/Turbopack 打包验证静态资源。</List.Item>
                    </List>
                </Alert>
                {error && <Alert color="red" title="Meta2d 加载/运行失败"><Text size="sm">{error}</Text></Alert>}
                <Group gap="xs">
                    <Button leftSection={<IconPlayerPlay size={16} />} onClick={handleOpenSample} disabled={!ready}>打开示例 JSON</Button>
                    <Button variant="default" leftSection={<IconBraces size={16} />} onClick={handleExport} disabled={!ready}>导出 JSON</Button>
                    <Button variant="default" leftSection={<IconRefresh size={16} />} onClick={handleToggleMode} disabled={!ready}>切换为{mode === 'edit' ? '只读' : '编辑'}</Button>
                    <Button variant="default" leftSection={<IconTrash size={16} />} onClick={handleDestroy} disabled={!ready}>销毁实例</Button>
                    <Button variant="light" onClick={handleRebuild}>销毁并重建</Button>
                </Group>
                <Card withBorder p={0}>
                    <ScadaCanvas
                        key={canvasKey}
                        ref={canvasRef}
                        data={SAMPLE_GRAPH}
                        mode={mode}
                        height={560}
                        onReady={handleReady}
                        onEvent={handleEvent}
                        onError={handleError}
                    />
                </Card>
                <Card withBorder p="sm">
                    <Stack gap="xs">
                        <Text fw={600} size="sm">导出 JSON（getData）</Text>
                        {output ? (
                            <pre style={{ margin: 0, maxHeight: 260, overflow: 'auto', fontSize: 12, background: '#f8f9fa', padding: 12, borderRadius: 4 }}>{output}</pre>
                        ) : (
                            <Text size="xs" c="dimmed">点击“导出 JSON”查看当前画布图数据。</Text>
                        )}
                    </Stack>
                </Card>
                <Card withBorder p="sm">
                    <Stack gap="xs">
                        <Text fw={600} size="sm">事件记录（最近 30 条）</Text>
                        {events.length === 0 ? (
                            <Text size="xs" c="dimmed">暂无事件。</Text>
                        ) : (
                            <pre style={{ margin: 0, maxHeight: 220, overflow: 'auto', fontSize: 12, background: '#f8f9fa', padding: 12, borderRadius: 4 }}>{events.map((e) => `${new Date(e.at).toLocaleTimeString()}  ${e.type}`).join('\n')}</pre>
                        )}
                    </Stack>
                </Card>
            </Stack>
        </Layout>
    );
}