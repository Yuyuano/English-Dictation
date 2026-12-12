# English Dictation · Agent Guide

# Project Overview

离线优先的英语听写练习桌面应用（Windows 11）：选择词库 → TTS 朗读 → 拼写 → 即时反馈 → 按「词库 × 单词」累计正确率。核心栈：**Rust 1.82+（Tauri v2 后端）+ React 19 + TypeScript + Vite（前端）+ rusqlite/SQLite + Windows 原生 TTS + 在线 TTS（微软 Edge / 谷歌 / 自定义）**。领域逻辑（计分、答案判定、会话状态机、词库与统计持久化）全部在 Rust 侧，React 只做视图投影，通过 Tauri IPC 通信。默认主题为浅色。

## Essential Commands

- 安装依赖：`pnpm install`
- 本地开发：`pnpm dev`（仅前端浏览器预览，走 mock IPC）；`pnpm app:dev`（完整 Tauri 桌面窗口）
- 类型检查与测试：`pnpm typecheck && pnpm test`（**改代码后必须运行**）
- Rust 检查与测试：`cd src-tauri && cargo test && cargo clippy --all-targets -- -D warnings`（**改 Rust 后必须运行**）
- 一键检查：`pnpm check`（= typecheck + vitest）
- 构建 Windows 可执行文件：`pnpm app:build`（`tauri build --no-bundle`，产物 `src-tauri/target/release/english-dictation.exe`）
- 打包安装器：`pnpm app:bundle`（NSIS，产物在 `src-tauri/target/release/bundle/`）
- 图标生成：`python scripts/gen_icon.py`（需 Pillow；不要手写图标文件）

## Global Guardrails

- 禁止手动修改 `src-tauri/gen/`、`src-tauri/icons/`、`dist/`、`src-tauri/target/` 等自动生成产物；改图标请改 `scripts/gen_icon.py` 后重新生成，改权限请改 `src-tauri/capabilities/`。
- 所有外部输入必须校验：IPC 参数、导入的 JSON 词库、旧版 `stats.db`/`Libraries` 数据、`settings.json` 一律在 Rust 命令入口显式校验并返回结构化错误（`AppError { code, message }`）；前端表单先用 Zod schema（`src/lib/schemas.ts`）校验再提交，绝不信任渲染层数据，也绝不把校验失败静默吞掉。
- 禁止在日志或错误消息中打印用户敏感字段或整份词库内容；日志只记录错误码、文件名、条数等非敏感元数据。
- 修改数据库模型必须新增受控 migration（`src-tauri/src/storage/stats.rs` 中 `SCHEMA_VERSION` + 有序迁移列表），并保持对旧版 `stats.db`（`record(lib_name, word, correct, total)` 主键）的读写兼容；禁止直接改线上表结构。
- 领域逻辑（对错判定、计分、跳题、统计累加）只能存在于 Rust；前端不得自行判定对错或本地累加统计。新增/修改规则必须同时补 Rust 单元测试。
- 不新增未使用的依赖；新增依赖需在 PR/说明中给出理由。提交前必须通过 `pnpm typecheck && pnpm test` 与 `cargo test && cargo clippy --all-targets -- -D warnings`。
- 不提交 `upstream/`（旧版参考代码）、`node_modules/`、`dist/`、`src-tauri/target/`、`src-tauri/gen/` 与任何本地数据库/日志。
- UI 文案默认中文（保留英文单词与快捷键提示）；新增可见文本必须同时考虑空状态、错误态与加载态。

## Context Routing

- 前端组件、状态管理与样式规范：`src/AGENTS.md`
- 服务端 IPC 命令、存储与 TTS 架构：`src-tauri/AGENTS.md`
- 构建、运行、部署与环境变量：`docs/guides/build.md`、`docs/guides/deploy.md`
- 视觉设计规范（设计 tokens / 材料 / 焦点双态）：`docs/design-spec.md`
- 离线 TTS 实现调研与决策：`docs/tts-research.md`
- 在线 TTS（微软 Edge / 谷歌 / 自定义）契约与 Sec-MS-GEC v2 令牌：`docs/tts-online-design.md`
- 旧版缺陷审计与迁移对照：`docs/bug-audit.md`
