use std::f32::consts::TAU;
use std::sync::{Arc, Mutex};

use gpui_kit::{
    canvas, div, img, point, prelude::*, px, rgb, rgba, Context, ObjectFit, Path, PathBuilder,
    Pixels, Point, Window,
};
use lolping_core::wheel::{SlotAction, WheelDef};
use lolping_win_hook::DisplayInfo;

use crate::state::{
    resolve_slot_icon, resolve_spray_image, slot_display_name, AppState, SPRAY_POP_ANIM_MS,
};

fn build_circle_path(
    center: Point<Pixels>,
    radius: f32,
    stroke_width: Option<Pixels>,
) -> Option<Path> {
    let mut b = match stroke_width {
        Some(w) => PathBuilder::stroke(w),
        None => PathBuilder::fill(),
    };
    let steps = 56usize;
    for i in 0..steps {
        let a = (i as f32 / steps as f32) * TAU;
        let p = point(center.x + px(radius * a.cos()), center.y + px(radius * a.sin()));
        if i == 0 {
            b.move_to(p);
        } else {
            b.line_to(p);
        }
    }
    b.close();
    b.build().ok()
}

/// Builds a radial annulus wedge between `r_inner` and `r_outer` from `a0` to `a1` (radians, screen coords).
fn build_wedge_path(
    center: Point<Pixels>,
    r_inner: f32,
    r_outer: f32,
    a0: f32,
    a1: f32,
) -> Option<Path> {
    let mut b = PathBuilder::fill();
    let arc_steps = 16usize;
    for i in 0..=arc_steps {
        let t = i as f32 / arc_steps as f32;
        let a = a0 + (a1 - a0) * t;
        let p = point(
            center.x + px(r_outer * a.cos()),
            center.y + px(r_outer * a.sin()),
        );
        if i == 0 {
            b.move_to(p);
        } else {
            b.line_to(p);
        }
    }
    for i in (0..=arc_steps).rev() {
        let t = i as f32 / arc_steps as f32;
        let a = a0 + (a1 - a0) * t;
        let p = point(
            center.x + px(r_inner * a.cos()),
            center.y + px(r_inner * a.sin()),
        );
        b.line_to(p);
    }
    b.close();
    b.build().ok()
}

fn build_line_path(a: Point<Pixels>, b_pt: Point<Pixels>, width: Pixels) -> Option<Path> {
    let mut b = PathBuilder::stroke(width);
    b.move_to(a);
    b.line_to(b_pt);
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

pub struct OverlayView {
    pub display: DisplayInfo,
    pub shared: Arc<Mutex<AppState>>,
}

impl OverlayView {
    fn render_wheel_layer(
        &self,
        def: &WheelDef,
        center: (f64, f64),
        hovered: Option<usize>,
        cursor: (f64, f64),
        is_sub: bool,
        dimmed: bool,
        colorblind: bool,
        state: &AppState,
    ) -> impl IntoElement {
        let inner_r = def.dead_zone_px();
        let outer_r = def.outer_radius_px();
        let pad = 28.0f32;
        let box_r = outer_r + pad;
        let box_size = box_r * 2.0;
        let n = def.slots.len().max(1);
        let slice_rad = TAU / (n as f32);

        let accent_rgb = if is_sub { 0xA855F7 } else { 0xC8AA6E };
        let alpha_mul = if dimmed { 0.38 } else { 1.0 };

        // Determine slice accent colors for GPU wedge highlights
        let slice_colors: Vec<u32> = def
            .slots
            .iter()
            .map(|s| {
                s.accent_color.unwrap_or_else(|| match &s.action {
                    SlotAction::Ping { ping_id } => lolping_core::catalog::ping_by_id(ping_id)
                        .map(|p| p.look(colorblind).color)
                        .unwrap_or(0x2E8BFF),
                    SlotAction::SubWheel { .. } => 0xA855F7,
                    SlotAction::Spray { .. } => 0xF2C518,
                    SlotAction::Emote { .. } => 0x64D2FF,
                    SlotAction::Command { .. } => 0xFF3B55,
                    SlotAction::Empty => 0x64748B,
                })
            })
            .collect();

        let rel_cursor = ((cursor.0 - center.0) as f32, (cursor.1 - center.1) as f32);
        let show_ray = !dimmed && (rel_cursor.0.hypot(rel_cursor.1) > inner_r * 0.55);

        let hovered_for_canvas = if dimmed { None } else { hovered };

        // GPU vector canvas: radial wedges, dividers, gold/purple rings, pointer ray
        let wheel_canvas = canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                let c = bounds.center();
                // Base dark teal / midnight annulus disc
                if let Some(bg_ring) = build_circle_path(c, outer_r, None) {
                    let base_hex = if is_sub { 0x161224 } else { 0x091620 };
                    window.paint_path(bg_ring, rgba_with_alpha(base_hex, 0.78 * alpha_mul));
                }

                // Draw each sector wedge + subtle hover highlight
                for i in 0..n {
                    let a_center = -std::f32::consts::FRAC_PI_2 + slice_rad * (i as f32);
                    let a0 = a_center - slice_rad * 0.5;
                    let a1 = a_center + slice_rad * 0.5;
                    let is_hot = hovered_for_canvas == Some(i);
                    let wedge_r = if is_hot { outer_r + 12.0 } else { outer_r };
                    if let Some(wedge) = build_wedge_path(c, inner_r, wedge_r, a0, a1) {
                        if is_hot {
                            window.paint_path(
                                wedge,
                                rgba_with_alpha(slice_colors[i], 0.42 * alpha_mul),
                            );
                        } else if i % 2 == 0 {
                            window.paint_path(wedge, rgba_with_alpha(0xFFFFFF, 0.04 * alpha_mul));
                        }
                    }

                    // Divider ray
                    let p0 = point(c.x + px(inner_r * a0.cos()), c.y + px(inner_r * a0.sin()));
                    let p1 = point(c.x + px(outer_r * a0.cos()), c.y + px(outer_r * a0.sin()));
                    if let Some(div_line) = build_line_path(p0, p1, px(1.2)) {
                        window.paint_path(div_line, rgba_with_alpha(accent_rgb, 0.42 * alpha_mul));
                    }
                }

                // Outer rim stroke
                if let Some(outer_stroke) = build_circle_path(c, outer_r, Some(px(2.0))) {
                    window.paint_path(outer_stroke, rgba_with_alpha(accent_rgb, 0.75 * alpha_mul));
                }

                // Center dead-zone disc & accent ring
                if let Some(hub_fill) = build_circle_path(c, inner_r, None) {
                    let hub_hex = if is_sub { 0x1D1730 } else { 0x0B1E29 };
                    window.paint_path(hub_fill, rgba_with_alpha(hub_hex, 0.90 * alpha_mul));
                }
                if let Some(hub_ring) = build_circle_path(c, inner_r, Some(px(2.8))) {
                    window.paint_path(hub_ring, rgba_with_alpha(accent_rgb, 0.95 * alpha_mul));
                }

                // Directional cursor indicator ray
                if show_ray {
                    let dist = rel_cursor.0.hypot(rel_cursor.1).min(outer_r);
                    let ang = rel_cursor.1.atan2(rel_cursor.0);
                    let p0 = point(
                        c.x + px((inner_r - 4.0) * ang.cos()),
                        c.y + px((inner_r - 4.0) * ang.sin()),
                    );
                    let p1 = point(c.x + px(dist * ang.cos()), c.y + px(dist * ang.sin()));
                    let ray_col = hovered_for_canvas
                        .and_then(|i| slice_colors.get(i).copied())
                        .unwrap_or(accent_rgb);
                    if let Some(ray) = build_line_path(p0, p1, px(2.5)) {
                        window.paint_path(ray, rgba_with_alpha(ray_col, 0.90));
                    }
                }
            },
        )
        .size_full();

        // Center hub label (hovered slot name or wheel title)
        let center_title = hovered
            .filter(|_| !dimmed)
            .and_then(|i| def.slots.get(i))
            .map(|s| slot_display_name(&s.action, s.label.as_deref()))
            .unwrap_or_else(|| def.name.clone());

        let mut container = div()
            .absolute()
            .left(px(center.0 as f32 - box_r))
            .top(px(center.1 as f32 - box_r))
            .w(px(box_size))
            .h(px(box_size))
            .child(wheel_canvas)
            .child(
                div()
                    .absolute()
                    .left(px(box_r - inner_r + 8.0))
                    .top(px(box_r - 22.0))
                    .w(px((inner_r - 8.0) * 2.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .text_sm()
                            .text_color(if is_sub {
                                rgb(0xE9D5FF)
                            } else {
                                rgb(0xF0E6D2)
                            })
                            .child(center_title),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgba(0x94A3B8CC))
                            .child(if is_sub { "松手触发 · 中心取消" } else { "松手触发" }),
                    ),
            );

        // Render real PNG icons + crisp labels inside each wedge
        let icon_ring_r = (inner_r + outer_r) * 0.5;
        for (i, slot) in def.slots.iter().enumerate() {
            let ang = -std::f32::consts::FRAC_PI_2 + slice_rad * (i as f32);
            let cx_pos = box_r + icon_ring_r * ang.cos();
            let cy_pos = box_r + icon_ring_r * ang.sin();
            let hot = !dimmed && hovered == Some(i);
            let icon_sz = if hot { 52.0 } else { 42.0 };
            let icon_path = resolve_slot_icon(
                &slot.action,
                colorblind,
                &state.assets_dir,
                &state.config.custom_sprays,
            );
            let is_sub_slot = matches!(slot.action, SlotAction::SubWheel { .. });
            let label = slot_display_name(&slot.action, slot.label.as_deref());

            let mut slot_el = div()
                .absolute()
                .left(px(cx_pos - 36.0))
                .top(px(cy_pos - 34.0))
                .w(px(72.0))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(2.0))
                .opacity(if dimmed {
                    0.35
                } else if hot {
                    1.0
                } else {
                    0.82
                });

            if let Some(path) = icon_path {
                slot_el = slot_el.child(
                    img(path)
                        .w(px(icon_sz))
                        .h(px(icon_sz))
                        .object_fit(ObjectFit::Contain),
                );
            }

            slot_el = slot_el.child(
                div()
                    .text_xs()
                    .text_color(if hot {
                        rgb(0xFFFFFF)
                    } else if is_sub_slot {
                        rgb(0xD8B4FE)
                    } else {
                        rgb(0xCBD5E1)
                    })
                    .child(label),
            );

            container = container.child(slot_el);
        }

        container
    }
}

impl Render for OverlayView {
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let guard = self.shared.lock().unwrap();
        let disp_id = self.display.index;

        // Demand-driven VSync: only request next animation frame while animations/wheel are active (0% idle GPU!)
        if guard.has_active_animations(disp_id) {
            window.request_animation_frame();
        }

        let now_ms = guard.now_ms();
        let mut root = div().size_full().bg(rgba(0x00000000)).relative();

        // 1. Persistent Multi-Sprays (bottom-most overlay layer)
        for spray in guard.sprays.items().iter().filter(|s| s.display_id == disp_id) {
            let age_ms = now_ms.saturating_sub(spray.created_ms);
            let scale = if age_ms < SPRAY_POP_ANIM_MS {
                let t = (age_ms as f32) / (SPRAY_POP_ANIM_MS as f32);
                // Crisp splatter impact pop: 1.38 -> 0.96 -> 1.0
                if t < 0.65 {
                    1.38 - 0.42 * (t / 0.65)
                } else {
                    0.96 + 0.04 * ((t - 0.65) / 0.35)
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
            let img_path =
                resolve_spray_image(&guard.assets_dir, &spray.spray_id, &guard.config.custom_sprays);

            root = root.child(
                div()
                    .absolute()
                    .left(px(spray.x - half))
                    .top(px(spray.y - half))
                    .w(px(sz))
                    .h(px(sz))
                    .opacity((spray.opacity * fade).clamp(0.0, 1.0))
                    .child(img(img_path).size_full().object_fit(ObjectFit::Contain)),
            );
        }

        // 2. Active Animated Pings (GPU shockwave rings + overshoot pop + bob + All-In dual clash)
        let pings_for_disp: Vec<_> = guard
            .active_pings
            .iter()
            .filter(|p| p.display_id == disp_id)
            .cloned()
            .collect();

        if !pings_for_disp.is_empty() {
            let rings_data: Vec<(f32, f32, u32, f32, f32, f32)> = pings_for_disp
                .iter()
                .map(|p| {
                    let elapsed = p.created_at.elapsed().as_secs_f32();
                    (p.x, p.y, p.color, p.size_px, elapsed, p.duration_s)
                })
                .collect();

            // Paint all ping shockwave rings + ground glow ellipses on one GPU canvas pass
            root = root.child(
                div()
                    .absolute()
                    .inset_0()
                    .child(
                        canvas(
                            |_, _, _| (),
                            move |bounds, _, window, _| {
                                for &(x, y, col, size_px, elapsed, dur) in &rings_data {
                                    let c = point(bounds.origin.x + px(x), bounds.origin.y + px(y));
                                    let fade_out = {
                                        let tail = dur * 0.14;
                                        let rem = (dur - elapsed).max(0.0);
                                        if rem < tail { (rem / tail).clamp(0.0, 1.0) } else { 1.0 }
                                    };
                                    // Soft ground glow disc
                                    if let Some(glow) = build_circle_path(c, size_px * 0.34, None) {
                                        window.paint_path(glow, rgba_with_alpha(col, 0.22 * fade_out));
                                    }
                                    // 3 expanding shockwave rings at 0.0s, 0.22s, 1.40s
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

            // Paint ping art icons on top of rings
            for p in &pings_for_disp {
                let elapsed = p.created_at.elapsed().as_secs_f32();
                let pop = pop_scale((elapsed / 0.28).clamp(0.0, 1.0));
                let bob = ((elapsed * TAU / 1.6).sin()) * 5.0;
                let fade = {
                    let tail = p.duration_s * 0.14;
                    let rem = (p.duration_s - elapsed).max(0.0);
                    let fin = (elapsed / 0.12).clamp(0.0, 1.0);
                    let fout = if rem < tail { (rem / tail).clamp(0.0, 1.0) } else { 1.0 };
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
                                .child(img(p.art_paths[0].clone()).size_full().object_fit(ObjectFit::Contain)),
                        )
                        .child(
                            div()
                                .absolute()
                                .left(px(p.x - half + slide))
                                .top(px(base_y - half + slide))
                                .w(px(sz))
                                .h(px(sz))
                                .opacity(fade)
                                .child(img(p.art_paths[1].clone()).size_full().object_fit(ObjectFit::Contain)),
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

        // 3. Active Animated Emotes
        for em in guard.active_emotes.iter().filter(|e| e.display_id == disp_id) {
            let elapsed = em.created_at.elapsed().as_secs_f32();
            let pop = pop_scale((elapsed / 0.28).clamp(0.0, 1.0));
            let bob = ((elapsed * TAU / 1.8).sin()) * 4.0;
            let fade = {
                let rem = (em.duration_s - elapsed).max(0.0);
                let fin = (elapsed / 0.14).clamp(0.0, 1.0);
                let fout = if rem < 0.4 { (rem / 0.4).clamp(0.0, 1.0) } else { 1.0 };
                fin * fout
            };
            let sz = em.size_px * pop;
            let half = sz * 0.5;
            root = root.child(
                div()
                    .absolute()
                    .left(px(em.x - half))
                    .top(px(em.y - sz * 0.55 - half + bob))
                    .w(px(sz))
                    .h(px(sz))
                    .opacity(fade)
                    .child(img(em.img_path.clone()).size_full().object_fit(ObjectFit::Contain)),
            );
        }

        // 4. Active Wheel & Nested Level-2 Sub-Wheel (top-most layer)
        if let Some((nav_disp, nav)) = &guard.nav {
            if *nav_disp == disp_id {
                let top_depth = nav.layers.len().saturating_sub(1);
                for (depth_idx, layer) in nav.layers.iter().enumerate() {
                    if let Some(def) = guard.catalog.get(&layer.wheel_id) {
                        let el = self.render_wheel_layer(
                            def,
                            layer.center,
                            layer.hovered_slice,
                            guard.last_cursor,
                            depth_idx > 0,
                            depth_idx < top_depth,
                            guard.config.colorblind_pings,
                            &guard,
                        );
                        root = root.child(el);
                    }
                }
            }
        }

        root
    }
}
