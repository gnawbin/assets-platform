/**
 * SCADA 组态模块基础数据 API Service（通道 / 设备 / 点位）
 * 后端：crates/api/src/scada_routes.rs（/api/scada/**）
 */
import { api } from '@/utils/api';

export interface ScadaChannelView {
    id: string;
    channel_code: string;
    channel_name: string;
    edge_id: string;
    bus_type: string;
    hardware_path: string;
    baudrate: number | null;
    data_bits: number | null;
    parity: string | null;
    stop_bits: number | null;
    cycle_us: number | null;
    terminal_resistor: number | null;
    protocol_config: unknown;
    auth_type: string | null;
    credential_hint: string | null;
    enabled: number | null;
    revision: number | null;
    deleted: number | null;
    created_at: string | null;
    updated_at: string | null;
}

export interface ScadaChannelInput {
    channel_code: string;
    channel_name: string;
    edge_id: string;
    bus_type: string;
    hardware_path: string;
    baudrate?: number;
    data_bits?: number;
    parity?: string;
    stop_bits?: number;
    cycle_us?: number;
    terminal_resistor?: number;
    protocol_config?: unknown;
    auth_type?: string;
    auth_config?: string;
    credential_hint?: string;
    enabled?: number;
}

export interface ScadaDeviceView {
    id: string;
    device_code: string;
    device_name: string;
    device_type: string;
    edge_id: string;
    channel_id: string;
    protocol_config: unknown;
    poll_interval_ms: number | null;
    timeout_ms: number | null;
    retry_count: number | null;
    write_enabled: number | null;
    enabled: number | null;
    asset_id: string | null;
    status: string | null;
    last_online_at: string | null;
    last_offline_at: string | null;
    last_collect_at: string | null;
    last_error: string | null;
    revision: number | null;
    deleted: number | null;
    created_at: string | null;
    updated_at: string | null;
}

export interface ScadaDeviceInput {
    device_code: string;
    device_name: string;
    device_type: string;
    edge_id: string;
    channel_id: string;
    protocol_config?: unknown;
    poll_interval_ms?: number;
    timeout_ms?: number;
    retry_count?: number;
    write_enabled?: number;
    enabled?: number;
    asset_id?: string | null;
}

export interface ScadaPointView {
    id: string;
    device_id: string;
    point_key: string;
    point_name: string;
    address: string;
    address_meta: unknown;
    data_type: string;
    quantity: number | null;
    access: string | null;
    scale: string | number | null;
    offset: string | number | null;
    min_value: string | number | null;
    max_value: string | number | null;
    deadband: string | number | null;
    unit: string | null;
    precision: number | null;
    poll_interval_ms: number | null;
    enabled: number | null;
    description: string | null;
    revision: number | null;
    deleted: number | null;
    created_at: string | null;
    updated_at: string | null;
}

export interface ScadaPointInput {
    device_id: string;
    point_key: string;
    point_name: string;
    address: string;
    address_meta?: unknown;
    data_type: string;
    quantity?: number;
    access?: string;
    scale?: number;
    offset?: number;
    min_value?: number | null;
    max_value?: number | null;
    deadband?: number;
    unit?: string;
    precision?: number;
    poll_interval_ms?: number;
    enabled?: number;
    description?: string;
}

// ======================== 通道 ========================
export function getScadaChannels(edgeId?: string | null): Promise<ScadaChannelView[]> {
    return edgeId
        ? api.get<ScadaChannelView[]>('get_scada_channels', { edgeId })
        : api.get<ScadaChannelView[]>('get_scada_channels');
}
export function getScadaChannel(id: string): Promise<ScadaChannelView> {
    return api.get<ScadaChannelView>('get_scada_channel', { id });
}
export function createScadaChannel(input: ScadaChannelInput): Promise<ScadaChannelView> {
    return api.post<ScadaChannelView>('create_scada_channel', { ...input });
}
export function updateScadaChannel(id: string, input: ScadaChannelInput): Promise<ScadaChannelView> {
    return api.put<ScadaChannelView>('update_scada_channel', { ...input, id });
}
export function deleteScadaChannel(id: string): Promise<void> {
    return api.delete<void>('delete_scada_channel', { id });
}

// ======================== 设备 ========================
export function getScadaDevices(params?: { channelId?: string; edgeId?: string }): Promise<ScadaDeviceView[]> {
    return api.get<ScadaDeviceView[]>('get_scada_devices', params as Record<string, unknown> | undefined);
}
export function getScadaDevice(id: string): Promise<ScadaDeviceView> {
    return api.get<ScadaDeviceView>('get_scada_device', { id });
}
export function createScadaDevice(input: ScadaDeviceInput): Promise<ScadaDeviceView> {
    return api.post<ScadaDeviceView>('create_scada_device', { ...input });
}
export function updateScadaDevice(id: string, input: ScadaDeviceInput): Promise<ScadaDeviceView> {
    return api.put<ScadaDeviceView>('update_scada_device', { ...input, id });
}
export function deleteScadaDevice(id: string): Promise<void> {
    return api.delete<void>('delete_scada_device', { id });
}

// ======================== 点位 ========================
export function getScadaPoints(deviceId: string): Promise<ScadaPointView[]> {
    return api.get<ScadaPointView[]>('get_scada_points', { deviceId });
}
export function getScadaPoint(id: string): Promise<ScadaPointView> {
    return api.get<ScadaPointView>('get_scada_point', { id });
}
export function createScadaPoint(input: ScadaPointInput): Promise<ScadaPointView> {
    return api.post<ScadaPointView>('create_scada_point', { ...input });
}
export function updateScadaPoint(id: string, input: ScadaPointInput): Promise<ScadaPointView> {
    return api.put<ScadaPointView>('update_scada_point', { ...input, id });
}
export function deleteScadaPoint(id: string): Promise<void> {
    return api.delete<void>('delete_scada_point', { id });
}
export interface ScadaPointLiveView {
    point_id: string;
    value: unknown;
    raw?: string | null;
    quality: string;
    ts?: string | null;
}

export function getScadaPointsLive(ids?: string[]): Promise<ScadaPointLiveView[]> {
    if (ids && ids.length > 0) {
        return api.get<ScadaPointLiveView[]>('get_scada_points_live', { ids: ids.join(',') });
    }
    return api.get<ScadaPointLiveView[]>('get_scada_points_live');
}