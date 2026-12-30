use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

pub const MIN_MAX_SPRAYS: usize = 1;
pub const MAX_MAX_SPRAYS: usize = 20;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpraySettings {
    /// Maximum number of sprays allowed on screen simultaneously (1..=20). Oldest is evicted FIFO.
    #[serde(default = "default_max_sprays")]
    pub max_sprays: usize,
    /// Optional lifetime in seconds (`None` = permanent until replaced or cleared).
    #[serde(default)]
    pub lifetime_secs: Option<f32>,
    #[serde(default = "default_spray_size")]
    pub size_px: f32,
    #[serde(default = "default_spray_opacity")]
    pub opacity: f32,
    #[serde(default = "default_true")]
    pub play_sound: bool,
    /// Aerosol mist burst color on spray deploy:
    /// - `None`: auto-match each VALORANT spray's signature accent color
    /// - `Some(0)`: disable mist burst
    /// - `Some(0xRRGGBB)`: fixed custom VALORANT mist color (e.g. `0xFF4655` Valorant Red)
    #[serde(default)]
    pub mist_color: Option<u32>,
}

fn default_max_sprays() -> usize {
    5
}
fn default_spray_size() -> f32 {
    180.0
}
fn default_spray_opacity() -> f32 {
    0.92
}
fn default_true() -> bool {
    true
}

impl Default for SpraySettings {
    fn default() -> Self {
        Self {
            max_sprays: default_max_sprays(),
            lifetime_secs: None,
            size_px: default_spray_size(),
            opacity: default_spray_opacity(),
            play_sound: true,
            mist_color: None,
        }
    }
}

impl SpraySettings {
    pub fn normalized(mut self) -> Self {
        self.max_sprays = self.max_sprays.clamp(MIN_MAX_SPRAYS, MAX_MAX_SPRAYS);
        self.lifetime_secs = self.lifetime_secs.map(|s| s.clamp(3.0, 3600.0));
        self.size_px = self.size_px.clamp(48.0, 640.0);
        self.opacity = self.opacity.clamp(0.1, 1.0);
        self
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ActiveSpray {
    pub instance_id: u64,
    pub spray_id: String,
    pub display_id: u32,
    pub x: f32,
    pub y: f32,
    pub size_px: f32,
    pub opacity: f32,
    pub created_ms: u64,
    pub expires_ms: Option<u64>,
}

/// Manages active on-screen sprays with FIFO eviction, optional expiration, and bulk clearing.
#[derive(Debug, Clone, Default)]
pub struct SprayQueue {
    next_id: u64,
    items: VecDeque<ActiveSpray>,
}

impl SprayQueue {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn items(&self) -> &VecDeque<ActiveSpray> {
        &self.items
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Spawns a spray and returns `(new_spray_id, evicted_spray_ids)`.
    pub fn spawn(
        &mut self,
        spray_id: String,
        display_id: u32,
        x: f32,
        y: f32,
        now_ms: u64,
        settings: &SpraySettings,
    ) -> (u64, Vec<u64>) {
        let cap = settings.max_sprays.clamp(MIN_MAX_SPRAYS, MAX_MAX_SPRAYS);
        let mut evicted = Vec::new();
        while self.items.len() >= cap {
            if let Some(old) = self.items.pop_front() {
                evicted.push(old.instance_id);
            }
        }
        self.next_id += 1;
        let id = self.next_id;
        let expires_ms = settings
            .lifetime_secs
            .map(|s| now_ms.saturating_add((s * 1000.0) as u64));
        self.items.push_back(ActiveSpray {
            instance_id: id,
            spray_id,
            display_id,
            x,
            y,
            size_px: settings.size_px,
            opacity: settings.opacity,
            created_ms: now_ms,
            expires_ms,
        });
        (id, evicted)
    }

    /// Enforces a lowered `max_sprays` cap immediately, returning evicted IDs.
    pub fn enforce_cap(&mut self, max_sprays: usize) -> Vec<u64> {
        let cap = max_sprays.clamp(MIN_MAX_SPRAYS, MAX_MAX_SPRAYS);
        let mut evicted = Vec::new();
        while self.items.len() > cap {
            if let Some(old) = self.items.pop_front() {
                evicted.push(old.instance_id);
            }
        }
        evicted
    }

    /// Expires sprays whose lifetime has elapsed, returning their instance IDs.
    pub fn tick(&mut self, now_ms: u64) -> Vec<u64> {
        let mut expired = Vec::new();
        self.items.retain(|s| {
            if s.expires_ms.is_some_and(|t| now_ms >= t) {
                expired.push(s.instance_id);
                false
            } else {
                true
            }
        });
        expired
    }

    /// Removes the topmost (most recently placed) spray whose bounding box contains `(x, y)` on `display_id`.
    /// Returns the removed spray's `instance_id` if one was hit.
    pub fn remove_topmost_at(&mut self, display_id: u32, x: f32, y: f32) -> Option<u64> {
        let hit_idx = self.items.iter().rposition(|s| {
            if s.display_id != display_id {
                return false;
            }
            let half = s.size_px * 0.5;
            (x - s.x).abs() <= half && (y - s.y).abs() <= half
        })?;
        self.items.remove(hit_idx).map(|s| s.instance_id)
    }

    /// Clears all sprays and returns all removed instance IDs.
    pub fn clear_all(&mut self) -> Vec<u64> {
        self.items.drain(..).map(|s| s.instance_id).collect()
    }
}
