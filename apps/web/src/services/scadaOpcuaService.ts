/**
 * SCADA OPC UA 代理 API Service
 * 后端：crates/api/src/scada_opcua_routes.rs（/api/scada/edges/{edgeId}/opcua/**）
 */
import { api } from '@/utils/api';

export interface ScadaOpcuaNodeView {
    id: string;
    parent_id?: string | null;
    browse_name?: string | null;
    display_name?: string | null;
    node_class?: string | null;
    data_type?: string | null;
    description?: string | null;
    mapped_point_external_id?: string | null;
    mapping_id?: string | null;
    direction?: string | null;
    revision?: number | null;
    mapping_invalidated?: boolean | null;
    children?: ScadaOpcuaNodeView[];
}

export interface ScadaOpcuaTreeView {
    nodes: ScadaOpcuaNodeView[];
    checksum?: string | null;
}

export interface ScadaOpcuaNodeInput {
    parent_id?: string | null;
    browse_name: string;
    display_name: string;
    node_class: string;
    data_type?: string | null;
    description?: string | null;
    sort_order?: number | null;
    expected_revision?: number | null;
}

export interface ScadaOpcuaMappingInput {
    point_external_id: string;
    node_id: string;
    direction: string;
    expected_revision?: number | null;
}

export interface ScadaOpcuaBrowseRequest {
    endpoint: string;
    parent_node_id?: string | null;
    max_depth?: number | null;
    limit?: number | null;
    cursor?: string | null;
}

export function getScadaOpcuaTree(edgeId: string, params?: { parent_id?: string; depth?: number; refresh?: boolean }): Promise<ScadaOpcuaTreeView> {
    return api.get<ScadaOpcuaTreeView>('get_scada_opcua_tree', { edgeId, ...params });
}

export function createScadaOpcuaNode(edgeId: string, input: ScadaOpcuaNodeInput): Promise<ScadaOpcuaNodeView> {
    return api.post<ScadaOpcuaNodeView>('create_scada_opcua_node', { edgeId, ...input });
}

export function updateScadaOpcuaNode(edgeId: string, nodeId: string, input: ScadaOpcuaNodeInput): Promise<ScadaOpcuaNodeView> {
    return api.put<ScadaOpcuaNodeView>('update_scada_opcua_node', { edgeId, nodeId, ...input });
}

export function deleteScadaOpcuaNode(edgeId: string, nodeId: string): Promise<unknown> {
    return api.delete<unknown>('delete_scada_opcua_node', { edgeId, nodeId });
}

export function getScadaOpcuaMappings(edgeId: string, params?: { node_id?: string; point_external_id?: string }): Promise<unknown> {
    return api.get<unknown>('get_scada_opcua_mappings', { edgeId, ...params });
}

export function createScadaOpcuaMapping(edgeId: string, input: ScadaOpcuaMappingInput): Promise<unknown> {
    return api.post<unknown>('create_scada_opcua_mapping', { edgeId, ...input });
}

export function updateScadaOpcuaMapping(edgeId: string, mappingId: string, input: ScadaOpcuaMappingInput): Promise<unknown> {
    return api.put<unknown>('update_scada_opcua_mapping', { edgeId, mappingId, ...input });
}

export function deleteScadaOpcuaMapping(edgeId: string, mappingId: string): Promise<unknown> {
    return api.delete<unknown>('delete_scada_opcua_mapping', { edgeId, mappingId });
}

export function browseScadaOpcuaRemote(edgeId: string, req: ScadaOpcuaBrowseRequest): Promise<unknown> {
    return api.post<unknown>('browse_scada_opcua_remote', { edgeId, ...req });
}

export function exportScadaOpcuaTree(edgeId: string): Promise<unknown> {
    return api.post<unknown>('export_scada_opcua_tree', { edgeId });
}

export function importScadaOpcuaTree(edgeId: string, tree: unknown): Promise<unknown> {
    return api.post<unknown>('import_scada_opcua_tree', { edgeId, ...((tree && typeof tree === 'object') ? tree as Record<string, unknown> : { tree }) });
}