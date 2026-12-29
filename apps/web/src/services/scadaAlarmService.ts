/**
 * SCADA 告警查询 API Service（scada_edge_alarm）
 */
import { api } from '@/utils/api';

export interface ScadaEdgeAlarmView {
    id: string;
    edge_id: string;
    event_id: string;
    device_id?: string | null;
    point_id?: string | null;
    level: string;
    message?: string | null;
    state?: string | null;
    occurred_at?: string | null;
    recovered_at?: string | null;
    created_at?: string | null;
}

export function getScadaAlarms(params?: { edgeId?: string; deviceId?: string; state?: string; level?: string; limit?: number }): Promise<ScadaEdgeAlarmView[]> {
    return api.get<ScadaEdgeAlarmView[]>('get_scada_alarms', params as Record<string, unknown> | undefined);
}