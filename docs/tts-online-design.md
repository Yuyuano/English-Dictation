# 在线语音（TTS）设计与契约

> 状态：v3.1 · 2026-12-11
> 关联：`docs/tts-research.md`（WinRT/SAPI 调研）、`src-tauri/src/tts/`、`src/pages/SettingsPage.tsx`

## 1. 目标

在原有「Windows 离线语音（WinRT → SAPI 回退）」基础上新增**在线语音服务**，并作为默认选项：

| 引擎 id | 展示名 | 类型 | 说明 |
| --- | --- | --- | --- |
| `microsoft` | 微软在线语音（Edge，免费） | 在线 | **默认**。Edge「大声朗读」免费接口，Neural 音色，无需 API Key |
| `google` | 谷歌在线语音（免费） | 在线 | Google 翻译朗读接口，无需 API Key |
| `custom` | 自定义在线语音 | 在线 | 用户填写 URL 模板（必须含 `{text}` 占位符） |
| `system` | Windows 离线语音 | 离线 | WinRT `SpeechSynthesizer`，失败自动回退 SAPI5 |

要求：

1. 默认 `microsoft`，开箱即用（免费、无 Key）。
2. 任一在线引擎初始化/合成失败时，**自动回退**到离线 `system` 引擎并继续朗读，绝不阻断听写；UI 展示回退提示。
3. 全部失败时给出可读中文错误与设置指引，应用不崩溃。
4. 引擎仅在常驻 worker 线程内创建与使用；主线程不阻塞。

## 2. 配置契约（`settings.json`，旧键 snake_case 兼容）

在既有 `Settings` 上新增：

```jsonc
{
  "tts_engine": "microsoft",          // microsoft | google | custom | system，默认 microsoft
  "tts_online_voice": "en-US-AriaNeural", // 在线音色 id；null = 引擎默认英文音色
  "tts_custom_url": "https://example.com/tts?q={text}" // 仅 custom 使用；必须 http(s) 且含 {text}
}
```

- 旧版 `settings.json` 无这些键时使用默认值，不得报错。
- `sanitized()` 负责钳制/修剪；`save_settings` 额外校验 `tts_custom_url`（非法 → `AppError::invalid_input`，中文消息）。
- 自定义 URL 规则：trim 后非空、`http://` 或 `https://` 开头、包含 `{text}`、长度 ≤ 1024、不含空白字符。

## 3. IPC DTO 契约

```rust
// models.rs —— 新增字段（全部 camelCase 序列化）
pub struct TtsStatus {
    pub available: bool,
    pub engine: String,       // 人类可读，如 "微软在线语音（Edge）"
    pub kind: String,         // "microsoft" | "google" | "custom" | "system" | "none"
    pub fallback: bool,       // true = 首选引擎不可用，已回退到离线引擎
    pub online: bool,         // 当前引擎是否需要网络
    pub voices: Vec<VoiceInfo>, // 当前引擎可选音色（custom 可为空）
    pub message: Option<String>,
}
```

前端 `src/lib/types.ts` 的 `Settings` / `TtsStatus` 同步新增对应 camelCase 字段。

## 4. 运行时结构

```
TtsService (UI 线程)
  ├─ speak/stop/reconfigure → mpsc 通道
  └─ tts-worker 线程
       ├─ ComGuard (MTA)
       ├─ system: SpeechEngine（WinRT，失败 → SAPI；两者都失败则 None）
       ├─ active: SpeechEngine（system 或 online；启动时按配置创建，失败则回退）
       ├─ Sink/Cache（rodio 播放 WAV/MP3 + 内存/磁盘缓存）
       └─ Reconfigure(config)：重建首选引擎并刷新 TtsStatus
```

- `SpeechEngine` 枚举：`WinRt(WinRtEngine)` / `Sapi(SapiEngine)` / `Online(OnlineEngine)`。
- `create_engine(kind, ...)`：`system` → WinRT，失败回退 SAPI；`microsoft|google|custom` → 在线引擎，失败返回错误由 worker 回退。
- 在线合成返回 MP3 字节，经 rodio 播放（Cargo `rodio` features 增加 `mp3`）。
- 缓存键在既有 `plan::cache_key` 基础上带引擎前缀（如 `edge-<voice>-<hash>.mp3`），离线 WAV 缓存行为保持兼容。
- 事件 `tts-state`：`starting/ready/speaking/idle/error` 语义不变；引擎切换完成或回退后发一次 `ready`，状态详情由 `get_tts_status` 读取。

## 5. 微软 Edge 在线语音协议（Sec-MS-GEC v2）

- 端点：`wss://speech.platform.bing.com/consumer/speech/synthesize/readaloud/edge/v1`
- 参数：`TrustedClientToken=6A5AA1D4EAFF4E9FB37E23D68491D6F4`、`ConnectionId=<32 hex>`、
  `Sec-MS-GEC=<16 hex>-<64 hex>`、`Sec-MS-GEC-Version=2-155.0.4283.45`
- 请求头：`Origin: chrome-extension://jdiccldimpdaibmpdkjnbmckianbfold`、桌面 Edge UA、
  `Pragma: no-cache`、`Cache-Control: no-cache`
- 消息：先发 `Path:speech.config`（`outputFormat=audio-24khz-48kbitrate-mono-mp3`），再发
  `Path:ssml`（`<voice name=...><prosody rate=...>text</prosody></voice>`）；随后读取
  二进制帧（2 字节大端头长 + 头 + MP3 数据）直到文本帧 `Path:turn.end`。
- 音色列表：`GET https://speech.platform.bing.com/consumer/speech/synthesize/readaloud/voices/list?trustedclienttoken=...`，
  过滤 `Locale` 以 `en` 开头的音色；网络失败时使用内置英文音色兜底列表。

### 5.1 Sec-MS-GEC v2 令牌算法

- 时间戳：`ticks = floor(unix + 11644473600) 对 300 秒取整 * 10^7`；
  `data = f"{ticks}{TRUSTED_CLIENT_TOKEN}"`（ASCII）。
- 令牌 = `CS64(data)-SHA256'(data)`（各取大写十六进制）。
- SHA256' 为改动常量的 SHA-256（自定义 IV/轮常量/消息扩展/填充），CS64 为自制校验和。
- 参考实现（Python，逐行移植自上游 rany2/edge-tts PR #492）：`scripts/gec_v2_reference.py`。
- Rust 实现必须与参考实现**逐字符一致**，单元测试使用以下固定向量（unix 秒）：

| unix 时间戳 | 期望令牌 |
| --- | --- |
| 1735689600 | `54404AFE67C9B44A-E72E51D8B4F5F75E9A96B7E20D7877227455BC310433BD30C817CD54A1D9313E` |
| 1767225600.123 | `723A6EBC411B23BB-214991EA6B1E401F3D777A699DDDEE75E29740EA7A5DCD1007366FA1090DD267` |
| 1765450800.999 | `A6A6721CAC55AB6C-28CDA47CF5A5C6EC3589C739665E1AADDDFE36EBE6669CFAE74CAD9C9D1A6093` |
| 1700000000.5 | `2CD23A2CA0B2595A-F3C846C370E05F9CC83ACC5F995C5F5D87A4D0F14CE8936A0F902E64099E38A2` |
| 1750000000 | `B029A7426816F097-4579D112DC47FC3BF432B499C0A282F427C659474AF9BF5FA33CE2C003F9E9C2` |

## 6. 其他在线引擎

- **google**：`GET https://translate.googleapis.com/translate_tts?ie=UTF-8&client=gtx&tl=en&q=<percent-encoded>`，
  返回 MP3；文本 ≤ 200 字符（`speak_word` 已限制）。语速通过 `ttsspeed` 可选传递，失败不影响主流程。
- **custom**：`{text}` 替换为 percent-encoded 文本，`{lang}` 替换为 `en-US`；GET 后校验返回体
  （WAV 走 RIFF 校验、MP3 走 `ID3`/帧同步校验），≥ 512 字节才接受。
- 所有在线请求超时 10 秒；HTTP 状态非 2xx、空响应、格式非法都要返回结构化中文错误。

## 7. 前端契约（设置页 · 语音）

- 「语音引擎」下拉/分段控件四项，顺序：微软在线语音（推荐）→ 谷歌在线语音 → 自定义在线语音 → Windows 离线语音。
- 在线引擎下展示「在线音色」下拉（来自 `tts.voices`），自定义引擎下展示 URL 输入框（含 `{text}` 说明与校验）。
- 展示 `tts.fallback === true` 时给出警告提示（说明已回退到离线语音及原因）。
- 「试听」按钮固定可用（可用性以 `tts.available` 为准）。

## 8. 验证

- `cargo test`：GEC v2 向量、URL 编码、设置校验、引擎选择/回退纯逻辑。
- `cargo clippy --all-targets -- -D warnings` 无告警。
- 真机：设置页切换四种引擎 → 试听；断网时微软在线失败应回退离线并出提示；听写页朗读状态点正常。

## 9. 依赖理由

> 本小节只登记在线 TTS 实现新增/变更的依赖及维护注意事项，其余章节为 v3.1 契约原文。

| 依赖 | 版本 | 用途 | 理由与替代方案 |
| --- | --- | --- | --- |
| `tungstenite`（`native-tls` feature） | `0.30` | 微软 Edge「大声朗读」WebSocket 合成（`wss://speech.platform.bing.com/...`） | 阻塞式、无需 async runtime 的 WS 客户端；`native-tls` 走 Windows SChannel，复用系统根证书，避免 rustls/aws-lc-rs 的 CMake 构建链。只在 `tts-worker` 线程内使用，不进入 UI 线程。 |
| `ureq`（`native-tls` feature，`default-features = false`） | `3` | Edge 音色列表、Google 翻译 TTS、自定义 URL 模板的 HTTP GET | 体积小、阻塞式、超时/状态码可配置；关闭默认 rustls 后与 tungstenite 共用同一 native-tls（Windows 上即 SChannel），不引入第二套 TLS 栈。 |
| `rodio` 增加 `mp3` feature | `=0.23.0`（已有依赖） | 解码在线引擎返回的 MP3（Edge / Google / 自定义） | `mp3` feature 等价于 `symphonia-mp3`，与现有 WAV 播放共用 `rodio::Decoder` 与同一 `Player` 打断/重复逻辑，不新增播放依赖；在线 MP3 缓存也沿用既有 `tts-cache` 目录。 |
| `sha2` | 未新增 | — | Edge v2 令牌的 `SHA256'` 是改动初始状态/轮常量/消息扩展/填充的自定义变体，标准 `sha2` 无法复用；因此在 `src-tauri/src/tts/gec.rs` 中逐行移植参考实现（§5.1），并用固定向量锁定逐字符一致。 |

维护注意事项（实测，2026-12-11）：

- Edge read-aloud 会校验 `User-Agent` 与 `Sec-MS-GEC-Version` 的版本一致性：两者不匹配时 WebSocket 握手直接返回 `403`（空 body）。当前实现固定 `CHROMIUM_FULL_VERSION = "143.0.3650.75"`，`src-tauri/src/tts/edge.rs` 内 UA 的 `Chrome/143`、`Edg/143` 与 `Sec-MS-GEC-Version=2-143.0.3650.75` 三处必须同步修改。§5 记录的 `2-155.0.4283.45` 在本次实测中被服务端拒绝；升级 Edge 时需要重新探测可用版本对并同步本小节与 §5。
- 本机（2026-12-11）Edge 音色列表 GET 与 WS 合成均实测成功（合成 MP3 可由 rodio 解码）；Google `translate_tts` 在本机网络超时不可达，代码按要求实现并会在失败时结构化报错并回退离线引擎，需在可达网络的真机上另行验证。
- 所有在线请求在 `tts-worker` 线程内同步执行、10 秒超时；断网/失败不阻塞 UI，自动回退离线引擎并通过 `TtsStatus.fallback` 告知前端。