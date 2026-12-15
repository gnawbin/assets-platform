/**
 * SCADA Meta2d 最小类型封装（Phase 0 PoC）。
 * 从 @meta2d/core 统一导出，业务组件不直接散落引用三方类型。
 */
import type { CSSProperties } from 'react';
import type { Meta2d, Meta2dData, Mode, Options, Pen, Point, Rect } from '@meta2d/core';

export type { Meta2d, Meta2dData, Mode, Options, Pen, Point, Rect };

export type ScadaCanvasMode = 'edit' | 'view';

export interface ScadaCanvasEvent {
    type: string;
    payload?: unknown;
    at: number;
}

export interface ScadaCanvasApi {
    instance: Meta2d;
    open: (data?: Meta2dData) => void;
    getData: () => Meta2dData;
    exportGraph: () => Meta2dData;
    setMode: (mode: ScadaCanvasMode) => void;
    destroy: () => void;
}

export interface ScadaCanvasHandle {
    open: (data?: Meta2dData) => void;
    getData: () => Meta2dData;
    exportGraph: () => Meta2dData;
    setMode: (mode: ScadaCanvasMode) => void;
    destroy: () => void;
    getInstance: () => Meta2d | null;
}

export interface ScadaCanvasProps {
    data?: Meta2dData;
    mode?: ScadaCanvasMode;
    height?: number | string;
    className?: string;
    style?: CSSProperties;
    onReady?: (api: ScadaCanvasApi) => void;
    onError?: (message: string) => void;
    onEvent?: (event: ScadaCanvasEvent) => void;
    onChange?: () => void;
}