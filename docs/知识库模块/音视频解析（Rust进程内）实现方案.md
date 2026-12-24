# 音视频解析（Rust 进程内）实现方案

> 状态：已实施（`crates/parser` 内 `feature = "media"` / `"asr"`）
> 适用范围：`apps/backend/src-tauri/crates/parser` 及最小必要的上游放开改动
> 相关设计：[`Rust原生多模态解析+pgvector多模态RAG设计文档_V1.7整合版.md`](../Rust原生多模态解析+pgvector多模态RAG设计文档_V1.7整合版.md)、[`apalis异步任务队列开发文档.md`](../apalis异步任务队列开发文档.md)

## 1. 目标与非目标

**目标**：`parse_file` / `parse_file_blocking` 能解析音频（mp3 / wav / ogg / flac / m4a / aac）
与视频（mp4 / avi / mov / mkv / wmv / flv），输出仍是冻结的
`ParseResult{file_name, file_type, raw_text, images, metadata}`，不新增字段。

**非目标（本期）**：
- 画面帧 OCR（依赖 `ocr.rs`，当前是 stub）→ 帧先放 `images` 交给上游 VLM
- `image` 类型解析
- 远程 ASR 引擎（保留 `AsrEngine` trait 扩展点，不实现）
- 词级时间戳 / 说话人分离 / 翻译

## 2. 选型与设计决策（ADR）

| 编号 | 决策 | 结论 | 理由 |
|---|---|---|---|
| D1 | ASR 引擎 | `sherpa-rs 0.6.8`（MIT）+ SenseVoice（`sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2024-07-17`，`model.onnx` ≈230MB + `tokens.txt`） | 中文最优、自带标点/ITN；非自回归 CPU 快；预编译静态库免 cmake/LLVM；与 `examples/spike_asr.rs` 目标一致；全离线 |
| D1a | crate features | `default-features = false, features = ["download-binaries"]`（关掉默认 `tts`） | 避免多编 TTS 体积 |
| D2 | 音频解码 | 统一交给 ffmpeg：`-vn -ac 1 -ar 16000 -c:a pcm_s16le`，再用 `sherpa_rs::read_audio_file` 读成 `(Vec<f32>, u32)` | 一个外部依赖覆盖全部容器/编码（m4a / aac / flv / wmv）；免引 symphonia + rubato + hound |
| D3 | ffmpeg 来源 | `PARSER_FFMPEG_PATH`（兼容 `FFMPEG_PATH`）→ PATH 探活 → `ffmpeg_sidecar` 同目录；不自动下载，缺失即「解析环境不可用」 | 可预测；避免运行期静默下载；LGPL 构建约束写进文档 |
| D4 | 长语音分段 | 固定窗切分（`asr_window_sec`，默认 30s），逐窗 `transcribe`，时间戳取窗边界 | SenseVoice 面向短句；零额外模型；保持 `[mm:ss-mm:ss 语音]` 输出形状；VAD 列为后续优化 |
| D5 | 抽帧格式 | `-vf scale='min(1280,iw)':-2` + JPEG `-q:v 3`，文件 `frame_{毫秒:08}.jpg` | VLM data URL 体积可控；毫秒定宽不重名 |
| D6 | 抽帧策略 | `frame_timestamps()` 纯函数：短视频按间隔；**>30 分钟只取首尾各 5 分钟**；受 `max_frames` 裁剪 | 沿历史策略；可单测、耗时可控；场景检测留作后续开关 |
| D7 | 中间产物生命周期 | parser 只写不删帧；调用方必须传 `options.work_dir`（`task-queue` 的 `TempDir`、`conversation_service` 的 `ParseJobDir`）；未传时回落系统临时目录并记 warn | `images` 要在 parse 返回后才被读（转 data URL），parser 内删会踩空 |
| D8 | 失败语义 | 音频失败即 `Err`；视频抽帧 / 环境类 ASR 失败尽量降级（有帧就返回帧 + 元数据 + 说明） | 与 `office.rs` 的「尽力解析」语义一致 |

## 3. 依赖与 feature

`crates/parser/Cargo.toml`（optional 依赖按 workspace 约束留在成员 crate 本地声明，与 `image` 同一写法）：

```toml
sherpa-rs = {version = "0.6.8", optional = true, default-features = false, features = ["download-binaries"]}

[features]
media = []                               # ffmpeg 探活 / probe / 转码 / 抽帧（只控制代码是否编入）
asr   = ["media", "dep:sherpa-rs"]       # SenseVoice 离线转写（模型不入包）
```

- `ffmpeg-sidecar 2.7.0` 保持常驻依赖（纯 Rust、已在 lock），`media` 只控制 `media.rs / audio.rs / video.rs` 是否编入；
  未编入时 `.mp3 / .mp4` 仍返回旧文案「暂不支持 .mp4（video）解析…」，行为与历史一致。
- 启用点：`crates/service`、`crates/task-queue` 声明
  `parser = { workspace = true, features = ["media"] }`（Cargo 特性在 workspace 内统一生效）。
- **关于 `asr` 特性**：`sherpa-rs-sys` 的 `download-binaries` 会在**构建期**从 GitHub Releases 拉
  预编译库（`sherpa-onnx-v1.12.9-win-x64-static.tar.bz2`）。受限网络下这一步会卡住/失败（实测 crates 可达、
  Release 资源连接被重置 curl exit 56），因此 `service` / `task-queue` **默认只开 `media`**：
  视频仍能抽帧 + 返回元数据（文本降级并标注 `asr_skipped`），音频返回
  `解析环境不可用：ASR 未启用（编译特性 asr 未开启）`。
  网络可用后把两处 `features = ["media"]` 改成 `["media", "asr"]` 即可启用语音转写；
  若需离线构建，可预先准备 `%LOCALAPPDATA%\sherpa-rs\x86_64-pc-windows-msvc\<checksum>\` 缓存目录
  （`<checksum>` 取 sherpa-rs-sys 的 `checksum.txt`）。
- 许可证：`sherpa-rs`（MIT）、`sherpa-onnx`（Apache-2.0）；SenseVoice 模型许可以下载源为准，随部署文档说明。

## 4. 模块结构

```
crates/parser/src/
  lib.rs          # dispatch（#[cfg(feature="media")]）+ 特性感知的 is_locally_supported_ext
  media_plan.rs   # 纯逻辑（默认特性也编入并单测）：抽帧时间轴 / ASR 分窗 / 文本与 metadata 拼装
  media.rs        # (media) ffmpeg/ffprobe 定位、probe、子进程（超时 + stderr 尾）、进程级闸门、work_dir
  audio.rs        # (media) 音频：转码 → ASR → ParseResult
  video.rs        # (media) 视频：probe → 抽帧 → 音轨转写 → ParseResult
  asr/mod.rs      # (media) AsrEngine trait + 分窗转写 + 按语种缓存单例
  asr/sensevoice.rs # (asr)  sherpa-rs 实现（模型目录校验 / ITN / 线程数）
  text.rs         # 追加 fmt_timestamp(sec) -> "mm:ss" / "hh:mm:ss"
  options.rs      # 追加 asr_window_sec / asr_language / asr_use_itn
examples/spike_media.rs # 环境自检 + 真实样本走查
```

### 4.1 关键接口

- `media_plan::frame_timestamps(duration_sec, interval_sec, max_frames) -> Vec<f64>`
- `media_plan::split_windows(total_samples, sample_rate, window_sec) -> Vec<(usize, usize)>`
- `media_plan::audio_text / video_text / segments_json / frame_file_name / round3`
- `media::probe(path) -> Result<MediaInfo, String>`（`ffprobe -print_format json -show_format -show_streams`，排除 `attached_pic` 封面图）
- `media::decode_to_wav(src, dst, duration_sec)` / `media::extract_frame(src, t_sec, dst)`
- `media::run(bin, args, timeout)`：stdout/stderr 双线程读取 + `try_wait` 轮询超时 kill，失败只回传 stderr 尾部 500 字符
- `asr::transcribe_wav(wav, options) -> (Vec<AsrSegment>, Option<String>)`
- 进程级闸门 `media::media_gate()`（`Mutex<()>`）：ffmpeg 与 ASR 串行，压住内存峰值

## 5. 输出契约

### 5.1 `raw_text`

**音频**：
```
【音频文稿】时长 03:12｜语言 zh｜分段 2
[00:00-00:30] 本次会议主要讨论了……
[00:30-01:00] 第二部分是……
```

**视频**：
```
【视频信息】时长 12:30｜1920x1080｜有音轨
[00:00-00:30 语音] 大家好，今天介绍……
```

- 纯静音 / 无音轨：`raw_text` 仅首行信息（音频为空 + 说明行），`metadata.asr_empty / asr_skipped` 标明原因；
- 时间戳统一由 `text::fmt_timestamp` 产出（`mm:ss`，≥1h 用 `hh:mm:ss`）。

### 5.2 `metadata`

**audio**
```json
{
  "sub_type": "mp3",
  "duration_sec": 192.4,
  "sample_rate": 16000,
  "language": "zh",
  "asr_engine": "sensevoice",
  "asr_empty": false,
  "segments": [{"start_sec": 0.0, "end_sec": 30.0, "text": "……"}],
  "source_type": "asr",
  "parse_duration_ms": 12345
}
```

**video**
```json
{
  "sub_type": "mp4",
  "duration_sec": 750.0,
  "width": 1920,
  "height": 1080,
  "fps": 25.0,
  "video_codec": "h264",
  "audio_codec": "aac",
  "has_audio": true,
  "frames_extracted": 25,
  "frames": [{"time_sec": 0.0, "path": "…/frame_00000000.jpg"}],
  "language": "zh",
  "asr_engine": "sensevoice",
  "asr_skipped": false,
  "asr_empty": false,
  "segments": [{"start_sec": 0.0, "end_sec": 30.0, "text": "……"}],
  "source_type": "asr+frames",
  "work_dir": "C:/…/work-uuid",
  "parse_duration_ms": 456780
}
```

降级附加键：`asr_error`（环境类 ASR 失败原因）、`frame_errors`（抽帧失败帧数）。

## 6. 错误与降级矩阵

错误文案前缀（`media.rs` 常量）供 `crates/task-queue` 的 `TaskError::from_parse_error` 分类：

| 前缀 | 含义 | 队列语义 |
|---|---|---|
| `解析环境不可用` | 缺 ffmpeg / ffprobe、ASR 未编入、模型未就绪 | `Invalid`（不重试） |
| `暂不支持…` / `暂不支持该媒体文件` | 格式 / 损坏 / 超过大小或时长上限 | `Invalid`（不重试） |
| `解析超时` | 子进程超时（已 kill） | `Transient`（可重试） |
| `媒体解析失败` | ffmpeg 非零退出、读写失败等 | `Transient`（可重试） |

| 场景 | audio | video |
|---|---|---|
| ffmpeg / ffprobe 不存在 | `Err(解析环境不可用：未找到 ffmpeg…)` | 同左 |
| 文件损坏 / 非媒体 | `Err(暂不支持该媒体文件：…)` | 同左 |
| 无音轨 | `Err(媒体解析失败：文件不含可转写的音轨)` | 正常：仅帧 + `【视频信息】…｜无音轨` |
| 无视频流 | — | `Err(媒体解析失败：文件不含视频流)` |
| ASR 未编入 / 模型未就绪 | `Err(解析环境不可用：…)` | 抽帧正常，文本降级 + `asr_skipped=true` + `asr_error` |
| 单帧抽帧失败 | — | 记 warn 继续；0 帧且无音轨才 `Err` |
| 转写结果为空 | `raw_text` 仅首行 + 说明，`asr_empty=true` | 同左 |

## 7. 并发 / 资源 / 清理

- **串行闸门**：`media_gate()` 覆盖 ffmpeg 与 ASR，同一时刻只跑一个重任务（配合 apalis `parse-video` 并发 1）。
- **模型常驻**：按语种缓存 `Arc<Mutex<Box<dyn AsrEngine>>>` 单例，模型只加载一次；加载失败不写缓存。
- **输入上限**：`PARSER_MEDIA_MAX_BYTES` 默认 2 GiB（`暂不支持：媒体文件超过上限`）；`PARSER_MEDIA_MAX_SECS` 默认 4 小时（音频直接报错，视频跳过 ASR 并标注）。
- **超时**：ffprobe 10s / 单帧 30s / 整段转码 `clamp(2×时长, 120s, 1800s)`。
- **清理**：16k 转码 WAV 用完即删；帧文件留在调用方 `work_dir`，随 `TempDir`（task-queue）/`ParseJobDir`（聊天）释放。

## 8. 配置项

`.env.toml` 的 `[parser] key` 由 `bootstrap/src/config.rs` 映射为 `PARSER_KEY`：

| `.env.toml` 键 | 环境变量（兼容旧名） | 默认 | 说明 |
|---|---|---|---|
| `ffmpeg_path` | `PARSER_FFMPEG_PATH`（`FFMPEG_PATH`） | 空 | ffmpeg 可执行文件；**需 LGPL 构建**（禁 `--enable-gpl`） |
| `ffprobe_path` | `PARSER_FFPROBE_PATH`（`FFPROBE_PATH`） | 空 | ffprobe 可执行文件 |
| `asr_model_dir` | `PARSER_ASR_MODEL_DIR`（`SHERPA_MODEL_DIR`） | 空 | SenseVoice 目录（`model.onnx` + `tokens.txt`） |
| `asr_language` | `PARSER_ASR_LANGUAGE` | `auto` | `auto / zh / en / ja / ko / yue` |
| `asr_use_itn` | `PARSER_ASR_USE_ITN` | `true` | 数字 / 时间 / 单位归一化 |
| `asr_num_threads` | `PARSER_ASR_NUM_THREADS` | `min(4, 核数)` | onnxruntime 线程数 |
| `media_max_bytes` | `PARSER_MEDIA_MAX_BYTES` | `2147483648` | 单文件大小上限（2 GiB） |
| `media_max_secs` | `PARSER_MEDIA_MAX_SECS` | `14400` | 音视频时长上限（4 小时） |

模型下载源：`github.com/k2-fsa/sherpa-onnx/releases` → `asr-models` →
`sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2024-07-17.tar.bz2`（解压后即 `model.onnx` + `tokens.txt`）。

## 9. 上游改动清单

| 文件 | 改动 |
|---|---|
| `parser/src/{lib,options,text}.rs`、`parser/src/{media_plan,media,audio,video}.rs`、`parser/src/asr/{mod,sensevoice}.rs`、`parser/Cargo.toml`、`examples/spike_media.rs` | 本体实现与单测 |
| `service/src/conversation_service.rs` | 去掉 `video/audio` 硬拒绝，与 `document` 合并走 `parse_uploaded_file`；`options.work_dir = Some(job_dir.path())` |
| `service/Cargo.toml`、`task-queue/Cargo.toml` | `parser = { workspace = true, features = ["media"] }`（`asr` 按需追加，见 §3 说明） |
| `task-queue/src/worker.rs` | `options.work_dir = Some(work_dir.path())`（帧随任务 `TempDir` 清理） |
| `task-queue/src/error.rs` | `PERMANENT` 增加 `"解析环境不可用"` + 单测 |
| `apps/web/src/components/Chat/ChatAttachmentInput.tsx` | 放开音视频选择（`ACCEPT` 追加，按 MIME + 扩展名归类），移除前端拦截 |
| `apps/backend/.env.example.toml` | 新增 `[parser]` 配置说明块 |
| `docs/apalis异步任务队列开发文档.md` 等 | 更新「音视频未实现」表述 |

## 10. 测试

- `cargo test -p parser`（默认特性）：`media_plan` 抽帧时间轴 / 分窗 / 文本拼装 / metadata 形状、`fmt_timestamp`、`options` 新字段、`LOCAL_SUPPORTED_EXTS` 特性感知、`mp4` 分发按特性断言（41+ 用例）。
- `cargo test -p parser --features media`：另加 `media::parse_probe_json`（含 `attached_pic` 封面图、stream 时长回落、非法 JSON）、超时钳制、`asr::transcribe_windows`（假引擎验证时间戳与空窗丢弃）等（53 用例）。
- `DOCS_RS=1 cargo check -p parser --features asr --all-targets`：跳过 sherpa-rs-sys 的下载/编译，仅对 `sensevoice.rs`
  等代码做类型检查（受限网络下的验证手段）；真实链接需下载预编译库。
- `cargo test -p parser --features asr`（网络可用时）：跑通含 `asr` 的完整构建；模型相关校验以 `examples/spike_media.rs` 走查。
- 手工走查：`cargo run -p parser --features asr --example spike_media -- 样本.mp4 [work_dir]`。

## 11. 风险与后续

1. **构建期外网（POC-4）**：`sherpa-rs-sys` 的 `download-binaries` 在构建时从 GitHub Releases 拉预编译库（实测可达但偏慢，需预热/缓存）；离线 CI 需 vendor。
2. **模型分发**：230MB 模型不入仓不入包；当前为「显式配置 + 报错指引」，自动下载列为后续。
3. **画面通道**：帧 OCR 依赖 `ocr.rs`（Phase 2）；当前帧只通过 `images` 交 VLM，「画面」文本段留空。
4. **知识库链路**：`task-queue` 目前只消费 `raw_text`，帧文件随 `TempDir` 清理；「帧 → VLM 描述入向量库」在 `ParseResultSink` 侧后续接入。
5. **内存**：SenseVoice 常驻约 0.5GB；聊天链路为同步解析，后续可考虑音视频附件也走队列或限制单消息音视频数量。
