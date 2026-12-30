#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod anim_gfx;
mod logging;
mod overlay;
mod settings;
mod state;
mod tray;
mod wheel_gfx;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gpui_kit::component::{Theme, ThemeMode, TitleBar};
use gpui_kit::{
    px, App, AppContext, Bounds, Point, Size, WindowBackgroundAppearance, WindowBounds,
    WindowHandle, WindowKind, WindowOptions,
};
use lolping_core::config::UiThemeMode;
use lolping_core::input_sm::SmAction;
use lolping_core::paths::{AppPaths, RunMode};
use lolping_win_hook::{
    apply_overlay_window_styles, hide_window, query_displays, set_window_title,
    show_window_and_focus, DisplayInfo, HookHandle, SingleInstanceGuard,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use crate::overlay::OverlayView;
use crate::settings::SettingsView;
use crate::state::AppState;
use crate::tray::{TrayCommand, TrayHandle};

fn dev_manifest_assets_dir() -> Option<PathBuf> {
    #[cfg(debug_assertions)]
    {
        let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("assets");
        p.is_dir().then_some(p)
    }
    #[cfg(not(debug_assertions))]
    {
        None
    }
}

fn find_icon_path(paths: &AppPaths) -> Option<PathBuf> {
    let exe_p = paths.exe_dir.join("build").join("icon.ico");
    if exe_p.exists() {
        return Some(exe_p);
    }
    let cwd_p = std::env::current_dir().ok()?.join("build").join("icon.ico");
    cwd_p.exists().then_some(cwd_p)
}

fn build_overlay_window_options(
    disp: &DisplayInfo,
    gpui_displays: &[std::rc::Rc<dyn gpui_kit::PlatformDisplay>],
) -> WindowOptions {
    let matched_gpui = gpui_displays.iter().find(|gd| {
        let b = gd.bounds();
        let (dx, dy, _, _) = disp.overlay_dip_rect();
        (f32::from(b.origin.x) - dx).abs() < 8.0 && (f32::from(b.origin.y) - dy).abs() < 8.0
    });

    let (overlay_bounds, display_id) = if let Some(gd) = matched_gpui {
        let b = gd.bounds();
        (
            Bounds {
                origin: b.origin,
                size: Size {
                    width: b.size.width,
                    height: (b.size.height - px(1.0)).max(px(1.0)),
                },
            },
            Some(gd.id()),
        )
    } else {
        let (x, y, w, h) = disp.overlay_dip_rect();
        (
            Bounds {
                origin: Point::new(px(x), px(y)),
                size: Size {
                    width: px(w),
                    height: px(h),
                },
            },
            None,
        )
    };

    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(overlay_bounds)),
        titlebar: None,
        focus: false,
        show: true,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        display_id,
        window_background: WindowBackgroundAppearance::Transparent,
        inactive_frame_interval: None,
        ..Default::default()
    }
}

fn main() {
    let smoke_test = std::env::args().any(|a| a == "--smoke-test");
    let start_hidden = std::env::args().any(|a| a == "--hidden");

    let paths = AppPaths::detect(dev_manifest_assets_dir().as_deref());
    logging::init(&paths.logs_dir);

    let mode_label = match paths.mode {
        RunMode::Portable => "portable",
        RunMode::Installed => "installed",
    };
    logging::log_info(&format!(
        "[lolPing] Boot | mode={mode_label} | data={} | assets={}",
        paths.data_dir.display(),
        paths.assets_dir.display()
    ));

    // Single-instance guard: second launch wakes the running instance's Settings window and exits.
    let _single_instance = if !smoke_test {
        match SingleInstanceGuard::acquire_or_activate_existing() {
            Some(g) => Some(g),
            None => {
                logging::log_info("[lolPing] Already running — activated existing window.");
                return;
            }
        }
    } else {
        None
    };

    let mut displays = query_displays();
    if displays.is_empty() {
        displays.push(DisplayInfo {
            index: 1,
            device_name: "DISPLAY1".into(),
            phys_x: 0,
            phys_y: 0,
            phys_w: 1920,
            phys_h: 1080,
            scale: 1.0,
            primary: true,
        });
    }
    logging::log_info(&format!("[lolPing] Detected {} display(s):", displays.len()));
    for d in &displays {
        logging::log_info(&format!(
            "  Display #{} ({}): phys=({}, {}, {}x{}), scale={:.2}, primary={}",
            d.index, d.device_name, d.phys_x, d.phys_y, d.phys_w, d.phys_h, d.scale, d.primary
        ));
    }

    let icon_path = find_icon_path(&paths);
    let shared = Arc::new(Mutex::new(AppState::new(displays.clone(), paths)));
    let (action_tx, action_rx) = mpsc::channel::<SmAction>();
    let (tray_tx, tray_rx) = mpsc::channel::<TrayCommand>();

    let input_cfg = shared.lock().unwrap().input_config();
    let hook = match HookHandle::spawn(input_cfg, action_tx) {
        Ok(h) => {
            logging::log_info(
                "[lolPing] Global WH_MOUSE_LL + WH_KEYBOARD_LL installed on dedicated high-priority thread",
            );
            let arc = Arc::new(h);
            shared.lock().unwrap().hook = Some(Arc::clone(&arc));
            Some(arc)
        }
        Err(e) => {
            logging::log_warn(&format!("[lolPing] Hook install failed: {e}"));
            None
        }
    };

    let _tray = if !smoke_test {
        TrayHandle::spawn(icon_path, tray_tx)
    } else {
        None
    };

    let shared_for_app = Arc::clone(&shared);
    let displays_for_app = displays.clone();

    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx: &mut App| {
            gpui_kit::init(cx);
            let init_theme = match shared_for_app.lock().unwrap().config.theme_mode {
                UiThemeMode::Light => ThemeMode::Light,
                UiThemeMode::Dark => ThemeMode::Dark,
            };
            Theme::change(init_theme, None, cx);

            // 1. Open one transparent, click-through, non-activating, topmost GPUI overlay per display.
            let gpui_displays = cx.displays();
            let mut overlay_tasks = Vec::new();
            for disp in &displays_for_app {
                let opts = build_overlay_window_options(disp, &gpui_displays);
                let shared_ov = Arc::clone(&shared_for_app);
                let disp_ov = disp.clone();
                let task = cx.open_window(opts, move |window, cx| {
                    if let Ok(handle) = HasWindowHandle::window_handle(window)
                        && let RawWindowHandle::Win32(win32) = handle.as_raw()
                    {
                        let hwnd = win32.hwnd.get();
                        let ex = apply_overlay_window_styles(hwnd, true, Some(&disp_ov));
                        let hex = format!("0x{:08X}", ex);
                        logging::log_info(&format!(
                            "[lolPing] Overlay Display #{} HWND=0x{:X} -> GWL_EXSTYLE={}",
                            disp_ov.index, hwnd, hex
                        ));
                        if let Ok(mut g) = shared_ov.lock() {
                            g.overlay_hwnds.insert(disp_ov.index, hwnd);
                            g.overlay_ex_style = hex;
                        }
                    }
                    cx.new(|_| OverlayView::new(disp_ov, Arc::clone(&shared_ov)))
                });
                overlay_tasks.push((disp.index, task));
            }

            // 2. Open frameless macOS System Settings–style Settings window with integrated TitleBar.
            let settings_opts = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds {
                    origin: Point::new(px(90.0), px(65.0)),
                    size: Size {
                        width: px(1040.0),
                        height: px(690.0),
                    },
                })),
                focus: !smoke_test && !start_hidden,
                show: !start_hidden,
                kind: WindowKind::Normal,
                window_background: WindowBackgroundAppearance::Blurred,
                ..TitleBar::window_options()
            };

            let shared_settings = Arc::clone(&shared_for_app);
            let settings_hwnd_slot: Arc<Mutex<Option<isize>>> = Arc::new(Mutex::new(None));
            let settings_hwnd_for_open = Arc::clone(&settings_hwnd_slot);
            let settings_task = cx.open_window(settings_opts, move |window, cx| {
                if let Ok(handle) = HasWindowHandle::window_handle(window)
                    && let RawWindowHandle::Win32(win32) = handle.as_raw()
                {
                    let hwnd = win32.hwnd.get();
                    set_window_title(hwnd, "lolPing 设置");
                    if let Ok(mut slot) = settings_hwnd_for_open.lock() {
                        *slot = Some(hwnd);
                    }
                    if !smoke_test {
                        window.on_window_should_close(cx, move |_, _| {
                            hide_window(hwnd);
                            false
                        });
                    }
                }
                cx.new(|_| SettingsView::new(Arc::clone(&shared_settings)))
            });

            let shared_loop = Arc::clone(&shared_for_app);
            let hook_loop = hook.clone();
            let settings_hwnd_loop = Arc::clone(&settings_hwnd_slot);

            cx.spawn(async move |cx| {
                let mut overlay_handles: HashMap<u32, WindowHandle<OverlayView>> = HashMap::new();
                for (disp_id, task) in overlay_tasks {
                    if let Ok(h) = task.await {
                        overlay_handles.insert(disp_id, h);
                    }
                }
                let settings_handle = settings_task.await.ok();

                // Re-assert click-through topmost styles once GPUI's async `show_initially()` has run.
                cx.background_executor()
                    .timer(Duration::from_millis(80))
                    .await;
                if let Ok(mut g) = shared_loop.lock() {
                    let entries: Vec<(u32, isize)> =
                        g.overlay_hwnds.iter().map(|(&k, &v)| (k, v)).collect();
                    for (disp_id, hwnd) in entries {
                        let disp_ref = g.display_by_id(disp_id).cloned();
                        let ex = apply_overlay_window_styles(hwnd, true, disp_ref.as_ref());
                        g.overlay_ex_style = format!("0x{:08X}", ex);
                    }
                }

                if smoke_test {
                    lolping_win_hook::send_noop_mouse_move_probe();
                }

                let start = Instant::now();
                let mut last_display_poll = Instant::now();
                loop {
                    cx.background_executor()
                        .timer(Duration::from_millis(16))
                        .await;

                    let mut overlay_dirty = false;
                    let mut settings_dirty = false;

                    // Process global hook semantic actions
                    while let Ok(act) = action_rx.try_recv() {
                        if let Ok(mut g) = shared_loop.lock() {
                            g.handle_action(act);
                            overlay_dirty = true;
                            settings_dirty = true;
                        }
                    }

                    // Process native Windows tray commands
                    while let Ok(cmd) = tray_rx.try_recv() {
                        match cmd {
                            TrayCommand::OpenSettings => {
                                if let Ok(slot) = settings_hwnd_loop.lock()
                                    && let Some(hwnd) = *slot
                                {
                                    show_window_and_focus(hwnd);
                                }
                                if let Some(sh) = settings_handle {
                                    let _ = sh.update(cx, |_, window, cx| {
                                        window.activate_window();
                                        cx.notify();
                                    });
                                }
                            }
                            TrayCommand::ToggleEnabled => {
                                if let Ok(mut g) = shared_loop.lock() {
                                    g.enabled = !g.enabled;
                                    g.apply_config_change();
                                    let en = g.enabled;
                                    g.push_toast(
                                        if en { "lolPing 已启用" } else { "lolPing 已暂停" },
                                        if en {
                                            "全局信号与喷漆轮盘已恢复"
                                        } else {
                                            "所有热键与手势已暂时退让"
                                        },
                                        if en { 0x34C759 } else { 0xFF9500 },
                                    );
                                    overlay_dirty = true;
                                    settings_dirty = true;
                                }
                            }
                            TrayCommand::ClearAllSprays => {
                                if let Ok(mut g) = shared_loop.lock() {
                                    let n = g.sprays.clear_all().len();
                                    g.push_toast(
                                        "已清空屏幕喷漆",
                                        format!("共移除 {n} 张残留喷漆"),
                                        0xFF4655,
                                    );
                                    overlay_dirty = true;
                                    settings_dirty = true;
                                }
                            }
                            TrayCommand::Quit => {
                                cx.update(|cx| cx.quit());
                                return;
                            }
                        }
                    }

                    // Periodically check for display hot-plug or DPI/resolution changes
                    if last_display_poll.elapsed() >= Duration::from_secs(2) {
                        last_display_poll = Instant::now();
                        let diff = shared_loop
                            .lock()
                            .map(|mut g| g.sync_displays_diff())
                            .unwrap_or_default();
                        if diff.changed {
                            // 1. Cleanly destroy OverlayView windows for disconnected displays
                            for rid in diff.removed {
                                if let Some(oh) = overlay_handles.remove(&rid) {
                                    let _ = oh.update(cx, |_, window, _| {
                                        window.remove_window();
                                    });
                                }
                            }
                            // 2. Dynamically spawn OverlayView windows for newly connected displays
                            if !diff.added.is_empty() {
                                let fresh_gpui_displays = cx.update(|cx| cx.displays());
                                let mut new_ids = Vec::new();
                                for disp in diff.added {
                                    let opts =
                                        build_overlay_window_options(&disp, &fresh_gpui_displays);
                                    let shared_ov = Arc::clone(&shared_loop);
                                    let disp_ov = disp.clone();
                                    let disp_id = disp.index;
                                    if let Ok(h) = cx
                                        .open_window(opts, move |window, cx| {
                                            if let Ok(handle) = HasWindowHandle::window_handle(window)
                                                && let RawWindowHandle::Win32(win32) = handle.as_raw()
                                            {
                                                let hwnd = win32.hwnd.get();
                                                let ex = apply_overlay_window_styles(
                                                    hwnd,
                                                    true,
                                                    Some(&disp_ov),
                                                );
                                                let hex = format!("0x{:08X}", ex);
                                                logging::log_info(&format!(
                                                    "[lolPing] Hot-plug Overlay Display #{} HWND=0x{:X} -> GWL_EXSTYLE={}",
                                                    disp_ov.index, hwnd, hex
                                                ));
                                                if let Ok(mut g) = shared_ov.lock() {
                                                    g.overlay_hwnds.insert(disp_ov.index, hwnd);
                                                    g.overlay_ex_style = hex;
                                                }
                                            }
                                            cx.new(|_| {
                                                OverlayView::new(disp_ov, Arc::clone(&shared_ov))
                                            })
                                        })
                                        .await
                                    {
                                        overlay_handles.insert(disp_id, h);
                                        new_ids.push(disp_id);
                                    }
                                }
                                // Re-assert click-through topmost styles after async show_initially()
                                if !new_ids.is_empty() {
                                    cx.background_executor()
                                        .timer(Duration::from_millis(80))
                                        .await;
                                    if let Ok(mut g) = shared_loop.lock() {
                                        for disp_id in new_ids {
                                            if let Some(&hwnd) = g.overlay_hwnds.get(&disp_id) {
                                                let disp_ref = g.display_by_id(disp_id).cloned();
                                                let ex = apply_overlay_window_styles(
                                                    hwnd,
                                                    true,
                                                    disp_ref.as_ref(),
                                                );
                                                g.overlay_ex_style = format!("0x{:08X}", ex);
                                            }
                                        }
                                    }
                                }
                            }
                            overlay_dirty = true;
                        }
                    }

                    // Tick sub-wheel dwell, ping/emote expiry, spray expiry, and hook latency telemetry
                    if let Ok(mut g) = shared_loop.lock() {
                        if g.tick() {
                            overlay_dirty = true;
                            settings_dirty = true;
                        }
                        if let Some(h) = &hook_loop {
                            let stats = h.latency_stats();
                            if stats.samples != g.hook_stats.samples {
                                g.hook_stats = stats;
                                settings_dirty = true;
                            }
                        }
                    }

                    if overlay_dirty {
                        for oh in overlay_handles.values() {
                            let _ = oh.update(cx, |_, window, cx| {
                                cx.notify();
                                window.refresh();
                            });
                        }
                    }
                    if settings_dirty
                        && let Some(sh) = settings_handle
                    {
                        let _ = sh.update(cx, |_, window, cx| {
                            cx.notify();
                            window.refresh();
                        });
                    }

                    if smoke_test && start.elapsed() >= Duration::from_secs(2) {
                        if let Ok(g) = shared_loop.lock() {
                            let mode_str = if g.paths.is_portable() {
                                "portable"
                            } else {
                                "installed"
                            };
                            logging::log_info(&format!(
                                "[lolPing Smoke] PASS | mode={} | hidden={} | displays={} | overlay_ex={} | audio_loaded={}/{} | hook_samples={} | avg={:.1}us | p99={:.1}us | max={:.1}us",
                                mode_str,
                                start_hidden,
                                overlay_handles.len(),
                                g.overlay_ex_style,
                                g.sound_bank.loaded_count(),
                                g.sound_bank.total_known_count(),
                                g.hook_stats.samples,
                                g.hook_stats.avg_us,
                                g.hook_stats.p99_us,
                                g.hook_stats.max_us,
                            ));
                        }
                        cx.update(|cx| cx.quit());
                        break;
                    }
                }
            })
            .detach();
        });
}
