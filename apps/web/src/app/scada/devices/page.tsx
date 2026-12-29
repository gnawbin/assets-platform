'use client';

import React, { useCallback, useEffect, useMemo, useState } from 'react';
import Layout from '@/components/Layout';
import {
    Alert, Badge, Button, Card, Center, Group, Loader, Modal, Select, Stack, Switch,
    Table, Tabs, Text, TextInput, Title,
} from '@mantine/core';
import { notifications } from '@mantine/notifications';
import { IconPencil, IconPlus, IconRefresh, IconTrash } from '@tabler/icons-react';
import {
    createScadaChannel, createScadaDevice, createScadaPoint, deleteScadaChannel,
    deleteScadaDevice, deleteScadaPoint, getScadaChannels, getScadaDevices, getScadaPoints,
    updateScadaChannel, updateScadaDevice, updateScadaPoint,
    type ScadaChannelInput, type ScadaChannelView, type ScadaDeviceInput, type ScadaDeviceView,
    type ScadaPointInput, type ScadaPointView,
} from '@/services/scadaService';
import { getScadaEdges, type ScadaEdgeView } from '@/services/scadaEdgeService';

const BUS_TYPES = [
    { value: 'modbus_tcp', label: 'Modbus TCP' },
    { value: 'modbus_rtu', label: 'Modbus RTU' },
    { value: 'ethercat', label: 'EtherCAT' },
    { value: 'opc_ua', label: 'OPC UA' },
    { value: 'mqtt', label: 'MQTT' },
    { value: 'simulator', label: '模拟器（仅开发）' },
];
const DATA_TYPES = ['bool', 'int16', 'uint16', 'int32', 'uint32', 'int64', 'float32', 'float64', 'string'].map((v) => ({ value: v, label: v }));
const ACCESS_TYPES = [
    { value: 'r', label: '只读 (r)' },
    { value: 'rw', label: '读写 (rw)' },
    { value: 'w', label: '只写 (w)' },
];
const AUTH_TYPES = [
    { value: 'none', label: '无认证' },
    { value: 'username_password', label: '用户名/密码' },
    { value: 'token', label: 'Token' },
    { value: 'tls_ca', label: 'TLS CA' },
    { value: 'tls_mutual', label: 'TLS 双向证书' },
];

const toNum = (v: number | string, fallback = 0): number => {
    const n = typeof v === 'number' ? v : Number(v);
    return Number.isFinite(n) ? n : fallback;
};
const optNum = (v: number | string): number | undefined => {
    if (v === '' || v === null || v === undefined) return undefined;
    const n = Number(v);
    return Number.isFinite(n) ? n : undefined;
};

interface ChannelForm {
    channel_code: string; channel_name: string; edge_id: string; bus_type: string;
    hardware_path: string; baudrate: string; cycle_us: string; terminal_resistor: boolean;
    enabled: boolean; auth_type: string; auth_config: string;
}
const emptyChannelForm = (edgeId: string): ChannelForm => ({
    channel_code: '', channel_name: '', edge_id: edgeId, bus_type: 'modbus_tcp',
    hardware_path: '', baudrate: '0', cycle_us: '0', terminal_resistor: false,
    enabled: true, auth_type: 'none', auth_config: '',
});
function toChannelInput(form: ChannelForm): ScadaChannelInput {
    const input: ScadaChannelInput = {
        channel_code: form.channel_code.trim(),
        channel_name: form.channel_name.trim(),
        edge_id: form.edge_id,
        bus_type: form.bus_type,
        hardware_path: form.hardware_path.trim(),
        baudrate: toNum(form.baudrate),
        cycle_us: toNum(form.cycle_us),
        terminal_resistor: form.terminal_resistor ? 1 : 0,
        enabled: form.enabled ? 1 : 0,
        auth_type: form.auth_type,
    };
    if (form.auth_config.trim()) input.auth_config = form.auth_config.trim();
    return input;
}

interface DeviceForm {
    device_code: string; device_name: string; device_type: string; edge_id: string;
    channel_id: string; poll_interval_ms: string; timeout_ms: string; retry_count: string;
    write_enabled: boolean; enabled: boolean;
}
const emptyDeviceForm = (edgeId: string, channelId: string): DeviceForm => ({
    device_code: '', device_name: '', device_type: 'plc', edge_id: edgeId, channel_id: channelId,
    poll_interval_ms: '1000', timeout_ms: '1000', retry_count: '1', write_enabled: false, enabled: true,
});
function toDeviceInput(form: DeviceForm): ScadaDeviceInput {
    return {
        device_code: form.device_code.trim(), device_name: form.device_name.trim(),
        device_type: form.device_type.trim(), edge_id: form.edge_id, channel_id: form.channel_id,
        poll_interval_ms: toNum(form.poll_interval_ms, 1000),
        timeout_ms: toNum(form.timeout_ms, 1000),
        retry_count: toNum(form.retry_count, 1),
        write_enabled: form.write_enabled ? 1 : 0,
        enabled: form.enabled ? 1 : 0,
    };
}

interface PointForm {
    device_id: string; point_key: string; point_name: string; address: string; data_type: string;
    access: string; quantity: string; scale: string; offset: string; deadband: string;
    min_value: string; max_value: string; unit: string; precision: string; enabled: boolean; description: string;
}
const emptyPointForm = (deviceId: string): PointForm => ({
    device_id: deviceId, point_key: '', point_name: '', address: '', data_type: 'float32',
    access: 'r', quantity: '', scale: '1', offset: '0', deadband: '0', min_value: '', max_value: '',
    unit: '', precision: '2', enabled: true, description: '',
});
function toPointInput(form: PointForm): ScadaPointInput {
    const input: ScadaPointInput = {
        device_id: form.device_id, point_key: form.point_key.trim(), point_name: form.point_name.trim(),
        address: form.address.trim(), data_type: form.data_type, access: form.access,
        scale: toNum(form.scale, 1), offset: toNum(form.offset, 0), deadband: toNum(form.deadband, 0),
        unit: form.unit.trim() || undefined,
        precision: toNum(form.precision, 2),
        enabled: form.enabled ? 1 : 0,
        description: form.description.trim() || undefined,
    };
    const q = optNum(form.quantity); if (q !== undefined) input.quantity = q;
    const min = optNum(form.min_value); if (min !== undefined) input.min_value = min;
    const max = optNum(form.max_value); if (max !== undefined) input.max_value = max;
    return input;
}
export default function ScadaDevicesPage() {
    const [tab, setTab] = useState<string | null>('channels');
    const [edges, setEdges] = useState<ScadaEdgeView[]>([]);
    const [edgeId, setEdgeId] = useState<string | null>(null);
    const [channels, setChannels] = useState<ScadaChannelView[]>([]);
    const [channelId, setChannelId] = useState<string | null>(null);
    const [devices, setDevices] = useState<ScadaDeviceView[]>([]);
    const [deviceId, setDeviceId] = useState<string | null>(null);
    const [points, setPoints] = useState<ScadaPointView[]>([]);
    const [loading, setLoading] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const [busy, setBusy] = useState<string | null>(null);

    const [channelModal, setChannelModal] = useState(false);
    const [editChannelId, setEditChannelId] = useState<string | null>(null);
    const [channelForm, setChannelForm] = useState<ChannelForm>(emptyChannelForm(''));
    const [deviceModal, setDeviceModal] = useState(false);
    const [editDeviceId, setEditDeviceId] = useState<string | null>(null);
    const [deviceForm, setDeviceForm] = useState<DeviceForm>(emptyDeviceForm('', ''));
    const [pointModal, setPointModal] = useState(false);
    const [editPointId, setEditPointId] = useState<string | null>(null);
    const [pointForm, setPointForm] = useState<PointForm>(emptyPointForm(''));

    const edgeOptions = useMemo(() => edges.map((e) => ({ value: e.id, label: e.edge_name + ' (' + e.edge_code + ')' })), [edges]);
    const channelOptions = useMemo(() => channels.map((c) => ({ value: c.id, label: c.channel_name + ' (' + c.channel_code + ')' })), [channels]);
    const deviceOptions = useMemo(() => devices.map((d) => ({ value: d.id, label: d.device_name + ' (' + d.device_code + ')' })), [devices]);
    const edgeName = (id: string) => edges.find((e) => e.id === id)?.edge_name || id;
    const channelName = (id: string) => channels.find((c) => c.id === id)?.channel_name || id;

    const loadEdges = useCallback(async () => {
        try { setEdges(await getScadaEdges()); } catch (err) { setError(err instanceof Error ? err.message : String(err)); }
    }, []);
    const loadChannels = useCallback(async (filterEdge?: string | null) => {
        try { setLoading(true); setError(null); setChannels(await getScadaChannels(filterEdge || null)); }
        catch (err) { setError(err instanceof Error ? err.message : String(err)); }
        finally { setLoading(false); }
    }, []);
    const loadDevices = useCallback(async (filterChannel?: string | null, filterEdge?: string | null) => {
        try { setLoading(true); setError(null); setDevices(await getScadaDevices({ channelId: filterChannel || undefined, edgeId: filterEdge || undefined })); }
        catch (err) { setError(err instanceof Error ? err.message : String(err)); }
        finally { setLoading(false); }
    }, []);
    const loadPoints = useCallback(async (devId: string | null) => {
        if (!devId) { setPoints([]); return; }
        try { setLoading(true); setError(null); setPoints(await getScadaPoints(devId)); }
        catch (err) { setError(err instanceof Error ? err.message : String(err)); }
        finally { setLoading(false); }
    }, []);

    useEffect(() => { void loadEdges(); }, [loadEdges]);
    useEffect(() => { setChannelId(null); setDeviceId(null); void loadChannels(edgeId); void loadDevices(null, edgeId); }, [edgeId, loadChannels, loadDevices]);
    useEffect(() => { setDeviceId(null); void loadDevices(channelId, edgeId); }, [channelId, edgeId, loadDevices]);
    useEffect(() => { void loadPoints(deviceId); }, [deviceId, loadPoints]);

    const reloadAll = async () => {
        await loadChannels(edgeId);
        await loadDevices(channelId, edgeId);
        await loadPoints(deviceId);
    };

    // ===== 通道 CRUD =====
    const openNewChannel = () => {
        setEditChannelId(null);
        setChannelForm(emptyChannelForm(edgeId || edges[0]?.id || ''));
        setChannelModal(true);
    };
    const openEditChannel = (row: ScadaChannelView) => {
        setEditChannelId(row.id);
        setChannelForm({
            channel_code: row.channel_code, channel_name: row.channel_name, edge_id: row.edge_id,
            bus_type: row.bus_type, hardware_path: row.hardware_path,
            baudrate: String(row.baudrate ?? 0), cycle_us: String(row.cycle_us ?? 0),
            terminal_resistor: row.terminal_resistor === 1, enabled: row.enabled !== 0,
            auth_type: row.auth_type || 'none', auth_config: '',
        });
        setChannelModal(true);
    };
    const saveChannel = async () => {
        if (!channelForm.channel_code.trim() || !channelForm.channel_name.trim() || !channelForm.edge_id || !channelForm.hardware_path.trim()) {
            notifications.show({ color: 'red', title: '请填写通道编码、名称、边缘节点和硬件路径', message: '' }); return;
        }
        try {
            setBusy('channel');
            if (editChannelId) await updateScadaChannel(editChannelId, toChannelInput(channelForm));
            else await createScadaChannel(toChannelInput(channelForm));
            notifications.show({ color: 'green', title: editChannelId ? '通道已更新' : '通道已创建', message: '' });
            setChannelModal(false); await reloadAll();
        } catch (err) { notifications.show({ color: 'red', title: '保存通道失败', message: err instanceof Error ? err.message : String(err) }); }
        finally { setBusy(null); }
    };
    const removeChannel = async (row: ScadaChannelView) => {
        if (!window.confirm('确认删除通道「' + row.channel_name + '」？')) return;
        try { setBusy('del-ch-' + row.id); await deleteScadaChannel(row.id); notifications.show({ color: 'green', title: '通道已删除', message: '' }); await reloadAll(); }
        catch (err) { notifications.show({ color: 'red', title: '删除通道失败', message: err instanceof Error ? err.message : String(err) }); }
        finally { setBusy(null); }
    };    // ===== 设备 CRUD =====
    const openNewDevice = () => {
        if (!channelId) { notifications.show({ color: 'red', title: '请先选择通道', message: '' }); return; }
        setEditDeviceId(null);
        setDeviceForm(emptyDeviceForm(edgeId || '', channelId));
        setDeviceModal(true);
    };
    const openEditDevice = (row: ScadaDeviceView) => {
        setEditDeviceId(row.id);
        setDeviceForm({
            device_code: row.device_code, device_name: row.device_name, device_type: row.device_type,
            edge_id: row.edge_id, channel_id: row.channel_id,
            poll_interval_ms: String(row.poll_interval_ms ?? 1000), timeout_ms: String(row.timeout_ms ?? 1000),
            retry_count: String(row.retry_count ?? 1), write_enabled: row.write_enabled === 1, enabled: row.enabled !== 0,
        });
        setDeviceModal(true);
    };
    const saveDevice = async () => {
        if (!deviceForm.device_code.trim() || !deviceForm.device_name.trim() || !deviceForm.device_type.trim() || !deviceForm.channel_id) {
            notifications.show({ color: 'red', title: '请填写设备编码、名称、类型和所属通道', message: '' }); return;
        }
        try {
            setBusy('device');
            if (editDeviceId) await updateScadaDevice(editDeviceId, toDeviceInput(deviceForm));
            else await createScadaDevice(toDeviceInput(deviceForm));
            notifications.show({ color: 'green', title: editDeviceId ? '设备已更新' : '设备已创建', message: '' });
            setDeviceModal(false); await reloadAll();
        } catch (err) { notifications.show({ color: 'red', title: '保存设备失败', message: err instanceof Error ? err.message : String(err) }); }
        finally { setBusy(null); }
    };
    const removeDevice = async (row: ScadaDeviceView) => {
        if (!window.confirm('确认删除设备「' + row.device_name + '」及其点位？')) return;
        try { setBusy('del-dev-' + row.id); await deleteScadaDevice(row.id); notifications.show({ color: 'green', title: '设备已删除', message: '' }); await reloadAll(); }
        catch (err) { notifications.show({ color: 'red', title: '删除设备失败', message: err instanceof Error ? err.message : String(err) }); }
        finally { setBusy(null); }
    };

    // ===== 点位 CRUD =====
    const openNewPoint = () => {
        const devId = deviceId || devices[0]?.id;
        if (!devId) { notifications.show({ color: 'red', title: '请先选择设备', message: '' }); return; }
        setEditPointId(null); setPointForm(emptyPointForm(devId)); setPointModal(true);
    };
    const openEditPoint = (row: ScadaPointView) => {
        setEditPointId(row.id);
        setPointForm({
            device_id: row.device_id, point_key: row.point_key, point_name: row.point_name, address: row.address,
            data_type: row.data_type, access: row.access || 'r',
            quantity: row.quantity != null ? String(row.quantity) : '',
            scale: String(row.scale ?? 1), offset: String(row.offset ?? 0), deadband: String(row.deadband ?? 0),
            min_value: row.min_value != null ? String(row.min_value) : '',
            max_value: row.max_value != null ? String(row.max_value) : '',
            unit: row.unit || '', precision: String(row.precision ?? 2), enabled: row.enabled !== 0,
            description: row.description || '',
        });
        setPointModal(true);
    };
    const savePoint = async () => {
        if (!pointForm.point_key.trim() || !pointForm.point_name.trim() || !pointForm.address.trim() || !pointForm.device_id || !pointForm.data_type) {
            notifications.show({ color: 'red', title: '请填写点位编码、名称、地址、数据类型和设备', message: '' }); return;
        }
        try {
            setBusy('point');
            if (editPointId) await updateScadaPoint(editPointId, toPointInput(pointForm));
            else await createScadaPoint(toPointInput(pointForm));
            notifications.show({ color: 'green', title: editPointId ? '点位已更新' : '点位已创建', message: '' });
            setPointModal(false); await reloadAll();
        } catch (err) { notifications.show({ color: 'red', title: '保存点位失败', message: err instanceof Error ? err.message : String(err) }); }
        finally { setBusy(null); }
    };
    const removePoint = async (row: ScadaPointView) => {
        if (!window.confirm('确认删除点位「' + row.point_name + '」？')) return;
        try { setBusy('del-pt-' + row.id); await deleteScadaPoint(row.id); notifications.show({ color: 'green', title: '点位已删除', message: '' }); await reloadAll(); }
        catch (err) { notifications.show({ color: 'red', title: '删除点位失败', message: err instanceof Error ? err.message : String(err) }); }
        finally { setBusy(null); }
    };    return (
        <Layout>
            <Stack gap="lg">
                <Group justify="space-between">
                    <Title order={3}>SCADA · 源设备接入</Title>
                    <Group gap="xs">
                        <Select placeholder="全部边缘节点" clearable value={edgeId} onChange={setEdgeId} data={edgeOptions} w={220} />
                        <Button variant="default" leftSection={<IconRefresh size={16} />} onClick={() => { void loadEdges(); void reloadAll(); }} loading={loading}>刷新</Button>
                    </Group>
                </Group>
                {error && <Alert color="red" title="加载失败">{error}</Alert>}
                <Tabs value={tab} onChange={setTab}>
                    <Tabs.List>
                        <Tabs.Tab value="channels">通道管理</Tabs.Tab>
                        <Tabs.Tab value="devices">从站设备</Tabs.Tab>
                        <Tabs.Tab value="points">点位配置</Tabs.Tab>
                        <Tabs.Tab value="history">历史数据</Tabs.Tab>
                        <Tabs.Tab value="alarms">告警日志</Tabs.Tab>
                    </Tabs.List>

                    <Tabs.Panel value="channels" pt="md">
                        <Card withBorder p="sm">
                            <Group justify="space-between" mb="sm">
                                <Text fw={600}>通道列表</Text>
                                <Button size="xs" leftSection={<IconPlus size={14} />} onClick={openNewChannel}>新增通道</Button>
                            </Group>
                            {loading ? <Center py="xl"><Loader size="sm" /></Center> : channels.length === 0 ? (
                                <Center py="xl"><Text c="dimmed">暂无通道</Text></Center>
                            ) : (
                                <Table.ScrollContainer minWidth={1000}>
                                    <Table striped highlightOnHover withTableBorder>
                                        <Table.Thead><Table.Tr>
                                            <Table.Th>编码</Table.Th><Table.Th>名称</Table.Th><Table.Th>边缘节点</Table.Th>
                                            <Table.Th>协议</Table.Th><Table.Th>硬件路径</Table.Th><Table.Th>状态</Table.Th><Table.Th>操作</Table.Th>
                                        </Table.Tr></Table.Thead>
                                        <Table.Tbody>{channels.map((row) => (
                                            <Table.Tr key={row.id}>
                                                <Table.Td><Text size="xs" ff="monospace">{row.channel_code}</Text></Table.Td>
                                                <Table.Td>{row.channel_name}</Table.Td>
                                                <Table.Td><Text size="xs">{edgeName(row.edge_id)}</Text></Table.Td>
                                                <Table.Td><Badge variant="light">{row.bus_type}</Badge></Table.Td>
                                                <Table.Td><Text size="xs" ff="monospace">{row.hardware_path}</Text></Table.Td>
                                                <Table.Td><Badge color={row.enabled ? 'green' : 'gray'} variant="light">{row.enabled ? '启用' : '禁用'}</Badge></Table.Td>
                                                <Table.Td><Group gap={4} wrap="nowrap">
                                                    <Button size="compact-xs" variant="subtle" leftSection={<IconPencil size={14} />} onClick={() => openEditChannel(row)}>编辑</Button>
                                                    <Button size="compact-xs" variant="subtle" color="red" leftSection={<IconTrash size={14} />} loading={busy === 'del-ch-' + row.id} onClick={() => removeChannel(row)}>删除</Button>
                                                </Group></Table.Td>
                                            </Table.Tr>
                                        ))}</Table.Tbody>
                                    </Table>
                                </Table.ScrollContainer>
                            )}
                        </Card>
                    </Tabs.Panel>

                    <Tabs.Panel value="devices" pt="md">
                        <Card withBorder p="sm">
                            <Group justify="space-between" mb="sm">
                                <Group gap="xs">
                                    <Text fw={600}>设备列表</Text>
                                    <Select placeholder="选择通道" clearable value={channelId} onChange={setChannelId} data={channelOptions} w={240} />
                                </Group>
                                <Button size="xs" leftSection={<IconPlus size={14} />} disabled={!channelId} onClick={openNewDevice}>新增设备</Button>
                            </Group>
                            {loading ? <Center py="xl"><Loader size="sm" /></Center> : devices.length === 0 ? (
                                <Center py="xl"><Text c="dimmed">暂无设备</Text></Center>
                            ) : (
                                <Table.ScrollContainer minWidth={1000}>
                                    <Table striped highlightOnHover withTableBorder>
                                        <Table.Thead><Table.Tr>
                                            <Table.Th>编码</Table.Th><Table.Th>名称</Table.Th><Table.Th>类型</Table.Th>
                                            <Table.Th>边缘节点</Table.Th><Table.Th>通道</Table.Th><Table.Th>状态</Table.Th><Table.Th>操作</Table.Th>
                                        </Table.Tr></Table.Thead>
                                        <Table.Tbody>{devices.map((row) => (
                                            <Table.Tr key={row.id}>
                                                <Table.Td><Text size="xs" ff="monospace">{row.device_code}</Text></Table.Td>
                                                <Table.Td>{row.device_name}</Table.Td>
                                                <Table.Td><Badge variant="light">{row.device_type}</Badge></Table.Td>
                                                <Table.Td><Text size="xs">{edgeName(row.edge_id)}</Text></Table.Td>
                                                <Table.Td><Text size="xs">{channelName(row.channel_id)}</Text></Table.Td>
                                                <Table.Td><Badge color={row.status === 'online' ? 'green' : row.status === 'offline' ? 'red' : 'gray'} variant="light">{row.status || 'unknown'}</Badge></Table.Td>
                                                <Table.Td><Group gap={4} wrap="nowrap">
                                                    <Button size="compact-xs" variant="subtle" leftSection={<IconPencil size={14} />} onClick={() => openEditDevice(row)}>编辑</Button>
                                                    <Button size="compact-xs" variant="subtle" color="red" leftSection={<IconTrash size={14} />} loading={busy === 'del-dev-' + row.id} onClick={() => removeDevice(row)}>删除</Button>
                                                </Group></Table.Td>
                                            </Table.Tr>
                                        ))}</Table.Tbody>
                                    </Table>
                                </Table.ScrollContainer>
                            )}
                        </Card>
                    </Tabs.Panel>                    <Tabs.Panel value="points" pt="md">
                        <Card withBorder p="sm">
                            <Group justify="space-between" mb="sm">
                                <Group gap="xs">
                                    <Text fw={600}>点位列表</Text>
                                    <Select placeholder="选择通道" clearable value={channelId} onChange={setChannelId} data={channelOptions} w={220} />
                                    <Select placeholder="选择设备" clearable value={deviceId} onChange={setDeviceId} data={deviceOptions} w={220} />
                                </Group>
                                <Button size="xs" leftSection={<IconPlus size={14} />} disabled={!deviceId} onClick={openNewPoint}>新增点位</Button>
                            </Group>
                            {loading ? <Center py="xl"><Loader size="sm" /></Center> : points.length === 0 ? (
                                <Center py="xl"><Text c="dimmed">请选择设备或暂无点位</Text></Center>
                            ) : (
                                <Table.ScrollContainer minWidth={1100}>
                                    <Table striped highlightOnHover withTableBorder>
                                        <Table.Thead><Table.Tr>
                                            <Table.Th>点位编码</Table.Th><Table.Th>名称</Table.Th><Table.Th>地址</Table.Th>
                                            <Table.Th>数据类型</Table.Th><Table.Th>读写</Table.Th><Table.Th>数量</Table.Th>
                                            <Table.Th>换算 (scale/offset)</Table.Th><Table.Th>单位</Table.Th><Table.Th>状态</Table.Th><Table.Th>操作</Table.Th>
                                        </Table.Tr></Table.Thead>
                                        <Table.Tbody>{points.map((row) => (
                                            <Table.Tr key={row.id}>
                                                <Table.Td><Text size="xs" ff="monospace">{row.point_key}</Text></Table.Td>
                                                <Table.Td>{row.point_name}</Table.Td>
                                                <Table.Td><Text size="xs" ff="monospace">{row.address}</Text></Table.Td>
                                                <Table.Td><Badge variant="light">{row.data_type}</Badge></Table.Td>
                                                <Table.Td><Badge variant="light" color={row.access === 'r' ? 'gray' : 'blue'}>{row.access || 'r'}</Badge></Table.Td>
                                                <Table.Td>{row.quantity ?? '—'}</Table.Td>
                                                <Table.Td><Text size="xs" ff="monospace">{String(row.scale ?? 1)} / {String(row.offset ?? 0)}</Text></Table.Td>
                                                <Table.Td>{row.unit || '—'}</Table.Td>
                                                <Table.Td><Badge color={row.enabled ? 'green' : 'gray'} variant="light">{row.enabled ? '启用' : '禁用'}</Badge></Table.Td>
                                                <Table.Td><Group gap={4} wrap="nowrap">
                                                    <Button size="compact-xs" variant="subtle" leftSection={<IconPencil size={14} />} onClick={() => openEditPoint(row)}>编辑</Button>
                                                    <Button size="compact-xs" variant="subtle" color="red" leftSection={<IconTrash size={14} />} loading={busy === 'del-pt-' + row.id} onClick={() => removePoint(row)}>删除</Button>
                                                </Group></Table.Td>
                                            </Table.Tr>
                                        ))}</Table.Tbody>
                                    </Table>
                                </Table.ScrollContainer>
                            )}
                        </Card>
                    </Tabs.Panel>

                    <Tabs.Panel value="history" pt="md">
                        <Alert color="blue" title="历史数据">历史数据查询将在 Phase 3/4 接入 EdgeCtrl 历史接口与平台代理后开放。</Alert>
                    </Tabs.Panel>
                    <Tabs.Panel value="alarms" pt="md">
                        <Alert color="blue" title="告警日志">告警推送随 ingest 通道在后续阶段启用，落库 `scada_edge_alarm` 后在此展示。</Alert>
                    </Tabs.Panel>
                </Tabs>
                <Modal opened={channelModal} onClose={() => setChannelModal(false)} size="lg" title={editChannelId ? '编辑通道' : '新增通道'}>
                    <Stack gap="sm">
                        <Group grow>
                            <TextInput label="通道编码" required value={channelForm.channel_code} onChange={(e) => setChannelForm({ ...channelForm, channel_code: e.currentTarget.value })} placeholder="ch-tcp-1" />
                            <TextInput label="通道名称" required value={channelForm.channel_name} onChange={(e) => setChannelForm({ ...channelForm, channel_name: e.currentTarget.value })} placeholder="TCP_IO 总线" />
                        </Group>
                        <Group grow>
                            <Select label="边缘节点" required value={channelForm.edge_id || null} onChange={(v) => setChannelForm({ ...channelForm, edge_id: v || '' })} data={edgeOptions} placeholder="选择边缘节点" />
                            <Select label="总线协议" required value={channelForm.bus_type} onChange={(v) => setChannelForm({ ...channelForm, bus_type: v || 'modbus_tcp' })} data={BUS_TYPES} />
                        </Group>
                        <TextInput label="硬件路径" required value={channelForm.hardware_path} onChange={(e) => setChannelForm({ ...channelForm, hardware_path: e.currentTarget.value })} placeholder="192.168.1.10:502 / /dev/ttyUSB0" />
                        <Group grow>
                            <TextInput label="波特率 (RTU/CAN)" value={channelForm.baudrate} onChange={(e) => setChannelForm({ ...channelForm, baudrate: e.currentTarget.value })} />
                            <TextInput label="周期 (us, EtherCAT)" value={channelForm.cycle_us} onChange={(e) => setChannelForm({ ...channelForm, cycle_us: e.currentTarget.value })} />
                        </Group>
                        <Group grow>
                            <Select label="认证方式" value={channelForm.auth_type} onChange={(v) => setChannelForm({ ...channelForm, auth_type: v || 'none' })} data={AUTH_TYPES} />
                            <TextInput label="认证凭据" type="password" value={channelForm.auth_config} onChange={(e) => setChannelForm({ ...channelForm, auth_config: e.currentTarget.value })} placeholder={editChannelId ? '留空沿用已存凭证' : '用户名密码/Token/PEM 原文'} />
                        </Group>
                        <Group gap="lg">
                            <Switch label="终端电阻" checked={channelForm.terminal_resistor} onChange={(e) => setChannelForm({ ...channelForm, terminal_resistor: e.currentTarget.checked })} />
                            <Switch label="启用" checked={channelForm.enabled} onChange={(e) => setChannelForm({ ...channelForm, enabled: e.currentTarget.checked })} />
                        </Group>
                        <Group justify="flex-end"><Button variant="default" onClick={() => setChannelModal(false)}>取消</Button><Button loading={busy === 'channel'} onClick={saveChannel}>保存</Button></Group>
                    </Stack>
                </Modal>

                <Modal opened={deviceModal} onClose={() => setDeviceModal(false)} size="lg" title={editDeviceId ? '编辑设备' : '新增设备'}>
                    <Stack gap="sm">
                        <Group grow>
                            <TextInput label="设备编码" required value={deviceForm.device_code} onChange={(e) => setDeviceForm({ ...deviceForm, device_code: e.currentTarget.value })} placeholder="dev-1" />
                            <TextInput label="设备名称" required value={deviceForm.device_name} onChange={(e) => setDeviceForm({ ...deviceForm, device_name: e.currentTarget.value })} placeholder="左前腿关节板" />
                        </Group>
                        <Group grow>
                            <TextInput label="设备类型" required value={deviceForm.device_type} onChange={(e) => setDeviceForm({ ...deviceForm, device_type: e.currentTarget.value })} placeholder="plc / rtu / meter / gateway / sensor" />
                            <Select label="所属通道" required value={deviceForm.channel_id || null} onChange={(v) => setDeviceForm({ ...deviceForm, channel_id: v || '' })} data={channelOptions} />
                        </Group>
                        <Select label="边缘节点" required value={deviceForm.edge_id || null} onChange={(v) => setDeviceForm({ ...deviceForm, edge_id: v || '' })} data={edgeOptions} />
                        <Group grow>
                            <TextInput label="采集周期 (ms)" value={deviceForm.poll_interval_ms} onChange={(e) => setDeviceForm({ ...deviceForm, poll_interval_ms: e.currentTarget.value })} />
                            <TextInput label="超时 (ms)" value={deviceForm.timeout_ms} onChange={(e) => setDeviceForm({ ...deviceForm, timeout_ms: e.currentTarget.value })} />
                            <TextInput label="重试次数" value={deviceForm.retry_count} onChange={(e) => setDeviceForm({ ...deviceForm, retry_count: e.currentTarget.value })} />
                        </Group>
                        <Group gap="lg">
                            <Switch label="允许写点位" checked={deviceForm.write_enabled} onChange={(e) => setDeviceForm({ ...deviceForm, write_enabled: e.currentTarget.checked })} />
                            <Switch label="启用" checked={deviceForm.enabled} onChange={(e) => setDeviceForm({ ...deviceForm, enabled: e.currentTarget.checked })} />
                        </Group>
                        <Text size="xs" c="dimmed">设备 edge_id 需与所属通道一致；协议参数（unit_id 等）后续在设备配置中补齐。</Text>
                        <Group justify="flex-end"><Button variant="default" onClick={() => setDeviceModal(false)}>取消</Button><Button loading={busy === 'device'} onClick={saveDevice}>保存</Button></Group>
                    </Stack>
                </Modal>
                <Modal opened={pointModal} onClose={() => setPointModal(false)} size="lg" title={editPointId ? '编辑点位' : '新增点位'}>
                    <Stack gap="sm">
                        <Group grow>
                            <Select label="所属设备" required value={pointForm.device_id || null} onChange={(v) => setPointForm({ ...pointForm, device_id: v || '' })} data={deviceOptions} />
                            <Select label="数据类型" required value={pointForm.data_type} onChange={(v) => setPointForm({ ...pointForm, data_type: v || 'float32' })} data={DATA_TYPES} />
                        </Group>
                        <Group grow>
                            <TextInput label="点位编码" required value={pointForm.point_key} onChange={(e) => setPointForm({ ...pointForm, point_key: e.currentTarget.value })} placeholder="joint_angle_1" />
                            <TextInput label="点位名称" required value={pointForm.point_name} onChange={(e) => setPointForm({ ...pointForm, point_name: e.currentTarget.value })} placeholder="关节角度" />
                        </Group>
                        <Group grow>
                            <TextInput label="地址" required value={pointForm.address} onChange={(e) => setPointForm({ ...pointForm, address: e.currentTarget.value })} placeholder="4x:40001 / holding:0" />
                            <Select label="读写属性" value={pointForm.access} onChange={(v) => setPointForm({ ...pointForm, access: v || 'r' })} data={ACCESS_TYPES} />
                        </Group>
                        <Group grow>
                            <TextInput label="数量（寄存器数，留空自动推导）" value={pointForm.quantity} onChange={(e) => setPointForm({ ...pointForm, quantity: e.currentTarget.value })} placeholder="如 2" />
                            <TextInput label="单位" value={pointForm.unit} onChange={(e) => setPointForm({ ...pointForm, unit: e.currentTarget.value })} placeholder="℃ / rad / N·m" />
                            <TextInput label="精度（小数位）" value={pointForm.precision} onChange={(e) => setPointForm({ ...pointForm, precision: e.currentTarget.value })} />
                        </Group>
                        <Group grow>
                            <TextInput label="缩放系数 scale" value={pointForm.scale} onChange={(e) => setPointForm({ ...pointForm, scale: e.currentTarget.value })} />
                            <TextInput label="偏移量 offset" value={pointForm.offset} onChange={(e) => setPointForm({ ...pointForm, offset: e.currentTarget.value })} />
                            <TextInput label="死区 deadband" value={pointForm.deadband} onChange={(e) => setPointForm({ ...pointForm, deadband: e.currentTarget.value })} />
                        </Group>
                        <Group grow>
                            <TextInput label="下限 min_value（可空）" value={pointForm.min_value} onChange={(e) => setPointForm({ ...pointForm, min_value: e.currentTarget.value })} />
                            <TextInput label="上限 max_value（可空）" value={pointForm.max_value} onChange={(e) => setPointForm({ ...pointForm, max_value: e.currentTarget.value })} />
                        </Group>
                        <TextInput label="描述" value={pointForm.description} onChange={(e) => setPointForm({ ...pointForm, description: e.currentTarget.value })} />
                        <Switch label="启用" checked={pointForm.enabled} onChange={(e) => setPointForm({ ...pointForm, enabled: e.currentTarget.checked })} />
                        <Text size="xs" c="dimmed">地址按协议校验（Modbus 支持 4x:40001 / 3x:30001 / 0x:00001 / 1x:10001，投影时转为 EdgeCtrl 规范地址）。</Text>
                        <Group justify="flex-end"><Button variant="default" onClick={() => setPointModal(false)}>取消</Button><Button loading={busy === 'point'} onClick={savePoint}>保存</Button></Group>
                    </Stack>
                </Modal>
            </Stack>
        </Layout>
    );
}