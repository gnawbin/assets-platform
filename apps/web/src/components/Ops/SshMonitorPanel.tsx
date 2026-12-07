'use client';

import React from 'react';
import {
    ActionIcon,
    Alert,
    Badge,
    Card,
    Group,
    Loader,
    Progress,
    ScrollArea,
    SimpleGrid,
    Stack,
    Table,
    Text,
    Tooltip,
} from '@mantine/core';
import { IconAlertTriangle, IconRefresh } from '@tabler/icons-react';

import type { SshMonitorOverview } from '@/services/sshService';

function formatBytes(value: number): string {
    if (!Number.isFinite(value) || value <= 0) return '0 B';
    const units = ['B', 'KiB', 'MiB', 'GiB', 'TiB', 'PiB'];
    let size = value;
    let index = 0;
    while (size >= 1024 && index < units.length - 1) {
        size /= 1024;
        index += 1;
    }
    return `${size.toFixed(size >= 100 || index === 0 ? 0 : 2)} ${units[index]}`;
}

function formatUptime(secs: number | null): string {
    if (!secs || secs <= 0) return '—';
    const days = Math.floor(secs / 86400);
    const hours = Math.floor((secs % 86400) / 3600);
    const mins = Math.floor((secs % 3600) / 60);
    if (days > 0) return `${days} 天 ${hours} 小时`;
    if (hours > 0) return `${hours} 小时 ${mins} 分`;
    return `${mins} 分`;
}

function pctColor(percent: number): string {
    if (percent >= 90) return 'red';
    if (percent >= 75) return 'orange';
    return 'teal';
}

export interface SshMonitorPanelProps {
    overview: SshMonitorOverview | null;
    loading: boolean;
    error: string | null;
    onRefresh: () => void;
}

export default function SshMonitorPanel({
    overview,
    loading,
    error,
    onRefresh,
}: SshMonitorPanelProps) {
    return (
        <Stack gap="sm">
            <Group justify="space-between">
                <Group gap="xs">
                    <Text fw={600}>实时监控</Text>
                    {loading && <Loader size="xs" />}
                    {overview && (
                        <Badge variant="light" color="blue">
                            采集耗时 {overview.latency_ms} ms
                        </Badge>
                    )}
                </Group>
                <Tooltip label="立即刷新">
                    <ActionIcon
                        variant="light"
                        aria-label="刷新监控"
                        loading={loading}
                        onClick={onRefresh}
                    >
                        <IconRefresh size={16} />
                    </ActionIcon>
                </Tooltip>
            </Group>

            {error && (
                <Alert color="red" icon={<IconAlertTriangle size={16} />}>
                    {error}
                </Alert>
            )}
            {overview && overview.warnings.length > 0 && (
                <Alert
                    color="yellow"
                    icon={<IconAlertTriangle size={16} />}
                    title="部分信息不可用"
                >
                    {overview.warnings.join('；')}
                </Alert>
            )}

            {!overview && !loading && !error && (
                <Text size="sm" c="dimmed">
                    请在左侧选择一台主机。
                </Text>
            )}

            {overview && (
                <>
                    <SimpleGrid cols={{ base: 1, sm: 3 }} spacing="sm">
                        <Card withBorder padding="sm">
                            <Text size="xs" c="dimmed">系统</Text>
                            <Text size="sm" fw={600}>
                                {overview.system.pretty_name ?? overview.system.os_name ?? '—'}
                            </Text>
                            <Text size="xs" c="dimmed">
                                内核 {overview.system.kernel ?? '—'} · {overview.system.arch ?? '—'}
                            </Text>
                            <Text size="xs" c="dimmed">
                                主机名 {overview.system.hostname ?? '—'}
                            </Text>
                        </Card>
                        <Card withBorder padding="sm">
                            <Text size="xs" c="dimmed">运行时长</Text>
                            <Text size="sm" fw={600}>{formatUptime(overview.system.uptime_secs)}</Text>
                            <Text size="xs" c="dimmed">进程数 {overview.process_count ?? '—'}</Text>
                        </Card>
                        <Card withBorder padding="sm">
                            <Text size="xs" c="dimmed">负载（1 / 5 / 15）</Text>
                            <Text size="sm" fw={600}>
                                {overview.system.load1?.toFixed(2) ?? '—'} /{' '}
                                {overview.system.load5?.toFixed(2) ?? '—'} /{' '}
                                {overview.system.load15?.toFixed(2) ?? '—'}
                            </Text>
                        </Card>
                    </SimpleGrid>

                    <Card withBorder padding="sm">
                        <Group justify="space-between" mb={4}>
                            <Text size="sm" fw={600}>内存</Text>
                            <Text size="xs" c="dimmed">
                                {formatBytes(overview.memory.used_bytes)} /{' '}
                                {formatBytes(overview.memory.total_bytes)}（
                                {overview.memory.used_percent.toFixed(1)}%）
                            </Text>
                        </Group>
                        <Progress
                            value={overview.memory.used_percent}
                            color={pctColor(overview.memory.used_percent)}
                        />
                        <Text size="xs" c="dimmed" mt={4}>
                            可用 {formatBytes(overview.memory.available_bytes)} · 缓存{' '}
                            {formatBytes(overview.memory.cached_bytes)}
                            {overview.memory.swap_total_bytes > 0
                                ? ` · Swap ${formatBytes(overview.memory.swap_used_bytes)} / ${formatBytes(overview.memory.swap_total_bytes)}`
                                : ''}
                        </Text>
                    </Card>

                    <Stack gap={4}>
                        <Text size="sm" fw={600}>磁盘</Text>
                        {overview.disks.length === 0 && (
                            <Text size="xs" c="dimmed">无磁盘数据</Text>
                        )}
                        {overview.disks.map((disk) => (
                            <Card key={`${disk.filesystem}-${disk.mount}`} withBorder padding="xs">
                                <Group justify="space-between" mb={2}>
                                    <Text size="xs">
                                        {disk.mount}{' '}
                                        <Text span size="xs" c="dimmed">({disk.filesystem})</Text>
                                    </Text>
                                    <Text size="xs" c="dimmed">
                                        {formatBytes(disk.used_bytes)} / {formatBytes(disk.total_bytes)}（
                                        {disk.used_percent.toFixed(1)}%）
                                    </Text>
                                </Group>
                                <Progress value={disk.used_percent} color={pctColor(disk.used_percent)} size="sm" />
                            </Card>
                        ))}
                    </Stack>

                    <Stack gap={4}>
                        <Text size="sm" fw={600}>Top 进程（按 CPU）</Text>
                        {overview.processes.length === 0 ? (
                            <Text size="xs" c="dimmed">无进程数据</Text>
                        ) : (
                            <ScrollArea>
                                <Table striped withTableBorder verticalSpacing="xs">
                                    <Table.Thead>
                                        <Table.Tr>
                                            <Table.Th>PID</Table.Th>
                                            <Table.Th>用户</Table.Th>
                                            <Table.Th>CPU%</Table.Th>
                                            <Table.Th>MEM%</Table.Th>
                                            <Table.Th>RSS</Table.Th>
                                            <Table.Th>命令</Table.Th>
                                        </Table.Tr>
                                    </Table.Thead>
                                    <Table.Tbody>
                                        {overview.processes.map((proc) => (
                                            <Table.Tr key={proc.pid}>
                                                <Table.Td>{proc.pid}</Table.Td>
                                                <Table.Td>{proc.user}</Table.Td>
                                                <Table.Td>{proc.cpu_percent.toFixed(1)}</Table.Td>
                                                <Table.Td>{proc.mem_percent.toFixed(1)}</Table.Td>
                                                <Table.Td>{formatBytes(proc.rss_bytes)}</Table.Td>
                                                <Table.Td>
                                                    <Text size="xs" lineClamp={1}>{proc.command}</Text>
                                                </Table.Td>
                                            </Table.Tr>
                                        ))}
                                    </Table.Tbody>
                                </Table>
                            </ScrollArea>
                        )}
                    </Stack>
                </>
            )}
        </Stack>
    );
}
