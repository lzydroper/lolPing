use std::f32::consts::TAU;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use gpui_kit::{
    canvas, div, img, point, prelude::*, px, rgb, rgba, Context, ObjectFit, Path as GpuiPath,
    PathBuilder, Pixels, Point, Window,
};
use lolping_core::catalog::builtin_spray_by_id;
use lolping_core::config::CustomSprayItem;
use lolping_core::wheel::{SlotAction, WheelDef};
use lolping_win_hook::DisplayInfo;

use crate::anim_gfx::AnimGfxCache;
use crate::state::{
    resolve_ping_texture, resolve_slot_icon, resolve_spray_anim_image,
    slot_display_name_with_customs, ActiveEmote, ActivePing, ActiveToast, AppState,
    SPRAY_POP_ANIM_MS,
};
use crate::wheel_gfx::WheelGfxCache;

fn build_circle_path(
    center: Point<Pixels>,
    radius: f32,
    stroke_width: Option<Pixels>,
) -> Option<GpuiPath> {
    let mut b = match stroke_width {
        Some(w) => PathBuilder::stroke(w),
        None => PathBuilder::fill(),
    };
    let steps = 56usize;
    for i in 0..steps {
        let a = (i as f32 / steps as f32) * TAU;
        let p = point(
            center.x + px(radius * a.cos()),
            center.y + px(radius * a.sin()),
        );
        if i == 0 {
            b.move_to(p);
        } else {
            b.line_to(p);
        }
    }
    b.close();
    b.build().ok()
}

fn rgba_with_alpha(rgb_hex: u32, alpha_01: f32) -> gpui_kit::Rgba {
    let a = (alpha_01.clamp(0.0, 1.0) * 255.0).round() as u32;
    rgba(((rgb_hex & 0x00FF_FFFF) << 8) | a)
}

/// Overshoot pop curve: `0.4 -> 1.15 -> 1.0` over `0..=1`.
fn pop_scale(t: f32) -> f32 {
    if t >= 1.0 {
        return 1.0;
    }
    if t < 0.65 {
        let u = t / 0.65;
        let ease = 1.0 - (1.0 - u).powi(3);
        0.4 + 0.75 * ease
    } else {
        let u = (t - 0.65) / 0.35;
        1.15 - 0.15 * u
    }
}

/// Fits longer labels cleanly inside the center hub.
fn fit_hub_label(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() > 10 {
        let truncated: String = chars[..9].iter().collect();
        format!("{truncated}…")
    } else {
        s.to_string()
    }
}

pub struct OverlayView {
    pub display: DisplayInfo,
    pub shared: Arc<Mutex<AppState>>,
    pub gfx: WheelGfxCache,
    pub anims: AnimGfxCache,
    last_open_sig: Option<(usize, String)>,
    opened_at: Instant,
}

impl OverlayView {
    pub fn new(display: DisplayInfo, shared: Arc<Mutex<AppState>>) -> Self {
        Self {
            display,
            shared,
            gfx: WheelGfxCache::default(),
            anims: AnimGfxCache::default(),
            last_open_sig: None,
            opened_at: Instant::now(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn render_wheel_layer(
        &mut self,
        def: &WheelDef,
        center: (f64, f64),
        hovered: Option<usize>,
        is_sub: bool,
        dimmed: bool,
        colorblind: bool,
        show_labels: bool,
        open_scale: f32,
        open_alpha: f32,
        assets_dir: &Path,
        custom_pings: &[CustomSprayItem],
        custom_sprays: &[CustomSprayItem],
        custom_emotes: &[CustomSprayItem],
    ) -> impl IntoElement + use<> {
        let raw_size = def.size_px.clamp(300.0, 820.0);
        let eff_size = raw_size * open_scale;
        let half = eff_size * 0.5;
        let scale = eff_size / 600.0;
        let inner_r = def.dead_zone_px() * open_scale;
        let outer_r = def.outer_radius_px() * open_scale;
        let n = def.slots.len().max(1);
        let slice_rad = TAU / (n as f32);

        let spray_slots = def
            .slots
            .iter()
            .filter(|s| matches!(s.action, SlotAction::Spray { .. }))
            .count();
        let is_val_style = is_sub || (spray_slots > 0 && spray_slots * 2 >= n);

        // Pre-rendered anti-aliased wheel base texture
        let base_tex = self
            .gfx
            .wheel_base(raw_size, def.dead_zone_ratio, n, is_val_style, dimmed);

        // Optional hovered slice glow wedge texture
        let hot_idx = if dimmed { None } else { hovered };
        let hover_tex = hot_idx.map(|idx| {
            let tint = def
                .slots
                .get(idx)
                .and_then(|s| {
                    s.accent_color.or_else(|| match &s.action {
                        SlotAction::Ping { ping_id } => {
                            lolping_core::catalog::ping_by_id(ping_id)
                                .map(|p| p.look(colorblind).color)
                        }
                        SlotAction::SubWheel { .. } => Some(0xFF4655),
                        SlotAction::Spray { spray_id } => builtin_spray_by_id(spray_id)
                            .map(|sp| sp.color)
                            .or(Some(0xFF4655)),
                        SlotAction::Emote { .. } => Some(0x64D2FF),
                        SlotAction::Command { .. } => Some(0xFF4655),
                        SlotAction::Empty => None,
                    })
                })
                .unwrap_or(0xC8AA6E);
            self.gfx
                .hover_wedge(raw_size, def.dead_zone_ratio, n, idx, tint)
        });

        let center_title = hot_idx
            .and_then(|i| def.slots.get(i))
            .map(|s| {
                fit_hub_label(&slot_display_name_with_customs(
                    &s.action,
                    s.label.as_deref(),
                    custom_pings,
                    custom_sprays,
                    custom_emotes,
                ))
            })
            .unwrap_or_else(|| fit_hub_label(&def.name));

        let hub_icon_path = resolve_ping_texture(assets_dir, "generic_ping");
        let hub_icon_sz = (40.0 * scale).clamp(24.0, 48.0);

        let mut container = div()
            .absolute()
            .left(px(center.0 as f32 - half))
            .top(px(center.1 as f32 - half))
            .w(px(eff_size))
            .h(px(eff_size))
            .opacity(open_alpha)
            .child(img(base_tex).size_full().object_fit(ObjectFit::Contain));

        if let Some(wedge_tex) = hover_tex {
            container = container.child(
                div()
                    .absolute()
                    .inset_0()
                    .child(img(wedge_tex).size_full().object_fit(ObjectFit::Contain)),
            );
        }

        // Authentic League center hub: top generic_ping icon, cyan title, bottom "BACK" next to RMB glyph
        container = container
            .child(
                div()
                    .absolute()
                    .left(px(half - hub_icon_sz * 0.5))
                    .top(px(half - 58.0 * scale))
                    .w(px(hub_icon_sz))
                    .h(px(hub_icon_sz))
                    .opacity(if dimmed { 0.45 } else { 0.95 })
                    .child(img(hub_icon_path).size_full().object_fit(ObjectFit::Contain)),
            )
            .child(
                div()
                    .absolute()
                    .left(px(half - inner_r + 10.0 * scale))
                    .top(px(half - 10.0 * scale))
                    .w(px((inner_r - 10.0 * scale) * 2.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .opacity(if dimmed { 0.45 } else { 1.0 })
                    .child(
                        div()
                            .text_size(px((15.0 * scale).clamp(11.0, 17.0)))
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .text_color(if is_val_style {
                                rgb(0xECE8E1)
                            } else {
                                rgb(0x1FA9E0)
                            })
                            .child(center_title),
                    ),
            )
            .child(
                div()
                    .absolute()
                    .left(px(half - 8.0 * scale))
                    .top(px(half + 41.0 * scale))
                    .opacity(if dimmed { 0.3 } else { 0.78 })
                    .child(
                        div()
                            .text_size(px((9.5 * scale).clamp(8.0, 11.0)))
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .text_color(if is_val_style {
                                rgb(0x9FB4C4)
                            } else {
                                rgb(0x6C7A7C)
                            })
                            .child("BACK"),
                    ),
            );

        // Slice icons: crisp full-color PNGs at iconR = (innerR + outerR)/2 (no antique-gold filter)
        // Idle: clean natural colors (90% opacity); Hovered: 100% opacity + 1.18x scale pop!
        let icon_ring_r = (inner_r + outer_r) * 0.5;
        let base_icon_sz = (48.0 * scale).clamp(32.0, 56.0);

        for (i, slot) in def.slots.iter().enumerate() {
            let ang = -std::f32::consts::FRAC_PI_2 + slice_rad * (i as f32);
            let cx_pos = half + icon_ring_r * ang.cos();
            let cy_pos = half + icon_ring_r * ang.sin();
            let hot = hot_idx == Some(i);
            let icon_sz = if hot {
                base_icon_sz * 1.18
            } else {
                base_icon_sz
            };
            let icon_path = resolve_slot_icon(
                &slot.action,
                colorblind,
                assets_dir,
                custom_pings,
                custom_sprays,
                custom_emotes,
            );
            let is_emote = matches!(slot.action, SlotAction::Emote { .. });
            let is_sub_slot = matches!(slot.action, SlotAction::SubWheel { .. });

            let mut icon_wrap = div()
                .absolute()
                .left(px(cx_pos - icon_sz * 0.5))
                .top(px(cy_pos - icon_sz * 0.5 - if show_labels { 7.0 * scale } else { 0.0 }))
                .w(px(icon_sz))
                .h(px(icon_sz))
                .flex()
                .items_center()
                .justify_center()
                .opacity(if dimmed {
                    0.35
                } else if hot {
                    1.0
                } else {
                    0.90
                });

            if let Some(path) = icon_path {
                if is_emote {
                    icon_wrap = icon_wrap
                        .rounded(px(999.0))
                        .overflow_hidden()
                        .child(img(path).size_full().object_fit(ObjectFit::Cover));
                } else {
                    icon_wrap = icon_wrap.child(
                        img(path)
                            .size_full()
                            .object_fit(ObjectFit::Contain),
                    );
                }
            }

            // Crisp VALORANT crimson indicator pill on SubWheel slots
            if is_sub_slot {
                icon_wrap = icon_wrap.child(
                    div()
                        .absolute()
                        .right(px(-3.0))
                        .bottom(px(-2.0))
                        .px(px(4.0))
                        .py(px(1.0))
                        .rounded(px(999.0))
                        .bg(if hot {
                            rgba(0xFF4655F5)
                        } else {
                            rgba(0xFF4655CC)
                        })
                        .text_size(px(9.0))
                        .font_weight(gpui_kit::FontWeight::BOLD)
                        .text_color(rgb(0xFFFFFF))
                        .child("▸"),
                );
            }

            container = container.child(icon_wrap);

            // Optional slice text label (OFF by default to stay 100% clean League-authentic)
            if show_labels {
                let label = slot_display_name_with_customs(
                    &slot.action,
                    slot.label.as_deref(),
                    custom_pings,
                    custom_sprays,
                    custom_emotes,
                );
                container = container.child(
                    div()
                        .absolute()
                        .left(px(cx_pos - 42.0))
                        .top(px(cy_pos + icon_sz * 0.44))
                        .w(px(84.0))
                        .flex()
                        .justify_center()
                        .opacity(if dimmed { 0.35 } else { 1.0 })
                        .child(
                            div()
                                .px(px(5.0))
                                .py(px(1.0))
                                .rounded(px(4.0))
                                .bg(rgba(0x0B131ACC))
                                .text_size(px((10.5 * scale).clamp(9.0, 12.0)))
                                .text_color(if hot {
                                    rgb(0xFFFFFF)
                                } else {
                                    rgb(0xE2E8F0)
                                })
                                .child(label),
                        ),
                );
            }
        }

        container
    }
}

impl Render for OverlayView {
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let guard = self.shared.lock().unwrap();
        let disp_id = self.display.index;

        // Track open transitions for crisp 120ms ease-out scale (0.85 -> 1.0) + fade-in
        let cur_sig = guard.nav.as_ref().and_then(|(nd, nav)| {
            if *nd == disp_id {
                nav.layers
                    .last()
                    .map(|l| (nav.layers.len(), l.wheel_id.0.clone()))
            } else {
                None
            }
        });
        if cur_sig != self.last_open_sig {
            if cur_sig.is_some() {
                self.opened_at = Instant::now();
            }
            self.last_open_sig = cur_sig;
        }
        let open_t = (self.opened_at.elapsed().as_secs_f32() / 0.12).clamp(0.0, 1.0);
        let ease_out = 1.0 - (1.0 - open_t).powi(3);

        // Demand-driven VSync: only request next animation frame while animations/wheel are active (0% idle GPU!)
        if guard.has_active_animations(disp_id) || (self.last_open_sig.is_some() && open_t < 1.0) {
            window.request_animation_frame();
        }

        let now_ms = guard.now_ms();
        let mist_override = guard.config.spray.mist_color;
        let assets_dir = guard.assets_dir.clone();
        let custom_pings = guard.config.custom_pings.clone();
        let custom_sprays = guard.config.custom_sprays.clone();
        let custom_emotes = guard.config.custom_emotes.clone();
        let colorblind = guard.config.colorblind_pings;
        let show_labels = guard.config.show_wheel_labels;

        // Snapshot renderable state so we can release `guard` before mutably borrowing `self.gfx` / `self.anims`
        let sprays_snap: Vec<_> = guard
            .sprays
            .items()
            .iter()
            .filter(|s| s.display_id == disp_id)
            .cloned()
            .collect();
        let pings_for_disp: Vec<ActivePing> = guard
            .active_pings
            .iter()
            .filter(|p| p.display_id == disp_id)
            .cloned()
            .collect();
        let emotes_for_disp: Vec<ActiveEmote> = guard
            .active_emotes
            .iter()
            .filter(|e| e.display_id == disp_id)
            .cloned()
            .collect();
        let toast_snap: Option<ActiveToast> = guard
            .active_toast
            .as_ref()
            .filter(|t| t.display_id == disp_id)
            .cloned();
        let wheel_layers: Vec<(WheelDef, (f64, f64), Option<usize>, bool, bool)> =
            if let Some((nav_disp, nav)) = &guard.nav {
                if *nav_disp == disp_id {
                    let top_depth = nav.layers.len().saturating_sub(1);
                    nav.layers
                        .iter()
                        .enumerate()
                        .filter_map(|(depth_idx, layer)| {
                            guard.catalog.get(&layer.wheel_id).map(|def| {
                                (
                                    def.clone(),
                                    layer.center,
                                    layer.hovered_slice,
                                    depth_idx > 0,
                                    depth_idx < top_depth,
                                )
                            })
                        })
                        .collect()
                } else {
                    Vec::new()
                }
            } else {
                Vec::new()
            };
        drop(guard);

        let mut root = div().size_full().bg(rgba(0x00000000)).relative();

        // 1. Persistent Multi-Sprays (supports animated GIF sprays!) + VALORANT Aerosol Mist Burst FX
        let mut active_mists: Vec<(f32, f32, f32, u32, f32, u64)> = Vec::new();
        for spray in &sprays_snap {
            let age_ms = now_ms.saturating_sub(spray.created_ms);
            if age_ms < SPRAY_POP_ANIM_MS {
                let mist_col = match mist_override {
                    Some(0) => None, // disabled
                    Some(c) => Some(c),
                    None => Some(
                        builtin_spray_by_id(&spray.spray_id)
                            .map(|s| s.color)
                            .unwrap_or(0xFF4655),
                    ),
                };
                if let Some(col) = mist_col {
                    let t = (age_ms as f32) / (SPRAY_POP_ANIM_MS as f32);
                    active_mists.push((spray.x, spray.y, spray.size_px, col, t, spray.instance_id));
                }
            }
            let scale = if age_ms < SPRAY_POP_ANIM_MS {
                let t = (age_ms as f32) / (SPRAY_POP_ANIM_MS as f32);
                if t < 0.55 {
                    1.32 - 0.35 * (t / 0.55)
                } else {
                    0.97 + 0.03 * ((t - 0.55) / 0.45)
                }
            } else {
                1.0
            };

            let fade = if let Some(exp) = spray.expires_ms {
                let rem_ms = exp.saturating_sub(now_ms);
                if rem_ms < 800 {
                    (rem_ms as f32 / 800.0).clamp(0.0, 1.0)
                } else {
                    1.0
                }
            } else {
                1.0
            };

            let sz = spray.size_px * scale;
            let half = sz * 0.5;
            let img_path = resolve_spray_anim_image(&assets_dir, &spray.spray_id, &custom_sprays);

            let spray_img = if let Some(anim) = self.anims.get_or_load(&img_path) {
                if let Some(frame_img) = anim.frame_at(age_ms, true) {
                    img(frame_img).size_full().object_fit(ObjectFit::Contain)
                } else {
                    img(img_path).size_full().object_fit(ObjectFit::Contain)
                }
            } else {
                img(img_path).size_full().object_fit(ObjectFit::Contain)
            };

            root = root.child(
                div()
                    .absolute()
                    .left(px(spray.x - half))
                    .top(px(spray.y - half))
                    .w(px(sz))
                    .h(px(sz))
                    .opacity((spray.opacity * fade).clamp(0.0, 1.0))
                    .child(spray_img),
            );
        }

        if !active_mists.is_empty() {
            root = root.child(
                div().absolute().inset_0().child(
                    canvas(
                        |_, _, _| (),
                        move |bounds, _, window, _| {
                            for &(x, y, sz, col, t, seed) in &active_mists {
                                let c = point(bounds.origin.x + px(x), bounds.origin.y + px(y));
                                let ease = 1.0 - (1.0 - t).powi(3);
                                let fade = (1.0 - t).powf(1.5);
                                // Outer colored aerosol cloud puff
                                if let Some(cloud) = build_circle_path(c, sz * (0.28 + 0.46 * ease), None) {
                                    window.paint_path(cloud, rgba_with_alpha(col, 0.28 * fade));
                                }
                                // Brief bright stencil impact flash
                                if t < 0.35 {
                                    let ft = 1.0 - (t / 0.35);
                                    if let Some(flash) = build_circle_path(c, sz * (0.18 + 0.26 * t), None) {
                                        window.paint_path(flash, rgba_with_alpha(0xECE8E1, 0.38 * ft));
                                    }
                                }
                                // 12 crisp VALORANT aerosol paint droplets bursting outward
                                for k in 0..12u64 {
                                    let hash = (seed.wrapping_mul(2654435761) ^ k.wrapping_mul(40503)) & 0xFFFF;
                                    let ang = (k as f32 / 12.0) * TAU + ((hash % 37) as f32 * 0.015);
                                    let dist_mul = 0.38 + ((hash >> 5) % 40) as f32 * 0.011;
                                    let dist = sz * dist_mul * ease;
                                    let dot_r = (3.5 + ((hash >> 11) % 5) as f32) * (1.0 - 0.55 * t);
                                    let dc = point(
                                        c.x + px(dist * ang.cos()),
                                        c.y + px(dist * ang.sin()),
                                    );
                                    if let Some(dot) = build_circle_path(dc, dot_r, None) {
                                        let dot_col = if k % 3 == 0 { 0xECE8E1 } else { col };
                                        window.paint_path(dot, rgba_with_alpha(dot_col, 0.72 * fade));
                                    }
                                }
                            }
                        },
                    )
                    .size_full(),
                ),
            );
        }

        // 2. Active Animated Pings (GPU shockwave rings + overshoot pop + bob + All-In dual clash + keepLastPing)
        if !pings_for_disp.is_empty() {
            let rings_data: Vec<(f32, f32, u32, f32, f32, f32, bool)> = pings_for_disp
                .iter()
                .map(|p| {
                    let elapsed = p.created_at.elapsed().as_secs_f32();
                    (p.x, p.y, p.color, p.size_px, elapsed, p.duration_s, p.kept)
                })
                .collect();

            root = root.child(
                div().absolute().inset_0().child(
                    canvas(
                        |_, _, _| (),
                        move |bounds, _, window, _| {
                            for &(x, y, col, size_px, elapsed, dur, kept) in &rings_data {
                                let c = point(bounds.origin.x + px(x), bounds.origin.y + px(y));
                                let fade_out = if kept {
                                    1.0
                                } else {
                                    let tail = dur * 0.14;
                                    let rem = (dur - elapsed).max(0.0);
                                    if rem < tail {
                                        (rem / tail).clamp(0.0, 1.0)
                                    } else {
                                        1.0
                                    }
                                };
                                if let Some(glow) = build_circle_path(c, size_px * 0.34, None) {
                                    window.paint_path(glow, rgba_with_alpha(col, 0.22 * fade_out));
                                }
                                for &delay in &[0.0f32, 0.22, 1.40] {
                                    let rt = elapsed - delay;
                                    if (0.0..0.68).contains(&rt) {
                                        let u = rt / 0.68;
                                        let r = size_px * (0.25 + 1.15 * u);
                                        let a = (1.0 - u).powf(1.4) * 0.85 * fade_out;
                                        if let Some(ring) =
                                            build_circle_path(c, r, Some(px(2.6)))
                                        {
                                            window.paint_path(ring, rgba_with_alpha(col, a));
                                        }
                                    }
                                }
                            }
                        },
                    )
                    .size_full(),
                ),
            );

            for p in &pings_for_disp {
                let elapsed = p.created_at.elapsed().as_secs_f32();
                let pop = pop_scale((elapsed / 0.28).clamp(0.0, 1.0));
                let bob = ((elapsed * TAU / 1.6).sin()) * 5.0;
                let fade = {
                    let fin = (elapsed / 0.12).clamp(0.0, 1.0);
                    let fout = if p.kept {
                        1.0
                    } else {
                        let tail = p.duration_s * 0.14;
                        let rem = (p.duration_s - elapsed).max(0.0);
                        if rem < tail {
                            (rem / tail).clamp(0.0, 1.0)
                        } else {
                            1.0
                        }
                    };
                    fin * fout
                };
                let sz = p.size_px * pop;
                let half = sz * 0.5;
                let base_y = p.y - sz * 0.42 + bob;

                if p.is_allin && p.art_paths.len() == 2 {
                    let clash_t = (elapsed / 0.22).clamp(0.0, 1.0);
                    let slide = (1.0 - clash_t).powi(2) * 34.0;
                    root = root
                        .child(
                            div()
                                .absolute()
                                .left(px(p.x - half - slide))
                                .top(px(base_y - half - slide))
                                .w(px(sz))
                                .h(px(sz))
                                .opacity(fade)
                                .child(
                                    img(p.art_paths[0].clone())
                                        .size_full()
                                        .object_fit(ObjectFit::Contain),
                                ),
                        )
                        .child(
                            div()
                                .absolute()
                                .left(px(p.x - half + slide))
                                .top(px(base_y - half + slide))
                                .w(px(sz))
                                .h(px(sz))
                                .opacity(fade)
                                .child(
                                    img(p.art_paths[1].clone())
                                        .size_full()
                                        .object_fit(ObjectFit::Contain),
                                ),
                        );
                } else if let Some(art) = p.art_paths.first() {
                    root = root.child(
                        div()
                            .absolute()
                            .left(px(p.x - half))
                            .top(px(base_y - half))
                            .w(px(sz))
                            .h(px(sz))
                            .opacity(fade)
                            .child(img(art.clone()).size_full().object_fit(ObjectFit::Contain)),
                    );
                }
            }
        }

        // 3. Active Animated Emotes (plays multi-frame animated WebP/GIF natively!)
        for em in &emotes_for_disp {
            let elapsed_ms = em.created_at.elapsed().as_millis() as u64;
            let elapsed = elapsed_ms as f32 / 1000.0;
            let pop = pop_scale((elapsed / 0.28).clamp(0.0, 1.0));
            let bob = ((elapsed * TAU / 1.8).sin()) * 4.0;
            let fade = {
                let rem = (em.duration_s - elapsed).max(0.0);
                let fin = (elapsed / 0.14).clamp(0.0, 1.0);
                let fout = if rem < 0.4 {
                    (rem / 0.4).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                fin * fout
            };
            let animated = self.anims.get_or_load(&em.img_path);
            let is_baked_anim = animated.is_some();
            // League baked WebP sheets include 1.25x canvas padding around 256px art
            let sz = em.size_px * if is_baked_anim { 1.25 } else { pop };
            let half = sz * 0.5;

            let emote_img = if let Some(anim) = animated {
                if let Some(frame_img) = anim.frame_at(elapsed_ms, false) {
                    img(frame_img).size_full().object_fit(ObjectFit::Contain)
                } else {
                    img(em.img_path.clone()).size_full().object_fit(ObjectFit::Contain)
                }
            } else {
                img(em.img_path.clone()).size_full().object_fit(ObjectFit::Contain)
            };

            root = root.child(
                div()
                    .absolute()
                    .left(px(em.x - half))
                    .top(px(em.y - sz * 0.50 - half + if is_baked_anim { 0.0 } else { bob }))
                    .w(px(sz))
                    .h(px(sz))
                    .opacity(fade)
                    .child(emote_img),
            );
        }

        // 4. Floating Status Toast (bottom-right macOS frosted notification pill)
        if let Some(toast) = toast_snap {
            let elapsed_ms = toast.created_at.elapsed().as_millis() as f32;
            let dur_ms = toast.duration_ms as f32;
            let fin = (elapsed_ms / 180.0).clamp(0.0, 1.0);
            let fout = ((dur_ms - elapsed_ms) / 260.0).clamp(0.0, 1.0);
            let alpha = fin * fout;
            let slide_y = (1.0 - fin) * 16.0;
            let logo = resolve_ping_texture(&assets_dir, "generic_ping");

            root = root.child(
                div()
                    .absolute()
                    .right(px(26.0))
                    .bottom(px(56.0 - slide_y))
                    .min_w(px(230.0))
                    .max_w(px(360.0))
                    .px(px(14.0))
                    .py(px(10.0))
                    .rounded(px(12.0))
                    .bg(rgba(0x1C1C20E6))
                    .border_1()
                    .border_color(rgba_with_alpha(toast.accent_rgb, 0.72))
                    .opacity(alpha)
                    .flex()
                    .items_center()
                    .gap(px(11.0))
                    .child(
                        div()
                            .w(px(4.0))
                            .h(px(30.0))
                            .rounded(px(999.0))
                            .bg(rgb(toast.accent_rgb)),
                    )
                    .child(
                        img(logo)
                            .w(px(26.0))
                            .h(px(26.0))
                            .object_fit(ObjectFit::Contain),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                    .text_color(rgb(0xF5F5F7))
                                    .child(toast.title),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(0xAEAEB2))
                                    .child(toast.body),
                            ),
                    ),
            );
        }

        // 5. Active Wheel & Nested Level-2 Sub-Wheel (top-most layer)
        for (def, center, hovered, is_sub, dimmed) in wheel_layers {
            let (sc, al) = if dimmed {
                (1.0, 1.0)
            } else {
                (0.86 + 0.14 * ease_out, ease_out)
            };
            let el = self.render_wheel_layer(
                &def,
                center,
                hovered,
                is_sub,
                dimmed,
                colorblind,
                show_labels,
                sc,
                al,
                &assets_dir,
                &custom_pings,
                &custom_sprays,
                &custom_emotes,
            );
            root = root.child(el);
        }

        root
    }
}
