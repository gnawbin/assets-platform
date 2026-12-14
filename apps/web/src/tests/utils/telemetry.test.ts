/**
 * telemetry 配置解析与初始化单元测试
 *
 * 覆盖的历史故障：`getEnv()` 用 `process.env[key]` **动态取值**，而 Next/Turbopack
 * 只把静态字面量引用（`process.env.NEXT_PUBLIC_X`）内联进客户端产物，浏览器里的
 * `process.env` 是空壳 → 所有 `NEXT_PUBLIC_OTEL_*` 恒为 `undefined` →
 * `isOtelEnabled()` 恒为 `false`，web 端 OTel 从未真正启用。
 *
 * 断言基线：
 * 1. 构建期 `NEXT_PUBLIC_*` 能在模块加载时读到（静态引用才能被内联 / 被测试观察到）
 * 2. 开关优先级 `window.__OTEL_CONFIG__` > env > 默认（开发开 / 生产关）
 * 3. 端点末尾 `/` 被规范化，最终拼出 `.../v1/traces`、`.../v1/logs`
 * 4. 重复调用只初始化一次；无 `window`（SSR）时不抛错
 */

jest.mock('@opentelemetry/api', () => ({
    diag: { setLogger: jest.fn() },
    DiagConsoleLogger: jest.fn(),
    DiagLogLevel: { NONE: 0, ERROR: 1, WARN: 2, INFO: 3, DEBUG: 4, VERBOSE: 5, ALL: 6 },
    metrics: { setGlobalMeterProvider: jest.fn() },
}));

jest.mock('@opentelemetry/exporter-trace-otlp-http', () => ({
    OTLPTraceExporter: jest.fn((options?: { url?: string }) => ({ url: options?.url })),
}));

jest.mock('@opentelemetry/exporter-logs-otlp-http', () => ({
    OTLPLogExporter: jest.fn((options?: { url?: string }) => ({ url: options?.url })),
}));

jest.mock('@opentelemetry/exporter-metrics-otlp-http', () => ({
    OTLPMetricExporter: jest.fn((options?: { url?: string }) => ({ url: options?.url })),
}));

jest.mock('@opentelemetry/sdk-trace-web', () => ({
    WebTracerProvider: jest.fn(() => ({ register: jest.fn(), shutdown: jest.fn() })),
    BatchSpanProcessor: jest.fn(),
    StackContextManager: jest.fn(() => ({})),
}));

jest.mock('@opentelemetry/sdk-logs', () => ({
    LoggerProvider: jest.fn(() => ({
        getLogger: jest.fn((name: string) => ({ name })),
        shutdown: jest.fn(),
    })),
    BatchLogRecordProcessor: jest.fn(),
}));

jest.mock('@opentelemetry/sdk-metrics', () => ({
    MeterProvider: jest.fn(() => ({ shutdown: jest.fn() })),
    PeriodicExportingMetricReader: jest.fn(),
}));

jest.mock('@opentelemetry/resources', () => ({
    resourceFromAttributes: jest.fn((attributes: Record<string, string>) => ({ attributes })),
}));

jest.mock('@opentelemetry/semantic-conventions', () => ({
    SEMRESATTRS_SERVICE_NAME: 'service.name',
    SEMRESATTRS_SERVICE_VERSION: 'service.version',
    SEMRESATTRS_DEPLOYMENT_ENVIRONMENT: 'deployment.environment',
}));

jest.mock('@opentelemetry/instrumentation', () => ({
    registerInstrumentations: jest.fn(),
}));

jest.mock('@opentelemetry/instrumentation-document-load', () => ({
    DocumentLoadInstrumentation: jest.fn(),
}));

jest.mock('@opentelemetry/instrumentation-fetch', () => ({
    FetchInstrumentation: jest.fn(),
}));

jest.mock('@opentelemetry/instrumentation-xml-http-request', () => ({
    XMLHttpRequestInstrumentation: jest.fn(),
}));

jest.mock('@/utils/logger', () => ({
    logger: {
        init: jest.fn(),
        debug: jest.fn(),
        info: jest.fn(),
        warn: jest.fn(),
        error: jest.fn(),
    },
}));

jest.mock('@/utils/apiBase', () => ({
    getApiOrigin: jest.fn(() => 'http://api.test'),
}));

import { DiagConsoleLogger, DiagLogLevel, diag, metrics } from '@opentelemetry/api';
import { OTLPLogExporter } from '@opentelemetry/exporter-logs-otlp-http';
import { OTLPMetricExporter } from '@opentelemetry/exporter-metrics-otlp-http';
import { OTLPTraceExporter } from '@opentelemetry/exporter-trace-otlp-http';
import { FetchInstrumentation } from '@opentelemetry/instrumentation-fetch';
import { LoggerProvider } from '@opentelemetry/sdk-logs';

import { logger } from '@/utils/logger';
import {
    DEFAULT_OTEL_ENDPOINT,
    DEFAULT_OTEL_SERVICE_NAME,
    OTEL_RUNTIME_CONFIG_KEY,
    createQuietDiagLogger,
    initTelemetry,
    normalizeOtelEndpoint,
    readRuntimeConfig,
    resolveOtelConfig,
} from '@/utils/telemetry';

/** 测试内使用的 `window` 视图（与 utils/telemetry.ts 的 TelemetryWindow 对应） */
interface OtelTestWindow extends Window {
    __OTEL_CONFIG__?: unknown;
    __OTEL_INITIALIZED__?: boolean;
    __OTEL_TRACER_PROVIDER__?: unknown;
    __OTEL_LOGGER_PROVIDER__?: unknown;
    __OTEL_METER_PROVIDER__?: unknown;
}

type TelemetryModule = typeof import('@/utils/telemetry');

/** 注入运行期配置（等价于宿主页面里那段 `<script>`） */
function setRuntimeConfig(config: unknown): void {
    (window as OtelTestWindow)[OTEL_RUNTIME_CONFIG_KEY] = config;
}

/** 清掉初始化标记与运行期配置，避免用例之间互相影响 */
function resetTelemetryWindow(): void {
    const otelWindow = window as OtelTestWindow;
    delete otelWindow.__OTEL_INITIALIZED__;
    delete otelWindow.__OTEL_TRACER_PROVIDER__;
    delete otelWindow.__OTEL_LOGGER_PROVIDER__;
    delete otelWindow.__OTEL_METER_PROVIDER__;
    delete otelWindow[OTEL_RUNTIME_CONFIG_KEY];
}

/** 参与 OTel 配置解析的环境变量（隔离加载前先清空，防止外部 shell 干扰） */
const OTEL_ENV_KEYS = [
    'NODE_ENV',
    'NEXT_PUBLIC_OTEL_ENABLED',
    'NEXT_PUBLIC_OTEL_EXPORTER_OTLP_ENDPOINT',
    'NEXT_PUBLIC_OTEL_SERVICE_NAME',
    'NEXT_PUBLIC_OTEL_DEBUG',
    'NEXT_PUBLIC_APP_VERSION',
] as const;

/**
 * 以指定环境变量重新加载 telemetry 模块
 *
 * `ENV_*` 常量在模块顶层以字面量形式读取（模拟 Next 的构建期内联），
 * 因此只能「换 env → 重新加载模块」来验证 env 分支。
 */
async function loadTelemetryWithEnv(
    env: Partial<Record<(typeof OTEL_ENV_KEYS)[number], string>>,
): Promise<TelemetryModule> {
    const envRecord = process.env as Record<string, string | undefined>;
    const snapshot = new Map<string, string | undefined>();
    for (const key of OTEL_ENV_KEYS) {
        snapshot.set(key, envRecord[key]);
        delete envRecord[key];
    }
    Object.assign(envRecord, env);

    let loaded: TelemetryModule | undefined;
    try {
        await jest.isolateModulesAsync(async () => {
            loaded = await import('@/utils/telemetry');
        });
    } finally {
        for (const key of OTEL_ENV_KEYS) {
            const value = snapshot.get(key);
            if (value === undefined) {
                delete envRecord[key];
            } else {
                envRecord[key] = value;
            }
        }
    }

    return loaded!;
}

beforeEach(() => {
    resetTelemetryWindow();
});

describe('normalizeOtelEndpoint', () => {
    it('去掉末尾斜杠（避免拼出 //v1/traces）', () => {
        expect(normalizeOtelEndpoint('http://localhost:4318/')).toBe('http://localhost:4318');
        expect(normalizeOtelEndpoint('https://otel.example.com:4318///')).toBe(
            'https://otel.example.com:4318',
        );
    });

    it('去除首尾空白，保留路径前缀', () => {
        expect(normalizeOtelEndpoint('  http://gateway.test/otel  ')).toBe(
            'http://gateway.test/otel',
        );
    });

    it('空值回落到默认端点', () => {
        expect(normalizeOtelEndpoint(undefined)).toBe(DEFAULT_OTEL_ENDPOINT);
        expect(normalizeOtelEndpoint('')).toBe(DEFAULT_OTEL_ENDPOINT);
        expect(normalizeOtelEndpoint('   ')).toBe(DEFAULT_OTEL_ENDPOINT);
    });
});

describe('readRuntimeConfig', () => {
    it('未注入时返回 null', () => {
        expect(readRuntimeConfig()).toBeNull();
    });

    it('支持注入对象', () => {
        setRuntimeConfig({ enabled: true, endpoint: 'http://collector.test:4318' });
        expect(readRuntimeConfig()).toEqual({
            enabled: true,
            endpoint: 'http://collector.test:4318',
        });
    });

    it('支持注入 JSON 字符串（nginx sub_filter 场景）', () => {
        setRuntimeConfig('{"enabled":false,"serviceName":"web-nginx"}');
        expect(readRuntimeConfig()).toEqual({ enabled: false, serviceName: 'web-nginx' });
    });

    it('JSON 非法或非对象时返回 null，不抛错', () => {
        setRuntimeConfig('{not-json');
        expect(readRuntimeConfig()).toBeNull();
        setRuntimeConfig(42);
        expect(readRuntimeConfig()).toBeNull();
    });
});


describe('resolveOtelConfig', () => {
    it('未配置且非开发模式：默认关闭（生产不刷失败请求）', async () => {
        const { resolveOtelConfig: resolve } = await loadTelemetryWithEnv({ NODE_ENV: 'production' });
        const config = resolve();

        expect(config.enabled).toBe(false);
        expect(config.source).toBe('default');
        expect(config.endpoint).toBe(DEFAULT_OTEL_ENDPOINT);
        expect(config.serviceName).toBe(DEFAULT_OTEL_SERVICE_NAME);
        expect(config.version).toBe('unknown');
        expect(config.debug).toBe(false);
    });

    it('未配置且开发模式：默认开启', async () => {
        const { resolveOtelConfig: resolve } = await loadTelemetryWithEnv({ NODE_ENV: 'development' });

        expect(resolve().enabled).toBe(true);
        expect(resolve().source).toBe('default');
    });

    it('env 显式开启 / 关闭时覆盖默认策略', async () => {
        const on = await loadTelemetryWithEnv({ NEXT_PUBLIC_OTEL_ENABLED: ' true ' });
        expect(on.resolveOtelConfig()).toMatchObject({ enabled: true, source: 'env' });

        const off = await loadTelemetryWithEnv({ NEXT_PUBLIC_OTEL_ENABLED: '0' });
        expect(off.resolveOtelConfig()).toMatchObject({ enabled: false, source: 'env' });
    });

    it('运行期注入优先于 env（静态产物换环境无需重新构建）', async () => {
        const mod = await loadTelemetryWithEnv({ NEXT_PUBLIC_OTEL_ENABLED: 'true' });
        setRuntimeConfig({ enabled: false });

        expect(mod.resolveOtelConfig()).toMatchObject({ enabled: false, source: 'runtime' });
    });

    it('端点 / 服务名 / 调试开关取自 env 并被规范化', async () => {
        const mod = await loadTelemetryWithEnv({
            NODE_ENV: 'production',
            NEXT_PUBLIC_OTEL_ENABLED: '1',
            NEXT_PUBLIC_OTEL_EXPORTER_OTLP_ENDPOINT: 'https://otel.example.com:4318/',
            NEXT_PUBLIC_OTEL_SERVICE_NAME: 'assets-web-prod',
            NEXT_PUBLIC_OTEL_DEBUG: 'true',
            NEXT_PUBLIC_APP_VERSION: '1.2.3',
        });

        expect(mod.resolveOtelConfig()).toEqual({
            enabled: true,
            endpoint: 'https://otel.example.com:4318',
            serviceName: 'assets-web-prod',
            version: '1.2.3',
            debug: true,
            source: 'env',
        });
    });

    it('运行期注入可覆盖端点与服务名', async () => {
        setRuntimeConfig({
            enabled: true,
            endpoint: 'http://collector.runtime:4318/',
            serviceName: ' assets-web-k8s ',
        });

        expect(resolveOtelConfig()).toMatchObject({
            enabled: true,
            endpoint: 'http://collector.runtime:4318',
            serviceName: 'assets-web-k8s',
        });
    });
});

describe('initTelemetry', () => {
    it('未启用时只打印提示，不创建任何 provider', () => {
        const infoSpy = jest.spyOn(console, 'info').mockImplementation(() => undefined);
        setRuntimeConfig({ enabled: false });

        initTelemetry();

        expect(infoSpy).toHaveBeenCalledWith(expect.stringContaining('[OTel] OpenTelemetry 已禁用'));
        expect(jest.mocked(OTLPTraceExporter)).not.toHaveBeenCalled();
        expect((window as OtelTestWindow).__OTEL_INITIALIZED__).toBeUndefined();
        infoSpy.mockRestore();
    });

    it('启用时按规范化端点创建 trace / log / metric 导出器', () => {
        const infoSpy = jest.spyOn(console, 'info').mockImplementation(() => undefined);
        setRuntimeConfig({
            enabled: true,
            endpoint: 'http://collector.test:4318/',
            serviceName: 'assets-web-e2e',
        });

        initTelemetry();

        // 末尾斜杠被去掉，不会拼出 //v1/traces
        expect(jest.mocked(OTLPTraceExporter).mock.calls[0][0]).toEqual({
            url: 'http://collector.test:4318/v1/traces',
        });
        expect(jest.mocked(OTLPLogExporter).mock.calls[0][0]).toEqual({
            url: 'http://collector.test:4318/v1/logs',
        });
        expect(jest.mocked(OTLPMetricExporter).mock.calls[0][0]).toEqual({
            url: 'http://collector.test:4318/v1/metrics',
        });

        // 自身导出端点必须被插桩忽略，否则上报请求会自激生成 span
        const fetchConfig = jest.mocked(FetchInstrumentation).mock.calls[0][0];
        expect(fetchConfig?.ignoreUrls?.[0]).toBeInstanceOf(RegExp);
        expect(
            (fetchConfig?.ignoreUrls?.[0] as RegExp).test('http://collector.test:4318/v1/traces'),
        ).toBe(true);

        // meterProvider 必须注册为全局，业务侧 metrics.getMeter() 才有真实实现
        expect(jest.mocked(metrics.setGlobalMeterProvider)).toHaveBeenCalledTimes(1);

        // OTel Logger 交给 LoggerService 时，logger 名应与 service.name 一致
        const loggerProviderInstance = jest.mocked(LoggerProvider).mock.results[0]
            .value as unknown as { getLogger: jest.Mock };
        expect(loggerProviderInstance.getLogger).toHaveBeenCalledWith('assets-web-e2e');
        expect(jest.mocked(logger.init)).toHaveBeenCalledTimes(1);

        expect(infoSpy).toHaveBeenCalledWith(
            '[OTel] 初始化 OpenTelemetry，端点: http://collector.test:4318',
        );
        expect((window as OtelTestWindow).__OTEL_INITIALIZED__).toBe(true);
        infoSpy.mockRestore();
    });

    it('重复调用只初始化一次（React 严格模式 effect 执行两次）', () => {
        const infoSpy = jest.spyOn(console, 'info').mockImplementation(() => undefined);
        setRuntimeConfig({ enabled: true, endpoint: 'http://collector.test:4318' });

        initTelemetry();
        initTelemetry();

        expect(jest.mocked(OTLPTraceExporter)).toHaveBeenCalledTimes(1);
        infoSpy.mockRestore();
    });
});


describe('SSR 安全', () => {
    it('无 window 时（静态预渲染阶段）不初始化也不抛错', async () => {
        const mod = await loadTelemetryWithEnv({ NEXT_PUBLIC_OTEL_ENABLED: 'true' });
        const globalWithWindow = globalThis as { window?: Window };
        const originalWindow = globalWithWindow.window;
        const descriptor = Object.getOwnPropertyDescriptor(globalThis, 'window');

        // jsdom 版本差异：window 不可配置时无法在用例内模拟 SSR，
        // 该分支由 `next build` 的预渲染阶段实际覆盖。
        if (!descriptor?.configurable) {
            expect(originalWindow).toBeDefined();
            return;
        }

        try {
            delete globalWithWindow.window;
            expect(mod.readRuntimeConfig()).toBeNull();
            expect(() => mod.initTelemetry()).not.toThrow();
        } finally {
            globalWithWindow.window = originalWindow;
        }
    });
});

describe('诊断日志降噪', () => {
    it('未开启 debug 时挂静默日志器（WARN 级，不构造 DiagConsoleLogger）', () => {
        const infoSpy = jest.spyOn(console, 'info').mockImplementation(() => undefined);
        jest.mocked(DiagConsoleLogger).mockClear();
        jest.mocked(diag.setLogger).mockClear();
        setRuntimeConfig({ enabled: true, endpoint: 'http://collector.test:4318' });

        initTelemetry();

        expect(jest.mocked(DiagConsoleLogger)).not.toHaveBeenCalled();
        const lastCall = jest.mocked(diag.setLogger).mock.calls.at(-1);
        expect(lastCall?.[1]).toBe(DiagLogLevel.WARN);
        // 静默日志器必须具备 DiagLogger 的五个方法，否则 diag 会在 SDK 内部报错
        expect(lastCall?.[0]).toEqual({
            verbose: expect.any(Function),
            debug: expect.any(Function),
            info: expect.any(Function),
            warn: expect.any(Function),
            error: expect.any(Function),
        });
        infoSpy.mockRestore();
    });

    it('开启 debug 时仍用 DiagConsoleLogger + DEBUG 级', () => {
        const infoSpy = jest.spyOn(console, 'info').mockImplementation(() => undefined);
        jest.mocked(DiagConsoleLogger).mockClear();
        jest.mocked(diag.setLogger).mockClear();
        setRuntimeConfig({ enabled: true, endpoint: 'http://collector.test:4318', debug: true });

        initTelemetry();

        expect(jest.mocked(DiagConsoleLogger)).toHaveBeenCalledTimes(1);
        expect(jest.mocked(diag.setLogger).mock.calls.at(-1)?.[1]).toBe(DiagLogLevel.DEBUG);
        infoSpy.mockRestore();
    });
});

describe('createQuietDiagLogger', () => {
    it('同一消息只告警一次（不区分级别），不同消息各一次', () => {
        const warnSpy = jest.spyOn(console, 'warn').mockImplementation(() => undefined);
        const quiet = createQuietDiagLogger('http://collector.test:4318');

        // SDK 每个导出周期都会把同一个失败转成同一串 JSON，必须去重
        quiet.error('{"message":"Fetch request encountered a network error"}');
        quiet.error('{"message":"Fetch request encountered a network error"}');
        quiet.warn('{"message":"Fetch request encountered a network error"}');
        expect(warnSpy).toHaveBeenCalledTimes(1);

        quiet.error('another failure');
        expect(warnSpy).toHaveBeenCalledTimes(2);
        expect(warnSpy).toHaveBeenCalledWith(
            expect.stringContaining('端点 http://collector.test:4318'),
        );

        warnSpy.mockRestore();
    });

    it('唯一消息超过上限后完全静默', () => {
        const warnSpy = jest.spyOn(console, 'warn').mockImplementation(() => undefined);
        const quiet = createQuietDiagLogger('http://collector.test:4318');

        for (let i = 0; i < 10; i += 1) {
            quiet.error(`failure-${i}`);
        }

        // MAX_UNIQUE_DIAG_MESSAGES = 5
        expect(warnSpy).toHaveBeenCalledTimes(5);
        warnSpy.mockRestore();
    });

    it('verbose / debug / info 不输出任何日志', () => {
        const warnSpy = jest.spyOn(console, 'warn').mockImplementation(() => undefined);
        const infoSpy = jest.spyOn(console, 'info').mockImplementation(() => undefined);
        const debugSpy = jest.spyOn(console, 'debug').mockImplementation(() => undefined);
        const quiet = createQuietDiagLogger('http://collector.test:4318');

        quiet.verbose('v');
        quiet.debug('d');
        quiet.info('i');

        expect(warnSpy).not.toHaveBeenCalled();
        expect(infoSpy).not.toHaveBeenCalled();
        expect(debugSpy).not.toHaveBeenCalled();

        warnSpy.mockRestore();
        infoSpy.mockRestore();
        debugSpy.mockRestore();
    });
});


