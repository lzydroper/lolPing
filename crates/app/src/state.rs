use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use lolping_audio::SoundBank;
use lolping_core::catalog::{
    builtin_spray_by_id, emote_by_slug, ping_by_id, FALLBACK_TEXTURE, SPRAY_ERASE_SOUND,
    SPRAY_SOUND, TICK_SOUND,
};
use lolping_core::config::{AppConfig, CustomSprayItem};
use lolping_core::input_sm::{InputConfig, SmAction};
use lolping_core::spray::SprayQueue;
use lolping_core::wheel::{NavEvent, SlotAction, WheelCatalog, WheelCommand, WheelNavigator};
use lolping_win_hook::{
    park_overlay_window, query_displays, raise_overlay_topmost, unpark_overlay_window, DisplayInfo,
    HookHandle, HookLatencyStats,
};

pub const MAX_ACTIVE_PINGS: usize = 60;
pub const MAX_ACTIVE_EMOTES: usize = 12;
pub const SPRAY_POP_ANIM_MS: u64 = 320;
pub const IDLE_PARK_MS: u64 = 250;

#[derive(Debug, Clone)]
pub struct ActivePing {
    pub display_id: u32,
    pub x: f32,
    pub y: f32,
    pub color: u32,
    pub size_px: f32,
    pub duration_s: f32,
    pub art_paths: Vec<PathBuf>,
    pub is_allin: bool,
    pub kept: bool,
    pub created_at: Instant,
}

#[derive(Debug, Clone)]
pub struct ActiveToast {
    pub display_id: u32,
    pub title: String,
    pub body: String,
    pub accent_rgb: u32,
    pub created_at: Instant,
    pub duration_ms: u64,
}

#[derive(Debug, Clone)]
pub struct ActiveEmote {
    pub display_id: u32,
    pub x: f32,
    pub y: f32,
    pub size_px: f32,
    pub duration_s: f32,
    pub img_path: PathBuf,
    pub created_at: Instant,
}

pub fn find_assets_dir() -> PathBuf {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let direct = cwd.join("assets");
    if direct.is_dir() {
        return direct;
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let candidate = dir.join("assets");
            if candidate.is_dir() {
                return candidate;
            }
        }
    }
    direct
}

pub fn resolve_ping_texture(assets_dir: &Path, name: &str) -> PathBuf {
    let p = assets_dir.join("textures").join(format!("{name}.png"));
    if p.exists() {
        p
    } else {
        assets_dir
            .join("textures")
            .join(format!("{FALLBACK_TEXTURE}.png"))
    }
}

pub fn resolve_ping_image(
    assets_dir: &Path,
    ping_id: &str,
    colorblind: bool,
    custom_pings: &[CustomSprayItem],
) -> PathBuf {
    if let Some(c) = custom_pings.iter().find(|p| p.id == ping_id) {
        let p = PathBuf::from(&c.file_path);
        if p.exists() {
            return p;
        }
    }
    if let Some(def) = ping_by_id(ping_id) {
        return resolve_ping_texture(assets_dir, def.look(colorblind).icon);
    }
    resolve_ping_texture(assets_dir, FALLBACK_TEXTURE)
}

pub fn resolve_emote_image(
    assets_dir: &Path,
    slug: &str,
    custom_emotes: &[CustomSprayItem],
) -> PathBuf {
    if let Some(c) = custom_emotes.iter().find(|e| e.id == slug) {
        let p = PathBuf::from(&c.file_path);
        if p.exists() {
            return p;
        }
    }
    let png = assets_dir.join("emotes").join(format!("{slug}.png"));
    if png.exists() {
        return png;
    }
    let webp = assets_dir.join("emotes").join(format!("{slug}.webp"));
    if webp.exists() {
        return webp;
    }
    resolve_ping_texture(assets_dir, FALLBACK_TEXTURE)
}

/// Prefers the baked animated `.webp` for on-screen emote playback, falling back to `.png`.
pub fn resolve_emote_anim_image(
    assets_dir: &Path,
    slug: &str,
    custom_emotes: &[CustomSprayItem],
) -> PathBuf {
    if let Some(c) = custom_emotes.iter().find(|e| e.id == slug) {
        let p = PathBuf::from(&c.file_path);
        if p.exists() {
            return p;
        }
    }
    let webp = assets_dir.join("emotes").join(format!("{slug}.webp"));
    if webp.exists() {
        return webp;
    }
    resolve_emote_image(assets_dir, slug, custom_emotes)
}

/// Prefers animated `.gif` for on-screen VALORANT spray playback when bundled, falling back to `.png`.
pub fn resolve_spray_anim_image(
    assets_dir: &Path,
    spray_id: &str,
    custom_sprays: &[CustomSprayItem],
) -> PathBuf {
    if let Some(c) = custom_sprays.iter().find(|s| s.id == spray_id) {
        let p = PathBuf::from(&c.file_path);
        if p.exists() {
            return p;
        }
    }
    if let Some(b) = builtin_spray_by_id(spray_id) {
        let png = assets_dir.join(b.asset_rel);
        let gif = png.with_extension("gif");
        if gif.exists() {
            return gif;
        }
        if png.exists() {
            return png;
        }
    }
    resolve_spray_image(assets_dir, spray_id, custom_sprays)
}

pub fn resolve_spray_image(
    assets_dir: &Path,
    spray_id: &str,
    custom_sprays: &[CustomSprayItem],
) -> PathBuf {
    if let Some(c) = custom_sprays.iter().find(|s| s.id == spray_id) {
        let p = PathBuf::from(&c.file_path);
        if p.exists() {
            return p;
        }
    }
    if let Some(b) = builtin_spray_by_id(spray_id) {
        let p = assets_dir.join(b.asset_rel);
        if p.exists() {
            return p;
        }
    }
    let fallback = assets_dir.join("sprays").join("val_revive_jett.png");
    if fallback.exists() {
        return fallback;
    }
    resolve_ping_texture(assets_dir, "png_enemymissing_128x128")
}

pub fn resolve_slot_icon(
    action: &SlotAction,
    colorblind: bool,
    assets_dir: &Path,
    custom_pings: &[CustomSprayItem],
    custom_sprays: &[CustomSprayItem],
    custom_emotes: &[CustomSprayItem],
) -> Option<PathBuf> {
    match action {
        SlotAction::Empty => None,
        SlotAction::Ping { ping_id } => {
            Some(resolve_ping_image(assets_dir, ping_id, colorblind, custom_pings))
        }
        SlotAction::Emote { emote_ref } => {
            Some(resolve_emote_image(assets_dir, emote_ref, custom_emotes))
        }
        SlotAction::Spray { spray_id } => {
            Some(resolve_spray_image(assets_dir, spray_id, custom_sprays))
        }
        SlotAction::Command { .. } => {
            Some(resolve_ping_texture(assets_dir, "pingwheel_visionclearedrender"))
        }
        SlotAction::SubWheel { .. } => Some(resolve_ping_texture(assets_dir, "generic_ping")),
    }
}

pub fn slot_display_name(action: &SlotAction, custom_label: Option<&str>) -> String {
    slot_display_name_with_customs(action, custom_label, &[], &[], &[])
}

pub fn slot_display_name_with_customs(
    action: &SlotAction,
    custom_label: Option<&str>,
    custom_pings: &[CustomSprayItem],
    custom_sprays: &[CustomSprayItem],
    custom_emotes: &[CustomSprayItem],
) -> String {
    if let Some(lbl) = custom_label {
        if !lbl.trim().is_empty() {
            return lbl.to_string();
        }
    }
    match action {
        SlotAction::Empty => "空槽位".into(),
        SlotAction::Ping { ping_id } => custom_pings
            .iter()
            .find(|p| p.id == *ping_id)
            .map(|p| p.name.clone())
            .or_else(|| ping_by_id(ping_id).map(|p| p.name_zh.to_string()))
            .unwrap_or_else(|| ping_id.clone()),
        SlotAction::Emote { emote_ref } => custom_emotes
            .iter()
            .find(|e| e.id == *emote_ref)
            .map(|e| e.name.clone())
            .or_else(|| emote_by_slug(emote_ref).map(|e| e.name_zh.to_string()))
            .unwrap_or_else(|| emote_ref.clone()),
        SlotAction::Spray { spray_id } => custom_sprays
            .iter()
            .find(|s| s.id == *spray_id)
            .map(|s| s.name.clone())
            .or_else(|| builtin_spray_by_id(spray_id).map(|s| s.name_zh.to_string()))
            .unwrap_or_else(|| spray_id.clone()),
        SlotAction::Command { command } => match command {
            WheelCommand::ClearAllSprays => "清空喷漆".into(),
            WheelCommand::ToggleMute => "静音切换".into(),
            WheelCommand::ToggleEnabled => "暂停切换".into(),
        },
        SlotAction::SubWheel { wheel_id, .. } => format!("子轮盘({})", wheel_id.0),
    }
}

pub struct AppState {
    pub config: AppConfig,
    pub config_path: PathBuf,
    pub catalog: WheelCatalog,
    pub assets_dir: PathBuf,
    pub displays: Vec<DisplayInfo>,
    pub overlay_hwnds: HashMap<u32, isize>,
    pub overlay_ex_style: String,
    pub idle_since: HashMap<u32, Instant>,
    pub parked_displays: HashSet<u32>,
    pub nav: Option<(u32, WheelNavigator)>, // (display_id, navigator)
    pub active_pings: Vec<ActivePing>,
    pub active_emotes: Vec<ActiveEmote>,
    pub active_toast: Option<ActiveToast>,
    pub sprays: SprayQueue,
    pub sound_bank: SoundBank,
    pub hook: Option<Arc<HookHandle>>,
    pub hook_stats: HookLatencyStats,
    pub last_cursor: (f64, f64),
    pub enabled: bool,
    pub last_event: String,
    pub config_notice: Option<String>,
    pub started_at: Instant,
}

impl AppState {
    pub fn new(displays: Vec<DisplayInfo>) -> Self {
        let config_path = AppConfig::default_path();
        let (config, config_notice) = AppConfig::load_or_default(&config_path);
        let catalog = config.catalog();
        let assets_dir = find_assets_dir();

        let mut sound_bank = SoundBank::open_default();
        let loaded_sounds = sound_bank.load_dir(&assets_dir.join("sounds"), "sound:");
        let loaded_emotes = sound_bank.load_dir(&assets_dir.join("emotes"), "emote:");
        println!(
            "[Audio] Ready={} | Loaded {} ping sounds + {} emote sounds from {}",
            sound_bank.is_ready(),
            loaded_sounds,
            loaded_emotes,
            assets_dir.display()
        );

        Self {
            enabled: config.enabled_on_start,
            config,
            config_path,
            catalog,
            assets_dir,
            displays,
            overlay_hwnds: HashMap::new(),
            overlay_ex_style: "pending".into(),
            idle_since: HashMap::new(),
            parked_displays: HashSet::new(),
            nav: None,
            active_pings: Vec::new(),
            active_emotes: Vec::new(),
            active_toast: None,
            sprays: SprayQueue::new(),
            sound_bank,
            hook: None,
            hook_stats: HookLatencyStats::default(),
            last_cursor: (0.0, 0.0),
            last_event: "就绪：全局穿透已启用，可在任意普通窗口呼出轮盘".into(),
            config_notice,
            started_at: Instant::now(),
        }
    }

    pub fn now_ms(&self) -> u64 {
        self.started_at.elapsed().as_millis() as u64
    }

    pub fn input_config(&self) -> InputConfig {
        InputConfig {
            enabled: self.enabled,
            drag_threshold_px: self.config.drag_threshold_px,
            game_check: self.config.pause_in_fullscreen,
            skip_apps: self.config.skip_apps.clone(),
            mask_menu_keys: true,
            bindings: self.config.bindings.clone(),
        }
    }

    /// Rebuilds the wheel catalog, syncs live hook config, enforces spray caps, and persists TOML atomically.
    pub fn apply_config_change(&mut self) {
        self.config = self.config.clone().normalized();
        self.catalog = self.config.catalog();
        if !self.config.keep_last_ping || !self.enabled {
            self.unkeep_all_pings();
        }
        let _ = self.sprays.enforce_cap(self.config.spray.max_sprays);
        if let Some(h) = &self.hook {
            h.update_config(self.input_config());
        }
        match self.config.save_atomic(&self.config_path) {
            Ok(()) => self.config_notice = None,
            Err(e) => self.config_notice = Some(format!("保存配置失败: {e}")),
        }
    }

    pub fn unkeep_all_pings(&mut self) {
        for p in &mut self.active_pings {
            p.kept = false;
        }
    }

    pub fn primary_display_id(&self) -> u32 {
        self.displays
            .iter()
            .find(|d| d.primary)
            .map(|d| d.index)
            .unwrap_or_else(|| self.displays.first().map(|d| d.index).unwrap_or(1))
    }

    pub fn push_toast(&mut self, title: impl Into<String>, body: impl Into<String>, accent_rgb: u32) {
        let disp_id = self.primary_display_id();
        self.ensure_overlay_visible(disp_id);
        self.active_toast = Some(ActiveToast {
            display_id: disp_id,
            title: title.into(),
            body: body.into(),
            accent_rgb,
            created_at: Instant::now(),
            duration_ms: 1900,
        });
    }

    /// Re-queries Windows monitors and updates overlay bounds if display metrics or DPI changed.
    pub fn sync_displays_if_changed(&mut self) -> bool {
        let fresh = query_displays();
        if fresh.is_empty() || fresh == self.displays {
            return false;
        }
        self.displays = fresh;
        for disp in &self.displays {
            if let Some(&hwnd) = self.overlay_hwnds.get(&disp.index) {
                if self.parked_displays.contains(&disp.index) {
                    park_overlay_window(hwnd, disp, &self.displays);
                } else {
                    unpark_overlay_window(hwnd, disp);
                }
            }
        }
        true
    }

    pub fn display_at_phys(&self, px_x: i32, px_y: i32) -> &DisplayInfo {
        self.displays
            .iter()
            .find(|d| {
                px_x >= d.phys_x
                    && px_x < d.phys_x + d.phys_w
                    && px_y >= d.phys_y
                    && px_y < d.phys_y + d.phys_h
            })
            .or_else(|| self.displays.iter().find(|d| d.primary))
            .unwrap_or(&self.displays[0])
    }

    pub fn display_by_id(&self, id: u32) -> Option<&DisplayInfo> {
        self.displays.iter().find(|d| d.index == id)
    }

    pub fn phys_to_local(display: &DisplayInfo, px_x: i32, px_y: i32) -> (f64, f64) {
        let s = display.scale.max(1.0) as f64;
        (
            (px_x - display.phys_x) as f64 / s,
            (px_y - display.phys_y) as f64 / s,
        )
    }

    pub fn play_sound(&self, key: &str, scale: f32) {
        if self.config.muted {
            return;
        }
        let vol = (self.config.volume * scale).clamp(0.0, 1.0);
        let _ = self.sound_bank.play(key, vol);
    }

    pub fn ensure_overlay_visible(&mut self, display_id: u32) {
        self.idle_since.remove(&display_id);
        if let Some(&hwnd) = self.overlay_hwnds.get(&display_id) {
            if self.parked_displays.remove(&display_id) {
                if let Some(disp) = self.display_by_id(display_id) {
                    unpark_overlay_window(hwnd, disp);
                    return;
                }
            }
            raise_overlay_topmost(hwnd);
        }
    }

    pub fn is_display_empty(&self, display_id: u32) -> bool {
        if self.nav.as_ref().is_some_and(|(d, _)| *d == display_id) {
            return false;
        }
        if self.active_pings.iter().any(|p| p.display_id == display_id) {
            return false;
        }
        if self.active_emotes.iter().any(|e| e.display_id == display_id) {
            return false;
        }
        if self
            .active_toast
            .as_ref()
            .is_some_and(|t| t.display_id == display_id)
        {
            return false;
        }
        if self.sprays.items().iter().any(|s| s.display_id == display_id) {
            return false;
        }
        true
    }

    /// True whenever continuous animation frames are needed (0% GPU idle when false!).
    pub fn has_active_animations(&self, display_id: u32) -> bool {
        if self.nav.as_ref().is_some_and(|(d, _)| *d == display_id) {
            return true;
        }
        if self.active_pings.iter().any(|p| p.display_id == display_id) {
            return true;
        }
        if self.active_emotes.iter().any(|e| e.display_id == display_id) {
            return true;
        }
        if self
            .active_toast
            .as_ref()
            .is_some_and(|t| t.display_id == display_id)
        {
            return true;
        }
        let now = self.now_ms();
        self.sprays.items().iter().any(|s| {
            if s.display_id != display_id {
                return false;
            }
            if now.saturating_sub(s.created_ms) < SPRAY_POP_ANIM_MS {
                return true;
            }
            // Keep VSync alive for animated GIF sprays
            let p = resolve_spray_anim_image(&self.assets_dir, &s.spray_id, &self.config.custom_sprays);
            p.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("gif") || e.eq_ignore_ascii_case("webp"))
        })
    }

    /// Prunes expired pings, emotes, toasts, and sprays, and parks idle overlays (250ms IdleWatch)
    /// so screenshot tools pass right through when nothing is on screen.
    pub fn tick(&mut self) -> bool {
        let mut dirty = false;
        let now = self.now_ms();

        // Tick sub-wheel dwell timer
        if let Some((disp_id, ref mut nav)) = self.nav {
            let evs = nav.on_tick(self.last_cursor, now);
            if !evs.is_empty() {
                self.handle_nav_events(disp_id, evs);
                dirty = true;
            }
        }

        let prev_pings = self.active_pings.len();
        self.active_pings
            .retain(|p| p.kept || p.created_at.elapsed().as_secs_f32() < p.duration_s);
        if self.active_pings.len() != prev_pings {
            dirty = true;
        }

        let prev_emotes = self.active_emotes.len();
        self.active_emotes
            .retain(|e| e.created_at.elapsed().as_secs_f32() < e.duration_s);
        if self.active_emotes.len() != prev_emotes {
            dirty = true;
        }

        if let Some(t) = &self.active_toast {
            if t.created_at.elapsed().as_millis() as u64 >= t.duration_ms {
                self.active_toast = None;
                dirty = true;
            }
        }

        if !self.sprays.tick(now).is_empty() {
            dirty = true;
        }

        // IdleWatch: park empty overlays after 250ms so QQ/WeChat/Snipping Tool ignore them
        let disp_ids: Vec<u32> = self.displays.iter().map(|d| d.index).collect();
        for disp_id in disp_ids {
            if self.is_display_empty(disp_id) {
                if !self.parked_displays.contains(&disp_id) {
                    let since = *self.idle_since.entry(disp_id).or_insert_with(Instant::now);
                    if since.elapsed() >= Duration::from_millis(IDLE_PARK_MS) {
                        if let (Some(&hwnd), Some(disp)) =
                            (self.overlay_hwnds.get(&disp_id), self.display_by_id(disp_id))
                        {
                            park_overlay_window(hwnd, disp, &self.displays);
                            self.parked_displays.insert(disp_id);
                        }
                    }
                }
            } else {
                self.idle_since.remove(&disp_id);
                if self.parked_displays.contains(&disp_id) {
                    self.ensure_overlay_visible(disp_id);
                }
            }
        }

        dirty
    }

    fn clamp_subwheel_center(&self, center: (f64, f64), display_id: u32) -> (f64, f64) {
        let Some(display) = self.display_by_id(display_id) else {
            return center;
        };
        let (_, _, w, h) = display.overlay_dip_rect();
        let margin = 155.0f64;
        let max_x = (w as f64 - margin).max(margin);
        let max_y = (h as f64 - margin).max(margin);
        (center.0.clamp(margin, max_x), center.1.clamp(margin, max_y))
    }

    fn handle_nav_events(&mut self, display_id: u32, evs: Vec<NavEvent>) {
        for ev in evs {
            match ev {
                NavEvent::HoverChanged { slice: Some(_), .. } => {
                    if self.config.tick_sound {
                        self.play_sound(&format!("sound:{TICK_SOUND}"), 0.42);
                    }
                }
                NavEvent::SubWheelOpened { wheel_id, center } => {
                    let clamped = self.clamp_subwheel_center(center, display_id);
                    if let Some((_, nav)) = self.nav.as_mut() {
                        if let Some(top) = nav.layers.last_mut() {
                            top.center = clamped;
                        }
                    }
                    if self.config.tick_sound {
                        self.play_sound(&format!("sound:{TICK_SOUND}"), 0.72);
                    }
                    self.last_event = format!("呼出二级轮盘 [{}]", wheel_id.0);
                }
                _ => {}
            }
        }
    }

    pub fn handle_action(&mut self, action: SmAction) {
        let now = self.now_ms();
        match action {
            SmAction::WheelOpen { wheel_id, x, y } => {
                self.sync_displays_if_changed();
                let disp = self.display_at_phys(x, y).clone();
                self.ensure_overlay_visible(disp.index);
                let pt = Self::phys_to_local(&disp, x, y);
                self.last_cursor = pt;
                self.nav = Some((disp.index, WheelNavigator::open(wheel_id.clone(), pt)));
                self.last_event = format!("打开轮盘 [{}] @ ({:.0}, {:.0})", wheel_id.0, pt.0, pt.1);
            }
            SmAction::WheelMove { x, y } => {
                if let Some((disp_id, _)) = self.nav {
                    if let Some(disp) = self.display_by_id(disp_id).cloned() {
                        let pt = Self::phys_to_local(&disp, x, y);
                        self.last_cursor = pt;
                        let evs = if let Some((_, nav)) = self.nav.as_mut() {
                            nav.on_move(pt, now, &self.catalog)
                        } else {
                            Vec::new()
                        };
                        self.handle_nav_events(disp_id, evs);
                    }
                }
            }
            SmAction::WheelRelease { x, y } => {
                if let Some((disp_id, mut nav)) = self.nav.take() {
                    if let Some(disp) = self.display_by_id(disp_id).cloned() {
                        let pt = Self::phys_to_local(&disp, x, y);
                        self.last_cursor = pt;
                        let _ = nav.on_move(pt, now, &self.catalog);
                        if let Some((anchor, slot_action)) = nav.resolve_release(&self.catalog) {
                            self.execute_slot_action(slot_action, disp_id, anchor);
                        } else {
                            self.last_event = "松手在中心死区 -> 取消".into();
                        }
                    }
                }
            }
            SmAction::WheelCancel => {
                self.nav = None;
                self.last_event = "已取消轮盘".into();
            }
            SmAction::QuickAction { action, x, y } => {
                let disp = self.display_at_phys(x, y).clone();
                let pt = Self::phys_to_local(&disp, x, y);
                self.execute_slot_action(action, disp.index, pt);
            }
            SmAction::EraseSprayAt { x, y } => {
                let disp = self.display_at_phys(x, y).clone();
                let pt = Self::phys_to_local(&disp, x, y);
                if let Some(removed_id) =
                    self.sprays
                        .remove_topmost_at(disp.index, pt.0 as f32, pt.1 as f32)
                {
                    if self.config.spray.play_sound {
                        self.play_sound(&format!("sound:{SPRAY_ERASE_SOUND}"), 0.78);
                    }
                    self.last_event = format!(
                        "精准擦除喷漆 #{removed_id}（剩余 {} 张）",
                        self.sprays.len()
                    );
                } else {
                    self.last_event = "Alt+中键：光标位置未命中喷漆".into();
                }
            }
            SmAction::ClearAllSprays => {
                let n = self.sprays.clear_all().len();
                if n > 0 && self.config.spray.play_sound {
                    self.play_sound(&format!("sound:{SPRAY_ERASE_SOUND}"), 0.90);
                }
                self.last_event = format!("一键清屏：清除 {n} 张喷漆");
                self.push_toast(
                    "已清空屏幕喷漆",
                    if n > 0 {
                        format!("共移除 {n} 张残留喷漆")
                    } else {
                        "当前屏幕没有残留喷漆".into()
                    },
                    0xFF4655,
                );
            }
            SmAction::Toggled { enabled } => {
                self.enabled = enabled;
                self.nav = None;
                if !enabled {
                    self.unkeep_all_pings();
                }
                self.play_sound(&format!("sound:{TICK_SOUND}"), 0.6);
                self.last_event = if enabled {
                    "全局已启用".into()
                } else {
                    "全局已暂停".into()
                };
                self.push_toast(
                    if enabled {
                        "lolPing 已启用"
                    } else {
                        "lolPing 已暂停"
                    },
                    if enabled {
                        "全局信号与喷漆轮盘已恢复"
                    } else {
                        "所有热键与手势已暂时退让"
                    },
                    if enabled { 0x34C759 } else { 0xFF9500 },
                );
            }
        }
    }

    pub fn spawn_preview_ping(&mut self, ping_id: &str) {
        let disp = self
            .displays
            .iter()
            .find(|d| d.primary)
            .cloned()
            .unwrap_or_else(|| self.displays[0].clone());
        let (_, _, w, h) = disp.overlay_dip_rect();
        self.execute_slot_action(
            SlotAction::Ping {
                ping_id: ping_id.to_string(),
            },
            disp.index,
            (w as f64 * 0.5, h as f64 * 0.5),
        );
    }

    pub fn spawn_preview_spray(&mut self, spray_id: &str) {
        let disp = self
            .displays
            .iter()
            .find(|d| d.primary)
            .cloned()
            .unwrap_or_else(|| self.displays[0].clone());
        let (_, _, w, h) = disp.overlay_dip_rect();
        let offset = ((self.sprays.len() as f64) % 5.0 - 2.0) * 45.0;
        self.execute_slot_action(
            SlotAction::Spray {
                spray_id: spray_id.to_string(),
            },
            disp.index,
            (w as f64 * 0.62 + offset, h as f64 * 0.5 + offset * 0.5),
        );
    }

    pub fn spawn_preview_action(&mut self, action: &SlotAction) {
        let disp = self
            .displays
            .iter()
            .find(|d| d.primary)
            .cloned()
            .unwrap_or_else(|| self.displays[0].clone());
        let (_, _, w, h) = disp.overlay_dip_rect();
        match action {
            SlotAction::Ping { ping_id } => self.spawn_preview_ping(ping_id),
            SlotAction::Spray { spray_id } => self.spawn_preview_spray(spray_id),
            SlotAction::Emote { emote_ref } => {
                self.execute_slot_action(
                    SlotAction::Emote {
                        emote_ref: emote_ref.clone(),
                    },
                    disp.index,
                    (w as f64 * 0.56, h as f64 * 0.48),
                );
            }
            _ => {}
        }
    }

    pub fn execute_slot_action(
        &mut self,
        action: SlotAction,
        display_id: u32,
        anchor: (f64, f64),
    ) {
        self.ensure_overlay_visible(display_id);
        let now = self.now_ms();
        match action {
            SlotAction::Ping { ping_id } => {
                let (art_paths, color, sound_name, display_name) = if let Some(c) =
                    self.config.custom_pings.iter().find(|p| p.id == ping_id)
                {
                    let p = PathBuf::from(&c.file_path);
                    let path = if p.exists() {
                        p
                    } else {
                        resolve_ping_texture(&self.assets_dir, FALLBACK_TEXTURE)
                    };
                    (
                        vec![path],
                        0x2E8BFF,
                        c.sound.clone().unwrap_or_else(|| "Base".into()),
                        c.name.clone(),
                    )
                } else if let Some(def) = ping_by_id(&ping_id) {
                    let look = def.look(self.config.colorblind_pings);
                    let paths: Vec<PathBuf> = look
                        .art
                        .iter()
                        .map(|n| resolve_ping_texture(&self.assets_dir, n))
                        .collect();
                    (
                        paths,
                        look.color,
                        def.sound.to_string(),
                        def.name_zh.to_string(),
                    )
                } else {
                    return;
                };

                let is_allin = art_paths.len() == 2;
                if self.config.keep_last_ping {
                    self.unkeep_all_pings();
                }
                if self.active_pings.len() >= MAX_ACTIVE_PINGS {
                    self.active_pings.remove(0);
                }
                self.active_pings.push(ActivePing {
                    display_id,
                    x: anchor.0 as f32,
                    y: anchor.1 as f32,
                    color,
                    size_px: self.config.ping_size_px,
                    duration_s: self.config.ping_duration_s,
                    art_paths,
                    is_allin,
                    kept: self.config.keep_last_ping,
                    created_at: Instant::now(),
                });
                self.play_sound(&format!("sound:{sound_name}"), 1.0);
                self.last_event = format!("信号 [{display_name}] @ ({:.0}, {:.0})", anchor.0, anchor.1);
            }
            SlotAction::Emote { emote_ref } => {
                let img_path =
                    resolve_emote_anim_image(&self.assets_dir, &emote_ref, &self.config.custom_emotes);
                if self.active_emotes.len() >= MAX_ACTIVE_EMOTES {
                    self.active_emotes.remove(0);
                }
                self.active_emotes.push(ActiveEmote {
                    display_id,
                    x: anchor.0 as f32,
                    y: anchor.1 as f32,
                    size_px: self.config.emote_size_px,
                    duration_s: 3.0,
                    img_path,
                    created_at: Instant::now(),
                });
                let emote_key = format!("emote:{emote_ref}");
                if !self.sound_bank.play(&emote_key, self.config.volume) {
                    self.play_sound("sound:Base", 0.75);
                }
                self.last_event = format!("表情 [{}] @ ({:.0}, {:.0})", emote_ref, anchor.0, anchor.1);
            }
            SlotAction::Spray { spray_id } => {
                let (id, evicted) = self.sprays.spawn(
                    spray_id.clone(),
                    display_id,
                    anchor.0 as f32,
                    anchor.1 as f32,
                    now,
                    &self.config.spray,
                );
                if self.config.spray.play_sound {
                    let sound = builtin_spray_by_id(&spray_id)
                        .map(|b| b.sound)
                        .unwrap_or(SPRAY_SOUND);
                    self.play_sound(&format!("sound:{sound}"), 0.85);
                }
                self.last_event = format!(
                    "喷漆 #{id} [{spray_id}]（当前 {} 张，淘汰 {} 张）",
                    self.sprays.len(),
                    evicted.len()
                );
            }
            SlotAction::Command { command } => match command {
                WheelCommand::ClearAllSprays => {
                    let n = self.sprays.clear_all().len();
                    if n > 0 && self.config.spray.play_sound {
                        self.play_sound(&format!("sound:{SPRAY_ERASE_SOUND}"), 0.90);
                    }
                    self.last_event = format!("轮盘命令：清除 {n} 张喷漆");
                    self.push_toast(
                        "已清空屏幕喷漆",
                        format!("共移除 {n} 张残留喷漆"),
                        0xFF4655,
                    );
                }
                WheelCommand::ToggleMute => {
                    self.config.muted = !self.config.muted;
                    self.apply_config_change();
                    self.last_event = if self.config.muted { "已静音".into() } else { "已取消静音".into() };
                    self.push_toast(
                        if self.config.muted { "已静音" } else { "已取消静音" },
                        "可在设置页调整主音量",
                        0x007AFF,
                    );
                }
                WheelCommand::ToggleEnabled => {
                    self.enabled = !self.enabled;
                    self.apply_config_change();
                    self.push_toast(
                        if self.enabled { "lolPing 已启用" } else { "lolPing 已暂停" },
                        "可在系统托盘或热键随时切换",
                        if self.enabled { 0x34C759 } else { 0xFF9500 },
                    );
                }
            },
            SlotAction::Empty | SlotAction::SubWheel { .. } => {}
        }
    }
}
