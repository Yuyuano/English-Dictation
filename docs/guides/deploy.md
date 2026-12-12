# 部署与发布

> 面向发布维护者。本地开发与构建命令见 [`build.md`](./build.md)，二进制运行数据见下文。

## 产物形态

| 形态 | 命令 | 产物 | 适用 |
| --- | --- | --- | --- |
| 便携 exe | `pnpm app:build` | `src-tauri/target/release/english-dictation.exe` | 单文件分发，免安装 |
| NSIS 安装器 | `pnpm app:bundle` | `src-tauri/target/release/bundle/nsis/*.exe` | 开始菜单/卸载项（需下载 NSIS 工具链） |

两种产物的运行前提相同：Windows 11（22H2+ 才能获得 DWM 系统级亚克力，Win10 自动回退为纯色 + 噪点）+ WebView2 Runtime（Win11 自带）。

## 运行时数据（用户机器）

首次启动创建 `%APPDATA%\com.yuyuano.englishdictation\`：

```
stats.db                  SQLite：record 兼容表 + attempt 活动日志 + user_version
settings.json             用户设置（旧版 snake_case 键向后兼容；含 tts_engine / tts_online_voice / tts_custom_url）
libraries\<名称>.json      词库（旧版 {"words":[{word,meaning}]} 格式）
error.log                 仅错误码/文件名/条数等非敏感元数据（>512KB 自动轮转 .log.old）
tts-cache\*.wav           离线（WinRT）合成缓存
tts-cache\edge-*.mp3      在线（微软 Edge）合成缓存
```

便携/测试可用环境变量覆盖根目录：

```powershell
$env:ENGLISH_DICTATION_DATA_DIR = "D:\tmp\ed-data"
.\english-dictation.exe
```

## 从旧版（Python/PySide6）迁移

1. 启动新版 → 设置 → 数据 → 「导入旧版数据」，选择旧版目录（含 `stats.db` 与 `Libraries\*.json`，也支持只给其中一个）。
2. 迁移行为：词库逐文件校验后导入（重名自动 `_1/_2` 后缀，非法文件跳过并列在报告里）；`stats.db` 以只读方式合并 `record` 表（累加 correct/total），旧库路径与当前库相同会拒绝导入。
3. 旧 `settings.json` 若放在新数据目录会被自动读取（字段缺省用默认值、越界值钳制）。
4. 迁移后旧数据保持不动，可反复导入（统计会累加，词库会重名加后缀）。

## 发布检查清单

```powershell
pnpm install
pnpm typecheck && pnpm test
cd src-tauri; cargo test; cargo clippy --all-targets -- -D warnings; cd ..
pnpm app:build
# 冒烟（可一键执行）：pwsh -File scripts\smoke-test.ps1 -OutDir docs\screenshots
#   1) 词库页导入/新建/编辑/导出 → 2) 勾选 3 词开始听写 →
#   3) 答对/答错/跳过各一次 → 4) 结果页错词重练 →
#   5) 统计页数据正确 → 6) 设置页改语速后重听生效且重启保留 →
#   7) 关闭窗口重开，数据与设置仍在
```

## 版本号

三处必须一致：`package.json`、`src-tauri/Cargo.toml`、`src-tauri/tauri.conf.json`（当前 `3.0.0`）。

## 已知发布约束

- **默认使用在线语音**：微软 Edge 朗读为免费非公开接口，首次朗读需要网络；断网/接口异常时自动回退 Windows 离线语音（WinRT→SAPI），听写不中断。Edge 大版本升级后若在线合成 403，需同步 `src-tauri/src/tts/edge.rs` 中的 Chromium 版本常量（见 `docs/tts-online-design.md` §9）。
- 离线回退依赖系统英文语音：中文版 Windows 默认可能只有中文语音，应用会显示可操作提示（设置 → 时间和语言 → 语言和区域 → 添加 English (United States) → 勾选「语音」）。系统语音不能随应用分发。
- 未做代码签名：SmartScreen 可能提示「未知发布者」。
- 窗口材料为尽力而为：DWM 系统级亚克力写入成功但 WebView2 合成层可能仍不透出；「设置 → 辅助功能 → 视觉效果 → 透明效果」关闭、节电模式、远程桌面下会降级为纯色（应用内自动切换 `data-material="fallback"`）。