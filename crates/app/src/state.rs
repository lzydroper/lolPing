use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use lolping_audio::SoundBank;
use lolping_core::catalog::{
    builtin_spray_by_id, emote_by_slug, ping_by_id, FALLBACK_TEXTURE, SPRAY_SOUND, TICK_SOUND,
};
use lolping_core::config::{AppConfig, CustomSprayItem};
use lolping_core::input_sm::{InputConfig, SmAction};
use lolping_core::spray::SprayQueue;
use lolping_core::wheel::{NavEvent, SlotAction, WheelCatalog, WheelCommand, WheelNavigator};
use lolping_win_hook::{raise_overlay_topmost, DisplayInfo, HookHandle, HookLatencyStats};

pub const MAX_ACTIVE_PINGS: usize = 60;
pub const MAX_ACTIVE_EMOTES: usize = 12;
pub const SPRAY_POP_ANIM_MS: u64 = 320;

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
    pub created_at: Instant,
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

pub fn resolve_emote_image(assets_dir: &Path, slug: &str) -> PathBuf {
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
    custom_sprays: &[CustomSprayItem],
) -> Option<PathBuf> {
    match action {
        SlotAction::Empty => None,
        SlotAction::Ping { ping_id } => {
            let def = ping_by_id(ping_id)?;
            let look = def.look(colorblind);
            Some(resolve_ping_texture(assets_dir, look.icon))
        }
        SlotAction::Emote { emote_ref } => Some(resolve_emote_image(assets_dir, emote_ref)),
        SlotAction::Spray { spray_id } => {
            Some(resolve_spray_image(assets_dir, spray_id, custom_sprays))
        }
        SlotAction::Command { .. } => Some(resolve_ping_texture(assets_dir, "pingwheel_visionclearedrender")),
        SlotAction::SubWheel { .. } => Some(resolve_ping_texture(assets_dir, "generic_ping")),
    }
}

pub fn slot_display_name(action: &SlotAction, custom_label: Option<&str>) -> String {
    if let Some(lbl) = custom_label {
        if !lbl.trim().is_empty() {
            return lbl.to_string();
        }
    }
    match action {
        SlotAction::Empty => "空槽位".into(),
        SlotAction::Ping { ping_id } => ping_by_id(ping_id)
            .map(|p| p.name_zh.to_string())
            .unwrap_or_else(|| ping_id.clone()),
        SlotAction::Emote { emote_ref } => emote_by_slug(emote_ref)
            .map(|e| e.name_zh.to_string())
            .unwrap_or_else(|| emote_ref.clone()),
        SlotAction::Spray { spray_id } => builtin_spray_by_id(spray_id)
            .map(|s| s.name_zh.to_string())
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
    pub nav: Option<(u32, WheelNavigator)>, // (display_id, navigator)
    pub active_pings: Vec<ActivePing>,
    pub active_emotes: Vec<ActiveEmote>,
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
            nav: None,
            active_pings: Vec::new(),
            active_emotes: Vec::new(),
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
        let _ = self.sprays.enforce_cap(self.config.spray.max_sprays);
        if let Some(h) = &self.hook {
            h.update_config(self.input_config());
        }
        match self.config.save_atomic(&self.config_path) {
            Ok(()) => self.config_notice = None,
            Err(e) => self.config_notice = Some(format!("保存配置失败: {e}")),
        }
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

    pub fn raise_overlay(&self, display_id: u32) {
        if let Some(&hwnd) = self.overlay_hwnds.get(&display_id) {
            raise_overlay_topmost(hwnd);
        }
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
        let now = self.now_ms();
        self.sprays
            .items()
            .iter()
            .any(|s| s.display_id == display_id && now.saturating_sub(s.created_ms) < SPRAY_POP_ANIM_MS)
    }

    /// Prunes expired pings, emotes, and sprays. Returns true if anything changed.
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
            .retain(|p| p.created_at.elapsed().as_secs_f32() < p.duration_s);
        if self.active_pings.len() != prev_pings {
            dirty = true;
        }

        let prev_emotes = self.active_emotes.len();
        self.active_emotes
            .retain(|e| e.created_at.elapsed().as_secs_f32() < e.duration_s);
        if self.active_emotes.len() != prev_emotes {
            dirty = true;
        }

        if !self.sprays.tick(now).is_empty() {
            dirty = true;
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
                let disp = self.display_at_phys(x, y).clone();
                self.raise_overlay(disp.index);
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
                    self.play_sound("sound:SRP_6", 0.7);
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
                if n > 0 {
                    self.play_sound("sound:SRP_6", 0.8);
                }
                self.last_event = format!("一键清屏：清除 {n} 张喷漆");
            }
            SmAction::Toggled { enabled } => {
                self.enabled = enabled;
                self.nav = None;
                self.play_sound(&format!("sound:{TICK_SOUND}"), 0.6);
                self.last_event = if enabled {
                    "全局已启用".into()
                } else {
                    "全局已暂停".into()
                };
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
        self.raise_overlay(display_id);
        let now = self.now_ms();
        match action {
            SlotAction::Ping { ping_id } => {
                if let Some(def) = ping_by_id(&ping_id) {
                    let look = def.look(self.config.colorblind_pings);
                    let art_paths: Vec<PathBuf> = look
                        .art
                        .iter()
                        .map(|n| resolve_ping_texture(&self.assets_dir, n))
                        .collect();
                    let is_allin = art_paths.len() == 2;
                    if self.active_pings.len() >= MAX_ACTIVE_PINGS {
                        self.active_pings.remove(0);
                    }
                    self.active_pings.push(ActivePing {
                        display_id,
                        x: anchor.0 as f32,
                        y: anchor.1 as f32,
                        color: look.color,
                        size_px: self.config.ping_size_px,
                        duration_s: self.config.ping_duration_s,
                        art_paths,
                        is_allin,
                        created_at: Instant::now(),
                    });
                    self.play_sound(&format!("sound:{}", def.sound), 1.0);
                    self.last_event = format!("信号 [{}] @ ({:.0}, {:.0})", def.name_zh, anchor.0, anchor.1);
                }
            }
            SlotAction::Emote { emote_ref } => {
                let img_path = resolve_emote_image(&self.assets_dir, &emote_ref);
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
                    if n > 0 {
                        self.play_sound("sound:SRP_6", 0.8);
                    }
                    self.last_event = format!("轮盘命令：清除 {n} 张喷漆");
                }
                WheelCommand::ToggleMute => {
                    self.config.muted = !self.config.muted;
                    self.apply_config_change();
                    self.last_event = if self.config.muted { "已静音".into() } else { "已取消静音".into() };
                }
                WheelCommand::ToggleEnabled => {
                    self.enabled = !self.enabled;
                    self.apply_config_change();
                }
            },
            SlotAction::Empty | SlotAction::SubWheel { .. } => {}
        }
    }
}
