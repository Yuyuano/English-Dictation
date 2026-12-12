# 后端指南（Rust + Tauri v2）

> 先读根目录 `AGENTS.md`。本文覆盖 `src-tauri/` 下的命令、存储与 TTS 约定。

## 模块布局

```
src-tauri/src/
  main.rs            进程入口（Windows subsystem 属性）
  lib.rs             Tauri Builder、插件、状态装配、命令注册、窗口特效
  error.rs           AppError（code + 中文 message，序列化给前端）
  paths.rs           数据目录解析（%APPDATA%/<identifier>，测试可用环境变量覆盖）
  models.rs          Word / LibrarySummary / LibraryDetail 等 IPC DTO
  answer.rs          答案归一化与判定（纯函数 + 单测）
  dictation.rs       听写轮次状态机（纯逻辑 + 单测，不依赖 Tauri）
  session.rs         当前听写会话（包住 DictationRound + 统计写入）
  storage/
    mod.rs           仓储装配
    atomic.rs        原子写（临时文件 + fsync + rename）
    library.rs       Libraries/*.json 读写、导入导出、名称校验
    stats.rs         SQLite（旧表结构兼容 + attempt 日志 + 受控 migration）
    settings.rs      settings.json（旧版 snake_case 字段兼容）
  tts/
    mod.rs           常驻 worker 线程 + 队列 + 打断 + 状态事件
  commands/          tauri 命令实现（薄层：校验 → 调领域/仓储 → DTO）
tests/               仓储与迁移的集成测试
```

## 命令约定

- 命令命名：`list_libraries` / `load_library` / `start_dictation` / `submit_answer` / `advance_question` / `get_round_result` / `get_stats` / `save_settings` / `speak_word` 等；一律 `snake_case` 命令名，返回 `Result<T, AppError>`。
- IPC DTO 一律 `#[serde(rename_all = "camelCase")]`；落盘的 `library.json` 保持旧版 `{ "words": [{ "word", "meaning" }] }`，`settings.json` 保持旧版 snake_case 键（`tts_rate` / `tts_volume` / `auto_next_delay_ms`）以兼容旧数据。
- 命令层不得 `unwrap()`/`expect()`；所有可预期失败映射为 `AppError` 变体并给用户可读中文消息。
- 所有路径参数只允许来自系统文件对话框（前端拿绝对路径）或内部数据目录，落盘前做名称校验，杜绝路径注入。
- 状态用 `tauri::State<AppState>`；`AppState` 内部用 `std::sync::Mutex` 保护 `Option<Session>` 与 SQLite 连接，命令内锁持有时间要短，绝不跨 `.await`/阻塞 IO 持锁。

## 听写域规则（不可回退）

- 每道题只有**首次提交**计分；答错后的继续输入是练习性重答，不计分。
- 未作答点"下一题"视为跳过，记一次错误；提前"结束"不把当前未答题计错。
- 重复单词每题独立计一道；轮次用洗牌牌堆，不得出现"随机从空列表取词"式崩溃。
- 答案归一化规则见 `answer.rs`：弯引号归一、首尾标点剥离、全角转半角、零宽字符剔除、空白合并、忽略大小写；空输入永远判错。
- 统计 upsert 用单条 `INSERT ... ON CONFLICT(lib_name, word) DO UPDATE`，并同时写 `attempt` 日志（用于今日/近 7 日统计）。

## 存储 Guardrails

- 词库写入必须原子（`storage::atomic::write_atomic`）；导入先读入内存校验通过后才写目标文件；重名自动 `_1/_2` 后缀。
- 统计库 schema 变更只允许通过 `stats.rs` 中的迁移步骤；旧版四列 `record` 表必须保持可读可写。当前版本号写入 `PRAGMA user_version`。
- 设置加载必须容错：值越界钳制、字段缺失用默认值、文件损坏回退默认且不阻塞启动；保存失败必须回报错误（不得静默）。

## TTS Guardrails

- 引擎只在常驻 worker 线程内创建与使用；主线程只通过命令通道投递请求，绝不阻塞。
- 支持打断：新请求立即停止当前播放并丢弃积压；重复朗读次数由设置控制。
- 播放状态通过 `tts-state` 事件（`speaking`/`idle`/`error`）回报；错误消息可直接展示给用户。
- 无可用语音/引擎初始化失败不得让应用崩溃，只降级并提示。

## 测试与检查

- 纯逻辑（`answer`/`dictation`/`library` 校验/`settings` 钳制/统计查询）必须有单测；`cargo test` 全绿。
- `cargo clippy --all-targets -- -D warnings` 必须无告警。
- 发布构建：`cargo build --release`（或 `pnpm app:build`），不得在 `#[cfg(debug_assertions)]` 外打开 devtools。
