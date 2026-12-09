/**
 * 前端 OpenTelemetry 初始化模块
 *
 * 基于 @opentelemetry/* 官方 JS SDK，通过 OTLP HTTP 协议
 * 将 traces（链路追踪）、logs（日志）、metrics（指标）发送到 OTel Collector。
 *
 * 与后端 Rust 的 tracing + opentelemetry（`crates/utils/src/logging.rs`）
 * 共用同一套 OTLP 语义，实现前后端统一的可观测性体系。
 *
 * ## 配置来源（按优先级自上而下）
 *
 * 1. **运行期注入** `window.__OTEL_CONFIG__`（推荐生产使用）
 *    ```html
 *    <script>
 *      window.__OTEL_CONFIG__ = {
 *        enabled: true,
 *        endpoint: 'https://otel.example.com:4318',
 *        serviceName: 'assets-platform-web'
 *      };
 *    </script>
 *    ```
 *    与 `utils/apiBase.ts` 的 `window.__API_BASE__` 同款思路：`next.config.js` 是
 *    `output: 'export'` 静态导出，构建期 env 会**烤进产物**，多环境部署只能靠运行期注入。
 * 2. **构建期环境变量**（`NEXT_PUBLIC_*`，见 `apps/web/.env.example`）
 *    - `NEXT_PUBLIC_OTEL_ENABLED` 是否启用
 *    - `NEXT_PUBLIC_OTEL_EXPORTER_OTLP_ENDPOINT` OTLP HTTP 端点（默认 `http://localhost:4318`）
 *    - `NEXT_PUBLIC_OTEL_SERVICE_NAME` 服务名（默认 `assets-platform-web`）
 *    - `NEXT_PUBLIC_OTEL_DEBUG` 是否打印 SDK 诊断日志（默认关，详见下节）
 *    - `NEXT_PUBLIC_APP_VERSION` 写入 `service.version`（默认 `unknown`）
 * 3. **默认值**：开发模式（`NODE_ENV=development`）**默认开启**，生产**默认关闭** ——
 *    避免未部署 collector 的生产环境每页刷失败请求。
 *    ⚠️ `apps/web/.env.development` 已显式写入 `NEXT_PUBLIC_OTEL_ENABLED=false`：
 *    本机没起 collector 时，浏览器每个导出周期（trace / log 5s、metric 60s）都会
 *    POST 到 4318 失败。要看链路请先 `docker compose up -d otel-collector` 再改为 `true`。
 *
 * ## ⚠️ 诊断日志为什么默认静默
 *
 * `@opentelemetry/core` 的 `loggingErrorHandler` 会把导出失败统一转成
 * `JSON.stringify({stack, message, cause, name})` 交给 `diag.error`，
 * collector 不可达时浏览器控制台会周期性出现
 * `{"message":"Fetch request encountered a network error","cause":"TypeError: Failed to fetch"}`。
 * 因此非 debug 模式改用 {@link createQuietDiagLogger}：按消息去重，只保留首次失败提示；
 * `NEXT_PUBLIC_OTEL_DEBUG=true` 时才挂 `DiagConsoleLogger`（DEBUG 级）看全量明细。
 *
 * ## ⚠️ 为什么不写 `process.env[key]`
 *
 * Next/Turbopack 只在客户端包里内联**静态字面量**引用（`process.env.NEXT_PUBLIC_X`）。
 * 动态方括号取值不会被替换，浏览器里 `process.env` 是空壳
 * （`next/dist/build/polyfills/process.js`），永远读到 `undefined` ——
 * 这正是此前「web 端 OTel 从未真正启用」的根因。
 * 因此下面的 `ENV_*` 常量必须在模块顶层以字面量形式出现，**禁止**改成 `process.env[name]`。
 */

import {
  diag,
  DiagConsoleLogger,
  DiagLogLevel,
  metrics,
} from '@opentelemetry/api';
import { OTLPLogExporter } from '@opentelemetry/exporter-logs-otlp-http';
import { OTLPMetricExporter } from '@opentelemetry/exporter-metrics-otlp-http';
import { OTLPTraceExporter } from '@opentelemetry/exporter-trace-otlp-http';
import { registerInstrumentations } from '@opentelemetry/instrumentation';
import { DocumentLoadInstrumentation } from '@opentelemetry/instrumentation-document-load';
import { FetchInstrumentation } from '@opentelemetry/instrumentation-fetch';
import { XMLHttpRequestInstrumentation } from '@opentelemetry/instrumentation-xml-http-request';
import { resourceFromAttributes } from '@opentelemetry/resources';
import { BatchLogRecordProcessor, LoggerProvider } from '@opentelemetry/sdk-logs';
import { MeterProvider, PeriodicExportingMetricReader } from '@opentelemetry/sdk-metrics';
import {
  BatchSpanProcessor,
  StackContextManager,
  WebTracerProvider,
} from '@opentelemetry/sdk-trace-web';
import {
  SEMRESATTRS_DEPLOYMENT_ENVIRONMENT,
  SEMRESATTRS_SERVICE_NAME,
  SEMRESATTRS_SERVICE_VERSION,
} from '@opentelemetry/semantic-conventions';

import { getApiOrigin } from './apiBase';
import { logger } from './logger';

// ======================== 构建期环境变量（必须静态引用） ========================

/** 是否启用 OpenTelemetry（`1` / `true` 视为开启） */
const ENV_OTEL_ENABLED = process.env.NEXT_PUBLIC_OTEL_ENABLED;
/** OTLP HTTP 端点 */
const ENV_OTEL_ENDPOINT = process.env.NEXT_PUBLIC_OTEL_EXPORTER_OTLP_ENDPOINT;
/** 服务名称 */
const ENV_OTEL_SERVICE_NAME = process.env.NEXT_PUBLIC_OTEL_SERVICE_NAME;
/** 是否打印 SDK 诊断日志（DEBUG 级） */
const ENV_OTEL_DEBUG = process.env.NEXT_PUBLIC_OTEL_DEBUG;
/** 应用版本（写入 `service.version`） */
const ENV_APP_VERSION = process.env.NEXT_PUBLIC_APP_VERSION;
/** 是否 `next dev`（Next 会在构建期内联 `NODE_ENV`） */
const IS_DEV = process.env.NODE_ENV === 'development';

// ======================== 默认值 / 常量 ========================

/** 运行期注入配置对象的挂载位置 */
export const OTEL_RUNTIME_CONFIG_KEY = '__OTEL_CONFIG__';

/** 默认 OTLP HTTP 端点（`docker-compose.yml` 里 collector 的 4318） */
export const DEFAULT_OTEL_ENDPOINT = 'http://localhost:4318';

/** 默认服务名（与后端 `assets-platform` 区分，便于在 trace 中分辨前后端） */
export const DEFAULT_OTEL_SERVICE_NAME = 'assets-platform-web';

/** 指标导出间隔（毫秒） */
const METRIC_EXPORT_INTERVAL_MS = 60_000;

// ======================== 类型 ========================

/** 运行期注入的配置（`window.__OTEL_CONFIG__`） */
export interface OtelRuntimeConfig {
  /** 是否启用；缺省则回落到环境变量 / 默认值 */
  enabled?: boolean;
  /** OTLP HTTP 端点 */
  endpoint?: string;
  /** 服务名称 */
  serviceName?: string;
  /** 是否打印 SDK 诊断日志 */
  debug?: boolean;
}

/** `enabled` 的取值来源 */
export type OtelConfigSource = 'runtime' | 'env' | 'default';

/** `window` 上由本模块读取 / 挂载的运行期字段 */
interface TelemetryWindow extends Window {
  /** 宿主页面注入的 OTel 配置（对象或 JSON 字符串） */
  __OTEL_CONFIG__?: unknown;
  /** 是否已初始化（React 严格模式下 effect 会执行两次） */
  __OTEL_INITIALIZED__?: boolean;
  __OTEL_TRACER_PROVIDER__?: WebTracerProvider;
  __OTEL_LOGGER_PROVIDER__?: LoggerProvider;
  __OTEL_METER_PROVIDER__?: MeterProvider;
}

/** 取带 OTel 字段的 `window`（调用前必须已确认存在 `window`） */
function getTelemetryWindow(): TelemetryWindow {
  return window as TelemetryWindow;
}

/** 解析后的最终配置 */
export interface OtelConfig {
  /** 是否启用 */
  enabled: boolean;
  /** OTLP HTTP 端点（已去掉末尾 `/`） */
  endpoint: string;
  /** 服务名称 */
  serviceName: string;
  /** 应用版本 */
  version: string;
  /** 是否打印 SDK 诊断日志 */
  debug: boolean;
  /** `enabled` 取自哪一层（排查配置问题时用） */
  source: OtelConfigSource;
}

// ======================== 配置解析 ========================

/**
 * 解析布尔型配置
 *
 * @returns `true` / `false`；空串与无法识别的值返回 `undefined`，交由下一层回落
 */
function parseBool(value: string | undefined): boolean | undefined {
  if (typeof value !== 'string') {
    return undefined;
  }
  const normalized = value.trim().toLowerCase();
  if (!normalized) {
    return undefined;
  }
  if (normalized === '1' || normalized === 'true' || normalized === 'on' || normalized === 'yes') {
    return true;
  }
  if (normalized === '0' || normalized === 'false' || normalized === 'off' || normalized === 'no') {
    return false;
  }
  return undefined;
}

/**
 * 读取运行期注入配置
 *
 * 兼容 `<script>` 直接赋对象，以及 nginx `sub_filter` 注入的 JSON 字符串。
 * 任何异常（JSON 非法 / `window` 不存在）都静默返回 `null`，交由下一层回落。
 */
export function readRuntimeConfig(): OtelRuntimeConfig | null {
  if (typeof window === 'undefined') {
    return null;
  }
  const raw = getTelemetryWindow()[OTEL_RUNTIME_CONFIG_KEY];
  if (!raw) {
    return null;
  }
  if (typeof raw === 'string') {
    try {
      const parsed = JSON.parse(raw) as OtelRuntimeConfig;
      return parsed && typeof parsed === 'object' ? parsed : null;
    } catch {
      return null;
    }
  }
  return typeof raw === 'object' ? (raw as OtelRuntimeConfig) : null;
}

/**
 * 规范化 OTLP 端点：去首尾空白与末尾 `/`
 *
 * 空值回落到 {@link DEFAULT_OTEL_ENDPOINT}，避免拼出 `//v1/traces`。
 */
export function normalizeOtelEndpoint(endpoint: string | undefined): string {
  const trimmed = (endpoint ?? '').trim();
  if (!trimmed) {
    return DEFAULT_OTEL_ENDPOINT;
  }
  return trimmed.replace(/\/+$/, '');
}

/**
 * 解析最终生效的 OTel 配置（纯函数，可单测）
 *
 * `enabled` 优先级：`window.__OTEL_CONFIG__.enabled` → `NEXT_PUBLIC_OTEL_ENABLED`
 * → 默认（开发开 / 生产关）。
 */
export function resolveOtelConfig(): OtelConfig {
  const runtime = readRuntimeConfig();

  const runtimeEnabled = typeof runtime?.enabled === 'boolean' ? runtime.enabled : undefined;
  const envEnabled = parseBool(ENV_OTEL_ENABLED);

  const enabled = runtimeEnabled ?? envEnabled ?? IS_DEV;
  const source: OtelConfigSource =
    runtimeEnabled !== undefined ? 'runtime' : envEnabled !== undefined ? 'env' : 'default';

  const runtimeEndpoint =
    typeof runtime?.endpoint === 'string' && runtime.endpoint.trim() ? runtime.endpoint : undefined;
  const runtimeServiceName =
    typeof runtime?.serviceName === 'string' && runtime.serviceName.trim()
      ? runtime.serviceName.trim()
      : undefined;
  const runtimeDebug = typeof runtime?.debug === 'boolean' ? runtime.debug : undefined;

  return {
    enabled,
    endpoint: normalizeOtelEndpoint(runtimeEndpoint ?? ENV_OTEL_ENDPOINT),
    serviceName: runtimeServiceName ?? ENV_OTEL_SERVICE_NAME ?? DEFAULT_OTEL_SERVICE_NAME,
    version: ENV_APP_VERSION ?? 'unknown',
    debug: runtimeDebug ?? parseBool(ENV_OTEL_DEBUG) ?? false,
    source,
  };
}

// ======================== 工具函数 ========================

/** 获取浏览器信息 */
function getBrowserInfo(): Record<string, string> {
  if (typeof navigator === 'undefined') return {};
  return {
    'browser.user_agent': navigator.userAgent,
    'browser.language': navigator.language,
    'browser.platform': navigator.platform,
  };
}

/** 转义字符串中的正则特殊字符 */
function escapeRegex(str: string): string {
  return str.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

// ======================== 诊断日志 ========================

/** 诊断消息去重上限：超过后不再输出，避免 collector 长时间不可达时刷屏 */
const MAX_UNIQUE_DIAG_MESSAGES = 5;

/**
 * 静默诊断日志器的最小接口（与 `@opentelemetry/api` 的 `DiagLogger` 结构兼容）
 *
 * 只声明 `message` 一个参数：方法签名参数更少即可赋值给 `DiagLogger`，
 * 这样就不用把 `@opentelemetry/core` 加进 `apps/web/package.json` 依赖。
 */
export interface QuietDiagLogger {
  verbose(message: string): void;
  debug(message: string): void;
  info(message: string): void;
  warn(message: string): void;
  error(message: string): void;
}

/**
 * 创建静默诊断日志器
 *
 * `@opentelemetry/core` 的 `loggingErrorHandler` 会把导出失败统一转成
 * `JSON.stringify({stack, message, cause, name})` 再交给 `diag.error` —— collector
 * 没启动时每个导出周期都会刷一条
 * `{"message":"Fetch request encountered a network error",...}`。
 *
 * 这里按消息去重：同一个错误只在首次出现时输出一条可执行的提示，
 * 不同错误各自输出一次，总数超过 {@link MAX_UNIQUE_DIAG_MESSAGES} 后静默。
 *
 * ⚠️ 必须用 `console.warn` 而不是 `logger.warn`：`logger` 会经 `otelLog` 再次上报，
 * collector 不可达时形成「告警 → 上报失败 → 告警」的自激循环。
 *
 * @param endpoint OTLP 端点，仅用于提示文案
 */
export function createQuietDiagLogger(endpoint: string): QuietDiagLogger {
  const seen = new Set<string>();

  const report = (level: 'warn' | 'error', message: string): void => {
    const text = String(message);
    if (seen.has(text) || seen.size >= MAX_UNIQUE_DIAG_MESSAGES) return;
    seen.add(text);
    console.warn(`[OTel][${level}] ${text}（collector 是否已启动？端点 ${endpoint}）`);
  };

  return {
    verbose: () => undefined,
    debug: () => undefined,
    info: () => undefined,
    warn: (message: string) => report('warn', message),
    error: (message: string) => report('error', message),
  };
}

// ======================== 资源创建 ========================

/** 创建 OTel 资源 */
function createResource(config: OtelConfig) {
  const attributes: Record<string, string> = {
    [SEMRESATTRS_SERVICE_NAME]: config.serviceName,
    [SEMRESATTRS_SERVICE_VERSION]: config.version,
    [SEMRESATTRS_DEPLOYMENT_ENVIRONMENT]: IS_DEV ? 'development' : 'production',
    ...getBrowserInfo(),
  };

  return resourceFromAttributes(attributes);
}

// ======================== 初始化函数 ========================

/**
 * 初始化前端 OpenTelemetry
 *
 * 应在应用最早阶段调用（`layout.tsx` 的 `useEffect` 中）。
 * 初始化内容包括：
 * - TracerProvider（链路追踪）
 * - LoggerProvider（日志）
 * - MeterProvider（指标）
 * - 自动检测插件（页面加载、fetch、XHR）
 *
 * 未启用或非浏览器环境下只打印一行提示，不抛错。
 */
export function initTelemetry(): void {
  const config = resolveOtelConfig();

  // 检查是否启用（默认策略：开发开 / 生产关）
  if (!config.enabled) {
    console.info(
      `[OTel] OpenTelemetry 已禁用（NEXT_PUBLIC_OTEL_ENABLED / ${OTEL_RUNTIME_CONFIG_KEY} 未开启）`,
    );
    return;
  }

  // 仅在浏览器环境初始化（SSR / 静态预渲染阶段没有 window）
  if (typeof window === 'undefined') {
    return;
  }

  // 防止重复初始化（React 严格模式下 effect 会执行两次）
  const otelWindow = getTelemetryWindow();
  if (otelWindow.__OTEL_INITIALIZED__) {
    return;
  }
  otelWindow.__OTEL_INITIALIZED__ = true;

  // 诊断日志：默认静默去重（只保留首次失败提示，避免 collector 未启动时周期性刷
  // `{"message":"Fetch request encountered a network error"}`）；NEXT_PUBLIC_OTEL_DEBUG=true
  // 时才挂 DiagConsoleLogger 输出 DEBUG 明细
  diag.setLogger(
    config.debug ? new DiagConsoleLogger() : createQuietDiagLogger(config.endpoint),
    config.debug ? DiagLogLevel.DEBUG : DiagLogLevel.WARN,
  );

  const { endpoint, serviceName } = config;
  const resource = createResource(config);

  console.info(`[OTel] 初始化 OpenTelemetry，端点: ${endpoint}`);

  try {
    // ==================== 1. 初始化 TracerProvider（链路追踪） ====================
    const traceExporter = new OTLPTraceExporter({
      url: `${endpoint}/v1/traces`,
    });

    const tracerProvider = new WebTracerProvider({
      resource,
      spanProcessors: [new BatchSpanProcessor(traceExporter)],
    });

    // StackContextManager：不依赖 zone.js。
    // 旧实现用 ZoneContextManager，而 @opentelemetry/context-zone 会隐式引入 zone.js，
    // 与 Next App Router / React 19 的调度存在冲突风险，故改用轻量实现。
    tracerProvider.register({
      contextManager: new StackContextManager(),
    });


    // ==================== 2. 初始化 LoggerProvider（日志） ====================
    const logExporter = new OTLPLogExporter({
      url: `${endpoint}/v1/logs`,
    });

    const loggerProvider = new LoggerProvider({
      resource,
      // 批量导出（SimpleLogRecordProcessor 会逐条同步 POST，页面卡顿且刷请求）
      processors: [new BatchLogRecordProcessor({ exporter: logExporter })],
    });

    // ==================== 3. 初始化 MeterProvider（指标） ====================
    const metricExporter = new OTLPMetricExporter({
      url: `${endpoint}/v1/metrics`,
    });

    const meterProvider = new MeterProvider({
      resource,
      readers: [
        new PeriodicExportingMetricReader({
          exporter: metricExporter,
          exportIntervalMillis: METRIC_EXPORT_INTERVAL_MS,
        }),
      ],
    });

    // 注册为全局 MeterProvider，业务侧 metrics.getMeter(...) 才能拿到真实实现
    metrics.setGlobalMeterProvider(meterProvider);

    // ==================== 4. 注册自动检测插件 ====================
    // 自身导出请求必须忽略，否则 fetch 插桩会把上报请求也做成 span，造成自激增长
    const ignoreUrls = [new RegExp(escapeRegex(endpoint))];
    // traceparent 要带给**业务后端**（不是 collector），后端接上后即可串联同一条 trace
    const apiOrigin = getApiOrigin();

    registerInstrumentations({
      tracerProvider,
      instrumentations: [
        new DocumentLoadInstrumentation(),
        new FetchInstrumentation({
          ignoreUrls,
          propagateTraceHeaderCorsUrls: apiOrigin ? [new RegExp(escapeRegex(apiOrigin))] : [],
        }),
        new XMLHttpRequestInstrumentation({ ignoreUrls }),
      ],
    });

    // 保存 providers 以便后续 shutdown
    otelWindow.__OTEL_TRACER_PROVIDER__ = tracerProvider;
    otelWindow.__OTEL_LOGGER_PROVIDER__ = loggerProvider;
    otelWindow.__OTEL_METER_PROVIDER__ = meterProvider;

    // 把 OTel Logger 实例交给 LoggerService，日志才能带 traceId 并上报 collector
    logger.init(loggerProvider.getLogger(serviceName));

    console.info('[OTel] OpenTelemetry 初始化完成');
  } catch (error) {
    console.error('[OTel] OpenTelemetry 初始化失败:', error);
  }
}

// ======================== 关闭函数 ========================

/**
 * 关闭 OpenTelemetry，确保所有数据被导出
 *
 * 应在应用退出时调用
 */
export async function shutdownTelemetry(): Promise<void> {
  if (typeof window === 'undefined') {
    return;
  }

  const otelWindow = getTelemetryWindow();
  const { __OTEL_TRACER_PROVIDER__: tracerProvider } = otelWindow;
  const { __OTEL_LOGGER_PROVIDER__: loggerProvider } = otelWindow;
  const { __OTEL_METER_PROVIDER__: meterProvider } = otelWindow;

  if (tracerProvider) {
    await tracerProvider.shutdown();
  }
  if (loggerProvider) {
    await loggerProvider.shutdown();
  }
  if (meterProvider) {
    await meterProvider.shutdown();
  }

  console.info('[OTel] OpenTelemetry 已关闭');
}
