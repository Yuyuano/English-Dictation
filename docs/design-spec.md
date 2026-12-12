# English Dictation · UI 设计规范（Windows 11 · Tauri v2 · React）

> 版本：v1.0（2026-12-11）  
> 适用范围：`English Dictation / 英语听写练习` Windows 11 桌面端（Rust + Tauri v2 + React 19 + TypeScript + Vite）。  
> 定位：**可被直接实现的工程规范**，不是设计理念稿。所有关键数值均标注来源 URL；无法在文档环境中确认的项一律标注 **`⚠️ 需真机验证`**。  
> 关联文档：`src/AGENTS.md`（前端组件与样式约定）、`src-tauri/AGENTS.md`（IPC/存储）、`docs/guides/build.md`。

---

## 0. 实现者速览（TL;DR）

1. **主题**：**产品默认浅色**（`<html data-theme="light">`），深色用 `[data-theme="dark"]` 覆盖，另支持 `system` 跟随系统（v1.1 起调整，原深色优先方案保留在 §2.1 代码块中作为覆盖块）；所有视觉值走 CSS 自定义属性，组件 CSS 不允许写死 hex。
2. **窗口材料**：Windows 11 22H2+ 上使用 **DWM 系统级 Desktop Acrylic**（`DWMWA_SYSTEMBACKDROP_TYPE = DWMSBT_TRANSIENTWINDOW`）实现“真实 OS 模糊”；**不要用 CSS 伪造窗口玻璃**。窗口必须 `transparent: true` + `decorations: false`，页面 `html, body { background: transparent }`。
3. **CSS `backdrop-filter` 只能模糊页面内内容，永远无法模糊桌面/其他窗口**；因此只用于弹窗、Toast、命令面板等页面内浮层，且面积要小（见 §9.9）。
4. **密度**：字号 13px 为主 UI 文字，行高 28–32px，侧边栏 220px，标题栏 32px（触摸模式 48px），按钮 32px/小号 24px，图标 16px。信息密度对齐 Linear/Raycast，材料与描边对齐 Fluent 2/WinUI 3 的克制用法。
5. **焦点双态**：窗口失焦时**不要**整体 `opacity` 变暗（会连 OS 模糊一起变）；通过 `html[data-focused="false"]` 只改 CSS 变量（scrim、描边、文字、强调色、标题栏按钮），并把焦点事件由 Tauri `onFocusChanged` 同步到 DOM。
6. **控件四态**：`default / hover / active(pressed) / focus-visible`；键盘 Tab 显示 2px 外环 + 1px 内环（外环 `outline` 2px、offset 1px；内环 `inset box-shadow` 1px），鼠标点击不显示 focus ring（`:focus-visible` + `:focus { outline: none }`）；输入框例外：鼠标点击也显示 accent 边框（但不出环）。
7. **主色/语义色**取 Fluent 2 token：品牌 `#479EF5`（深）/`#0F6CBD`（浅），成功 `#54B054`/`#0E700E`，警告 `#FAA06B`/`#BC4B09`，危险 `#DC626D`/`#B10E1C`，信息用品牌蓝。
8. **字体**：`Segoe UI Variable Text`（12–19px）/`Display`（≥20px）/`Small`（10–11px），中文回退 `Microsoft YaHei UI`；数字一律 `font-variant-numeric: tabular-nums`。
9. **动效**：只用 Fluent 2 的 duration/curve token（50–400ms），不做弹跳、不做发光动画；`prefers-reduced-motion: reduce` 时全部降为瞬时。
10. **风险点**：WebView2 透明窗口的 ghost titlebar 回归（144.x）、`data-tauri-drag-region` 双击还原尺寸 bug、DWM 失焦是否自动回退 solid、无边框窗口 7–8px 非客户区黑边、`noRedirectionBitmap` 与 DWM backdrop 的兼容性——全部在 §12 列出并附验证方法。

---

## 1. 设计原则

### 1.1 克制（Restraint）

- 一个界面只有 1 个强调色（accent），且只用于：主操作按钮、当前导航指示、正确率进度、键盘焦点环。其余一律走中性色层级。
- 不用渐变装饰、不用发光（hover 不发光）、不用彩色阴影；阴影只给真正浮起的层（模态、Toast、下拉、命令面板）。
- 1px 描边承担 90% 的结构分隔；只有在需要“浮起”时才用阴影（Fluent elevation 逻辑）。
- 语义色只出现在**文字/图标/1px 描边/低透明度底**上，不铺大面积高饱和色块。
- 来源：Fluent 2 材料与层级指引（[Acrylic 使用建议](https://learn.microsoft.com/en-us/windows/apps/design/style/acrylic)：不要在大面积背景上使用 desktop acrylic、不要叠多层 acrylic、不要在 acrylic 上放强调色文字）；[Linear 设计原则：line over depth，结构不用阴影](https://linear.app/now/how-we-redesigned-the-linear-ui)。

### 1.2 密度（Density）

- 桌面工具以「一屏内完成当前任务」为目标：默认窗口 1180×760，最小 960×600；列表行 28–32px，字号 13px，间距以 4px 为基（Fluent spacing token 4/8/12/16 为主，见 §4）。
- 分组用 8px/12px 空白 + 12px 分组标题（而不是每条都加分割线）；只允许一种 1px 分隔线。
- 数字右对齐 + `tabular-nums`；标签、图标、控件在同一水平线上严格对齐（Linear 重设计的核心命题就是 sidebar 对齐）。
- 参照：Linear/Raycast 的紧凑行高与 12–13px UI 字号区间（社区拆解与产品截图，见 §11 来源表），并非 Fluent 官方 token；我们把它作为 **产品级 density token**（13px/18px）并只在列表、导航、表格中使用。

### 1.3 材料（Material）

- **窗口底材只有一种**：OS 级 Acrylic（DWM system backdrop），由 DWM 模糊桌面壁纸与身后窗口；我们的 CSS 只在其上叠加**半透明 scrim + chrome 面板**，绝不试图用 CSS 模仿桌面模糊。
- 浮层（模态、命令面板、Toast、下拉）与窗口底材解耦：它们是页面内浮层，可用 CSS `backdrop-filter` 模糊**页面内容**；视觉目标一致（磨砂、低饱和、1px 描边、8–12px 圆角）。
- 噪点只加在“纯 CSS 玻璃层”和“非亚克力降级纯色层”上；OS Acrylic 自身已带噪点，不重复叠加。
- 降级必须体面：关闭“透明效果”、节电模式、远程桌面、低端 GPU、Win10/不支持 DWM backdrop 时，以 `--surface-window-fallback` 纯色 + 相同的描边/文字层级呈现，不出现黑块/透明空洞。
- 来源：[Acrylic material](https://learn.microsoft.com/en-us/windows/apps/design/style/acrylic)、[Mica material](https://learn.microsoft.com/en-us/windows/apps/design/style/mica)、[System backdrops](https://learn.microsoft.com/en-us/windows/apps/develop/ui/system-backdrops)、[DWM_SYSTEMBACKDROP_TYPE](https://learn.microsoft.com/en-us/windows/win32/api/dwmapi/ne-dwmapi-dwm_systembackdrop_type)。

### 1.4 焦点双态（Focus Dual-State）

- **窗口级**：激活时材料更透（看到更多 OS 模糊），失焦时材料更实、描边更弱、标题/图标降一级文字色、强调色降饱和；同时依赖 OS 的 inactive 降级（Windows 文档说明 background acrylic 在窗口失焦时会回退为纯色）。两者叠加时以 CSS token 校准，避免过度变暗。
- **控件级**：hover 与 focus-visible 是两套独立视觉语言：hover = 背景 tint 6%（100ms），focus-visible = 双环（2px 外 + 1px 内，立即出现，无动画），两者可同时存在但 hover 背景不得吞掉 focus ring。
- 键盘优先：所有可交互控件可 Tab 到达；列表采用 roving tabindex + 方向键；关闭鼠标 `:focus` 环，保留输入框的 focus 边框。
- 来源：[High Visibility Focus Visuals（2px 主环 + 1px 副环，默认 margin 1px）](https://learn.microsoft.com/en-us/windows/apps/develop/input/guidelines-for-visualfeedback)、[Fluent colorStrokeFocus1/Focus2](https://storybooks.fluentui.dev/react//llms/theme-colors.txt)、[` :focus-visible`](https://developer.mozilla.org/en-US/docs/Web/CSS/:focus-visible)。

### 1.5 可读性优先（Legibility & A11y）

- 正文文字对比度 ≥ 4.5:1，大字号（≥18px）≥ 3:1；焦点指示器与相邻色 ≥ 3:1（WCAG 2.1 SC 1.4.11）。
- acrylic 不能以“好看”牺牲可读性：正文区域 scrim 不透明度不低于 §5 表值；不在丙烯面上放 accent 文字/超链接（Fluent 明确不建议）。
- 所有动效都有 reduced-motion 降级；所有图标有 `aria-label`；错误信息不只靠颜色，必须带文字/图标。

---

## 2. 设计令牌（CSS 自定义属性，可直接复制）

> 命名规则：`--surface-*`（背景层）、`--text-*`、`--stroke-*`、`--accent-*`、`--status-*`、`--radius-*`、`--space-*`、`--size-*`、`--duration-*`、`--ease-*`、`--shadow-*`。  
> 深色 token 的基准来自 Fluent UI v9 / Fluent 2 颜色 token（[Theme Colors](https://storybooks.fluentui.dev/react//llms/theme-colors.txt)、[Fluent 2 Color Tokens](https://fluent2.microsoft.design/color-tokens/)），并按 acrylic 上的实际观感做了 alpha 化处理；浅色同理。

### 2.1 主题令牌（v1.1 起浅色为产品默认）

> 实现说明（2026-12-12）：`src/styles/tokens.css` 已将浅色块提升为 `:root` 默认，
> 深色块改为 `[data-theme="dark"]` 覆盖；两套 token 的变量名与取值保持不变。
> 标题栏/侧栏/卡片按参考项目（浅色 Fluent）克制化：1px 极淡描边 + 8px 圆角 + 极淡阴影。
> 下表保持 v1.0 的「深色块 + 浅色覆盖块」书写顺序，实现时把两块顺序对调即可。

```css
/* =========================================================
   English Dictation · Tokens
   v1.1：浅色为产品默认（:root / data-theme="light"），
   深色通过 [data-theme="dark"] 覆盖；组件 CSS 只消费变量，禁止硬编码颜色。
   ========================================================= */
:root,
:root[data-theme="dark"] {
  color-scheme: dark;

  /* ---------- 1) 窗口 / 材料层 ---------- */
  /* 降级纯色（DWM backdrop 不可用、关闭透明效果、节电模式时） */
  --surface-window-fallback: #141518;
  /* 窗口 scrim：叠在 OS Acrylic 之上，alpha 越低越透（active 更透） */
  --surface-window: rgba(18, 19, 23, 0.52);
  --surface-window-inactive: rgba(18, 19, 23, 0.74);
  /* 常驻 chrome（标题栏/侧边栏）：比内容区更实，保证文字对比度 */
  --surface-chrome: rgba(23, 24, 29, 0.62);
  --surface-chrome-inactive: rgba(23, 24, 29, 0.80);
  /* 内容面板（列表容器、答题卡外壳） */
  --surface-panel: rgba(27, 28, 34, 0.78);
  --surface-panel-solid: #1b1c22;
  /* 卡片 / 悬浮行 / 输入区 */
  --surface-card: rgba(31, 32, 39, 0.84);
  --surface-card-hover: rgba(38, 40, 48, 0.88);
  --surface-input: rgba(255, 255, 255, 0.045);
  --surface-input-focus: rgba(255, 255, 255, 0.065);
  --surface-input-disabled: rgba(255, 255, 255, 0.025);
  /* 交互态叠加层（用于任何 hover/pressed） */
  --surface-hover: rgba(255, 255, 255, 0.06);
  --surface-pressed: rgba(255, 255, 255, 0.10);
  --surface-selected: rgba(71, 158, 245, 0.14);
  --surface-selected-hover: rgba(71, 158, 245, 0.20);
  --surface-disabled: rgba(255, 255, 255, 0.03);
  /* 模态遮罩 / 浮层 */
  --surface-overlay: rgba(8, 9, 12, 0.56);
  /* CSS 玻璃浮层（仅用于页面内浮层，见 §5.2） */
  --surface-glass: rgba(26, 27, 33, 0.78);
  --surface-glass-strong: rgba(22, 23, 28, 0.90);

  /* ---------- 2) 文字 ---------- */
  --text-primary: #f2f3f5;
  --text-secondary: #b7bac2;
  --text-tertiary: #8a8f98;      /* 与 Linear 的次级文字一致，用于时间/计数/提示 */
  --text-disabled: #5c5f68;
  --text-inverse: #141518;
  --text-on-accent: #ffffff;
  --text-link: #479ef5;
  --text-title: var(--text-primary);      /* 失焦时被覆盖为 tertiary */

  /* ---------- 3) 描边 / 分隔 ---------- */
  --stroke-strong: rgba(255, 255, 255, 0.18);
  --stroke-default: rgba(255, 255, 255, 0.10);
  --stroke-subtle: rgba(255, 255, 255, 0.06);
  --stroke-divider: rgba(255, 255, 255, 0.07);
  --stroke-control: rgba(255, 255, 255, 0.14);
  --stroke-control-hover: rgba(255, 255, 255, 0.22);
  --stroke-disabled: rgba(255, 255, 255, 0.06);
  --stroke-inner-edge: rgba(255, 255, 255, 0.08); /* 窗口内侧 1px，与壁纸分离 */
  /* 焦点环：深色主题 = 外白 2px + 内黑 1px（Fluent colorStrokeFocus2/1） */
  --stroke-focus-outer: #ffffff;
  --stroke-focus-inner: #000000;

  /* ---------- 4) 强调色（Fluent 2 brand） ---------- */
  --accent-fg: #479ef5;                 /* 深色品牌前景 */
  --accent-fg-hover: #62abf5;
  --accent-fg-pressed: #2886de;
  --accent-fill: #115ea3;               /* 主按钮背景（深色） */
  --accent-fill-hover: #0f6cbd;
  --accent-fill-pressed: #0c3b5e;
  --accent-fill-disabled: #2a3b4d;      /* 失能主按钮（不作为可点击） */
  --accent-subtle: rgba(71, 158, 245, 0.14);
  --accent-subtle-hover: rgba(71, 158, 245, 0.20);
  --accent-border: rgba(71, 158, 245, 0.42);
  --accent-inactive: #7aa9d6;           /* 失焦时强调色的降饱和版本 */

  /* ---------- 5) 语义色 ---------- */
  --success-fg: #54b054;
  --success-bg: rgba(16, 124, 16, 0.14);
  --success-border: rgba(84, 176, 84, 0.36);
  --warning-fg: #faa06b;
  --warning-bg: rgba(247, 99, 12, 0.14);
  --warning-border: rgba(250, 160, 107, 0.36);
  --danger-fg: #dc626d;
  --danger-bg: rgba(197, 15, 31, 0.16);
  --danger-border: rgba(220, 98, 109, 0.40);
  --danger-fill: #c50f1f;
  --danger-fill-hover: #b10e1c;
  --danger-fill-pressed: #960b18;
  --info-fg: #479ef5;
  --info-bg: rgba(71, 158, 245, 0.12);
  --info-border: rgba(71, 158, 245, 0.30);

  /* ---------- 6) 滚动条 ---------- */
  --scrollbar-thumb: rgba(255, 255, 255, 0.22);
  --scrollbar-thumb-hover: rgba(255, 255, 255, 0.34);
  --scrollbar-thumb-active: rgba(255, 255, 255, 0.42);

  /* ---------- 7) 阴影 / 浮起 ---------- */
  /* Fluent elevation shadow tokens（深色列） */
  --shadow-2: 0 0 2px rgba(0, 0, 0, 0.24), 0 1px 2px rgba(0, 0, 0, 0.28);
  --shadow-4: 0 0 2px rgba(0, 0, 0, 0.24), 0 2px 4px rgba(0, 0, 0, 0.28);
  --shadow-8: 0 0 2px rgba(0, 0, 0, 0.24), 0 4px 8px rgba(0, 0, 0, 0.28);
  --shadow-16: 0 0 2px rgba(0, 0, 0, 0.24), 0 8px 16px rgba(0, 0, 0, 0.28);
  --shadow-28: 0 0 8px rgba(0, 0, 0, 0.24), 0 14px 28px rgba(0, 0, 0, 0.28);
  --shadow-64: 0 0 8px rgba(0, 0, 0, 0.24), 0 32px 64px rgba(0, 0, 0, 0.28);
  /* 主按钮 hover 不加发光；仅“正在朗读”状态用一次性的环 */
  --shadow-speaking: 0 0 0 1px rgba(71, 158, 245, 0.50), 0 0 16px rgba(71, 158, 245, 0.20);

  /* ---------- 8) 几何 / 间距 / 尺寸 ---------- */
  --radius-xs: 2px;
  --radius-sm: 4px;
  --radius-md: 6px;
  --radius-lg: 8px;
  --radius-xl: 12px;
  --radius-window: 8px;
  --radius-pill: 9999px;

  --space-2xs: 2px;
  --space-xs: 4px;
  --space-s: 8px;
  --space-m: 12px;
  --space-l: 16px;
  --space-xl: 20px;
  --space-2xl: 24px;
  --space-3xl: 32px;
  --space-4xl: 40px;

  --size-titlebar: 32px;          /* 标准 caption 高度；触摸模式改 48px */
  --size-titlebar-touch: 48px;
  --size-caption-btn-w: 46px;     /* Windows 11 三键标准宽度 */
  --size-caption-glyph: 10px;     /* 三键字形 10 × 10 */
  --size-sidebar: 220px;          /* 可调 200–240px */
  --size-row-nav: 28px;
  --size-row-word: 32px;
  --size-row-library: 44px;
  --size-row-settings: 44px;
  --size-row-table: 32px;
  --size-control: 32px;           /* 默认按钮/输入框/选择器 */
  --size-control-sm: 24px;
  --size-control-lg: 40px;
  --size-icon: 16px;
  --size-icon-btn: 28px;
  --size-icon-lg: 20px;
  --size-checkbox: 16px;
  --size-hit-min: 24px;           /* 鼠标最小命中区；触摸 44px+ */

  /* ---------- 9) 字体 ---------- */
  --font-ui: "Segoe UI Variable Text", "Segoe UI Variable", "Segoe UI",
    "Microsoft YaHei UI", "Microsoft YaHei", system-ui, -apple-system, sans-serif;
  --font-display: "Segoe UI Variable Display", var(--font-ui);
  --font-small: "Segoe UI Variable Small", "Segoe UI Variable Text", var(--font-ui);
  --font-mono: "Cascadia Mono", "Cascadia Code", Consolas, "Courier New", monospace;

  /* ---------- 10) 动效（见 §6） ---------- */
  --duration-ultra-fast: 50ms;
  --duration-faster: 100ms;
  --duration-fast: 150ms;
  --duration-normal: 200ms;
  --duration-gentle: 250ms;
  --duration-slow: 300ms;
  --duration-slower: 400ms;
  --duration-ultra-slow: 500ms;         /* 定义但禁止使用 */
  --ease-linear: cubic-bezier(0, 0, 1, 1);
  --ease-easy-ease: cubic-bezier(0.33, 0, 0.67, 1);
  --ease-easy-ease-max: cubic-bezier(0.8, 0, 0.2, 1);
  --ease-decelerate-min: cubic-bezier(0.33, 0, 0.1, 1);
  --ease-decelerate-mid: cubic-bezier(0, 0, 0, 1);
  --ease-decelerate-max: cubic-bezier(0.1, 0.9, 0.2, 1);
  --ease-accelerate-min: cubic-bezier(0.8, 0, 0.78, 1);
  --ease-accelerate-mid: cubic-bezier(1, 0, 1, 1);
  --ease-accelerate-max: cubic-bezier(0.9, 0.1, 1, 0.2);
}

/* ==================== 浅色主题 ==================== */
:root[data-theme="light"] {
  color-scheme: light;

  --surface-window-fallback: #f3f3f3;
  --surface-window: rgba(252, 252, 252, 0.60);
  --surface-window-inactive: rgba(252, 252, 252, 0.82);
  --surface-chrome: rgba(248, 248, 248, 0.76);
  --surface-chrome-inactive: rgba(248, 248, 248, 0.88);
  --surface-panel: rgba(252, 252, 252, 0.88);
  --surface-panel-solid: #ffffff;
  --surface-card: rgba(255, 255, 255, 0.92);
  --surface-card-hover: #fafafa;
  --surface-input: rgba(0, 0, 0, 0.035);
  --surface-input-focus: rgba(0, 0, 0, 0.05);
  --surface-input-disabled: rgba(0, 0, 0, 0.02);
  --surface-hover: rgba(0, 0, 0, 0.045);
  --surface-pressed: rgba(0, 0, 0, 0.08);
  --surface-selected: rgba(15, 108, 189, 0.10);
  --surface-selected-hover: rgba(15, 108, 189, 0.14);
  --surface-disabled: rgba(0, 0, 0, 0.03);
  --surface-overlay: rgba(0, 0, 0, 0.32);
  --surface-glass: rgba(252, 252, 252, 0.82);
  --surface-glass-strong: rgba(250, 250, 250, 0.94);

  --text-primary: #242424;
  --text-secondary: #424242;
  --text-tertiary: #616161;
  --text-disabled: #bdbdbd;
  --text-inverse: #ffffff;
  --text-on-accent: #ffffff;
  --text-link: #0f6cbd;
  --text-title: var(--text-primary);

  --stroke-strong: rgba(0, 0, 0, 0.18);
  --stroke-default: rgba(0, 0, 0, 0.10);
  --stroke-subtle: rgba(0, 0, 0, 0.06);
  --stroke-divider: rgba(0, 0, 0, 0.07);
  --stroke-control: rgba(0, 0, 0, 0.14);
  --stroke-control-hover: rgba(0, 0, 0, 0.22);
  --stroke-disabled: rgba(0, 0, 0, 0.06);
  --stroke-inner-edge: rgba(0, 0, 0, 0.08);
  /* 浅色主题 = 外黑 2px + 内白 1px（Fluent colorStrokeFocus2/1） */
  --stroke-focus-outer: #000000;
  --stroke-focus-inner: #ffffff;

  --accent-fg: #0f6cbd;
  --accent-fg-hover: #115ea3;
  --accent-fg-pressed: #0c3b5e;
  --accent-fill: #0f6cbd;
  --accent-fill-hover: #115ea3;
  --accent-fill-pressed: #0c3b5e;
  --accent-fill-disabled: #b9d2e8;      /* 失能主按钮（浅色） */
  --accent-subtle: rgba(15, 108, 189, 0.08);
  --accent-subtle-hover: rgba(15, 108, 189, 0.14);
  --accent-border: rgba(15, 108, 189, 0.32);
  --accent-inactive: #4a7fb5;

  --success-fg: #0e700e;
  --success-bg: rgba(16, 124, 16, 0.10);
  --success-border: rgba(14, 112, 14, 0.28);
  --warning-fg: #bc4b09;
  --warning-bg: rgba(247, 99, 12, 0.10);
  --warning-border: rgba(188, 75, 9, 0.28);
  --danger-fg: #b10e1c;
  --danger-bg: rgba(197, 15, 31, 0.08);
  --danger-border: rgba(177, 14, 28, 0.28);
  --danger-fill: #c50f1f;
  --danger-fill-hover: #b10e1c;
  --danger-fill-pressed: #960b18;
  --info-fg: #0f6cbd;
  --info-bg: rgba(15, 108, 189, 0.08);
  --info-border: rgba(15, 108, 189, 0.26);

  --scrollbar-thumb: rgba(0, 0, 0, 0.20);
  --scrollbar-thumb-hover: rgba(0, 0, 0, 0.32);
  --scrollbar-thumb-active: rgba(0, 0, 0, 0.42);

  --shadow-2: 0 0 2px rgba(0, 0, 0, 0.12), 0 1px 2px rgba(0, 0, 0, 0.14);
  --shadow-4: 0 0 2px rgba(0, 0, 0, 0.12), 0 2px 4px rgba(0, 0, 0, 0.14);
  --shadow-8: 0 0 2px rgba(0, 0, 0, 0.12), 0 4px 8px rgba(0, 0, 0, 0.14);
  --shadow-16: 0 0 2px rgba(0, 0, 0, 0.12), 0 8px 16px rgba(0, 0, 0, 0.14);
  --shadow-28: 0 0 8px rgba(0, 0, 0, 0.12), 0 14px 28px rgba(0, 0, 0, 0.14);
  --shadow-64: 0 0 8px rgba(0, 0, 0, 0.12), 0 32px 64px rgba(0, 0, 0, 0.14);
  --shadow-speaking: 0 0 0 1px rgba(15, 108, 189, 0.45), 0 0 16px rgba(15, 108, 189, 0.18);
}

/* ==================== 窗口焦点双态（§7） ====================
   由 Tauri onFocusChanged / DOM focus/blur 同步到 <html data-focused>。
   只改变量，不要整体 opacity（会把 OS 模糊一起压暗）。
   ============================================================ */
:root[data-focused="false"] {
  --surface-window: var(--surface-window-inactive);
  --surface-chrome: var(--surface-chrome-inactive);
  --text-title: var(--text-tertiary);
  --stroke-default: var(--stroke-subtle);
  --stroke-control: var(--stroke-disabled);
  --stroke-control-hover: var(--stroke-default);
  --accent-fg: var(--accent-inactive);
  --accent-fill: #2f4d6e;                 /* 失焦主按钮：降饱和，仍可辨认可点击 */
  --accent-subtle: rgba(113, 145, 178, 0.10);
}
:root[data-focused="false"][data-theme="light"] {
  --accent-fill: #a8c4dd;
  --accent-subtle: rgba(15, 108, 189, 0.06);
}
```

**别名说明**（供组件消费，语义化别名指向上面 token）：

```css
:root {
  --bg-window: var(--surface-window);
  --bg-chrome: var(--surface-chrome);
  --bg-panel: var(--surface-panel);
  --bg-card: var(--surface-card);
  --bg-input: var(--surface-input);
  --bg-hover: var(--surface-hover);
  --bg-pressed: var(--surface-pressed);
  --bg-selected: var(--surface-selected);
  --bg-overlay: var(--surface-overlay);
  --fg-1: var(--text-primary);
  --fg-2: var(--text-secondary);
  --fg-3: var(--text-tertiary);
  --fg-disabled: var(--text-disabled);
  --line-1: var(--stroke-strong);
  --line-2: var(--stroke-default);
  --line-3: var(--stroke-subtle);
  --line-divider: var(--stroke-divider);
  --line-control: var(--stroke-control);
  --focus-outer: var(--stroke-focus-outer);
  --focus-inner: var(--stroke-focus-inner);
}
```

### 2.2 Fluent 对照速查（深色/浅色原始 token → 本规范用途）

| Fluent 2 token | Light | Dark | 本规范用途 |
|---|---|---|---|
| `colorNeutralBackground1` | `#FFFFFF` | `#292929` | 卡片/输入底的参考（我们改用 alpha 化 `--surface-card`） |
| `colorNeutralBackground2` | `#FAFAFA` | `#1F1F1F` | 侧栏/面板参考 |
| `colorNeutralBackground3` | `#F5F5F5` | `#141414` | 窗口降级纯色参考 |
| `colorNeutralForeground1` | `#242424` | `#FFFFFF` | `--text-primary` 的基准 |
| `colorNeutralForeground2` | `#424242` | `#D6D6D6` | `--text-secondary` |
| `colorNeutralForeground3` | `#616161` | `#ADADAD` | 次级/提示文字（我们取 `#8A8F98` 做更冷的灰） |
| `colorNeutralForegroundDisabled` | `#BDBDBD` | `#5C5C5C` | `--text-disabled` |
| `colorNeutralStroke1` | `#D1D1D1` | `#666666` | 1px 控件描边基准 |
| `colorNeutralStroke2` | `#E0E0E0` | `#525252` | 分隔线基准 |
| `colorNeutralStroke3` | `#F0F0F0` | `#3D3D3D` | 弱分隔基准 |
| `colorBrandBackground` | `#0F6CBD` | `#115EA3` | `--accent-fill` |
| `colorBrandBackgroundHover` | `#115EA3` | `#0F6CBD` | `--accent-fill-hover` |
| `colorBrandBackgroundPressed` | `#0C3B5E` | `#0C3B5E` | `--accent-fill-pressed` |
| `colorBrandForeground1` | `#0F6CBD` | `#479EF5` | `--accent-fg` |
| `colorBrandForeground1Hover` | `#115EA3` | `#62ABF5` | `--accent-fg-hover` |
| `colorBrandForeground1Pressed` | `#0F548C` | `#2886DE` | `--accent-fg-pressed` |
| `colorStatusSuccessForeground1` | `#0E700E` | `#54B054` | `--success-fg` |
| `colorStatusWarningForeground1` | `#BC4B09` | `#FAA06B` | `--warning-fg` |
| `colorStatusDangerForeground1` | `#B10E1C` | `#DC626D` | `--danger-fg` |
| `colorStatusDangerBackground3` | `#C50F1F` | `#C50F1F` | `--danger-fill` |
| `colorStrokeFocus1` | `#FFFFFF` | `#000000` | `--stroke-focus-inner` |
| `colorStrokeFocus2` | `#000000` | `#FFFFFF` | `--stroke-focus-outer` |

来源：[Fluent UI v9 Theme Colors（Light/Dark 全表）](https://storybooks.fluentui.dev/react//llms/theme-colors.txt)、[Fluent 2 Color Tokens](https://fluent2.microsoft.design/color-tokens/)。  
**注**：Fluent 2 官方颜色页给出的 token 是设计系统别名，落到 Fluent UI v9 的具体 hex 以上表为准（两处一致）。

---

## 3. 字体与排版阶梯

### 3.1 字体族与回退链

| 令牌 | 值 | 用途 |
|---|---|---|
| `--font-display` | `"Segoe UI Variable Display", "Segoe UI Variable", "Segoe UI", "Microsoft YaHei UI", "Microsoft YaHei", system-ui, sans-serif` | ≥20px 的标题、结果页大数字 |
| `--font-ui` | `"Segoe UI Variable Text", "Segoe UI Variable", "Segoe UI", "Microsoft YaHei UI", "Microsoft YaHei", system-ui, sans-serif` | 12–19px 的正文、列表、按钮、输入 |
| `--font-small` | `"Segoe UI Variable Small", "Segoe UI Variable Text", "Segoe UI", "Microsoft YaHei UI", sans-serif` | 10–11px 的密集元数据（尽量少用，中文不要低于 12px） |
| `--font-mono` | `"Cascadia Mono", "Cascadia Code", Consolas, "Courier New", monospace` | 音标、快捷键、数字表格的 code 列 |

- Windows 11 的 **Segoe UI Variable** 提供 Small / Text / Display 光学尺寸（Optical Size 轴 8–36pt 自动生效；HTML 中需显式指定字体名，光学轴自动匹配字号）。 
  来源：[Typography in Windows（Segoe UI Variable、Mask/权重、最小字号 14/12）](https://learn.microsoft.com/en-us/windows/apps/design/signature-experiences/typography)。
- **中文回退**：Segoe UI Variable 不含 CJK，命中中文时 Chromium 会自动走字体回退；在 `font-family` 链中把 `Microsoft YaHei UI` 放在 Segoe 之后，保证中文 UI 字体正确（Windows 官方对简体中文的 UI 字体推荐）。
- 不要打包/分发 Segoe UI/微软雅黑字体文件（系统字体，授权限制）；图标不要用 `Segoe Fluent Icons` 字体（Windows 系统字体不可随应用分发），改用 MIT 许可的 Fluent System Icons（见 §8.16）。

### 3.2 排版阶梯（产品实际使用，含 Fluent 基准）

| 名称 | 字号/行高 (px) | 字重 | 字距 | 字体族 | 用途 |
|---|---|---|---|---|---|
| `display-40` | 40 / 52 | 600 | -0.01em | Display | 结果页正确率大数字（唯一） |
| `title-28` | 28 / 36 | 600 | -0.01em | Display | 页面标题（统计页/结果页） |
| `title-20` | 20 / 28 | 600 | -0.005em | Display | 区块标题、答题卡释义 |
| `subtitle-16` | 16 / 22 | 600 | 0 | Text | 卡片标题、模态标题 |
| `body-14` | 14 / 20 | 400 | 0 | Text | 正文/设置项说明（Fluent Body 1） |
| `body-14-strong` | 14 / 20 | 600 | 0 | Text | 强调正文、按钮文字（大号） |
| `dense-13` | 13 / 18 | 400 | 0 | Text | **产品密度 token**：列表主文字、导航、表格单元格 |
| `dense-13-strong` | 13 / 18 | 600 | 0 | Text | 列表标题、当前词、主按钮 |
| `caption-12` | 12 / 16 | 400 | 0 | Text | 提示、次级信息、列表副行（Fluent Caption 1） |
| `caption-12-strong` | 12 / 16 | 600 | 0 | Text | 分组标题、表头、badge |
| `micro-10` | 10 / 14 | 400/600 | 0.01em | Small | 仅英文数字/角标/快捷键；中文禁用 |
| `mono-12` | 12 / 16 | 400 | 0 | Mono | 音标、JSON 摘要、快捷键字根 |

- Fluent 2 的官方排版 token（`caption1 12/16`、`body1 14/20`、`body2 16/22`、`subtitle2 16/22`、`subtitle1 20/28`、`title3 24/32`、`title2 28/36`、`title1 32/40`、`largeTitle 40/52`、`display 68/92`）见 [Theme Typography tokens](https://storybooks.fluentui.dev/react//llms/theme-typography.txt)；Windows 11 原生字号阶梯（12/16、14/20、18/24、20/28、28/36、40/52、68/92）见 [Typography in Windows](https://learn.microsoft.com/en-us/windows/apps/design/signature-experiences/typography)。本规范新增 **`dense-13/18`** 作为产品级密度 token（Linear/Raycast 类工具常用 12–13px，社区拆解见 §11），但 **不**把它用于大段说明文字。
- 规则：
  - 行高取 Fluent token，不手写 `line-height: 1.5`；13px 固定 18px，12px 固定 16px。
  - 中文不使用 `letter-spacing`（保持 0）；英文/数字标题可用 `-0.01em` 轻微收紧。
  - 全部数字（进度、计数、百分比、表格数字）加 `font-variant-numeric: tabular-nums;`，避免跳动。
  - 大小写：Windows 建议 UI 文案一律 sentence case（包括标题），见 [Typography in Windows](https://learn.microsoft.com/en-us/windows/apps/design/signature-experiences/typography)；本应用中文文案用中文标点、英文单词原样。
  - 正文每行 50–60 字符上限；超长截断用省略号（`text-overflow: ellipsis`），可换行区域才用 `overflow-wrap: anywhere`。
  - 字重只用 400 / 600（不使用 700；Windows type ramp 明确不用 Bold，强调用 Semibold），来源同上。
- 实现：

```css
html { font-family: var(--font-ui); font-size: 13px; line-height: 18px; font-weight: 400;
  -webkit-font-smoothing: antialiased; text-rendering: optimizeLegibility; }
.t-title-28 { font-family: var(--font-display); font-size: 28px; line-height: 36px; font-weight: 600; letter-spacing: -0.01em; }
.t-title-20 { font-family: var(--font-display); font-size: 20px; line-height: 28px; font-weight: 600; }
.t-body { font-size: 14px; line-height: 20px; }
.t-dense { font-size: 13px; line-height: 18px; }
.t-dense-strong { font-size: 13px; line-height: 18px; font-weight: 600; }
.t-caption { font-size: 12px; line-height: 16px; color: var(--text-secondary); }
.t-num { font-variant-numeric: tabular-nums; font-feature-settings: "tnum" 1; }
```

---

## 4. 间距、圆角与尺寸

### 4.1 间距（4px 基准栅格）

Fluent 2 的 spacing token 为 2/4/6/8/10/12/16/20/24/32（[Theme Spacing tokens](https://storybooks.fluentui.dev/react//llms/theme-spacing.txt)）；本应用只使用以下 8 档，其他值一律视为不规范：

| Token | 值 | 典型用途 |
|---|---|---|
| `--space-2xs` | 2px | 图标与文字内部微调、badge 内边距 |
| `--space-xs` | 4px | 行内元素缝隙、复选框与文字间距 |
| `--space-s` | 8px | 列表行左右 padding、图标与标签间距、堆叠小间隔 |
| `--space-m` | 12px | 卡片内块间距、按钮组间距、表单标签到下边距 |
| `--space-l` | 16px | 卡片/面板 padding、页面左右主 padding、分组间距 |
| `--space-xl` | 20px | 主内容区 padding、答题卡上下 padding |
| `--space-2xl` | 24px | 页面块间距、模态 padding、结果页区块 |
| `--space-3xl` | 32px | 页面大区块分隔、空状态上下留白 |
| `--space-4xl` | 40px | 仅用于结果页/空状态垂直节奏 |

### 4.2 圆角（Fluent 2 border radius token）

来源：[Theme Border Radii tokens](https://storybooks.fluentui.dev/react//llms/theme-border-radii.txt)（none 0 / small 2 / medium 4 / large 6 / xLarge 8 / 2XLarge 12 / 3XLarge 16 / 4XLarge 24 …）。

| Token | 值 | 用途 |
|---|---|---|
| `--radius-xs` | 2px | badge、进度条端点、table 内 bar |
| `--radius-sm` | 4px | checkbox、kbd、tooltip、小标签 |
| `--radius-md` | 6px | **按钮、输入框、列表行、导航项、卡片内部控件**（默认控件圆角） |
| `--radius-lg` | 8px | 卡片、面板、Toast、下拉面板 |
| `--radius-xl` | 12px | 模态、命令面板、结果卡片 |
| `--radius-window` | 8px | 窗口外轮廓（与 Win11 系统窗口圆角一致，见 §9.6） |
| `--radius-pill` | 9999px | 开关、进度胶囊、圆点状态 |

> 说明：Windows 11 系统窗口圆角约 8px（DWM `DWMWCP_ROUND`），应用内使用 6/8/12 三档即可，避免 4px 与 8px 混用造成“层级混乱”。`DWMWCP_ROUNDSMALL` 仅用于 flyout 类小窗（本应用不用）。

### 4.3 尺寸规范总表

| 元素 | 标准值 | 触摸/大字号模式 | 说明 |
|---|---|---|---|
| 窗口默认尺寸 | 1180×760 | — | 最小 960×600；见 `tauri.conf.json` §9.1 |
| 自定义标题栏高度 | **32px** | **48px** | Windows 标准 caption 32px；含搜索框/头像时 48px（[Title bar design](https://learn.microsoft.com/en-us/windows/apps/design/basics/titlebar-design)）；触摸目标 ≥ 9mm ≈ 48px（[Touch interactions](https://learn.microsoft.com/en-us/windows/apps/design/input/touch-interactions)） |
| 标题栏应用图标 | 16×16，距左 16px | 同 | MS 规范：icon 16px，距边框 16px，垂直居中 |
| 标题文字 | 12/16 regular，图标后 16px | 12/16 | 标题可截断；caption buttons 与图标始终可见 |
| 三键按钮（最小化/最大化/关闭） | **46×32（满高）**，字形 10×10 | 46×48 | Win11 约定：46 宽、整条标题栏高、满 bleed；字形 10px（社区实现与 Win11 实测一致，见 §11）|
| 侧边栏宽度 | **220px**（可调 200–240） | — | Linear/Raycast 密度区间 |
| 侧边栏导航行高 | 28px | 32px | 行内：16px 图标 + 8px gap + 13/18 文字 |
| 侧边栏分组标题 | 24px 行，12/16 600 | 同 | 距上一组 12px |
| 词库列表行 | 44px（两行：标题 13/18 + 副行 12/16） | 48px | 右侧操作在 hover/focus 时淡入 |
| 单词行（听写/编辑） | 32px | 40px | checkbox 16 + 单词 13/18 + 释义 12/16 + 发音按钮 24×24 |
| 统计表行 | 32px | 36px | 表头同高；数字右对齐 + tabular-nums |
| 设置项行 | 44px | 48px | label 13/18 + hint 12/16 + 控件右对齐 |
| 按钮（默认/次/危险） | 高 32px，pad 0 12px，r 6px | 高 40px | 主按钮 min-width 96px |
| 小按钮 | 高 24px，pad 0 8px，r 4px | 高 32px | 列表行内操作 |
| 图标按钮 | 28×28（r 6），图形 16 | 32×32 | 命中区不得小于 24×24（WCAG/Windows 触摸） |
| 输入框 | 高 32px，pad 0 10px，r 6px | 高 40px | 听写答题输入 44px（见 §8.7） |
| 搜索框（侧栏） | 高 28px，r 6px，icon 16 | 高 36px | 也可用 32px 与按钮对齐 |
| 卡片 padding | 16px（紧凑 12px） | 同 | 卡片间距 8/12px |
| 图标尺寸 | 16（默认） / 20（强调） / 24 / 28 / 32（空状态） | 同 | Fluent System Icons 提供 16/20/24/28/32/48 光学尺寸（见 §8.16） |
| 复选框 | 16×16，r 4px | 20×20 | 与 13px 文字居中对齐 |
| 开关 | 轨道 40×20，r pill，thumb 14 | 44×22 | 见 §8.9 |
| 进度条 | 高 4px（列表内）/ 6px（答题进度） | 同 | 圆角 = 高/2 |
| 滚动条 | 宽 10px，thumb 内缩 3px（实际 4px 圆角） | 12px | 见 §5.5 |
| 模态宽度 | 420px（确认） / 520px（表单） | — | 最大 `min(520px, 92vw)` |
| Toast | min-height 40px，min-width 280px，max-width 400px | — | 右上角，距窗口边缘 12px |

---

## 5. 材料规范（Windows 11 Acrylic / 内部玻璃层）

### 5.1 分层模型（谁用什么模糊）

```
┌──────────────────────────────────────────────────────────────┐
│ L0  OS 级 Desktop Acrylic（DWM 系统 backdrop）               │  ← 唯一的“真实桌面模糊”
│      DWM 对窗口矩形内、页面 alpha=0 的像素做模糊/着色         │
├──────────────────────────────────────────────────────────────┤
│ L1  窗口 scrim（CSS rgba）                                    │  ← 不模糊，只着色，保证可读性
├──────────────────────────────────────────────────────────────┤
│ L2  chrome（标题栏/侧边栏，CSS 半透明色块 + 1px 描边）       │  ← 让 L0 透过，不加 CSS 模糊
├──────────────────────────────────────────────────────────────┤
│ L3  内容面板/卡片（高不透明度色块 + 1px 描边）                │  ← 基本实色，保证文字对比
├──────────────────────────────────────────────────────────────┤
│ L4  页面内浮层（模态/Toast/下拉/命令面板）                    │  ← 可用 CSS backdrop-filter 模糊 L2/L3
└──────────────────────────────────────────────────────────────┘
```

**硬规则**：
- L0 只能用 OS 能力（DWM `DWMWA_SYSTEMBACKDROP_TYPE` 或 Tauri `windowEffects`），CSS 无法实现；**不要**用多层半透明 + 噪点伪造“桌面玻璃”，在透明窗口上会直接露出桌面（未模糊）而穿帮。
- L1/L2 任何元素都**不要**加 `backdrop-filter`：webview 的 backdrop 采样范围只是页面像素，页面大面积透明时 `backdrop-filter` 不会获得桌面像素，且会把 OS 模糊的清晰度吃掉。
- L4 才允许 `backdrop-filter`，且面积限制：浮层面积 ≤ 视口 40%，且同一屏同时最多 1 个带模糊的浮层（性能与视觉噪声双重考虑；WebView2 全窗口 backdrop 模糊在集显上明显掉帧，见 §9.9 证据）。

### 5.2 窗口 Acrylic 的 active / inactive 规范（设计目标值）

> Windows 文档说明：background acrylic 在窗口失焦时会**自动回退为纯色**；用户关闭“透明效果”、节电模式、低端硬件时也会回退。因此下表的 active/inactive 值是**我们叠在 OS 材料之上的 scrim 目标值**，用于保证两种状态视觉一致、且文字对比达标；OS 自身是否已回退无法在 CSS 层感知，必须真机对照壁纸校准。  
> 来源：[Acrylic material（background acrylic 失焦回退为纯色、Battery Saver/透明效果关闭时禁用）](https://learn.microsoft.com/en-us/windows/apps/design/style/acrylic)、[Mica（失焦回退 neutral）](https://learn.microsoft.com/en-us/windows/apps/design/style/mica)。

| 层（深色） | Active（窗口聚焦） | Inactive（窗口失焦） | 依据/说明 |
|---|---|---|---|
| 窗口 scrim（内容区） | `rgba(18,19,23,0.52)` | `rgba(18,19,23,0.74)` | 聚焦更透，失焦更实；α ≥ 0.5 保证白字对比 |
| chrome（标题栏/侧栏） | `rgba(23,24,29,0.62)` | `rgba(23,24,29,0.80)` | 常驻 UI 比内容区更实，降低“文字压在壁纸上”的风险 |
| panel / card | `rgba(27,28,34,0.78)` / `rgba(31,32,39,0.84)` | 同 active（不随窗口焦点变化） | 卡片是内容层，不参与窗口级材料变化 |
| 标题文字 | `--text-primary` | `--text-tertiary`（`#8A8F98`） | 对齐 Win11 标题栏 inactive 降级（[Title bar design](https://learn.microsoft.com/en-us/windows/apps/design/basics/titlebar-design)：inactive 时所有标题栏元素半透明） |
| 1px 描边 | `--stroke-default`（α 0.10） | `--stroke-subtle`（α 0.06） | 失焦弱化结构 |
| 强调色 | `--accent-fg` `#479EF5` | `--accent-inactive` `#7AA9D6` | 失焦降饱和，不抢焦点 |
| 主按钮 | `--accent-fill` `#115EA3` | `#2F4D6E` | 仍可辨认可点击 |
| 窗口内边缘 1px | `rgba(255,255,255,0.08)` | 同 | 与壁纸分离，light 主题 `rgba(0,0,0,0.08)` |

| 层（浅色） | Active | Inactive |
|---|---|---|
| 窗口 scrim | `rgba(252,252,252,0.60)` | `rgba(252,252,252,0.82)` |
| chrome | `rgba(248,248,248,0.76)` | `rgba(248,248,248,0.88)` |
| 标题文字 | `#242424` | `#616161` |
| 主按钮 | `#0F6CBD` | `#A8C4DD` |

**WinUI AcrylicBrush 参考映射**（仅用于设计稿/Figma 或若未来改 WinUI 外壳；Tauri 无法直接设置）：
- 属性模型：`TintColor`（色调叠层）、`TintOpacity`（色调不透明度 0–1）、`TintLuminosityOpacity`（透过的亮度/饱和度，0–1）、`FallbackColor`（无法渲染时的纯色）。
- 官方自定义示例值：`TintColor="#FFFF0000"`、`TintOpacity="0.8"`、`TintLuminosityOpacity="0.5"`、`FallbackColor="#FFFF7F00"`（来自 [In-app acrylic](https://learn.microsoft.com/en-us/windows/apps/develop/ui/in-app-acrylic)）。
- 本设计的等价自定义画刷建议：深色 `TintColor=#16171A`、`TintOpacity=0.62`、`TintLuminosityOpacity=0.55`、`FallbackColor=#141518`；浅色 `TintColor=#FFFFFF`、`TintOpacity=0.70`、`FallbackColor=#F3F3F3`。
- WinUI 内置主题资源（`AcrylicBackgroundFillColorDefaultBrush`、`AcrylicInAppFillColorDefaultBrush`）的具体默认数值定义在 `microsoft-ui-xaml` 主题资源文件中（[官方链接](https://github.com/microsoft/microsoft-ui-xaml/blob/6aed8d97fdecfe9b19d70c36bd1dacd9c6add7c1/dev/Materials/Acrylic/AcrylicBrush_19h1_themeresources.xaml#L11)）；本文档环境无法读取该仓库文件，**不在此断言其默认数值**——如需在 Figma 精确还原，请以真机 WinUI 3 Gallery 取色或仓库文件为准（`⚠️ 需真机验证`）。

### 5.3 内部面板玻璃层（CSS 允许的“页面内玻璃”）

只用于 L4 浮层（与页面内容发生重叠、需要遮罩下方内容的场景）。

| Token | 值 | 说明 |
|---|---|---|
| `--surface-glass` | `rgba(26,27,33,0.78)`（深）/ `rgba(252,252,252,0.82)`（浅） | 普通浮层（下拉、Toast、提示卡） |
| `--surface-glass-strong` | `rgba(22,23,28,0.90)`（深）/ `rgba(250,250,250,0.94)`（浅） | 需要高可读性的模态/命令面板 |
| 模糊配方 `glass-blur` | `backdrop-filter: blur(16px) saturate(140%)` | 页面内内容模糊；数值区间 12–24px / 120–160% |
| 重浮层配方 `glass-blur-strong` | `backdrop-filter: blur(24px) saturate(160%)` | 仅模态/命令面板，面积 ≤ 40% 视口 |
| 描边 | `1px solid var(--stroke-default)` + 顶部高光 `inset 0 1px 0 rgba(255,255,255,0.06)`（深）/`rgba(255,255,255,0.9)`（浅） | 圆角 8/12px |
| 阴影 | `--shadow-16`（普通）/ `--shadow-28`（模态） | 阴影只给浮层 |

```css
.glass {
  background: var(--surface-glass);
  -webkit-backdrop-filter: blur(16px) saturate(140%);
  backdrop-filter: blur(16px) saturate(140%);
  border: 1px solid var(--stroke-default);
  border-radius: var(--radius-lg);
  box-shadow: var(--shadow-16);
}
.glass-strong {
  background: var(--surface-glass-strong);
  -webkit-backdrop-filter: blur(24px) saturate(160%);
  backdrop-filter: blur(24px) saturate(160%);
  border: 1px solid var(--stroke-strong);
  border-radius: var(--radius-xl);
  box-shadow: var(--shadow-28);
}
/* 注意：不要给 .glass 加 opacity/transform/filter —— 它们会成为 backdrop root，破坏模糊范围 */
```

### 5.4 噪点（noise）

- **仅在非 OS 材料表面**使用：CSS 浮层（`.glass`/`.glass-strong`）与“非亚克力降级”的纯色窗口上；OS Acrylic 自带噪点纹理，重复叠加会脏。
- 参数：单色随机噪点，透明度 **0.03–0.05**（深色）/ **0.02–0.03**（浅色），`mix-blend-mode: overlay`，静态不动画，`pointer-events: none`。
- 生成方式（二选一，推荐 SVG 内联，零网络请求、DPR 无关）：

```css
--noise-url: url("data:image/svg+xml;utf8,<svg xmlns='http://www.w3.org/2000/svg' width='160' height='160'><filter id='n'><feTurbulence type='fractalNoise' baseFrequency='0.85' numOctaves='2' stitchTiles='stitch'/><feColorMatrix type='saturate' values='0'/></filter><rect width='100%25' height='100%25' filter='url(%23n)' opacity='0.04'/></svg>");
.glass::after {
  content: ""; position: absolute; inset: 0; border-radius: inherit;
  background-image: var(--noise-url);
  background-size: 160px 160px;
  mix-blend-mode: overlay;
  pointer-events: none;
  opacity: 0.04;
}
```
- 若用位图：导出 **160×160 WebP/PNG（@2x 320×320）**，灰度噪点、无压缩色带；`background-size: 160px`，`image-rendering: auto`（不要 pixelated，避免摩尔纹）。
- 禁止：噪点动画、噪点 + blur 组合（糊成一团）、噪点覆盖正文。

### 5.5 滚动条

```css
* { scrollbar-width: thin; scrollbar-color: var(--scrollbar-thumb) transparent; } /* Chromium 121+ */
::-webkit-scrollbar { width: 10px; height: 10px; }
::-webkit-scrollbar-track { background: transparent; }
::-webkit-scrollbar-thumb {
  background: var(--scrollbar-thumb);
  border: 3px solid transparent;
  background-clip: content-box;
  border-radius: var(--radius-pill);
}
::-webkit-scrollbar-thumb:hover { background: var(--scrollbar-thumb-hover); background-clip: content-box; }
::-webkit-scrollbar-thumb:active { background: var(--scrollbar-thumb-active); background-clip: content-box; }
::-webkit-scrollbar-corner { background: transparent; }
```

### 5.6 边框一致性（强约束）

1. 所有描边 **1px**，颜色只用 `--stroke-*` token；禁止 2px 边框（焦点环用 `outline`，选中指示用 2px 内嵌条）。
2. 不要嵌套两层边框：面板有边框则卡片无边框；列表容器有边框则行分隔只用 `--stroke-divider` 1px 底部线，且不贴容器边缘。
3. 边框必须“内画”：使用 `box-sizing: border-box`；若担心布局抖动，可用 `box-shadow: inset 0 0 0 1px var(--stroke-default)` 代替 `border`（二者择一，全项目统一用 `border`）。
4. 窗口外轮廓：在 `body > #app` 外层容器上画 **窗口内边缘 1px**（`--stroke-inner-edge`）+ 圆角 `--radius-window`；最大化时移除（见 §9.6）。
5. 禁用态描边用 `--stroke-disabled`，不要用 `opacity` 整体压暗控件（会破坏文字对比）。

### 5.7 材料相关性能与降级要求

- Acrylic 渲染是 GPU 密集型；文档明确：Battery Saver、关闭“透明效果”、低端硬件、远程桌面/虚拟机时可能失效（[Acrylic material](https://learn.microsoft.com/en-us/windows/apps/design/style/acrylic)）。
- 因此：
  - 启动时读取系统设置（Rust 侧检测：`SystemParametersInfo(SPI_GET… )` / `WM_THEMECHANGED`；或简单策略：DWM 调用返回失败即降级），给 `<html>` 加 `data-material="fallback"`，切到 `--surface-window-fallback` 纯色 + 噪点（§5.4）。
  - 页面不监听 DWM 内部状态，但需监听 `WM_SETTINGCHANGE`（Rust）与 `prefers-reduced-transparency`（Chromium 提供 `prefers-reduced-transparency` 媒体特性，WebView2 支持情况需验证），用于降级切换（`⚠️ 需真机验证` WebView2 对该媒体特性的支持）。
  - 降级后 UI 必须仍然满足所有对比度/描边/焦点规范（设计令牌已保证）。
- 不要为性能牺牲主干：列表滚动区域、表格不做 `backdrop-filter`；TTS 播放时不做重复重排动画。

### 5.8 Mica / Acrylic 的定位区别（选型说明）

| 维度 | Mica（含 Mica Alt） | Acrylic（Desktop / Background Acrylic） |
|---|---|---|
| 视觉 | **不透明**动态材料，把系统主题 + 桌面壁纸“采样”进底材；不实时糊身后窗口 | **半透明**磨砂玻璃，实时模糊桌面壁纸与身后窗口 |
| 性能 | 只为壁纸采样一次，性能友好，微软推荐作为长期窗口基座 | GPU 开销大（模糊 + 噪点 + exclusion 混合），会随窗口内容/背景变化重绘 |
| 目标表面 | 长期窗口的**基础层**（app backdrop）、标题栏 | **临时/transient** 表面（菜单、弹窗、浮出面板），或支撑性竖向面板 |
| 失焦 | 回退为中性纯色（SolidBackgroundFillColorBase/Alt） | background acrylic 在窗口失焦时也回退纯色 |
| Fluent 建议 | “the base layer of your app”，优先在标题栏可见 | “Do use acrylic on transient surfaces”；“Don't put desktop acrylic on large background surfaces” |
| 本应用 | **备选降级**：若 R1/R6/R7 失败或性能不达标，切 Mica 底材（另需改设计验收） | **目标底材**（需求明确“真实 OS 级模糊亚克力”） |

- 取舍说明：Acrylic 作为整个窗口底材，与 Fluent “不要在大面积背景上用 desktop acrylic”有张力。我们的控制手段：**把“可见的强模糊面积”压小**——侧栏/标题栏用较实 chrome，内容区用高不透明度 panel/card（§5.2），窗口边缘与面板间隙才露出明显丙烯；同时不叠第二层 acrylic、不在丙烯上放 accent 文字。这样既满足“真实 OS 模糊”的产品要求，又符合 Fluent 的克制使用原则。
- **Mica Alt** 仅用于“带标签页标题栏”的应用；本应用不使用。来源：[Mica material](https://learn.microsoft.com/en-us/windows/apps/design/style/mica)、[Acrylic material](https://learn.microsoft.com/en-us/windows/apps/design/style/acrylic)、[System backdrops](https://learn.microsoft.com/en-us/windows/apps/develop/ui/system-backdrops)。

---

## 6. 动效规范

### 6.1 Token（Fluent 2 Motion，精确值）

来源：[Fluent UI v9 Motion tokens](https://storybooks.fluentui.dev/react//llms/motion-tokens.txt)（曲线/时长为 Fluent 2 官方 token，数值逐条核对一致）。

**时长**：

| Token | 值 | 适用场景 |
|---|---|---|
| `--duration-ultra-fast` | **50ms** | 按压反馈叠加层淡入、checkbox 勾选瞬间、tab 下划线颜色变化 |
| `--duration-faster` | **100ms** | hover 背景/描边变色、tooltip 出现、图标颜色变化 |
| `--duration-fast` | **150ms** | focus 颜色变化、下拉/Toast 退出、小范围位移 |
| `--duration-normal` | **200ms** | 默认过渡：内容切换淡入淡出、弹层进入、进度条填充 |
| `--duration-gentle` | **250ms** | Toast 进入、结果页数字/进度揭示 |
| `--duration-slow` | **300ms** | 面板展开/收起、错词列表逐条出现（最多 6 条，其余瞬时） |
| `--duration-slower` | **400ms** | 仅大范围布局变化（如侧栏折叠，全项目 ≤ 1 处） |
| `--duration-ultra-slow` | 500ms | **不使用** |

**缓动曲线**（`cubic-bezier(x1,y1,x2,y2)`）：

| Token | 精确值 | 适用场景 |
|---|---|---|
| `--ease-linear` | `cubic-bezier(0, 0, 1, 1)` | 进度条线性进度（如 TTS 播放进度，如有） |
| `--ease-easy-ease` | `cubic-bezier(0.33, 0, 0.67, 1)` | hover/pressed、颜色过渡 |
| `--ease-easy-ease-max` | `cubic-bezier(0.8, 0, 0.2, 1)` | 强调型小位移（如错误抖动，慎用） |
| `--ease-decelerate-min` | `cubic-bezier(0.33, 0, 0.1, 1)` | 小元素进入 |
| `--ease-decelerate-mid` | `cubic-bezier(0, 0, 0, 1)` | **默认进入曲线**：弹层/Toast/内容出现 |
| `--ease-decelerate-max` | `cubic-bezier(0.1, 0.9, 0.2, 1)` | 大元素/页面级进入（结果页） |
| `--ease-accelerate-min` | `cubic-bezier(0.8, 0, 0.78, 1)` | 小元素退出 |
| `--ease-accelerate-mid` | `cubic-bezier(1, 0, 1, 1)` | **默认退出曲线**：弹层/Toast/内容消失 |
| `--ease-accelerate-max` | `cubic-bezier(0.9, 0.1, 1, 0.2)` | 大元素退出 |

### 6.2 场景映射（可直接照做）

| 场景 | 属性 | 时长/曲线 | 备注 |
|---|---|---|---|
| 按钮/行 hover | `background-color`, `border-color`, `color` | 100ms / easy-ease | 不位移、不缩放 |
| 按钮按下 | `background-color` | 50ms / easy-ease | 100ms 内可完成“按下→抬起”循环 |
| 键盘 focus ring | `outline`/`box-shadow` | **0ms（立即出现）** | 焦点指示不做动画，避免键盘用户等待 |
| 窗口失焦/回焦 | `background-color`（scrim） | 200ms / easy-ease | 只改变量，不改 opacity |
| 输入框 focus 边框 | `border-color`, `background-color` | 150ms / easy-ease | 与 focus ring 同时出现 |
| Toast 进入 | `opacity 0→1`, `translateY(8px→0)` | 250ms / decelerate-mid | 退出 150ms / accelerate-mid |
| 模态进入 | `opacity 0→1`, `scale(0.98→1)` | 200ms / decelerate-mid | 退出 150ms / accelerate-mid；遮罩 200ms |
| 下拉/命令面板 | `opacity 0→1`, `translateY(-4px→0)` | 150ms / decelerate-mid | 退出 100ms / accelerate-min |
| 页面切换（词库/听写/统计） | 旧页 `opacity 1→0` + 新页 `opacity 0→1`、`translateY(4px→0)` | 200ms / decelerate-mid | 不做横向滑动 |
| 列表行增删 | `opacity`, `height`（用 grid-template-rows 或 FLIP） | 200ms / easy-ease | 大量行时不要逐条延迟 |
| checkbox 勾选 | `background-color`, `border-color`，对勾 `stroke-dashoffset` | 100ms / easy-ease | 不做弹跳 |
| 答题反馈（正确） | `border-color`, `background-color`, 图标 `scale(0.9→1)` | 100ms / easy-ease | 反馈必须 “即时”（<150ms）出现 |
| 答题反馈（错误） | 同上 + 输入框左右 2px 抖动（`translateX` 0→-2→2→0） | 150ms / easy-ease-max | 全局只允许这一处抖动；reduced-motion 关闭 |
| 正确率进度条 | `width`/`stroke-dashoffset` | 200ms / decelerate-mid | 承载数字时用 tabular-nums 过渡 |
| TTS “正在朗读”图标 | `opacity` 0.6↔1 脉冲 | 1.5s / easy-ease 循环 | 只允许这一个循环动画；reduced-motion 改为静态 accent 点 |
| 空状态图标出现 | `opacity`, `translateY(4px→0)` | 250ms / decelerate-mid | 仅首屏 |

### 6.3 `prefers-reduced-motion`

```css
@media (prefers-reduced-motion: reduce) {
  :root {
    --duration-ultra-fast: 0ms;
    --duration-faster: 0ms;
    --duration-fast: 0ms;
    --duration-normal: 0ms;
    --duration-gentle: 0ms;
    --duration-slow: 0ms;
    --duration-slower: 0ms;
  }
  *, *::before, *::after {
    animation-duration: 0.01ms !important;
    animation-iteration-count: 1 !important;
    transition-duration: 0.01ms !important;
    scroll-behavior: auto !important;
  }
}
```
- 组件代码中若用 JS 驱动动画（如结果页数字滚动），必须 `matchMedia('(prefers-reduced-motion: reduce)').matches` 时直接跳到终值。
- 不允许“减弱”而非“关闭”：减少动效 = 立刻呈现最终状态，保留焦点环与颜色状态。
- 来源：[MDN prefers-reduced-motion](https://developer.mozilla.org/en-US/docs/Web/CSS/@media/prefers-reduced-motion)（标准行为）；Fluent motion token 的 reduced-motion 说明见 [Motion tokens](https://storybooks.fluentui.dev/react//llms/motion-tokens.txt)。

---

## 7. 焦点双态规范

### 7.1 窗口 focus / blur（data-focused）

**职责边界**：Tauri 负责窗口级焦点事件；CSS 只消费 `html[data-focused]`。

| | 窗口聚焦（`data-focused="true"`） | 窗口失焦（`data-focused="false"`） |
|---|---|---|
| OS 材料 | DWM Acrylic 全强度（系统可能自动回退为 solid，见 §5.2） | 系统按自身策略回退；我们叠加 inactive scrim |
| CSS 窗口 scrim | `--surface-window`（更透） | `--surface-window-inactive`（更实） |
| chrome | `--surface-chrome` | `--surface-chrome-inactive` |
| 标题文字 | `--text-primary` | `--text-tertiary`（`#8A8F98`） |
| 1px 描边 | `--stroke-default` | `--stroke-subtle` |
| 强调色 | `--accent-fg` / `--accent-fill` | `--accent-inactive` / 失焦主按钮色 |
| 三键按钮 | 正常 hover/按下 | 图形降为 `--text-secondary`；hover 仍可有背景（Windows 允许 inactive 窗口按钮 hover） |
| 其他 | — | **禁止** `filter: grayscale`、**禁止**整体 `opacity < 1`（会连带压暗 OS 模糊、破坏可读性） |

**实现（前端，Tauri v2）**：

```ts
// src/lib/window-focus.ts
import { getCurrentWindow } from "@tauri-apps/api/window";

export async function initWindowFocusState(): Promise<() => void> {
  const root = document.documentElement;
  const apply = (focused: boolean) => {
    root.dataset.focused = focused ? "true" : "false";
  };
  const win = getCurrentWindow();
  // 1) 首帧前先给默认值，避免闪烁
  apply(document.hasFocus());

  // 2) Tauri 官方焦点事件（跨平台、可靠；底层即 window focus/blur 事件）
  const unlisten = await win.onFocusChanged(({ payload }) => apply(payload));

  // 3) DOM 事件兜底（开发期浏览器预览 pnpm dev 时也能生效）
  const onFocus = () => apply(true);
  const onBlur = () => apply(false);
  window.addEventListener("focus", onFocus);
  window.addEventListener("blur", onBlur);

  // 4) 初次状态同步（防止首次 onFocusChanged 之前失焦）
  apply(await win.isFocused());

  return () => {
    unlisten();
    window.removeEventListener("focus", onFocus);
    window.removeEventListener("blur", onBlur);
  };
}
```

```html
<!-- index.html：首帧前内联，避免 data-focused 缺省导致闪一下 active 样式 -->
<script>
  document.documentElement.dataset.focused = "true";
  document.documentElement.dataset.theme =
    localStorage.getItem("theme") === "light" ? "light" : "dark";
</script>
```

> Tauri `onFocusChanged` 官方签名与示例见 [Tauri JS Window API `onFocusChanged`](https://v2.tauri.app/reference/javascript/api/namespacewindow/#onfocuschanged)；Rust 侧等价事件为 `tauri::WindowEvent::Focused(bool)`（[`WindowEvent` 文档](https://docs.rs/tauri/latest/tauri/enum.WindowEvent.html)）。若需要在失焦时重新应用/清理 DWM 效果，可在 Rust 的 `on_window_event` 中处理 `WindowEvent::Focused` 并通过 `emit` 通知前端（见 §9.5）。

### 7.2 控件四态与 `:focus-visible` 策略

| 状态 | 触发 | 视觉 |
|---|---|---|
| default | 无交互 | 透明/`--surface-input` 背景，`--stroke-control` 1px，`--text-primary` |
| hover | 指针悬停（鼠标/笔） | 背景 `--surface-hover`（+6% 白/黑），描边 `--stroke-control-hover`，100ms 过渡；**不位移、不缩放、不发光** |
| active (pressed) | 鼠标/触控按下 | 背景 `--surface-pressed`（+10%），50ms；主按钮用 `--accent-fill-pressed` |
| focus-visible | 键盘 Tab / 程序 `.focus()` 后由 UA 判定为需要指示 | **2px 外环 + 1px 内环**（见下），立即出现，无动画；老式鼠标点击**不**显示 |
| disabled | `disabled` / `aria-disabled` | 文字 `--text-disabled`，背景 `--surface-disabled`，描边 `--stroke-disabled`，`cursor: default`；不触发 hover/active |

**焦点环公式（Fluent/WinUI high-visibility focus 的 Web 等价实现）**：

- 外环：`outline: 2px solid var(--stroke-focus-outer);`（深色主题白、浅色主题黑）
- 间距：`outline-offset: 1px;`（控件边缘到外环之间 1px，对应 Windows `FocusVisualMargin` 默认 1px）
- 内环：`box-shadow: inset 0 0 0 1px var(--stroke-focus-inner);`（深色主题黑、浅色主题白）
- 圆角：`outline` 自动跟随元素 `border-radius`；焦点环只出现于当前控件，不做父容器描边替换。
- 依据：Windows 高可见焦点视觉=主边框 2px 在外、副边框 1px 在内、默认 margin 1px（[Guidelines for visual feedback](https://learn.microsoft.com/en-us/windows/apps/develop/input/guidelines-for-visualfeedback)）；Fluent UI 的 `colorStrokeFocus2`/`colorStrokeFocus1` 双环（[Theme Colors](https://storybooks.fluentui.dev/react//llms/theme-colors.txt)）。

```css
/* 全局基础：禁止鼠标点击出现浏览器默认环；键盘才出环 */
:focus { outline: none; }
:focus-visible {
  outline: 2px solid var(--stroke-focus-outer);
  outline-offset: 1px;
  box-shadow: inset 0 0 0 1px var(--stroke-focus-inner);
}

/* 按钮/行/导航（普通控件） */
.btn:focus-visible,
.row:focus-visible,
.nav-item:focus-visible {
  outline: 2px solid var(--stroke-focus-outer);
  outline-offset: 1px;
  box-shadow: inset 0 0 0 1px var(--stroke-focus-inner);
}

/* 输入框例外：鼠标 focus 也要可见（可编辑区域必须有焦点提示），
   但不画环；键盘 focus 时同时有 accent 边框 + 双环 */
.input:focus {
  outline: none;
  border-color: var(--accent-fg);
  background: var(--surface-input-focus);
}
.input:focus-visible {
  outline: 2px solid var(--stroke-focus-outer);
  outline-offset: 1px;
  box-shadow: inset 0 0 0 1px var(--stroke-focus-inner);
}

/* 列表行用 roving tabindex：焦点行同时是“键盘当前位置”，必须出环 */
.list-row:focus-visible {
  outline: 2px solid var(--stroke-focus-outer);
  outline-offset: -2px;     /* 列表行贴边时用负 offset，避免被容器裁切 */
  box-shadow: inset 0 0 0 1px var(--stroke-focus-inner);
}
```

**策略细节**：
- 禁止给 `:focus-visible` 加 `transition`（焦点环应瞬时出现）；颜色变量切换的过渡只会作用于背景/描边/文字。
- 不要用 `outline: 0` 全局清除后不补 focus-visible（可访问性事故）；统一用上面的全局规则。
- 自定义组件（div 列表项、卡片按钮）必须：`tabindex="0"`（或 roving）+ `role` + `:focus-visible` 样式 + `Enter/Space` 激活。
- 模态打开时焦点移入第一个可交互元素或标题；关闭后焦点返回触发元素（`useFocusReturn` 约定）。
- 有 `aria-live` 的反馈区域（答题反馈）更新时不要抢焦点，只播报。
- 键盘交互约定：
  - `Tab` / `Shift+Tab`：正常顺序；列表、表格内部使用 roving tabindex（整张表 1 个 Tab 停靠点）。
  - `↑ ↓`：列表/表格行移动；`Home/End`：首尾；`→ ←`：展开/收起分组（如有）。
  - `Enter`：激活当前行/提交；`Space`：切换 checkbox/开关（不在输入框内时）。
  - `Ctrl+K`：聚焦全局搜索（词库页）；`Ctrl+F`：聚焦当前列表过滤。
  - `Esc`：关闭浮层/清空搜索/退出当前答题焦点；`Ctrl+Enter`：提交听写答案。
  - `Alt+1/2/3/4`：切换 词库 / 听写 / 统计 / 设置（可选，需与产品确认）。
  - 对 TTS：`Space` 播放当前词（当焦点不在输入框时）；`Ctrl+Shift+P` 重播（可选）。
- 对比度：焦点环（白/黑）必须与按钮底色和背景同时满足 ≥3:1；在 accent 填充按钮上，外环使用 `--stroke-focus-outer` 仍成立（白/黑与蓝的对比满足）。来源：[WCAG 2.1 SC 1.4.11](https://www.w3.org/WAI/WCAG21/Understanding/non-text-contrast.html)（经 MDN 引用）。

---

## 8. 组件级规格

> 所有组件默认包含：`hover / active / focus-visible / disabled` 四态；尺寸走 §4 表；颜色只用 §2 token。下文只写组件特有规则与差异。

### 8.1 自定义标题栏（Custom Titlebar）

**结构**（左→右）：

```
[拖拽区......................................] [三键按钮]
 16px | 图标16 | 16px | 标题(12/16) | 弹性空白 | 可选右侧操作（设置/帮助图标按钮） | 46×32 三键
```

| 项 | 规格 |
|---|---|
| 高度 | 标准 32px；触摸/大字号 48px（CSS 变量 `--size-titlebar` 由 `data-input="touch"` 切换） |
| 拖拽 | 整条标题栏空白区域可拖拽；交互控件（按钮、输入框、菜单）不可拖拽 |
| 拖拽实现 | 在**空白容器**上放 `data-tauri-drag-region`；子元素不要叠加该属性；按钮的 `mousedown` 不冒泡到 drag 逻辑（Tauri 的实现只匹配带属性的 target，需实测确认子元素不误触发） |
| 双击 | 双击拖拽区 = 最大化/还原（Windows 标准行为）；实现见 §9.6（内置能力 + 已知 bug 兜底） |
| 右键 | 右键拖拽区应出现系统窗口菜单（最小化/最大化/关闭/移动/大小）。Tauri 无内建系统菜单；优先做应用级上下文菜单（相同项 + “关于”），并保留 `⚠️ 需真机验证` 原生菜单方案（见 §9.6） |
| 图标 | 16×16，距左 16px，垂直居中；双击图标 = 关闭窗口（Windows 行为，见 [Title bar design](https://learn.microsoft.com/en-us/windows/apps/design/basics/titlebar-design)） |
| 标题 | `caption-12`（12/16，400），距图标 16px；超长时 `text-overflow: ellipsis`；不显示窗口标题以外的营销文案 |
| 标题栏背景 | `--surface-chrome`（active）/ `--surface-chrome-inactive`；底部可加 1px `--stroke-divider`（是否加由页面决定，避免与主内容重复） |
| 左侧可加回退按钮 | 16×16 图标按钮（`E830 ChromeBack`），hit 28×28，距左 16px，位于图标/标题之前（可选场景：听写答题内返回词库） |

**三键按钮（最小化/最大化/关闭）**：

| 项 | 规格 |
|---|---|
| 容器 | `display:flex`，高 = 标题栏高，宽度 46px/个，贴右边缘（full bleed） |
| 图形区 | 居中 10×10；图标用 Fluent System Icons：`Subtract`（最小化）、`Square`（最大化）、`Dismiss`（关闭）或 `Restore`（还原，需准备两套） |
| 默认态 | 透明背景；图形 `--text-primary`（inactive 时 `--text-secondary`） |
| hover | 最小化/最大化：`rgba(255,255,255,0.06)`（深）/`rgba(0,0,0,0.045)`（浅）；关闭：**`#C42B1C`** 背景 + `#FFFFFF` 图形（Windows 11 红色关闭 hover 惯例，社区实现一致，见 §11） |
| pressed | 最小化/最大化：`rgba(255,255,255,0.10)`；关闭：`#B02A1F`（略深红） |
| 禁用（如最大化按钮在不可最大化时） | 图形 `--text-disabled`，背景透明，`cursor: default` |
| 焦点环 | 键盘 Tab 到三键时不显示 focus-visible 环；由 Dom 顺序支持 Tab 即可（Windows caption 按钮本身无焦点环，照片级一致性优先）；若产品要求可访问性，允许 `outline-offset: -3px` 的 2px 环（取舍记录：默认不加） |
| 命中区 | 46×32 全区域（含 glyph 外 blank），不得用 10×10 小按钮 |
| 圆角 | 无（贴窗口右上角，由窗口圆角裁剪） |
| 触摸 | 高度 48、宽 46；glyph 仍 10px（或 12px，需对照系统设置） |

**CSS 骨架**：

```css
.titlebar {
  height: var(--size-titlebar);
  display: grid;
  grid-template-columns: auto minmax(0, 1fr) auto auto;
  align-items: center;
  padding-left: 16px;
  user-select: none;
  -webkit-user-select: none;
  background: var(--surface-chrome);
  border-bottom: 1px solid var(--stroke-divider);
}
.titlebar__icon { width: 16px; height: 16px; flex: none; }
.titlebar__title {
  margin-left: 16px; min-width: 0;
  font: 400 12px/16px var(--font-ui); color: var(--text-title);
  white-space: nowrap; overflow: hidden; text-overflow: ellipsis;
}
.caption-group { display: flex; height: 100%; margin-left: auto; }
.caption-btn {
  width: 46px; height: 100%; display: grid; place-items: center;
  border: 0; padding: 0; background: transparent; color: var(--text-title);
  border-radius: 0; transition: background-color var(--duration-faster) var(--ease-easy-ease);
}
.caption-btn:hover { background: rgba(255,255,255,0.06); }
.caption-btn:active { background: rgba(255,255,255,0.10); }
.caption-btn--close:hover { background: #c42b1c; color: #fff; }
.caption-btn--close:active { background: #b02a1f; color: #fff; }
.caption-btn svg { width: 10px; height: 10px; }
```

> HTML（`data-tauri-drag-region` 同时放在标题栏容器与标题文字上，保证 padding 区域也能拖拽；三键按钮不带该属性，点击不会触发拖拽）：

```html
<header class="titlebar" data-tauri-drag-region data-testid="titlebar">
  <img class="titlebar__icon" src="/app-icon.svg" alt="" aria-hidden="true" />
  <div class="titlebar__title" data-tauri-drag-region>English Dictation</div>
  <nav class="titlebar__actions" aria-label="窗口快捷操作"><!-- 可选图标按钮 --></nav>
  <div class="caption-group">
    <button class="caption-btn" data-caption="minimize" aria-label="最小化" title="最小化">
      <svg>…Subtract…</svg>
    </button>
    <button class="caption-btn" data-caption="maximize" aria-label="最大化" title="最大化">
      <svg>…Square / Restore…</svg>
    </button>
    <button class="caption-btn caption-btn--close" data-caption="close" aria-label="关闭" title="关闭">
      <svg>…Dismiss…</svg>
    </button>
  </div>
</header>
```

**行为绑定**（伪代码，Tauri v2）：

```ts
import { getCurrentWindow } from "@tauri-apps/api/window";
const win = getCurrentWindow();
document.querySelector('[data-caption="minimize"]')!.addEventListener("click", () => win.minimize());
document.querySelector('[data-caption="maximize"]')!.addEventListener("click", async () => {
  if (await win.isMaximized()) await win.unmaximize(); else await win.maximize();
});
document.querySelector('[data-caption="close"]')!.addEventListener("click", () => win.close());
```
- 最大化/还原需要监听 `onResized` 或窗口事件更新图标（`Square` ↔ `Restore` 两套 SVG）；不要靠猜测状态。
- 触摸/笔 + 桌面模式：若 `navigator.maxTouchPoints > 0` 且系统为“平板模式”，标题栏切 48px；也可由设置项“触摸优化”手动切换。来源：[Title bar design（含搜索框/头像时 48px）](https://learn.microsoft.com/en-us/windows/apps/design/basics/titlebar-design)、[Touch interactions（9mm≈48px 触摸目标）](https://learn.microsoft.com/en-us/windows/apps/design/input/touch-interactions)。

### 8.2 垂直导航 / 侧边栏（Sidebar）

| 项 | 规格 |
|---|---|
| 宽度 | 220px（设置中可 200–240，默认 220）；不与主内容共享滚动 |
| 背景 | `--surface-chrome`（active）/`--surface-chrome-inactive`；右侧 1px `--stroke-divider` |
| 顶部 | 距顶部 8px 起：主功能入口（词语库/听写/统计），下方 12px 空白后放分组“最近词库” |
| 导航行 | 28px 高；左右 8px padding；图标 16 + 8px gap + 13/18 文字；圆角 6px |
| 导航行 default | 透明背景；文字 `--text-secondary`；图标 `--text-secondary` |
| hover | `--surface-hover`；文字 `--text-primary`；100ms |
| active（当前页） | `--surface-selected` 背景（accent 14%）；文字/图标 `--text-primary`；**左侧 2px accent 条**（宽 2，高 16，圆角 2，距左 0，垂直居中）——全应用唯一使用 accent 条的位置 |
| focus-visible | 双环（`outline-offset: -2px`，避免被侧栏裁切） |
| 分组标题 | 高 24px，`caption-12-strong`，`--text-tertiary`；左右 8px；分组间 12px |
| 分隔线 | 1px `--stroke-divider`，距左右 8px，上下 8px（只在“最近词库”组前使用一次） |
| 底部 | 设置/帮助入口固定在底部（28px 行），上方 1px 分隔线 |
| 键盘 | roving tabindex：侧栏是 1 个 Tab 停靠点；↑↓ 在导航项间移动；Enter 激活；焦点环必须完整可见 |
| 收起 | 不做可收起侧栏（窗口最小宽 960 时 220px 固定，避免工具栏二级形态）；若未来加收起，宽度 56px、图标居中、Tooltip 显示名称 |
| 图标 | 16px，常规/填充成对使用：未选中 Regular，选中 Filled（Fluent System Icons 风格约定，见 §8.16） |

```css
.sidebar {
  width: var(--size-sidebar); flex: none;
  display: flex; flex-direction: column;
  background: var(--surface-chrome);
  border-right: 1px solid var(--stroke-divider);
  padding: 8px;
}
.nav-item {
  position: relative; display: flex; align-items: center; gap: 8px;
  height: var(--size-row-nav); padding: 0 8px; border-radius: var(--radius-md);
  font: 400 13px/18px var(--font-ui); color: var(--text-secondary);
  cursor: default; user-select: none;
}
.nav-item:hover { background: var(--surface-hover); color: var(--text-primary); }
.nav-item[aria-current="page"] { background: var(--surface-selected); color: var(--text-primary); }
.nav-item[aria-current="page"]::before {
  content: ""; position: absolute; left: 0; top: 50%; translate: 0 -50%;
  width: 2px; height: 16px; border-radius: 2px; background: var(--accent-fg);
}
.nav-item:focus-visible { outline: 2px solid var(--stroke-focus-outer); outline-offset: -2px;
  box-shadow: inset 0 0 0 1px var(--stroke-focus-inner); }
```

### 8.3 搜索框（Search / Filter）

| 项 | 规格 |
|---|---|
| 位置 | 词库页顶部工具行（主内容区），或侧栏顶部；本应用放**词库页顶部**（标题栏 32px 保持纯净） |
| 高度 | 32px（与按钮对齐） |
| 结构 | 左 16px 搜索图标（`--text-tertiary`）→ 输入 → 右侧清空按钮（有内容时显示，24×24 图标按钮）→ 可选 kbd 提示 |
| 背景/描边 | `--surface-input` / `--stroke-control`；focus：`--accent-fg` 1px 边框 + `--surface-input-focus`；focus-visible 双环 |
| placeholder | “搜索单词或释义” 13px `--text-tertiary` |
| 快捷键 | `Ctrl+K` 聚焦；`Ctrl+F` 同；`Esc` 清空并失焦 |
| 过滤行为 | 输入 150ms 防抖；结果计数显示在右侧 `caption-12`：`共 42 个`；零结果走空状态（§8.12） |
| kbd 样式 | 见 §8.14，显示 `Ctrl K` |

### 8.4 词库列表行（Library Row）

| 项 | 规格 |
|---|---|
| 高度 | 44px（两行） |
| 结构 | 左：词库图标 20×20（或首字块 20×20 圆角 4，accent-scrim 底）；中：名称 13/18 strong + 副行 12/16（`n 个单词 · 最近练习：2026-12-01`）；右：hover/focus 时淡入的“导出/编辑/删除”图标按钮（24×24） |
| 背景 | 透明；hover `--surface-hover`；选中（当前词库）`--surface-selected` + 名称 `--text-primary` |
| 圆角 | 6px；行与行间距 2px；行左右 padding 8px |
| 分隔 | 不使用分割线（44px 行已有足够节奏）；只在“最近使用”与“全部”分组间用 1px `--stroke-divider` |
| 操作按钮 | 默认 `opacity:0`（但保持 tabbable，`:focus-visible` 时 `opacity:1`）；hover 行时 100ms 淡入；按钮禁止 `display:none`（会丢焦点） |
| 键盘 | ↑↓ 移动、Enter 进入该词库并返回、`Delete` 需二次确认（§8.13）、`F2` 编辑（可选） |
| 点击区域 | 整行可点（选中/进入由产品定：单击选中、双击进入；或单击直接进入——**规范建议单击选中、双击进入**，双击在行内不与 checkbox 冲突） |

### 8.5 单词行（Word Row：勾选 + 发音）

用于词库编辑与听写错词回顾列表；一行一个单词。

| 项 | 规格 |
|---|---|
| 高度 | 32px（命中区 ≥24px；触摸 40px） |
| 结构 | `[checkbox 16×16] 8px [单词 13/18 500?] 8px [释义 12/16 --text-secondary，单行截断] 弹性 [发音 button 24×24] [行内操作]` |
| 单词字重 | 13/18，**500 不可用**（只 400/600），用 400；当前/选中词用 600 |
| checkbox | 16×16，圆角 4，1px `--stroke-control`；checked 背景 `--accent-fill`、勾 `--text-on-accent`；focus-visible 双环（offset 2px） |
| 发音按钮 | 24×24 图标按钮，喇叭图标 16；hover `--surface-hover` + 图标 `--accent-fg`；点击播放（TTS），播放中图标切换为“停止/脉冲”并加 `--shadow-speaking` 的 1px ring（不是发光，只 1px 外环） |
| hover | 行背景 `--surface-hover`；checkbox 不变 |
| 选中/勾选 | 行背景不变（避免与 selected 状态混淆），仅 checkbox 变化 |
| 分隔 | 行之间 1px `--stroke-divider`（在列表容器内、左右缩进 8px），或 2px 行间距二选一；**同一列表只用一种** |
| 键盘 | ↑↓ 行移动；`Space` 切换勾选；`Enter` 播放发音；`Delete` 删除词（二次确认） |
| 空释义 | 显示 `—`（`--text-tertiary`），不要留空 |
| 超长单词 | `text-overflow: ellipsis` + `title` 属性；不允许撑开列宽 |

### 8.6 按钮（Primary / Secondary / Icon / Danger）

| 类型 | 高度 | padding | 圆角 | 字号/字重 | 背景 | 描边 | 文字 |
|---|---|---|---|---|---|---|---|
| Primary | 32 | 0 12 | 6 | 13/18 600 | `--accent-fill` | 无（或同色） | `--text-on-accent` |
| Primary hover | 32 | — | — | — | `--accent-fill-hover` | — | 同 |
| Primary pressed | 32 | — | — | — | `--accent-fill-pressed` | — | 同 |
| Primary disabled | 32 | — | — | — | `--accent-fill-disabled`（深 `#2a3b4d` / 浅 `#b9d2e8`） | — | `--text-disabled` |
| Secondary | 32 | 0 12 | 6 | 13/18 600 | 透明/`--surface-card` | `--stroke-control` 1px | `--text-primary` |
| Secondary hover | — | — | — | — | `--surface-hover` | `--stroke-control-hover` | — |
| Secondary pressed | — | — | — | — | `--surface-pressed` | — | — |
| Danger（破坏性） | 32 | 0 12 | 6 | 600 | 透明（默认）/ `--danger-fill`（强确认场景） | `--danger-border`（默认） | `--danger-fg` 或 `#fff`（实心） |
| Icon button | 28×28 | 0 | 6 | 图形 16 | 透明 | 无（hover 出现背景） | `--text-secondary` → hover `--text-primary` |
| 小按钮（行内） | 24 | 0 8 | 4 | 12/16 600 | 透明 | 1px `--stroke-control` | `--text-secondary` |

- **hover 不发光**：不做 `box-shadow: 0 0 12px accent`；只变背景/描边/文字。全应用唯一的“发光”是 TTS 播放中的 1px ring（`--shadow-speaking`），且它是状态不是 hover。
- 主按钮 hover 使用颜色 token 变亮（深色）/变深（浅色），不做位移。
- 按钮文字：动词开头，2–4 字（中文）；不使用 icon-only 主按钮（除非有 Tooltip + aria-label）。
- 间距：按钮组 gap 8px；主操作在右，次操作在左（Windows 对话框惯例），页面内主操作在工具栏右侧。
- 尺寸自适应：`min-width: 96px`；文字过长允许 padding 增大，不换行。

```css
.btn {
  display: inline-flex; align-items: center; justify-content: center; gap: 8px;
  height: var(--size-control); padding: 0 12px; border-radius: var(--radius-md);
  font: 600 13px/18px var(--font-ui); border: 1px solid transparent;
  transition: background-color var(--duration-faster) var(--ease-easy-ease),
              border-color var(--duration-faster) var(--ease-easy-ease),
              color var(--duration-faster) var(--ease-easy-ease);
  cursor: default;
}
.btn--primary { background: var(--accent-fill); color: var(--text-on-accent); }
.btn--primary:hover { background: var(--accent-fill-hover); }
.btn--primary:active { background: var(--accent-fill-pressed); transition-duration: var(--duration-ultra-fast); }
.btn--secondary { background: transparent; border-color: var(--stroke-control); color: var(--text-primary); }
.btn--secondary:hover { background: var(--surface-hover); border-color: var(--stroke-control-hover); }
.btn--secondary:active { background: var(--surface-pressed); }
.btn:disabled { background: var(--surface-disabled); border-color: var(--stroke-disabled); color: var(--text-disabled); }
.btn:focus-visible { outline: 2px solid var(--stroke-focus-outer); outline-offset: 1px;
  box-shadow: inset 0 0 0 1px var(--stroke-focus-inner); }
```

### 8.7 听写答题卡（Dictation Card）

**布局**（单列，居中，最大宽 640px；窗口 1180 时两侧留白 ≥ 240）：

```
┌ 答题卡（panel，padding 20，radius 12，1px stroke） ─────────────────┐
│ 顶行：进度「第 3 / 20 题」 12/16 tertiary ………… 词库名「四级核心」12/16 │
│ 进度条（6px，accent 填充，200ms）                                      │
│ 释义区（20/28 600 display；最多 2 行；中文释义可换行）                  │
│ 输入区（44px 高，18px 文字，居中，letter-spacing 0.02em，等宽感可选）  │
│ 反馈区（固定 20px 高，避免布局跳动）：图标 16 + 文案 13/18             │
│ 底部：主按钮「提交」 32px；次按钮「跳过」24px；快捷键提示 kbd           │
└──────────────────────────────────────────────────────────────────────┘
```

| 项 | 规格 |
|---|---|
| 卡片 | `--surface-panel` 背景 + `1px --stroke-default` + `--radius-xl`（12px）+ 无阴影（内容层，不浮起） |
| 内边距 | 20px（上下）/ 24px（左右，宽屏时） |
| 进度标签 | `caption-12`，`--text-tertiary`；数字 `tabular-nums`；`第 3 / 20 题` |
| 进度条 | 高 6px，圆角 pill，轨道 `--surface-input`，填充 `--accent-fill`；过渡 200ms decelerate-mid；`aria-valuenow` 同步 |
| 释义 | `title-20`（20/28 600），`--text-primary`，最多 2 行；无释义时显示单词本身并标注“（无释义）” |
| 输入框 | 高 44px；字号 18/24；居中或左对齐（建议左对齐 + 8px 左 padding，长词组不跳动）；`--radius-md`；focus：accent 边框 + 双环；禁用 spellcheck/autocomplete/autocapitalize |
| 反馈（正确） | 反馈区图标 `Checkmark` 16 + `正确`；反馈区文字 `--success-fg`；输入框边框 `--success-border`、背景 `--success-bg`；100ms 内出现 |
| 反馈（错误） | 图标 `Dismiss` + `正确答案：apple`；文字 `--danger-fg`；输入框 `--danger-border`/`--danger-bg`；错误抖动 150ms（reduced-motion 关闭） |
| 反馈（跳过） | 图标 `ArrowRight` + `已跳过，正确答案：apple`；`--warning-fg` |
| 自动推进 | 正确后 600ms 自动下一题（可在设置关闭）；错误需用户点「下一题」或 Enter；自动推进期间焦点留在输入框 |
| 按钮 | 主「提交」；命中后变「下一题」（文案随状态更新，避免禁用主按钮导致焦点丢失）；「跳过」为次按钮（24px） |
| 键盘 | 输入框默认聚焦；Enter 提交；正确时 Enter 立即下一题（不必等 600ms）；Esc 跳过需确认？不，Esc 仅失焦，跳过需点击/`Ctrl+→` |
| TTS 状态 | 题干区域右上角显示喇叭状态（播放中图标 + `--shadow-speaking` 1px ring）；点击可重播；TTS 失败时内联提示“语音播放失败，可点击重试”（`--warning-fg`） |
| 宽度 | `max-width: 640px; margin: 0 auto;`；窗口 < 1024 时 padding 减小到 16px |

### 8.8 结果页评分（Result Page）

| 项 | 规格 |
|---|---|
| 布局 | 居中单列，最大宽 720px；间距 24/32px |
| 正确率大数字 | `display-40`（40/52 600，Display），tabular-nums；后缀 `%` 用 20/28 600 次级对齐；颜色：≥80% `--text-primary`；50–79% `--text-primary`；<50% `--text-primary`（**数字本身不用语义色**，克制）；正确率条/环用 accent |
| 环形/条 | 优先用 8px 高的横向条（更易读、不做装饰性环）；长度 = 正确率；200ms decelerate-mid；轨道 `--surface-input` |
| 统计三列 | “答对 18 / 错误 2 / 正确率 90%”：数字 20/28 600 tabular，标签 12/16 tertiary；三列 gap 24px，等宽 |
| 结果文案 | 一句 `body-14` 评价（中性、不夸张）：≥90 “很稳，继续保持”；70–89 “不错，错词再看一遍”；<70 “先重练错词” |
| 错词列表 | 每行 32px：错误词 13/600 + 你的答案 12/16 danger + 正确答案 12/16 success + 发音 24 按钮 |
| 操作 | 主「错词重练」（primary，有错词时）；「再来一轮」（secondary）；「返回词库」（tertiary/文字按钮）；按钮组 gap 8px，靠右或居中二选一（建议居中） |
| 动效 | 进入 250ms decelerate-mid；数字不做滚动计数（避免干扰）；错词逐条出现最多 6 条（每条 30ms 递增），其余直接显示；reduced-motion 全关 |

### 8.9 统计表（Stats Table）

| 项 | 规格 |
|---|---|
| 结构 | `[单词 13/18] [释义 12/16 截断] [练习次数 右对齐 tabular] [正确率 右对齐 tabular] [正确率条 4px] [薄弱标记]` |
| 行高 | 32px（表头 32px）；触摸 36px |
| 表头 | `caption-12-strong`，`--text-tertiary`，底部 1px `--stroke-strong`；数字列右对齐 |
| 数值 | 全部 `font-variant-numeric: tabular-nums`；百分比保留整数（≤100%）；次数整数 |
| 对齐 | 文本列左对齐；数字列**右对齐**；正确率条列固定宽 96px（条 72 + 数字 24） |
| 排序 | 默认“正确率升序（薄弱词优先）”；表头可点击排序，当前排序列显示 8px 上/下箭头 + `aria-sort` |
| 正确率条 | 高 4px、圆角 pill、轨道 `--surface-input`；填充 `--accent-fill`（不按阈值换色）；<50% 时行尾显示 6px 危险圆点 + 文字“薄弱”（语义色只用在圆点/文字，不铺整条） |
| 行状态 | hover `--surface-hover`；选中（多选导出）`--surface-selected`；focus-visible 双环（`outline-offset:-2px`） |
| 空值 | 无统计记录显示 `—`（tertiary），不显示 0/0 或 NaN |
| 长列表 | 虚拟滚动（>200 行时）；表头 sticky（背景 `--surface-panel-solid`，避免滚动时透明穿透） |
| 导出 | 工具栏右侧「导出 CSV」次按钮；不改变表格密度 |

### 8.10 设置页控件（Settings）

| 控件 | 规格 |
|---|---|
| 设置行 | 44px；左侧 label 13/18 + hint 12/16 tertiary（hint 在 label 下方，行高可到 56px）；右侧控件右对齐 |
| 分组 | 分组标题 12/16 600 tertiary，行高 32；分组内行之间 1px `--stroke-divider`，分组间 24px |
| 开关（Switch） | 轨道 40×20，r pill，off `--surface-input` + 1px `--stroke-control`；on `--accent-fill`；thumb 14×14 白色，2px 边距；动画 150ms easy-ease；focus-visible 双环（外环） |
| 滑块（语速） | 轨道 4px，`--surface-input`；已填段 `--accent-fill`；thumb 16px 圆形 `--text-primary`（深色）/白 + 1px `--stroke-strong`（浅色）；高度 32px 命中区；focus-visible 双环 |
| 下拉（Select） | 高 32，r 6，`--surface-input`，1px `--stroke-control`；展开面板用 `.glass`（blur 16/saturate 140%）+ `--shadow-8`；选项行 28px |
| 数字输入 | 高 32，宽度按内容；右对齐 tabular-nums；步进按钮隐藏（用键盘 ↑↓） |
| 保存反馈 | 设置即时保存（无需“保存”按钮），错误用内联消息（§8.11），成功后不弹 Toast（克制） |
| 键盘 | Tab 顺序按 DOM；Space 切换开关；↑↓ 调滑块 5%；输入框 Enter 提交/失焦保存 |
| 危险操作 | “清空统计数据”用 Danger 文字按钮 + 模态确认（§8.13） |

### 8.11 Toast / 内联消息（Inline Message）

**Toast**（只在“跨页面/异步完成”时用；普通表单错误用内联）：

| 项 | 规格 |
|---|---|
| 位置 | 窗口右上角，距标题栏 12px、距右 12px；z-index 高于模态（Toast 可覆盖模态） |
| 尺寸 | min-height 40px，pad 10px 12px，min-width 280，max-width 400；圆角 8；`--shadow-16` |
| 结构 | 状态图标 16（success/warn/danger/info）+ 8px + 文案 13/18 + 可选关闭 24×24 |
| 背景 | 用 `.glass`（blur 16）或 `--surface-glass-strong`（透明窗口上更稳）；描边 `--stroke-default` |
| 停留 | 4s 自动消失；hover 暂停计时；最多同时 3 条，垂直堆叠 gap 8px；新 Toast 在顶部 |
| 动效 | 进入 250ms decelerate-mid，退出 150ms accelerate-mid；reduced-motion 直接显示/消失 |
| 语义 | `role="status"` + `aria-live="polite"`；错误类 Toast 用 `role="alert"`（谨慎使用） |

**内联消息**（表单/答题反馈）：

| 项 | 规格 |
|---|---|
| 高度 | 最小 20px（答题反馈预留固定高度防跳动）；表单错误可 2 行 |
| 结构 | 图标 16 + 6px + 文案 12/16（输入框下方） |
| 颜色 | success `--success-fg` / warning `--warning-fg` / danger `--danger-fg` / info `--info-fg` |
| 边框 | 表单级错误块用 1px `--danger-border` + `--danger-bg` + 8px padding；单字段错误只改输入框边框与下方文字 |
| 出现 | 在 100ms 内出现；不得只闪一下 |

### 8.12 空状态（Empty State）

| 项 | 规格 |
|---|---|
| 位置 | 内容区垂直/水平居中（列表内则距顶 32px，不强行垂直居中） |
| 图标 | 32px，`--text-tertiary`，或 48px 容器 + 24px 图标；不使用彩色插画 |
| 标题 | 14/20 600，`--text-primary` |
| 描述 | 12/16，`--text-tertiary`，最多 2 行，max-width 320 |
| 操作 | 主按钮（32px）或文字按钮；文案具体（“导入 JSON 词库”而不是“开始”） |
| 间距 | 图标→标题 12px，标题→描述 4px，描述→按钮 16px |
| 场景 | 无词库 / 搜索无结果 / 无统计数据 / 听写范围为 0 |
| 差异 | 搜索无结果时不显示主按钮，只显示“清空搜索”文字按钮 |

### 8.13 模态确认（Modal / Confirm）

| 项 | 规格 |
|---|---|
| 触发 | 删除词库/清空统计/丢弃未保存编辑 |
| 尺寸 | 宽 420px；`min(420px, 92vw)`；max-height 80vh，内容超出滚动 |
| 结构 | 标题 16/22 600 + 正文 13/20（最多 3 行）+ 按钮行（右对齐：取消 secondary + 确认 primary/danger） |
| 内边距 | 24px；标题→正文 8px；正文→按钮 24px；按钮 gap 8px |
| 遮罩 | `--surface-overlay`（或 `rgba(0,0,0,0.5)` 深色）；**默认不加全窗口 backdrop blur**（性能与“遮罩不要抢戏”）；若产品坚持，仅允许玻璃对话框卡片 blur 16px，面积 ≤ 40% 视口 |
| 焦点 | 打开时焦点移到**安全选项**（取消）或标题；Esc 关闭 = 取消；Enter 触发默认按钮（破坏性操作不要把 Enter 绑定到确认） |
| 焦点陷阱 | 模态内焦点循环（Tab 不逃出）；关闭后返回触发按钮 |
| 形成 | 进入 200ms decelerate-mid（opacity + scale .98→1）；退出 150ms accelerate-mid |
| 破坏性确认 | 确认按钮用 danger 实心；文案必须写清对象（“删除词库「四级核心」？”） |

### 8.14 键帽（Kbd）/ 快捷键提示

| 项 | 规格 |
|---|---|
| 尺寸 | 高 18px；padding 0 5px；圆角 4px |
| 字体 | `mono-12` 11/16（12px 时用 11px 字体以放进 18px 高）；单字符键帽宽度 ≥18px |
| 颜色 | 背景 `--surface-input`；描边 `--stroke-control`；文字 `--text-secondary`；底部 inset 1px 高光（做成“键帽”感，但不做 3D 阴影） |
| 组合键 | `Ctrl` + `K` 分别显示两个键帽，中间 4px 间隔；不显示 `+` 字符（更接近 Raycast 风格） |
| 用法 | 仅作为“加速提示”，不可替代可点击控件；出现在搜索框右侧、命令面板行尾、主按钮旁 |
| 无障碍 | kbd 元素 `aria-hidden="true"`，同时提供给屏幕阅读器的 `aria-keyshortcuts` 在真实控件上声明 |

```css
.kbd {
  display: inline-grid; place-items: center; min-width: 18px; height: 18px; padding: 0 5px;
  border: 1px solid var(--stroke-control); border-radius: var(--radius-sm);
  background: var(--surface-input); color: var(--text-secondary);
  font: 400 11px/16px var(--font-mono); font-variant-numeric: tabular-nums;
  box-shadow: inset 0 -1px 0 var(--stroke-subtle);
  user-select: none;
}
```

### 8.15 Tooltip

| 项 | 规格 |
|---|---|
| 触发 | hover 500ms / 键盘 focus 立即显示（键盘用户需要） |
| 尺寸 | 高 28px，pad 4px 8px，r 4px，max-width 240；文字 12/16 |
| 外观 | 背景 `--surface-glass-strong`（不透明足够高）+ 1px `--stroke-subtle` + `--shadow-8`；不用模糊（浮层面积小，但避免“双层玻璃”） |
| 位置 | 默认图标/按钮上方 8px；屏幕边缘自动翻转 |
| 语义 | `role="tooltip"`，通过 `aria-describedby` 关联；不可交互（不包含按钮） |

### 8.16 图标（Fluent System Icons）

- 使用 **MIT 许可**的 [Fluent System Icons](https://github.com/microsoft/fluentui-system-icons)（`Regular` 与 `Filled` 两套；选中/激活用 Filled，其余 Regular）。**不要**用 `Segoe Fluent Icons` 字体图标（系统字体授权限制，不能随应用分发）。
- 尺寸：按 Fluent 的光学尺寸使用 **16 / 20 / 24 / 28 / 32 / 48px**，不要用 CSS 把 24 缩放到 13.5 这类非整数尺寸（要 16 就取 16 的 SVG 源，保证笔画一致）。
- 推荐映射（`Fluent System Icons` 名称）：
  - 导航：`LibraryRegular/LibraryFilled`、`HeadphonesRegular`、`DataTrendingRegular`、`SettingsRegular`
  - 操作：`AddRegular`、`EditRegular`、`DeleteRegular`、`DownloadRegular`、`UploadRegular`、`SearchRegular`、`DismissRegular`、`CheckmarkRegular`
  - 听写：`Volume1Regular`（播放）、`StopRegular`（停止）、`ArrowRightRegular`（下一题）、`ArrowCounterclockwiseRegular`（重播）
  - 窗口三键：`SubtractRegular`、`SquareRegular`/`RestoreRegular`、`DismissRegular`（10px，需用 16px 源缩小到 10 时注意笔画密度，或用 10px 专门导出；`⚠️ 需真机验证` 视觉效果）
- 线性图标 16px 描边 ≈1.5px；填充图标仅用于 16/20 的选中态；图标颜色一律 `currentColor`（跟随文字层级），仅 accent/语义图标例外。
- 图标与文字间隔 8px（行内）/ 6px（按钮内）；纯图标按钮必须 `aria-label` + Tooltip。
- 来源：[Fluent 2 Iconography（系统图标 MIT、尺寸随使用场景、12px 仅信息不宜交互）](https://fluent2.microsoft.design/iconography)、[Fluent System Icons 仓库](https://github.com/microsoft/fluentui-system-icons)。

---

## 9. Tauri v2 实现建议（Windows 无边框 + 真实 Acrylic）

> 本节是工程实现规范。原则：**DWM 系统 backdrop 是唯一“真桌面模糊”来源；Tauri 内置 windowEffects 可用于 MVP，但要清楚它在不同 build 上走不同实现，生产环境建议用显式 DWM 调用锁定行为。**

### 9.1 版本矩阵与材料能力

| 系统 | build | 可用的真实 Acrylic 路径 | 本应用策略 |
|---|---|---|---|
| Windows 11 22H2 及以后（含 23H2/24H2） | ≥ 22621 | **DWM `DWMWA_SYSTEMBACKDROP_TYPE = DWMSBT_TRANSIENTWINDOW`**（Desktop Acrylic；[DWM_SYSTEMBACKDROP_TYPE 文档](https://learn.microsoft.com/en-us/windows/win32/api/dwmapi/ne-dwmapi-dwm_systembackdrop_type)，最低客户端 Windows 11 Build 22621） | **首选**：显式 DWM 调用（§9.2/§9.3），真机验证 |
| Windows 11 21H2 | 22000–22620 | 无公开 backdrop enum；可用 `DWMWA_MICA_EFFECT`（未文档化，1029）做 Mica；Acrylic 只能走未文档化 `SetWindowCompositionAttribute` | 降级为纯色（或实验性 SWCA，不推荐生产） |
| Windows 10 1809+ | ≥ 17763 | 未文档化 SWCA `ACCENT_ENABLE_ACRYLICBLURBEHIND`（window-vibrancy 的旧路径） | 纯色降级；若产品要求“玻璃感”，可在 Win10 上实验性 SWCA，但必须接受拖拽/缩放掉帧 |
| Windows 10 早期 / Win7 | < 17763 | 无 | 纯色降级 |

依据：
- DWM `DWMSBT_TRANSIENTWINDOW` 在 Windows 11 上对应 **Desktop Acrylic（Background Acrylic）**（[枚举文档](https://learn.microsoft.com/en-us/windows/win32/api/dwmapi/ne-dwmapi-dwm_systembackdrop_type)）；`DWMSBT_MAINWINDOW` 对应 Mica，`DWMSBT_TABBEDWINDOW` 对应 Mica Alt。
- `window-vibrancy` 0.8.1 源码显示：`apply_acrylic` 在 **build ≥ 22523** 时调用 `dwm_set_window_attribute(DWMWA_SYSTEMBACKDROP_TYPE, DWMSBT_TRANSIENTWINDOW)`，否则回落到 `SetWindowCompositionAttribute(ACCENT_ENABLE_ACRYLICBLURBEHIND)`；`apply_mica` 在 build ≥ 22523 用 `DWMSBT_MAINWINDOW`，22000–22522 用未文档化 `DWMWA_MICA_EFFECT(1029)`（[源码](https://docs.rs/window-vibrancy/0.8.1/src/window_vibrancy/windows.rs.html)）。
- SWCA Acrylic 的官方警告：在 Windows 10 v1903+ 与 Windows 11 build 22000 上 resize/drag 会卡顿，是未文档化 API 的已知缺陷（[apply_acrylic 文档](https://docs.rs/window-vibrancy/latest/window_vibrancy/fn.apply_acrylic.html)）。
- 微软官方 Win32/WPF/WinUI 项目也在从 SWCA 迁移到公开 DWM API：PowerToys 的 AltWindowCycle 改用 `DWMWA_SYSTEMBACKDROP_TYPE` + `DWMSBT_TRANSIENTWINDOW`（22H2+），旧系统回退为纯色（[PowerToys PR #48875](https://github.com/microsoft/PowerToys/pull/48875)）。
- **Windows 11 24H2（build 26100）**：仍支持 DWM system backdrop（同一 API/同一枚举，不属于版本新增），我们走 DWM 路径；社区报告显示 24H2 上 **未文档化 SWCA 行为波动**（[WPF Fluent 实现文章（社区，2026）](https://www.volcengine.com/article/3838273)，以及 24H2 透明/Mica 显示异常讨论（[Microsoft Q&A](https://learn.microsoft.com/zh-cn/answers/questions/2113444/24h2-mica)））→ **生产环境禁止在 24H2 依赖 SWCA**（`⚠️ 需真机验证` 具体 24H2 补丁行为）。

#### 9.1.1 DWM 系统 backdrop 与未文档化 SWCA 的差异（选型依据）

| 维度 | **DWM `DWMWA_SYSTEMBACKDROP_TYPE`**（公开 API） | **`SetWindowCompositionAttribute` + `ACCENT_ENABLE_ACRYLICBLURBEHIND`**（未公开 API） |
|---|---|---|
| 官方文档 | ✅ [DwmSetWindowAttribute / DWM_SYSTEMBACKDROP_TYPE](https://learn.microsoft.com/en-us/windows/win32/api/dwmapi/ne-dwmapi-dwm_systembackdrop_type)（最低 Win11 22621） | ❌ 无官方文档（第三方逆向的 `WINDOWCOMPOSITIONATTRIBDATA`/`ACCENT_POLICY`，见 window-vibrancy 源码） |
| 可用系统 | Win11 22H2（22621）+；Win10 无公开等价 | Win7/Win10/Win11 均有可用实现，但新系统有兼容性风险 |
| 观感 | 系统 Desktop Acrylic（Windows 11 上对应“最亮变体”的 background acrylic）；随系统主题/版本升级变化 | 近似亚克力（Aero 风格），可在 Win10 上指定 GradientColor；Win11 上颜色/行为受系统合成影响 |
| 可自定义 tint | **不能**（由 OS 定义；我们通过 CSS scrim 着色，见 §5.2） | 可通过 `GradientColor` 指定（但 Win11 实际观感与 Win10 不同，且高 DPI/圆角下常出问题） |
| 窗口失焦回退 | 由 DWM/系统策略处理（Acrylic 文档：background acrylic 失焦变纯色）**（`⚠️ 需真机验证` 是否对纯 Win32 DWM 路径同样生效）** | 依赖应用自行处理，通常不会自动回退 |
| 性能 | 系统级合成，通常稳定；拖动/缩放性能取决于驱动与 DWM | 官方 crate 警告：Win10 v1903+ 与 Win11 build 22000 上拖拽/缩放会卡顿（未文档化 API 缺陷） |
| 圆角/阴影交互 | 与 `DWMWA_WINDOW_CORNER_PREFERENCE`、`shadow` 组合可控；需要 `transparent` 窗口 | 已知与圆角/阴影/窗口状态互相影响：开启 acrylic 后关闭会破坏边框/阴影，直角与大圆角切换需要重置（[Microsoft Q&A](https://learn.microsoft.com/zh-cn/answers/questions/5644612/acrylicutil)） |
| 24H2 及以后 | 走同一公开枚举，风险低 | 社区报告行为波动（见上）；不应作为生产依赖 |
| **本应用结论** | **✅ 首选**（Win11 22H2+） | ❌ 仅作为 Win10 兼容的“可选实验”，默认关闭 |


### 9.2 `tauri.conf.json` 窗口配置片段（Windows 目标）

```json
{
  "$schema": "https://schema.tauri.app/config/2",
  "productName": "English Dictation",
  "version": "0.1.0",
  "identifier": "com.english-dictation.app",
  "app": {
    "windows": [
      {
        "label": "main",
        "title": "English Dictation",
        "width": 1180,
        "height": 760,
        "minWidth": 960,
        "minHeight": 600,
        "center": true,
        "resizable": true,
        "maximizable": true,
        "minimizable": true,
        "closable": true,
        "decorations": false,
        "transparent": true,
        "shadow": true,
        "visible": false,
        "noRedirectionBitmap": true,
        "windowEffects": {
          "effects": ["acrylic"],
          "color": [24, 24, 27, 180]
        }
      }
    ]
  }
}
```

> 该 JSON 是**目标配置**，字段含义与平台差异如下；`windowEffects` 与 `color` 在真实 schema 校验失败时的处理见下方"校验与备选"。

| 字段 | 值 | 含义 / 平台差异 |
|---|---|---|
| `decorations` | `false` | 去掉系统标题栏/边框，使用 §8.1 自定义标题栏 |
| `transparent` | `true` | **windowEffects 的前置条件**（Tauri 文档明确“Window effects. Requires the window to be transparent”）。同时必须在 CSS 里 `html, body { background: transparent; }`，否则效果被页面背景遮住（[Tauri config `windowEffects`](https://v2.tauri.app/reference/config/#windoweffectsconfig)、[JS `setEffects()` 说明](https://v2.tauri.app/reference/javascript/api/namespacewebviewwindow/#seteffects)） |
| `shadow` | `true`（首选） | Windows 上：`false` 对带装饰窗口无影响（阴影常开）；`true` 会让**无边框窗口**获得 1px 白边、Windows 11 上带圆角（Tauri 配置文档原文）。我们靠 DWM `DWMWA_BORDER_COLOR = DWMWA_COLOR_NONE(0xFFFFFFFE)` 去掉白边（§9.6）；若真机出现 Win10 浅色黑边/7–8px 非客户区问题，切 `false`（备选 B，§9.6） |
| `visible` | `false` | 首帧前不显示，前端 `requestAnimationFrame` 后调用 `show()`，避免透明窗口白屏闪烁 |
| `noRedirectionBitmap` | `true` | `WS_EX_NOREDIRECTIONBITMAP`，可避免透明窗口在 WebView2 内容渲染前的白色闪烁（[Tauri WindowBuilder 文档](https://docs.rs/tauri/2.12.3/tauri/window/struct.WindowBuilder.html)）；**与 DWM backdrop 的组合需真机验证**（`⚠️ 需真机验证`；若 backdrop 不生效，先移除该字段再测） |
| `windowEffects.effects` | `["acrylic"]` | Windows 支持值见下方“effects 取值全集”表；多个冲突效果只应用第一个；Windows 上推荐单独 `["acrylic"]` 或 `["mica"]`（不要同时列） |
| `windowEffects.state` | 不在配置里使用 | **macOS Only**（`followWindow` / `active` / `inactive`），在 Windows 被忽略；窗口焦点双态由我们自己的 CSS + DWM 处理（Tauri 官方字段文档明确 macOS only：`WindowEffectsConfig.state`） |
| `windowEffects.radius` | 不在配置里使用 | **macOS Only**；Windows 圆角走 DWM `DWMWA_WINDOW_CORNER_PREFERENCE` |
| `windowEffects.color` | `[24, 24, 27, 180]` | Tauri 的 `Color` 是 **RGBA**（“A tuple struct of RGBA colors”，[tauri-utils Color 文档](https://docs.rs/tauri-utils/latest/tauri_utils/config/struct.Color.html)）；平台差异：**只影响 `Blur` / `Acrylic` 且在 Windows 10 v1903+ 生效；Windows 11 上无效果**（Tauri 字段原文）；macOS 只影响 Liquid Glass。也就是说 Win11 的 DWM Acrylic 色调由 OS 决定，我们通过 CSS scrim 校准（§5.2）。若 CLI/schema 不接受数组形式，改用十六进制字符串或删除该字段（`⚠️ 需验证` 当前 Tauri 版本的 config Color 反序列化格式） |
| `windowEffects.interactive` | 不使用 | macOS 27+ Liquid Glass 专用；Windows 忽略 |

**`windowEffects.effects` 取值全集（JSON 字符串，按 [Tauri WindowEffect](https://docs.rs/tauri/latest/tauri/window/enum.Effect.html) 序列化）**：

| 字符串值 | 平台 | 说明 |
|---|---|---|
| `"acrylic"` | Windows 10/11 | 亚克力；本应用目标效果（新 build 内部走 DWM，旧 build 走 SWCA） |
| `"mica"` | Windows 11 only | 跟随系统深浅的 Mica（DWM `DWMSBT_MAINWINDOW`） |
| `"micaDark"` / `"micaLight"` | Windows 11 only | 强制暗/亮 Mica，仅在系统对应模式开启时生效 |
| `"tabbed"` / `"tabbedDark"` / `"tabbedLight"` | Windows 11 only | Mica Alt（`DWMSBT_TABBEDWINDOW`），适合带标签页标题栏的应用 |
| `"blur"` | Windows 7/10/11(22H1) | 系统 blur（旧路径），本应用不用 |
| macOS 专用值 | macOS | `appearanceBased`、`light`、`dark`、`mediumLight`、`ultraDark`、`titlebar`、`selection`、`menu`、`popover`、`sidebar`、`headerView`、`sheet`、`windowBackground`、`hudWindow`、`fullScreenUI`、`tooltip`、`contentBackground`、`underWindowBackground`、`underPageBackground`、`liquidGlassRegular`、`liquidGlassClear`（详见枚举文档） |

> 规则：`effects` 是一个数组，**冲突效果只应用第一个受支持的**；Windows 上只写 `["acrylic"]` 或 `["mica"]`，不要把 `acrylic` 和 `mica` 同时列。  
> `state`（`followWindow` / `active` / `inactive`）是 **macOS 专用**：`followWindow` = 跟随窗口激活状态；`active` = 永远按 active 材料渲染；`inactive` = 永远按 inactive 材料渲染。Windows 上请用 §7 的 `data-focused` 方案替代。  
> `radius`（圆角）同字段也是 **macOS 专用**；Windows 圆角走 DWM（§9.6）。  
> **`color` 的通道顺序（重要）**：Tauri `tauri_utils::config::Color` 文档写明是 **RGBA 元组**；`window-vibrancy` 源码把 `(r,g,b,a)` 组装为 `GradientColor = r | g<<8 | b<<16 | a<<24`，即 API 入参是 **RGBA**（原生 `ACCENT_POLICY.GradientColor` 的位布局为 0xAABBGGRR，但 crate 已转换）。因此 JSON 里写 `[24,24,27,180]` 表示 RGBA，**不是 BGRA**；且该字段**在 Windows 11 上无效果**（只影响 Win10 v1903+ 的 Blur/Acrylic），生产配置可以不写它，改由 CSS scrim 控制色调。  
> **校验**：不同 Tauri 版本的配置 `Color` 反序列化可能只接受十六进制字符串 `"#18181BB4"`（RGBA 顺序）或数组；以 `tauri dev` 实际 schema 报错为准（见 §12 R8）。


**备选（更可控的生产路径）**：把 `windowEffects` 从配置中移除，在 Rust `setup` 中显式调用 DWM（§9.3）。这样能明确版本门槛、统一设置圆角/边框颜色/暗色模式，不依赖 Tauri 内部对 `window-vibrancy` 的版本绑定。

### 9.3 Rust 侧建议：显式 DWM 系统 backdrop（推荐）

**依赖（Cargo.toml，示意）**：

```toml
[target.'cfg(target_os = "windows")'.dependencies]
windows = { version = "0.58", features = ["Win32_Foundation", "Win32_Graphics_Dwm"] }
windows_version = "0.2"
```

> `windows` crate 的版本需与 Tauri v2 工程锁定的版本对齐；`window.hwnd()` 返回的 `HWND` 类型必须来自同一个 `windows` crate 版本，否则需用 `raw_window_handle` 转换。以下代码为**结构示意**，常量/类型随 crate 版本可能需调整（`⚠️ 需按实际 crate 版本编译验证`）。

```rust
// src-tauri/src/window_material.rs（示意）
use tauri::{Emitter, Manager, WebviewWindow};

#[cfg(target_os = "windows")]
pub fn apply_acrylic_backdrop(window: &WebviewWindow) -> Result<(), String> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_SYSTEMBACKDROP_TYPE,
        DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
    };

    // 1) 版本门槛：DWM system backdrop 从 Win11 22H2（22621）起有公开文档支持
    let build = windows_version::OsVersion::current().build;
    if build < 22621 {
        return Err(format!("DWM system backdrop unsupported on build {build}"));
    }

    let hwnd: HWND = window.hwnd().map_err(|e| e.to_string())?;

    unsafe {
        // 暗色/亮色由应用主题决定；这里示例为深色
        let dark: u32 = 1;
        DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark as *const _ as _, 4)
            .map_err(|e| e.to_string())?;

        // DWMSBT_TRANSIENTWINDOW = 3 → Windows 11 上的 Desktop Acrylic
        let backdrop: u32 = 3;
        DwmSetWindowAttribute(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, &backdrop as *const _ as _, 4)
            .map_err(|e| e.to_string())?;

        // DWM 窗口圆角：DWMWCP_ROUND = 2（Win11 22000+）
        let round: u32 = 2;
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &round as *const _ as _, 4);

        // 去掉无边框窗口的 1px 白边：DWMWA_COLOR_NONE = 0xFFFFFFFE（Win11 22000+）
        let none: u32 = 0xFFFF_FFFE;
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_BORDER_COLOR, &none as *const _ as _, 4);
    }
    Ok(())
}

pub fn setup_material(app: &tauri::App) {
    let Some(window) = app.get_webview_window("main") else { return };
    #[cfg(target_os = "windows")]
    {
        match apply_acrylic_backdrop(&window) {
            Ok(()) => {}
            Err(err) => {
                // 降级：前端切到 data-material="fallback"（纯色 + 噪点）
                eprintln!("[material] acrylic fallback: {err}");
                let _ = window.emit("material-fallback", ());
            }
        }
    }
}
```

注册（`lib.rs`）：

```rust
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            window_material::setup_material(app);
            // 注意：不要在这里 show()。窗口以 visible:false 创建，
            // 由前端在首帧渲染完成后调用 show()（见下方 TS 片段与 §9.2 / §9.10）。
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
```

前端“首帧后显示”（避免透明窗口白闪）：

```ts
import { getCurrentWindow } from "@tauri-apps/api/window";
// React: 在根组件 useEffect 内调用一次
export async function revealWindowAfterFirstPaint(): Promise<void> {
  await new Promise<void>((resolve) =>
    requestAnimationFrame(() => requestAnimationFrame(() => resolve()))
  );
  await getCurrentWindow().show();
}
```

> 也可直接使用 Tauri 内置 effects（MVP 阶段）：`windowEffects: { effects: ["acrylic"] }`。其 Windows 实现会落到 `window-vibrancy` 同款路径（新 build 走 DWM，旧 build 走 SWCA）；依据：[tauri::window::Effect](https://docs.rs/tauri/latest/tauri/window/enum.Effect.html)（`Acrylic`：Windows 10/11 only，并注明 Win10 v1903+/Win11 22000 上 resize/drag 性能差）、[window-vibrancy windows.rs](https://docs.rs/window-vibrancy/0.8.1/src/window_vibrancy/windows.rs.html)。若用内置方案，**不要**在 Win11 上期待 `color` 生效，也不要在旧 build 上开启动画/缩放密集操作。

**Rust 侧能力清单**（与前端约定的事件）：

| 事件/命令 | 方向 | 用途 |
|---|---|---|
| `material-fallback` | Rust → TS | DWM 调用失败/不支持 → 前端 `data-material="fallback"` 纯色 |
| `window-focus-changed` | Rust → TS（可选） | 若 `onFocusChanged` 在某些 WebView2 版本不可靠时做兜底（payload: boolean） |
| `theme-changed` | Rust → TS | 跟随系统主题（读取注册表 `AppsUseLightTheme`）后切换 `data-theme`；也可由前端 `matchMedia('(prefers-color-scheme)')` + Tauri `theme()` API 处理 |
| `toggle_maximize` 等 | TS → Rust（Tauri 内建命令） | 三键按钮/双击标题栏 |
| `set_window_effect`（自定义命令，可选） | TS → Rust | 运行中切换 Acrylic ↔ Mica ↔ solid（设置页“材料”选项时使用；默认不暴露给用户） |

### 9.4 焦点监听与 `data-focused` 联动（推荐实现）

- **JS 端（主路径）**：`getCurrentWindow().onFocusChanged(...)`，见 §7.1 代码；该 API 监听窗口焦点变化事件，官方示例：[Tauri JS `onFocusChanged`](https://v2.tauri.app/reference/javascript/api/namespacewindow/#onfocuschanged)。
- **DOM 兜底**：`window.addEventListener('focus'/'blur')`，用于纯浏览器 `pnpm dev` 预览。
- **Rust 端（可选）**：`on_window_event` 匹配 `tauri::WindowEvent::Focused(bool)`；若要在失焦时重新应用 DWM（实验性），可以用它触发一次 `apply_acrylic_backdrop` 或 emit 事件：

```rust
// 注意：需要 use tauri::Emitter; 才能调用 emit
let window = app.get_webview_window("main").unwrap();
let emitter = window.clone();
window.on_window_event(move |event| {
    if let tauri::WindowEvent::Focused(focused) = event {
        // 前端已在 onFocusChanged 里处理；此处仅用于诊断/必要时重设材料
        let _ = emitter.emit("window-focus-changed", *focused);
    }
});
```
（Rust API：[`tauri::WindowEvent`](https://docs.rs/tauri/latest/tauri/enum.WindowEvent.html)；`emit` 需要 `use tauri::Emitter;`。`onFocusChanged` 已经覆盖常规场景，Rust 侧不必重复实现焦点样式。）

- **时序约定**：窗口失焦 → 先收到 Tauri 事件/DOM 事件 → `data-focused="false"` 在同一 tick 生效；CSS 过渡 200ms。**不要**用 `setTimeout` 延迟失焦样式（会与“再次聚焦”竞态）。
- **首次启动**：`index.html` 内联 `data-focused="true"`；`initWindowFocusState()` 在 React `useEffect` 中执行一次，并把 unlisten 放进 cleanup。

### 9.5 无边框窗口的拖拽 / 缩放 / 双击最大化 / 右键菜单

| 能力 | 推荐约定 | 实现/权限 |
|---|---|---|
| 拖拽 | 标题栏空白区（含标题文字）可拖拽；三键、图标按钮、搜索框不可拖拽 | 在空白容器上放 `data-tauri-drag-region`（Tauri 官方窗口定制教程），JS/Rust 调用 `startDragging()` 需要 `core:window:allow-start-dragging`（[Window Customization](https://v2.tauri.app/learn/window-customization/)） |
| 双击最大化/还原 | 双击拖拽区切换最大化；最大化按钮逻辑同双击 | Tauri 的 drag-region 已内建“双击切换最大化”（v2.11.3 修复了 `maximizable=false` 时仍会最大化的问题）；**已知 bug**：从最大化双击还原时尺寸/位置可能不恢复（[tauri#11945](https://github.com/tauri-apps/tauri/issues/11945)）→ 在 Rust 侧记录 `last_normal_size/position`，`WindowEvent::Resized` 时更新，`Unmaximize` 后 `set_size/set_position` 兜底；真机回归测试必测 |
| 缩放 | 优先依赖系统无边框窗口的**不可见缩放边框**：tao 的 undecorated 窗口在 Windows 仍保留约 7–8px 非客户区（`SM_CXSIZEFRAME+SM_CXPADDEDBORDER`），四边/四角 `WM_NCHITTEST` 返回缩放区；实测参考 [nuphus PR #34](https://github.com/mrpulor-gh/nuphus/pull/34)。若透明窗口导致边缘不可点：在四边/四角放 6–8px 透明热区，`mousedown` 调 `startResizeDragging(direction)`（权限 `core:window:allow-start-resize-dragging`，**不在** `core:window:default` 内） | 建议保留系统缩放，不额外做 8 个 div（样式/命中更简单）；若做，方向值 `North/South/East/West/NorthEast/...`（Tauri JS API `startResizeDragging(direction)`，[JS API](https://v2.tauri.app/reference/javascript/api/namespacewindow/#startresizedragging)） |
| 标题栏右键 | 显示应用级窗口菜单（最小化/最大化/关闭/移动/大小/关于），位置贴鼠标 | Tauri 无内建系统菜单；推荐自绘菜单（关闭时恢复焦点）。如需**系统原生**菜单：Windows `GetSystemMenu + TrackPopupMenu`（Rust 侧 Win32），需 `⚠️ 真机验证` 与多屏 DPI |
| 窗口图标双击 | 关闭窗口 | 按 Windows 标题栏惯例（[Title bar design](https://learn.microsoft.com/en-us/windows/apps/design/basics/titlebar-design)）；需在图标元素上阻止拖拽，绑定 dblclick |
| 最大化状态 | 最大化时：窗口外圆角 = 0、隐藏窗口内侧 1px 边、标题栏不显示拖拽 hover 背景；用 `data-maximized` 控制 | 监听 Tauri `onResized` + `isMaximized()`；最大化窗口不要覆盖任务栏以外的系统区域（不要手写 `setSize(monitor)`） |

### 9.6 圆角实现策略（CSS + DWM，两者都必须做）

| 层 | 策略 | 原因 |
|---|---|---|
| 窗口外轮廓（含 OS Acrylic 裁切） | **DWM 原生圆角**：`DWMWA_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND(2)`（Win11 22000+）；若 `shadow:true`，Win11 的 DWM 也会自动圆角 | CSS `border-radius` **不能裁切 OS 绘制在窗口下方的 Acrylic**；只做 CSS 圆角会在四角露出“方的模糊块” |
| 内部面板/卡片/浮层 | CSS `border-radius`（6/8/12）+ `overflow:hidden` | 纯页面内内容，CSS 足够 |
| 最大化 | `html[data-maximized="true"] .window-frame { border-radius: 0; box-shadow: none; }`；DWM 圆角在最大化时由系统处理（不做额外设置） | 最大化不应有圆角/外阴影 |
| 无 DWM 圆角时（Win10 / DWM 失败） | 降级为纯色窗口（`data-material="fallback"`）时，CSS 圆角 + 纯色边框可正常工作；**不要**在透明+Acrylic 状态下只靠 CSS 圆角 | 透明窗口四角会露出未裁切的桌面模糊 |

```css
.window-frame {
  position: relative;
  width: 100vw; height: 100vh;
  border-radius: var(--radius-window);
  overflow: hidden;                 /* 裁内部内容，不裁 OS backdrop */
  background: var(--surface-window);
  box-shadow: inset 0 0 0 1px var(--stroke-inner-edge);
}
html[data-maximized="true"] .window-frame {
  border-radius: 0;
  background: var(--surface-panel-solid);   /* 最大化时用实色最稳，避免 DWM 边界异常 */
}
html[data-material="fallback"] .window-frame {
  background: var(--surface-window-fallback);
}
```

> 若采用 `shadow: false`（备选 B，避免 7–8px 非客户区/白边问题）：客户区=窗口矩形，布局更可控；但失去 DWM 投影，窗口与壁纸的分离度下降。补偿：窗口内侧 1px 描边（`--stroke-inner-edge`）+ chrome/内容分层 + 更高对比 scrim；**不要**在窗口外用 CSS `box-shadow` 伪阴影（透明窗口外的阴影需要额外透明留白，会改变可拖拽边界，不推荐）。  
> `shadow: true`（首选 A）的验证重点：100%/125%/150% DPI、深/浅主题、Win10 兼容模式；若发现 1px 白边/黑边无法用 `DWMWA_BORDER_COLOR` 消除，切 B 并在真机记录（`⚠️ 需真机验证`）。

### 9.7 CSS `backdrop-filter` 的能力边界（必须明确）

**结论：WebView2 里的 CSS `backdrop-filter` 只能模糊“页面内绘制的内容”，不能模糊桌面、其他窗口或窗口下方的 Acrylic 材料。**

原因链：
1. `backdrop-filter` 作用于元素背后的像素，但范围受 **backdrop root** 限制；根元素 `<html>` 是 backdrop root，页面之外（OS 桌面）不属于文档绘制树（[MDN backdrop-filter](https://developer.mozilla.org/en-US/docs/Web/CSS/backdrop-filter)）。它过滤的是**Chromium 合成器内该页面自己的图层**。
2. 透明 Tauri 窗口只是把 WebView2 的页面背景 `DefaultBackgroundColor` 设为透明，让**宿主窗口/桌面**在页面 alpha=0 处透出（[WebView2 ICoreWebView2Controller2.DefaultBackgroundColor](https://learn.microsoft.com/en-us/microsoft-edge/webview2/reference/win32/icorewebview2controller2)）；这些像素不进入页面绘制树，因此 CSS 滤镜无法采样。
3. 同类设计在 WinUI 中也被明确区分：`AcrylicBrush` 是 **in-app acrylic（只模糊应用内 XAML 内容，不模糊桌面）**；窗口级桌面透过必须用 `Window.SystemBackdrop = DesktopAcrylicBackdrop`（[In-app acrylic](https://learn.microsoft.com/en-us/windows/apps/develop/ui/in-app-acrylic)）。Web 技术没有“DesktopAcrylicBackdrop”，只能用 OS 能力（本节 DWM 方案）。
4. 性能：WebView2 全窗口 `::backdrop`/大面积 `backdrop-filter` 在集显上会导致明显卡顿（社区项目实测记录：Windows 桌面 WebView2 上移除全窗口模态 backdrop 模糊后交互恢复流畅，[magpie commit](https://github.com/yetone/magpie/commit/824100f30fa7539d32d9264ee1af241f81650de2)）→ 本规范只允许小面积浮层使用 CSS 模糊（§5.1/§5.3）。

**分层使用表**：

| 需要模糊的东西 | 用什么 | 具体 |
|---|---|---|
| 桌面壁纸 / 身后窗口 | **OS DWM backdrop**（`DWMSBT_TRANSIENTWINDOW`） | 窗口 base；CSS 只做 scrim |
| 页面内容（侧栏后面的列表、模态后面的页面） | CSS `backdrop-filter`（仅浮层，≤40% 视口） | `.glass`/`.glass-strong`（§5.3） |
| 卡片之间/列表行之间 | 不模糊 | 1px 描边 + 背景层级 |
| 窗口外投影 | DWM `shadow:true`（首选）或不用 | 不要 CSS 伪投影 |

### 9.8 权限（`src-tauri/capabilities/default.json`）与前端 API 对照

```json
{
  "$schema": "../gen/schemas/desktop-schema.json",
  "identifier": "main-capability",
  "description": "Capability for the main window",
  "windows": ["main"],
  "permissions": [
    "core:window:default",
    "core:window:allow-start-dragging",
    "core:window:allow-start-resize-dragging",
    "core:window:allow-minimize",
    "core:window:allow-maximize",
    "core:window:allow-unmaximize",
    "core:window:allow-toggle-maximize",
    "core:window:allow-close",
    "core:window:allow-show",
    "core:window:allow-set-focus"
  ]
}
```

| 前端调用 | 需要权限 |
|---|---|
| `getCurrentWindow().minimize()` | `core:window:allow-minimize` |
| `toggleMaximize()/maximize()/unmaximize()` | `core:window:allow-toggle-maximize` / `allow-maximize` / `allow-unmaximize` |
| `close()` | `core:window:allow-close` |
| `startDragging()` | `core:window:allow-start-dragging` |
| `startResizeDragging(direction)` | `core:window:allow-start-resize-dragging` |
| `onFocusChanged()` / `onResized()` | 事件监听在 `core:event:default` / `core:window:default` 内，按 Tauri 版本核对（`⚠️ 需验证` 生成的 schema） |
| `show()`（首帧后显示） | `core:window:allow-show` |

来源：[Window Customization / Permissions 表](https://v2.tauri.app/learn/window-customization/)；`core:window:default` 只包含 getter/`internal_toggle_maximize` 等，具体以生成的 capability schema 为准。

### 9.9 WebView2 / 透明窗口已知风险与规避（工程必读）

| 风险 | 现象 | 规避 |
|---|---|---|
| **Ghost titlebar（WebView2 透明窗口回归）** | 拖动或焦点变化时透明窗口下出现“幽灵标题栏”背景；WebView2 144.x 已知回归影响所有 Tauri 透明窗口（[Microsoft Q&A](https://learn.microsoft.com/zh-cn/answers/questions/5731863/144-0-3719-82-webview2)）；Tauri issue 同类问题（[#14764](https://github.com/tauri-apps/tauri/issues/14764)） | 发布时考虑**固定 WebView2 Runtime**（Tauri `bundle.windows.webviewInstallMode` 支持 fixed runtime；具体字段按当前版本核对）；加入运行时版本回归测试；若无法修复，`transparent:false` + Mica 方案备选（视觉降级） |
| **白屏/白闪** | 透明窗口启动瞬间白底 | `visible:false` + 首帧后 `show()`；`noRedirectionBitmap:true`；`html,body {background:transparent}`；避免 Vite dev 封面/首屏大图 |
| **DWM backdrop 不生效** | 透明窗口、无模糊 | 用 `DwmSetWindowAttribute` 返回值检查；确认 build ≥ 22621；确认 CSS 背景透明；确认没有 `shadow`/`decorations` 组合冲突（参考 Tauri 文档指向的 [tao#72 workaround](https://github.com/tauri-apps/tao/issues/72#issuecomment-975607891)）；逐项 A/B 测试 |
| **非客户区黑边/白边** | Win10 浅色主题、无边框 + 默认 shadow；`GetWindowRect` 与 DWM 扩展边界差 7px | 首选 `DWMWA_BORDER_COLOR = 0xFFFFFFFE`；无效则 `shadow:false`（备选 B）；测试 100/125/150% DPI（[nuphus PR #34 实测](https://github.com/mrpulor-gh/nuphus/pull/34)） |
| **`noRedirectionBitmap` 与 backdrop 冲突** | DWM 模糊不出现 | 先移除 `noRedirectionBitmap` 验证 backdrop；若两者不可兼得，优先 backdrop（白闪用 `visible:false + show()` 缓解）；`⚠️ 需真机验证` |
| **失焦是否自动回退** | OS 已把 acrylic 变 solid，我们又叠加 inactive scrim → 过暗 | 在真机对深/浅壁纸截图取色，校准 `--surface-window-inactive` alpha（当前 0.74/0.82 是设计目标值，**非实测**） |
| **Battery Saver/关闭透明效果/远程桌面** | Acrylic 消失或纯色 | `data-material="fallback"` 纯色 + 噪点；CSS 对比度按令牌已达标 |
| **24H2** | SWCA 行为波动、Mica/透明异常报告 | 只用 DWM 公开 API；不依赖 SWCA；检测失败即纯色降级 |
| **高 DPI / 多屏** | 圆角/1px 描边在 125%/150% 下模糊或消失 | 1px 用 `border` 而非 `transform`；窗口圆角交给 DWM；真机多屏拖拽回归 |

### 9.10 实现验收清单（与 §10 QA 联动）

- [ ] 启动首帧无白屏、无 ghost titlebar（连续 10 次冷启动 + 拖动窗口 + Alt+Tab 切换）。
- [ ] 窗口激活/失焦：材料、描边、标题、主按钮按 §5.2/§7.1 变化；无整体压暗；对比度不下降。
- [ ] 深/浅主题切换：`data-theme` 切换后所有组件无残留硬编码颜色（用 CSS 变量审计脚本检查）。
- [ ] 键盘全流程：Tab 可达所有控件，focus ring 四处可见（列表行、输入框、主按钮、侧栏导航）；鼠标点击不出环。
- [ ] 三键按钮 hover/pressed/close 红色；双击标题栏最大化/还原尺寸正确；最大化后圆角=0。
- [ ] 四边/四角可缩放；双击标题栏不触发文本选中；右键拖拽区出现窗口菜单。
- [ ] 降级：模拟 `data-material="fallback"`（纯色）与 `prefers-reduced-motion` 下 UI 完整可用。
- [ ] 性能：拖动/缩放窗口无持续掉帧（WebView2 DevTools Performance 采样 ≤ 60fps；集显机器重点测）。
- [ ] 词库/听写/结果/统计 4 个页面的空/错/加载态齐全；无中文文案溢出；数字列右对齐 + tabular-nums。

---

## 10. 设计 QA 检查清单

**一致性**
- [ ] 是否只消费 §2 token？是否出现硬编码 hex / 魔法间距（非 4px 栅格）？
- [ ] 圆角是否只用 2/4/6/8/12 四档（+ pill）？描边是否全为 1px 且使用 stroke token？
- [ ] 语义色是否只用于文字/图标/1px 边/低透明底？是否出现大面积高饱和色块？
- [ ] hover 是否只有背景/描边/文字变化（无位移/发光/缩放）？focus ring 是否只有键盘触发？

**密度**
- [ ] 标题栏 32px、侧栏 220px、列表行 28–44px 是否符合 §4？是否有“过大留白”或“过挤”？
- [ ] 同一屏最多 1 个强调色区域？主按钮是否唯一？
- [ ] 表格/进度/计数数字是否 tabular-nums 且右对齐？

**材料**
- [ ] 窗口底材只来自 OS Acrylic（或降级纯色），没有 CSS 伪造桌面模糊？
- [ ] 浮层是否有 `backdrop-filter` 且面积 ≤40% 视口？侧栏/主列表是否误加了 blur？
- [ ] 噪点是否只出现在 CSS 玻璃/降级表面？OS Acrylic 上是否重复叠加？
- [ ] inactive 状态是否只改变量、没有整体 opacity/grayscale？

**可访问性**
- [ ] Tab 顺序完整、焦点可见、焦点返回正确；模态焦点陷阱有效。
- [ ] 对比度：正文 ≥4.5:1、大字 ≥3:1、焦点环 ≥3:1；错误不只靠颜色。
- [ ] `prefers-reduced-motion` 下无动画；`aria-live`/`role` 正确；图标按钮有 aria-label。
- [ ] 触摸目标 ≥44px（触控模式）；窗口控件 46×32/46×48 满区可点。

---

## 11. 来源清单（按可信度分组）

### 11.1 官方文档（Microsoft / Tauri / MDN）

| # | 来源 | 用途 |
|---|---|---|
| 1 | [Fluent 2 Design System](https://fluent2.microsoft.design/)（[Design Tokens](https://fluent2.microsoft.design/design-tokens)、[Color Tokens](https://fluent2.microsoft.design/color-tokens/)、[Typography](https://fluent2.microsoft.design/typography)、[Motion](https://fluent2.microsoft.design/motion)、[Layout](https://fluent2.microsoft.design/layout)、[Iconography](https://fluent2.microsoft.design/iconography)） | 设计体系原则、token 名称、字体/动效/图标用法 |
| 2 | [Fluent UI v9 Theme Colors（全量 Light/Dark hex 表）](https://storybooks.fluentui.dev/react//llms/theme-colors.txt) | §2 颜色 token 精确 hex（navy/grey/brand/status/focus/shadow） |
| 3 | [Fluent UI v9 Theme Typography](https://storybooks.fluentui.dev/react//llms/theme-typography.txt) / [Theme Border Radii](https://storybooks.fluentui.dev/react//llms/theme-border-radii.txt) / [Theme Spacing](https://storybooks.fluentui.dev/react//llms/theme-spacing.txt) / [Theme Shadows](https://storybooks.fluentui.dev/react//llms/theme-shadows.txt) / [Theme Stroke Widths](https://storybooks.fluentui.dev/react//llms/theme-stroke-widths.txt) / [Motion Tokens](https://storybooks.fluentui.dev/react//llms/motion-tokens.txt) | §2–§4、§6 的精确数值 |
| 4 | [Acrylic material（WinUI/UWP 设计指南）](https://learn.microsoft.com/en-us/windows/apps/design/style/acrylic) | acrylic 配方、使用场景、失焦/Battery Saver/关闭透明效果降级、性能注意、不要叠多层/不要 accent 文本 |
| 5 | [Mica material](https://learn.microsoft.com/en-us/windows/apps/design/style/mica) | Mica 定位（长期窗口、采样壁纸一次）、Mica Alt、失焦回退、分层：Mica + LayerFillColorDefault |
| 6 | [System backdrops（Mica/Acrylic）](https://learn.microsoft.com/en-us/windows/apps/develop/ui/system-backdrops) | WinUI 3 `DesktopAcrylicBackdrop`/`MicaBackdrop` 用法、控制器 model（TintColor/TintOpacity/Luminosity/Fallback） |
| 7 | [In-app acrylic](https://learn.microsoft.com/en-us/windows/apps/develop/ui/in-app-acrylic) | WinUI 3 AcrylicBrush 只模糊应用内内容；TintColor/TintOpacity/TintLuminosityOpacity/FallbackColor 语义与官方自定义示例值 |
| 8 | [DWM_SYSTEMBACKDROP_TYPE 枚举](https://learn.microsoft.com/en-us/windows/win32/api/dwmapi/ne-dwmapi-dwm_systembackdrop_type) | `DWMSBT_MAINWINDOW/TRANSIENTWINDOW/TABBEDWINDOW` 语义；最低客户端 Win11 Build 22621；TRANSIENTWINDOW = Desktop Acrylic |
| 9 | [DWM_WINDOW_CORNER_PREFERENCE](https://learn.microsoft.com/en-us/windows/win32/api/dwmapi/ne-dwmapi-dwm_window_corner_preference) | `DWMWCP_DEFAULT/DONOTROUND/ROUND/ROUNDSMALL`；Win11 22000+ |
| 10 | [Windows app title bar design](https://learn.microsoft.com/en-us/windows/apps/design/basics/titlebar-design) | 标题栏 32px、icon 16px/距左 16px、标题 caption 12、caption 按钮图标 E921/E922/E923/E8BB、inactive 半透明、双击/右键行为、含搜索框时 48px |
| 11 | [Typography in Windows](https://learn.microsoft.com/en-us/windows/apps/design/signature-experiences/typography) | Segoe UI Variable（wght/opsz）、Windows type ramp（12/16、14/20、18/24、20/28、28/36、40/52、68/92）、最小字号 12/14、sentence case、Semibold 替代 Bold |
| 12 | [Guidelines for visual feedback](https://learn.microsoft.com/en-us/windows/apps/develop/input/guidelines-for-visualfeedback) | 高可见焦点：主 2px 外圈 + 副 1px 内圈、默认 margin 1px、颜色可定制 |
| 13 | [Touch interactions](https://learn.microsoft.com/en-us/windows/apps/design/input/touch-interactions) | 触摸目标约 9mm/48px（1.0x、135ppi）依据 |
| 14 | [Tauri v2 Configuration：WindowConfig / WindowEffectsConfig / WindowEffect](https://v2.tauri.app/reference/config/#windoweffectsconfig) | `decorations`/`transparent`/`shadow`/`noRedirectionBitmap`/`windowEffects` 字段语义；effects 需 transparent；shadow 在无边框窗口的 1px 白边与圆角；color 仅 Win10 Blur/Acrylic 生效、Win11 无效；state/radius macOS only |
| 15 | [Tauri Window Customization（自定义标题栏、权限）](https://v2.tauri.app/learn/window-customization/) | `data-tauri-drag-region`、`core:window:allow-*` 权限表 |
| 16 | [Tauri JS Window：onFocusChanged / startDragging / startResizeDragging / setEffects](https://v2.tauri.app/reference/javascript/api/namespacewindow/) | 焦点事件、拖拽/缩放入口、setEffects 前置条件 |
| 17 | [tauri::window::Effect](https://docs.rs/tauri/latest/tauri/window/enum.Effect.html) | Windows effects 枚举（Mica/MicaDark/MicaLight/Tabbed/Blur/Acrylic）与平台说明、SWCA 性能警告 |
| 18 | [tauri-utils WindowEffectsConfig](https://docs.rs/tauri-utils/latest/tauri_utils/config/struct.WindowEffectsConfig.html) / [Color](https://docs.rs/tauri-utils/latest/tauri_utils/config/struct.Color.html) | color=RGBA、state macOS only、radius macOS only、interactive macOS 27+ |
| 19 | [window-vibrancy crate](https://docs.rs/window-vibrancy/latest/window_vibrancy/) / [apply_acrylic](https://docs.rs/window-vibrancy/latest/window_vibrancy/fn.apply_acrylic.html) / [windows.rs 源码](https://docs.rs/window-vibrancy/0.8.1/src/window_vibrancy/windows.rs.html) | apply_acrylic/apply_mica 的平台路径：build ≥22523 走 DWM system backdrop，否则 SWCA；性能警告 |
| 20 | [MDN backdrop-filter](https://developer.mozilla.org/en-US/docs/Web/CSS/backdrop-filter) | backdrop root/只作用于元素背后页面绘制内容 → 不能模糊桌面 |
| 21 | [MDN :focus-visible](https://developer.mozilla.org/en-US/docs/Web/CSS/:focus-visible) / [MDN prefers-reduced-motion](https://developer.mozilla.org/en-US/docs/Web/CSS/@media/prefers-reduced-motion) | 鼠标 vs 键盘焦点策略、动效降级 |
| 22 | [WebView2 ICoreWebView2Controller2.DefaultBackgroundColor](https://learn.microsoft.com/en-us/microsoft-edge/webview2/reference/win32/icorewebview2controller2) | WebView2 透明背景 = 让宿主/桌面透出，而非页面可采样桌面 |
| 23 | [Fluent System Icons（MIT）仓库](https://github.com/microsoft/fluentui-system-icons) | 图标许可、Regular/Filled、16–48 尺寸体系 |

### 11.2 社区 / 第三方（作为工程经验参考，可信度次于官方文档）

| # | 来源 | 用途 / 备注 |
|---|---|---|
| 24 | [Linear — How we redesigned the Linear UI (part Ⅱ)](https://linear.app/now/how-we-redesigned-the-linear-ui) | 密度、对齐、LCH 主题生成、inverted L chrome 的设计原则（官方，但无具体 px 数值） |
| 25 | [Linear 风格拆解（GitHub skill 文档）](https://github.com/melvynx/aiblueprint/blob/59690e6b544535daf7e4bc7c8bd0e0f63754f21b/agents-config/skills/use-style/styles/linear.md) / [Linear 设计语言提取](https://github.devdojo.com/inspiration/linear/DESIGN.md) | 13–15px 字号、#0f1011 表面、1px hairline、无结构阴影 | 社区测量/提取，**仅作密度区间参考** |
| 26 | [Raycast 设计参考（DESIGN.md）](https://github.com/opencoworkai/open-codesign/blob/ca833517a009bb194b95c7620005a8dc8b57bf88/apps/desktop/resources/templates/brand-refs/raycast/DESIGN.md) / [Raycast 设计提示](https://www.baizhi.cloud/landing/design-prompt/detail/raycast) | 命令面板式搜索、coral 强调、6/8/10/16 圆角、near-black 画布、Inter/ss03 | 社区整理，默认产品深色模式数值仅作参考 |
| 27 | [Win11 caption buttons 46×32 + 10px glyph（Golet 实现）](https://raw.githubusercontent.com/HyperparameterSI/golet/refs/tags/v0.1.14/backend/internal/windows/titlebar.go) / [agentmux 窗口控件样式](https://github.com/agentmuxai/agentmux/blob/main/frontend/app/window/window-controls.win32.scss) | 三键 46px 宽、满标题栏高、10px 字形、Win11 惯例 | 社区实现，官方标题栏文档只规定图标/行为未写宽高；`⚠️ 以真机 Win11 截图为最终准` |
| 28 | [nuphus PR #34：无边框窗口 8px 非客户区/黑边实测](https://github.com/mrpulor-gh/nuphus/pull/34) | tao 无边框窗口在 Win10 22H2/96DPI 的客户区 7–8px 差、`shadow:false` 修复与缩放命中保留 | 社区实测，需在 Win11 + 多 DPI 复测 |
| 29 | [Tauri #14764：透明窗口 ghost titlebar](https://github.com/tauri-apps/tauri/issues/14764) / [Microsoft Q&A：WebView2 144.x 透明窗口回归](https://learn.microsoft.com/zh-cn/answers/questions/5731863/144-0-3719-82-webview2) | 透明窗口已知渲染回归与固定 WebView2 Runtime 规避 | 社区+微软 Q&A，需版本回归测试 |
| 30 | [Tauri #11945：双击 drag-region 还原尺寸错误](https://github.com/tauri-apps/tauri/issues/11945) | 双击最大化/还原的已知缺陷与兜底 | 社区 issue |
| 31 | [PowerToys PR #48875：公开 DWM system backdrop 替代 SWCA](https://github.com/microsoft/PowerToys/pull/48875) | 生产级系统 backdrop 迁移路径（build≥22621，旧系统纯色回退） | 微软仓库 PR，工程参考价值高 |
| 32 | [magpie commit：WebView2 全窗口 backdrop 模糊导致卡顿](https://github.com/yetone/magpie/commit/824100f30fa7539d32d9264ee1af241f81650de2) | CSS 模糊性能证据：只在浮层小面积使用 | 社区实测 |
| 33 | [WinUI Reactor 技能文档：acrylic 表面描边配对](https://skillsmp.com/ar/creators/microsoft/microsoft-ui-reactor/plugins-reactor-skills-reactor-design) | Acrylic 浮层配 `SurfaceStrokeColorFlyoutBrush`、需 `BackgroundSizing=InnerBorderEdge` 防止底色穿过边框 | 微软内部技能文档镜像，参考描边配对原则 |
| 34 | [Win11 Start menu 样式指南：AcrylicBrush 参数语义](https://github.com/ramensoftware/windows-11-start-menu-styling-guide) | TintColor/TintOpacity/TintLuminosityOpacity/BackgroundSource 的实践解释 | 社区文档 |

---

## 12. 未确认风险与真机验证清单

> 以下条目在文档环境中**无法通过官方文本/SDK 文档完全确认**，必须由实现者在 Windows 11 真机（推荐 22H2/23H2/24H2 各一台，含集显与独显、100%/125%/150% DPI、深浅主题、深浅壁纸）逐项验收。验收结果回填到本节。

| # | 风险点 | 当前假设/设计决策 | 验证方法 | 若失败的备选 |
|---|---|---|---|---|
| R1 | **DWM Acrylic 失焦是否自动回退为 solid** | OS 会自动回退（Acrylic 文档：background acrylic 在窗口失焦时变纯色）；CSS inactive scrim 0.74/0.82 是设计目标 | 深/浅壁纸下 Alt+Tab 出窗，截图取色对比 | 在 Rust `WindowEvent::Focused` 中重设/清理 backdrop；或调整 scrim alpha |
| R2 | **`noRedirectionBitmap:true` 与 DWM backdrop 是否兼容** | 认为可同时工作（白闪规避 + backdrop） | 开关该字段各启动 10 次，检查 backdrop 是否出现、有无白闪 | 优先保留 backdrop，去掉 noRedirectionBitmap，用 visible:false+show() 抑制白闪 |
| R3 | **`shadow:true` 下 Win11 圆角/1px 白边行为** | 用 `DWMWA_BORDER_COLOR=0xFFFFFFFE` 去白边，保留 DWM 阴影与自动圆角 | 100%/125%/150% DPI、深浅主题截图；拖动/缩放后复查 | `shadow:false` + `DWMWCP_ROUND` + 内侧 1px 描边（§9.6 备选 B） |
| R4 | **无边框窗口 7–8px 非客户区/黑边** | 首选 A 可能存在内容内缩/边缘描边问题；备选 B 可消除 | `GetWindowRect` vs DWM 扩展边界对比（参考社区实测方法）；肉眼检查四边 | 切 B；或调整窗口 inner 容器尺寸/描边位置 |
| R5 | **W11 21H2/旧 build 的 Acrylic 路径** | 生产仅支持 Win11 22H2+ 的 DWM Acrylic；旧系统纯色降级 | Win11 21H2 虚拟机/真机验证 backdrop 调用失败 → fallback 生效 | 若必须支持旧版玻璃观感：实验性 SWCA，记录性能警告并默认关闭 |
| R6 | **Windows 11 24H2 上的 DWM backdrop 行为与已知透明/材料异常** | 认为 DWM 路径在 24H2 正常；SWCA 不可用 | 24H2 真机（含最新补丁）验证；检查系统“透明效果”开关与 Battery Saver | 纯色 fallback + 提高 chrome 不透明度；必要时降级 Mica（另测） |
| R7 | **WebView2 144.x ghost titlebar 回归** | 通过固定 runtime/回归测试规避 | 安装 WebView2 144.x 复现；再测固定 runtime 版本 | 固定 WebView2 Runtime（Tauri fixedRuntime 配置）或临时 `transparent:false` + Mica |
| R8 | **Tauri config `Color` 的 JSON 表示** | 假设 `[r,g,b,a]` 数组可被 schema 接受（RGBA） | `pnpm app:dev` 启动时 schema 校验；查生成的 `gen/schemas` 或 `tauri dev` 报错 | 删除 `windowEffects.color`（Win11 无效果），或改十六进制字符串 |
| R9 | **`window.hwnd()` 返回类型与 `windows` crate 版本匹配** | 示意代码依赖同版本 crate | `cargo check`；若类型不匹配用 `raw_window_handle` 转换 | 统一 workspace 的 `windows` crate 版本；或改用 `window-vibrancy`（限定版本） |
| R10 | **Tauri `windowEffects` 在当前版本是否走 DWM（而非 SWCA）** | 通过 window-vibrancy≥0.8.1 源码推断 build≥22523 走 DWM；但 Tauri 依赖版本未核实 | 抓 `tauri dev`/Rust 调用栈/日志；或用 Process Monitor 观察 `DwmSetWindowAttribute` vs `SetWindowCompositionAttribute` 调用 | 改为显式 DWM 调用（§9.3），不依赖内置路径 |
| R11 | **双击 drag-region 还原尺寸 bug（#11945）** | 内置双击最大化可用；还原几何可能错误 | 连续最大化/还原 20 次、拖动后再双击、不同 DPI | Rust 记录 last_normal_size/position，Unmaximize 后恢复 |
| R12 | **`prefers-reduced-transparency`（WebView2/Chromium 支持度）** | 用于检测系统“透明效果”关闭；支持度未确认 | 系统关闭透明效果后检查 `matchMedia('(prefers-reduced-transparency: reduce)').matches` | 用 Rust 读取系统设置 + 监听 WM_SETTINGCHANGE 发事件给前端 |
| R13 | **WinUI AcrylicBrush 内置主题资源默认数值** | 本规范未断言默认数值（文件无法读取）；自定义值见 §5.2 | 真机 WinUI 3 Gallery 取色，或读取 microsoft-ui-xaml 主题资源 XAML | 以设计 token 为准（我们实际实现是 CSS + DWM，不依赖 WinUI 默认值） |
| R14 | **caption 按钮 46×32 与 10 glyph 的官方值** | 采用 Win11 社区实测惯例 46×32/10px；官方标题栏文档未给宽高 | Win11 真机截图量取（100%/150% DPI） | 按真机量取调整（例如高 DPI 下 glyph 12px） |
| R15 | **系统原生标题栏右键菜单（GetSystemMenu/TrackPopupMenu）** | 默认用自绘应用菜单；原生菜单为可选增强 | 真机 + 多屏 + 深色主题验证 | 仅保留自绘菜单 |
| R16 | **Acrylic 上的文字对比度（深浅壁纸极端情况）** | 通过 scrim alpha 0.52–0.74 保证 ≥4.5:1 | 使用对比度工具在极亮/极暗壁纸下取色计算（重点：正文 13px 区域） | 提高 scrim alpha 或给内容面板更高不透明度（0.78→0.88） |

---

## 13. 版本与维护

- 本文档是**单一事实源**：组件实现与设计稿若与本文档冲突，以本文档为准，改动需同时更新本文件与相关源码。
- 新增颜色/间距/圆角前先检查是否已有 token（禁止近义新 token）；新增必须写入 §2/§4 并注明用途与来源。
- 每次 Windows 大版本（尤其 24H2/25H2）或 WebView2 大版本更新后，重跑 §12 中 R1、R2、R6、R7 与 §9.10 验收清单。
- 已知取舍记录：
  1. 采用 13px `dense-13` 产品密度字号（偏离 Fluent 官方 12/14 阶梯），换取桌面工具的信息密度；只在列表/导航/表格使用。
  2. 三键按钮默认不显示 focus-visible 环（照片级对齐 Windows caption），若可访问性评审要求则开启（见 §8.1 取舍）。
  3. 不实现“侧栏收起/展开”，保持 220px 固定宽度（窗口最小 960px 足够）。
  4. 窗口底材只做 Acrylic，不提供 Mica 用户选项；若 R1/R6/R7 失败则降级纯色，而不是切 Mica（Mica 是“长期窗口底材”的另一种设计语言，与“透明亚克力”目标不同）。


