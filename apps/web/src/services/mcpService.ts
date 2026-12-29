/**
 * MCP 资产治理 API Service（P1）
 *
 * 后端：`crates/api/src/mcp_routes.rs`
 * 命令名与 `sys_menu` 按钮种子逐字一致；HTTP 映射见 `utils/adapters/httpAdapter.ts`。
 *
 * 注意：`serviceId` 全程使用**字符串**（雪花 ID 直出会被 JS 丢精度）。
 */

import { api } from "@/utils/api";

// ======================== 类型定义 ========================

/** 传输方式 */
export type McpTransport = "streamable_http" | "sse" | "stdio";
/** 连接模式 */
export type McpConnectionMode = "remote" | "local";
/** 运行状态 */
export type McpServiceStatus =
  "draft" | "starting" | "online" | "offline" | "error";

/** 认证头（仅在提交时出现明文） */
export interface McpHeaderInput {
  name: string;
  value: string;
}

/** 新建 / 更新服务的入参 */
export interface McpServiceInput {
  name: string;
  display_name?: string | null;
  description?: string | null;
  transport?: McpTransport;
  connection_mode?: McpConnectionMode;
  endpoint_url?: string | null;
  /** 更新时传 null 表示沿用已保存的头，传 [] 表示清空 */
  headers?: McpHeaderInput[] | null;
}

/** 服务视图（不含任何凭证明文） */
export interface McpServiceView {
  id: string;
  name: string;
  display_name: string | null;
  description: string | null;
  transport: string;
  connection_mode: string;
  endpoint_url: string | null;
  has_headers: boolean;
  status: McpServiceStatus;
  tool_count: number;
  last_error: string | null;
  created_at: string;
  updated_at: string;
}

/** 变量视图（只回掩码） */
export interface McpVarView {
  key: string;
  is_secret: boolean;
  masked: string;
}

/** 变量入参（空值 = 删除该变量） */
export interface McpVarInput {
  key: string;
  value: string;
  is_secret?: boolean;
}

/** 工具视图 */
export interface McpToolView {
  name: string;
  description: string | null;
  input_schema: Record<string, unknown>;
  read_only: boolean;
  requires_confirm: boolean;
}

/** 测试 / 发现结果 */
export interface McpHealthView {
  ok: boolean;
  transport: string;
  endpoint: string | null;
  latency_ms: number;
  tool_count: number;
  error: string | null;
}

/** 工具执行结果 */
export interface McpToolCallView {
  tool_name: string;
  status: "success" | "failed";
  duration_ms: number;
  result: unknown;
  error: string | null;
}

// ======================== API 方法 ========================

/** 服务列表 */
export function listMcpServices() {
  return api.get<McpServiceView[]>("list_mcp_services");
}

/** 服务详情 */
export function getMcpService(serviceId: string) {
  return api.get<McpServiceView>("get_mcp_service", { serviceId });
}

/** 手动注册 */
export function createMcpService(input: McpServiceInput) {
  return api.post<McpServiceView>("create_mcp_service", { ...input });
}

/** 更新服务 */
export function updateMcpService(serviceId: string, input: McpServiceInput) {
  return api.put<McpServiceView>("update_mcp_service", { serviceId, ...input });
}

/** 删除服务（软删） */
export function deleteMcpService(serviceId: string) {
  return api.delete<null>("delete_mcp_service", { serviceId });
}

/** 测试连接（不可达返回 ok=false，不是异常） */
export function testMcpService(serviceId: string) {
  return api.post<McpHealthView>("test_mcp_service", { serviceId });
}

/** 发现工具（tools/list 回写） */
export function discoverMcpTools(serviceId: string) {
  return api.post<McpToolView[]>("discover_mcp_tools", { serviceId });
}

/** 工具列表 */
export function listMcpTools(serviceId: string) {
  return api.get<McpToolView[]>("list_mcp_tools", { serviceId });
}

/** 执行工具 */
export function executeMcpTool(params: {
  serviceId: string;
  toolName: string;
  arguments: Record<string, unknown>;
  confirm?: boolean;
  traceId?: string | null;
}) {
  return api.post<McpToolCallView>("execute_mcp_tool", {
    serviceId: params.serviceId,
    toolName: params.toolName,
    arguments: params.arguments ?? {},
    confirm: params.confirm ?? false,
    traceId: params.traceId ?? null,
  });
}

/** 变量列表（掩码） */
export function listMcpVars(serviceId: string) {
  return api.get<McpVarView[]>("list_mcp_vars", { serviceId });
}

/** 保存变量（全量替换，空值=删除） */
export function saveMcpVars(serviceId: string, vars: McpVarInput[]) {
  return api.put<McpVarView[]>("save_mcp_vars", { serviceId, vars });
}

// ======================== 版本 / 运行（P2） ========================

/** 归档文件（路径必须是包内相对路径） */
export interface McpVersionFileInput {
  path: string;
  content: string;
}

/** 版本视图 */
export interface McpVersionView {
  id: string;
  version_no: number;
  source: string;
  oss_prefix: string | null;
  file_count: number;
  size_bytes: number;
  status: string;
  change_note: string | null;
  is_default: boolean;
  created_at: string;
}

/** 启动结果 */
export interface McpStartView {
  pid: number;
  port: number;
  tool_count: number;
}

/** 日志视图 */
export interface McpLogsView {
  running: boolean;
  pid: number | null;
  lines: string[];
}

/** 版本列表 */
export function listMcpVersions(serviceId: string) {
  return api.get<McpVersionView[]>("list_mcp_versions", { serviceId });
}

/** 归档新版本（标准三文件） */
export function createMcpVersion(
  serviceId: string,
  files: McpVersionFileInput[],
  changeNote?: string | null,
) {
  return api.post<McpVersionView>("create_mcp_version", {
    serviceId,
    files,
    change_note: changeNote ?? null,
  });
}

/** 回滚到指定版本（切换默认版本并停止进程） */
export function rollbackMcpVersion(serviceId: string, versionId: string) {
  return api.post<McpVersionView>("rollback_mcp_version", {
    serviceId,
    versionId,
  });
}

/** 删除版本（默认版本禁止删除） */
export function deleteMcpVersion(versionId: string) {
  return api.delete<null>("delete_mcp_version", { versionId });
}

/** 启动本机 MCP（物化默认版本 + 拉进程） */
export function startMcpService(serviceId: string) {
  return api.post<McpStartView>("start_mcp_service", { serviceId });
}

/** 停止本机 MCP（幂等） */
export function stopMcpService(serviceId: string) {
  return api.post<boolean>("stop_mcp_service", { serviceId });
}

/** 启动日志 */
export function getMcpServiceLogs(serviceId: string) {
  return api.get<McpLogsView>("get_mcp_service_logs", { serviceId });
}

// ======================== 生成器 / 队列（P3） ========================

/** 生成入参 */
export interface McpGenerateInput {
  serviceName: string;
  displayName?: string | null;
  port?: number;
  requirement: string;
  baseVersionId?: string | null;
  model?: string | null;
  traceId?: string | null;
}

/** 入队结果 */
export interface McpGenerateResult {
  taskId: string;
  status: string;
}

/** 生成任务视图 */
export interface McpTaskView {
  taskId: string;
  status: "pending" | "running" | "completed" | "failed";
  stage: string | null;
  progress: number;
  attempts: number;
  error: string | null;
  refId: string | null;
  createdAt: string;
  finishedAt: string | null;
}

/** 入队生成任务（202） */
export function generateMcpService(input: McpGenerateInput) {
  return api.post<McpGenerateResult>("generate_mcp_service", {
    serviceName: input.serviceName,
    displayName: input.displayName ?? "",
    port: input.port ?? 0,
    requirement: input.requirement,
    baseVersionId: input.baseVersionId ?? null,
    model: input.model ?? null,
    traceId: input.traceId ?? null,
  });
}

/** 生成任务列表 */
export function listMcpTasks(params: { status?: string; limit?: number } = {}) {
  const args: Record<string, unknown> = {};
  if (params.status) args.status = params.status;
  if (params.limit) args.limit = params.limit;
  return api.get<McpTaskView[]>(
    "list_mcp_tasks",
    Object.keys(args).length ? args : undefined,
  );
}

/** 按原参数重试 */
export function retryMcpTask(taskId: string) {
  return api.post<McpGenerateResult>("retry_mcp_task", { taskId });
}

/** 删除已结束任务 */
export function deleteMcpTask(taskId: string) {
  return api.delete<null>("delete_mcp_task", { taskId });
}

/** 任务是否已进入终态（终态停止轮询） */
export function isMcpTaskTerminal(status: string): boolean {
  return status === "completed" || status === "failed";
}

// ======================== 展示辅助 ========================

/** 状态 → 中文标签 */
export const MCP_STATUS_LABEL: Record<string, string> = {
  draft: "草稿",
  starting: "启动中",
  online: "在线",
  offline: "离线",
  error: "异常",
};

/** 状态 → Mantine 颜色 */
export const MCP_STATUS_COLOR: Record<string, string> = {
  draft: "gray",
  starting: "blue",
  online: "teal",
  offline: "gray",
  error: "red",
};

/** 传输方式 → 展示名 */
export const MCP_TRANSPORT_LABEL: Record<string, string> = {
  streamable_http: "Streamable HTTP",
  sse: "SSE",
  stdio: "stdio（本机）",
};
