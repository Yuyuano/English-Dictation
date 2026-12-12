# 旧版缺陷审计与重构对照（Python/PySide6 → Rust + Tauri v2）

> 审计对象：`Yuyuano/English-Dictation`（Python 2.0.0，PySide6 + pyttsx3 + SQLite，约 1300 行）。
> 本文逐条记录**可确认缺陷**、根因、以及本仓库（3.0.0）的对应修复与验证方式。行号基于上游 `main` 分支（commit `fbda7a7`）。

## 严重缺陷（会丢数据 / 功能不可用 / 崩溃）

| ID | 位置 | 现象 | 根因 | v3 修复 | 验证 |
| --- | --- | --- | --- | --- | --- |
| B1 | `app/ui/library_editor.py:201-213` | **编辑已有词库永远保存失败**：弹窗报「保存失败：词库 'X' 已存在」 | 编辑模式仍以 `overwrite=False` 调 `repo.save()`，而 `LibraryRepository.save` 在文件存在时无条件报错 | Rust 命令层区分 `create_library`（可选 overwrite，冲突返回结构化错误并二次确认）与 `update_library`（显式覆盖） | `commands/library.rs` + 手测「编辑→改词→保存」 |
| B2 | `app/storage.py:110-138` | 带 **UTF-8 BOM** 的合法 JSON 词库被判定「不是有效的 JSON」 | `Path.read_text(encoding="utf-8")` 保留 BOM，`json.loads` 解析失败 | `storage/library.rs::strip_bom` 读取前剥离 `EF BB BF`，并补充 BOM 单测 | `storage::library::tests::tolerates_bom_root_array_and_missing_meaning` |
| B3 | `app/ui/library_editor.py:87` | 打开损坏词库时**直接抛异常崩溃**（无 try/except） | 编辑模式构造函数内 `repo.load()` 失败未处理 | 命令层统一返回 `AppError{code,message}`，前端 toast/内联错误，不崩溃 | Rust 单测 `rejects_malformed_files` |
| B4 | `app/storage.py:96-108` | 保存词库/设置**非原子**：进程崩溃或断电会留下半截 JSON，词库永久损坏 | 直接 `Path.write_text` | `storage::atomic::write_atomic`：同目录临时文件 + `fsync` + `rename`；设置/词库/导出/缓存全部走它 | `storage::atomic` 单测 + `stats`/`library` 集成测试 |
| B5 | `app/ui/theme.py:14` | `* { outline: none; }` **全局移除焦点指示**，键盘用户无法定位 | 为视觉干净牺牲可访问性 | 焦点双态规范：仅键盘 `:focus-visible` 显示 2px 外环 + 1px 内环（`base.css`），鼠标点击不出环 | 手测 Tab 遍历 + `docs/design-spec.md` §7.2 |
| B6 | `app/ui/stats_dialog.py:83-85` | 统计页读取词库失败被 `except Exception: pass` **静默吞掉** | 宽泛异常吞没 | 错误统一映射为 `AppError` 并展示；解析失败给出可读中文消息 | 手测删除词库文件后打开统计 |
| B7 | `app/config.py:60-67` | 设置保存失败**静默忽略**（`except OSError: pass`），用户以为已保存 | 同上 | `save_settings` 持久化失败返回错误并 toast；加载失败回退默认值（可容忍） | `storage::settings` 单测 + 手测只读目录 |
| B8 | `app/ui/main_window.py:404-412` | 词库**无法删除**，只能去资源管理器找文件（打包后路径不可见） | 未实现 | 词库页「删除」按钮 + 站点级二次确认；删除后统计保留 | 手测 |
| B9 | `app/tts.py:87-121` | 引擎初始化失败后 worker 静默 `continue` 丢弃请求，界面只短暂提示 | 错误只 emit 一次，后续 speak 无声无反馈 | TTS 状态快照 + `tts-state` 事件（`ready/speaking/idle/error`），禁用发音控件并显示可操作提示 | `docs/tts-research.md` §3.7；手测无英文语音机器 |

## 行为/规则缺陷

| ID | 位置 | 现象 | 根因 | v3 修复 | 验证 |
| --- | --- | --- | --- | --- | --- |
| B10 | `app/answer.py:17-29` | 全角字符（`ａｐｐｌｅ`）、零宽字符、BOM 会判错；中文标点剥离不完整 | 只处理了弯引号 + ASCII 标点 | 归一化升级：全角→半角、零宽剔除、弯引号、首尾内标点、空白折叠、大小写 | `answer.rs` 8 项单测 |
| B11 | `app/dictation.py:60-69` | 旧版在重复单词上「错词重练」会漏词/重复 | 用 `set` 去重但未保序 | `RoundResult::wrong_words` 按首次出现顺序去重（`dictation.rs`） | `wrong_words_are_deduped_in_first_seen_order` |
| B12 | `app/dictation.py:113-129` | 结束轮次后仍可提交（UI 已禁用但逻辑未拦） | 状态机未校验 | `submit()` 返回 `RoundError::Finished`，命令层转 `AppError` | `empty_deck_is_finished_immediately` |
| B13 | `app/storage.py:154-210` | 统计只有累计值，**无法回答「今天练了多少」「近 7 天趋势」** | 表结构仅 `record(lib,word,correct,total)` | 新增 `attempt` 活动日志表（受控 migration v1，`PRAGMA user_version`），并保留 `record` 兼容读写 | `daily_reports_trailing_week` / `reads_legacy_schema_file` |
| B14 | `app/storage.py` | 数据库损坏/被占用直接抛异常，应用启动即失败 | 无降级 | 打不开时降级为内存库并在 UI 提示「本次会话统计不落盘」 | 手测只读目录 |
| B15 | `app/ui/main_window.py:246-263` | 词库列表「刷新」后可能丢失当前选中词库 | 依赖行号定位 | `activeLibrary` 以名称为准，刷新后仍定位原词库 | 手测 |

## 交互与体验缺陷

| ID | 位置 | 现象 | v3 修复 |
| --- | --- | --- | --- |
| B16 | 全局 | 界面无深/浅色切换，深色为硬编码 | 设计 token 双主题 + 设置页「深色/浅色/跟随系统」+ DWM 深色标题栏 |
| B17 | 全局 | emoji 当图标（🔊 📂 ➕），随系统字体变形、不对齐 | 内置 Fluent 风格 SVG 图标组件（16/20px，`currentColor`） |
| B18 | 全局 | 列表无虚拟化，5000 词卡顿 | `@tanstack/react-virtual` 虚拟滚动（>200 行） |
| B19 | 全局 | 无键盘导航/快捷键 | `Ctrl+1..4` 切页、`Ctrl+F` 搜索、`Ctrl+R` 重听、`Enter` 提交、`Esc` 关闭浮层 |
| B20 | `main_window.py` | 单词行只有复选框可点，整行不可点 | 整行可点击切换选择，发音按钮独立 |
| B21 | `dictation_dialog.py` | 无「结束本轮」确认、无用时统计 | 结束确认对话框 + 用时显示 |
| B22 | 全局 | 无窗口级失焦视觉差异 | 焦点双态：窗口失焦时降低 scrim/描边/强调色（`data-focused`），不整体变暗 |
| B23 | 全局 | 无空状态/加载状态文案 | 每个列表/表格/页面均有空状态 + 加载态 |
| B24 | 全局 | 统计页无搜索、无排序 | 搜索 + 「薄弱优先/练习最多/A-Z」排序 |

## 架构与工程缺陷

| ID | 位置 | 问题 | v3 修复 |
| --- | --- | --- | --- |
| B25 | `app/config.py:13-22` | 数据写在 **exe 旁边**：安装到 `Program Files` 后无写权限 → 保存全部失败 | 数据目录改为 `%APPDATA%\com.yuyuano.englishdictation`（可用环境变量覆盖） |
| B26 | 全局 | 无数据库 schema 版本/迁移机制，升级只能靠 `CREATE TABLE IF NOT EXISTS` | `PRAGMA user_version` + 受控迁移列表；未来版本库拒绝打开并提示升级 |
| B27 | 全局 | 错误以裸字符串/静默异常传播，前端无法区分处理 | `AppError { code, message }` 结构化错误（8 个领域/输入/存储/TTS 变体） |
| B28 | `requirements.txt` | 依赖 Python 运行时 + PyInstaller，安装包大、启动慢、杀软误报 | Rust 单体 exe（Tauri v2 + WebView2），无 Python 运行时 |
| B29 | 全局 | 无自动化测试覆盖 UI 交互/存储边界（仅 15 个纯逻辑测试） | Rust 65 个测试（domain/storage/迁移/并发安全）+ 前端 18 个 vitest 用例 |
| B30 | 全局 | 词库名正则仅支持 ASCII + 基本 CJK，其他语言词库无法创建 | 名称校验改为 Unicode 字母/数字 + 空格/下划线/连字符，并拦截 Windows 保留名（CON/PRN…） |

## 本次重构保留的兼容契约

1. **词库格式**：`{ "words": [{ "word": "...", "meaning": "..." }] }`，UTF-8，可带 BOM；额外兼容根为数组的写法与纯字符串条目。
2. **统计库**：`record(lib_name, word, correct, total)` 主键 `(lib_name, word)` 保持可读可写；旧库直接沿用并自动补建 `attempt` 表。
3. **设置文件**：继续使用 snake_case 键 `tts_rate` / `tts_volume` / `auto_next_delay_ms`，新字段为增量键；缺失/越界自动回退。
4. **计分规则**：每题只计首次作答；答错后重写不计分；未作答跳过记一次错误；重复单词每题独立计分。
5. **迁移入口**：设置页「导入旧版数据」，可一次导入 `Libraries/*.json` 与 `stats.db`。

## 已知未修复/不作为缺陷

- 上游 `app/tts.py` 用 `startLoop/endLoop` 手动泵消息规避 pyttsx3 的 `runAndWait` purge 缺陷——这是对第三方库的**正确绕过**，不算缺陷；v3 改为 WinRT 合成 + rodio 播放，从根上移除该风险（见 `docs/tts-research.md`）。
- 上游无英文语音包时的行为（提示用户安装）是产品级取舍，v3 保留同样策略并补充「语音不可用仍可凭释义作答」的降级路径。