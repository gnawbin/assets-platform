/**
 * 运维终端（图形远程桌面 VNC / RDP）API Service
 *
 * 服务方法名即 httpAdapter 的命令名（`COMMAND_ROUTE_MAP` 已登记），
 * HTTP 模式下映射到 `/api/ops/desktop/**`；WS 通道走 `buildDesktopWsUrl`。
 *
 * 形态说明（方案 §2 D1 / §9.3.3 拓扑 B）：
 * - VNC：平台做「浏览器 WS ↔ 目标机 TCP」字节中继；
 * - RDP：平台做「浏览器 WS ↔ Devolutions Gateway `/jet/rdp`」字节中继（平台签发
 *   `rdp_auth_token`，前端用 `withAuthToken()` 把它放进 RDCleanPath PDU 的 `proxy_auth`）。
 * 渲染都在浏览器（noVNC / IronRDP WASM），平台不解析协议。
 */

import { api } from '@/utils/api';
import { getApiOrigin } from '@/utils/apiBase';

// ======================== 类型定义 ========================

/** 协议：vnc（noVNC 渲染）/ rdp（IronRDP WASM 渲染） */
export type DesktopProtocol = 'vnc' | 'rdp';

/** 新建 / 编辑目标的入参（`password` 缺省 = 保留已存凭证） */
export interface DesktopTargetInput {
    name: string;
    protocol: DesktopProtocol | string;
    host: string;
    port?: number | null;
    asset_id?: string | null;
    /** VNC 密码（可选；平台代管时才填，密文落库） */
    password?: string | null;
    view_only?: boolean | null;
    max_sessions?: number | null;
    description?: string | null;
    connect_timeout_secs?: number | null;
    enabled?: boolean | null;
}

/** 目标视图（不含任何凭证字段） */
export interface DesktopTargetView {
    id: string;
    name: string;
    protocol: string;
    host: string;
    port: number;
    has_credential: boolean;
    credential_hint?: string | null;
    view_only: boolean;
    max_sessions: number;
    asset_id?: string | null;
    description?: string | null;
    connect_timeout_secs: number;
    enabled: boolean;
    last_connected_at?: string | null;
    last_error?: string | null;
    created_at?: string | null;
    updated_at?: string | null;
}

/** 探活结果 */
export interface DesktopProbeView {
    expected: string;
    detected?: string | null;
    banner?: string | null;
    addr: string;
    latency_ms: number;
}

/** 会话审计视图 */
export interface DesktopSessionView {
    id: string;
    target_id: string;
    target_name: string;
    user_id: string;
    protocol: string;
    state: string;
    client_ip?: string | null;
    started_at?: string | null;
    ended_at?: string | null;
    bytes_in: number;
    bytes_out: number;
    close_reason?: string | null;
    error?: string | null;
}

/** 开会话结果（前端据此建 WS） */
export interface OpenDesktopSessionResult {
    session_id: string;
    ticket: string;
    expires_in: number;
    protocol: string;
    view_only: boolean;
    target_id: string;
    target_name: string;
    host: string;
    port: number;
    /** 仅当平台代管 VNC 凭证时返回 */
    vnc_password?: string | null;
    /**
     * RDP 代理令牌（仅 RDP 返回）：给 Devolutions Gateway 验签的 RS256 ASSOCIATION JWT，
     * 前端交给 `withAuthToken()`（§9.3.3 G2/G3）。与 `ticket` 是两张票，别混用。
     */
    rdp_auth_token?: string | null;
}

// ======================== 服务方法 ========================

/** 目标列表 */
export function getDesktopTargets(): Promise<DesktopTargetView[]> {
    return api.get<DesktopTargetView[]>('get_desktop_targets');
}

/** 单个目标 */
export function getDesktopTarget(id: string): Promise<DesktopTargetView> {
    return api.get<DesktopTargetView>('get_desktop_target', { id });
}

/** 新建目标 */
export function createDesktopTarget(input: DesktopTargetInput) {
    return api.post<DesktopTargetView>('create_desktop_target', { ...input });
}

/** 编辑目标（不传 password 表示沿用已存凭证） */
export function updateDesktopTarget(id: string, input: DesktopTargetInput) {
    return api.put<DesktopTargetView>('update_desktop_target', { ...input, id });
}

/** 删除目标（软删） */
export function deleteDesktopTarget(id: string): Promise<void> {
    return api.delete<void>('delete_desktop_target', { id });
}

/** 已存目标探活（判定 VNC / RDP） */
export function probeDesktopTarget(id: string): Promise<DesktopProbeView> {
    return api.post<DesktopProbeView>('probe_desktop_target', { id });
}

/** 草稿探活（表单未保存也能测） */
export function probeDraftDesktopTarget(input: DesktopTargetInput): Promise<DesktopProbeView> {
    return api.post<DesktopProbeView>('probe_draft_desktop_target', { ...input });
}

/** 会话审计列表（`all=true` 仅超管有效） */
export function getDesktopSessions(all = false): Promise<DesktopSessionView[]> {
    return api.get<DesktopSessionView[]>('get_desktop_sessions', { all });
}

/** 打开会话，返回 `sessionId + ticket`（票据 60s 内单次有效） */
export function openDesktopSession(targetId: string) {
    return api.post<OpenDesktopSessionResult>('open_desktop_session', { target_id: targetId });
}

/** 关闭会话（幂等） */
export function closeDesktopSession(sessionId: string): Promise<void> {
    return api.delete<void>('close_desktop_session', { sessionId });
}

/**
 * 拼装 WS 地址（票据走查询串，绝不把 JWT 放 URL）
 *
 * `getApiOrigin()` 在未配置服务端时返回 `null`，此时回落到当前页面 origin。
 */
export function buildDesktopWsUrl(sessionId: string, ticket: string): string {
    const origin = getApiOrigin() ?? window.location.origin;
    const wsOrigin = origin.replace(/^http/, 'ws');
    return `${wsOrigin}/api/ops/desktop/sessions/${encodeURIComponent(sessionId)}/ws?ticket=${encodeURIComponent(ticket)}`;
}
