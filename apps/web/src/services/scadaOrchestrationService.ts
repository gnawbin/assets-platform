/**
 * SCADA 编排 v1 API Service
 * 后端：crates/api/src/scada_orchestration_routes.rs（/api/scada/orchestrations/**）
 */
import { api } from '@/utils/api';

export interface ScadaOrchestrationView {
    id: string;
    orch_code: string;
    orch_name: string;
    edge_id: string;
    description: string | null;
    graph_json: unknown;
    draft_definition_json: unknown;
    status: string | null;
    current_version: number | null;
    published_version: number | null;
    published_at: string | null;
    enabled: number | null;
    revision: number | null;
    created_at: string | null;
    updated_at: string | null;
}

export interface ScadaOrchestrationInput {
    orch_code: string;
    orch_name: string;
    edge_id: string;
    description?: string | null;
    graph_json?: unknown;
    definition_json?: unknown;
    enabled?: number;
    expected_revision?: number | null;
}

export interface ScadaOrchestrationVersionView {
    id: string;
    orchestration_id: string;
    version_no: number;
    ir_version: string | null;
    graph_json: unknown;
    definition_json: unknown;
    definition_hash: string;
    change_note: string | null;
    published_at: string | null;
}

export interface ScadaOrchestrationPublishInput {
    definition_json: unknown;
    graph_json?: unknown;
    change_note?: string | null;
}

export interface ScadaOrchestrationRunView {
    id: string;
    edge_id: string;
    task_id: string;
    orchestration_id: string | null;
    orchestration_code: string;
    definition_version: number | null;
    definition_hash: string | null;
    status: string | null;
    params_json: unknown;
    trigger_type: string | null;
    started_at: string | null;
    finished_at: string | null;
    error: string | null;
    created_at: string | null;
    updated_at: string | null;
}

export interface ScadaOrchestrationRunStepView {
    id: string;
    run_id: string;
    step_id: string;
    step_index: number | null;
    step_type: string;
    status: string;
    input_json: unknown;
    output_json: unknown;
    started_at: string | null;
    finished_at: string | null;
    error: string | null;
}

export interface ScadaOrchestrationRunEventView {
    id: string;
    run_id: string;
    event_id: string;
    seq: number | null;
    event_type: string;
    payload: unknown;
    ts: string | null;
}

export interface ScadaOrchestrationRunDetailView {
    run: ScadaOrchestrationRunView;
    steps: ScadaOrchestrationRunStepView[];
    events: ScadaOrchestrationRunEventView[];
}

export function getScadaOrchestrations(edgeId?: string | null): Promise<ScadaOrchestrationView[]> {
    return edgeId ? api.get<ScadaOrchestrationView[]>('get_scada_orchestrations', { edgeId }) : api.get<ScadaOrchestrationView[]>('get_scada_orchestrations');
}
export function getScadaOrchestration(id: string): Promise<ScadaOrchestrationView> {
    return api.get<ScadaOrchestrationView>('get_scada_orchestration', { id });
}
export function createScadaOrchestration(input: ScadaOrchestrationInput): Promise<ScadaOrchestrationView> {
    return api.post<ScadaOrchestrationView>('create_scada_orchestration', { ...input });
}
export function updateScadaOrchestration(id: string, input: ScadaOrchestrationInput): Promise<ScadaOrchestrationView> {
    return api.put<ScadaOrchestrationView>('update_scada_orchestration', { ...input, id });
}
export function deleteScadaOrchestration(id: string): Promise<void> {
    return api.delete<void>('delete_scada_orchestration', { id });
}
export function publishScadaOrchestration(id: string, input: ScadaOrchestrationPublishInput): Promise<ScadaOrchestrationVersionView> {
    return api.post<ScadaOrchestrationVersionView>('publish_scada_orchestration', { ...input, id });
}
export function getScadaOrchestrationVersions(id: string): Promise<ScadaOrchestrationVersionView[]> {
    return api.get<ScadaOrchestrationVersionView[]>('get_scada_orchestration_versions', { id });
}
export function rollbackScadaOrchestration(id: string, versionNo: number, changeNote?: string): Promise<ScadaOrchestrationVersionView> {
    return api.post<ScadaOrchestrationVersionView>('rollback_scada_orchestration', { id, version_no: versionNo, change_note: changeNote });
}
export function executeScadaOrchestration(id: string, params?: unknown): Promise<ScadaOrchestrationRunView> {
    return api.post<ScadaOrchestrationRunView>('execute_scada_orchestration', { id, params });
}
export function getScadaOrchestrationRuns(params?: { edgeId?: string; orchestrationId?: string; status?: string; limit?: number }): Promise<ScadaOrchestrationRunView[]> {
    return api.get<ScadaOrchestrationRunView[]>('get_scada_orchestration_runs', params as Record<string, unknown> | undefined);
}
export function getScadaOrchestrationRun(taskId: string): Promise<ScadaOrchestrationRunDetailView> {
    return api.get<ScadaOrchestrationRunDetailView>('get_scada_orchestration_run', { taskId });
}
export function cancelScadaOrchestrationRun(taskId: string): Promise<ScadaOrchestrationRunView> {
    return api.post<ScadaOrchestrationRunView>('cancel_scada_orchestration_run', { taskId });
}