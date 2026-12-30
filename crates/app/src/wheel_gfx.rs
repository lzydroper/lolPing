use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::sync::Arc;

use gpui_kit::RenderImage;
use image::{Frame, Rgba, RgbaImage};
use smallvec::SmallVec;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct BaseKey {
    size_px: u32,
    dead_zone_milli: u32,
    slots: usize,
    is_valorant_style: bool,
    dimmed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct WedgeKey {
    size_px: u32,
    dead_zone_milli: u32,
    slots: usize,
    slice_idx: usize,
    tint_rgb: u32,
}

/// Caches procedural anti-aliased wheel base & hover wedge textures (straight-BGRA `RenderImage`).
#[derive(Default)]
pub struct WheelGfxCache {
    bases: HashMap<BaseKey, Arc<RenderImage>>,
    wedges: HashMap<WedgeKey, Arc<RenderImage>>,
}

impl WheelGfxCache {
    pub fn wheel_base(
        &mut self,
        size_px: f32,
        dead_zone_ratio: f32,
        slots: usize,
        is_valorant_style: bool,
        dimmed: bool,
    ) -> Arc<RenderImage> {
        let sz = (size_px.round() as u32).clamp(240, 760);
        let key = BaseKey {
            size_px: sz,
            dead_zone_milli: (dead_zone_ratio * 1000.0).round() as u32,
            slots: slots.max(1),
            is_valorant_style,
            dimmed,
        };
        if let Some(img) = self.bases.get(&key) {
            return Arc::clone(img);
        }
        let generated = Arc::new(render_wheel_base(
            sz,
            dead_zone_ratio,
            slots.max(1),
            is_valorant_style,
            dimmed,
        ));
        if self.bases.len() > 24 {
            self.bases.clear();
        }
        self.bases.insert(key, Arc::clone(&generated));
        generated
    }

    pub fn hover_wedge(
        &mut self,
        size_px: f32,
        dead_zone_ratio: f32,
        slots: usize,
        slice_idx: usize,
        tint_rgb: u32,
    ) -> Arc<RenderImage> {
        let sz = (size_px.round() as u32).clamp(240, 760);
        let key = WedgeKey {
            size_px: sz,
            dead_zone_milli: (dead_zone_ratio * 1000.0).round() as u32,
            slots: slots.max(1),
            slice_idx,
            tint_rgb: tint_rgb & 0x00FF_FFFF,
        };
        if let Some(img) = self.wedges.get(&key) {
            return Arc::clone(img);
        }
        let generated = Arc::new(render_hover_wedge(
            sz,
            dead_zone_ratio,
            slots.max(1),
            slice_idx,
            tint_rgb,
        ));
        if self.wedges.len() > 64 {
            self.wedges.clear();
        }
        self.wedges.insert(key, Arc::clone(&generated));
        generated
    }
}

#[inline]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t.clamp(0.0, 1.0)
}

#[inline]
fn lerp_rgb(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

#[inline]
fn hex_rgb(hex: u32) -> [f32; 3] {
    [
        ((hex >> 16) & 0xFF) as f32 / 255.0,
        ((hex >> 8) & 0xFF) as f32 / 255.0,
        (hex & 0xFF) as f32 / 255.0,
    ]
}

#[inline]
fn blend_over(dst: &mut [f32; 4], src_rgb: [f32; 3], src_a: f32) {
    let sa = src_a.clamp(0.0, 1.0);
    if sa <= 1e-4 {
        return;
    }
    let da = dst[3];
    let out_a = sa + da * (1.0 - sa);
    if out_a <= 1e-5 {
        return;
    }
    let inv = 1.0 / out_a;
    dst[0] = (src_rgb[0] * sa + dst[0] * da * (1.0 - sa)) * inv;
    dst[1] = (src_rgb[1] * sa + dst[1] * da * (1.0 - sa)) * inv;
    dst[2] = (src_rgb[2] * sa + dst[2] * da * (1.0 - sa)) * inv;
    dst[3] = out_a;
}

#[inline]
fn aa_fill(sdf: f32) -> f32 {
    (0.5 - sdf).clamp(0.0, 1.0)
}

#[inline]
fn aa_stroke(sdf: f32, width: f32) -> f32 {
    (0.5 - (sdf.abs() - width * 0.5)).clamp(0.0, 1.0)
}

#[inline]
fn wrap_pi(mut a: f32) -> f32 {
    while a > PI {
        a -= TAU;
    }
    while a < -PI {
        a += TAU;
    }
    a
}

fn has_cardinal_petal(slots: usize, slice_idx: usize) -> bool {
    match slots {
        8 => slice_idx % 2 == 0,
        4 => true,
        _ => false,
    }
}

#[inline]
fn sd_rounded_box(px: f32, py: f32, cx: f32, cy: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let qx = (px - cx).abs() - (hx - r);
    let qy = (py - cy).abs() - (hy - r);
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
}

fn render_wheel_base(
    size: u32,
    dead_zone_ratio: f32,
    slots: usize,
    is_valorant_style: bool,
    dimmed: bool,
) -> RenderImage {
    let mut img = RgbaImage::new(size, size);
    let half = size as f32 * 0.5;
    let scale = size as f32 / 600.0;

    let inner_r = half * dead_zone_ratio.clamp(0.1, 0.7);
    let outer_r = half * 0.627; // 188 / 300
    let ext_r = half * 0.96; // 288 / 300
    let slice_rad = TAU / slots as f32;
    let alpha_mul = if dimmed { 0.40 } else { 1.0 };

    // Primary wheel: crisp League metallic slate + teal core + gold bezel
    // Spray / Level-2 wheel: authentic VALORANT tactical palette (#0F1923 slate, #FF4655 crimson, #17E5B4 radianite teal)
    let ext_col = if is_valorant_style {
        hex_rgb(0xFF4655)
    } else {
        hex_rgb(0x5C6066)
    };
    let ring_in = if is_valorant_style {
        hex_rgb(0x0F1923)
    } else {
        hex_rgb(0x2A2D31)
    };
    let ring_out = if is_valorant_style {
        hex_rgb(0x1F2E3D)
    } else {
        hex_rgb(0x4A4E54)
    };
    let div_col = if is_valorant_style {
        hex_rgb(0xFF4655)
    } else {
        hex_rgb(0xA08A5C)
    };
    let core_hi = if is_valorant_style {
        hex_rgb(0x1B3642)
    } else {
        hex_rgb(0x2C5D60)
    };
    let core_lo = if is_valorant_style {
        hex_rgb(0x0D1620)
    } else {
        hex_rgb(0x11292C)
    };
    let bezel_outer = if is_valorant_style {
        hex_rgb(0xFF4655)
    } else {
        hex_rgb(0xC8AA6E)
    };
    let bezel_inner = if is_valorant_style {
        hex_rgb(0x17E5B4)
    } else {
        hex_rgb(0x8A7448)
    };
    let groove_col = hex_rgb(0x0B0E12);
    let mouse_col = if is_valorant_style {
        hex_rgb(0x9FB4C4)
    } else {
        hex_rgb(0x6C7A7C)
    };

    let mx = -26.0 * scale;
    let my = 40.0 * scale;
    let mw = 11.0 * scale;
    let mh = 16.0 * scale;
    let mcx = mx + mw * 0.5;
    let mcy = my + mh * 0.5;

    for y in 0..size {
        let dy = (y as f32 + 0.5) - half;
        for x in 0..size {
            let dx = (x as f32 + 0.5) - half;
            let r = dx.hypot(dy);
            if r > ext_r + 2.0 {
                continue;
            }

            let mut out = [0.0f32; 4];
            let ang = dy.atan2(dx);
            let raw_cw = (ang + FRAC_PI_2 + slice_rad * 0.5).rem_euclid(TAU);
            let slice_idx = ((raw_cw / slice_rad).floor() as usize) % slots;
            let slice_center = -FRAC_PI_2 + slice_idx as f32 * slice_rad;
            let d_ang = wrap_pi(ang - slice_center).abs();
            let boundary_ang = (slice_rad * 0.5 - d_ang).max(0.0);
            let dist_to_div_px = boundary_ang * r;

            // 1. Cardinal fading extension petals (`outer_r .. ext_r`)
            if r >= outer_r - 1.5 && r <= ext_r + 1.5 && has_cardinal_petal(slots, slice_idx) {
                let radial_mask = aa_fill(outer_r - r) * aa_fill(r - ext_r);
                let angular_mask = (dist_to_div_px + 0.5).clamp(0.0, 1.0);
                let t = ((r - outer_r) / (ext_r - outer_r)).clamp(0.0, 1.0);
                let fade = (1.0 - t).powf(1.25);
                let base_a = if is_valorant_style { 0.42 } else { 0.55 };
                blend_over(&mut out, ext_col, base_a * fade * radial_mask * angular_mask);
            }

            // 2. Main metallic annulus ring (`inner_r .. outer_r`)
            if r >= inner_r - 1.5 && r <= outer_r + 1.5 {
                let ring_mask = aa_fill(inner_r - r) * aa_fill(r - outer_r);
                if ring_mask > 0.0 {
                    let t = ((r - inner_r) / (outer_r - inner_r)).clamp(0.0, 1.0);
                    let col = lerp_rgb(ring_in, ring_out, t);
                    blend_over(&mut out, col, 0.92 * ring_mask);
                }

                let outer_edge = aa_stroke(r - outer_r, 1.4 * scale);
                if outer_edge > 0.0 {
                    let rim_a = if is_valorant_style { 0.55 } else { 0.32 };
                    blend_over(&mut out, bezel_outer, rim_a * outer_edge);
                }

                let div_w = (1.25 * scale).max(1.0);
                let div_cov = (0.5 - (dist_to_div_px - div_w * 0.5)).clamp(0.0, 1.0);
                if div_cov > 0.0 && ring_mask > 0.0 {
                    blend_over(&mut out, div_col, 0.46 * div_cov * ring_mask);
                }
            }

            // 3. Soft dark inner shadow groove
            let groove_cov = aa_stroke(r - (inner_r + 3.5 * scale), 6.0 * scale);
            if groove_cov > 0.0 {
                blend_over(&mut out, groove_col, 0.62 * groove_cov);
            }

            // 4. Center core
            let core_cov = aa_fill(r - inner_r);
            if core_cov > 0.0 {
                let gd = dx.hypot(dy + 10.0 * scale);
                let t = (gd / inner_r).clamp(0.0, 1.0);
                let col = lerp_rgb(core_hi, core_lo, t);
                blend_over(&mut out, col, 0.96 * core_cov);

                let inner_line = aa_stroke(r - (inner_r - 7.0 * scale), (1.1 * scale).max(0.9));
                if inner_line > 0.0 {
                    blend_over(&mut out, bezel_inner, 0.62 * inner_line);
                }

                if dx >= mx - 2.0 && dx <= mx + mw + 2.0 && dy >= my - 2.0 && dy <= my + mh + 2.0 {
                    let sd = sd_rounded_box(dx, dy, mcx, mcy, mw * 0.5, mh * 0.5, mw * 0.48);
                    let stroke = aa_stroke(sd, (1.35 * scale).max(1.0));
                    let fill_rmb = if dx >= mcx && dy <= my + 7.2 * scale {
                        aa_fill(sd)
                    } else {
                        0.0
                    };
                    let glyph_cov = stroke.max(fill_rmb);
                    if glyph_cov > 0.0 {
                        blend_over(&mut out, mouse_col, 0.65 * glyph_cov);
                    }
                }
            }

            // 5. Outer 3px bezel around center core
            let bezel_cov = aa_stroke(r - inner_r, (3.0 * scale).max(2.0));
            if bezel_cov > 0.0 {
                blend_over(&mut out, bezel_outer, 0.98 * bezel_cov);
            }

            out[3] *= alpha_mul;
            if out[3] > 1e-4 {
                let b = (out[2].clamp(0.0, 1.0) * 255.0).round() as u8;
                let g = (out[1].clamp(0.0, 1.0) * 255.0).round() as u8;
                let r_ch = (out[0].clamp(0.0, 1.0) * 255.0).round() as u8;
                let a = (out[3].clamp(0.0, 1.0) * 255.0).round() as u8;
                img.put_pixel(x, y, Rgba([b, g, r_ch, a]));
            }
        }
    }

    RenderImage::new(SmallVec::from_const([Frame::new(img)]))
}

fn render_hover_wedge(
    size: u32,
    dead_zone_ratio: f32,
    slots: usize,
    slice_idx: usize,
    tint_rgb: u32,
) -> RenderImage {
    let mut img = RgbaImage::new(size, size);
    let half = size as f32 * 0.5;
    let inner_r = half * dead_zone_ratio.clamp(0.1, 0.7);
    let outer_r = half * 0.627;
    let ext_r = half * 0.96;
    let reach = if has_cardinal_petal(slots, slice_idx) {
        ext_r
    } else {
        outer_r
    };
    let slice_rad = TAU / slots as f32;
    let slice_center = -FRAC_PI_2 + slice_idx as f32 * slice_rad;

    let tint = hex_rgb(tint_rgb);
    let c_inner = lerp_rgb(hex_rgb(0x8A8F96), tint, 0.22);
    let c_outer = lerp_rgb(hex_rgb(0xA4ACB5), tint, 0.28);

    for y in 0..size {
        let dy = (y as f32 + 0.5) - half;
        for x in 0..size {
            let dx = (x as f32 + 0.5) - half;
            let r = dx.hypot(dy);
            if r < inner_r - 1.5 || r > reach + 1.5 {
                continue;
            }
            let ang = dy.atan2(dx);
            let d_ang = wrap_pi(ang - slice_center).abs();
            let ang_sdf_px = (d_ang - slice_rad * 0.5) * r;
            let ang_mask = aa_fill(ang_sdf_px);
            if ang_mask <= 0.0 {
                continue;
            }
            let radial_mask = aa_fill(inner_r - r) * aa_fill(r - reach);
            let mask = ang_mask * radial_mask;
            if mask <= 0.0 {
                continue;
            }

            let (rgb, alpha_stop) = if r <= outer_r {
                let t = ((r - inner_r) / (outer_r - inner_r)).clamp(0.0, 1.0);
                (lerp_rgb(c_inner, c_outer, t), lerp(0.54, 0.64, t))
            } else {
                let t = ((r - outer_r) / (ext_r - outer_r)).clamp(0.0, 1.0);
                (c_outer, 0.64 * (1.0 - t).powf(1.2))
            };

            let a = (alpha_stop * mask).clamp(0.0, 1.0);
            if a > 1e-4 {
                let b = (rgb[2].clamp(0.0, 1.0) * 255.0).round() as u8;
                let g = (rgb[1].clamp(0.0, 1.0) * 255.0).round() as u8;
                let r_ch = (rgb[0].clamp(0.0, 1.0) * 255.0).round() as u8;
                let alpha = (a * 255.0).round() as u8;
                img.put_pixel(x, y, Rgba([b, g, r_ch, alpha]));
            }
        }
    }

    RenderImage::new(SmallVec::from_const([Frame::new(img)]))
}
