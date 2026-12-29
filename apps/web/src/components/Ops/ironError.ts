/**
 * IronRDP 错误翻译（`@devolutions/iron-remote-desktop` 的 `IronError`）
 *
 * 实机核对 `index.d.ts:191-220`：`IronError` 是 WASM 导出对象，只有三个方法 ——
 * `kind()` / `backtrace()` / `rdcleanpathDetails()`，**没有 `message`**。
 * 早期实现按 `err.message ?? String(err)` 取值，于是界面上出现了
 * `代理连接失败（[object Object]）`。这里按真实形状逐项读取（每项都 try/catch：
 * 跨 WASM 边界可能抛），并保证**任何输入都不会渲染出 `[object Object]`**。
 *
 * 纯函数、零运行时依赖（枚举用数字，避免为首屏引入 WASM 包），可直接 jest 单测。
 */

/** `IronErrorKind`（`index.d.ts:197-205`，用数字避免运行时依赖） */
export const IRON_ERROR_KIND: Record<number, string> = {
    0: '通用错误',
    1: '用户名或密码错误',
    2: '登录失败（账号被拒或无权登录）',
    3: '访问被拒绝',
    4: 'RDCleanPath 代理握手失败',
    5: '代理连接失败',
    6: '协议协商失败（目标可能只接受 NLA / TLS，或不是 RDP 服务）',
};

/**
 * `IronErrorKind` 4 / 5 的可操作说明（拓扑 B：平台 → Devolutions Gateway → 目标，§9.3.3）
 *
 * 平台中继（`desktop_relay::pump_ws`）已经是 RDCleanPath 代理的一跳（连网关 `/jet/rdp`），
 * 所以这两类失败不再意味着「没接 Gateway」，而是「这一跳或下一跳有问题」：
 * 4 = 网关侧握手 / 验签 / 连目标失败，5 = 平台到网关的连接没建起来或平台票据失效。
 * 导出给单测断言文案（避免改文案时把可操作提示改丢）。
 */
export const IRON_ERROR_ACTION: Record<number, string> = {
    4: '平台已按拓扑 B 中继到 Devolutions Gateway，RDCleanPath 握手仍失败：多为网关验签不过（rdp_auth_token 过期、dst_hst 与目标不一致、私钥不是网关的 provisioner 私钥）或网关连不上目标 3389；查网关日志与平台日志',
    5: '平台到 Devolutions Gateway 的连接没建起来：常见是平台票据已被消费或过期（60s 单次有效）、网关未启动 / 端口不可达（平台回 502）、网关未配置（平台回 503）、或目标不可达；先看服务端 warn 日志',
};

/** 平台中继 / RDCleanPath 常见 HTTP 状态码的补充说明（与 §4.2 / §5.3 契约为准） */
const HTTP_STATUS_HINT: Record<number, string> = {
    400: '请求格式不对',
    401: '会话票据无效或已过期',
    403: '无权访问该会话',
    404: '会话或路由不存在',
    409: '票据与会话不匹配',
    502: '平台连不上 Devolutions Gateway（或网关连不上目标）',
    503: 'RDP 未配置 Devolutions Gateway（DESKTOP_GATEWAY_URL / _PROVISIONER_KEY）',
    504: '目标连接超时',
};

/** `RDCleanPathDetails`（`index.d.ts:214-220`，字段全部可缺省） */
export interface IronRdcCleanPathDetails {
    httpStatusCode?: number;
    wsaErrorCode?: number;
    tlsAlertCode?: number;
    errorCode?: number;
}

/** 可能是 `IronError` 的对象形状（字段全可选：调用方也可能抛普通 `Error`） */
interface IronErrorLike {
    kind?: () => number;
    backtrace?: () => string;
    rdcleanpathDetails?: () => IronRdcCleanPathDetails | undefined;
    message?: unknown;
}

/** 诊断快照（只用于 `console.warn` / 单测断言；不含任何凭据） */
export interface IronErrorSnapshot {
    kind?: number;
    kindText?: string;
    backtrace?: string;
    rdcleanpathDetails?: IronRdcCleanPathDetails;
}

/** `describeIronError` 的可选上下文 */
export interface DescribeIronErrorOptions {
    /** 本次连接用的中继 WS 地址；详情里再出现同一地址时折叠成「中继 WS」（抬头已经展示过） */
    relayUrl?: string;
}

/**
 * 凭据脱敏（实施方案 §6.4 / §10.3：票据与口令不落界面、不进日志）
 *
 * `backtrace()` 会把整条中继 URL 原样写进去 —— 形如
 * ``failed to connect to ws://127.0.0.1:3001/api/ops/desktop/sessions/<id>/ws?ticket=<uuid>
 * (WebSocket is `Closed`)``。把 backtrace 上屏并 `console.warn` 之后，这条一次性票据
 * 就同时成了「界面可见 + 日志可见」。所以在唯一读出点（`readBacktrace` /
 * `extractRawText`）统一脱敏：**保留 URL 路径**（排查要看路由），只把参数值换成 `***`。
 */
const SECRET_KEY = 'ticket|token|password|passwd|pwd|secret';

/** `?ticket=…` / `&ticket=…`：URL 查询串（`)` 排除在外，避免吃掉 `(WebSocket is …)` 的括号） */
const QUERY_SECRET = new RegExp(`([?&](?:${SECRET_KEY})=)[^&#\\s"')]+`, 'gi');

/** `Bearer xxxxx.yyyyy` */
const BEARER_SECRET = /(Bearer\s+)[A-Za-z0-9._~+/=-]+/gi;

/** `"ticket":"…"` / `ticket=…` / `ticket: …` 这类非查询串形态（含 JSON 快照） */
const KV_SECRET = new RegExp(`(["']?(?:${SECRET_KEY})["']?\\s*[:=]\\s*["']?)[^"'\\s,;&})\\]]+`, 'gi');

/** 把文本里的票据 / 口令 / Bearer 令牌一律换成 `***`（幂等，可反复调用） */
export function redactSecrets(text: string): string {
    if (!text) return text;
    return text
        .replace(QUERY_SECRET, '$1***')
        .replace(BEARER_SECRET, '$1***')
        .replace(KV_SECRET, '$1***');
}

/**
 * 把详情里与抬头重复的中继地址折叠成「中继 WS」
 *
 * 抬头的形态是 `中继 ws://host/api/ops/desktop/sessions/<id>/ws`（票据已被
 * `displayEndpoint` 去掉），而 `backtrace()` 里又带着同一地址的完整 URL。
 * 折叠后详情只剩根因（如 `(WebSocket is \`Closed\`)`），不再重复一长串 URL。
 */
function foldRelayUrl(text: string, relayUrl: string | undefined): string {
    if (!relayUrl || !text) return text;
    let endpoint: string;
    try {
        const url = new URL(relayUrl);
        endpoint = `${url.protocol}//${url.host}${url.pathname}`;
    } catch {
        return text;
    }
    const escaped = endpoint.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
    return text.replace(new RegExp(`${escaped}(?:\\?[^\\s"')]*)?`, 'gi'), '中继 WS');
}

/** 界面上正文最多保留的字符数（`backtrace()` 可能很长，只留根因那一行） */
const MAX_DETAIL_CHARS = 200;

/** `console.warn` 里的 backtrace 上限 */
const MAX_BACKTRACE_CHARS = 2000;

function truncate(text: string, max = MAX_DETAIL_CHARS): string {
    return text.length > max ? `${text.slice(0, max)}…` : text;
}

/** 安全读取 `kind()`（非 IronError / 方法抛 → `undefined`） */
function readKind(err: unknown): number | undefined {
    const candidate = err as IronErrorLike | null | undefined;
    try {
        const kind = candidate && typeof candidate.kind === 'function' ? candidate.kind() : undefined;
        return typeof kind === 'number' && Number.isFinite(kind) ? kind : undefined;
    } catch {
        return undefined;
    }
}

/** 安全读取 `backtrace()`（空串 / 非字符串 → `undefined`；**返回值已脱敏**） */
function readBacktrace(err: unknown): string | undefined {
    const candidate = err as IronErrorLike | null | undefined;
    try {
        const backtrace =
            candidate && typeof candidate.backtrace === 'function' ? candidate.backtrace() : undefined;
        return typeof backtrace === 'string' && backtrace.trim()
            ? redactSecrets(backtrace.trim())
            : undefined;
    } catch {
        return undefined;
    }
}

/** 安全读取 `rdcleanpathDetails()`（`undefined` / 非对象 → `undefined`） */
function readRdcDetails(err: unknown): IronRdcCleanPathDetails | undefined {
    const candidate = err as IronErrorLike | null | undefined;
    try {
        const details =
            candidate && typeof candidate.rdcleanpathDetails === 'function'
                ? candidate.rdcleanpathDetails()
                : undefined;
        return details && typeof details === 'object' ? details : undefined;
    } catch {
        return undefined;
    }
}

/**
 * 从 `backtrace()`（Rust 侧回溯文本）里挑一行根因
 *
 * 优先 `Error:` / `Caused by:` 开头的行（取最后一条，通常才是真正的原因），
 * 否则取最后一行非空文本。只是启发式：读不到就回退空串。
 */
function rootCauseLine(backtrace: string): string {
    const lines = backtrace
        .split(/\r?\n/)
        .map((line) => line.trim())
        .filter(Boolean);
    if (lines.length === 0) return '';
    const causedBy = [...lines].reverse().find((line) => /^(?:Error|Caused by)\s*:/i.test(line));
    return truncate(causedBy ?? lines[lines.length - 1]);
}

/**
 * 任意 thrown 值的兜底文本化：保证不会出现 `[object Object]`
 *
 * ⚠️ 不截断、不脱敏 —— 交给 `extractRawText` 统一做（先脱敏再截断，
 * 否则截断点落在票据中间会留下半截可用的票据）。
 */
function stringifyUnknown(err: unknown): string {
    if (err === null || err === undefined) return '';
    if (typeof err === 'number' || typeof err === 'boolean' || typeof err === 'bigint') {
        return String(err);
    }
    try {
        const json = JSON.stringify(err);
        if (json && json !== '{}' && json !== '[]' && json !== 'null') return json;
    } catch {
        // 循环引用 / BigInt 等：继续兜底
    }
    try {
        const text = String(err);
        if (text && text !== '[object Object]') return text;
    } catch {
        // toString 抛：放弃，交给调用方的兜底文案
    }
    return '';
}

/**
 * 取「一句话根因」：`Error.message` → 字符串本身 → `backtrace()` 的根因行 → 兜底序列化
 *
 * 顺序固定为「**先脱敏 → 再截断**」：任何来源的文本都可能带 `?ticket=<uuid>`。
 */
function extractRawText(err: unknown): string {
    const clean = (text: string) => truncate(redactSecrets(text));
    if (typeof err === 'string') return clean(err.trim());
    if (err instanceof Error) {
        const message = typeof err.message === 'string' ? err.message.trim() : '';
        return clean(message || err.name || 'Error');
    }
    const candidate = err as IronErrorLike | null | undefined;
    if (candidate && typeof candidate.message === 'string' && candidate.message.trim()) {
        return clean(candidate.message.trim());
    }
    const backtrace = readBacktrace(err);
    if (backtrace) return rootCauseLine(backtrace);
    return clean(stringifyUnknown(err));
}

/** `rdcleanpathDetails()` → 中文片段（没有可取字段时返回空串） */
function describeRdcDetails(details: IronRdcCleanPathDetails | undefined): string {
    if (!details) return '';
    const parts: string[] = [];
    if (typeof details.httpStatusCode === 'number') {
        const hint = HTTP_STATUS_HINT[details.httpStatusCode];
        parts.push(`代理 HTTP ${details.httpStatusCode}${hint ? `（${hint}）` : ''}`);
    }
    if (typeof details.wsaErrorCode === 'number') parts.push(`WSA 错误码 ${details.wsaErrorCode}`);
    if (typeof details.tlsAlertCode === 'number') parts.push(`TLS alert ${details.tlsAlertCode}`);
    if (typeof details.errorCode === 'number') parts.push(`RDCleanPath 错误码 ${details.errorCode}`);
    return parts.join('，');
}

/** 诊断快照：给 `console.warn` 用（`backtrace` 截断到 2000 字） */
export function ironErrorSnapshot(err: unknown): IronErrorSnapshot {
    const kind = readKind(err);
    const backtrace = readBacktrace(err);
    return {
        kind,
        kindText: kind === undefined ? undefined : (IRON_ERROR_KIND[kind] ?? `错误码 ${kind}`),
        backtrace: backtrace ? truncate(backtrace, MAX_BACKTRACE_CHARS) : undefined,
        rdcleanpathDetails: readRdcDetails(err),
    };
}

/**
 * `IronError` / 普通 `Error` / 任意 thrown 值 → 一句可直接上屏的中文
 *
 * 形态：`<kind 中文>（<RDCleanPath 细节>；<根因一句话>）。<可操作说明>`
 * 任何分支都不会产出 `[object Object]`（兜底为「未知错误（未识别到 IronRDP 错误信息）」）。
 * 票据 / 口令已在读出点脱敏；给了 `relayUrl` 时，详情里重复出现的中继地址会折叠成「中继 WS」。
 */
export function describeIronError(err: unknown, options?: DescribeIronErrorOptions): string {
    const snapshot = ironErrorSnapshot(err);
    const detail = [
        describeRdcDetails(snapshot.rdcleanpathDetails),
        foldRelayUrl(extractRawText(err), options?.relayUrl),
    ]
        .filter(Boolean)
        .join('；');

    const head = snapshot.kindText
        ? detail
            ? `${snapshot.kindText}（${detail}）`
            : snapshot.kindText
        : detail;

    const action = snapshot.kind === undefined ? '' : (IRON_ERROR_ACTION[snapshot.kind] ?? '');

    if (head && action) return `${head}。${action}`;
    return head || action || '未知错误（未识别到 IronRDP 错误信息）';
}
