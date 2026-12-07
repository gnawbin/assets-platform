'use client';

import React, { useCallback, useEffect, useState } from 'react';
import {
    Alert,
    Badge,
    Button,
    Card,
    Center,
    Grid,
    Group,
    Loader,
    ScrollArea,
    Stack,
    Tabs,
    Text,
    Title,
} from '@mantine/core';
import { IconRefresh } from '@tabler/icons-react';
import { notifications } from '@mantine/notifications';

import Layout from '@/components/Layout';
import SshMonitorPanel from '@/components/Ops/SshMonitorPanel';
import SshMonitorTrend from '@/components/Ops/SshMonitorTrend';
import { useSshMonitor } from '@/hooks/useSshMonitor';
import {
    collectSshMonitorNow,
    getSshTargets,
    type SshTargetView,
} from '@/services/sshService';

function describeError(err: unknown): string {
    return err instanceof Error ? err.message : '请求失败';
}

export default function OpsMonitorPage() {
    const [targets, setTargets] = useState<SshTargetView[]>([]);
    const [loading, setLoading] = useState(true);
    const [error, setError] = useState<string | null>(null);
    const [selectedId, setSelectedId] = useState<string | null>(null);
    const [collecting, setCollecting] = useState(false);
    const [tab, setTab] = useState<string | null>('live');

    const {
        overview,
        loading: monitorLoading,
        error: monitorError,
        refresh,
    } = useSshMonitor({ targetId: selectedId, pollSecs: 15 });

    const loadTargets = useCallback(async () => {
        try {
            setLoading(true);
            setError(null);
            const list = await getSshTargets();
            setTargets(list);
            setSelectedId((prev) => prev ?? list[0]?.id ?? null);
        } catch (err) {
            setError(describeError(err));
        } finally {
            setLoading(false);
        }
    }, []);

    useEffect(() => {
        void loadTargets();
    }, [loadTargets]);

    const handleCollect = useCallback(async () => {
        if (!selectedId) return;
        try {
            setCollecting(true);
            await collectSshMonitorNow(selectedId);
            notifications.show({ color: 'teal', message: '已采集并落库' });
            await refresh();
        } catch (err) {
            notifications.show({
                color: 'red',
                title: '采集失败',
                message: describeError(err),
            });
        } finally {
            setCollecting(false);
        }
    }, [selectedId, refresh]);

    const selected = targets.find((item) => item.id === selectedId) ?? null;

    return (
        <Layout>
            <Stack gap="md">
                <Group justify="space-between">
                    <Title order={3}>主机监控</Title>
                    <Button
                        variant="light"
                        leftSection={<IconRefresh size={16} />}
                        loading={loading}
                        onClick={() => void loadTargets()}
                    >
                        刷新主机
                    </Button>
                </Group>

                {error && <Alert color="red">{error}</Alert>}

                <Grid>
                    <Grid.Col span={{ base: 12, md: 4 }}>
                        <Card withBorder padding="sm">
                            <Text fw={600} mb="xs">
                                SSH 主机（{targets.length}）
                            </Text>
                            {loading && targets.length === 0 ? (
                                <Center py="md">
                                    <Loader size="sm" />
                                </Center>
                            ) : (
                                <ScrollArea h={480}>
                                    <Stack gap={4}>
                                        {targets.length === 0 && (
                                            <Text size="sm" c="dimmed">
                                                暂无主机，请先在「SSH 终端」新增。
                                            </Text>
                                        )}
                                        {targets.map((item) => {
                                            const active = item.id === selectedId;
                                            return (
                                                <Button
                                                    key={item.id}
                                                    fullWidth
                                                    variant={active ? 'light' : 'subtle'}
                                                    color={active ? 'blue' : 'gray'}
                                                    p="xs"
                                                    onClick={() => setSelectedId(item.id)}
                                                >
                                                    <Group justify="space-between" w="100%" wrap="nowrap">
                                                        <Text size="sm" fw={active ? 600 : 400} lineClamp={1}>
                                                            {item.name}
                                                        </Text>
                                                        <Badge
                                                            size="xs"
                                                            variant="light"
                                                            color={item.enabled ? 'teal' : 'gray'}
                                                        >
                                                            {item.enabled ? '启用' : '停用'}
                                                        </Badge>
                                                    </Group>
                                                </Button>
                                            );
                                        })}
                                    </Stack>
                                </ScrollArea>
                            )}
                        </Card>
                    </Grid.Col>

                    <Grid.Col span={{ base: 12, md: 8 }}>
                        {!selectedId ? (
                            <Text c="dimmed">请选择一台主机。</Text>
                        ) : (
                            <Card withBorder padding="md">
                                <Group justify="space-between" mb="sm">
                                    <Text fw={600}>
                                        {selected?.name ?? '主机'}{' '}
                                        <Text span size="xs" c="dimmed">
                                            {selected?.username}@{selected?.host}:{selected?.port}
                                        </Text>
                                    </Text>
                                    <Button
                                        size="xs"
                                        variant="light"
                                        loading={collecting}
                                        onClick={() => void handleCollect()}
                                    >
                                        立即采集
                                    </Button>
                                </Group>
                                <Tabs value={tab} onChange={setTab}>
                                    <Tabs.List>
                                        <Tabs.Tab value="live">实时</Tabs.Tab>
                                        <Tabs.Tab value="trend">趋势</Tabs.Tab>
                                    </Tabs.List>
                                    <Tabs.Panel value="live" pt="sm">
                                        <SshMonitorPanel
                                            overview={overview}
                                            loading={monitorLoading}
                                            error={monitorError}
                                            onRefresh={() => void refresh()}
                                        />
                                    </Tabs.Panel>
                                    <Tabs.Panel value="trend" pt="sm">
                                        {tab === 'trend' && <SshMonitorTrend targetId={selectedId} />}
                                    </Tabs.Panel>
                                </Tabs>
                            </Card>
                        )}
                    </Grid.Col>
                </Grid>
            </Stack>
        </Layout>
    );
}
