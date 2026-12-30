use std::f32::consts::TAU;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use gpui_kit::{
    canvas, div, img, point, prelude::*, px, rgb, rgba, Context, ObjectFit, Path as GpuiPath,
    PathBuilder, Pixels, Point, Window,
};
use lolping_core::catalog::builtin_spray_by_id;
use lolping_core::config::CustomSprayItem;
use lolping_core::paths::AppPaths;
use lolping_core::wheel::{SlotAction, WheelDef};
use lolping_win_hook::DisplayInfo;

use crate::anim_gfx::AnimGfxCache;
use crate::state::{
    resolve_ping_texture, resolve_slot_icon, resolve_spray_anim_image,
    slot_display_name_with_customs, ActiveEmote, ActivePing, ActiveToast, AppState,
    SPRAY_POP_ANIM_MS,
};
use crate::wheel_gfx::WheelGfxCache;

struct WheelLayerRender {
    def: WheelDef,
    center: (f64, f64),
    hovered: Option<usize>,
    is_sub: bool,
    dimmed: bool,
}

/// Evaluated transform parameters for the 6 clean custom emote effects (`v0..v5`, matching `main` 36f8830).
struct EmoteFxPose {
    offset_x: f32,
    offset_y: f32,
    scale_x: f32,
    scale_y: f32,
    rotate_deg: f32,
    opacity: f32,
    /// Optional halo circle behind the emote `(rgb, radius_ratio, alpha)`.
    halo: Option<(u32, f32, f32)>,
}

fn eval_emote_fx(fx: u8, elapsed: f32, dur: f32, size: f32) -> EmoteFxPose {
    let rem = (dur - elapsed).max(0.0);
    let plain_out = |out_dur: f32| -> (f32, f32) {
        if rem < out_dur {
            let u = 1.0 - (rem / out_dur).clamp(0.0, 1.0);
            (1.0 - 0.15 * u, 1.0 - u)
        } else {
            (1.0, 1.0)
        }
    };

    match fx {
        // v1: spins in (-220deg -> +14deg -> 0) and gently sways (±2.5deg)
        1 => {
            let (rot, sc, alpha_in) = if elapsed < 0.55 {
                let u = (elapsed / 0.55).clamp(0.0, 1.0);
                if u < 0.70 {
                    let t = u / 0.70;
                    let ease = 1.0 - (1.0 - t).powi(3);
                    (-220.0 + 234.0 * ease, 0.2 + 0.86 * ease, ease)
                } else {
                    let t = (u - 0.70) / 0.30;
                    (14.0 * (1.0 - t), 1.06 - 0.06 * t, 1.0)
                }
            } else {
                let sway = (((elapsed - 0.55) * TAU / 2.2).sin()) * 2.5;
                (sway, 1.0, 1.0)
            };
            let (sc_out, a_out) = plain_out(0.35);
            EmoteFxPose {
                offset_x: 0.0,
                offset_y: 0.0,
                scale_x: sc * sc_out,
                scale_y: sc * sc_out,
                rotate_deg: rot,
                opacity: alpha_in * a_out,
                halo: None,
            }
        }
        // v2: drops in from above, bounces twice with squash/stretch, mini-bounces, then hops away
        2 => {
            let mut dy = 0.0f32;
            let mut sx = 1.0f32;
            let mut sy = 1.0f32;
            let mut alpha = 1.0f32;

            if elapsed < 0.60 {
                let u = (elapsed / 0.60).clamp(0.0, 1.0);
                if u < 0.40 {
                    let t = u / 0.40;
                    let e = t * t;
                    dy = -size * 1.2 * (1.0 - e);
                    sy = 1.15 - 0.15 * e;
                    alpha = (t * 2.0).min(1.0);
                } else if u < 0.55 {
                    let t = (u - 0.40) / 0.15;
                    dy = -size * 0.24 * (t * std::f32::consts::PI * 0.5).sin();
                } else if u < 0.70 {
                    let t = (u - 0.55) / 0.15;
                    dy = -size * 0.24 * (1.0 - t);
                    sx = 1.0 + 0.08 * t;
                    sy = 1.0 - 0.08 * t;
                } else if u < 0.84 {
                    let t = (u - 0.70) / 0.14;
                    dy = -size * 0.07 * (t * std::f32::consts::PI).sin();
                    sx = 1.08 - 0.08 * t;
                    sy = 0.92 + 0.08 * t;
                }
            } else if rem < 0.40 {
                let u = 1.0 - (rem / 0.40).clamp(0.0, 1.0);
                if u < 0.25 {
                    let t = u / 0.25;
                    dy = size * 0.09 * t;
                    sx = 1.0 + 0.06 * t;
                    sy = 1.0 - 0.07 * t;
                } else {
                    let t = (u - 0.25) / 0.75;
                    dy = size * 0.09 * (1.0 - t) - size * 1.0 * (t * t);
                    alpha = 1.0 - t;
                }
            } else {
                let phase = ((elapsed - 0.60) * TAU / 1.9).sin().max(0.0);
                dy = -7.0 * phase;
            }
            EmoteFxPose {
                offset_x: 0.0,
                offset_y: dy,
                scale_x: sx,
                scale_y: sy,
                rotate_deg: 0.0,
                opacity: alpha,
                halo: None,
            }
        }
        // v3: snaps into focus out of a bright overscaled flash, then breathes; expands out on exit
        3 => {
            let (sc, alpha, flash_a) = if elapsed < 0.32 {
                let u = (elapsed / 0.32).clamp(0.0, 1.0);
                let ease = 1.0 - (1.0 - u).powi(3);
                (1.55 - 0.55 * ease, (u / 0.55).min(1.0), (1.0 - u) * 0.55)
            } else if rem < 0.30 {
                let u = 1.0 - (rem / 0.30).clamp(0.0, 1.0);
                (1.0 + 0.30 * u, 1.0 - u, 0.25 * (1.0 - u))
            } else {
                let breathe = 1.0 + 0.04 * (0.5 + 0.5 * ((elapsed - 0.32) * TAU / 2.4).sin());
                (breathe, 1.0, 0.16)
            };
            EmoteFxPose {
                offset_x: 0.0,
                offset_y: 0.0,
                scale_x: sc,
                scale_y: sc,
                rotate_deg: 0.0,
                opacity: alpha,
                halo: Some((0xFFFFFF, 0.56, flash_a)),
            }
        }
        // v4: swings in from an anchor above the art (80deg -> -17deg -> 9deg -> 0), then pendulum sways
        4 => {
            let (rot, alpha_in) = if elapsed < 0.75 {
                let u = (elapsed / 0.75).clamp(0.0, 1.0);
                let a = (u / 0.22).min(1.0);
                let deg = if u < 0.55 {
                    let t = u / 0.55;
                    80.0 - 97.0 * (1.0 - (1.0 - t).powi(2))
                } else if u < 0.78 {
                    let t = (u - 0.55) / 0.23;
                    -17.0 + 26.0 * t
                } else {
                    let t = (u - 0.78) / 0.22;
                    9.0 * (1.0 - t)
                };
                (deg, a)
            } else {
                ((((elapsed - 0.75) * TAU / 2.1).sin()) * 3.0, 1.0)
            };
            let (sc_out, a_out) = plain_out(0.35);
            // Offset slightly around a top anchor (`pivot_r = 0.7 * size`) so it swings like a pendulum
            let rad = rot.to_radians();
            let pivot_r = size * 0.55;
            let ox = -pivot_r * rad.sin();
            let oy = pivot_r * (rad.cos() - 1.0);
            EmoteFxPose {
                offset_x: ox,
                offset_y: oy,
                scale_x: sc_out,
                scale_y: sc_out,
                rotate_deg: rot,
                opacity: alpha_in * a_out,
                halo: None,
            }
        }
        // v5: lands soft, then double-beats like a heart with a warm golden glow
        5 => {
            let (sc, alpha_in, glow_a) = if elapsed < 0.30 {
                let u = (elapsed / 0.30).clamp(0.0, 1.0);
                let ease = 1.0 - (1.0 - u).powi(2);
                (0.3 + 0.7 * ease, ease, 0.22 * ease)
            } else {
                let cycle = ((elapsed - 0.30) % 1.2) / 1.2;
                let beat = if cycle < 0.10 {
                    1.0 + 0.10 * (cycle / 0.10)
                } else if cycle < 0.22 {
                    1.10 - 0.09 * ((cycle - 0.10) / 0.12)
                } else if cycle < 0.40 {
                    1.01 + 0.07 * ((cycle - 0.22) / 0.18)
                } else if cycle < 0.55 {
                    1.08 - 0.08 * ((cycle - 0.40) / 0.15)
                } else {
                    1.0
                };
                (beat, 1.0, 0.22 + (beat - 1.0) * 1.4)
            };
            let (sc_out, a_out) = plain_out(0.35);
            EmoteFxPose {
                offset_x: 0.0,
                offset_y: 0.0,
                scale_x: sc * sc_out,
                scale_y: sc * sc_out,
                rotate_deg: 0.0,
                opacity: alpha_in * a_out,
                halo: Some((0xFFE9A8, 0.54, glow_a * a_out)),
            }
        }
        // v0: plain pop + gentle bob + shrink-fade
        _ => {
            let pop = pop_scale((elapsed / 0.25).clamp(0.0, 1.0));
            let bob = ((elapsed * TAU / 1.4).sin()) * 4.0;
            let fin = (elapsed / 0.12).clamp(0.0, 1.0);
            let (sc_out, a_out) = plain_out(0.35);
            EmoteFxPose {
                offset_x: 0.0,
                offset_y: bob,
                scale_x: pop * sc_out,
                scale_y: pop * sc_out,
                rotate_deg: 0.0,
                opacity: fin * a_out,
                halo: None,
            }
        }
    }
}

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
        layer: &WheelLayerRender,
        colorblind: bool,
        show_labels: bool,
        open_scale: f32,
        open_alpha: f32,
        paths: &AppPaths,
        custom_pings: &[CustomSprayItem],
        custom_sprays: &[CustomSprayItem],
        custom_emotes: &[CustomSprayItem],
    ) -> impl IntoElement + use<> {
        let def = &layer.def;
        let center = layer.center;
        let hovered = layer.hovered;
        let is_sub = layer.is_sub;
        let dimmed = layer.dimmed;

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

        let base_tex = self
            .gfx
            .wheel_base(raw_size, def.dead_zone_ratio, n, is_val_style, dimmed);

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

        let hub_icon_path = resolve_ping_texture(&paths.assets_dir, "generic_ping");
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
                paths,
                custom_pings,
                custom_sprays,
                custom_emotes,
            );
            let is_emote = matches!(slot.action, SlotAction::Emote { .. });
            let is_sub_slot = matches!(slot.action, SlotAction::SubWheel { .. });

            let mut icon_wrap = div()
                .absolute()
                .left(px(cx_pos - icon_sz * 0.5))
                .top(px(
                    cy_pos - icon_sz * 0.5 - if show_labels { 7.0 * scale } else { 0.0 },
                ))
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
                    icon_wrap =
                        icon_wrap.child(img(path).size_full().object_fit(ObjectFit::Contain));
                }
            }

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
                                .text_color(if hot { rgb(0xFFFFFF) } else { rgb(0xE2E8F0) })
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

        if guard.has_active_animations(disp_id) || (self.last_open_sig.is_some() && open_t < 1.0) {
            window.request_animation_frame();
        }

        let now_ms = guard.now_ms();
        let mist_override = guard.config.spray.mist_color;
        let paths = guard.paths.clone();
        let custom_pings = guard.config.custom_pings.clone();
        let custom_sprays = guard.config.custom_sprays.clone();
        let custom_emotes = guard.config.custom_emotes.clone();
        let colorblind = guard.config.colorblind_pings;
        let show_labels = guard.config.show_wheel_labels;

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
        let wheel_layers: Vec<WheelLayerRender> = if let Some((nav_disp, nav)) = &guard.nav {
            if *nav_disp == disp_id {
                let top_depth = nav.layers.len().saturating_sub(1);
                nav.layers
                    .iter()
                    .enumerate()
                    .filter_map(|(depth_idx, layer)| {
                        guard.catalog.get(&layer.wheel_id).map(|def| WheelLayerRender {
                            def: def.clone(),
                            center: layer.center,
                            hovered: layer.hovered_slice,
                            is_sub: depth_idx > 0,
                            dimmed: depth_idx < top_depth,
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
                    Some(0) => None,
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
            let img_path = resolve_spray_anim_image(&paths, &spray.spray_id, &custom_sprays);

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
                                if let Some(cloud) =
                                    build_circle_path(c, sz * (0.28 + 0.46 * ease), None)
                                {
                                    window.paint_path(cloud, rgba_with_alpha(col, 0.28 * fade));
                                }
                                if t < 0.35 {
                                    let ft = 1.0 - (t / 0.35);
                                    if let Some(flash) =
                                        build_circle_path(c, sz * (0.18 + 0.26 * t), None)
                                    {
                                        window.paint_path(
                                            flash,
                                            rgba_with_alpha(0xECE8E1, 0.38 * ft),
                                        );
                                    }
                                }
                                for k in 0..12u64 {
                                    let hash = (seed.wrapping_mul(2654435761)
                                        ^ k.wrapping_mul(40503))
                                        & 0xFFFF;
                                    let ang =
                                        (k as f32 / 12.0) * TAU + ((hash % 37) as f32 * 0.015);
                                    let dist_mul = 0.38 + ((hash >> 5) % 40) as f32 * 0.011;
                                    let dist = sz * dist_mul * ease;
                                    let dot_r =
                                        (3.5 + ((hash >> 11) % 5) as f32) * (1.0 - 0.55 * t);
                                    let dc = point(
                                        c.x + px(dist * ang.cos()),
                                        c.y + px(dist * ang.sin()),
                                    );
                                    if let Some(dot) = build_circle_path(dc, dot_r, None) {
                                        let dot_col = if k % 3 == 0 { 0xECE8E1 } else { col };
                                        window
                                            .paint_path(dot, rgba_with_alpha(dot_col, 0.72 * fade));
                                    }
                                }
                            }
                        },
                    )
                    .size_full(),
                ),
            );
        }

        // 2. Active Animated Pings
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
                                        if let Some(ring) = build_circle_path(c, r, Some(px(2.6))) {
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

        // 3. Active Animated Emotes (baked WebP/GIF + 6 clean custom emoteFx variants v0..v5)
        let mut emote_halos: Vec<(f32, f32, f32, u32, f32)> = Vec::new();
        for em in &emotes_for_disp {
            let elapsed_ms = em.created_at.elapsed().as_millis() as u64;
            let elapsed = elapsed_ms as f32 / 1000.0;
            let animated = self.anims.get_or_load(&em.img_path);
            let is_baked_anim = animated.is_some();

            if let Some(anim) = animated {
                let rem = (em.duration_s - elapsed).max(0.0);
                let fin = (elapsed / 0.14).clamp(0.0, 1.0);
                let fout = if rem < 0.4 {
                    (rem / 0.4).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                let sz = em.size_px * 1.25;
                let half = sz * 0.5;
                let emote_img = if let Some(frame_img) = anim.frame_at(elapsed_ms, false) {
                    img(frame_img).size_full().object_fit(ObjectFit::Contain)
                } else {
                    img(em.img_path.clone())
                        .size_full()
                        .object_fit(ObjectFit::Contain)
                };
                root = root.child(
                    div()
                        .absolute()
                        .left(px(em.x - half))
                        .top(px(em.y - sz * 0.50 - half))
                        .w(px(sz))
                        .h(px(sz))
                        .opacity((fin * fout).clamp(0.0, 1.0))
                        .child(emote_img),
                );
            } else {
                let pose = eval_emote_fx(em.fx, elapsed, em.duration_s, em.size_px);
                let needs_rot = !is_baked_anim && pose.rotate_deg.abs() > 0.5;
                let pad_mul = if needs_rot { 1.42 } else { 1.0 };
                let w = em.size_px * pose.scale_x * pad_mul;
                let h = em.size_px * pose.scale_y * pad_mul;
                let cx_pt = em.x + pose.offset_x;
                let cy_pt = em.y - em.size_px * 0.50 + pose.offset_y;

                if let Some((col, r_mul, a)) = pose.halo
                    && a > 0.01
                {
                    emote_halos.push((cx_pt, cy_pt, em.size_px * r_mul * pose.scale_x, col, a));
                }

                let emote_img = if needs_rot {
                    if let Some(rot_img) = self.anims.rotated_static(&em.img_path, pose.rotate_deg)
                    {
                        img(rot_img).size_full().object_fit(ObjectFit::Contain)
                    } else {
                        img(em.img_path.clone())
                            .size_full()
                            .object_fit(ObjectFit::Contain)
                    }
                } else {
                    img(em.img_path.clone())
                        .size_full()
                        .object_fit(ObjectFit::Contain)
                };

                root = root.child(
                    div()
                        .absolute()
                        .left(px(cx_pt - w * 0.5))
                        .top(px(cy_pt - h * 0.5))
                        .w(px(w))
                        .h(px(h))
                        .opacity(pose.opacity.clamp(0.0, 1.0))
                        .child(emote_img),
                );
            }
        }

        if !emote_halos.is_empty() {
            root = root.child(
                div().absolute().inset_0().child(
                    canvas(
                        |_, _, _| (),
                        move |bounds, _, window, _| {
                            for &(x, y, r, col, a) in &emote_halos {
                                let c = point(bounds.origin.x + px(x), bounds.origin.y + px(y));
                                if let Some(circle) = build_circle_path(c, r, None) {
                                    window.paint_path(circle, rgba_with_alpha(col, a));
                                }
                            }
                        },
                    )
                    .size_full(),
                ),
            );
        }

        // 4. Floating Status Toast
        if let Some(toast) = toast_snap {
            let elapsed_ms = toast.created_at.elapsed().as_millis() as f32;
            let dur_ms = toast.duration_ms as f32;
            let fin = (elapsed_ms / 180.0).clamp(0.0, 1.0);
            let fout = ((dur_ms - elapsed_ms) / 260.0).clamp(0.0, 1.0);
            let alpha = fin * fout;
            let slide_y = (1.0 - fin) * 16.0;
            let logo = resolve_ping_texture(&paths.assets_dir, "generic_ping");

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

        // 5. Active Wheel & Nested Level-2 Sub-Wheel
        for layer in &wheel_layers {
            let (sc, al) = if layer.dimmed {
                (1.0, 1.0)
            } else {
                (0.86 + 0.14 * ease_out, ease_out)
            };
            let el = self.render_wheel_layer(
                layer,
                colorblind,
                show_labels,
                sc,
                al,
                &paths,
                &custom_pings,
                &custom_sprays,
                &custom_emotes,
            );
            root = root.child(el);
        }

        root
    }
}
