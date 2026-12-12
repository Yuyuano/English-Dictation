# TTS 离线朗读方案调研（Tauri v2 / Windows）

> 状态：**历史调研文档**。v3.1（2026-12-12）起 TTS 已扩展为「在线优先、离线兜底」：默认使用微软 Edge 在线语音（免费 Neural），可选谷歌在线 / 自定义 URL / Windows 离线（WinRT→SAPI 自动回退）。在线引擎的契约、Sec-MS-GEC v2 令牌算法与依赖决策见 **`docs/tts-online-design.md`**；本文保留 WinRT/SAPI 离线方案的调研与实现依据。
>
> 项目：English Dictation（Rust + Tauri v2 + React，Windows-only 的英语单词听写工具）
> 调研日期：**2026-12-11**。除特别注明外，文中的 crate 版本号均为当日 crates.io 最新稳定版，分类依据为 crates.io API 元数据 + docs.rs / 官方文档 + 实测源码审阅。
> 调研环境限制：该网络环境无法访问 GitHub（`github.com` / `raw.githubusercontent.com` 连接失败），因此 `tts-rs` 的 issue 级证据缺失，改用其 crates.io 元数据与 docs.rs 上的 **0.26.3 源码逐行审阅** 作为替代证据；其余关键结论均附 URL。
>
> 关联文档：[构建环境](./guides/build.md)、后端约定 [src-tauri/AGENTS.md](../src-tauri/AGENTS.md)、旧版参考实现 `upstream/app/tts.py`（pyttsx3）。

---

## 0. 结论与推荐方案

### 0.1 首选：`windows` 0.62.2（WinRT `Windows.Media.SpeechSynthesis.SpeechSynthesizer`）+ `rodio` 0.23.0（WAV 播放）

**一句话理由**：直接调用 Windows 原生 TTS（完全离线、无需 Python、无需下载模型），把语音**合成为 WAV 字节**后再用纯 Rust 音频库在**专用常驻 worker 线程**播放，语速/音量/重复/打断/串行化全部由我们自己确定性控制，从根上消灭 pyttsx3 的 COM 套间亲和与 `runAndWait` 缺陷。

精确依赖与关键 API：

| 组件 | 精确版本 | 关键 API / 用途 |
| --- | --- | --- |
| `windows` | **`=0.62.2`**（pin） | `Windows.Media.SpeechSynthesis::SpeechSynthesizer::new()` / `AllVoices()` / `SetVoice()` / `Options()` / `SynthesizeTextToStreamAsync()`；`IAsyncOperation::get()` 阻塞等待；`DataReader` + `IBufferByteAccess` 把 `SpeechSynthesisStream` 读成 `Vec<u8>`（内容类型为 `audio/wav`） |
| `rodio` | **`=0.23.0`** | `DeviceSinkBuilder::open_default_sink()` → `Player::connect_new(&mixer)` → `Player::append(Decoder::try_from(File))` / `set_volume()` / `sleep_until_end()` / `stop()`；WAV 解码（symphonia `wav` feature） |
| `tauri` | `2`（当前解析为 **2.13.0**，2026-11-28） | `app.manage(TtsService)`、`#[tauri::command] speak_word`、`AppHandle::emit("tts-state", ...)`、`tauri::State` |

不额外引入 async runtime、不引入 Python；`windows` 用 feature 裁剪到 6 个命名空间（见 §3.1），增量依赖很少。**注意：不要用 0.101.0（2026-11-30 刚发布）作为首个实现版本**，理由见 §3.2。

### 0.2 回退方案（按触发条件）

| 回退 | 方案 | 何时启用 | 代价 |
| --- | --- | --- | --- |
| A | WinRT 合成流直接交给 `Windows.Media.Playback.MediaPlayer`（`MediaSource::CreateFromStream` + `MediaEnded` 事件）播放，不引入 rodio/cpal | 引入 rodio/cpal 在目标机上播放异常（设备切换、无声）且排查失败 | 播放完成/打断依赖 WinRT 事件与音频管线，控制粒度差；仍可工作（已有 Rust 样例） |
| B | SAPI5 COM `ISpVoice`（`windows` crate 的 `Win32_Media_Speech` 已自带 `ISpVoice`/`SPEAKFLAGS`/`SPVOICESTATUS`） | WinRT 合成在某些环境下失败，但 SAPI 可用 | 音质更机械；**SAPI 默认看不到 OneCore/Natural 语音**，Win11 上可用音色反而更少；打断要靠 `SPF_PURGEBEFORESPEAK` + async 轮询；`ISpVoice` 是 `!Send/!Sync`，必须线程内自建自用（详见 §2.3） |
| C | 内置离线神经 TTS 语音包（sherpa-onnx 2.0.4 / piper-rs）| 产品要求「任意 Windows 上都一定有英文声」时；系统语音缺失且不能要求用户装英文语音包 | 体积 +几十 MB～百 MB、构建链复杂（CMake/静态库）、模型/前端许可证需逐项评估（Piper 新上游 GPL-3.0、eSpeak-ng GPL-3.0、部分 voice 语料仅研究许可） |

### 0.3 明确排除

- `tts` crate（0.26.3）：停更（2024-07-06）、Windows 后端用 `MediaPlayer` + `lazy_static` 全局静态表，且 queue/重复/打断的完成语义不适合本项目的强串行/可缓存要求 → 仅可作原型参考（§2.4）。
- `say` crate：**与 TTS 无关**（0.0.1，7 行，描述是 “schemas protection for json/yaml/toml”）。
- `windows_tts` crate：0.1.1、2025-02、6411 字节、源码约 25 行、下载量 1582 → 玩具级，不满足队列/打断/重复。
- PowerShell `System.Speech`：每次朗读 spawn 一个 `powershell` 进程，启动慢、无法可靠打断/缓存、PowerShell 7 不自带 `System.Speech`，不满足交互体验。
- `Windows.Media.Playback.MediaPlayer` 作为**主选**：可用，但不如「合成 WAV + rodio」可控（§2.2）。
- 内置 Piper/sherpa-onnx 作为 **MVP**：与「打包 exe 后可直接工作、无额外安装步骤」并不冲突，但右下角「无英文语音」提示仍可能出现；而且几十 MB 体积与许可证成本对一款听写工具并不划算 → 作为后期可选语音包（§2.5）。

### 0.4 关键取舍（必须让产品/需求方知道）

硬约束「Windows 原生英文语音 + exe 无额外安装」存在天然冲突：**系统语音是否存在取决于 Windows 语言包**。Windows 11 中文版默认通常只有中文语音（如 Microsoft Huihui）；英文语音（David/Zira/Mark 等）需要“英语（美国）语言包 + 语音”可选功能。系统语音文件也不能合法抽取并随 app 分发。
因此本报告的方案是：**优先系统语音 + 启动时枚举检测 + 结构化错误（`no_en_voice`）+ 中文可操作提示（去设置装英文语音包）**，不崩溃、不静默。若验收标准是「任何机器上第一次启动就一定有英文声」，则必须上回退 C（内置神经语音包），请产品先确认体积/许可证口径。

**可行性信心：高（技术路线；`windows`+WinRT 是大量桌面应用验证过的路径）**；**风险信心：中（真机差异，尤其英文语音包、打断时 `Player::stop()` 与阻塞等待的交互、WAV 写入边界，见 §5）**。

---

## 1. 需求 → 实现映射

| 需求 | 实现方式（首选方案） | 关键点 |
| --- | --- | --- |
| 完全离线、无 Python | 系统 WinRT TTS + Rust 播放 | 合成与播放都不联网；无 Python 依赖 |
| 朗读单词/短语（`look forward to`） | `SynthesizeTextToStreamAsync(&HSTRING)` 直接读整句 | 短语不拆词；标点/缩写由系统前端处理，避免自行分词 |
| Windows 原生英文语音 | `AllVoices()` 过滤 `Language` startsWith `en`；显式 `SetVoice` | 不要依赖默认语音（中文系统默认是 zh-CN，会把英文读成中文腔） |
| 可调语速（wpm 或 0.5x–2x） | `SpeechSynthesizerOptions::SetSpeakingRate(0.5–6.0)`；UI 值→multiplier→rate（§3.5） | 旧设置 `tts_rate=130`（词/分）需标定迁移，不能直接当 SpeakingRate |
| 可调音量 | 播放端 `rodio::Player::set_volume(0–1)`（合成端固定 `AudioVolume=1.0`） | 音量不进缓存 key，调音量无需重新合成 |
| 每条朗读指定重复次数 | worker 内 `for i in 0..repeat { play(); if i+1<repeat { pause } }` | 停顿默认 0.8s（可配置），注意 WinRT 默认尾部 ~750ms 静音 |
| 可打断：新请求立即停当前并丢积压 | UI 线程：`epoch.store(new_id)` + 对共享 `Arc<Player>` 调 `stop()`；worker：每次循环检查 `epoch` 并清空通道积压 | 只允许「一次锁 + 一次 stop()」，绝不在 UI 线程合成/等待 |
| 串行队列、绝不阻塞 UI | 独立 `tts-worker` 线程（`std::thread`）持有全部 COM/WinRT 对象；主线程只 `mpsc::send` | Tauri **同步命令**运行在主线程，因此命令实现必须 O(1) 非阻塞 |
| 状态/错误回报前端 | `AppHandle::emit("tts-state", {status} )` + 命令 `speak_word` 返回 `AppError` | 事件 + 可查询状态双保险（避免 webview 未就绪时事件丢失） |
| 打包 exe 直接工作 | 系统语音 + `tauri build --no-bundle` | 依赖 Win11 自带 WebView2；英文语音包仍是外部前提（见 §0.4） |
| 线程安全/COM 套间 | worker 内 `CoInitializeEx(MTA)`（0.62）或 `windows::core::init_mta()`（0.101+）；WinRT 对象只在该线程创建/使用；SAPI 回退时 `ISpVoice` 严格线程内自用 | 对应 pyttsx3 的两个历史缺陷：引擎跨线程、`runAndWait` 事件循环被 purge |

---

## 2. 候选方案对比

### 2.1 总表

| 维度 | **WinRT SpeechSynthesizer + rodio（首选）** | WinRT + MediaPlayer（回退 A） | SAPI5 ISpVoice（回退 B） | `tts` crate 0.26.3 | 内置 sherpa-onnx/piper（回退 C） | PowerShell System.Speech | `say` / `windows_tts` |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 音质/自然度 | Win11 原生英文音色（David/Zira/Mark；若装了 Natural/OneCore 音色通常更自然） | 同左 | 传统 SAPI 音色，机械感较强；看不到 Natural | 同 WinRT（后端即 WinRT） | 神经 TTS，最好（可到接近云端水平） | 同 SAPI | — |
| 语速/音量控制 | `SetSpeakingRate(0.5–6.0)`、`SetAudioVolume(0–1)`、`SetAudioPitch`；播放端音量 | 可控，但速率走 WinRT，播放端控制有限 | `SetRate(-10..10)`、`SetVolume(0..100)`，粒度粗、非线性 | `set_rate/set_volume`（后端定义范围，需读 min/max） | 推理参数可调 speed；多为整段合成 | `Rate`(-10..10)、`Volume`(0..100) | 无/极弱 |
| 打断 | 立即：共享 `Player::stop()`（毫秒级）+ epoch 丢弃积压 | 一般：`Pause`/换 source；事件与设备时序复杂 | 立即：`Speak(null, SPF_PURGEBEFORESPEAK)`（须同线程异步模式） | 支持 `speak(text, interrupt=true)`，内部队列 | 取决于推理循环，可中断 | 只能 kill 进程 | 无 |
| 依赖/体积 | `windows` 裁剪后少量 WinRT 绑定 + rodio/cpal/symphonia（增量约 1–3 MB 级，需实测） | 更小（无 rodio/cpal），但 `MediaPlayer` 属 WinRT | 更小（仅 windows crate），无音频库 | 额外 `windows 0.58` + `tts`（82 KB 源码）+ MediaPlayer | +几十~百 MB（模型 + ONNX Runtime / espeak 数据） | 依赖系统 PowerShell 与 .NET Framework | windows_tts 极小但不可用 |
| 打包复杂度 | 低：`cargo build` 即含；无需外部数据 | 低 | 低 | 低（若依赖可接受） | 高：CMake/静态库/模型资源、Tauri `resources` 打包 | 中：需处理 PowerShell 存在性与脚本 | — |
| 线程/COM 风险 | 低-中：WinRT 对象 MTA 安全；关键在「只在 worker 用」+ `IAsyncOperation::get()` 阻塞只在 worker | 中：MediaPlayer 需要 WinRT/COM 初始化；`MediaEnded` 回调线程不确定；音频会话/设备切换坑多 | **高**：`ISpVoice` `!Send/!Sync`；STA/MTA 选错即 `0x8001010E`；阻塞 `Speak` 无法从同线程打断，需 async + purge 轮询 | 中：内部 `lazy_static Mutex<HashMap>` 全局注册表 + `MediaPlayer` 生命周期；跨线程/多次实例是否健壮未知 | 低-中：纯计算线程，但 ONNX Runtime 线程/内存 | 高：进程间控制、无状态机 | — |
| 维护状态 | `windows` 微软官方、月更；`rodio` 0.23.0（2026-10-11，活跃） | 同左 | windows 绑定随 `windows` 月更（SAPI 几乎冻结） | **停更**：0.26.3 于 2024-07-06，仓库 master 未发新版 | sherpa-onnx 活跃（2.0.4，2026-12-09，Apache-2.0）；piper 上游 2025-08 归档并迁至 GPL-3.0 的 piper1-gpl | 随 Windows | 停滞/玩具 |
| Win11 英文语音可用性 | 好：OneCore 语音目录，安装英文语言包后可用；Natural 音色是否可见因版本/安装方式而异（必须运行时枚举 + 验证） | 同左 | **差**：SAPI 只枚举 `HKLM\SOFTWARE\Microsoft\Speech\Voices`（Desktop voices），看不到 `Speech_OneCore` 下的 Natural/OneCore 音色；中文系统常只剩中文 Desktop 音色 | 同 WinRT | 完全自带，不依赖系统 | 同 SAPI 且更差 | — |

### 2.2 WinRT `Windows.Media.SpeechSynthesis.SpeechSynthesizer`（推荐）

#### 版本 / 许可证 / feature

- `windows` crate 最新 **0.101.0**（2026-11-30 发布），前一稳定线 **0.62.2**（2025-10-06）。许可证 **MIT OR Apache-2.0**，微软官方维护（[crates.io](https://crates.io/crates/windows)）。
- 本项目只需以下 feature（0.62 与 0.101 的命名空间式 feature 名一致）：
  `Media_SpeechSynthesis`、`Media_Core`（仅 MediaPlayer 回退需要）、`Media_Playback`（回退需要）、`Storage_Streams`（`DataReader`）、`Win32_System_WinRT`（`IBufferByteAccess`）、`Win32_System_Com`（COM 初始化/卸载）、`Foundation`/`Foundation_Collections`（`IAsyncOperation`、`IVectorView`）、`Win32_Media_Speech`（仅 SAPI 回退需要）。
  0.101.0 的 feature 列表可在 [docs.rs features 页](https://docs.rs/crate/windows/0.101.0/features) 查到，`Media_SpeechSynthesis` 仍在。
- 官方 API 文档（当前站点对应 0.62.2）：[SpeechSynthesizer](https://microsoft.github.io/windows-docs-rs/doc/windows/Media/SpeechSynthesis/struct.SpeechSynthesizer.html)、[SpeechSynthesisStream](https://microsoft.github.io/windows-docs-rs/doc/windows/Media/SpeechSynthesis/struct.SpeechSynthesisStream.html)、[SpeechSynthesizerOptions](https://microsoft.github.io/windows-docs-rs/doc/windows/Media/SpeechSynthesis/struct.SpeechSynthesizerOptions.html)。

#### 关键 API（0.62.2 实测文档签名）

| API | 说明 |
| --- | --- |
| `SpeechSynthesizer::new() -> Result<Self>` | 创建合成器；须在已初始化 COM/WinRT 的线程上调用 |
| `SpeechSynthesizer::AllVoices() -> Result<IVectorView<VoiceInformation>>` | 枚举所有可用语音（OneCore） |
| `SpeechSynthesizer::DefaultVoice() -> Result<VoiceInformation>` | 默认语音（中文系统通常是 zh-CN，不要依赖） |
| `synth.SetVoice(&VoiceInformation)` | 指定英文语音（显式选择，避免中文腔读英文） |
| `synth.Options() -> Result<SpeechSynthesizerOptions>` | 语速/音量/音高/尾部静音设置 |
| `Options.SetSpeakingRate(f64)` | **0.5–6.0，默认 1.0**，相对该语音默认语速的倍数（Win10 1709+，[官方范围说明](https://learn.microsoft.com/en-us/uwp/api/windows.media.speechsynthesis.speechsynthesizeroptions.speakingrate)） |
| `Options.SetAudioVolume(f64)` | **0.0–1.0，默认 1.0**（[官方说明](https://learn.microsoft.com/en-us/uwp/api/windows.media.speechsynthesis.speechsynthesizeroptions.audiovolume)） |
| `Options.SetAudioPitch(f64)` | 音高（默认 1.0；本项目一般固定 1.0） |
| `Options.SetAppendedSilence(SpeechAppendedSilence)` | `Default` / `Min`；WinRT 默认会在每句/标点后追加约 750ms 静音，重复朗读时可用 `Min` 把“尾部静音”交给应用层停顿控制 |
| `synth.SynthesizeTextToStreamAsync(&HSTRING) -> Result<IAsyncOperation<SpeechSynthesisStream>>` | 纯文本合成；`.get()?` 阻塞等待（只在 worker 线程用） |
| `synth.SynthesizeSsmlToStreamAsync(&HSTRING)` | SSML 合成（可行，但 Windows 自带引擎的 SSML 子集有限；首选走 `Options`+纯文本，降低复杂度） |
| `VoiceInformation::{Id, DisplayName, Language, Gender, Description}()` | 过滤/展示语音用；`Language` 形如 `en-US` |

#### 输出格式与“流 → WAV 文件”

- `SpeechSynthesisStream` 是 `IRandomAccessStream`，其 `ContentType()` 官方定义为 **`audio/wav`**（[Microsoft Learn](https://learn.microsoft.com/en-us/uwp/api/windows.media.speechsynthesis.speechsynthesisstream.contenttype)、[winrt-api 文档](https://github.com/MicrosoftDocs/winrt-api/blob/docs/windows.media.speechsynthesis/speechsynthesisstream_contenttype.md)）。
- 已有可复现的 Rust 样例（`windows` 0.57）：合成后 `DataReader::CreateDataReader(&stream)`，用 `LoadAsync(Size())` 读取，再 `cast::<IBufferByteAccess>()` 拿到裸指针，`slice::from_raw_parts` 拷贝字节并 `fs::write("x.wav")`（[Qiita: Rust で音声合成して WAV ファイルに保存する](https://qiita.com/benki/items/34672341737def1feee8)）。该样例还演示了 `MediaSource::CreateFromStream(&stream, &stream.ContentType()?)` + `MediaPlayer` 的播放路径。
- **坑**：`Size()` 可能很大（长句），`LoadAsync` 返回的已读字节数应校验等于 `size`；`ReadBuffer(size)` 后必须 `cast` 到 `IBufferByteAccess` 才能拿到字节；拷贝完成后再丢弃 `stream/reader`。若将来要“边合成边播放”，才需考虑 `MediaPlayer` 流式路径；本项目单词/短语很短，**先完整合成 WAV 再播放**更简单、可缓存。
- **其他读取路径**：`IRandomAccessStream` 还提供 `GetInputStreamAt(0) -> IInputStream`、`GetOutputStreamAt`、`CloneStream`、`Seek/Size/FlushAsync`（[SpeechSynthesisStream 方法列表](https://microsoft.github.io/windows-docs-rs/doc/windows/Media/SpeechSynthesis/struct.SpeechSynthesisStream.html)）；也可先 `Seek(0)` 再用 `DataReader` 读取，或把 `IInputStream` 交给 `DataReader`/自定义拷贝循环。`DataReader + IBufferByteAccess`（Qiita 样例）是最短的路径，本报告采用它。
- **输出音频格式**：`ContentType = audio/wav`，即 RIFF/WAVE；**具体采样率/位深/声道由系统语音引擎决定**（不同语音/Windows 版本可能不同），不要硬编码 44.1kHz/16-bit；`rodio`（symphonia）会解析 WAV 头自适应，缓存文件也始终是合法 WAV（真机清单第 6 项会验证 WAV 头与可播放性）。

#### COM / 线程模型（WinRT 侧）

- **WinRT 对象是 apartment-neutral/agile 的**，但仍须在已初始化 Windows Runtime 的线程上激活。推荐做法：**在唯一 worker 线程上显式初始化 COM MTA**：
  - `windows 0.62.2`：`unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? }`（注意该版本签名返回 `HRESULT`，不是 `Result`；见[文档](https://microsoft.github.io/windows-docs-rs/doc/windows/Win32/System/Com/fn.CoInitializeEx.html)），线程退出前 `CoUninitialize()`；
  - `windows 0.101.0`：`windows::core::init_mta()?`（内部调用 `CoIncrementMTAUsage`，本进程一直保持 MTA；“Initializes COM for apartment-agnostic code and keeps the multithreaded apartment alive for the rest of the process”，[文档](https://docs.rs/windows-core/0.101.0/windows_core/fn.init_mta.html)）。
- **`SpeechSynthesizer`/`VoiceInformation`/`SpeechSynthesizerOptions` 在绑定上标为 `Send + Sync`**（docs.rs 页面可见），但本方案仍**不跨线程共享**：全部对象只在 worker 线程内创建、使用、销毁。理由：可预测、无锁、避免任何 WinRT 激活上下文问题；Tauri 主线程（WebView2 的 STA）与 worker（MTA）互不干扰。
- **禁止在 `#[tauri::command]` 里同步调用 `.get()`**：Tauri 2 的同步命令在主线程执行，`.get()` 阻塞会卡 UI。主线程只允许 `mpsc::send` 与 `epoch/共享 Player 的一次锁操作`。

#### Win11 语音可用性（必须运行时检测）

- `AllVoices()` 走 **OneCore 语音目录**；英文语音需在“设置 → 时间和语言 → 语言和区域”添加 English (US) 语言包，并在可选功能中勾选“语音”。中文版 Windows 默认可能只有 zh-CN 语音。
- Win11 的 **Natural/Narrator 音色** 是否出现在 `AllVoices()` 取决于 Windows 版本、语音安装路径与 OneCore 实现，社区观察不一致（[SO: natural voices & System.Speech](https://stackoverflow.com/questions/78184469/can-i-use-the-narrator-natural-voices-added-in-windows-11-in-system-speech-synthesis)、[SO: natural voices registry](https://stackoverflow.com/questions/77443751/how-to-access-newly-added-natural-voices-in-powershell-after-windows-11-update)）→ **不要假设 Natural 一定存在**，按 `Language + 用户选择` 枚举，找不到英文语音就返回 `no_en_voice`。
- 检测失败不代表整个 app 崩：TTS 模块初始化失败只让朗读按钮禁用 + 顶部/设置页提示，其它功能照常。

### 2.3 SAPI5 COM `ISpVoice`（回退 B）

#### 绑定情况（重要结论）

- **`windows` crate 原生提供 SAPI 绑定**：启用 feature `Win32_Media_Speech` 后，`windows::Win32::Media::Speech` 模块含 `ISpVoice`、`ISpEventSource`、`ISpNotifySource`、`SPEAKFLAGS`、`SPVOICESTATUS`、`ISpObjectToken` 等（[模块索引](https://microsoft.github.io/windows-docs-rs/doc/windows/Win32/Media/Speech/index.html)）。社区示例也确认 `CLSID_SpVoice` 可从 `windows::Win32::Media::Speech` 导入（[参考文章](https://www.volcengine.com/article/2747129)）。
- 因此**不需要** `winapi` / `sapi-lite` 等第三方绑定（`winapi` 也有 `sapi51` 原始绑定，但非首选）。注意：`winapi` 里 SVSF_* 只是 `SpeechVoiceSpeakFlags` 的别名，值等价于 SPF_*（[winapi sapi51 源码](https://raw.githubusercontent.com/retep998/winapi-rs/0.3/src/um/sapi51.rs)）。

#### 关键 API 与语义

| API | 语义 |
| --- | --- |
| `ISpVoice::Speak(pwcs: PCWSTR, dwflags: u32 → 实为 SPEAKFLAGS, ...)` | 同步/异步朗读；`SPF_DEFAULT` = 同步且不 purge；`SPF_ASYNC` 立即返回；`SPF_PURGEBEFORESPEAK` = 先清空排队再读（[SPEAKFLAGS 文档](https://learn.microsoft.com/zh-cn/previous-versions/windows/desktop/ms717252(v=vs.85))）。**打断当前朗读的标准做法**：`Speak(null/空串, SPF_PURGEBEFORESPEAK | SPF_ASYNC)`（必须在该 voice 所属线程调用） |
| `SetRate(rateadjust: i32)` / `GetRate` | SAPI 速率 **-10..10**，0 为正常（非线性刻度；Windows 自带引擎近似每档调整）。用于回退时需真机标定 |
| `SetVolume(usvolume: u16)` | 0..100 |
| `SetVoice(ISpObjectToken)` / `GetVoice` | 需先枚举 `ISpObjectTokenCategory`（比 WinRT 麻烦） |
| `SetPriority(SPVPRIORITY)` | `SPVPRI_ALERT`/`SPVPRI_OVER` 可抢占 |
| `GetStatus(&mut SPVOICESTATUS, ppsz)` | `dwRunningState`（`SPRS_DONE`/`SPRS_IS_SPEAKING`）用于轮询完成 |
| `SpeakCompleteEvent() -> HANDLE` | 异步朗读完成事件，可 `WaitForSingleObject` |
| `ISpEventSource`（Deref） | `SetInterest`/`GetEvents` 可做词边界等事件；本项目不需要 |

- **绑定上的 `ISpVoice` 是 `!Send/!Sync`**（docs.rs 明确列出），Rust 编译器会阻止你把它塞进跨线程共享状态——这是好事，也意味着 **必须“线程内创建、线程内使用”**，不能像 `SpeechSynthesizer` 那样放在 `State<Mutex<...>>` 里被命令线程调用。
- **同步 `Speak` 会阻塞 worker 线程**，且阻塞期间同线程无法调用 purge → 要实现“可打断”，回退实现必须用 **`SPF_ASYNC` + 轮询 `GetStatus`/`SpeakCompleteEvent`（每 20–50ms 检查 epoch）**，在检测到新请求时调用 purge。绝不能沿用旧版 pyttsx3 的“同步 runAndWait + 另线程 stop”模型。
- **SAPI vs OneCore/Natural 的可用性差异**：SAPI5 默认只枚举 `HKLM\SOFTWARE\Microsoft\Speech\Voices\Tokens`（Desktop voice）；Win11 新增的 Natural/Narrator 音色在 `HKLM\SOFTWARE\Microsoft\Speech_OneCore\Voices\Tokens` 下，SAPI 看不到；社区通过“复制注册表 token”强制暴露，但**不建议依赖**（[SO 说明](https://stackoverflow.com/questions/77443751/how-to-access-newly-added-natural-voices-in-powershell-after-windows-11-update)）。所以 Win11 上 SAPI 能用的音色反而更少，这是它只能做回退的核心原因。

**结论**：SAPI 绑定存在、能用，但音质/语音可见性/打断实现复杂度都劣于 WinRT，**不推荐作为首选**。仅当 WinRT 合成在个别机器报错时作为最后的系统级回退（代码要点见 §3.9）。

### 2.4 `tts` crate（0.26.3）

**事实（crates.io + docs.rs 源码审阅）**

- 版本 **0.26.3**，最后发布 **2024-07-06**；许可证 MIT；仓库 `ndarilek/tts-rs`。依赖：`windows ^0.58`（target cfg(windows)），Linux/macOS/Android 各有后端（[crates.io](https://crates.io/crates/tts)、[docs.rs](https://docs.rs/crate/tts/0.26.3)）。
- Windows 支持：**WinRT 后端**（`src/backends/winrt.rs`，[源码](https://docs.rs/crate/tts/0.26.3/source/src/backends/winrt.rs)）；另有 `tolk` feature 为读屏/无障碍场景。
- 其 WinRT 实现：`SpeechSynthesizer` + `MediaPlayer`（`SetRealTimePlayback(true)`、`MediaPlayerAudioCategory::Speech`）；用 `lazy_static` 维护 `Mutex<HashMap<BackendId, SpeechSynthesizer>>`、`Mutex<HashMap<BackendId, MediaPlayer>>`、`Mutex<HashMap<BackendId, VecDeque<Utterance>>>` 全局注册表；`MediaEnded` 回调里弹队列、应用下一条（`Options().SetSpeakingRate/SetAudioPitch/SetAudioVolume`、`SetVoice`、`SynthesizeTextToStreamAsync`）。
- API（`Tts`）：`new(Backends)`/`default()`、`speak(text, interrupt: bool) -> UtteranceId`、`stop`、`set_rate/get_rate`、`set_volume/get_volume`、`set_pitch`、`is_speaking`、`voices()`、`set_voice`、`on_utterance_begin/end/stop`；`Tts: Send + Sync`（docs.rs 标注）。
- 速率/音量**归一化 f32**，取值范围由后端提供 `min_rate()/max_rate()/normal_rate()` 等方法读取；**不要硬编码**（不同后端不同）。

**否决理由（针对本项目的硬需求）**

1. **停更**：0.26.3 已两年多无发布；`windows 0.58` 与当前 Tauri 依赖树可能重复；未来 Windows/crate 升级风险无维护方承接。
2. **完成语义不透明**：`speak()` 是“入队后立即返回”，其内部队列/`MediaEnded` 回调在全局静态注册表里流转；本项目需要“每条请求重复 N 次 + 精确停顿 + 前端可感知开始/第几次/结束”，在它外部再包一层会变成两套队列，容易与打断竞态。
3. **无法缓存 WAV**：它直接把 `SpeechSynthesisStream` 交给 `MediaPlayer`，拿不到可复用的 WAV 字节；本项目要“同一单词反复听”的低延迟缓存（§3.8），自建更直接。
4. **全局静态 + MediaPlayer 生命周期**：其 `lazy_static` 注册表在 drop 后是否清理由后端实现决定；我们无法从文档层面保证多实例/重复初始化的健壮性（GitHub issue 无法访问，无法进一步核实）。
5. `MediaPlayer` 的完成事件/设备会话问题仍存在（与回退 A 同源）。

**结论**：可作为 1 小时原型验证 WinRT 可用性，但**不建议作为生产依赖**；自建约 300–400 行 Rust（本报告 §3.4 已给出骨架）即可完全覆盖需求，且更可控。

### 2.5 其他候选

| 候选 | 事实 | 结论 |
| --- | --- | --- |
| `say` | crates.io 上只有 0.0.1，7 行，描述为 JSON/YAML/TOML schema 保护，与 TTS 无关 | **排除**（不是 macOS `say` 的 Rust 版） |
| `windows_tts` | 0.1.1（2025-02-02），6.3 KB，源码 25 行，MIT/Apache，下载 1582 | 玩具级，**排除** |
| PowerShell `System.Speech.Synthesis` | 离线可用，但每条要 spawn `powershell -NoProfile`；无法可靠打断/串行/缓存；PowerShell 7 默认不带 `System.Speech`（仅 Windows PowerShell 5.1 / .NET Framework 有） | **不推荐**，最多做运维脚本级验证 |
| `piper-rs` + Piper 模型 | `piper-rs` 0.2.0（2026-05-21，MIT；0.1.9 为 2024-12）；Piper 上游 rhasspy/piper 2025-08-26 归档，开发迁至 **OHF-Voice/piper1-gpl（GPL-3.0）**；英文模型 13–131 MB/语音；部分 voice 语料仅研究许可（如 Lessac）；`piper-rs` 默认编译 eSpeak-ng 相关（eSpeak-ng 为 GPL-3.0） | 音质好但**许可证/体积/构建链**风险高，**不建议 MVP**；如后期做「语音包」需先过许可证评审 |
| `sherpa-onnx` | crate **2.0.4**（2026-12-09），Apache-2.0，静态编译 sherpa-onnx C++（CMake 链），英文 VITS 模型几十 MB，模型注册表 1700+（含各模型许可证元数据） | 质量/许可证相对可控，但体积大、构建重；**仅作为“保证英文声”的后期可选包** |
| 自研拼读（字母拼接音频） | 不自然、短语连读差 | 排除 |

---

## 3. 推荐方案完整技术设计

### 3.1 依赖与 `Cargo.toml`

```toml
# src-tauri/Cargo.toml（节选）
[package]
name = "english-dictation"
version = "3.0.0"
edition = "2021"
# 实际下限取 tauri / rodio 的 MSRV 高者；Tauri 2.13.0 元数据为 1.92，
# 仓库构建指南写 ≥1.82，可能需要升 Rust 或回退 tauri 2.12.x（MSRV 1.90）。
rust-version = "1.92"

[lib]
name = "english_dictation_lib"
crate-type = ["staticlib", "cdylib", "rlib"]

[build-dependencies]
tauri-build = { version = "2", features = [] }

[dependencies]
tauri = { version = "2", features = [] }
serde = { version = "1", features = ["derive"] }
serde_json = "1"

[target.'cfg(windows)'.dependencies]
# 固定精确版本：API 以官方 docs（0.62.2）为准；不要用 floating "0.6x" 让 CI 漂移
windows = { version = "=0.62.2", features = [
  "Foundation",
  "Foundation_Collections",
  "Media_SpeechSynthesis",   # SpeechSynthesizer / SpeechSynthesisStream / Options
  "Storage_Streams",         # DataReader
  "Win32_System_Com",        # CoInitializeEx / CoUninitialize
  "Win32_System_WinRT",      # IBufferByteAccess
  # 仅在采用回退 A（MediaPlayer）时补：Media_Core、Media_Playback
  # 仅在采用回退 B（SAPI）时补：Win32_Media_Speech
] }
rodio = { version = "=0.23.0", default-features = false, features = ["playback", "wav"] }
```

说明：
- `rodio` 默认 feature 含 `recording`/mp3/mp4 等，**必须 `default-features=false`** 只留 `playback`（cpal WASAPI）+ `wav`（symphonia WAV/PCM 解码）。若对 MPL-2.0 敏感（symphonia 是 MPL-2.0），可改用 `features = ["playback", "hound"]`（hound 为 MIT，WAV 解码替代实现）。
- `windows` 的 feature 会递归带上依赖 feature；上面列出的已覆盖所需模块，编译时若提示缺 feature，按报错补对应命名空间即可（feature 名 = 模块路径，如 `Media_SpeechSynthesis`）。

### 3.2 版本策略（`windows` 0.62.2 vs 0.101.0；与 Tauri 依赖树对齐）

- **推荐 `=0.62.2` 做首发**：官方文档站（microsoft.github.io/windows-docs-rs）当前就是 0.62.2；本方案依赖的所有 WinRT/SAPI API 自 0.57 起没有破坏性变化（Qiita 0.57 样例、tts-rs 0.58 源码均同形）；社区可参照的示例最多；与 Tauri/wry 依赖树中的 `windows` 版本更可能落在 0.5x–0.62 区间，避免重复编译。
- `0.101.0` 是最新（2026-11-30），但相对 0.62 换代较大（`windows-future` 拆分、新的 `init_mta()` 辅助函数、`CoCreateInstance`/`CoInitializeEx` 的错误模型可能变化）。**升级前步骤**：`cargo add windows@0.101` → 跑通 WinRT 合成单元样例 → 全量回归；同时按 0.101 文档把 `CoCreateInstance` 返回值/`IAsyncOperation::get()` 的 import 调整。
- **去重**：在 `src-tauri` 下执行 `cargo tree -d | findstr windows` 与 `cargo tree -i windows`。若 Tauri/wry 已拉入 `windows 0.61.x`，优先把本 crate 也钉到该版本（本方案用到的模块在 0.61 同样存在），减少二进制约 1–3 MB 和两次编译。选择 0.62 是为了文档一致性，**可替换为“依赖树中 Tauri 已用的版本”**，以 `cargo tree` 结果为准。

### 3.3 模块与线程模型

```
┌──────────────────────────── Tauri 主线程（WebView2/STA） ────────────────────────────┐
│  #[tauri::command] speak_word(word, repeat?, interrupt?)                             │
│    ├─ 校验参数（非空、repeat 1..=5、文本长度上限）→ AppError                          │
│    ├─ epoch.store(new_request_id)          // O(1)，使旧任务失效                      │
│    ├─ player_slot.lock().take().map(|p| p.stop())   // 立即停当前（毫秒级），只在必要时│
│    └─ req_tx.send(Command::Speak{...})     // 非阻塞投递，绝不合成/等待                │
│  其他命令：set_tts_rate / set_tts_volume / tts_status / stop_speaking                 │
└──────────────────────────────────────────┬───────────────────────────────────────────┘
                                           │ std::sync::mpsc（Sender 存 AppState）
┌───────────────────── 唯一常驻 `tts-worker` 线程（MTA，std::thread） ─────────────────┐
│  1. CoInitializeEx(COINIT_MULTITHREADED) / init_mta()                                │
│  2. SpeechSynthesizer::new() → AllVoices() 过滤 en-* → SetVoice(用户选择的 en 声)     │
│  3. 冷启动预热：合成一条 "hello" 丢弃 → 检测/标定 baseline_wpm → emit TtsStateReady   │
│  4. loop {                                                                           │
│       recv 阻塞等命令；随后 try_recv 排空积压，只保留最新一条（丢弃旧请求）           │
│       match Speak{request_id, text, repeat, pause_ms, rate_multiplier, volume}:      │
│         ├─ 若 request_id != epoch.load() → 丢弃                                     │
│         ├─ WAV = cache.get(key) 或 synth_to_wav(text, rate)   // 阻塞但仅此线程       │
│         ├─ emit state="speaking"（含 request_id, repeat_index, repeat_total）        │
│         ├─ for i in 0..repeat:                                                       │
│         │     play_wav(&sink, wav_path, volume)   // 阻塞直到播完或被 stop()          │
│         │     若 epoch != request_id → break                                        │
│         │     if i+1<repeat { interruptible_pause(pause_ms) }                        │
│         ├─ emit state="idle"                                                         │
│       Stop → 清队列、emit idle；闭包退出 → CoUninitialize()                          │
│     }                                                                                │
└──────────────────────────────────────────────────────────────────────────────────────┘
                 windows crate 对象：SpeechSynthesizer / Options / VoiceInformation
                 rodio 对象：MixerDeviceSink（常驻）+ 每次播放一个 Player（共享槽）
```

**打断语义（核心设计）**

- `epoch: Arc<AtomicU64>` = 当前“最新请求 id”。每次 `speak_word`/`stop_speaking` 先 `epoch.store(new_id)`，worker 在每个循环粒度（合成后、每次播放前后、停顿期间每 10ms）比较 `epoch == request_id`；不等即取消。
- 当前正在播放时，UI 线程通过 `Arc<Mutex<Option<Arc<Player>>>>` 里的 Player 调 `stop()`，并清槽。worker 的 `player.sleep_until_end()` 因此提前返回（**需真机验证**，见 §5 清单第 4 项；若不返回则回退为 10ms 轮询 `empty()` 方案）。
- 通道积压：worker 每次被唤醒后 `try_recv` 排空，只保留最后一条 Speak（“丢弃积压”）；由于 UI 每次请求都先 bump epoch，被丢弃的旧请求本就已失效。
- 所有锁只覆盖“取/放 Player 指针”这一瞬间，不覆盖合成、播放等待、文件 IO。

**串行化**：只有 worker 线程触碰合成器与播放；命令线程只碰 epoch/槽位/通道。因此不存在“两个朗读同时进行”的可能，也不存在 COM 套间亲和冲突。

### 3.4 代码骨架（Windows / Rust）

> 以下代码按 **`windows 0.62.2` + `rodio 0.23.0`** 写；`0.101` 的差异以注释标注。作为可直接参考的草稿，落地时按项目 `AppError`/`AppState`/`paths.rs` 做适配（§4.3）。示例省略了单元测试与前端，可整体放入 `src-tauri/src/tts/mod.rs`（或拆成 `tts/{mod.rs,synth.rs,playback.rs,cache.rs}`）。

#### 3.4.1 类型、请求、共享状态

```rust
// src-tauri/src/tts/mod.rs
use std::{
    collections::HashMap,
    fs,
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Receiver, Sender},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

use serde::Serialize;

pub const EVENT_NAME: &str = "tts-state"; // 与 src-tauri/AGENTS.md 约定一致

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceInfo {
    pub id: String,
    pub display_name: String,
    pub language: String, // "en-US" / "en-GB" ...
    pub gender: String,   // "Male" / "Female" / "Unspecified"
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TtsStatusKind {
    Initializing,
    Ready,
    Speaking,
    Idle,
    Error,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TtsStateEvent {
    pub status: TtsStatusKind,
    pub request_id: Option<u64>,
    pub text: Option<String>,
    pub repeat_index: Option<u32>,
    pub repeat_total: Option<u32>,
    /// 可直接展示给用户的中文错误（仅 status=error 时）
    pub message: Option<String>,
    pub code: Option<String>,
}

#[derive(Clone, Debug)]
pub struct SpeakRequest {
    pub request_id: u64,
    pub text: String,
    pub repeat: u32,     // 1..=5
    pub pause_ms: u32,   // 间隔，默认 800
    pub rate: f64,       // SpeakingRate 倍数，0.5..=2.0（UI 层）
    pub volume: f32,     // 0.0..=1.0（播放端）
}

#[derive(Debug)]
enum Command {
    Speak(Box<SpeakRequest>),
    Stop,
    Shutdown,
}

#[derive(Clone)]
pub struct TtsService {
    req_tx: Sender<Command>,
    epoch: Arc<AtomicU64>,
    next_id: Arc<AtomicU64>,
    playing: Arc<Mutex<Option<Arc<rodio::Player>>>>, // 仅用于跨线程 stop()
    snapshot: Arc<Mutex<TtsSnapshot>>,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TtsSnapshot {
    pub initialized: bool,
    pub available: bool,      // 有可用英文语音
    pub selected_voice_id: Option<String>,
    pub voices: Vec<VoiceInfo>,
    pub last_error: Option<String>,
    pub baseline_wpm: Option<f64>,
}

impl TtsService {
    /// 由 UI 线程调用：O(1)，只 bump 版本 / 停当前 / 投递，绝不等待合成
    pub fn speak(&self, text: String, repeat: u32, pause_ms: u32, rate: f64, volume: f32) -> u64 {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst) + 1;
        // 让所有旧请求失效（worker 在每个粒度检查 epoch）
        self.epoch.store(id, Ordering::SeqCst);
        if let Some(player) = self.playing.lock().unwrap().take() {
            player.stop(); // 让 worker 的 sleep_until_end() 提前返回
        }
        let _ = self.req_tx.send(Command::Speak(Box::new(SpeakRequest {
            request_id: id,
            text,
            repeat: repeat.clamp(1, 5),
            pause_ms,
            rate,
            volume,
        })));
        id
    }

    pub fn stop(&self) {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst) + 1;
        self.epoch.store(id, Ordering::SeqCst);
        if let Some(player) = self.playing.lock().unwrap().take() {
            player.stop();
        }
        let _ = self.req_tx.send(Command::Stop);
    }

    pub fn snapshot(&self) -> TtsSnapshot {
        self.snapshot.lock().unwrap().clone()
    }
}
```

#### 3.4.2 启动 worker、COM 初始化、语音选择

```rust
pub fn spawn(app: tauri::AppHandle, cache_dir: PathBuf) -> TtsService {
    let (tx, rx) = mpsc::channel();
    let epoch = Arc::new(AtomicU64::new(0));
    let next_id = Arc::new(AtomicU64::new(0));
    let playing: Arc<Mutex<Option<Arc<rodio::Player>>>> = Arc::new(Mutex::new(None));
    let snapshot = Arc::new(Mutex::new(TtsSnapshot::default()));

    let svc = TtsService {
        req_tx: tx,
        epoch: epoch.clone(),
        next_id,
        playing: playing.clone(),
        snapshot: snapshot.clone(),
    };

    std::thread::Builder::new()
        .name("tts-worker".into())
        .spawn(move || {
            let _com = match com_init() {
                Ok(g) => g,
                Err(e) => {
                    snapshot.lock().unwrap().last_error = Some(e.clone());
                    emit_error(&app, None, "engine_init_failed", "语音引擎初始化失败", Some(&e));
                    // 仍然消费通道：后续 speak 请求要能让 UI 收到错误而不是静默
                    reject_all(rx, &app, "engine_init_failed", "语音引擎初始化失败", &e);
                    return;
                }
            };
            // 1) 创建引擎；2) 选英文语音；3) 预热+标定；4) 就绪后进入命令循环
            match Worker::new(app.clone(), cache_dir) {
                Ok(mut worker) => {
                    snapshot.lock().unwrap().initialized = true;
                    snapshot.lock().unwrap().available = worker.voice.is_some();
                    snapshot.lock().unwrap().voices = worker.voice_list.clone();
                    snapshot.lock().unwrap().selected_voice_id =
                        worker.voice.as_ref().map(|v| v.id.clone());
                    worker.run(rx, epoch, playing, snapshot);
                }
                Err(err) => {
                    snapshot.lock().unwrap().last_error = Some(err.clone());
                    emit_error(&app, None, "no_en_voice",
                        "未检测到英文语音：请在 Windows 设置中安装英语语音包", Some(&err));
                    reject_all(rx, &app, "no_en_voice",
                        "未检测到英文语音：请在 Windows 设置中安装英语语音包", &err);
                }
            }
            // _com 在此 Drop → CoUninitialize()
        })
        .expect("spawn tts-worker");

    svc
}

struct ComGuard;
fn com_init() -> Result<ComGuard, String> {
    // windows 0.62: CoInitializeEx 返回 HRESULT
    unsafe { windows::Win32::System::Com::CoInitializeEx(
        None,
        windows::Win32::System::Com::COINIT_MULTITHREADED,
    ).ok() }
    .map_err(|e| format!("CoInitializeEx 失败: {e}"))?;
    Ok(ComGuard)
}
impl Drop for ComGuard {
    fn drop(&mut self) { unsafe { windows::Win32::System::Com::CoUninitialize(); } }
}

use windows::{
    core::{Interface, HSTRING},
    Foundation::Collections::IVectorView,
    Media::SpeechSynthesis::{
        SpeechAppendedSilence, SpeechSynthesizer, SpeechSynthesisStream, VoiceInformation,
    },
    Storage::Streams::DataReader,
    Win32::System::WinRT::IBufferByteAccess,
};

struct Worker {
    app: tauri::AppHandle,
    synth: SpeechSynthesizer,
    voice: Option<VoiceInformation>,
    voice_list: Vec<VoiceInfo>,
    cache_dir: PathBuf,
    baseline_wpm: Option<f64>,
    sink: Option<rodio::MixerDeviceSink>,
    cache: HashMap<String, Arc<Vec<u8>>>, // 热缓存：字节直接可用
}

impl Worker {
    fn new(app: tauri::AppHandle, cache_dir: PathBuf) -> Result<Self, String> {
        let synth = SpeechSynthesizer::new().map_err(|e| format!("创建合成器失败: {e}"))?;
        let all: IVectorView<VoiceInformation> =
            SpeechSynthesizer::AllVoices().map_err(|e| format!("枚举语音失败: {e}"))?;
        let mut en = Vec::new();
        let mut list = Vec::new();
        let n = all.Size().map_err(|e| e.to_string())?;
        for i in 0..n {
            let v = all.GetAt(i).map_err(|e| e.to_string())?;
            let lang = v.Language().map_err(|e| e.to_string())?.to_string();
            let id = v.Id().map_err(|e| e.to_string())?.to_string();
            let display = v.DisplayName().map_err(|e| e.to_string())?.to_string();
            let gender = v.Gender().map_err(|e| e.to_string())?.0.to_string();
            let info = VoiceInfo { id, display_name: display, language: lang.clone(), gender };
            list.push(info);
            if lang.to_ascii_lowercase().starts_with("en") {
                en.push(v);
            }
        }
        let voice = en.first().cloned(); // TODO: 优先用户设置 voice_id，其次 en-US/en-GB 顺序
        if let Some(v) = &voice {
            synth.SetVoice(v).map_err(|e| format!("设置语音失败: {e}"))?;
            let opts = synth.Options().map_err(|e| e.to_string())?;
            let _ = opts.SetAudioVolume(1.0); // 音量在播放端调
            let _ = opts.SetAppendedSilence(SpeechAppendedSilence::Min); // 减小默认尾静音(~750ms)
        }
        let out = Self {
            app, synth, voice, voice_list: list,
            cache_dir, baseline_wpm: None, sink: None,
            cache: HashMap::new(),
        };
        if out.voice.is_some() {
            // 预热 + 标定（详见 §3.8）。失败不致命，只是 baseline=None。
            let _ = out.prewarm_and_calibrate();
        }
        Ok(out)
    }
}
```

#### 3.4.3 合成 → WAV 字节（含 `IAsyncOperation::get()` 阻塞）

```rust
    /// 仅可在 worker 线程调用；`.get()?` 会阻塞当前线程（这正是 worker 的职责）
    fn synth_to_wav(&mut self, text: &str, rate: f64) -> Result<Vec<u8>, String> {
        let synth = &self.synth;
        // 语速：Windows 范围 0.5..6.0；UI 语义 0.5x..2x 时直接 clamp 到 2.0
        let rate = rate.clamp(0.5, 2.0);
        let opts = synth.Options().map_err(|e| e.to_string())?;
        opts.SetSpeakingRate(rate).map_err(|e| format!("设置语速失败: {e}"))?;
        let stream = synth
            .SynthesizeTextToStreamAsync(&HSTRING::from(text))
            .map_err(|e| format!("合成请求失败: {e}"))?
            .get() // ← IAsyncOperation::get()：阻塞直到合成完成（只允许 worker 调用）
            .map_err(|e| format!("合成失败: {e}"))?;
        read_stream_to_bytes(&stream)
    }

fn read_stream_to_bytes(stream: &SpeechSynthesisStream) -> Result<Vec<u8>, String> {
    // 官方定义 ContentType = "audio/wav"；字符串断言用于尽早发现平台差异
    let content_type = stream.ContentType().map_err(|e| e.to_string())?.to_string();
    if !content_type.to_ascii_lowercase().contains("wav") {
        return Err(format!("意外的音频格式: {content_type}"));
    }
    let size = stream.Size().map_err(|e| e.to_string())?;
    if size == 0 { return Err("合成流为空".into()); }
    let size = u32::try_from(size).map_err(|_| "合成流过大".to_string())?;
    let reader = DataReader::CreateDataReader(stream).map_err(|e| e.to_string())?;
    let loaded = reader.LoadAsync(size).map_err(|e| e.to_string())?.get().map_err(|e| e.to_string())?;
    if loaded != size {
        return Err(format!("音频流未读完: {loaded}/{size}"));
    }
    let buffer = reader.ReadBuffer(size).map_err(|e| e.to_string())?;
    let access: IBufferByteAccess = buffer.cast().map_err(|e| e.to_string())?;
    let ptr = unsafe { access.Buffer().map_err(|e| e.to_string())? };
    let bytes = unsafe { std::slice::from_raw_parts(ptr, size as usize) }.to_vec();
    Ok(bytes)
}

/// 从 WAV 字节估算时长：RIFF/`fmt `(nAvgBytesPerSec) + `data` 长度。
fn wav_duration_secs(bytes: &[u8]) -> Option<f64> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" { return None; }
    let (mut byte_rate, mut data_len, mut i) = (0u32, 0u32, 12usize);
    while i + 8 <= bytes.len() {
        let id = &bytes[i..i + 4];
        let sz = u32::from_le_bytes(bytes[i + 4..i + 8].try_into().ok()?) as usize;
        let body = i + 8;
        if id == b"fmt " && body + 12 <= bytes.len() {
            byte_rate = u32::from_le_bytes(bytes[body + 8..body + 12].try_into().ok()?);
        }
        if id == b"data" { data_len = sz as u32; }
        i = body + sz + (sz & 1);
    }
    (byte_rate > 0 && data_len > 0).then(|| data_len as f64 / byte_rate as f64)
}
```

#### 3.4.4 rodio 播放 + 可打断等待

```rust
    fn ensure_sink(&mut self) -> Result<&rodio::MixerDeviceSink, String> {
        if self.sink.is_none() {
            // rodio 0.23：DeviceSinkBuilder::open_default_sink() → MixerDeviceSink
            let sink = rodio::DeviceSinkBuilder::open_default_sink()
                .map_err(|e| format!("打开音频输出失败: {e}"))?;
            self.sink = Some(sink);
        }
        Ok(self.sink.as_ref().unwrap())
    }

    /// 播放一次 WAV；阻塞直到播完 / 被 stop() / 被新请求打断。
    /// 返回 false 表示被打断/取消。
    fn play_once(
        &mut self,
        wav_bytes: &[u8],
        volume: f32,
        request_id: u64,
        epoch: &AtomicU64,
        playing: &Mutex<Option<Arc<rodio::Player>>>,
    ) -> Result<bool, String> {
        self.ensure_sink()?;
        let e = std::io::Cursor::new(wav_bytes.to_vec()); // Decoder 需要 Read + Seek
        let source = rodio::Decoder::try_from(e).map_err(|e| format!("WAV 解码失败: {e}"))?;
        let player = Arc::new(rodio::Player::connect_new(&self.sink.as_ref().unwrap().mixer()));
        player.set_volume(volume.clamp(0.0, 1.0));

        // 竞态防护：入槽前再确认本请求仍是最新，否则立刻退出
        {
            let mut slot = playing.lock().unwrap();
            if epoch.load(Ordering::SeqCst) != request_id { return Ok(false); }
            *slot = Some(player.clone());
        }
        player.append(source);
        player.sleep_until_end(); // 阻塞 worker；UI 侧 player.stop() 应使其提前返回

        {
            let mut slot = playing.lock().unwrap();
            // 只清掉自己的槽，避免误清新请求的 Player
            if slot.as_ref().is_some_and(|p| Arc::ptr_eq(p, &player)) { *slot = None; }
        }
        let cancelled = epoch.load(Ordering::SeqCst) != request_id;
        player.stop();
        Ok(!cancelled)
    }

    /// 可打断的停顿（10ms 粒度）
    fn pause_interruptible(&self, ms: u32, request_id: u64, epoch: &AtomicU64) {
        let deadline = Instant::now() + Duration::from_millis(ms as u64);
        while Instant::now() < deadline {
            if epoch.load(Ordering::SeqCst) != request_id { return; }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
```

> 注意：`rodio 0.23` 把旧的 `Sink` 改名为 `Player`、`OutputStream` 体系改为 `DeviceSinkBuilder`/`MixerDeviceSink`（[crate 文档示例](https://docs.rs/rodio/0.23.0/rodio/)）。网上 0.19/0.20/0.21 的 `Sink::new(&stream)` 代码**不能直接照搬**。`Player` 标 `Send + Sync`，可放进 `Arc` 供 UI 线程 `stop()`。

#### 3.4.5 worker 主循环（串行 / 重复 / 打断 / 积压丢弃）

```rust
    fn run(
        &mut self,
        rx: Receiver<Command>,
        epoch: Arc<AtomicU64>,
        playing: Arc<Mutex<Option<Arc<rodio::Player>>>>,
        snapshot: Arc<Mutex<TtsSnapshot>>,
    ) {
        while let Ok(first) = rx.recv() {
            // 排空积压：只保留最新请求（新请求会 bump epoch，旧请求本已失效）
            let mut latest = first;
            while let Ok(cmd) = rx.try_recv() { latest = cmd; }
            match latest {
                Command::Shutdown => break,
                Command::Stop => {
                    emit_state(&self.app, TtsStatusKind::Idle, None, None, None);
                }
                Command::Speak(req) => self.handle_speak(*req, &epoch, &playing, &snapshot),
            }
        }
    }

    fn handle_speak(
        &mut self,
        req: SpeakRequest,
        epoch: &AtomicU64,
        playing: &Mutex<Option<Arc<rodio::Player>>>,
        snapshot: &Mutex<TtsSnapshot>,
    ) {
        if req.text.trim().is_empty() { return; }
        if self.voice.is_none() {
            emit_error(&self.app, Some(req.request_id), "no_en_voice",
                       "未检测到英文语音，请在 Windows 设置中安装英语（美国）语音包", None);
            return;
        }
        let wav = match self.wav_for(&req.text, req.rate) {
            Ok(w) => w,
            Err(e) => {
                emit_error(&self.app, Some(req.request_id),
                           "synthesis_failed", "朗读合成失败", Some(&e));
                return;
            }
        };
        if epoch.load(Ordering::SeqCst) != req.request_id { return; }

        let total = req.repeat.max(1);
        for i in 0..total {
            if epoch.load(Ordering::SeqCst) != req.request_id { break; }
            emit_state(&self.app, TtsStatusKind::Speaking, Some(req.request_id),
                       Some(&req.text), Some((i + 1, total)));
            match self.play_once(&wav, req.volume, req.request_id, epoch, playing) {
                Ok(true) => {}
                Ok(false) => break, // 被新请求打断
                Err(e) => {
                    emit_error(&self.app, Some(req.request_id),
                               "playback_failed", "音频播放失败", Some(&e));
                    break;
                }
            }
            if i + 1 < total { self.pause_interruptible(req.pause_ms, req.request_id, epoch); }
        }
        emit_state(&self.app, TtsStatusKind::Idle, Some(req.request_id), None, None);
        let _ = snapshot;
    }

    fn wav_for(&mut self, text: &str, rate: f64) -> Result<Arc<Vec<u8>>, String> {
        let key = cache_key(text, self.voice.as_ref(), rate);
        if let Some(bytes) = self.cache.get(&key) { return Ok(bytes.clone()); }
        let path = self.cache_dir.join(&key);
        let bytes = if let Ok(b) = fs::read(&path) {
            Arc::new(b)
        } else {
            fs::create_dir_all(&self.cache_dir).map_err(|e| format!("创建缓存目录失败: {e}"))?;
            let bytes = Arc::new(self.synth_to_wav(text, rate)?);
            let tmp = path.with_extension("tmp");
            fs::write(&tmp, &bytes).map_err(|e| format!("写缓存失败: {e}"))?;
            fs::rename(&tmp, &path).map_err(|e| format!("缓存落盘失败: {e}"))?;
            bytes
        };
        if self.cache.len() > 256 { self.cache.clear(); } // 简单上限；正式实现用 LRU
        self.cache.insert(key, bytes.clone());
        Ok(bytes)
    }

    /// 预热 + 标定：合成 10 词标定句（SpeakingRate=1.0），从 WAV 时长推导 baseline_wpm。
    /// 既完成语音冷加载（预热），又为「词/分 → SpeakingRate」映射提供基准（§3.5）。
    fn prewarm_and_calibrate(&mut self) -> Result<(), String> {
        const CAL_TEXT: &str = "one two three four five six seven eight nine ten";
        let bytes = self.synth_to_wav(CAL_TEXT, 1.0)?;
        self.baseline_wpm = wav_duration_secs(&bytes)
            .filter(|d| *d > 0.5)
            .map(|d| 10.0 / (d / 60.0)); // 10 词 / 分钟数
        Ok(())
    }
```

```rust
/// 缓存 key：文本 + 语音 id + 语速（音量/音高不进 key）。DefaultHasher 跨 Rust 版本可能变化，
/// 只会造成缓存 miss，不影响正确性；如需稳定可换 sha2/fnv。
fn cache_key(text: &str, voice: Option<&VoiceInformation>, rate: f64) -> String {
    use std::hash::{Hash, Hasher};
    let voice_id = voice
        .and_then(|v| v.Id().ok())
        .map(|h| h.to_string())
        .unwrap_or_else(|| "default".to_string());
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    ("tts-v1", text, voice_id, format!("{rate:.3}")).hash(&mut hasher);
    format!("{:016x}.wav", hasher.finish())
}

/// 初始化失败时也要继续消费命令通道：逐个回错误事件，让前端得到明确反馈而不是静默。
fn reject_all(
    rx: Receiver<Command>,
    app: &tauri::AppHandle,
    code: &str,
    message: &str,
    detail: &str,
) {
    for cmd in rx {
        match cmd {
            Command::Speak(req) => emit_error(app, Some(req.request_id), code, message, Some(detail)),
            Command::Stop => emit_state(app, TtsStatusKind::Idle, None, None, None),
            Command::Shutdown => break,
        }
    }
}
```

#### 3.4.6 事件、错误码与 Tauri 命令

事件形态（对齐 `src-tauri/AGENTS.md`：`tts-state` 事件，`speaking`/`idle`/`error`）：

```jsonc
// event: "tts-state"
{ "status": "ready",  "voices": [...], "selectedVoiceId": "..." }
{ "status": "speaking", "requestId": 42, "repeatIndex": 1, "repeatTotal": 2, "text": "look forward to" }
{ "status": "idle",    "requestId": 42 }
{ "status": "error",   "requestId": 42, "code": "no_en_voice",
  "message": "未检测到英文语音，请在 Windows 设置 → 时间和语言 → 语言和区域 中添加 English (United States)，勾选“语音”可选功能后重启应用。" }
```

```rust
/// 发送状态事件（节流由前端/worker 侧按 request_id 过滤旧事件）
fn emit_state(
    app: &tauri::AppHandle,
    status: TtsStatusKind,
    request_id: Option<u64>,
    text: Option<&str>,
    repeat: Option<(u32, u32)>, // (当前第几遍, 总遍数)
) {
    use tauri::Emitter;
    let ev = TtsStateEvent {
        status,
        request_id,
        text: text.map(str::to_string),
        repeat_index: repeat.map(|(i, _)| i),
        repeat_total: repeat.map(|(_, t)| t),
        message: None,
        code: None,
    };
    let _ = app.emit(EVENT_NAME, &ev); // 前端 listen("tts-state")
}

/// 发送错误事件；detail（HRESULT/voice id 等）只写 error.log，不放进用户文案
fn emit_error(
    app: &tauri::AppHandle,
    request_id: Option<u64>,
    code: &str,
    message: &str,
    detail: Option<&str>,
) {
    use tauri::Emitter;
    let ev = TtsStateEvent {
        status: TtsStatusKind::Error,
        request_id,
        text: None,
        repeat_index: None,
        repeat_total: None,
        message: Some(message.to_string()),
        code: Some(code.to_string()),
    };
    let _ = app.emit(EVENT_NAME, &ev);
    if let Some(_detail) = detail {
        // 生产实现：写 error.log（只记录 code / voice id / 语言 / HRESULT / 文本长度，不写整句文本）
    }
}
```

命令薄层（返回 `Result<T, AppError>`，`speak_word` 永远不阻塞）：

```rust
// src-tauri/src/commands/tts.rs
#[tauri::command]
pub fn speak_word(
    state: tauri::State<'_, AppState>,
    text: String,
    repeat: Option<u32>,
) -> Result<SpeakAck, AppError> {
    let text = text.trim().to_string();
    if text.is_empty() { return Err(AppError::invalid_input("朗读文本不能为空")); }
    if text.chars().count() > 200 { return Err(AppError::invalid_input("朗读文本过长")); }
    let settings = state.tts_settings_snapshot(); // 读互斥锁，短持有
    let repeat = repeat.unwrap_or(settings.repeat).clamp(1, 5);
    let id = state.tts.speak(text, repeat, settings.pause_ms, settings.speaking_rate(), settings.volume);
    Ok(SpeakAck { request_id: id })
}

#[tauri::command]
pub fn stop_speaking(state: tauri::State<'_, AppState>) -> Result<(), AppError> {
    state.tts.stop();
    Ok(())
}

#[tauri::command]
pub fn tts_status(state: tauri::State<'_, AppState>) -> Result<TtsSnapshot, AppError> {
    Ok(state.tts.snapshot()) // webview 未就绪时前端可主动拉取，补齐事件丢失
}
```

装配（`lib.rs`）：

```rust
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let cache_dir = /* paths::data_dir().join("tts-cache")；见 §4.3 */;
            let tts = tts::spawn(app.handle().clone(), cache_dir);
            app.manage(AppState::new(tts)); // app.manage 需 use tauri::Manager
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::speak_word,
            commands::stop_speaking,
            commands::tts_status,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
```

> 说明：`snapshot` 与 `emit` 的签名在骨架里为示意；落地时把 `snapshot` 传入 `emit` 或封装到 `TtsCtx` 均可。重点是**事件 payload 带 `request_id`**，前端据此忽略旧请求的迟到事件。

### 3.5 语速映射（wpm / 0.5x–2x → `SpeakingRate`）

**结论**：`SpeechSynthesizerOptions::SetSpeakingRate` 的语义就是“相对该语音默认语速的倍数”（官方 0.5–6.0，默认 1.0，[Microsoft Learn](https://learn.microsoft.com/en-us/uwp/api/windows.media.speechsynthesis.speechsynthesizeroptions.speakingrate)），因此：

- **乘法模式（推荐 UI 直接提供 0.5x–2.0x）**：`SpeakingRate = x.clamp(0.5, 2.0)`（允许高级设置到 2.5/3.0 时，仅把上限放宽，仍落在 WinRT 的 6.0 内）。UI 上标 `x1.0 正常`、`0.5x 慢速`、`2.0x 快速`。
- **wpm 模式（兼容旧版 60–260 词/分）**：官方明确“语速不能直接换算成 wpm，因为每种语音/语言默认语速不同”（同上文档）。所以必须先**标定该语音的默认语速**：
  1. 预热时用一条已知词数的标定句（如 `"one two three four five six seven eight nine ten"`，10 词）以 `SpeakingRate=1.0` 合成；
  2. `baseline_wpm = 10 / (wav_duration_secs / 60)`（用 §3.4.3 的 WAV 时长解析，无需播放、毫秒级）；
  3. 保存到设置（`tts_rate_baseline_wpm`，按 voice id 缓存），换语音/重装语言包时重新标定；
  4. 用户设 `T wpm` → `SpeakingRate = clamp(T / baseline_wpm, 0.5, 2.0)`；显示时反向：`wpm ≈ baseline_wpm × 实际倍数`。
- **旧设置迁移**：`settings.json` 的 `tts_rate=130` 继续作为 wpm 使用；不要直接把 130 传给 `SetSpeakingRate`（WinRT 会把 130 clamp 到 6.0 → 飞快）。按上式换算，例如标定得 baseline=160 wpm 时 130 → **0.8125x**；用户可感知变化用设置页“试听 + 当前约 x 词/分”展示。
- **回退 B（SAPI）换算（仅需近似）**：SAPI 的 `SetRate(-10..10)` 是非线性刻度（0 正常）。若 WinRT 不可用，先按 `rateadjust ≈ round(10 * ln(multiplier) / ln(3))` 近似（假设 ±10 约对应 1/3x–3x），再**真机用标定句标定并微调**；不要把 SAPI 的 -10..10 直接映射成线性百分比。
- **SSML 备选**（仅当需要逐句覆盖时）：用 `<speak version="1.0" xmlns="http://www.w3.org/2001/10/synthesis" xml:lang="en-US"><prosody rate="...">text</prosody></speak>` 走 `SynthesizeSsmlToStreamAsync`。Windows 自带引擎对 SSML 的支持是子集，且官方建议 `SpeakingRate` 会与 prosody 叠加；**MVP 不用 SSML**，只在出现“同音词/缩写需要强制发音”需求时评估（SSML 注入必须转义文本）。

**建议 UI 文案**：`语速：1.0x（约 160 词/分）`，滑杆范围 0.5x–2.0x；旧版数据 60–260 范围生效。

### 3.6 音量映射

- **UI 0.0–1.0** → `rodio::Player::set_volume(v.clamp(0.0,1.0))`；合成端固定 `SetAudioVolume(1.0)`，避免双重缩放导致音质劣化。
- 旧设置 `tts_volume=0.9` 直接复用；若要更符合听感，可先线性（MVP），之后用 `v.powf(2.0)` 做等响近似（需真机主观测试）。
- 回退 B：`SetVolume((v * 100.0).round() as u16)`。
- 静音/系统音量仍由 Windows 混音器控制；播放端音量不会影响系统提示音。

### 3.7 错误处理与状态事件

| 场景 | 检测时机 | 返回/事件 | 用户可见文案（中文） | 恢复 |
| --- | --- | --- | --- | --- |
| 无英文语音 | 启动枚举 `AllVoices` 后 | `tts_state.error` + `snapshot.available=false` | “未检测到英文语音：请在 Windows 设置 → 时间和语言 → 语言和区域 → 添加 English (United States)，勾选‘语音’可选功能，然后重启应用。” | 用户装完语音包 → 重新枚举（提供“重新检测”按钮或重启 app） |
| 合成器创建失败 | worker 启动 | `error` `engine_init_failed` | “语音引擎初始化失败，朗读功能暂不可用。” | 记录 HRESULT 到 error.log；不崩溃，其余功能可用 |
| 合成失败（HRESULT） | `get()` 返回 Err | `error` `synthesis_failed` | “朗读合成失败，请稍后重试。” | 清空该条缓存；下次重试 |
| 播放失败（无设备/设备被独占） | `open_default_sink`/Decoder/Player | `error` `playback_failed` | “音频播放失败，请检查扬声器/耳机是否可用。” | 释放旧 sink，下次重建 |
| 文本为空/超长 | 命令入口 | `AppError::invalid_input` | “朗读文本不能为空/过长” | 前端表单校验同步拦截 |
| 请求被新请求/停止打断 | worker 检查 epoch | 不再上报 error；`idle`（可带取消原因字段） | 无需提示 | 正常 |

实现要求（对齐 `src-tauri/AGENTS.md`）：
- 错误只出现在**命令返回值（结构化 `AppError{code,message}`）**与 `tts-state` 事件；**不得 panic、不得 `unwrap()`**；HRESULT 等细节写入 `error.log` 的非敏感字段。
- 主线程上任何操作都不得阻塞：`speak_word` 只做参数校验 + `epoch.store` + 一次 `stop()` + `send`。
- worker 初始化失败时也必须继续消费命令通道（否则后续 `speak_word` 会静默失败），并为每个请求回一条 error 事件。

### 3.8 首次初始化延迟与缓存策略

**延迟来源与预期（需真机实测，下列为目标值）**

| 阶段 | 预期耗时（经验值，以实测为准） | 处理策略 |
| --- | --- | --- |
| worker 线程启动 + COM 初始化 | < 10 ms | `setup` 内立即 spawn，不等用户点击 |
| `SpeechSynthesizer::new()` + `AllVoices()` | 几十 ms | 启动即做；`AllVoices` 结果缓存到 snapshot |
| 首次合成（语音冷加载） | 约 100–800 ms | **预热**：启动后合成一条固定文本（如 "hello"）并丢弃；完成后 emit `ready` |
| 热合成单词/短语 | 约 20–100 ms | 实际播放前合成；配合缓存 |
| 播放启动（cpal 打开设备/缓冲） | 约 10–100 ms | 常驻 `MixerDeviceSink`，首次播放时创建后复用 |

**UI 策略**：`ready` 前禁用/置灰朗读按钮并显示“语音准备中…”（通常 <1s）；`tts_status` 命令可查询；不在窗口创建路径中等待 TTS。

**WAV 缓存**

- key = `hash(text + voice_id + rate.round(3))`（音量与音高不进 key）。用 `DefaultHasher` 亦可（跨 Rust 版本可能变，只是缓存 miss）；若要稳定，加 `sha2` 等依赖。
- 两层：内存 `HashMap`（上限 ~256 条 / 数 MB，超限清空或 LRU）+ 磁盘 `%APPDATA%\com.yuyuano.englishdictation\tts-cache\<key>.wav`（原子写入：`.tmp` + rename，对齐项目 `storage::atomic` 习惯；上限 ~200 MB / 5000 文件，启动时后台清理旧文件）。
- 收益：出题读 2 遍、用户狂点“再听一遍”时**只合成一次**；音量/语速调整中，语速变则重新合成，音量变则零成本。
- 失效：语音 id 或 `Windows` 语音包更新后 `voice_id` 变化自然 miss；app 版本升级可在 key 前加 `v1:` 前缀，避免旧格式问题；提供设置页“清空语音缓存”。

### 3.9 SAPI 回退实现要点（仅当 WinRT 合成不可用的机器）

```rust
// 草案（windows 0.62.2, feature = ["Win32_Media_Speech", "Win32_System_Com"]）
// 前提：本模块同样放在 tts-worker 线程；ISpVoice 绝不能跨线程。
use windows::core::PCWSTR;
use windows::Win32::Media::Speech::{
    ISpVoice, CLSID_SpVoice, SPF_ASYNC, SPF_PURGEBEFORESPEAK, SPVOICESTATUS,
};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};

fn sapi_worker_example(text: &str) -> windows::core::Result<()> {
    // 本线程已 CoInitializeEx(MTA)
    let voice: ISpVoice = unsafe { CoCreateInstance(&CLSID_SpVoice, None, CLSCTX_ALL)? };
    // 文本 → UTF-16（SAPI 接口收 PCWSTR；若绑定版本接受 &HSTRING 可简化）
    let mut utf16: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        voice.SetRate(0)?;              // -10..10；先标定
        voice.SetVolume(90)?;           // 0..100
        // 0.62 的 Speak 形参为 `dwflags: u32`；SPEAKFLAGS 对常量为 SPEAKFLAGS(pub i32)
        voice.Speak(PCWSTR(utf16.as_ptr()), SPF_ASYNC.0 as u32, None)?;
    }
    // 可打断轮询：epoch 变化时在【本线程】purge 并停止
    loop {
        if epoch_changed() {
            unsafe {
                let cancel = (SPF_PURGEBEFORESPEAK.0 | SPF_ASYNC.0) as u32;
                voice.Speak(PCWSTR::null(), cancel, None)?; // 中断并清空排队
            }
            break;
        }
        let mut status = SPVOICESTATUS::default();
        unsafe { voice.GetStatus(&mut status, std::ptr::null_mut())? };
        if status.dwRunningState == 0 { break; } // SPRS_DONE；常量名以绑定为准
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    Ok(())
}
```

要点与坑：
- `SPF_PURGEBEFORESPEAK` 的语义是“清空先前排队的请求再读新内容”（[SPEAKFLAGS](https://learn.microsoft.com/zh-cn/previous-versions/windows/desktop/ms717252(v=vs.85))），因此打断 = 本线程立即 `Speak(null, SPF_PURGEBEFORESPEAK|SPF_ASYNC)`；**不能从别的线程调用该 `ISpVoice`**。
- 枚举与选择语音要 `ISpObjectTokenCategory`/`ISpObjectToken`（比 WinRT 麻烦），且只能看到 Desktop 语音（见 §2.3）。
- 若绑定细节（`CLSID_SpVoice`/`SPRS_*` 常量名/`Speak` 参数类型）与草案不一致，以 `cargo doc` 与编译报错为准；`winapi` 的 `sapi51` 可作为兜底绑定。
- **SAPI 不是首选**；它更适合作为“WinRT 合成 API 在该环境初始化失败”时的一个有限回退（甚至可以先只提示用户，不做 SAPI 实现，等真机出现失败案例再加）。

### 3.10 MediaPlayer 回退（方案 A）说明

```rust
// 关键 API（0.62.2, features = ["Media_Core","Media_Playback","Media_SpeechSynthesis"])
let stream = synth.SynthesizeTextToStreamAsync(&HSTRING::from(text))?.get()?;
let source = windows::Media::Core::MediaSource::CreateFromStream(&stream, &stream.ContentType()?)?;
let player = windows::Media::Playback::MediaPlayer::new()?;
player.SetRealTimePlayback(true)?;
player.SetSource(&source)?;
let (tx, rx) = std::sync::mpsc::channel();
let _tok = player.MediaEnded(&TypedEventHandler::new(move |_, _| { let _ = tx.send(()); Ok(()) }))?;
player.Play()?;
rx.recv()?; // 等待结束（可打断性差，需要额外的取消路径）
```

坑：需要 `MediaPlayer` 生命周期管理、事件回调线程不确定、`MediaEnded`/`MediaFailed` 配对注册与移除（Qt/Rust 样例中演示了 `RemoveMediaEnded`）；暂停/恢复/切换源在打断场景下容易出现“旧事件迟到”。仅作为备选。

---

## 4. Tauri v2 / Windows 构建要点

### 4.1 前置条件（与 `docs/guides/build.md` 一致）

- Windows 11 22H2+（24H2 推荐）；**WebView2 Runtime**（Win11 自带；Win10 需 Evergreen；便携分发要保证目标机存在）。
- **MSVC 工具链**：VS 2022 Build Tools，勾选 “Desktop development with C++”（含 `link.exe`、Windows SDK）。Tauri 官方前置要求见 [Tauri Prerequisites](https://v2.tauri.app/start/prerequisites/)。
- Rust stable MSVC；**版本注意**：仓库 `docs/guides/build.md` 写 ≥1.82，但 crates.io 元数据显示 `tauri 2.13.0` 的 `rust_version = 1.92`（`rodio 0.23.0` 为 1.87）。若 CI 机器只有 1.82，要么升级 Rust，要么把 `tauri` 钉到 2.12.x（MSRV 1.90）甚至更旧；以 `cargo build` 实际报错为准并同步更新 `docs/guides/build.md`。
- Tauri v2 Windows 构建必须在 Windows 上跑（不可交叉编译到 MSVC 目标），`tauri build`/`tauri bundle` 的产物分别对应 exe/安装器。

### 4.2 `tauri build --no-bundle` 与产物

- Tauri CLI 2.x：`tauri build` = 编译 + 打包（默认按 `bundle.targets` 生成 msi/nsis）；**`tauri build --no-bundle`** = 只编译、跳过 bundle（源码中 `no_bundle: bool` 注释即 “Skip the bundling step even if `bundle > active` is `true`”，[tauri-cli 2.11.4 build.rs 文档页](https://docs.rs/tauri-cli/2.11.4/src/tauri_cli/build.rs.html)）。
- 本仓库 `package.json` 已有 `"app:build": "tauri build --no-bundle"`，产物路径 `src-tauri/target/release/english-dictation.exe`（与 `docs/guides/build.md` 一致）。
- 需要安装器时才用 `pnpm app:bundle`（NSIS；内网无 NSIS 工具链时 Tauri 会尝试下载工具链，离线环境用 `--no-bundle` 分发便携版）。
- 对“离线 TTS”而言，`--no-bundle` 不影响 TTS（系统语音不由 bundle 提供）；**但英文语音包仍是系统级前置**（见 §0.4 / §3.7）。
- 若未来目标机确实可能没有 WebView2：可在 `tauri.conf.json` 配置 `bundle.windows.webviewInstallMode`（离线安装器会让产物体积明显增大），或把系统要求收紧到 Win11。

### 4.3 Rust 侧依赖 / 状态 / 线程的推荐写法（Tauri 2）

- Cargo 依赖写法（Tauri 2 官方模板）：`tauri = { version = "2", features = [] }`；`tauri-build = { version = "2", features = [] }`（build-dependencies）；`[lib] crate-type = ["staticlib","cdylib","rlib"]`。
- **同步命令在主线程执行**（Tauri 2 的 sync command 不走异步 runtime）：因此 `speak_word` 必须是“校验 + 投递”的薄命令；任何 `IAsyncOperation::get()`、合成、播放等待、文件 IO 都只能出现在 worker 线程。
- **状态管理**：用 `app.manage(TtsService)`；`TtsService` 只含 `Sender` + `Arc<AtomicU64>` + `Arc<Mutex<Option<Arc<Player>>>>`，满足 `Send + Sync`；`SpeechSynthesizer`/`ISpVoice` 等 COM 对象**绝不进 State**。Tauri 的 `State`/`AppHandle` 均为 `Send + Sync` 克隆，适合跨线程回传事件；`AppHandle::emit` 需 `use tauri::Emitter`（[Tauri: Calling the Frontend from Rust](https://v2.tauri.app/develop/calling-frontend/)）。
- **事件 vs 命令**：事件用于 `tts-state`（播放状态/错误提示），命令用于 `speak_word`/`stop_speaking`/`tts_status`（可返回值、可做结构化错误）。事件是 JSON 字符串且无强类型，**不要用事件回传大对象**；状态快照走 `tts_status`。
- **Webview 未就绪**：worker 可能早于前端 `listen` 就 emit `ready`；因此前端挂载后主动 `invoke("tts_status")`，事件只作为增量。
- **退出**：窗口关闭/`RunEvent::Exit` 时给 worker 发 `Command::Shutdown` 并 `join`（或至少保证进程退出时不会留下仍持有音频设备的线程）。非必需但能减少“退出时设备占用/日志不落盘”问题。

**与仓库既有约定对齐（重要）**

| 仓库约定 | 本方案落地 |
| --- | --- |
| 模块 `src-tauri/src/tts/mod.rs`（[AGENTS.md](../src-tauri/AGENTS.md)） | 把 §3.4 代码整理进该模块；可拆 `synth.rs/playback.rs/cache.rs`，但对外只暴露 `TtsService` |
| 命令 `speak_word`、`stop_speaking` 等，返回 `Result<T, AppError>` | §3.4.6 的薄命令；参数校验（空/长度/repeat 上限）在命令入口做，错误码/中文文案进 `AppError` |
| 播放状态 `tts-state` 事件（`speaking`/`idle`/`error`） | 事件名/状态值按约定；payload 用 camelCase，带 `requestId` |
| 设置键 `tts_rate`（词/分）、`tts_volume`、`auto_next_delay_ms` | `tts_rate` 仍按 wpm 存（60–260 钳制），启动标定 baseline；`tts_volume` 0–1 直接用于播放端音量；重复次数建议新增 `tts_repeat`（默认 2，旧数据缺失时用默认，兼容性不丢键） |
| 数据目录 `%APPDATA%\com.yuyuano.englishdictation\` | TTS WAV 缓存放该目录下 `tts-cache\`；用 `paths.rs` 解析（测试可用 `ENGLISH_DICTATION_DATA_DIR` 覆盖），**不要硬编码路径** |
| 启动不得因 TTS 失败而崩 | worker 内错误全部收敛为事件/错误码；`get` 永远不 panic |
| 日志只记非敏感元数据 | 错误只写 code/HRESULT/voice id/语言，不写整句文本（若需排查可只写 hash/长度） |

---

## 5. 关键坑与真机验证清单

### 5.1 关键坑（按优先级）

1. **COM 套间亲和**：`ISpVoice` 在绑定上 `!Send/!Sync`；WinRT 虽标 `Send+Sync`，但本方案仍限定 worker 线程内创建/使用。**任何跨线程共享 COM 对象、或在 Tauri 命令线程直接 `get()/合成` 都是事故源**（对应旧版 pyttsx3 崩溃根因）。
2. **`.get()` 阻塞**：`IAsyncOperation::get()` 是阻塞等待；放 worker 没问题，放 UI/主线程必卡死。合成无法被“半途取消”，只能在合成完成后检查 epoch（单词级合成延迟小，可接受）。
3. **`Player::stop()` 与 `sleep_until_end()` 的交互**：UI 线程 `stop()` 后，worker 的阻塞等待**应当**立即返回；若某些 rodio/cpal 版本不返回，需改为轮询 `Player::empty()`（并注意 `empty()` 可能在尾音未播完时提前为 true）——必须写单元/真机用例覆盖（清单第 4 项）。
4. **WinRT 语音目录差异**：中文系统默认只有中文语音；Natural/OneCore 音色是否可见因 Windows 版本/安装方式而变；**不要把“系统有 TTS”等同于“有英文语音”**，启动必须枚举 `Language startsWith en`。
5. **默认尾静音**：WinRT 默认每句/标点后约 750ms 静音（官方 `SpeakingRate` 页面 Remarks），会叠加在重复朗读之间；用 `SetAppendedSilence(Min)` + 应用层 `pause_ms`（默认 800ms）控制听感，否则“读两遍”的间隔可能过长。
6. **WAV 流的读取边界**：`Size()/LoadAsync` 需校验已读字节数；`IBufferByteAccess` 的裸指针必须在拷贝后立即用完；`ContentType` 断言 `audio/wav`；长文本（>200 字符）建议限制并分段。
7. **缓存一致性**：音量不进 key；语速/语音进 key；语音包更新/换语音导致 key 变化；`.tmp` 原子 rename，防半截文件；上限清理。
8. **Tauri 命令线程**：sync command 在主线程；命令里不要 `std::thread::sleep`、不要 `join`、不要长锁；`TtsService` 的锁只围绕指针交换。
9. **构建依赖树**：`windows`/`rodio` 与 Tauri 的 wry/webview2-com 依赖可能重复 `windows` 版本；用 `cargo tree -d` 检查并对齐到树中版本，避免体积翻倍。
10. **许可证**：`windows` MIT/Apache、`rodio` MIT/Apache、**symphonia MPL-2.0**（WAV 解码器）；若项目要求纯 MIT/Apache，用 rodio `hound` feature 替代（或自写 hound 解码 + `SamplesBuffer`）。`tts` crate MIT；Piper 新上游 GPL-3.0/eSpeak GPL-3.0 需评估。

### 5.2 真机验证清单（必须在目标 Windows 上做的 8 项）

| # | 验证项 | 方法 / 期望 | 若失败 |
| --- | --- | --- | --- |
| 1 | 中文版 Win11（未装英文语音）启动 | `AllVoices` 仅 zh-CN → UI 显示 `no_en_voice` 中文提示、朗读按钮禁用、app 不崩、其他功能正常；装英文语音包并重启后恢复 | 检查错误映射/提示文案；必要时提供“重新检测” |
| 2 | 英文语音环境朗读质量 | 在装 en-US 语音的 Win11 上读 `look forward to`、`U.S.`、`2nd`、带标点句子；听连读/是否逐字母/是否中文腔；确认 `SetVoice` 显式生效（切换语音立即变化） | 检查 voice 过滤/en 选择顺序；尝试其它 en 音色 |
| 3 | 语速映射与旧版一致性 | 130 wpm 与 0.5x/1.0x/2.0x 下用秒表/录音测时长；对比旧版 `upstream` 的 130 听感；确认 60/260 两端不报错、不失控 | 重新标定 baseline；调整 clamp 与 UI 映射 |
| 4 | 打断压测 | 连续 100+ 次快速点击“播放/再听一遍”与 `stop_speaking`：无重叠声音、无 UI 卡顿、无 panic、最新请求总能出声；观察 `Player::stop()` → `sleep_until_end()` 是否 <50ms 返回 | 若阻塞不返回：改为 10ms 轮询 + `empty()`，必要时回退 MediaPlayer 并做完成语义测试 |
| 5 | 重复次数 + 停顿 | `repeat=2` 时两遍之间停顿稳定（默认 0.8s），首遍结束到第二遍开始的间隔可配置；`SetAppendedSilence(Min)` 生效（对比 Default） | 调整 pause_ms 默认；确认尾部静音策略 |
| 6 | WAV 合法性与缓存 | 缓存 `.wav` 可被 Windows Media Player/VLC 打开；连续播放同一词第二次起无合成日志（缓存命中）；清空缓存目录后自动重建；磁盘写满/只读时降级为仅内存缓存且不崩 | 检查 WAV 头部/原子写；错误路径补测 |
| 7 | 冷启动/首次点击延迟 | 从窗口创建到 `ready` 的时间；冷启动首词点击到出声 <1s（目标），热词 <300ms；`ready` 前按钮置灰 | 预热提前/把首词预合成；检查 worker 是否被 setup 阻塞 |
| 8 | 设备与打包 | 切换默认输出设备/拔耳机/系统静音后播放行为与错误事件；`pnpm app:build`（`--no-bundle`）产物在干净 Win11 上直接运行（WebView2 存在）；重复启动/退出无残留错误 | 重建 sink；在错误事件里给中文提示；检查 WebView2 前置说明 |

附加（建议做，但可放迭代）：无音频设备/音频被独占场景；睡眠唤醒后播放；多显示器/DPI 不影响（与 TTS 无关）；`cargo clippy --all-targets -- -D warnings` 与 `cargo test` 全绿（项目门禁）。

---

## 6. 来源（URL 列表）

**版本 / crate 元数据**

- crates.io: [`windows`](https://crates.io/crates/windows)（最新 0.101.0，2026-11-30；0.62.2，2025-10-06；MIT OR Apache-2.0）
- docs.rs: [`windows 0.101.0`](https://docs.rs/crate/windows/0.101.0)、[features 列表](https://docs.rs/crate/windows/0.101.0/features)
- docs.rs: [`windows-core init_mta`](https://docs.rs/windows-core/0.101.0/windows_core/fn.init_mta.html)、[`mta.rs` 源码](https://docs.rs/crate/windows-core/0.101.0/source/src/mta.rs)
- crates.io: [`tts`](https://crates.io/crates/tts)、[`tts 0.26.3`](https://docs.rs/crate/tts/0.26.3)、[WinRT 后端源码](https://docs.rs/crate/tts/0.26.3/source/src/backends/winrt.rs)、[Tts API](https://docs.rs/tts/0.26.3/tts/struct.Tts.html)
- crates.io: [`rodio`](https://crates.io/crates/rodio)、[rodio 0.23.0 crate 文档](https://docs.rs/rodio/0.23.0/rodio/)、[Player API](https://docs.rs/rodio/0.23.0/rodio/struct.Player.html)
- crates.io: [`windows_tts` 0.1.1](https://crates.io/crates/windows_tts)、[`say` 0.0.1](https://crates.io/crates/say)
- crates.io: [`tauri`](https://crates.io/crates/tauri)（2.13.0，2026-11-28）、[tauri-cli build.rs 源码（`no_bundle`）](https://docs.rs/tauri-cli/2.11.4/src/tauri_cli/build.rs.html)
- crates.io: [`sherpa-onnx` 2.0.4](https://crates.io/crates/sherpa-onnx)、[`piper-rs` 0.2.0](https://crates.io/crates/piper-rs)

**WinRT SpeechSynthesis**

- [SpeechSynthesizer](https://microsoft.github.io/windows-docs-rs/doc/windows/Media/SpeechSynthesis/struct.SpeechSynthesizer.html)
- [SpeechSynthesisStream](https://microsoft.github.io/windows-docs-rs/doc/windows/Media/SpeechSynthesis/struct.SpeechSynthesisStream.html)
- [SpeechSynthesizerOptions](https://microsoft.github.io/windows-docs-rs/doc/windows/Media/SpeechSynthesis/struct.SpeechSynthesizerOptions.html)
- [VoiceInformation](https://microsoft.github.io/windows-docs-rs/doc/windows/Media/SpeechSynthesis/struct.VoiceInformation.html)
- [SpeechAppendedSilence](https://microsoft.github.io/windows-docs-rs/doc/windows/Media/SpeechSynthesis/struct.SpeechAppendedSilence.html)
- [SpeechSynthesisStream.ContentType = audio/wav](https://learn.microsoft.com/en-us/uwp/api/windows.media.speechsynthesis.speechsynthesisstream.contenttype)、[winrt-api 源文档](https://github.com/MicrosoftDocs/winrt-api/blob/docs/windows.media.speechsynthesis/speechsynthesisstream_contenttype.md)
- [SpeakingRate（0.5–6.0，默认 1.0）](https://learn.microsoft.com/en-us/uwp/api/windows.media.speechsynthesis.speechsynthesizeroptions.speakingrate)
- [AudioVolume（0.0–1.0，默认 1.0）](https://learn.microsoft.com/en-us/uwp/api/windows.media.speechsynthesis.speechsynthesizeroptions.audiovolume)
- 合成流保存 WAV 的 Rust 样例：[Qiita: Rust で音声合成して WAV ファイルに保存する](https://qiita.com/benki/items/34672341737def1feee8)

**SAPI5**

- [windows::Win32::Media::Speech 模块索引](https://microsoft.github.io/windows-docs-rs/doc/windows/Win32/Media/Speech/index.html)
- [ISpVoice](https://microsoft.github.io/windows-docs-rs/doc/windows/Win32/Media/Speech/struct.ISpVoice.html)（`!Send`/`!Sync` 见 Auto Trait Implementations）
- [SPEAKFLAGS (SAPI 5.3)](https://learn.microsoft.com/zh-cn/previous-versions/windows/desktop/ms717252(v=vs.85))
- [SPF_PURGEBEFORESPEAK 绑定](https://microsoft.github.io/windows-docs-rs/doc/windows/Win32/Media/Speech/constant.SPF_PURGEBEFORESPEAK.html)
- [SPVOICESTATUS](https://microsoft.github.io/windows-docs-rs/doc/windows/Win32/Media/Speech/struct.SPVOICESTATUS.html)
- [CoCreateInstance](https://microsoft.github.io/windows-docs-rs/doc/windows/Win32/System/Com/fn.CoCreateInstance.html)、[CoInitializeEx](https://microsoft.github.io/windows-docs-rs/doc/windows/Win32/System/Com/fn.CoInitializeEx.html)
- Windows crate 中 `CLSID_SpVoice` 用法参考：[如何在 Rust for Windows 中查找 CLSID 及解决 COM 相关问题](https://www.volcengine.com/article/2747129)
- SAPI 5 文档（ISpVoice 概述）：[documentation.help/sapi-5](https://documentation.help/sapi-5/documentation.pdf)
- SVSF_* 为 SPF_* 的别名（winapi 绑定）：[winapi sapi51.rs](https://raw.githubusercontent.com/retep998/winapi-rs/0.3/src/um/sapi51.rs)

**Windows 语音可用性 / OneCore / Natural**

- [SO: Natural voices 与 System.Speech](https://stackoverflow.com/questions/78184469/can-i-use-the-narrator-natural-voices-added-in-windows-11-in-system-speech-synthesis)
- [SO: Windows 11 natural voices / Speech_OneCore 注册表](https://stackoverflow.com/questions/77443751/how-to-access-newly-added-natural-voices-in-powershell-after-windows-11-update)

**Tauri v2**

- [Tauri Prerequisites](https://v2.tauri.app/start/prerequisites/)
- [Tauri CLI](https://v2.tauri.app/reference/cli/)
- [Calling the Frontend from Rust（Emitter）](https://v2.tauri.app/develop/calling-frontend/)
- [Calling Rust from the Frontend（commands）](https://v2.tauri.app/develop/calling-rust/)
- [State Management](https://v2.tauri.app/develop/state-management/)
- 本仓库：[docs/guides/build.md](./guides/build.md)、[src-tauri/AGENTS.md](../src-tauri/AGENTS.md)

**离线神经 TTS（备选 C 评估依据）**

- Piper 现状与模型体积：[tts-webui 文档 #191: Piper and Piper audiobook export](https://github.com/rsxdalv/tts-webui/blob/a06dfbc4ffa73c3cd1430e2e4ddfe27f1a0662b5/documentation/core-rewrite/model-requests/191-piper-audiobook.md)
- sherpa-onnx 模型注册表（许可证元数据）：[sherpa-onnx-models crate](https://crates.io/crates/sherpa-onnx-models/1.3.1)

---

## 附录 A：旧版 pyttsx3 缺陷 → 本方案设计映射

对照 `upstream/app/tts.py`（旧版已做过“常驻 worker + 队列 + 打断”的 Python 修补，本方案在 Rust 侧把它做彻底）：

| 旧版缺陷 / 设计 | 本方案对应 |
| --- | --- |
| 引擎在主线程创建、每次播放新线程 `runAndWait()` → `run loop already started` 崩溃 | 唯一 worker 线程创建并使用全部 COM/WinRT 对象；UI 线程永不调用引擎 |
| `runAndWait()` 的 `endLoop` 被下一次命令 purge 掉 → “第二次没声音” | 不依赖阻塞式 `runAndWait`；合成与播放解耦成独立步骤，WAV 可缓存复用 |
| COM 初始化靠 import 顺序隐式完成 | worker 内**显式** `CoInitializeEx(MTA)` / `init_mta()`，线程退出 `CoUninitialize()` |
| Python `engine.stop()` 跨线程打断；`_interrupt` 事件 + 0.25s 停顿 | Rust：`epoch` 原子变量 + 共享 `Arc<Player>::stop()`；停顿改 10ms 可打断循环 |
| 重复次数：`repeat` 参数、每条 0.25s 间隔 | `repeat` 1..=5、默认 2（按设置），间隔默认 0.8s（可配置） |
| 语速：60–260 词/分（`tts_rate`，默认 130） | 继续以 wpm 存设置，启动用标定句换算成 `SpeakingRate`；UI 同时展示约 x 词/分 |
| 音量：0.0–1.0（默认 0.9） | 播放端 `Player::set_volume`（0–1）；旧值直接迁移 |
| 状态：`stateChanged("speaking"/"idle")`、`errorOccurred(str)` | Tauri `tts-state` 事件（`speaking`/`idle`/`error`）+ 结构化 `AppError`/错误码 |
| 无可用语音时只提示、不崩 | 启动枚举失败降级为 `no_en_voice`，按钮禁用、其它功能正常 |

## 附录 B：开放问题（由 lead/产品确认）

1. 是否要求“任意 Windows 机器首次启动即一定有英文声”？若是 → 需要上回退 C（几十 MB~百 MB 语音包，且许可证评审）；若否 → 按 §0.4 的“检测 + 提示”即可。
2. `settings.json` 是否新增 `tts_repeat`（默认 2）与 `tts_voice_id`（可选，指定音色）？旧键 `tts_rate`/`tts_volume` 必须保留可读写。
3. UI 语速控件最终用 **wpm（60–260）** 还是 **倍数（0.5x–2.0x）**？本报告两者都给了映射；建议设置页显示“倍数 + 约 x 词/分”双读法。
4. 是否需要“试听/测试发音”入口（`docs/guides/build.md` 故障排查已提到应用内设置页有“测试发音”）→ 直接用 `speak_word("Hello, this is a test.")` 即可。
