/**
 * 运维终端（SFTP 文件）API Service
 *
 * 服务方法名即 httpAdapter 的命令名（`COMMAND_ROUTE_MAP` 已登记），
 * HTTP 模式下映射到 `/api/ops/ssh/targets/{id}/files**`。
 *
 * 两个例外（**不走** adapter）：
 * - `uploadSftpFile`：需要 `xhr.upload.onprogress`，用 XHR 直传（对齐 `uploadService.ts`）；
 * - `downloadSftpFile`：先换一次性票据，再由浏览器 `<a download>` 原生流式下载
 *   （带不了 Bearer，因此票据进 URL，60s 单次有效）。
 */

import { api } from '@/utils/api';
import { getApiBase, getApiOrigin } from '@/utils/apiBase';
import { getAuthToken } from '@/utils/authToken';
import { refreshAccessToken } from '@/utils/adapters/httpAdapter';

// ======================== 类型定义 ========================

/** 文件 / 目录条目 */
export interface SftpEntryView {
    name: string;
    path: string;
    kind: 'file' | 'dir' | 'symlink' | 'other' | string;
    size: number;
    mode: number | null;
    mode_text: string | null;
    uid: number | null;
    gid: number | null;
    owner: string | null;
    group: string | null;
    modified_ms: number | null;
    is_dir: boolean;
    is_symlink: boolean;
}

/** 远端文件系统容量 */
export interface SftpFsView {
    total_bytes: number;
    used_bytes: number;
    available_bytes: number;
}

/** 目录列表结果 */
export interface SftpListResult {
    path: string;
    parent: string | null;
    entries: SftpEntryView[];
    truncated: boolean;
    fs: SftpFsView | null;
    warnings: string[];
}

/** 删除失败的条目 */
export interface SftpDeleteFailure {
    path: string;
    message: string;
}

/** 批量删除结果 */
export interface SftpDeleteResult {
    deleted: string[];
    failed: SftpDeleteFailure[];
}

/** 上传结果 */
export interface SftpUploadResult {
    path: string;
    bytes: number;
    overwritten: boolean;
    op_id: string;
}

/** 下载票据 */
export interface SftpDownloadTicket {
    ticket: string;
    expires_in: number;
    path: string;
    download_url: string;
}

/** 文件操作审计行 */
export interface SftpFileOpView {
    id: string;
    target_id: string;
    target_name: string | null;
    op: string;
    path: string;
    new_path: string | null;
    bytes: number;
    state: string;
    error: string | null;
    client_ip: string | null;
    started_at: string | null;
    ended_at: string | null;
}

// ======================== 查询 ========================

/** 列目录（`path` 为空时取登录用户家目录） */
export function getSftpFiles(
    id: string,
    path?: string | null,
    showHidden?: boolean,
    limit?: number,
): Promise<SftpListResult> {
    return api.get<SftpListResult>('get_sftp_files', {
        id,
        path: path ?? undefined,
        showHidden: showHidden ?? undefined,
        limit: limit ?? undefined,
    });
}

/** 单条属性（`follow` 缺省 true） */
export function getSftpFileStat(
    id: string,
    path: string,
    follow?: boolean,
): Promise<SftpEntryView> {
    return api.get<SftpEntryView>('get_sftp_file_stat', {
        id,
        path,
        follow: follow ?? undefined,
    });
}

/** 文件操作审计（`targetId` 为空表示全部主机） */
export function getSftpFileOps(targetId?: string | null, limit?: number): Promise<SftpFileOpView[]> {
    return api.get<SftpFileOpView[]>('get_sftp_file_ops', {
        targetId: targetId ?? undefined,
        limit: limit ?? undefined,
    });
}

// ======================== 写操作 ========================

/** 新建目录 */
export function createSftpDir(id: string, parent: string, name: string): Promise<SftpEntryView> {
    return api.post<SftpEntryView>('create_sftp_dir', { id, parent, name });
}

/** 重命名（同目录改名） */
export function renameSftpFile(id: string, path: string, newName: string): Promise<SftpEntryView> {
    return api.post<SftpEntryView>('rename_sftp_file', { id, path, new_name: newName });
}

/** 批量删除（单文件 / 空目录） */
export function deleteSftpFiles(
    id: string,
    paths: string[],
    allowDir = false,
): Promise<SftpDeleteResult> {
    return api.post<SftpDeleteResult>('delete_sftp_files', { id, paths, allow_dir: allowDir });
}

// ======================== 下载（票据 + 原生下载） ========================

/** 换一次性下载票据 */
export function createSftpDownloadTicket(id: string, path: string): Promise<SftpDownloadTicket> {
    return api.post<SftpDownloadTicket>('create_sftp_download_ticket', { id, path });
}

/**
 * 拼装下载地址（票据走查询串，绝不把 JWT 放 URL）
 *
 * `getApiOrigin()` 在未配置服务端时返回 `null`，此时回落到当前页面 origin。
 */
export function buildSftpDownloadUrl(downloadUrl: string): string {
    const origin = getApiOrigin() ?? window.location.origin;
    const suffix = downloadUrl.startsWith('/') ? downloadUrl : `/${downloadUrl}`;
    return `${origin}${suffix}`;
}

/**
 * 下载文件：换票据 → 隐藏 `<a download>` 触发浏览器流式下载
 *
 * 大文件由浏览器直接写盘，不经过 JS 内存；服务端以
 * `Content-Disposition: attachment` 指定文件名。
 */
export async function downloadSftpFile(id: string, path: string): Promise<void> {
    const ticket = await createSftpDownloadTicket(id, path);
    const anchor = document.createElement('a');
    anchor.href = buildSftpDownloadUrl(ticket.download_url);
    anchor.rel = 'noopener';
    anchor.download = '';
    document.body.appendChild(anchor);
    anchor.click();
    anchor.remove();
}

// ======================== 上传（XHR：进度 / 取消） ========================

/**
 * 上传基址（与 `uploadService.resolveBase` 同口径）
 *
 * `getApiBase()` 在 SSR / 未知宿主下返回 `null`，直接拼串会得到 `null/ops/...`，
 * 因此这里显式给出可操作错误。
 */
function resolveUploadBase(): string {
    const base = getApiBase();
    if (!base) {
        throw new Error(
            '未配置服务器地址：请到「系统配置 → 服务端连接」填写后端地址'
                + '（或在构建时设置 NEXT_PUBLIC_API_BASE_URL）',
        );
    }
    return base;
}

/** 上传句柄：`promise` 完成即上传成功，`abort()` 中断（服务端会清理临时文件） */
export interface SftpUploadHandle {
    promise: Promise<SftpUploadResult>;
    abort: () => void;
}

/** 上传选项 */
export interface SftpUploadOptions {
    /** 是否覆盖同名文件（缺省 false → 409） */
    overwrite?: boolean;
    /** 进度回调（0-100；浏览器只上报「已发送」，不代表远端已落盘） */
    onProgress?: (percent: number) => void;
}

/**
 * 上传单个文件（原始字节流 body）
 *
 * - 必须用 XHR：`fetch` 没有上传进度事件；
 * - `abort()` 会中断请求，服务端读到流中断后清理 `.sftptmp-*` 临时文件；
 * - 401 由调用方先调用 {@link renewSftpAuthToken} 续期后重试（XHR 无法内联重放 body）。
 */
export function uploadSftpFile(
    id: string,
    path: string,
    file: File | Blob,
    options: SftpUploadOptions = {},
): SftpUploadHandle {
    const query = new URLSearchParams({ path });
    if (options.overwrite) {
        query.set('overwrite', 'true');
    }

    const xhr = new XMLHttpRequest();
    const promise = new Promise<SftpUploadResult>((resolve, reject) => {
        // 基址解析失败也要走 reject（调用方只挂了 .catch），不能同步抛
        let base: string;
        try {
            base = resolveUploadBase();
        } catch (err) {
            reject(err instanceof Error ? err : new Error(String(err)));
            return;
        }
        const url = `${base}/ops/ssh/targets/${encodeURIComponent(id)}/files/upload?${query.toString()}`;
        xhr.open('POST', url, true);
        xhr.setRequestHeader('Content-Type', 'application/octet-stream');
        const token = getAuthToken();
        if (token) {
            xhr.setRequestHeader('Authorization', `Bearer ${token}`);
        }
        xhr.upload.onprogress = (event) => {
            if (!options.onProgress) return;
            if (event.lengthComputable && event.total > 0) {
                options.onProgress(Math.floor((event.loaded / event.total) * 100));
            } else {
                options.onProgress(0);
            }
        };
        xhr.onerror = () => reject(new Error('上传失败：网络错误'));
        xhr.onabort = () => reject(new Error('上传已取消'));
        xhr.onload = () => {
            let parsed: { message?: string; data?: SftpUploadResult } | null = null;
            try {
                parsed = xhr.responseText ? JSON.parse(xhr.responseText) : null;
            } catch {
                parsed = null;
            }
            if (xhr.status >= 200 && xhr.status < 300 && parsed?.data) {
                options.onProgress?.(100);
                resolve(parsed.data);
                return;
            }
            const message = parsed?.message || `HTTP ${xhr.status}`;
            reject(new Error(`上传失败：${message}`));
        };
        xhr.send(file);
    });

    return {
        promise,
        abort: () => xhr.abort(),
    };
}

/** 续期访问令牌（XHR 上传遇 401 时，页面续期后可重试一次） */
export async function renewSftpAuthToken(): Promise<string | null> {
    return refreshAccessToken();
}
