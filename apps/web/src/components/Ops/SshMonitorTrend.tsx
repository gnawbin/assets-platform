'use client';

import React, { useCallback, useEffect, useState } from 'react';
import { Alert, Card, Group, Loader, SegmentedControl, Stack, Text } from '@mantine/core';
import { IconAlertTriangle } from '@tabler/icons-react';

import {
    getSshMonitorHistory,
    type SshMonitorSamplePoint,
} from '@/services/sshService';

const RANGES = [
    { label: '1 小时', value: '60' },
    { label: '6 小时', value: '360' },
    { label: '24 小时', value: '1440' },
    { label: '7 天', value: '10080' },
];

/** 极简折线（0-100 百分比，null 断点），不引入额外图表依赖 */
function MiniLine({
    points,
    accessor,
    color,
}: {
    points: SshMonitorSamplePoint[];
    accessor: (point: SshMonitorSamplePoint) => number | null;
    color: string;
}) {
    const width = 480;
    const height = 96;
    const pad = 4;
    const usableW = width - pad * 2;
    const usableH = height - pad * 2;
    const values = points.map((point) => accessor(point));
    if (values.length === 0) {
        return <Text size="xs" c="dimmed">暂无数据</Text>;
    }
    const clamp = (value: number) => Math.max(0, Math.min(100, value));
    const segments: string[] = [];
    let drawing = false;
    values.forEach((value, index) => {
        if (value === null) {
            drawing = false;
            return;
        }
        const x = pad + (values.length <= 1 ? 0 : (index / (values.length - 1)) * usableW);
        const y = pad + usableH - (clamp(value) / 100) * usableH;
        segments.push(`${drawing ? 'L' : 'M'}${x.toFixed(1)},${y.toFixed(1)}`);
        drawing = true;
    });
    return (
        <svg
            width="100%"
            height={height}
            viewBox={`0 0 ${width} ${height}`}
            preserveAspectRatio="none"
            role="img"
            aria-label="趋势折线"
        >
            <line x1={pad} y1={pad} x2={width - pad} y2={pad} stroke="var(--mantine-color-gray-3)" strokeWidth={0.5} />
            <line x1={pad} y1={height / 2} x2={width - pad} y2={height / 2} stroke="var(--mantine-color-gray-2)" strokeDasharray="4 4" strokeWidth={0.5} />
            <line x1={pad} y1={height - pad} x2={width - pad} y2={height - pad} stroke="var(--mantine-color-gray-3)" strokeWidth={0.5} />
            <path d={segments.join(' ')} fill="none" stroke={color} strokeWidth={1.5} />
        </svg>
    );
}

function latest(
    points: SshMonitorSamplePoint[],
    accessor: (point: SshMonitorSamplePoint) => number | null,
): string {
    for (let index = points.length - 1; index >= 0; index -= 1) {
        const value = accessor(points[index]);
        if (value !== null) return `${value.toFixed(1)}%`;
    }
    return '—';
}

function timeLabel(ms: number): string {
    return new Date(ms).toLocaleString();
}

export interface SshMonitorTrendProps {
    targetId: string;
}

export default function SshMonitorTrend({ targetId }: SshMonitorTrendProps) {
    const [range, setRange] = useState('60');
    const [points, setPoints] = useState<SshMonitorSamplePoint[]>([]);
    const [loading, setLoading] = useState(false);
    const [error, setError] = useState<string | null>(null);

    const load = useCallback(async () => {
        try {
            setLoading(true);
            setError(null);
            const data = await getSshMonitorHistory(targetId, Number(range), 500);
            setPoints(data);
        } catch (err) {
            setError(err instanceof Error ? err.message : '加载趋势失败');
        } finally {
            setLoading(false);
        }
    }, [targetId, range]);

    useEffect(() => {
        setPoints([]);
        void load();
    }, [load]);

    const first = points[0];
    const last = points[points.length - 1];

    return (
        <Stack gap="sm">
            <Group justify="space-between">
                <Group gap="xs">
                    <Text fw={600}>历史趋势</Text>
                    {loading && <Loader size="xs" />}
                    <Text size="xs" c="dimmed">{points.length} 个采样点</Text>
                </Group>
                <SegmentedControl size="xs" value={range} onChange={setRange} data={RANGES} />
            </Group>

            {error && (
                <Alert color="red" icon={<IconAlertTriangle size={16} />}>{error}</Alert>
            )}

            {!error && points.length === 0 && !loading && (
                <Text size="sm" c="dimmed">
                    暂无历史采样。后台采集或前台轮询会持续落库（每个主机最小间隔约 30 秒）。
                </Text>
            )}

            {points.length > 0 && (
                <>
                    <Card withBorder padding="sm">
                        <Group justify="space-between" mb={4}>
                            <Text size="sm" fw={600}>内存使用率</Text>
                            <Text size="xs" c="dimmed">
                                最新 {latest(points, (point) => point.mem_used_percent)}
                            </Text>
                        </Group>
                        <MiniLine
                            points={points}
                            accessor={(point) => point.mem_used_percent}
                            color="var(--mantine-color-blue-6)"
                        />
                    </Card>

                    <Card withBorder padding="sm">
                        <Group justify="space-between" mb={4}>
                            <Text size="sm" fw={600}>磁盘使用率</Text>
                            <Text size="xs" c="dimmed">
                                最新 {latest(points, (point) => point.disk_used_percent)}
                            </Text>
                        </Group>
                        <MiniLine
                            points={points}
                            accessor={(point) => point.disk_used_percent}
                            color="var(--mantine-color-teal-6)"
                        />
                    </Card>

                    {first && last && (
                        <Text size="xs" c="dimmed">
                            {timeLabel(first.collected_at_ms)} ~ {timeLabel(last.collected_at_ms)}
                        </Text>
                    )}
                </>
            )}
        </Stack>
    );
}

