# 构建、运行、部署与环境变量

## 前置条件（Windows 11）

| 依赖 | 版本 | 说明 |
| --- | --- | --- |
| Windows | 11 22H2+（24H2 推荐） | 亚克力依赖 DWM 合成；Win10 回退为半透明纯色 |
| WebView2 Runtime | 任意现代版本（Win11 自带） | Tauri 前端渲染 |
| Rust | stable MSVC ≥ 1.92 | `rustup default stable-x86_64-pc-windows-msvc` |
| Visual Studio Build Tools | 2022，含 "Desktop development with C++" | `link.exe` / Windows SDK |
| Node.js | ≥ 20（推荐 22+） | 验证时使用 26.x |
| pnpm | ≥ 9 | 本仓库使用 pnpm 12 |

## 常用命令

```powershell
# 1. 安装前端依赖
pnpm install

# 2. 纯前端预览（无需 Rust 编译；Tauri IPC 走浏览器 mock，适合调 UI）
pnpm dev            # http://localhost:1420

# 3. 完整桌面开发运行（编译 Rust，首次 3-8 分钟）
pnpm app:dev

# 4. 质量门禁（改代码后必须通过）
pnpm typecheck
pnpm test
cd src-tauri && cargo test
cd src-tauri && cargo clippy --all-targets -- -D warnings

# 5. 构建 exe（不打包安装器）
pnpm app:build      # 产物：src-tauri/target/release/english-dictation.exe

# 6. 打包 NSIS 安装器（需要网络下载 NSIS 工具链）
pnpm app:bundle     # 产物：src-tauri/target/release/bundle/nsis/*.exe

# 7. 重新生成应用图标（需要 Pillow）
python scripts/gen_icon.py
```

## 数据目录

首次启动自动创建：`%APPDATA%\com.yuyuano.englishdictation\`

```
stats.db                SQLite（record 表兼容旧版 + attempt 日志 + user_version）
settings.json           用户设置（旧版 snake_case 键兼容）
libraries\<名称>.json    词库（旧版格式 {"words":[{word,meaning}]}）
error.log               运行日志（仅记录错误码/文件名等非敏感信息）
```

测试或便携运行时可用环境变量覆盖根目录：

```powershell
$env:ENGLISH_DICTATION_DATA_DIR = "D:\tmp\ed-data"
pnpm app:dev
```

## 部署 / 发布

1. 更新 `package.json`、`src-tauri/Cargo.toml`、`src-tauri/tauri.conf.json` 中的版本号（三处保持一致）。
2. 运行质量门禁（见上）与 `pnpm app:build`，启动 exe 冒烟：词库导入 → 听写一轮 → 统计更新 → 设置持久化。
3. 如需安装器：`pnpm app:bundle`；未安装 NSIS 工具链时 Tauri 会自动下载，内网环境可预先配置 `TAURI_BUNDLER_NSIS_*` 相关环境变量或改用 `--no-bundle` 分发便携版。
4. 便携版分发需保证目标机有 WebView2 Runtime（Win11 自带）。

## 环境变量

| 变量 | 作用 |
| --- | --- |
| `ENGLISH_DICTATION_DATA_DIR` | 覆盖数据根目录（测试/便携） |
| `TAURI_DEV_HOST` | Tauri 远程/移动端调试主机（本桌面项目通常不需要） |
| `TAURI_ENV_DEBUG` | Tauri CLI 注入；影响前端 minify/sourcemap，不要手改 |
| `RUST_LOG` | 预留；日志实现不使用 env_logger，仅写入 error.log |

## 故障排查

- **首次编译报 link.exe not found / MSVC 缺失**：安装 VS 2022 Build Tools（C++ 工作负载），重新打开终端。
- **窗口全黑/前端空白**：先 `pnpm dev` 确认前端可跑；再 `pnpm app:dev` 看 Rust 终端错误；WebView2 修复：安装 "WebView2 Runtime"。
- **亚克力无效**：检查是否 Win11 + 未开启"设置 → 辅助功能 → 视觉效果 → 透明效果"；应用设置可关闭亚克力回退为不透明。WebView2 合成层在部分组合下不透出桌面模糊属已知限制（见 `docs/guides/deploy.md` 「已知发布约束」）。
- **TTS 无声**：默认引擎为微软在线语音（Edge），先确认网络可用（设置页「当前引擎」应显示 `microsoft`/在线/可用，失败会自动回退并显示警告）；离线回退需要系统英文语音（设置 → 时间和语言 → 语言和区域 → 添加 English (United States) + 语音）。应用内设置页有"试听"，可切换引擎排查。
- **端口占用**：Vite 固定 1420，被占用时先结束旧进程。
