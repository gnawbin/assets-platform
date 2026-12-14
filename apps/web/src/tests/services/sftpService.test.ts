/**
 * sftpService ↔ 后端路由契约测试（运维终端 SFTP）
 *
 * 断言四件事：
 * 1. 8 个命令都在 `COMMAND_ROUTE_MAP` 中登记，且方法 / 路径与
 *    `crates/api/src/sftp_routes.rs`（方案 §7.1）逐字一致；
 * 2. 请求体键名保持后端 serde 的 snake_case（`new_name` / `allow_dir`），避免 400；
 * 3. 下载地址只把**一次性票据**放查询串（JWT 绝不进 URL）；
 * 4. 上传地址 / 请求头与后端 `SftpUploadQuery` 对齐（path / overwrite）。
 */

import { COMMAND_ROUTE_MAP } from '@/utils/adapters/httpAdapter';
import {
    buildSftpDownloadUrl,
    createSftpDir,
    createSftpDownloadTicket,
    deleteSftpFiles,
    getSftpFileOps,
    getSftpFiles,
    getSftpFileStat,
    renameSftpFile,
    uploadSftpFile,
} from '@/services/sftpService';

const API_BASE = 'http://test.local/api';
const API_ORIGIN = 'http://test.local';

/** 构造成功的 `ApiResponse<T>` 响应 */
function okResponse(data: unknown): Response {
    return {
        ok: true,
        status: 200,
        statusText: 'OK',
        json: jest.fn().mockResolvedValue({ code: 0, message: 'ok', data }),
        text: jest.fn().mockResolvedValue(''),
    } as unknown as Response;
}

/** 取第 n 次 fetch 调用的 (url, init) */
function callAt(index = 0): [string, RequestInit] {
    const calls = (global.fetch as jest.Mock).mock.calls;
    return [calls[index][0], calls[index][1] as RequestInit];
}

type ApiWindow = Window & { __API_BASE__?: unknown };

describe('sftpService 与 COMMAND_ROUTE_MAP 契约', () => {
    beforeEach(() => {
        (window as ApiWindow).__API_BASE__ = API_ORIGIN;
        localStorage.clear();
        (global.fetch as jest.Mock) = jest.fn().mockResolvedValue(okResponse({}));
    });

    it('8 个命令均已登记，且与后端路由逐字一致', () => {
        expect(COMMAND_ROUTE_MAP.get_sftp_files).toEqual({
            method: 'GET',
            path: '/api/ops/ssh/targets/{id}/files',
        });
        expect(COMMAND_ROUTE_MAP.get_sftp_file_stat).toEqual({
            method: 'GET',
            path: '/api/ops/ssh/targets/{id}/files/stat',
        });
        expect(COMMAND_ROUTE_MAP.create_sftp_dir).toEqual({
            method: 'POST',
            path: '/api/ops/ssh/targets/{id}/files/dirs',
        });
        expect(COMMAND_ROUTE_MAP.rename_sftp_file).toEqual({
            method: 'POST',
            path: '/api/ops/ssh/targets/{id}/files/rename',
        });
        expect(COMMAND_ROUTE_MAP.delete_sftp_files).toEqual({
            method: 'POST',
            path: '/api/ops/ssh/targets/{id}/files/delete',
        });
        expect(COMMAND_ROUTE_MAP.upload_sftp_file).toEqual({
            method: 'POST',
            path: '/api/ops/ssh/targets/{id}/files/upload',
        });
        expect(COMMAND_ROUTE_MAP.create_sftp_download_ticket).toEqual({
            method: 'POST',
            path: '/api/ops/ssh/targets/{id}/files/download-ticket',
        });
        expect(COMMAND_ROUTE_MAP.get_sftp_file_ops).toEqual({
            method: 'GET',
            path: '/api/ops/ssh/file-ops',
        });
    });

    it('列目录：GET + path / showHidden / limit 走查询串', async () => {
        await getSftpFiles('t-1', '/opt/app', true, 200);

        const [url, init] = callAt();
        expect(init.method).toBe('GET');
        expect(url).toContain(`${API_BASE}/ops/ssh/targets/t-1/files?`);
        expect(url).toContain('path=%2Fopt%2Fapp');
        expect(url).toContain('showHidden=true');
        expect(url).toContain('limit=200');
    });

    it('单条属性：GET + path / follow', async () => {
        await getSftpFileStat('t-1', '/opt/app/a.txt', false);

        const [url, init] = callAt();
        expect(init.method).toBe('GET');
        expect(url).toContain(`${API_BASE}/ops/ssh/targets/t-1/files/stat?`);
        expect(url).toContain('path=%2Fopt%2Fapp%2Fa.txt');
        expect(url).toContain('follow=false');
    });

    it('新建目录：POST + parent / name', async () => {
        await createSftpDir('t-1', '/opt/app', 'logs');

        const [url, init] = callAt();
        expect(url).toBe(`${API_BASE}/ops/ssh/targets/t-1/files/dirs`);
        expect(init.method).toBe('POST');
        expect(JSON.parse(String(init.body))).toEqual({ parent: '/opt/app', name: 'logs' });
    });

    it('重命名：POST + path / new_name（snake_case）', async () => {
        await renameSftpFile('t-1', '/opt/app/a.txt', 'b.txt');

        const [url, init] = callAt();
        expect(url).toBe(`${API_BASE}/ops/ssh/targets/t-1/files/rename`);
        expect(init.method).toBe('POST');
        expect(JSON.parse(String(init.body))).toEqual({
            path: '/opt/app/a.txt',
            new_name: 'b.txt',
        });
    });

    it('删除：POST + paths / allow_dir（adapter 的 DELETE 不带 body）', async () => {
        await deleteSftpFiles('t-1', ['/opt/app/a.txt', '/opt/app/b.txt'], true);

        const [url, init] = callAt();
        expect(url).toBe(`${API_BASE}/ops/ssh/targets/t-1/files/delete`);
        expect(init.method).toBe('POST');
        expect(JSON.parse(String(init.body))).toEqual({
            paths: ['/opt/app/a.txt', '/opt/app/b.txt'],
            allow_dir: true,
        });
    });

    it('下载票据：POST + path', async () => {
        await createSftpDownloadTicket('t-1', '/opt/app/a.txt');

        const [url, init] = callAt();
        expect(url).toBe(`${API_BASE}/ops/ssh/targets/t-1/files/download-ticket`);
        expect(init.method).toBe('POST');
        expect(JSON.parse(String(init.body))).toEqual({ path: '/opt/app/a.txt' });
    });

    it('操作记录：GET + targetId / limit', async () => {
        await getSftpFileOps('t-1', 50);

        const [url, init] = callAt();
        expect(init.method).toBe('GET');
        expect(url).toContain(`${API_BASE}/ops/ssh/file-ops?`);
        expect(url).toContain('targetId=t-1');
        expect(url).toContain('limit=50');
    });

    it('下载地址：票据进查询串，不带 Authorization', () => {
        const url = buildSftpDownloadUrl('/api/ops/ssh/targets/1/files/download?ticket=abc');
        expect(url).toBe(`${API_ORIGIN}/api/ops/ssh/targets/1/files/download?ticket=abc`);
        expect(url).not.toContain('Bearer');
    });
});

describe('sftpService.uploadSftpFile（XHR 直传）', () => {
    class FakeXhr {
        static last: FakeXhr | null = null;

        method = '';
        url = '';
        headers: Record<string, string> = {};
        body: unknown = null;
        status = 200;
        responseText = '';

        upload: { onprogress: ((event: ProgressEvent) => void) | null } = { onprogress: null };
        onload: (() => void) | null = null;
        onerror: (() => void) | null = null;
        onabort: (() => void) | null = null;

        constructor() {
            FakeXhr.last = this;
        }

        open(method: string, url: string) {
            this.method = method;
            this.url = url;
        }

        setRequestHeader(name: string, value: string) {
            this.headers[name] = value;
        }

        send(body: unknown) {
            this.body = body;
        }

        abort() {
            this.onabort?.();
        }

        /** 模拟服务器成功返回 */
        succeed(data: unknown) {
            this.status = 200;
            this.responseText = JSON.stringify({ code: 0, message: 'ok', data });
            this.onload?.();
        }
    }

    beforeEach(() => {
        (window as ApiWindow).__API_BASE__ = API_ORIGIN;
        localStorage.clear();
        FakeXhr.last = null;
        (global as unknown as { XMLHttpRequest: unknown }).XMLHttpRequest = FakeXhr;
    });

    it('上传地址带上 path / overwrite，并设置 Bearer 与 octet-stream', () => {
        localStorage.setItem('auth_token', 'token-abc');
        const handle = uploadSftpFile('t-1', '/opt/app/a.bin', new Blob(['x']), {
            overwrite: true,
        });

        const xhr = FakeXhr.last as FakeXhr;
        expect(xhr.method).toBe('POST');
        expect(xhr.url).toBe(
            `${API_BASE}/ops/ssh/targets/t-1/files/upload?path=%2Fopt%2Fapp%2Fa.bin&overwrite=true`,
        );
        expect(xhr.headers['Content-Type']).toBe('application/octet-stream');
        expect(xhr.headers.Authorization).toBe('Bearer token-abc');
        expect(handle.abort).toBeInstanceOf(Function);
    });

    it('成功时 resolve 上传结果，进度回调收到 100', async () => {
        const percents: number[] = [];
        const handle = uploadSftpFile('t-1', '/opt/app/a.bin', new Blob(['x']), {
            onProgress: (percent) => percents.push(percent),
        });

        const xhr = FakeXhr.last as FakeXhr;
        xhr.succeed({ path: '/opt/app/a.bin', bytes: 1, overwritten: false, op_id: '9' });

        await expect(handle.promise).resolves.toEqual({
            path: '/opt/app/a.bin',
            bytes: 1,
            overwritten: false,
            op_id: '9',
        });
        expect(percents).toContain(100);
    });

    it('失败时抛出后端消息', async () => {
        const handle = uploadSftpFile('t-1', '/opt/app/a.bin', new Blob(['x']));

        const xhr = FakeXhr.last as FakeXhr;
        xhr.status = 409;
        xhr.responseText = JSON.stringify({
            code: 409,
            message: '「a.bin」已存在，请确认是否覆盖',
        });
        xhr.onload?.();

        await expect(handle.promise).rejects.toThrow('已存在');
    });
});
