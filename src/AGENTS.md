# 前端指南（React + TypeScript）

> 先读根目录 `AGENTS.md`。本文覆盖 `src/` 下的组件、状态与样式约定。

## 架构

- `src/lib/ipc.ts`：**唯一**的 Tauri `invoke` 入口，所有命令都包一层带类型的函数；组件不得直接 `invoke`。
- `src/lib/tauri.ts`：Tauri 运行时检测 + 浏览器 mock 注入；`pnpm dev` 下无 Tauri 环境时使用内存 mock，保证 UI 可独立开发/截图。
- `src/lib/schemas.ts`：所有表单输入的 Zod schema（词库名、单词、释义、设置项），提交前校验。
- `src/store/`：Zustand store。跨页面共享的领域状态（词库、设置、当前听写会话）放 store；页面内 UI 状态（弹窗开关、聚焦项）用组件本地 state。
- `src/pages/`：`LibraryPage`、`DictationPage`、`StatsPage`、`SettingsPage`；`src/components/`：外壳与可复用控件。
- 路由是内存中的 `view` 枚举，不使用 URL 路由；返回栈只记录"词库列表 → 某个词库"这类必要上下文。

## 状态与数据流

- 后端是唯一事实来源：词库列表、单词、统计、设置、听写会话都从 Rust IPC 拉取；禁止在前端维护可写的第二份真相。
- 听写答题由后端返回 `SubmitResult`（`correct/scored/expected/...`），前端只渲染；"下一题/错词重练/再来一轮"全部调用后端命令获得新的 `Question`。
- 异步操作统一 try/catch → `pushToast({ kind: "error", message })`；错误对象结构固定为 `{ code, message }`。
- TTS 播放状态通过 `tts-state` 事件同步到顶栏状态点，而不是靠计时器猜测。

## 样式

- 设计 tokens 全部在 `src/styles/tokens.css`（颜色、圆角、间距、字体、动效曲线、层级）。组件样式只能引用 token 变量，**禁止**散落十六进制颜色与魔法数字。
- 样式组织：`base.css`（reset/滚动条/焦点/动效降级）、`components.css`（通用控件：按钮/输入/列表行/卡片/toast）、页面级 class 前缀（如 `.library-page`、`.dictation-page`）。
- 密度基准：行高 32px、控件高度 32px、侧栏 224px、字号 12–13px（标题例外）；具体见 `docs/design-spec.md`。
- 焦点双态：键盘 `:focus-visible` 才有 2px 焦点环；鼠标点击不显示。窗口 `data-window-focused="false"` 时降低材料对比度（见 tokens 中的 `--window-*` 变量）。
- 材料：窗口级真实亚克力由 Rust/OS 提供，HTML 根部必须保持透明；应用内次级面板才用 CSS `backdrop-filter`（且只在模态/浮层，避免大面积 GPU 模糊）。
- 必须尊重 `prefers-reduced-motion`：tokens 中动效时长在 `[data-reduce-motion="true"]` 下降为 1ms。
- 图标：内置 Fluent 风格 SVG（`src/components/Icon.tsx`），不引入整套图标库；图标尺寸 16/20px。

## 交互约定

- 全局快捷键：`Ctrl+K` 命令面板、`Ctrl+1..4` 切页、`Ctrl+R` 重听、`Enter` 提交、`Esc` 返回/关闭浮层（详见实现与 README）。
- 所有可点击元素必须可键盘到达（`button`/`a` 优先，div 点击必须补 role + Enter/Space）。
- 危险操作（删除词库、重置统计、放弃听写）必须二次确认，确认浮层内默认焦点在"取消"。
- 列表行虚拟化用 `@tanstack/react-virtual`；超过 200 行不渲染全量 DOM。

## 测试

- 纯逻辑（格式化、归一化展示、排序/筛选 helper）用 vitest 覆盖，放在同目录 `*.test.ts`。
- 组件测试暂不做（无 jsdom 依赖）；视觉/交互验证靠 `pnpm dev` + 浏览器截图 + 最终 Tauri 运行截图。
