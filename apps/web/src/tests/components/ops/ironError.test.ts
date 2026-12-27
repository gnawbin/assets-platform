/**
 * IronRDP 错误翻译测试（`describeIronError` / `ironErrorSnapshot`）
 *
 * 背景：`@devolutions/iron-remote-desktop` 的 `IronError` 只有
 * `kind()` / `backtrace()` / `rdcleanpathDetails()`，**没有 `message`**
 * （`index.d.ts:191-220`）。旧实现写的是 `err.message ?? String(err)`，
 * 界面上就打成了 `代理连接失败（[object Object]）`。
 *
 * 关注点：
 * 1. 任何 thrown 值都不得渲染出 `[object Object]`（含 WASM 对象、`Object.create(null)`）；
 * 2. `kind()` 7 个枚举值的中文映射，以及 4 / 5 必须带拓扑 B 的可操作说明
 *    （平台 → Devolutions Gateway → 目标，§9.3.3；RDP 已不再是「没接 Gateway」的裸中继）；
 * 3. `rdcleanpathDetails()` 四个字段都要被翻译；
 * 4. 跨 WASM 边界的方法抛异常时不能把组件打崩（全部 try/catch）。
 */

import {
    describeIronError,
    ironErrorSnapshot,
    redactSecrets,
    IRON_ERROR_ACTION,
    IRON_ERROR_KIND,
    type IronRdcCleanPathDetails,
} from '@/components/Ops/ironError';

const OBJ_TEXT = '[object Object]';

/** 造一个与 `IronError` 同形状的对象（`index.d.ts:191-195`） */
function ironError(
    overrides: {
        kind?: () => number;
        backtrace?: () => string;
        rdcleanpathDetails?: () => IronRdcCleanPathDetails | undefined;
    } = {}
) {
    return {
        kind: overrides.kind ?? (() => 5),
        backtrace: overrides.backtrace ?? (() => ''),
        rdcleanpathDetails: overrides.rdcleanpathDetails ?? (() => undefined),
    };
}

describe('describeIronError', () => {
    it('IronError(kind=5) 无 backtrace：给出「代理连接失败」+ Gateway 结论，不出现 [object Object]', () => {
        const text = describeIronError(ironError());
        expect(text).toContain('代理连接失败');
        expect(text).toContain('Devolutions Gateway');
        expect(text).not.toContain(OBJ_TEXT);
        expect(text).not.toContain('（）');
    });

    it('kind 0-6 都有中文映射，未知 kind 回退为「错误码 N」', () => {
        for (const kind of [0, 1, 2, 3, 4, 5, 6]) {
            expect(describeIronError(ironError({ kind: () => kind }))).toContain(IRON_ERROR_KIND[kind]);
        }
        expect(describeIronError(ironError({ kind: () => 9 }))).toContain('错误码 9');
    });

    it('kind=4 带拓扑 B 的 RDCleanPath 说明', () => {
        const text = describeIronError(ironError({ kind: () => 4 }));
        expect(text).toContain('RDCleanPath 代理握手失败');
        expect(text).toContain('拓扑 B');
        // 不再是「裸 TCP 字节桥」那套旧口径：RDP 现在已经接了 Gateway
        expect(text).not.toContain('裸 TCP 字节桥');
    });

    it('kind 4 / 5 的可操作说明都能定位到「网关这一跳」（导出的常量）', () => {
        expect(IRON_ERROR_ACTION[4]).toContain('Devolutions Gateway');
        expect(IRON_ERROR_ACTION[4]).toContain('rdp_auth_token');
        expect(IRON_ERROR_ACTION[5]).toContain('502');
        expect(IRON_ERROR_ACTION[5]).toContain('503');
    });

    it('HTTP 502 / 503 的说明指向「平台 ↔ Gateway」而不是目标机', () => {
        const text502 = describeIronError(
            ironError({ kind: () => 5, rdcleanpathDetails: () => ({ httpStatusCode: 502 }) })
        );
        expect(text502).toContain('代理 HTTP 502（平台连不上 Devolutions Gateway');
        const text503 = describeIronError(
            ironError({ kind: () => 5, rdcleanpathDetails: () => ({ httpStatusCode: 503 }) })
        );
        expect(text503).toContain('代理 HTTP 503（RDP 未配置 Devolutions Gateway');
    });

    it('rdcleanpathDetails 四个字段都被翻译，顺序是 details 在前、根因在后', () => {
        const text = describeIronError(
            ironError({
                kind: () => 4,
                backtrace: () => 'Error: rdcleanpath handshake failed\nCaused by: http status 401',
                rdcleanpathDetails: () => ({
                    httpStatusCode: 401,
                    wsaErrorCode: 10061,
                    tlsAlertCode: 48,
                    errorCode: 16384,
                }),
            })
        );
        expect(text).toContain('代理 HTTP 401（会话票据无效或已过期）');
        expect(text).toContain('WSA 错误码 10061');
        expect(text).toContain('TLS alert 48');
        expect(text).toContain('RDCleanPath 错误码 16384');
        expect(text).toContain('Caused by: http status 401');
        expect(text.indexOf('代理 HTTP 401')).toBeLessThan(text.indexOf('Caused by:'));
    });

    it('未知 HTTP 状态码只报数字，不硬凑说明', () => {
        const text = describeIronError(
            ironError({ kind: () => 5, rdcleanpathDetails: () => ({ httpStatusCode: 599 }) })
        );
        expect(text).toContain('代理 HTTP 599');
        expect(text).not.toContain('代理 HTTP 599（');
    });

    it('backtrace：优先取最后一条 `Caused by:` / `Error:` 行', () => {
        const text = describeIronError(
            ironError({
                kind: () => 5,
                backtrace: () =>
                    [
                        'IronError { kind: ProxyConnect }',
                        '   0: ironrdp_web::session::connect',
                        '   1: wasm_bindgen::__rt::invoke',
                        'Caused by: websocket connect failed: HTTP 401',
                    ].join('\n'),
            })
        );
        expect(text).toContain('Caused by: websocket connect failed: HTTP 401');
        expect(text).not.toContain('wasm_bindgen');
    });

    it('backtrace 根因行超过 200 字会被截断', () => {
        const text = describeIronError(
            ironError({ kind: () => 5, backtrace: () => `Caused by: ${'y'.repeat(500)}` })
        );
        expect(text).toContain(`${'y'.repeat(189)}…`);
    });

    it('IronError 形状但带 message 字段时优先用 message', () => {
        const err = { ...ironError({ kind: () => 5 }), message: 'WebSocket 401' };
        expect(describeIronError(err)).toContain('代理连接失败（WebSocket 401）');
    });

    it('普通 Error / 字符串 / 数字原样给出', () => {
        expect(describeIronError(new Error('CONNECT_TIMEOUT'))).toBe('CONNECT_TIMEOUT');
        expect(describeIronError('boom')).toBe('boom');
        expect(describeIronError(42)).toBe('42');
    });

    it('WASM 方法抛异常时不抛到调用方', () => {
        const text = describeIronError({
            kind: () => {
                throw new Error('wasm gone');
            },
            backtrace: () => 'Error: target unreachable',
            rdcleanpathDetails: () => {
                throw new Error('wasm gone');
            },
        });
        expect(text).toBe('Error: target unreachable');
    });

    it('任何 thrown 值都不产生 [object Object]，也不为空', () => {
        const inputs: unknown[] = [
            null,
            undefined,
            0,
            42,
            true,
            '',
            {},
            { foo: 1 },
            [],
            new Error('boom'),
            new Error(),
            Object.create(null),
            Symbol('x'),
            () => undefined,
        ];
        for (const input of inputs) {
            const text = describeIronError(input);
            expect(text).not.toContain(OBJ_TEXT);
            expect(text.length).toBeGreaterThan(0);
        }
    });

    it('无字段可读的对象回退到统一兜底文案', () => {
        expect(describeIronError(Object.create(null))).toBe('未知错误（未识别到 IronRDP 错误信息）');
    });

    it('backtrace 里的中继票据被脱敏：界面不出现 ticket 明文，路径仍可见', () => {
        const ticket = '8f0c9d1e-aaaa-bbbb-cccc-1234567890ab';
        const text = describeIronError(
            ironError({
                kind: () => 5,
                backtrace: () =>
                    `failed to connect to ws://127.0.0.1:3001/api/ops/desktop/sessions/42/ws?ticket=${ticket} (WebSocket is \`Closed\`)`,
            })
        );
        expect(text).not.toContain(ticket);
        expect(text).toContain('ticket=***');
        expect(text).toContain('/api/ops/desktop/sessions/42/ws');
    });

    it('给了 relayUrl：详情里重复的中继地址折叠成「中继 WS」', () => {
        const relay = 'ws://127.0.0.1:3001/api/ops/desktop/sessions/42/ws?ticket=8f0c9d1e';
        const text = describeIronError(
            ironError({
                kind: () => 5,
                backtrace: () => `failed to connect to ${relay} (WebSocket is \`Closed\`)`,
            }),
            { relayUrl: relay }
        );
        expect(text).toContain('failed to connect to 中继 WS (WebSocket is `Closed`)');
        expect(text).not.toContain('127.0.0.1:3001');
    });

    it('relayUrl 无法解析时原样返回，不抛异常', () => {
        const text = describeIronError(
            ironError({ kind: () => 5, backtrace: () => 'Caused by: websocket connect failed' }),
            { relayUrl: '不是 URL' }
        );
        expect(text).toContain('Caused by: websocket connect failed');
    });

    it('普通 Error 的 message 里带票据同样被脱敏', () => {
        const text = describeIronError(
            new Error('ws://127.0.0.1:3001/api/ops/desktop/sessions/42/ws?ticket=deadbeef')
        );
        expect(text).not.toContain('deadbeef');
        expect(text).toContain('ticket=***');
    });
});

describe('ironErrorSnapshot', () => {
    it('输出 kind / kindText / backtrace（2000 字截断）/ rdcleanpathDetails', () => {
        const snapshot = ironErrorSnapshot({
            kind: () => 5,
            backtrace: () => 'b'.repeat(3000),
            rdcleanpathDetails: () => ({ httpStatusCode: 502 }),
        });
        expect(snapshot.kind).toBe(5);
        expect(snapshot.kindText).toBe('代理连接失败');
        expect(snapshot.rdcleanpathDetails).toEqual({ httpStatusCode: 502 });
        expect(snapshot.backtrace).toHaveLength(2001);
        expect(snapshot.backtrace?.endsWith('…')).toBe(true);
    });

    it('普通 Error 的 snapshot 只有空 kind，不抛异常', () => {
        const snapshot = ironErrorSnapshot(new Error('CONNECT_TIMEOUT'));
        expect(snapshot.kind).toBeUndefined();
        expect(snapshot.kindText).toBeUndefined();
        expect(snapshot.backtrace).toBeUndefined();
        expect(snapshot.rdcleanpathDetails).toBeUndefined();
    });

    it('snapshot 的 backtrace 已脱敏（console.warn 里也不出现票据）', () => {
        const snapshot = ironErrorSnapshot({
            kind: () => 5,
            backtrace: () =>
                'failed to connect to ws://127.0.0.1:3001/api/ops/desktop/sessions/42/ws?ticket=deadbeef (WebSocket is `Closed`)',
        });
        expect(snapshot.backtrace).not.toContain('deadbeef');
        expect(snapshot.backtrace).toContain('ticket=***');
    });
});

describe('redactSecrets', () => {
    it('URL 查询串的 ticket 被脱敏，路径与根因保留', () => {
        expect(
            redactSecrets(
                'failed to connect to ws://127.0.0.1:3001/api/ops/desktop/sessions/42/ws?ticket=8f0c9d1e (WebSocket is `Closed`)'
            )
        ).toBe(
            'failed to connect to ws://127.0.0.1:3001/api/ops/desktop/sessions/42/ws?ticket=*** (WebSocket is `Closed`)'
        );
    });

    it('`&ticket=` 形态（多参数 URL）同样被脱敏', () => {
        expect(redactSecrets('ws://h/p?x=1&ticket=abc123&y=2')).toBe('ws://h/p?x=1&ticket=***&y=2');
    });

    it('Bearer 令牌被脱敏', () => {
        expect(redactSecrets('Authorization: Bearer eyJhbGciOi.abc.def')).toBe(
            'Authorization: Bearer ***'
        );
    });

    it('JSON / `key: value` 形态的 ticket / password 被脱敏', () => {
        expect(redactSecrets('{"ticket":"abc-123","port":3389}')).toBe(
            '{"ticket":"***","port":3389}'
        );
        expect(redactSecrets('login failed password=Secr3t!')).toBe('login failed password=***');
        expect(redactSecrets('secret: topsecret')).toBe('secret: ***');
    });

    it('不含凭据的文本原样返回（幂等）', () => {
        const text = 'Error: target unreachable (HTTP 401); token expired';
        expect(redactSecrets(text)).toBe(text);
        expect(redactSecrets(redactSecrets('ws://h/p?ticket=abc'))).toBe('ws://h/p?ticket=***');
    });

    it('空串 / 无参数直接返回', () => {
        expect(redactSecrets('')).toBe('');
    });
});
