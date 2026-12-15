/**
 * SCADA 反向控制 API Service
 * 后端：crates/api/src/scada_control_routes.rs（/api/scada/actions）
 */
import { api } from '@/utils/api';

export interface ScadaActionInput {
    screen_id?: string | null;
    point_id: string;
    value: unknown;
    client_request_id?: string | null;
}

export interface ScadaActionResult {
    log_id: string;
    result: string;
    message?: string | null;
    client_request_id?: string | null;
    point_id: string;
    device_id: string;
}

export interface ScadaActionLogView {
    id: string;
    screen_id?: string | null;
    device_id: string;
    point_id: string;
    point_key?: string | null;
    action?: string | null;
    request_value?: unknown;
    request_value_text?: string | null;
    result?: string | null;
    error_message?: string | null;
    operator_id?: string | null;
    operator_name?: string | null;
    client_request_id?: string | null;
    requested_at?: string | null;
    completed_at?: string | null;
    source?: string | null;
}

export function createScadaAction(input: ScadaActionInput): Promise<ScadaActionResult> {
    return api.post<ScadaActionResult>('create_scada_action', { ...input });
}

export function getScadaActions(params?: { deviceId?: string; screenId?: string; result?: string; limit?: number }): Promise<ScadaActionLogView[]> {
    return api.get<ScadaActionLogView[]>('get_scada_actions', params as Record<string, unknown> | undefined);
}