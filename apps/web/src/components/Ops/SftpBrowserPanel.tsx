'use client';

/**
 * SFTP 文件浏览器面板
 *
 * 上：面包屑 + 工具栏（上级 / 刷新 / 新建目录 / 上传 / 显示隐藏文件）
 * 下：条目表格（名称 / 大小 / 权限 / 属主 / 修改时间 / 操作）
 *
 * 交互约定（方案 §9）：
 * - 下载 → 换票据 + 浏览器原生下载（大文件不占 JS 内存）；
 * - 上传 → XHR（进度条），覆盖前二次确认；
 * - 属性 → `stat` 接口（菜单 186 `ssh:sftp:list`）弹窗展示完整元数据，跟随符号链接；
 * - 删除 → 目录需勾选「允许删除空目录」，非空目录后端返回 409。
 */

import React, { useCallback, useRef, useState } from 'react';
import {
    ActionIcon,
    Alert,
    Anchor,
    Badge,
    Breadcrumbs,
    Button,
    Center,
    Checkbox,
    Group,
    Loader,
    Modal,
    Progress,
    ScrollArea,
    Stack,
    Switch,
    Table,
    Text,
    TextInput,
    Tooltip,
} from '@mantine/core';
import { notifications } from '@mantine/notifications';
import {
    IconArrowUp,
    IconDownload,
    IconFolderPlus,
    IconInfoCircle,
    IconPencil,
    IconRefresh,
    IconTrash,
    IconUpload,
} from '@tabler/icons-react';

import {
    createSftpDir,
    deleteSftpFiles,
    downloadSftpFile,
    getSftpFileStat,
    renameSftpFile,
    uploadSftpFile,
    type SftpEntryView,
} from '@/services/sftpService';
import { useSftpBrowser } from '@/hooks/useSftpBrowser';

interface Props {
    /** 目标主机 id */
    targetId: string;
}

/** 文件大小的人类可读形式 */
function formatSize(bytes: number): string {
    if (bytes <= 0) return '0 B';
    const units = ['B', 'KB', 'MB', 'GB', 'TB'];
    let value = bytes;
    let index = 0;
    while (value >= 1024 && index < units.length - 1) {
        value /= 1024;
        index += 1;
    }
    return `${value >= 10 || index === 0 ? value.toFixed(0) : value.toFixed(1)} ${units[index]}`;
}

/** 修改时间（epoch 毫秒）→ 本地时间字符串 */
function formatTime(ms: number | null): string {
    if (!ms) return '-';
    const date = new Date(ms);
    if (Number.isNaN(date.getTime())) return '-';
    const pad = (value: number) => String(value).padStart(2, '0');
    return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(date.getHours())}:${pad(date.getMinutes())}`;
}

function describeError(err: unknown): string {
    return err instanceof Error ? err.message : '请求失败';
}

/** 条目类型的人类可读名称（属性弹窗用） */
function describeKind(entry: SftpEntryView): string {
    if (entry.is_dir) return entry.is_symlink ? '目录（符号链接）' : '目录';
    if (entry.is_symlink) return '符号链接';
    if (entry.kind === 'file') return '文件';
    return '其他';
}

/** 面包屑路径段（`/opt/app` → `/` → `opt` → `app`） */
function pathSegments(path: string): { label: string; path: string }[] {
    const segments = path.split('/').filter(Boolean);
    const items: { label: string; path: string }[] = [{ label: '/', path: '/' }];
    let current = '';
    for (const segment of segments) {
        current += `/${segment}`;
        items.push({ label: segment, path: current });
    }
    return items;
}

export default function SftpBrowserPanel({ targetId }: Props) {
    const [showHidden, setShowHidden] = useState(false);
    const { data, entries, loading, error, truncated, open, goUp, refresh } = useSftpBrowser({
        targetId,
        showHidden,
    });

    // 新建目录
    const [dirModal, setDirModal] = useState(false);
    const [dirName, setDirName] = useState('');
    const [dirBusy, setDirBusy] = useState(false);

    // 重命名
    const [renameTarget, setRenameTarget] = useState<SftpEntryView | null>(null);
    const [renameValue, setRenameValue] = useState('');
    const [renameBusy, setRenameBusy] = useState(false);

    // 删除
    const [deleteTargets, setDeleteTargets] = useState<SftpEntryView[] | null>(null);
    const [allowDir, setAllowDir] = useState(false);
    const [deleteBusy, setDeleteBusy] = useState(false);

    // 上传
    const fileInput = useRef<HTMLInputElement | null>(null);
    const [uploading, setUploading] = useState<{ name: string; percent: number } | null>(null);
    const [overwrite, setOverwrite] = useState(true);

    // 属性（菜单 186，权限点 ssh:sftp:list）
    const [statTarget, setStatTarget] = useState<SftpEntryView | null>(null);
    const [statDetail, setStatDetail] = useState<SftpEntryView | null>(null);
    const [statBusy, setStatBusy] = useState(false);

    const currentPath = data?.path ?? '/';

    const handleDownload = useCallback(
        async (entry: SftpEntryView) => {
            try {
                await downloadSftpFile(targetId, entry.path);
                notifications.show({ color: 'teal', message: `已开始下载 ${entry.name}` });
            } catch (err) {
                notifications.show({ color: 'red', title: '下载失败', message: describeError(err) });
            }
        },
        [targetId],
    );

    const handleShowStat = useCallback(
        async (entry: SftpEntryView) => {
            setStatTarget(entry);
            setStatDetail(null);
            try {
                setStatBusy(true);
                // follow = true：符号链接取最终目标的属性（与列表展示口径一致）
                setStatDetail(await getSftpFileStat(targetId, entry.path, true));
            } catch (err) {
                notifications.show({
                    color: 'red',
                    title: '读取属性失败',
                    message: describeError(err),
                });
            } finally {
                setStatBusy(false);
            }
        },
        [targetId],
    );

    const handleCreateDir = useCallback(async () => {
        const name = dirName.trim();
        if (!name) {
            notifications.show({ color: 'orange', message: '请输入目录名' });
            return;
        }
        try {
            setDirBusy(true);
            await createSftpDir(targetId, currentPath, name);
            setDirModal(false);
            setDirName('');
            refresh();
            notifications.show({ color: 'teal', message: '目录已创建' });
        } catch (err) {
            notifications.show({ color: 'red', title: '新建失败', message: describeError(err) });
        } finally {
            setDirBusy(false);
        }
    }, [currentPath, dirName, refresh, targetId]);

    const handleRename = useCallback(async () => {
        if (!renameTarget) return;
        const name = renameValue.trim();
        if (!name) {
            notifications.show({ color: 'orange', message: '请输入新名称' });
            return;
        }
        try {
            setRenameBusy(true);
            await renameSftpFile(targetId, renameTarget.path, name);
            setRenameTarget(null);
            refresh();
            notifications.show({ color: 'teal', message: '已重命名' });
        } catch (err) {
            notifications.show({ color: 'red', title: '重命名失败', message: describeError(err) });
        } finally {
            setRenameBusy(false);
        }
    }, [refresh, renameTarget, renameValue, targetId]);

    const handleDelete = useCallback(async () => {
        if (!deleteTargets || deleteTargets.length === 0) return;
        try {
            setDeleteBusy(true);
            const result = await deleteSftpFiles(
                targetId,
                deleteTargets.map((item) => item.path),
                allowDir,
            );
            setDeleteTargets(null);
            refresh();
            if (result.failed.length > 0) {
                notifications.show({
                    color: 'orange',
                    title: '部分删除失败',
                    message: result.failed.map((item) => item.message).join('；'),
                });
            } else {
                notifications.show({ color: 'teal', message: `已删除 ${result.deleted.length} 项` });
            }
        } catch (err) {
            notifications.show({ color: 'red', title: '删除失败', message: describeError(err) });
        } finally {
            setDeleteBusy(false);
        }
    }, [allowDir, deleteTargets, refresh, targetId]);

    const handlePickFile = useCallback(
        (event: React.ChangeEvent<HTMLInputElement>) => {
            const file = event.target.files?.[0];
            event.target.value = '';
            if (!file) return;
            const targetPath = currentPath === '/' ? `/${file.name}` : `${currentPath}/${file.name}`;
            setUploading({ name: file.name, percent: 0 });
            const handle = uploadSftpFile(targetId, targetPath, file, {
                overwrite,
                onProgress: (percent) => setUploading({ name: file.name, percent }),
            });
            handle.promise
                .then((result) => {
                    notifications.show({
                        color: 'teal',
                        message: `已上传 ${result.path}（${formatSize(result.bytes)}）`,
                    });
                    refresh();
                })
                .catch((err: unknown) => {
                    notifications.show({
                        color: 'red',
                        title: '上传失败',
                        message: describeError(err),
                    });
                })
                .finally(() => setUploading(null));
        },
        [currentPath, overwrite, refresh, targetId],
    );

    const breadcrumbs = pathSegments(currentPath).map((item) => (
        <Anchor
            key={item.path}
            size="sm"
            onClick={(event) => {
                event.preventDefault();
                open(item.path);
            }}
            href="#"
        >
            {item.label}
        </Anchor>
    ));

    /** 属性面板展示行：先用列表数据兜底，`stat` 返回后覆盖为权威值 */
    const statView = statDetail ?? statTarget;
    const statRows: [string, string][] = statView
        ? [
              ['名称', statView.name],
              ['路径', statView.path],
              ['类型', describeKind(statView)],
              ['大小', statView.is_dir
                  ? '-'
                  : `${formatSize(statView.size)}（${statView.size} 字节）`],
              ['权限', statView.mode_text ?? (statView.mode === null ? '-' : String(statView.mode))],
              ['UID / GID', `${statView.uid ?? '-'} / ${statView.gid ?? '-'}`],
              ['属主 / 属组', `${statView.owner ?? '-'} / ${statView.group ?? '-'}`],
              ['修改时间', formatTime(statView.modified_ms)],
          ]
        : [];

    return (
        <Stack gap="sm">
            <Group justify="space-between" wrap="wrap">
                <Group gap={4}>
                    <Breadcrumbs separator="/">{breadcrumbs}</Breadcrumbs>
                    {truncated && (
                        <Badge size="xs" color="orange">
                            条目已截断
                        </Badge>
                    )}
                </Group>
                <Group gap={4}>
                    <Tooltip label="上级目录">
                        <ActionIcon variant="light" onClick={goUp} disabled={!data?.parent}>
                            <IconArrowUp size={16} />
                        </ActionIcon>
                    </Tooltip>
                    <Tooltip label="刷新">
                        <ActionIcon variant="light" onClick={refresh} loading={loading}>
                            <IconRefresh size={16} />
                        </ActionIcon>
                    </Tooltip>
                    <Button
                        size="xs"
                        variant="light"
                        leftSection={<IconFolderPlus size={14} />}
                        onClick={() => setDirModal(true)}
                    >
                        新建目录
                    </Button>
                    <Button
                        size="xs"
                        variant="light"
                        leftSection={<IconUpload size={14} />}
                        onClick={() => fileInput.current?.click()}
                        loading={uploading !== null}
                    >
                        上传
                    </Button>
                    <Switch
                        size="xs"
                        label="隐藏文件"
                        checked={showHidden}
                        onChange={(event) => setShowHidden(event.currentTarget.checked)}
                    />
                </Group>
            </Group>

            <input ref={fileInput} type="file" hidden onChange={handlePickFile} />

            {uploading && (
                <Stack gap={2}>
                    <Text size="xs" c="dimmed">
                        正在上传 {uploading.name}：已发送 {uploading.percent}%
                    </Text>
                    <Progress value={uploading.percent} size="sm" />
                </Stack>
            )}

            {error && <Alert color="red">{error}</Alert>}

            <ScrollArea h={460}>
                <Table highlightOnHover striped withTableBorder>
                    <Table.Thead>
                        <Table.Tr>
                            <Table.Th>名称</Table.Th>
                            <Table.Th w={110}>大小</Table.Th>
                            <Table.Th w={110}>权限</Table.Th>
                            <Table.Th w={110}>属主</Table.Th>
                            <Table.Th w={150}>修改时间</Table.Th>
                            <Table.Th w={170}>操作</Table.Th>
                        </Table.Tr>
                    </Table.Thead>
                    <Table.Tbody>
                        {entries.length === 0 && !loading && (
                            <Table.Tr>
                                <Table.Td colSpan={6}>
                                    <Text size="sm" c="dimmed">
                                        空目录
                                    </Text>
                                </Table.Td>
                            </Table.Tr>
                        )}
                        {entries.map((entry) => (
                            <Table.Tr key={entry.path}>
                                <Table.Td>
                                    {entry.is_dir ? (
                                        <Anchor size="sm" onClick={() => open(entry.path)} href="#">
                                            {entry.name}
                                        </Anchor>
                                    ) : (
                                        <Group gap={6} wrap="nowrap">
                                            <Text size="sm">{entry.name}</Text>
                                            {entry.is_symlink && (
                                                <Badge size="xs" variant="light">
                                                    链接
                                                </Badge>
                                            )}
                                        </Group>
                                    )}
                                </Table.Td>
                                <Table.Td>
                                    <Text size="sm">
                                        {entry.is_dir ? '-' : formatSize(entry.size)}
                                    </Text>
                                </Table.Td>
                                <Table.Td>
                                    <Text size="sm" ff="monospace">
                                        {entry.mode_text ?? '-'}
                                    </Text>
                                </Table.Td>
                                <Table.Td>
                                    <Text size="sm">{entry.owner ?? String(entry.uid ?? '-')}</Text>
                                </Table.Td>
                                <Table.Td>
                                    <Text size="sm">{formatTime(entry.modified_ms)}</Text>
                                </Table.Td>
                                <Table.Td>
                                    <Group gap={2} wrap="nowrap">
                                        <Tooltip label="属性">
                                            <ActionIcon
                                                size="sm"
                                                variant="subtle"
                                                aria-label="属性"
                                                onClick={() => void handleShowStat(entry)}
                                            >
                                                <IconInfoCircle size={14} />
                                            </ActionIcon>
                                        </Tooltip>
                                        {!entry.is_dir && (
                                            <Tooltip label="下载">
                                                <ActionIcon
                                                    size="sm"
                                                    variant="subtle"
                                                    onClick={() => void handleDownload(entry)}
                                                >
                                                    <IconDownload size={14} />
                                                </ActionIcon>
                                            </Tooltip>
                                        )}
                                        <Tooltip label="重命名">
                                            <ActionIcon
                                                size="sm"
                                                variant="subtle"
                                                onClick={() => {
                                                    setRenameTarget(entry);
                                                    setRenameValue(entry.name);
                                                }}
                                            >
                                                <IconPencil size={14} />
                                            </ActionIcon>
                                        </Tooltip>
                                        <Tooltip label="删除">
                                            <ActionIcon
                                                size="sm"
                                                variant="subtle"
                                                color="red"
                                                onClick={() => {
                                                    setAllowDir(false);
                                                    setDeleteTargets([entry]);
                                                }}
                                            >
                                                <IconTrash size={14} />
                                            </ActionIcon>
                                        </Tooltip>
                                    </Group>
                                </Table.Td>
                            </Table.Tr>
                        ))}
                    </Table.Tbody>
                </Table>
            </ScrollArea>

            <Group gap="md">
                <Checkbox
                    size="xs"
                    label="上传时覆盖同名文件"
                    checked={overwrite}
                    onChange={(event) => setOverwrite(event.currentTarget.checked)}
                />
                {data?.fs && (
                    <Text size="xs" c="dimmed">
                        远端容量 {formatSize(data.fs.used_bytes)} / {formatSize(data.fs.total_bytes)}
                        （可用 {formatSize(data.fs.available_bytes)}）
                    </Text>
                )}
            </Group>

            <Modal opened={dirModal} onClose={() => setDirModal(false)} title="新建目录">
                <Stack gap="sm">
                    <Text size="xs" c="dimmed">
                        在当前目录 {currentPath} 下创建
                    </Text>
                    <TextInput
                        label="目录名"
                        value={dirName}
                        onChange={(event) => setDirName(event.currentTarget.value)}
                    />
                    <Group justify="flex-end">
                        <Button variant="default" onClick={() => setDirModal(false)}>
                            取消
                        </Button>
                        <Button loading={dirBusy} onClick={() => void handleCreateDir()}>
                            创建
                        </Button>
                    </Group>
                </Stack>
            </Modal>

            <Modal
                opened={renameTarget !== null}
                onClose={() => setRenameTarget(null)}
                title="重命名"
            >
                <Stack gap="sm">
                    <TextInput
                        label="新名称"
                        value={renameValue}
                        onChange={(event) => setRenameValue(event.currentTarget.value)}
                    />
                    <Group justify="flex-end">
                        <Button variant="default" onClick={() => setRenameTarget(null)}>
                            取消
                        </Button>
                        <Button loading={renameBusy} onClick={() => void handleRename()}>
                            确定
                        </Button>
                    </Group>
                </Stack>
            </Modal>

            <Modal
                opened={deleteTargets !== null}
                onClose={() => setDeleteTargets(null)}
                title="删除确认"
            >
                <Stack gap="sm">
                    <Text size="sm">将删除：{deleteTargets?.map((item) => item.name).join('、')}</Text>
                    <Text size="xs" c="dimmed">
                        非空目录不支持递归删除（当前版本限制）。
                    </Text>
                    <Checkbox
                        size="xs"
                        label="允许删除空目录"
                        checked={allowDir}
                        onChange={(event) => setAllowDir(event.currentTarget.checked)}
                    />
                    <Group justify="flex-end">
                        <Button variant="default" onClick={() => setDeleteTargets(null)}>
                            取消
                        </Button>
                        <Button color="red" loading={deleteBusy} onClick={() => void handleDelete()}>
                            删除
                        </Button>
                    </Group>
                </Stack>
            </Modal>

            <Modal
                opened={statTarget !== null}
                onClose={() => {
                    setStatTarget(null);
                    setStatDetail(null);
                }}
                title="文件属性"
                size="lg"
            >
                {statBusy ? (
                    <Center py="md">
                        <Loader size="sm" />
                    </Center>
                ) : (
                    <Table withRowBorders={false} verticalSpacing={4}>
                        <Table.Tbody>
                            {statRows.map(([label, value]) => (
                                <Table.Tr key={label}>
                                    <Table.Td w={120}>
                                        <Text size="xs" c="dimmed">
                                            {label}
                                        </Text>
                                    </Table.Td>
                                    <Table.Td>
                                        <Text size="sm" style={{ wordBreak: 'break-all' }}>
                                            {value}
                                        </Text>
                                    </Table.Td>
                                </Table.Tr>
                            ))}
                        </Table.Tbody>
                    </Table>
                )}
                <Group justify="flex-end" mt="sm">
                    <Button
                        variant="default"
                        onClick={() => {
                            setStatTarget(null);
                            setStatDetail(null);
                        }}
                    >
                        关闭
                    </Button>
                </Group>
            </Modal>
        </Stack>
    );
}
