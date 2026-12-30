use std::collections::HashMap;
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_kit::RenderImage;
use image::codecs::gif::GifDecoder;
use image::codecs::webp::WebPDecoder;
use image::imageops::FilterType;
use image::{AnimationDecoder, Frame, Rgba, RgbaImage};
use smallvec::SmallVec;

pub struct AnimatedGraphic {
    pub frames: Vec<(Arc<RenderImage>, u32)>,
    pub total_ms: u32,
}

impl AnimatedGraphic {
    /// Returns the frame `RenderImage` corresponding to `elapsed_ms` (loops cleanly).
    pub fn frame_at(&self, elapsed_ms: u64, loop_playback: bool) -> Option<Arc<RenderImage>> {
        if self.frames.is_empty() {
            return None;
        }
        if self.total_ms == 0 {
            return Some(Arc::clone(&self.frames[0].0));
        }
        let mut t = if loop_playback {
            (elapsed_ms % self.total_ms as u64) as u32
        } else {
            (elapsed_ms.min(self.total_ms as u64)) as u32
        };
        for (img, delay) in &self.frames {
            if t < *delay {
                return Some(Arc::clone(img));
            }
            t = t.saturating_sub(*delay);
        }
        self.frames.last().map(|(img, _)| Arc::clone(img))
    }
}

/// Decodes and caches animated WebP (League emotes), animated GIF (VALORANT / custom sprays),
/// and bilinear-rotated custom emote sprites (`emoteFx` v1 spin-in / v4 pendulum swing).
#[derive(Default)]
pub struct AnimGfxCache {
    cache: HashMap<PathBuf, Option<Arc<AnimatedGraphic>>>,
    order: Vec<PathBuf>,
    static_sources: HashMap<PathBuf, Option<Arc<RgbaImage>>>,
    rotated_cache: HashMap<(PathBuf, i32), Arc<RenderImage>>,
    rotated_order: Vec<(PathBuf, i32)>,
}

const MAX_CACHED_ANIMS: usize = 16;
const MAX_CACHED_STATIC: usize = 16;
const MAX_CACHED_ROTATED: usize = 128;

impl AnimGfxCache {
    /// Returns `Some(anim)` if `path` is a multi-frame animated WebP or GIF, else `None`.
    pub fn get_or_load(&mut self, path: &Path) -> Option<Arc<AnimatedGraphic>> {
        if let Some(hit) = self.cache.get(path) {
            return hit.clone();
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();
        let decoded = match ext.as_str() {
            "webp" => decode_animated_webp(path),
            "gif" => decode_animated_gif(path),
            _ => None,
        };
        if self.order.len() >= MAX_CACHED_ANIMS
            && let Some(oldest) = self.order.first().cloned()
        {
            self.order.remove(0);
            self.cache.remove(&oldest);
        }
        let key = path.to_path_buf();
        self.order.push(key.clone());
        self.cache.insert(key, decoded.clone());
        decoded
    }

    /// Returns a smooth bilinear-rotated BGRA `RenderImage` for custom emote rotation FX (`v1`/`v4`).
    /// The returned image has `1.42×` canvas padding around the original art so corners never clip.
    pub fn rotated_static(&mut self, path: &Path, angle_deg: f32) -> Option<Arc<RenderImage>> {
        let bucket = ((angle_deg.rem_euclid(360.0)) / 2.0).round() as i32 * 2 % 360;
        let rot_key = (path.to_path_buf(), bucket);
        if let Some(hit) = self.rotated_cache.get(&rot_key) {
            return Some(Arc::clone(hit));
        }

        let src = self.get_or_load_static(path)?;
        let rotated = rotate_rgba_bilinear(&src, (bucket as f32).to_radians());
        let render_img = rgba_to_bgra_render_image(rotated);

        if self.rotated_order.len() >= MAX_CACHED_ROTATED
            && let Some(oldest) = self.rotated_order.first().cloned()
        {
            self.rotated_order.remove(0);
            self.rotated_cache.remove(&oldest);
        }
        self.rotated_order.push(rot_key.clone());
        self.rotated_cache.insert(rot_key, Arc::clone(&render_img));
        Some(render_img)
    }

    fn get_or_load_static(&mut self, path: &Path) -> Option<Arc<RgbaImage>> {
        if let Some(hit) = self.static_sources.get(path) {
            return hit.clone();
        }
        let loaded = image::open(path).ok().map(|dyn_img| {
            let rgba = dyn_img.to_rgba8();
            let max_side = rgba.width().max(rgba.height());
            if max_side > 180 {
                let scale = 180.0 / max_side as f32;
                let nw = ((rgba.width() as f32) * scale).round().max(1.0) as u32;
                let nh = ((rgba.height() as f32) * scale).round().max(1.0) as u32;
                Arc::new(image::imageops::resize(&rgba, nw, nh, FilterType::Triangle))
            } else {
                Arc::new(rgba)
            }
        });
        if self.static_sources.len() >= MAX_CACHED_STATIC {
            self.static_sources.clear();
        }
        self.static_sources.insert(path.to_path_buf(), loaded.clone());
        loaded
    }
}

fn rotate_rgba_bilinear(src: &RgbaImage, angle_rad: f32) -> RgbaImage {
    let sw = src.width() as f32;
    let sh = src.height() as f32;
    let side = ((sw.max(sh)) * 1.42).ceil().max(16.0) as u32;
    let mut dst = RgbaImage::new(side, side);
    let dcx = side as f32 * 0.5;
    let dcy = side as f32 * 0.5;
    let scx = sw * 0.5;
    let scy = sh * 0.5;
    let (sin_a, cos_a) = (-angle_rad).sin_cos();
    let max_x = src.width().saturating_sub(1) as i32;
    let max_y = src.height().saturating_sub(1) as i32;

    for y in 0..side {
        let dy = (y as f32 + 0.5) - dcy;
        for x in 0..side {
            let dx = (x as f32 + 0.5) - dcx;
            let sx = dx * cos_a - dy * sin_a + scx - 0.5;
            let sy = dx * sin_a + dy * cos_a + scy - 0.5;
            if sx < -0.5 || sy < -0.5 || sx > sw - 0.5 || sy > sh - 0.5 {
                continue;
            }
            let x0 = sx.floor() as i32;
            let y0 = sy.floor() as i32;
            let fx = sx - x0 as f32;
            let fy = sy - y0 as f32;

            let sample = |ix: i32, iy: i32| -> [f32; 4] {
                if ix < 0 || iy < 0 || ix > max_x || iy > max_y {
                    return [0.0; 4];
                }
                let p = src.get_pixel(ix as u32, iy as u32).0;
                let a = p[3] as f32 / 255.0;
                // Premultiply RGB during bilinear blend to prevent dark fringes on transparent edges
                [p[0] as f32 * a, p[1] as f32 * a, p[2] as f32 * a, p[3] as f32]
            };

            let p00 = sample(x0, y0);
            let p10 = sample(x0 + 1, y0);
            let p01 = sample(x0, y0 + 1);
            let p11 = sample(x0 + 1, y0 + 1);

            let w00 = (1.0 - fx) * (1.0 - fy);
            let w10 = fx * (1.0 - fy);
            let w01 = (1.0 - fx) * fy;
            let w11 = fx * fy;

            let a = p00[3] * w00 + p10[3] * w10 + p01[3] * w01 + p11[3] * w11;
            if a < 1.0 {
                continue;
            }
            let inv_a = 255.0 / a;
            let r = ((p00[0] * w00 + p10[0] * w10 + p01[0] * w01 + p11[0] * w11) * inv_a)
                .clamp(0.0, 255.0)
                .round() as u8;
            let g = ((p00[1] * w00 + p10[1] * w10 + p01[1] * w01 + p11[1] * w11) * inv_a)
                .clamp(0.0, 255.0)
                .round() as u8;
            let b = ((p00[2] * w00 + p10[2] * w10 + p01[2] * w01 + p11[2] * w11) * inv_a)
                .clamp(0.0, 255.0)
                .round() as u8;
            dst.put_pixel(x, y, Rgba([r, g, b, a.clamp(0.0, 255.0).round() as u8]));
        }
    }
    dst
}

fn rgba_to_bgra_render_image(mut rgba: RgbaImage) -> Arc<RenderImage> {
    for px in rgba.pixels_mut() {
        px.0.swap(0, 2);
    }
    Arc::new(RenderImage::new(SmallVec::from_const([Frame::new(rgba)])))
}

fn collect_frames(frames: Vec<Frame>) -> Option<Arc<AnimatedGraphic>> {
    if frames.len() <= 1 {
        return None;
    }
    let mut out = Vec::with_capacity(frames.len());
    let mut total_ms = 0u32;
    for f in frames {
        let (num, den) = f.delay().numer_denom_ms();
        let delay_ms = num.checked_div(den).unwrap_or(33).clamp(16, 1000);
        total_ms = total_ms.saturating_add(delay_ms);
        out.push((rgba_to_bgra_render_image(f.into_buffer()), delay_ms));
    }
    Some(Arc::new(AnimatedGraphic {
        frames: out,
        total_ms: total_ms.max(16),
    }))
}

fn decode_animated_webp(path: &Path) -> Option<Arc<AnimatedGraphic>> {
    let file = File::open(path).ok()?;
    let decoder = WebPDecoder::new(BufReader::new(file)).ok()?;
    if !decoder.has_animation() {
        return None;
    }
    let frames = decoder.into_frames().collect_frames().ok()?;
    collect_frames(frames)
}

fn decode_animated_gif(path: &Path) -> Option<Arc<AnimatedGraphic>> {
    let file = File::open(path).ok()?;
    let decoder = GifDecoder::new(BufReader::new(file)).ok()?;
    let frames = decoder.into_frames().collect_frames().ok()?;
    collect_frames(frames)
}
