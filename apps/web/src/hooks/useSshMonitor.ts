'use client';

/**
 * SSH 主机监控数据 hook
 *
 * - 实时快照：`getSshMonitorOverview`，可按 `pollSecs` 轮询（0 = 关闭自动刷新）
 * - 历史趋势：暴露 `loadHistory(minutes, limit)` 供趋势面板按需拉取
 *
 * 后端 `GET .../monitor` 会按最小间隔（30s）节流落库，因此轮询也是趋势采样的来源。
 */

import { useCallback, useEffect, useRef, useState } from 'react';
import {
    getSshMonitorHistory,
    getSshMonitorOverview,
    type SshMonitorOverview,
    type SshMonitorSamplePoint,
} from '@/services/sshService';

export interface UseSshMonitorOptions {
    /** 目标主机 id（为空时不请求） */
    targetId: string | null;
    /** 自动轮询间隔（秒，0 = 关闭） */
    pollSecs?: number;
    /** 是否启用（默认 true） */
    enabled?: boolean;
}

function describeError(err: unknown): string {
    return err instanceof Error ? err.message : '请求失败';
}

export interface UseSshMonitorResult {
    overview: SshMonitorOverview | null;
    loading: boolean;
    error: string | null;
    /** 立即刷新一次实时快照 */
    refresh: () => Promise<void>;
    /** 拉取历史趋势 */
    loadHistory: (minutes: number, limit?: number) => Promise<SshMonitorSamplePoint[]>;
}

export function useSshMonitor({
    targetId,
    pollSecs = 15,
    enabled = true,
}: UseSshMonitorOptions): UseSshMonitorResult {
    const [overview, setOverview] = useState<SshMonitorOverview | null>(null);
    const [loading, setLoading] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const timer = useRef<ReturnType<typeof setInterval> | null>(null);

    const refresh = useCallback(async () => {
        if (!targetId) return;
        try {
            setLoading(true);
            setError(null);
            const data = await getSshMonitorOverview(targetId);
            setOverview(data);
        } catch (err) {
            setError(describeError(err));
        } finally {
            setLoading(false);
        }
    }, [targetId]);

    useEffect(() => {
        setOverview(null);
        setError(null);
        if (!targetId || !enabled) {
            return;
        }
        void refresh();
        if (pollSecs > 0) {
            timer.current = setInterval(() => {
                void refresh();
            }, pollSecs * 1000);
        }
        return () => {
            if (timer.current) {
                clearInterval(timer.current);
                timer.current = null;
            }
        };
    }, [targetId, enabled, pollSecs, refresh]);

    const loadHistory = useCallback(
        async (minutes: number, limit?: number): Promise<SshMonitorSamplePoint[]> => {
            if (!targetId) return [];
            return getSshMonitorHistory(targetId, minutes, limit);
        },
        [targetId],
    );

    return { overview, loading, error, refresh, loadHistory };
}
