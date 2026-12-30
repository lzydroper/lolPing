# lolPing (Rust Rewrite)

面向 **Windows 11 x64** 的纯 Rust 原生桌面信号、动态表情与瓦罗兰特喷漆覆盖层工具。

> 本项目源自并致敬 [darrenprx/lolPing](https://github.com/darrenprx/lolPing)（原 Electron 版本源码完整归档在 [`legacy-electron`](../../tree/legacy-electron) 分支）。当前 `main` 分支采用 **Rust + `gpui-kit` + Win32 原生低级钩子** 从零重写，追求极低输入延迟、零 Electron 体积开销与更高自由度的异构轮盘体验。

---

## 核心特性

- **低延迟 Win32 全局输入引擎**：独立高优先级线程运行 `WH_MOUSE_LL` / `WH_KEYBOARD_LL` 钩子 + 零 OS 依赖纯 Rust 状态机（`crates/core`），支持左右修饰键区分、鼠标侧键（`X1`/`X2`）、自动防误触与独占全屏游戏自动退让。
- **统一异构轮盘与二级嵌套菜单**：任意轮盘可自由混装 **信号 / 喷漆 / 表情 / 二级轮盘 / 系统指令**（4~12 槽位 + 中心短按动作），内置 DAG 防循环校验；支持自定义轮盘名称与子轮盘触发方式（悬停时长 / 外推阈值）。
- **瓦罗兰特喷漆 & 动态表情**：内置 16 款透明底瓦罗兰特喷漆（含动态 GIF）与气溶胶爆散动效、多喷漆 FIFO 队列、单点擦除与一键清空；支持 44 款原版英雄联盟动态 WebP 表情及纯 Rust 解码的 Ogg Opus 原声。
- **全类型自定义素材与动效**：信号、喷漆、表情均支持导入自定义图片（PNG / WebP / GIF / JPG）、绑定内置或自定义音频（WAV / MP3 / OGG / FLAC），并为表情选择 6 种纯净入场动效。
- **双模式便携运行与一键迁移**：检测到同级 `portable.txt` 自动切换便携模式（配置、自定义素材与日志全部存于同级 `data/` 目录，文件夹可自由移动）；支持一键导出/导入包含自定义素材的 `.zip` 迁移包。
- **完整 Windows 桌面体验**：Apple macOS 风格 5 栏设置界面（浅色/深色主题）、无黑窗 Release 构建、轮转诊断日志、系统托盘与单实例唤起、开机静默自启（`--hidden`）、空载自动停泊防挡截图、多显示器热插拔重建。

---

## 默认快捷键

| 快捷键 | 动作 |
| --- | --- |
| `Alt + 左键拖拽` | 呼出英雄联盟信号轮盘（左上槽位可呼出二级喷漆轮盘） |
| `Win + 右键拖拽` | 呼出瓦罗兰特喷漆轮盘（短按直接喷涂） |
| `Alt + 中键点击` | 精准擦除光标处顶层喷漆 |
| `Ctrl + Alt + Backspace` | 一键清空屏幕所有喷漆 |
| `Ctrl + Alt + P` | 全局启用 / 暂停 |

所有快捷键与轮盘布局均可在设置页实时录制和可视化修改。

---

## 构建与打包

### 环境要求
- Windows 11 x64（MSVC 工具链）
- Rust `1.101.0`（仓库根目录已通过 `rust-toolchain.toml` 指定）

### 本地开发与测试

```powershell
# 运行单元测试
cargo test --workspace

# 静态检查（零告警）
cargo clippy --workspace --all-targets -- -D warnings

# 开发模式启动
cargo run -p lolping-app
```

### 构建 Release 便携压缩包

```powershell
.\scripts\package-portable.ps1 -Version 1.1.0
```

脚本会自动编译无控制台 Release 可执行文件并生成 `dist/lolPing-v1.1.0-win-x64-portable.zip`（附带 `portable.txt` 与必需运行时资源）。

---

## 仓库结构

```text
Cargo.toml
crates/
├── core/        # 纯 Rust 状态机、轮盘图与 DAG 校验、路径契约、配置与 ZIP 迁移包
├── win-hook/    # Win32 低级键鼠钩子、实时录制、IdleWatch 停泊、单实例与显示器监测
├── audio/       # 低延迟 PCM 音频池（WAV 同步加载 + 纯 Rust Ogg Opus 后台并行预热）
└── app/         # GPUI Kit 设置界面、轮盘与粒子渲染、动态 WebP/GIF 播放、托盘与日志
assets/          # 内置贴图、音效、动态表情与瓦罗兰特喷漆
scripts/         # 便携包打包脚本等工具
docs/            # 架构说明（architecture.md）与开发路线图（roadmap.md）
```

### 分支说明
- `main`：当前 Rust 重写主线开发分支。
- `legacy-electron`：原版 Electron 源码归档备份分支（只读参考）。

更多设计与规划细节请参阅 [docs/architecture.md](docs/architecture.md) 与 [docs/roadmap.md](docs/roadmap.md)。

---

## 致谢与许可

- 原项目与创意来源：[darrenprx/lolPing](https://github.com/darrenprx/lolPing)（MIT License）。
- 源码采用 [MIT License](LICENSE) 开源。
- `assets/` 中的英雄联盟与无畏契约图标、表情、喷漆及音效版权归 Riot Games, Inc. 所有，不属于 MIT 许可范围；本项目与 Riot Games 无关，亦未获得其官方背书。
