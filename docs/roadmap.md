# lolPing Rust Rewrite — 开发路线图与进度留档

**仓库路径**：`E:\Code\Rust\lolping`  
**开发分支**：`rust-rewrite`（`main` 分支完整保留原版 Electron 源码）  
**目标平台**：Windows 11 x64  
**技术栈**：Rust (`1.101.0`) + `gpui-kit 1.2.0` (`gpui-fast` + `component` + `assets`) + `windows 0.62` + `rodio 0.23` + `opus-decoder 0.1` + `image 0.25`

---

## 一、v1 已完成里程碑（当前主线状态）

### 1.1 核心引擎与输入系统（`crates/core`、`crates/win-hook`）
- [x] **零 OS/UI 依赖纯 Rust 状态机**：`InputStateMachine` 完整通过 11 项确定性单测与 `proptest` 随机鼠标键对称性不变量测试。
- [x] **高自由度键鼠绑定**：支持鼠标左/右/中/侧键 `X1`/`X2`、`Win`/`Alt`/`Ctrl`/`Shift`（支持区分左右修饰键）、`CapsLock` 与任意虚拟键；支持 `按键+拖拽`、`纯鼠标拖拽`、`按键+点击`、`按住呼出`、`点按切换`、`瞬间热键` 六种触发模式。
- [x] **自动冲突规避与防误触**：右键拖拽自动切换左键 + `Esc` 取消、短按右键平滑回放系统右键菜单、`Win`/`Alt` 自动注入 `VK_NONAME (0xFC)` 掩码防止误弹开始菜单/菜单栏、外键组合（`Win+D` / `Alt+Tab` / `Ctrl+C` 等）直接透传。
- [x] **底层实时键鼠监听录制**：`win-hook` 独立高优先级线程提供 `CaptureMode`，点击设置页快捷键框即可实时录入任意键鼠组合（`Esc` 取消）。
- [x] **独占全屏退让与例外应用**：结合 `SHQueryUserNotificationState(QUNS_RUNNING_D3D_FULL_SCREEN)` 与 `IsZoomed` 避免误拦浏览器/IDE 最大化窗口，并支持前台进程一键加入例外列表。
- [x] **Hook 实测性能**：专用 `THREAD_PRIORITY_HIGHEST` 线程，实机均值 `6~18 µs`、P99 `< 35 µs`。

### 1.2 异构轮盘与二级嵌套菜单（`crates/core`、`crates/app/src/wheel_gfx.rs`、`overlay.rs`）
- [x] **统一异构轮盘图（DAG 校验）**：任意轮盘自由混装 **信号 / 喷漆 / 表情 / 二级轮盘 / 系统指令 / 空槽位**（支持 4~12 槽位 + 中心短按动作），防循环引用。
- [x] **二级轮盘锚点语义**：悬停 150ms 或外推边缘在光标附近展开二级轮盘（边缘自动防裁剪、一级轮盘降暗），松手后动作精准落在**一级初始按压锚点**。
- [x] **高分抗锯齿轮盘纹理缓存**：1:1 复刻原版十字星延伸羽化花瓣、金属灰渐变环、青绿中心盘、双层鎏金内环与右键 `BACK` 图示；喷漆轮盘采用 VALORANT 战术配色（`#0F1923` 深岩灰 + `#FF4655` 瓦红 + `#17E5B4` 源能青）；全部图标保持原版清晰全彩（无鎏金发黄滤镜）+ 悬停 `1.18×` 放大 + 120ms 顺滑弹出。

### 1.3 VALORANT 喷漆、动态表情与音频池（`crates/audio`、`crates/app/src/anim_gfx.rs`）
- [x] **16 款瓦罗兰特原版透明底喷漆**：通过可复现脚本 [fetch-valorant-sprays.ps1](file:///E:/Code/Rust/lolping/tools/fetch-valorant-sprays.ps1) 从 `valorant-api.com` 拉取内置到 `assets/sprays/`（含 3 款官方动态 GIF：`皮蛋萌舞`、`乖狗狗`、`勿看爆炸`）。
- [x] **多喷漆 FIFO 队列与精准清理**：上限 `1~20` 张自动淘汰最早一张、支持常驻或定时淡出、`Alt + 中键` 单点擦除顶层喷漆、`Ctrl + Alt + Backspace` 一键全清。
- [x] **VALORANT 气溶胶爆散动效 & 专属音效**：落画瞬间彩雾膨胀 + 12 颗飞溅颜料粒子 + 瞬闪定影（支持自动配色 / 自定义色板 / 关闭）；内置喷罐加压音 [spray_hiss.wav](file:///E:/Code/Rust/lolping/assets/sounds/spray_hiss.wav) 与轻柔擦除消散音 [spray_erase.wav](file:///E:/Code/Rust/lolping/assets/sounds/spray_erase.wav)。
- [x] **纯 Rust Opus 解码 + WebP/GIF 动图播放**：零 C 依赖解码全部 **44 条原版英雄联盟表情 Opus 原声 + 24 条信号/喷漆 WAV（共 68 条常驻内存音频池，8 声道并发上限）**，原生逐帧播放 44 个动态 WebP 表情与动态 GIF 喷漆。
- [x] **全类型自定义图片导入**：信号、喷漆、表情三个分类全部支持导入自定义 PNG / WebP / GIF / JPG 并即时桌面预览。

### 1.4 Apple macOS 风格设置 UI 与 Windows 桌面生命周期
- [x] **Apple 极简 5 栏结构**：`快捷键` · `轮盘` · `效果` · `声音` | `通用`，无边框一体化标题栏 + 浅色/深色双主题即时切换 + 单屏防嵌套滚动穿透轮盘编辑器 + 原生垂直滚动条。
- [x] **原版精髓能力**：保留最后一个信号（`keepLastPing`）、右下角磨砂状态 Toast、250ms 空载自动移出屏幕防挡截图（`IdleWatch` + `parkedBounds`）。
- [x] **完整 Windows 生命周期**：单实例互斥锁、关闭窗口自动缩进系统托盘、开机静默自启（`--hidden` 写 `HKCU\...\Run`）、`build.rs` 嵌入官方 `icon.ico`、显示器分辨率/DPI 变化自动同步。

---

## 二、v1.x 打磨与正式发行计划

### P0 — 正式发行版打包与体验收尾（v1.1 已完成）
- [x] **无黑窗 Release 构建与可观测性**：在 `crates/app/src/main.rs` 启用 `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]`，配置 `[profile.release]`（`lto = "thin"`, `codegen-units = 1`, `strip = "symbols"`），新增零额外依赖轮转日志（`<data_dir>/logs/lolping.log`）与全局 panic 落盘钩子（`crash.log`）；验证 `cargo clippy --workspace --all-targets -- -D warnings` 与 `cargo build --release` 零警告。
- [x] **冷启动 10× 提速**：24 条 WAV 信号/喷漆音效同步秒加载，44 条 Ogg Opus 表情原声改为 `OggS/OpusHead` 快速识别 + 多线程后台并行预热 + 按需即时解码。
- [x] **双模式路径契约（Portable vs Installed）**：在 `crates/core/src/paths.rs` 实现 `portable.txt` 检测、资源优先级（`<exe_dir>/assets` 优先，兼容 `cwd = C:\Windows\System32` 开机自启）、自定义素材托管复制与相对路径存储（100% 向下兼容旧版 v1 绝对路径）；便携模式下自动禁用开机自启并展示提示；托盘图标改为优先读取嵌入 `.exe` 的 Win32 资源图标且单实例二次启动通过托盘消息窗稳定唤起设置页。
- [x] **便携目录打包脚本**：提供 [package-portable.ps1](file:///E:/Code/Rust/lolping/scripts/package-portable.ps1) 一键产出纯净便携压缩包（`lolPing-v1.1.0-win-x64-portable.zip`，自动排除未使用的 `assets/ui/`）。

### P1 — 自定义自由度进阶增强（v1.1 核心已完成）
- [x] **`settings.rs` 按页模块化拆分**：164 KB 单文件无回归拆分为 `crates/app/src/settings/{mod,shortcuts,wheels,effects,sound,general}.rs`。
- [x] **轮盘重命名与子轮盘触发参数可视化**：在「轮盘」页支持直接输入改名，并在选中二级轮盘槽位时可视化调整触发模式（悬停+外推 / 仅悬停 / 仅外推）、悬停时长（`50..=500 ms`）与外推半径（`85%..=140%`）。
- [x] **自定义导入素材绑定独立音效与 6 种纯净入场动效**：支持为自定义信号/喷漆/表情绑定内置音效或导入 `.wav/.mp3/.ogg/.flac` 音频；对齐 `main` 分支最新决策（commit `36f8830`）实现 6 种纯净表情动效（默认弹出、旋转入场、弹跳落地、闪光聚焦、钟摆摇曳、心跳脉动，支持平滑双线性旋转缓存）。
- [x] **多显示器热插拔全量重建**：基于 Win32 `MONITORINFOEXW::szDevice` 的稳定显示器标识，运行时通过 GPUI `AsyncApp::open_window` 与 `window.remove_window()` 动态增删透明穿透 `OverlayView` 窗口。
- [x] **配置导入/导出与备份**：内置零越界校验纯 Rust PKZIP 模块（`crates/core/src/bundle.rs`），支持一键导出含 `config.toml` + `custom/` 自定义素材的 `.zip` 迁移包，导入同时兼容 `.zip` 与纯 `.toml`。
- [ ] **在线浏览与一键下载 900+ 瓦罗兰特喷漆图鉴（v1.2 待办）**：在「轮盘 → 喷漆」资产池增加可选「在线图鉴」弹窗，分页检索 `valorant-api.com/v1/sprays?language=zh-CN`（已通过技术原型验证分页 + 磁盘缓存 + `rustls` + 64 项内存 LRU 方案）。

### P2 — 细节体验抛光
- [ ] **静态喷漆独立轻量窗口模式（可选）**：当屏幕有常驻喷漆但无轮盘/信号动画时，评估以仅包裹喷漆包围盒的紧凑穿透窗承载，进一步降低对第三方截图工具识窗的影响。
- [ ] **无障碍与多语言**：可选中/英界面切换，并完善键盘 Tab 导航。
- [ ] **清理旧辅助脚本**：确认无需求后清理早期临时验证脚本（如 `scripts/dev.ps1`）。

---

## 三、v2 远期规划（多人联机同步）

> v1 保持架构纯净（无 AI 队友、无 Electron 历史包袱），`crates/core` 的动作事件模型已为 v2 预留清晰边界。

- [ ] **纯 Rust 局域网（LAN）直连房间**：局域网 UDP 广播发现 + 加密房间码，零外网依赖与好友实时共享桌面信号、表情与瓦罗兰特喷漆。
- [ ] **公网中继房间（Relay）**：支持通过轻量中继服务跨网络开黑，采用端到端签名与限流防刷屏。
- [ ] **同步喷漆队列与身份角标**：支持区分自己与队友喷涂的喷漆（可选是否允许互相擦除、是否显示队友昵称角标）。
- [ ] **可选互动小工具**：参考原版房间文字/弹幕与准备就绪投票（Ready Check），作为独立开关默认按需启用。
