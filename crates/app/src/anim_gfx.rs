use std::collections::HashMap;
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_kit::RenderImage;
use image::codecs::gif::GifDecoder;
use image::codecs::webp::WebPDecoder;
use image::{AnimationDecoder, Frame, RgbaImage};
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

/// Decodes and caches animated WebP (League emotes) and animated GIF (VALORANT / custom sprays)
/// into straight-BGRA GPU `RenderImage` frames on demand.
#[derive(Default)]
pub struct AnimGfxCache {
    cache: HashMap<PathBuf, Option<Arc<AnimatedGraphic>>>,
    order: Vec<PathBuf>,
}

const MAX_CACHED_ANIMS: usize = 16;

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
        if self.order.len() >= MAX_CACHED_ANIMS {
            if let Some(oldest) = self.order.first().cloned() {
                self.order.remove(0);
                self.cache.remove(&oldest);
            }
        }
        let key = path.to_path_buf();
        self.order.push(key.clone());
        self.cache.insert(key, decoded.clone());
        decoded
    }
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
        let delay_ms = if den == 0 {
            33
        } else {
            (num / den).clamp(16, 1000)
        };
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
