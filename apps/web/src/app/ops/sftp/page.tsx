'use client';

/**
 * 运维终端：SFTP 文件（菜单 65，`/ops/sftp`）
 *
 * 左：SSH 主机列表（复用 `getSshTargets`，与终端页同一份配置）
 * 右：文件浏览器（`SftpBrowserPanel`）+ 文件操作记录（只读审计）
 *
 * 深链：`/ops/sftp?target=<id>` 直接定位主机。
 */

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
    Table,
    Tabs,
    Text,
    Title,
} from '@mantine/core';
import { IconRefresh } from '@tabler/icons-react';

import Layout from '@/components/Layout';
import SftpBrowserPanel from '@/components/Ops/SftpBrowserPanel';
import { getSftpFileOps, type SftpFileOpView } from '@/services/sftpService';
import { getSshTargets, type SshTargetView } from '@/services/sshService';

function describeError(err: unknown): string {
    return err instanceof Error ? err.message : '请求失败';
}

/** 审计状态 → 颜色 */
function stateColor(state: string): string {
    if (state === 'success') return 'teal';
    if (state === 'running') return 'blue';
    if (state === 'aborted') return 'orange';
    return 'red';
}

export default function OpsSftpPage() {
    const [targets, setTargets] = useState<SshTargetView[]>([]);
    const [loading, setLoading] = useState(true);
    const [error, setError] = useState<string | null>(null);
    const [selectedId, setSelectedId] = useState<string | null>(null);
    const [tab, setTab] = useState<string | null>('files');

    const loadTargets = useCallback(async () => {
        try {
            setLoading(true);
            setError(null);
            const list = await getSshTargets();
            setTargets(list);
            setSelectedId((prev) => {
                if (prev && list.some((item) => item.id === prev)) return prev;
                // 深链 ?target=xxx 优先
                const fromUrl = new URLSearchParams(window.location.search).get('target');
                if (fromUrl && list.some((item) => item.id === fromUrl)) return fromUrl;
                return list[0]?.id ?? null;
            });
        } catch (err) {
            setError(describeError(err));
        } finally {
            setLoading(false);
        }
    }, []);

    useEffect(() => {
        void loadTargets();
    }, [loadTargets]);

    const selected = targets.find((item) => item.id === selectedId) ?? null;

    return (
        <Layout>
            <Stack gap="md">
                <Group justify="space-between">
                    <Title order={3}>SFTP 文件</Title>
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
                    <Grid.Col span={{ base: 12, md: 3 }}>
                        <Card withBorder padding="sm">
                            <Text fw={600} mb="xs">
                                SSH 主机（{targets.length}）
                            </Text>
                            {loading && targets.length === 0 ? (
                                <Center py="md">
                                    <Loader size="sm" />
                                </Center>
                            ) : (
                                <ScrollArea h={520}>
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
                                                    <Group
                                                        justify="space-between"
                                                        w="100%"
                                                        wrap="nowrap"
                                                    >
                                                        <Text
                                                            size="sm"
                                                            fw={active ? 600 : 400}
                                                            lineClamp={1}
                                                        >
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

                    <Grid.Col span={{ base: 12, md: 9 }}>
                        {!selectedId ? (
                            <Text c="dimmed">请选择一台主机。</Text>
                        ) : (
                            <Card withBorder padding="md">
                                <Group justify="space-between" mb="sm">
                                    <Text fw={600}>
                                        {selected?.name ?? '主机'}{' '}
                                        <Text span size="xs" c="dimmed">
                                            {selected?.username}@{selected?.host}:
                                            {selected?.port}
                                        </Text>
                                    </Text>
                                </Group>
                                <Tabs value={tab} onChange={setTab}>
                                    <Tabs.List>
                                        <Tabs.Tab value="files">文件</Tabs.Tab>
                                        <Tabs.Tab value="ops">操作记录</Tabs.Tab>
                                    </Tabs.List>
                                    <Tabs.Panel value="files" pt="sm">
                                        <SftpBrowserPanel targetId={selectedId} />
                                    </Tabs.Panel>
                                    <Tabs.Panel value="ops" pt="sm">
                                        {tab === 'ops' && <SftpFileOpList targetId={selectedId} />}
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

/** 文件操作审计（只读，进入 Tab 时加载一次 + 手动刷新） */
function SftpFileOpList({ targetId }: { targetId: string }) {
    const [rows, setRows] = useState<SftpFileOpView[]>([]);
    const [loading, setLoading] = useState(false);
    const [error, setError] = useState<string | null>(null);

    const load = useCallback(async () => {
        try {
            setLoading(true);
            setError(null);
            setRows(await getSftpFileOps(targetId, 100));
        } catch (err) {
            setError(describeError(err));
        } finally {
            setLoading(false);
        }
    }, [targetId]);

    useEffect(() => {
        void load();
    }, [load]);

    return (
        <Stack gap="sm">
            <Group justify="space-between">
                <Text size="sm" fw={600}>
                    最近 100 条操作
                </Text>
                <Button size="xs" variant="light" loading={loading} onClick={() => void load()}>
                    刷新
                </Button>
            </Group>
            {error && <Alert color="red">{error}</Alert>}
            <ScrollArea h={420}>
                <Table highlightOnHover striped withTableBorder>
                    <Table.Thead>
                        <Table.Tr>
                            <Table.Th w={170}>时间</Table.Th>
                            <Table.Th w={90}>操作</Table.Th>
                            <Table.Th>路径</Table.Th>
                            <Table.Th w={90}>状态</Table.Th>
                            <Table.Th w={90}>字节</Table.Th>
                        </Table.Tr>
                    </Table.Thead>
                    <Table.Tbody>
                        {rows.length === 0 && !loading && (
                            <Table.Tr>
                                <Table.Td colSpan={5}>
                                    <Text size="sm" c="dimmed">
                                        暂无记录
                                    </Text>
                                </Table.Td>
                            </Table.Tr>
                        )}
                        {rows.map((row) => (
                            <Table.Tr key={row.id}>
                                <Table.Td>
                                    <Text size="xs">{row.started_at ?? '-'}</Text>
                                </Table.Td>
                                <Table.Td>
                                    <Text size="xs">{row.op}</Text>
                                </Table.Td>
                                <Table.Td>
                                    <Text size="xs" lineClamp={1}>
                                        {row.path}
                                        {row.new_path ? ` → ${row.new_path}` : ''}
                                    </Text>
                                    {row.error && (
                                        <Text size="xs" c="red" lineClamp={1}>
                                            {row.error}
                                        </Text>
                                    )}
                                </Table.Td>
                                <Table.Td>
                                    <Badge size="xs" color={stateColor(row.state)} variant="light">
                                        {row.state}
                                    </Badge>
                                </Table.Td>
                                <Table.Td>
                                    <Text size="xs">{row.bytes}</Text>
                                </Table.Td>
                            </Table.Tr>
                        ))}
                    </Table.Tbody>
                </Table>
            </ScrollArea>
        </Stack>
    );
}
