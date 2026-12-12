# English Dictation · 英语听写练习

[![CI](https://github.com/Yuyuano/English-Dictation/actions/workflows/ci.yml/badge.svg)](https://github.com/Yuyuano/English-Dictation/actions/workflows/ci.yml)
[![Release](https://github.com/Yuyuano/English-Dictation/actions/workflows/release.yml/badge.svg)](https://github.com/Yuyuano/English-Dictation/releases/latest)

英语单词听写工具：选词库 → TTS 朗读 → 拼写 → 即时反馈 → 按「词库 × 单词」累计正确率。基于 **Rust + Tauri v2 + React 19** 重写，Windows 11 原生窗口 + 浅色 Fluent 2 设计（默认主题），**开箱即用的免费 Neural 语音**（微软 Edge 在线，断网/失败自动回退 Windows 离线语音）。

> 本项目是对 [Yuyuano/English-Dictation](https://github.com/Yuyuano/English-Dictation)（Python + PySide6）的彻底重构：领域逻辑迁到 Rust、UI 重做、修复上游全部可确认缺陷并补齐缺失能力。缺陷清单见 [`docs/bug-audit.md`](docs/bug-audit.md)。
>
> 旧版 Python 实现已归档到分支 [`archive/python-legacy`](https://github.com/Yuyuano/English-Dictation/tree/archive/python-legacy)（Git 标签 `python` 同时保留），`main` 分支为当前 Rust/Tauri v3.1 版本。

## 下载

- **最新版（推荐）**：[Releases · English Dictation](https://github.com/Yuyuano/English-Dictation/releases/latest)
  - `EnglishDictation_<version>_x64-setup.exe`：NSIS 安装包（按用户安装，无需管理员）
  - `EnglishDictation_<version>_x64-portable.exe`：免安装单文件（依赖系统 WebView2，Win11 自带）
  - `SHA256SUMS.txt`：SHA-256 校验和
- **旧版 Python 实现**：[`archive/python-legacy`](https://github.com/Yuyuano/English-Dictation/tree/archive/python-legacy) 分支 / `python` 标签

未做代码签名，首次运行可能触发 SmartScreen 提示，选择「更多信息 → 仍要运行」即可。

![词库页](docs/screenshots/library.png)

## 特性

- **词库管理**：新建 / 编辑（行内批量录入）/ 导入导出 JSON / 删除；词库列表 + 虚拟滚动单词表；按单词或释义搜索。
- **听写练习**：洗牌出题、出题自动朗读（可配 1–5 遍）、正确/错误/跳过三种反馈、答对自动进入下一题（延迟可配）、随时结束并查看结果。
- **结果页**：正确率、答对/错误/完成题数、用时、错词回顾（逐词发音）、一键**错词重练**或**再来一轮**。
- **统计**：总练习次数、正确率、已练习单词、今日练习、近 7 天活动柱状图、逐词正确率表（薄弱优先排序、搜索、正确率条、薄弱标记）、薄弱词重练、重置统计。
- **语音引擎（在线优先、离线兜底）**：
  - **微软在线语音（Edge，免费，默认）**：Neural 音色（en-US-AriaNeural 等 40+ 英文音色），无需 API Key；
  - **谷歌在线语音（免费）**；**自定义在线语音**（URL 模板，必须含 `{text}` 占位符）；
  - **Windows 离线语音**：WinRT `SpeechSynthesizer`，失败自动回退 SAPI5（如 Microsoft Zira）；
  - 在线引擎合成失败/断网时**自动回退离线引擎**并继续朗读，设置页显示回退原因，绝不阻断听写。
- **设置**：语音引擎与在线音色、系统发音人、语速（词/分）、音量、朗读次数、自动下一题延迟、是否显示释义、主题（**浅色默认** / 深色 / 跟随系统）、窗口亚克力开关、减少动效、数据目录、旧版数据导入。
- **Windows 11 原生质感**：无边框自定义标题栏、系统焦点双态、Fluent 2 设计令牌、干净的白底卡片层次、键盘完整可达；窗口材料走 DWM，系统不支持时降级为纯色。
- **离线可用**：领域逻辑、词库、统计、设置全部本地；只有在线语音需要网络，离线引擎始终可用。

| 听写 | 结果 |
| --- | --- |
| ![听写](docs/screenshots/dictation.png) | ![结果](docs/screenshots/result.png) |

| 统计 | 设置 |
| --- | --- |
| ![统计](docs/screenshots/stats.png) | ![设置](docs/screenshots/settings.png) |

| 窗口聚焦 | 窗口失焦 |
| --- | --- |
| ![聚焦](docs/screenshots/window-focused.png) | ![失焦](docs/screenshots/window-unfocused.png) |

## 技术栈

| 层 | 选型 |
| --- | --- |
| 桌面外壳 | Tauri v2（Rust，Windows-only 目标） |
| 领域逻辑 | Rust：答案归一化、听写状态机、会话、词库/统计/设置仓储（全部带单测） |
| 存储 | JSON 词库（原子写 + BOM 兼容）、SQLite（`rusqlite` bundled，旧表兼容 + 活动日志 + `user_version` 迁移）、snake_case 设置兼容 |
| 语音 | 常驻 `tts-worker` 线程 + MPS C 命令队列 + epoch 打断：Edge 在线（WebSocket + Sec-MS-GEC v2 令牌）、Google 翻译 TTS、自定义 URL；离线 WinRT 合成 WAV / SAPI5 回退；`rodio` 播放 WAV/MP3，磁盘 + 内存缓存 |
| 窗口材料 | DWM `DWMWA_SYSTEMBACKDROP_TYPE = DWMSBT_TRANSIENTWINDOW`，失败回退 `window-vibrancy` legacy acrylic，再回退纯色（系统关闭透明效果/节电/远程桌面时自动降级） |
| 前端 | React 19 + TypeScript（strict）+ Vite 8 + Zustand + Zod + `@tanstack/react-virtual` |
| 测试 | `cargo test`（102）+ `cargo clippy -D warnings`；`vitest`（18）+ `tsc --noEmit`；真机 exe 冒烟（`scripts/smoke-test.ps1`） |

## 快速开始

前置：Windows 11 + WebView2 + Rust ≥ 1.92（MSVC）+ Node ≥ 20 + pnpm。

```powershell
pnpm install
pnpm app:dev      # 完整桌面窗口（首次编译 Rust 约 3-8 分钟）
pnpm dev          # 纯浏览器预览（mock IPC，便于调 UI：http://localhost:1420）
```

构建与打包：

```powershell
pnpm app:build    # 便携 exe：src-tauri/target/release/english-dictation.exe
pnpm app:bundle   # NSIS 安装器（需网络下载 NSIS）
```

质量门禁（改代码后必须全绿）：

```powershell
pnpm typecheck && pnpm test
cd src-tauri; cargo test; cargo clippy --all-targets -- -D warnings
```

真机冒烟测试 + 窗口截图（驱动真实 exe：词库 → 听写对/错/跳过 → 结果 → 错词重练 → 统计 → 设置持久化 → 重启校验）：

```powershell
pwsh -File scripts/smoke-test.ps1                       # 截图输出到 screenshots/run
pwsh -File scripts/smoke-test.ps1 -OutDir docs/screenshots
```

## 数据与兼容

数据目录：`%APPDATA%\com.yuyuano.englishdictation\`（可用 `ENGLISH_DICTATION_DATA_DIR` 覆盖）。

```
stats.db                SQLite：record 兼容表 + attempt 活动日志
settings.json           旧版 snake_case 键兼容（tts_rate / tts_volume / auto_next_delay_ms）
                        新增 tts_engine / tts_online_voice / tts_custom_url
libraries\<名称>.json    旧版 {"words":[{word,meaning}]} 格式（支持 BOM）
tts-cache\*.wav         离线（WinRT）合成缓存，兼容旧缓存
tts-cache\edge-*.mp3    在线（Edge）合成缓存，按「引擎 + 音色 + 语速 + 文本」命名
error.log               非敏感错误元数据
```

**从旧版迁移**：设置 → 数据 → 「导入旧版数据」，选择旧目录（含 `Libraries/` 与 `stats.db`）。词库校验后导入、重名自动加后缀；统计以只读方式合并 `record` 表。

## 键盘操作

| 快捷键 | 作用 |
| --- | --- |
| `Ctrl+1..4` | 词库 / 听写 / 统计 / 设置 |
| `Ctrl+F` | 聚焦搜索（词库页、统计页） |
| `Ctrl+R` | 重听当前单词 |
| `Enter` | 提交答案 / 进入下一题 |
| `Esc` | 关闭浮层、取消搜索 |
| `Tab` / `Shift+Tab` | 键盘焦点（2px 外环 + 1px 内环） |

## 项目结构

```
src-tauri/            Rust 后端（领域、存储、TTS、命令、窗口材料）
  src/answer.rs       答案归一化（全角/弯引号/零宽/标点/空白）
  src/dictation.rs    听写轮次状态机（纯逻辑）
  src/session.rs      单次听写会话
  src/storage/        词库 JSON、SQLite 统计、设置（原子写 + 迁移）
  src/tts/mod.rs      SpeechEngine（WinRT / SAPI / Online）+ worker + 回退链 + 缓存
  src/tts/winrt.rs    WinRT SpeechSynthesizer（离线）
  src/tts/sapi.rs     SAPI5 回退（离线）
  src/tts/edge.rs     微软 Edge 在线语音（WebSocket 合成 + 音色列表）
  src/tts/gec.rs      Sec-MS-GEC v2 令牌算法（含固定向量单测）
  src/tts/online.rs   在线 provider 分发 / URL 编码 / 谷歌 / 自定义
  src/commands/       Tauri IPC 命令（薄层，统一 AppError）
  src/window_material.rs  DWM 亚克力 / 圆角 / 深色标题栏
src/                  React 前端
  lib/                IPC facade、类型、Zod schema、主题、焦点、mock
  store/              Zustand 全局状态
  components/         标题栏、侧栏、Toast、模态、图标、基础控件
  pages/              词库 / 听写 / 统计 / 设置（含各自 CSS）
  styles/             设计令牌、基础层、组件层
docs/                 设计规范、TTS 调研/在线方案、缺陷审计、构建/部署指南
scripts/gen_icon.py   应用图标生成（Pillow）
scripts/smoke-test.ps1 真机 exe 冒烟测试 + 窗口截图（CDP 驱动）
```

## 文档

- [`AGENTS.md`](AGENTS.md) — 项目总览、命令、全局护栏、上下文路由
- [`src/AGENTS.md`](src/AGENTS.md) — 前端组件/状态/样式规范
- [`src-tauri/AGENTS.md`](src-tauri/AGENTS.md) — IPC/存储/TTS 约定
- [`docs/design-spec.md`](docs/design-spec.md) — Fluent 2 设计令牌、材料、焦点双态、组件规格
- [`docs/tts-research.md`](docs/tts-research.md) — 离线 TTS（WinRT/SAPI）调研
- [`docs/tts-online-design.md`](docs/tts-online-design.md) — 在线 TTS 契约、Edge Sec-MS-GEC v2 算法、依赖理由
- [`docs/bug-audit.md`](docs/bug-audit.md) — 上游 30 项缺陷与修复对照
- [`docs/guides/build.md`](docs/guides/build.md) / [`docs/guides/deploy.md`](docs/guides/deploy.md) — 构建与发布
- [`docs/history/todo-2026-12-11.md`](docs/history/todo-2026-12-11.md) — 重构阶段待办归档

## 说明与限制

- **默认语音是在线引擎**：首次朗读需要网络；断网、接口异常或代理拦截时自动回退 Windows 离线语音（WinRT→SAPI），听写不中断。
- 微软 Edge 朗读是免费但非公开的接口：服务端会强校验 `Sec-MS-GEC` v2 令牌与 UA/版本号一致性，Edge 大版本升级后可能需要同步 `src-tauri/src/tts/edge.rs` 中的版本常量（详见 `docs/tts-online-design.md` §9）。
- 谷歌在线语音在部分网络不可达，失败时同样自动回退，不影响使用。
- 若系统未安装任何英文语音，离线回退不可用，设置页会给出可操作提示（设置 → 时间和语言 → 语言和区域 → English (United States) + 语音）。
- 窗口亚克力在关闭「透明效果」、节电模式、远程桌面下自动降级为纯色（设计保证对比度不变）。
- 仅面向 Windows 11；Windows 10 可运行但材料降级。

## License

MIT。上游项目同样为 MIT（Copyright © 2025 Yuyuan），本重构保留原许可证与署名。