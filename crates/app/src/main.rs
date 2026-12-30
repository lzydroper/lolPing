mod overlay;
mod settings;
mod state;
mod tray;
mod wheel_gfx;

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
use lolping_win_hook::{apply_overlay_window_styles, query_displays, DisplayInfo, HookHandle};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use crate::overlay::OverlayView;
use crate::settings::SettingsView;
use crate::state::AppState;
use crate::tray::{TrayCommand, TrayHandle};

fn find_icon_path() -> Option<PathBuf> {
    let cwd = std::env::current_dir().ok()?;
    let p = cwd.join("build").join("icon.ico");
    if p.exists() {
        return Some(p);
    }
    let exe_p = std::env::current_exe()
        .ok()?
        .parent()?
        .join("build")
        .join("icon.ico");
    exe_p.exists().then_some(exe_p)
}

fn main() {
    let smoke_test = std::env::args().any(|a| a == "--smoke-test");

    let mut displays = query_displays();
    if displays.is_empty() {
        displays.push(DisplayInfo {
            index: 1,
            phys_x: 0,
            phys_y: 0,
            phys_w: 1920,
            phys_h: 1080,
            scale: 1.0,
            primary: true,
        });
    }
    println!("[lolPing] Detected {} display(s):", displays.len());
    for d in &displays {
        println!(
            "  Display #{}: phys=({}, {}, {}x{}), scale={:.2}, primary={}",
            d.index, d.phys_x, d.phys_y, d.phys_w, d.phys_h, d.scale, d.primary
        );
    }

    let shared = Arc::new(Mutex::new(AppState::new(displays.clone())));
    let (action_tx, action_rx) = mpsc::channel::<SmAction>();
    let (tray_tx, tray_rx) = mpsc::channel::<TrayCommand>();

    let input_cfg = shared.lock().unwrap().input_config();
    let hook = match HookHandle::spawn(input_cfg, action_tx) {
        Ok(h) => {
            println!("[lolPing] Global WH_MOUSE_LL + WH_KEYBOARD_LL installed on dedicated high-priority thread");
            let arc = Arc::new(h);
            shared.lock().unwrap().hook = Some(Arc::clone(&arc));
            Some(arc)
        }
        Err(e) => {
            eprintln!("[lolPing] Hook install failed: {e}");
            None
        }
    };

    let _tray = if !smoke_test {
        TrayHandle::spawn(find_icon_path(), tray_tx)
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
                let matched_gpui = gpui_displays.iter().find(|gd| {
                    let b = gd.bounds();
                    let (dx, dy, _, _) = disp.overlay_dip_rect();
                    (f32::from(b.origin.x) - dx).abs() < 8.0
                        && (f32::from(b.origin.y) - dy).abs() < 8.0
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

                let opts = WindowOptions {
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
                };

                let shared_ov = Arc::clone(&shared_for_app);
                let disp_ov = disp.clone();
                let task = cx.open_window(opts, move |window, cx| {
                    if let Ok(handle) = HasWindowHandle::window_handle(window) {
                        if let RawWindowHandle::Win32(win32) = handle.as_raw() {
                            let hwnd = win32.hwnd.get();
                            let ex = apply_overlay_window_styles(hwnd, true, Some(&disp_ov));
                            let hex = format!("0x{:08X}", ex);
                            println!(
                                "[lolPing] Overlay Display #{} HWND=0x{:X} -> GWL_EXSTYLE={}",
                                disp_ov.index, hwnd, hex
                            );
                            if let Ok(mut g) = shared_ov.lock() {
                                g.overlay_hwnds.insert(disp_ov.index, hwnd);
                                g.overlay_ex_style = hex;
                            }
                        }
                    }
                    cx.new(|_| OverlayView::new(disp_ov, Arc::clone(&shared_ov)))
                });
                overlay_tasks.push((disp.clone(), task));
            }

            // 2. Open frameless macOS System Settings–style Settings window with integrated TitleBar.
            let settings_opts = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds {
                    origin: Point::new(px(110.0), px(80.0)),
                    size: Size {
                        width: px(960.0),
                        height: px(660.0),
                    },
                })),
                focus: !smoke_test,
                show: true,
                kind: WindowKind::Normal,
                window_background: WindowBackgroundAppearance::Blurred,
                ..TitleBar::window_options()
            };

            let shared_settings = Arc::clone(&shared_for_app);
            let settings_task = cx.open_window(settings_opts, move |_window, cx| {
                cx.new(|_| SettingsView::new(Arc::clone(&shared_settings)))
            });

            let shared_loop = Arc::clone(&shared_for_app);
            let hook_loop = hook.clone();

            cx.spawn(async move |cx| {
                let mut overlay_handles: Vec<(DisplayInfo, WindowHandle<OverlayView>)> = Vec::new();
                for (disp, task) in overlay_tasks {
                    if let Ok(h) = task.await {
                        overlay_handles.push((disp, h));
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
                                if let Some(sh) = settings_handle {
                                    let _ = sh.update(cx, |_, window, _| {
                                        window.activate_window();
                                    });
                                }
                            }
                            TrayCommand::ToggleEnabled => {
                                if let Ok(mut g) = shared_loop.lock() {
                                    g.enabled = !g.enabled;
                                    g.apply_config_change();
                                    overlay_dirty = true;
                                    settings_dirty = true;
                                }
                            }
                            TrayCommand::ClearAllSprays => {
                                if let Ok(mut g) = shared_loop.lock() {
                                    let _ = g.sprays.clear_all();
                                    overlay_dirty = true;
                                    settings_dirty = true;
                                }
                            }
                            TrayCommand::Quit => {
                                let _ = cx.update(|cx| cx.quit());
                                return;
                            }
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
                        for (_, oh) in &overlay_handles {
                            let _ = oh.update(cx, |_, window, cx| {
                                cx.notify();
                                window.refresh();
                            });
                        }
                    }
                    if settings_dirty {
                        if let Some(sh) = settings_handle {
                            let _ = sh.update(cx, |_, window, cx| {
                                cx.notify();
                                window.refresh();
                            });
                        }
                    }

                    if smoke_test && start.elapsed() >= Duration::from_secs(2) {
                        if let Ok(g) = shared_loop.lock() {
                            println!(
                                "[lolPing Smoke] PASS | displays={} | overlay_ex={} | audio_clips={} | hook_samples={} | avg={:.1}us | p99={:.1}us | max={:.1}us",
                                overlay_handles.len(),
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
