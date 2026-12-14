'use client';

/**
 * SFTP 目录浏览状态机
 *
 * 负责：当前主机 / 当前路径 / 列表数据 / 加载与错误 / 排序 / 回上级 / 刷新。
 * 所有网络调用都走 `sftpService`，本 hook 不关心 HTTP 细节。
 */

import { useCallback, useEffect, useRef, useState } from 'react';

import {
    getSftpFiles,
    type SftpEntryView,
    type SftpListResult,
} from '@/services/sftpService';

/** 排序字段 */
export type SftpSortKey = 'name' | 'size' | 'modified';

interface Options {
    /** 目标主机；为空表示未选择 */
    targetId: string | null;
    /** 是否显示点文件（缺省 false） */
    showHidden?: boolean;
}

interface SftpBrowserState {
    /** 当前目录（远端规范化后的绝对路径） */
    path: string | null;
    /** 列表数据 */
    data: SftpListResult | null;
    /** 排序后的条目（目录恒在前） */
    entries: SftpEntryView[];
    /** 加载中 */
    loading: boolean;
    /** 错误文案 */
    error: string | null;
    /** 是否因条目上限被截断 */
    truncated: boolean;
    /** 进入子目录 / 跳到指定路径 */
    open: (path: string) => void;
    /** 回到上级 */
    goUp: () => void;
    /** 重新拉取当前目录 */
    refresh: () => void;
    /** 排序 */
    sortKey: SftpSortKey;
    sortAsc: boolean;
    toggleSort: (key: SftpSortKey) => void;
}

function describeError(err: unknown): string {
    return err instanceof Error ? err.message : '请求失败';
}

function sortEntries(
    entries: SftpEntryView[],
    key: SftpSortKey,
    asc: boolean,
): SftpEntryView[] {
    const factor = asc ? 1 : -1;
    return [...entries].sort((left, right) => {
        if (left.is_dir !== right.is_dir) {
            return left.is_dir ? -1 : 1;
        }
        if (key === 'size') {
            return (left.size - right.size) * factor;
        }
        if (key === 'modified') {
            return ((left.modified_ms ?? 0) - (right.modified_ms ?? 0)) * factor;
        }
        return left.name.localeCompare(right.name, 'zh-CN') * factor;
    });
}

export function useSftpBrowser({ targetId, showHidden = false }: Options): SftpBrowserState {
    const [path, setPath] = useState<string | null>(null);
    const [data, setData] = useState<SftpListResult | null>(null);
    const [loading, setLoading] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const [sortKey, setSortKey] = useState<SftpSortKey>('name');
    const [sortAsc, setSortAsc] = useState(true);
    /** 请求序号：主机 / 路径快速切换时丢弃过期响应 */
    const requestSeq = useRef(0);

    const load = useCallback(
        async (nextPath: string | null) => {
            if (!targetId) {
                setData(null);
                setError(null);
                return;
            }
            const seq = requestSeq.current + 1;
            requestSeq.current = seq;
            setLoading(true);
            setError(null);
            try {
                const result = await getSftpFiles(targetId, nextPath, showHidden);
                if (requestSeq.current !== seq) return;
                setData(result);
                setPath(result.path);
            } catch (err) {
                if (requestSeq.current !== seq) return;
                setError(describeError(err));
                setData(null);
            } finally {
                if (requestSeq.current === seq) {
                    setLoading(false);
                }
            }
        },
        [targetId, showHidden],
    );

    // 主机切换 / 隐藏文件开关变化时重新拉取
    useEffect(() => {
        setPath(null);
        void load(null);
    }, [load]);

    const open = useCallback(
        (next: string) => {
            void load(next);
        },
        [load],
    );

    const goUp = useCallback(() => {
        const parent = data?.parent ?? null;
        if (parent) {
            void load(parent);
        }
    }, [data, load]);

    const refresh = useCallback(() => {
        void load(path);
    }, [load, path]);

    const toggleSort = useCallback((key: SftpSortKey) => {
        setSortKey((prev) => {
            if (prev === key) {
                setSortAsc((current) => !current);
                return prev;
            }
            setSortAsc(true);
            return key;
        });
    }, []);

    const entries = data ? sortEntries(data.entries, sortKey, sortAsc) : [];

    return {
        path,
        data,
        entries,
        loading,
        error,
        truncated: data?.truncated ?? false,
        open,
        goUp,
        refresh,
        sortKey,
        sortAsc,
        toggleSort,
    };
}
