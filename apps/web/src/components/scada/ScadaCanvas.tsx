'use client';

import React, { forwardRef, useCallback, useEffect, useImperativeHandle, useRef, useState } from 'react';
import { createScadaMeta2dElement, loadMeta2d } from './meta2d/loader';
import type {
    Meta2d,
    Meta2dData,
    ScadaCanvasApi,
    ScadaCanvasHandle,
    ScadaCanvasMode,
    ScadaCanvasProps,
} from './meta2d/types';

type CanvasStatus = 'loading' | 'ready' | 'error';

interface BoundHandler {
    event: string;
    handler: (payload?: unknown) => void;
}

const ScadaCanvas = forwardRef<ScadaCanvasHandle, ScadaCanvasProps>(function ScadaCanvas(
    { data, mode = 'edit', height = 520, className, style, onReady, onError, onEvent, onChange },
    ref,
) {
    const containerRef = useRef<HTMLDivElement | null>(null);
    const metaRef = useRef<Meta2d | null>(null);
    const modeEnumRef = useRef<{ Edit: number; Run: number } | null>(null);
    const resizeObserverRef = useRef<ResizeObserver | null>(null);
    const handlersRef = useRef<BoundHandler[]>([]);
    const propsRef = useRef({ data, mode, onReady, onError, onEvent, onChange });
    const [status, setStatus] = useState<CanvasStatus>('loading');
    const [errorMsg, setErrorMsg] = useState<string | null>(null);

    useEffect(() => {
        propsRef.current = { data, mode, onReady, onError, onEvent, onChange };
    }, [data, mode, onReady, onError, onEvent, onChange]);

    const destroyInstance = useCallback(() => {
        const instance = metaRef.current;
        metaRef.current = null;
        if (!instance) return;
        for (const { event, handler } of handlersRef.current) {
            try { instance.off?.(event, handler); } catch { /* ignore */ }
        }
        handlersRef.current = [];
        try { (instance.map as unknown as { destroy?: () => void } | undefined)?.destroy?.(); } catch { /* ignore */ }
        try { (instance as unknown as HTMLElement).remove(); } catch { /* ignore */ }
    }, []);

    const applyMode = useCallback((nextMode: ScadaCanvasMode) => {
        const instance = metaRef.current;
        const modeEnum = modeEnumRef.current;
        if (!instance || !modeEnum) return;
        instance.setMode(nextMode === 'edit' ? modeEnum.Edit : modeEnum.Run);
    }, []);

    useEffect(() => {
        let cancelled = false;
        const container = containerRef.current;
        if (!container) return;
        setStatus('loading');
        setErrorMsg(null);
        void (async () => {
            try {
                const mod = await loadMeta2d();
                if (cancelled) return;
                modeEnumRef.current = mod.Mode;
                const instance = await createScadaMeta2dElement();
                if (cancelled) {
                    (instance as unknown as HTMLElement).remove();
                    return;
                }
                const el = instance as unknown as HTMLElement;
                el.style.width = '100%';
                el.style.height = '100%';
                el.style.display = 'block';
                container.appendChild(el);
                metaRef.current = instance;
                await instance.ready;
                if (cancelled) {
                    destroyInstance();
                    return;
                }
                const emit = (type: string, payload?: unknown) => {
                    propsRef.current.onEvent?.({ type, payload, at: Date.now() });
                };
                const bind = (event: string, handler: (payload?: unknown) => void) => {
                    instance.on?.(event, handler);
                    handlersRef.current.push({ event, handler });
                };
                bind('opened', () => emit('opened'));
                bind('loaded', () => emit('loaded'));
                bind('active', (payload) => emit('active', payload));
                bind('patch', (payload) => { emit('patch', payload); propsRef.current.onChange?.(); });
                bind('valueUpdate', (payload) => emit('valueUpdate', payload));
                if (propsRef.current.data) instance.open(propsRef.current.data);
                applyMode(propsRef.current.mode);
                if (typeof ResizeObserver !== 'undefined') {
                    const ro = new ResizeObserver(() => {
                        try { instance.resize(); } catch { /* ignore */ }
                    });
                    ro.observe(container);
                    resizeObserverRef.current = ro;
                }
                setStatus('ready');
                const api: ScadaCanvasApi = {
                    instance,
                    open: (nextData) => instance.open(nextData),
                    getData: () => instance.getData(),
                    exportGraph: () => instance.getData(),
                    setMode: (next) => {
                        const modeEnum = modeEnumRef.current;
                        if (modeEnum) instance.setMode(next === 'edit' ? modeEnum.Edit : modeEnum.Run);
                    },
                    destroy: destroyInstance,
                };
                propsRef.current.onReady?.(api);
            } catch (err) {
                if (cancelled) return;
                const msg = err instanceof Error ? err.message : String(err);
                setStatus('error');
                setErrorMsg(msg);
                propsRef.current.onError?.(msg);
            }
        })();
        return () => {
            cancelled = true;
            resizeObserverRef.current?.disconnect();
            resizeObserverRef.current = null;
            destroyInstance();
        };
    }, [applyMode, destroyInstance]);

    useEffect(() => {
        if (status === 'ready') applyMode(mode);
    }, [mode, status, applyMode]);    useImperativeHandle(ref, () => ({
        open: (nextData) => { metaRef.current?.open(nextData); },
        getData: () => {
            const instance = metaRef.current;
            if (!instance) return { pens: [] };
            try { return instance.getData(); } catch { return { pens: [] }; }
        },
        exportGraph: () => {
            const instance = metaRef.current;
            if (!instance) return { pens: [] };
            try { return JSON.parse(JSON.stringify(instance.getData())) as Meta2dData; } catch { return { pens: [] }; }
        },
        setMode: applyMode,
        destroy: destroyInstance,
        getInstance: () => metaRef.current,
    }), [applyMode, destroyInstance]);

    const hostHeight = typeof height === 'number' ? `${height}px` : height;

    return (
        <div
            className={className}
            style={{
                position: 'relative',
                width: '100%',
                height: hostHeight,
                background: '#ffffff',
                border: '1px solid #dee2e6',
                borderRadius: 4,
                overflow: 'hidden',
                ...style,
            }}
        >
            <div ref={containerRef} data-scada-meta2d-host="1" style={{ width: '100%', height: '100%' }} />
            {status === 'loading' && (
                <div style={{ position: 'absolute', inset: 0, display: 'flex', alignItems: 'center', justifyContent: 'center', color: '#868e96', fontSize: 13, pointerEvents: 'none' }}>
                    Meta2d 画布加载中…
                </div>
            )}
            {status === 'error' && (
                <div style={{ position: 'absolute', inset: 0, padding: 16, color: '#c92a2a', fontSize: 13, background: '#fff5f5' }}>
                    Meta2d 加载失败：{errorMsg}
                </div>
            )}
        </div>
    );
});

export default ScadaCanvas;