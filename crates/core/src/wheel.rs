use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

pub const MAX_WHEEL_DEPTH: usize = 2;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct WheelId(pub String);

impl WheelId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SubWheelOpenMode {
    /// Hovering the sub-wheel slice for `ms` opens the Level-2 wheel.
    HoverDwell { ms: u64 },
    /// Pushing the cursor beyond `radius_pct` (e.g. 105 = 1.05x outer radius) opens immediately.
    OuterPush { radius_pct: u16 },
    /// Either dwelling for `ms` OR pushing beyond `radius_pct` opens the Level-2 wheel.
    DwellOrPush { ms: u64, radius_pct: u16 },
}

impl Default for SubWheelOpenMode {
    fn default() -> Self {
        Self::DwellOrPush {
            ms: 150,
            radius_pct: 100,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WheelCommand {
    ClearAllSprays,
    ToggleMute,
    ToggleEnabled,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SlotAction {
    #[default]
    Empty,
    Ping {
        ping_id: String,
    },
    Emote {
        emote_ref: String,
    },
    Spray {
        spray_id: String,
    },
    Command {
        command: WheelCommand,
    },
    SubWheel {
        wheel_id: WheelId,
        #[serde(default)]
        open_mode: SubWheelOpenMode,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WheelSlot {
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub accent_color: Option<u32>,
    pub action: SlotAction,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WheelDef {
    pub id: WheelId,
    pub name: String,
    #[serde(default = "default_wheel_size")]
    pub size_px: f32,
    /// Inner dead-zone radius as a fraction of half `size_px` (matches legacy 86 / 300 ≈ 0.287).
    #[serde(default = "default_dead_zone_ratio")]
    pub dead_zone_ratio: f32,
    pub slots: Vec<WheelSlot>,
    #[serde(default)]
    pub center_action: Option<SlotAction>,
}

fn default_wheel_size() -> f32 {
    520.0
}

fn default_dead_zone_ratio() -> f32 {
    0.287
}

impl WheelDef {
    pub fn dead_zone_px(&self) -> f32 {
        (self.size_px * 0.5) * self.dead_zone_ratio.clamp(0.1, 0.7)
    }

    pub fn outer_radius_px(&self) -> f32 {
        (self.size_px * 0.5) * 0.627 // matches 188 / 300
    }

    pub fn ext_radius_px(&self) -> f32 {
        (self.size_px * 0.5) * 0.96 // matches 288 / 300 cardinal petals
    }
}

/// Picks a slice index `0..slot_count` for an offset `(dx, dy)` in screen coordinates (y-down).
/// Slice 0 is centered at North (up, -Y), advancing clockwise. Returns `None` inside dead zone.
pub fn pick_slice(dx: f64, dy: f64, dead_zone: f64, slot_count: usize) -> Option<usize> {
    if slot_count == 0 {
        return None;
    }
    if dx.hypot(dy) < dead_zone {
        return None;
    }
    let slice_deg = 360.0 / (slot_count as f64);
    let raw_deg = dy.atan2(dx).to_degrees() + 90.0 + (slice_deg * 0.5);
    let norm = raw_deg.rem_euclid(360.0);
    Some(((norm / slice_deg).floor() as usize) % slot_count)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CatalogError {
    MissingTargetWheel { from: WheelId, target: WheelId },
    CycleDetected { chain: Vec<WheelId> },
    MaxDepthExceeded { wheel: WheelId, depth: usize },
    EmptySlots { wheel: WheelId },
}

/// Validated collection of wheels supporting heterogeneous slots and nested sub-wheels.
#[derive(Debug, Clone, Default)]
pub struct WheelCatalog {
    wheels: HashMap<WheelId, WheelDef>,
}

impl WheelCatalog {
    pub fn new(defs: Vec<WheelDef>) -> Self {
        let mut wheels = HashMap::new();
        for d in defs {
            wheels.insert(d.id.clone(), d);
        }
        Self { wheels }
    }

    pub fn get(&self, id: &WheelId) -> Option<&WheelDef> {
        self.wheels.get(id)
    }

    pub fn iter(&self) -> impl Iterator<Item = &WheelDef> {
        self.wheels.values()
    }

    /// Validates that all SubWheel targets exist, have slots, contain no cycles, and stay within `MAX_WHEEL_DEPTH`.
    pub fn validate(&self) -> Result<(), Vec<CatalogError>> {
        let mut errors = Vec::new();
        for wheel in self.wheels.values() {
            if wheel.slots.is_empty() {
                errors.push(CatalogError::EmptySlots {
                    wheel: wheel.id.clone(),
                });
            }
            let mut path = vec![wheel.id.clone()];
            let mut visiting = HashSet::from([wheel.id.clone()]);
            self.dfs_validate(wheel, 1, &mut path, &mut visiting, &mut errors);
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }

    fn dfs_validate(
        &self,
        wheel: &WheelDef,
        depth: usize,
        path: &mut Vec<WheelId>,
        visiting: &mut HashSet<WheelId>,
        errors: &mut Vec<CatalogError>,
    ) {
        for slot in &wheel.slots {
            if let SlotAction::SubWheel { wheel_id, .. } = &slot.action {
                if visiting.contains(wheel_id) {
                    let mut chain = path.clone();
                    chain.push(wheel_id.clone());
                    errors.push(CatalogError::CycleDetected { chain });
                    continue;
                }
                let Some(child) = self.wheels.get(wheel_id) else {
                    errors.push(CatalogError::MissingTargetWheel {
                        from: wheel.id.clone(),
                        target: wheel_id.clone(),
                    });
                    continue;
                };
                if depth + 1 > MAX_WHEEL_DEPTH {
                    errors.push(CatalogError::MaxDepthExceeded {
                        wheel: wheel_id.clone(),
                        depth: depth + 1,
                    });
                    continue;
                }
                path.push(wheel_id.clone());
                visiting.insert(wheel_id.clone());
                self.dfs_validate(child, depth + 1, path, visiting, errors);
                visiting.remove(wheel_id);
                path.pop();
            }
        }
    }
}

/// Active layer in a Level-1 -> Level-2 wheel navigation stack.
#[derive(Debug, Clone, PartialEq)]
pub struct ActiveWheelLayer {
    pub wheel_id: WheelId,
    /// Center of this wheel layer in physical/local coordinates.
    pub center: (f64, f64),
    pub hovered_slice: Option<usize>,
}

/// Tracks navigation across Level-1 and Level-2 sub-wheels while preserving the original Level-1 anchor.
#[derive(Debug, Clone)]
pub struct WheelNavigator {
    /// Where Level-1 opened — final Ping/Emote/Spray always fires at this anchor point.
    pub anchor: (f64, f64),
    pub layers: Vec<ActiveWheelLayer>,
    pending_subwheel: Option<PendingSubWheel>,
}

#[derive(Debug, Clone)]
struct PendingSubWheel {
    target_wheel: WheelId,
    dwell_deadline_ms: Option<u64>,
    push_radius_px: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum NavEvent {
    HoverChanged { depth: usize, slice: Option<usize> },
    SubWheelOpened { wheel_id: WheelId, center: (f64, f64) },
    SubWheelClosed,
}

impl WheelNavigator {
    pub fn open(wheel_id: WheelId, anchor: (f64, f64)) -> Self {
        Self {
            anchor,
            layers: vec![ActiveWheelLayer {
                wheel_id,
                center: anchor,
                hovered_slice: None,
            }],
            pending_subwheel: None,
        }
    }

    pub fn active_layer(&self) -> &ActiveWheelLayer {
        self.layers.last().expect("navigator always has root layer")
    }

    pub fn depth(&self) -> usize {
        self.layers.len()
    }

    /// Updates cursor position and triggers Level-2 sub-wheel open when hover-dwell or outer-push is satisfied.
    pub fn on_move(
        &mut self,
        cursor: (f64, f64),
        now_ms: u64,
        catalog: &WheelCatalog,
    ) -> Vec<NavEvent> {
        let mut events = Vec::new();
        let depth = self.layers.len();
        let active = self.layers.last_mut().unwrap();
        let Some(def) = catalog.get(&active.wheel_id) else {
            return events;
        };

        let dx = cursor.0 - active.center.0;
        let dy = cursor.1 - active.center.1;
        let dist = dx.hypot(dy);
        let new_slice = pick_slice(dx, dy, def.dead_zone_px() as f64, def.slots.len());

        if new_slice != active.hovered_slice {
            active.hovered_slice = new_slice;
            events.push(NavEvent::HoverChanged {
                depth,
                slice: new_slice,
            });
            self.pending_subwheel = None;

            if depth < MAX_WHEEL_DEPTH {
                if let Some(idx) = new_slice {
                    if let Some(slot) = def.slots.get(idx) {
                        if let SlotAction::SubWheel { wheel_id, open_mode } = &slot.action {
                            if catalog.get(wheel_id).is_some() {
                                let outer = def.outer_radius_px() as f64;
                                let (deadline, push_r) = match *open_mode {
                                    SubWheelOpenMode::HoverDwell { ms } => (Some(now_ms + ms), None),
                                    SubWheelOpenMode::OuterPush { radius_pct } => {
                                        (None, Some(outer * (radius_pct as f64) / 100.0))
                                    }
                                    SubWheelOpenMode::DwellOrPush { ms, radius_pct } => (
                                        Some(now_ms + ms),
                                        Some(outer * (radius_pct as f64) / 100.0),
                                    ),
                                };
                                self.pending_subwheel = Some(PendingSubWheel {
                                    target_wheel: wheel_id.clone(),
                                    dwell_deadline_ms: deadline,
                                    push_radius_px: push_r,
                                });
                            }
                        }
                    }
                }
            }
        }

        // Check immediate OuterPush trigger.
        if let Some(pending) = &self.pending_subwheel {
            if pending.push_radius_px.is_some_and(|r| dist >= r) {
                let target = pending.target_wheel.clone();
                self.open_subwheel(target.clone(), cursor);
                events.push(NavEvent::SubWheelOpened {
                    wheel_id: target,
                    center: cursor,
                });
            }
        }

        events
    }

    /// Evaluates dwell timer for pending sub-wheel expansion.
    pub fn on_tick(&mut self, cursor: (f64, f64), now_ms: u64) -> Vec<NavEvent> {
        let mut events = Vec::new();
        if let Some(pending) = &self.pending_subwheel {
            if pending.dwell_deadline_ms.is_some_and(|d| now_ms >= d) {
                let target = pending.target_wheel.clone();
                self.open_subwheel(target.clone(), cursor);
                events.push(NavEvent::SubWheelOpened {
                    wheel_id: target,
                    center: cursor,
                });
            }
        }
        events
    }

    /// Steps back from Level-2 to Level-1. Returns true if a sub-wheel was popped.
    pub fn step_back(&mut self) -> bool {
        if self.layers.len() > 1 {
            self.layers.pop();
            self.pending_subwheel = None;
            true
        } else {
            false
        }
    }

    /// Resolves the action on release: returns `(original_anchor, SlotAction)` or `None` if canceled/dead-zone.
    pub fn resolve_release(&self, catalog: &WheelCatalog) -> Option<((f64, f64), SlotAction)> {
        let active = self.active_layer();
        let def = catalog.get(&active.wheel_id)?;
        let idx = active.hovered_slice?;
        let slot = def.slots.get(idx)?;
        match &slot.action {
            SlotAction::Empty | SlotAction::SubWheel { .. } => None,
            action => Some((self.anchor, action.clone())),
        }
    }

    fn open_subwheel(&mut self, target: WheelId, center: (f64, f64)) {
        self.pending_subwheel = None;
        self.layers.push(ActiveWheelLayer {
            wheel_id: target,
            center,
            hovered_slice: None,
        });
    }
}
