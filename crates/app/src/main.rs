use std::path::PathBuf;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gpui_kit::gpui::{
    div, prelude::*, px, rgb, rgba, App, Bounds, Context, Point, Size, Window,
    WindowBackgroundAppearance, WindowBounds, WindowKind, WindowOptions,
};
use lolping_audio::{SoundBank, MAX_CONCURRENT_VOICES};
use lolping_core::config::AppConfig;
use lolping_core::input_sm::{InputConfig, SmAction};
use lolping_core::spray::SprayQueue;
use lolping_core::wheel::{NavEvent, SlotAction, WheelCatalog, WheelNavigator};
use lolping_win_hook::{
    apply_overlay_window_styles, query_displays, raise_overlay_topmost, DisplayInfo, HookHandle,
    HookLatencyStats,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

fn ping_sound_key(ping_id: &str) -> &'static str {
    match ping_id {
        "danger" => "sound:SRP_12",
        "push" => "sound:SRP_9",
        "omw" => "sound:OnMyWay",
        "allin" => "sound:SRP_4",
        "assist" => "sound:ComeHere",
        "needvision" => "sound:SRP_7",
        "missing" | "missingflip" => "sound:MIA",
        "enemyvision" => "sound:AreaIsWarded",
        "bait" => "sound:SRP_11",
        "visioncleared" => "sound:SRP_6",
        "caution" => "sound:GetBack",
        _ => "sound:Base",
    }
}

fn find_assets_dir() -> PathBuf {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let direct = cwd.join("assets");
    if direct.is_dir() {
        return direct;
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let candidate = dir.join("assets");
            if candidate.is_dir() {
                return candidate;
            }
        }
    }
    direct
}

struct SharedState {
    config: AppConfig,
    catalog: WheelCatalog,
    nav: Option<WheelNavigator>,
    sprays: SprayQueue,
    sound_bank: SoundBank,
    last_event: String,
    overlay_ex_style: String,
    overlay_hwnd: Option<isize>,
    hook_stats: HookLatencyStats,
    last_cursor: (f64, f64),
    enabled: bool,
    started_at: Instant,
}

impl SharedState {
    fn new() -> Self {
        let config = AppConfig::default().normalized();
        let catalog = config.catalog();
        let mut sound_bank = SoundBank::open_default();
        let assets = find_assets_dir();
        let loaded_sounds = sound_bank.load_dir(&assets.join("sounds"), "sound:");
        let loaded_emotes = sound_bank.load_dir(&assets.join("emotes"), "emote:");
        println!(
            "[Audio] Ready={} | Loaded {} ping sounds + {} emote sounds from {}",
            sound_bank.is_ready(),
            loaded_sounds,
            loaded_emotes,
            assets.display()
        );

        Self {
            enabled: config.enabled_on_start,
            config,
            catalog,
            nav: None,
            sprays: SprayQueue::new(),
            sound_bank,
            last_event: "就绪：可最小化本窗并在任意桌面/浏览器/编辑器上呼出轮盘！".into(),
            overlay_ex_style: "pending".into(),
            overlay_hwnd: None,
            hook_stats: HookLatencyStats::default(),
            last_cursor: (0.0, 0.0),
            started_at: Instant::now(),
        }
    }

    fn now_ms(&self) -> u64 {
        self.started_at.elapsed().as_millis() as u64
    }

    fn play_sound(&self, key: &str, scale: f32) {
        if self.config.muted {
            return;
        }
        let vol = (self.config.volume * scale).clamp(0.0, 1.0);
        let _ = self.sound_bank.play(key, vol);
    }

    fn raise_overlay(&self) {
        if let Some(hwnd) = self.overlay_hwnd {
            raise_overlay_topmost(hwnd);
        }
    }

    /// Clamps a Level-2 sub-wheel center inside the display so it never clips off screen edges.
    fn clamp_subwheel_center(&self, center: (f64, f64), display: &DisplayInfo) -> (f64, f64) {
        let (_, _, w, h) = display.overlay_dip_rect();
        let margin = 150.0f64;
        let max_x = (w as f64 - margin).max(margin);
        let max_y = (h as f64 - margin).max(margin);
        (center.0.clamp(margin, max_x), center.1.clamp(margin, max_y))
    }

    fn handle_nav_events(&mut self, evs: Vec<NavEvent>, display: &DisplayInfo) {
        for ev in evs {
            match ev {
                NavEvent::HoverChanged { slice: Some(_), .. } => {
                    if self.config.tick_sound {
                        self.play_sound("sound:button", 0.45);
                    }
                }
                NavEvent::SubWheelOpened { wheel_id, center } => {
                    let clamped = self.clamp_subwheel_center(center, display);
                    if let Some(nav) = self.nav.as_mut() {
                        if let Some(top) = nav.layers.last_mut() {
                            top.center = clamped;
                        }
                    }
                    if self.config.tick_sound {
                        self.play_sound("sound:button", 0.75);
                    }
                    self.last_event = format!(
                        "呼出二级轮盘 [{}] @ ({:.0}, {:.0})",
                        wheel_id.0, clamped.0, clamped.1
                    );
                }
                _ => {}
            }
        }
    }

    fn handle_action(&mut self, action: SmAction, display: &DisplayInfo) {
        let s = display.scale.max(1.0) as f64;
        let to_local = |px_x: i32, px_y: i32| -> (f64, f64) {
            (
                (px_x - display.phys_x) as f64 / s,
                (px_y - display.phys_y) as f64 / s,
            )
        };
        let now = self.now_ms();

        match action {
            SmAction::WheelOpen { wheel_id, x, y } => {
                self.raise_overlay();
                let pt = to_local(x, y);
                self.last_cursor = pt;
                self.nav = Some(WheelNavigator::open(wheel_id.clone(), pt));
                println!("[Event] WheelOpen [{}] phys=({x},{y}) -> dip=({:.0},{:.0})", wheel_id.0, pt.0, pt.1);
                self.last_event = format!("打开轮盘 [{}] @ ({:.0}, {:.0})", wheel_id.0, pt.0, pt.1);
            }
            SmAction::WheelMove { x, y } => {
                let pt = to_local(x, y);
                self.last_cursor = pt;
                let evs = if let Some(nav) = self.nav.as_mut() {
                    nav.on_move(pt, now, &self.catalog)
                } else {
                    Vec::new()
                };
                self.handle_nav_events(evs, display);
            }
            SmAction::WheelRelease { x, y } => {
                let pt = to_local(x, y);
                self.last_cursor = pt;
                if let Some(mut nav) = self.nav.take() {
                    let _ = nav.on_move(pt, now, &self.catalog);
                    if let Some((anchor, slot_action)) = nav.resolve_release(&self.catalog) {
                        self.execute_slot_action(slot_action, anchor, display, now);
                    } else {
                        self.last_event = "松手在中心死区 -> 取消".into();
                    }
                }
            }
            SmAction::WheelCancel => {
                self.nav = None;
                self.last_event = "已取消轮盘".into();
            }
            SmAction::QuickAction { action, x, y } => {
                self.raise_overlay();
                let pt = to_local(x, y);
                self.execute_slot_action(action, pt, display, now);
            }
            SmAction::EraseSprayAt { x, y } => {
                let pt = to_local(x, y);
                if let Some(removed_id) =
                    self.sprays
                        .remove_topmost_at(display.index, pt.0 as f32, pt.1 as f32)
                {
                    self.play_sound("sound:SRP_6", 0.7);
                    self.last_event = format!(
                        "精准擦除喷漆 #{removed_id} @ ({:.0}, {:.0})（剩余 {} 张）",
                        pt.0,
                        pt.1,
                        self.sprays.len()
                    );
                } else {
                    self.last_event = format!(
                        "Alt+中键 @ ({:.0}, {:.0})：此处没有命中的喷漆",
                        pt.0, pt.1
                    );
                }
            }
            SmAction::ClearAllSprays => {
                let cleared = self.sprays.clear_all();
                if !cleared.is_empty() {
                    self.play_sound("sound:SRP_6", 0.8);
                }
                self.last_event = format!("一键清屏：清除 {} 张喷漆", cleared.len());
            }
            SmAction::Toggled { enabled } => {
                self.enabled = enabled;
                self.nav = None;
                self.play_sound("sound:button", 0.6);
                self.last_event = if enabled {
                    "全局已启用".into()
                } else {
                    "全局已暂停".into()
                };
            }
        }
    }

    fn execute_slot_action(
        &mut self,
        action: SlotAction,
        anchor: (f64, f64),
        display: &DisplayInfo,
        now: u64,
    ) {
        self.raise_overlay();
        match action {
            SlotAction::Ping { ping_id } => {
                let key = ping_sound_key(&ping_id);
                self.play_sound(key, 1.0);
                self.last_event = format!(
                    "触发信号 [{}] ({}) @ ({:.0}, {:.0})",
                    ping_id, key, anchor.0, anchor.1
                );
            }
            SlotAction::Emote { emote_ref } => {
                let key = format!("emote:{emote_ref}");
                if !self.sound_bank.play(&key, self.config.volume) {
                    self.play_sound("sound:Base", 0.8);
                }
                self.last_event = format!(
                    "触发表情 [{}] @ ({:.0}, {:.0})",
                    emote_ref, anchor.0, anchor.1
                );
            }
            SlotAction::Spray { spray_id } => {
                let (id, evicted) = self.sprays.spawn(
                    spray_id.clone(),
                    display.index,
                    anchor.0 as f32,
                    anchor.1 as f32,
                    now,
                    &self.config.spray,
                );
                if self.config.spray.play_sound {
                    self.play_sound("sound:SRP_9", 0.85);
                }
                self.last_event = format!(
                    "喷漆 #{id} [{spray_id}] @ ({:.0}, {:.0})（当前 {} 张，淘汰 {} 张）",
                    anchor.0,
                    anchor.1,
                    self.sprays.len(),
                    evicted.len()
                );
            }
            SlotAction::Command {
                command: lolping_core::wheel::WheelCommand::ClearAllSprays,
            } => {
                let n = self.sprays.clear_all().len();
                self.play_sound("sound:SRP_6", 0.8);
                self.last_event = format!("轮盘命令：清除 {} 张喷漆", n);
            }
            other => {
                self.last_event = format!("触发动作: {:?}", other);
            }
        }
    }
}

struct SpikeOverlayView {
    shared: Arc<Mutex<SharedState>>,
}

impl Render for SpikeOverlayView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let guard = self.shared.lock().unwrap();
        let mut root = div()
            .size_full()
            .bg(rgba(0x00000000))
            .relative()
            // Subtle click-through indicator pill in top-left corner so we can immediately confirm
            // the overlay stays visible and topmost over other apps (Antigravity, Chrome, Desktop).
            .child(
                div()
                    .absolute()
                    .top(px(8.0))
                    .left(px(8.0))
                    .px(px(10.0))
                    .py(px(4.0))
                    .rounded(px(999.0))
                    .bg(rgba(0x18181baa))
                    .border_1()
                    .border_color(rgba(0x30d15888))
                    .text_color(rgb(0x30d158))
                    .text_xs()
                    .child(format!(
                        "lolPing 穿透层在线 | {} | 喷漆 {}",
                        if guard.enabled { "ON" } else { "PAUSED" },
                        guard.sprays.len()
                    )),
            );

        // Render active sprays (demonstrating persistent multi-spray decals on transparent overlay).
        for spray in guard.sprays.items() {
            let half = spray.size_px * 0.5;
            root = root.child(
                div()
                    .absolute()
                    .left(px(spray.x - half))
                    .top(px(spray.y - half))
                    .w(px(spray.size_px))
                    .h(px(spray.size_px))
                    .rounded(px(24.0))
                    .bg(rgba(0xf2c51833))
                    .border_2()
                    .border_color(rgba(0xf2c518dd))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .text_color(rgb(0xffffff))
                    .child(format!("SPRAY #{}", spray.instance_id))
                    .child(spray.spray_id.clone())
                    .child("Alt+中键可单点擦除"),
            );
        }

        // Render active wheel layers (Level-1 and optional Level-2 sub-wheel).
        if let Some(nav) = &guard.nav {
            let top_depth = nav.layers.len().saturating_sub(1);
            for (depth_idx, layer) in nav.layers.iter().enumerate() {
                if let Some(def) = guard.catalog.get(&layer.wheel_id) {
                    let radius = def.outer_radius_px();
                    let diameter = radius * 2.0;
                    let is_sub = depth_idx > 0;
                    let dimmed = depth_idx < top_depth;

                    let bg_col = if is_sub {
                        rgba(0x1e1b2ee0)
                    } else if dimmed {
                        rgba(0x0f192366)
                    } else {
                        rgba(0x0f1923cc)
                    };
                    let border_col = if is_sub {
                        rgba(0xa855f7ff)
                    } else if dimmed {
                        rgba(0xc8aa6e55)
                    } else {
                        rgba(0xc8aa6eee)
                    };

                    // IMPORTANT: `.absolute()` already establishes a containing block for child `.absolute()` nodes.
                    // Never chain `.relative()` after `.absolute()`, or taffy resets position to Relative and stacks wheels vertically!
                    let mut wheel_box = div()
                        .absolute()
                        .left(px(layer.center.0 as f32 - radius))
                        .top(px(layer.center.1 as f32 - radius))
                        .w(px(diameter))
                        .h(px(diameter))
                        .rounded(px(radius))
                        .bg(bg_col)
                        .border_2()
                        .border_color(border_col);

                    // Center hub
                    let hub_r = def.dead_zone_px() * 0.65;
                    wheel_box = wheel_box.child(
                        div()
                            .absolute()
                            .left(px(radius - hub_r))
                            .top(px(radius - hub_r))
                            .w(px(hub_r * 2.0))
                            .h(px(hub_r * 2.0))
                            .rounded(px(hub_r))
                            .bg(rgba(0x0b1218ee))
                            .border_1()
                            .border_color(border_col)
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_color(rgb(0xf5f5f7))
                            .child(def.name.clone()),
                    );

                    // Slice labels around the ring
                    let n = def.slots.len().max(1);
                    let ring_r = (def.dead_zone_px() + radius) * 0.5;
                    for (i, slot) in def.slots.iter().enumerate() {
                        let deg = -90.0 + (360.0 / n as f32) * (i as f32);
                        let rad = deg.to_radians();
                        let cx_pos = radius + ring_r * rad.cos();
                        let cy_pos = radius + ring_r * rad.sin();
                        let hot = !dimmed && layer.hovered_slice == Some(i);
                        let label = slot
                            .label
                            .clone()
                            .unwrap_or_else(|| format!("#{}", i + 1));
                        wheel_box = wheel_box.child(
                            div()
                                .absolute()
                                .left(px(cx_pos - 44.0))
                                .top(px(cy_pos - 16.0))
                                .w(px(88.0))
                                .h(px(32.0))
                                .rounded(px(10.0))
                                .bg(if hot {
                                    rgba(0x38bdf8dd)
                                } else {
                                    rgba(0xffffff18)
                                })
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_color(if hot { rgb(0x0b1218) } else { rgb(0xf5f5f7) })
                                .child(label),
                        );
                    }

                    root = root.child(wheel_box);
                }
            }
        }

        root
    }
}

/// macOS-styled diagnostics / Spike A+B+C control window with Windows 11 Acrylic/Blur backdrop.
struct SpikeControlView {
    shared: Arc<Mutex<SharedState>>,
    display: DisplayInfo,
}

impl Render for SpikeControlView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let guard = self.shared.lock().unwrap();
        let stats = &guard.hook_stats;
        div()
            .size_full()
            .bg(rgba(0x1c1c1ed8))
            .text_color(rgb(0xf5f5f7))
            .p(px(20.0))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .text_color(rgb(0xffffff))
                    .child("lolPing Rust + GPUI Kit — Spike A / B / C 实测面板 (macOS Vibrancy Style)"),
            )
            .child(
                div()
                    .p(px(14.0))
                    .rounded(px(12.0))
                    .bg(rgba(0xffffff12))
                    .border_1()
                    .border_color(rgba(0xffffff22))
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(format!(
                        "主显示器: #{} ({}x{} @ {:.0}%) | 音频池: {} (已预解码 {} 个音效, 并发上限 {})",
                        self.display.index,
                        self.display.phys_w,
                        self.display.phys_h,
                        self.display.scale * 100.0,
                        if guard.sound_bank.is_ready() { "就绪" } else { "失败" },
                        guard.sound_bank.loaded_count(),
                        MAX_CONCURRENT_VOICES
                    ))
                    .child(format!("Overlay HWND EXSTYLE: {}", guard.overlay_ex_style))
                    .child(format!(
                        "Hook 回调延迟 (samples={}): avg={:.1}µs | P99={:.1}µs | max={:.1}µs",
                        stats.samples, stats.avg_us, stats.p99_us, stats.max_us
                    ))
                    .child(format!(
                        "状态: {} | 当前残留喷漆: {} 张",
                        if guard.enabled { "已启用" } else { "已暂停" },
                        guard.sprays.len()
                    )),
            )
            .child(
                div()
                    .p(px(14.0))
                    .rounded(px(12.0))
                    .bg(rgba(0x0a84ff22))
                    .border_1()
                    .border_color(rgba(0x0a84ff55))
                    .child(format!("最近事件: {}", guard.last_event)),
            )
            .child(
                div()
                    .text_color(rgb(0x98989d))
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child("• 全局实机穿透：最小化本窗口后，直接在桌面、浏览器、VS Code 上按住 Alt+左键拖 或 Win+右键拖，轮盘与喷漆会浮在所有普通窗口上方，同时平时所有鼠标点击完全穿透到底层窗口。")
                    .child("• 二级轮盘：Alt+左键拖移至西北角「喷漆 ▸」悬停 150ms 或外推，二级轮盘将在光标所在位置展开，松手后喷漆仍落在原一级落点。")
                    .child("• 喷漆清除：Alt+鼠标中键点击任意喷漆可精准单点擦除最顶层那张；Ctrl+Alt+Backspace 一键清空全部喷漆。"),
            )
    }
}

fn main() {
    let smoke_test = std::env::args().any(|a| a == "--smoke-test");

    let displays = query_displays();
    println!("[Spike A] Detected {} display(s):", displays.len());
    for d in &displays {
        println!(
            "  Display #{}: phys=({}, {}, {}x{}), scale={:.2}, primary={}",
            d.index, d.phys_x, d.phys_y, d.phys_w, d.phys_h, d.scale, d.primary
        );
    }

    let primary = displays
        .into_iter()
        .find(|d| d.primary)
        .unwrap_or(DisplayInfo {
            index: 1,
            phys_x: 0,
            phys_y: 0,
            phys_w: 1920,
            phys_h: 1080,
            scale: 1.0,
            primary: true,
        });

    let shared = Arc::new(Mutex::new(SharedState::new()));
    let (action_tx, action_rx) = mpsc::channel::<SmAction>();

    let input_cfg = {
        let g = shared.lock().unwrap();
        InputConfig {
            enabled: g.config.enabled_on_start,
            drag_threshold_px: g.config.drag_threshold_px,
            game_check: g.config.pause_in_fullscreen,
            skip_apps: g.config.skip_apps.clone(),
            mask_menu_keys: true,
            bindings: g.config.bindings.clone(),
        }
    };

    let hook = match HookHandle::spawn(input_cfg, action_tx) {
        Ok(h) => {
            println!("[Spike B] Installed WH_MOUSE_LL + WH_KEYBOARD_LL on dedicated high-priority OS thread");
            Some(Arc::new(h))
        }
        Err(e) => {
            eprintln!("[Spike B] Hook install failed: {e}");
            None
        }
    };

    let shared_for_app = Arc::clone(&shared);
    let primary_for_app = primary.clone();

    gpui_kit::application().run(move |cx: &mut App| {
        gpui_kit::init(cx);

        // 1. Open transparent, click-through, non-activating, topmost overlay window (1 DIP shorter at bottom).
        //    Match E:\Code\Rust\lolping's proven WindowOptions: use GPUI primary_display(), display_id,
        //    and `inactive_frame_interval: None` so inactive/unfocused overlay renders at full refresh rate!
        let gpui_primary = cx.primary_display();
        let display_bounds = gpui_primary
            .as_ref()
            .map(|d| d.bounds())
            .unwrap_or_else(|| {
                let (x, y, w, h) = primary_for_app.overlay_dip_rect();
                Bounds {
                    origin: Point::new(px(x), px(y)),
                    size: Size {
                        width: px(w),
                        height: px(h + 1.0),
                    },
                }
            });
        let overlay_bounds = Bounds {
            origin: display_bounds.origin,
            size: Size {
                width: display_bounds.size.width,
                height: (display_bounds.size.height - px(1.0)).max(px(1.0)),
            },
        };
        let overlay_opts = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(overlay_bounds)),
            titlebar: None,
            focus: false,
            show: true,
            kind: WindowKind::PopUp,
            is_movable: false,
            is_resizable: false,
            is_minimizable: false,
            display_id: gpui_primary.as_ref().map(|d| d.id()),
            window_background: WindowBackgroundAppearance::Transparent,
            inactive_frame_interval: None,
            ..Default::default()
        };

        let shared_ov = Arc::clone(&shared_for_app);
        let disp_ov = primary_for_app.clone();
        let overlay_task = cx.open_window(overlay_opts, move |window, cx| {
            if let Ok(handle) = HasWindowHandle::window_handle(window) {
                if let RawWindowHandle::Win32(win32) = handle.as_raw() {
                    let hwnd = win32.hwnd.get();
                    let ex = apply_overlay_window_styles(hwnd, true, Some(&disp_ov));
                    let hex = format!("0x{:08X}", ex);
                    println!("[Spike A] Overlay HWND=0x{:X} -> GWL_EXSTYLE={}", hwnd, hex);
                    if let Ok(mut g) = shared_ov.lock() {
                        g.overlay_hwnd = Some(hwnd);
                        g.overlay_ex_style = hex;
                    }
                }
            }
            cx.new(|_| SpikeOverlayView {
                shared: Arc::clone(&shared_ov),
            })
        });

        // 2. Open macOS-styled blurred diagnostics window (non-maximized so user can immediately see desktop behind it).
        let ctrl_opts = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds {
                origin: Point::new(px(80.0), px(80.0)),
                size: Size {
                    width: px(720.0),
                    height: px(360.0),
                },
            })),
            focus: !smoke_test,
            show: true,
            kind: WindowKind::Normal,
            window_background: WindowBackgroundAppearance::Blurred,
            ..Default::default()
        };

        let shared_ctrl = Arc::clone(&shared_for_app);
        let disp_ctrl = primary_for_app.clone();
        let ctrl_task = cx.open_window(ctrl_opts, move |_window, cx| {
            cx.new(|_| SpikeControlView {
                shared: Arc::clone(&shared_ctrl),
                display: disp_ctrl,
            })
        });

        let shared_loop = Arc::clone(&shared_for_app);
        let disp_loop = primary_for_app.clone();
        let hook_loop = hook.clone();

        cx.spawn(async move |cx| {
            let overlay_handle = overlay_task.await.ok();
            let ctrl_handle = ctrl_task.await.ok();

            // Re-assert frameless click-through topmost styles after GPUI's async `show_initially()` runs.
            cx.background_executor()
                .timer(Duration::from_millis(80))
                .await;
            if let Ok(mut g) = shared_loop.lock() {
                if let Some(hwnd) = g.overlay_hwnd {
                    let ex = apply_overlay_window_styles(hwnd, true, Some(&disp_loop));
                    g.overlay_ex_style = format!("0x{:08X}", ex);
                }
            }

            if smoke_test {
                // Probe hook liveness while another window (NOT lolping-app) is in the foreground!
                lolping_win_hook::send_noop_mouse_move_probe();
            }

            let start = Instant::now();
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(16))
                    .await;

                let mut dirty = false;
                while let Ok(act) = action_rx.try_recv() {
                    if let Ok(mut g) = shared_loop.lock() {
                        g.handle_action(act, &disp_loop);
                        dirty = true;
                    }
                }

                // Tick sub-wheel dwell timer & spray expiry.
                if let Ok(mut g) = shared_loop.lock() {
                    let now = g.now_ms();
                    let last_cursor = g.last_cursor;
                    let tick_evs = if let Some(nav) = g.nav.as_mut() {
                        nav.on_tick(last_cursor, now)
                    } else {
                        Vec::new()
                    };
                    if !tick_evs.is_empty() {
                        g.handle_nav_events(tick_evs, &disp_loop);
                        dirty = true;
                    }
                    if !g.sprays.tick(now).is_empty() {
                        dirty = true;
                    }
                    if let Some(h) = &hook_loop {
                        let stats = h.latency_stats();
                        if stats.samples != g.hook_stats.samples {
                            g.hook_stats = stats;
                            dirty = true;
                        }
                    }
                }

                if dirty {
                    if let Some(oh) = overlay_handle {
                        let _ = oh.update(cx, |_, window, cx| {
                            cx.notify();
                            window.refresh();
                        });
                    }
                    if let Some(ch) = ctrl_handle {
                        let _ = ch.update(cx, |_, window, cx| {
                            cx.notify();
                            window.refresh();
                        });
                    }
                }

                if smoke_test && start.elapsed() >= Duration::from_secs(2) {
                    if let Ok(g) = shared_loop.lock() {
                        println!(
                            "[Spike Smoke] PASS | overlay_ex={} | audio_clips={} | hook_samples={} | avg={:.1}us | p99={:.1}us | max={:.1}us",
                            g.overlay_ex_style,
                            g.sound_bank.loaded_count(),
                            g.hook_stats.samples,
                            g.hook_stats.avg_us,
                            g.hook_stats.p99_us,
                            g.hook_stats.max_us,
                        );
                    }
                    let _ = cx.update(|cx| cx.quit());
                    break;
                }
            }
        })
        .detach();
    });
}
