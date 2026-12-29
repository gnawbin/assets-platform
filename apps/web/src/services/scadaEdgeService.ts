/**
 * SCADA 边缘节点（EdgeCtrl）API Service
 * 后端：crates/api/src/scada_routes.rs（/api/scada/edges/**）
 */
import { api } from '@/utils/api';

export interface ScadaEdgeView {
    id: string;
    edge_code: string;
    edge_name: string;
    base_url: string;
    tls_verify: number | null;
    api_key_id: string | null;
    enabled: number | null;
    active_version: number | null;
    checksum: string | null;
    runtime_status: string | null;
    last_heartbeat_at: string | null;
    last_seq: number | null;
    last_error: string | null;
    created_at: string | null;
    updated_at: string | null;
    deleted: number | null;
}

export interface ScadaEdgeInput {
    edge_code: string;
    edge_name: string;
    base_url: string;
    edge_token?: string;
    tls_verify?: number;
    enabled?: number;
}

export interface ScadaEdgeTestResult {
    ok: boolean;
    message: string;
    active_version?: number | null;
    runtime_status?: string | null;
}

export function getScadaEdges(): Promise<ScadaEdgeView[]> {
    return api.get<ScadaEdgeView[]>('get_scada_edges');
}

export function getScadaEdge(id: string): Promise<ScadaEdgeView> {
    return api.get<ScadaEdgeView>('get_scada_edge', { id });
}

export function createScadaEdge(input: ScadaEdgeInput): Promise<ScadaEdgeView> {
    return api.post<ScadaEdgeView>('create_scada_edge', { ...input });
}

export function updateScadaEdge(id: string, input: ScadaEdgeInput): Promise<ScadaEdgeView> {
    return api.put<ScadaEdgeView>('update_scada_edge', { ...input, id });
}

export function deleteScadaEdge(id: string): Promise<void> {
    return api.delete<void>('delete_scada_edge', { id });
}

export function testScadaEdge(id: string): Promise<ScadaEdgeTestResult> {
    return api.post<ScadaEdgeTestResult>('test_scada_edge', { id });
}
export interface ScadaEdgeSyncResult {
    edge_id: string;
    request_id: string;
    base_version: number;
    applied_version?: number | null;
    checksum: string;
    runtime_status?: string | null;
    warnings?: string[];
}

export function syncScadaEdge(id: string): Promise<ScadaEdgeSyncResult> {
    return api.post<ScadaEdgeSyncResult>('sync_scada_edge', { id });
}