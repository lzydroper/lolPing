use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

use crate::binding::{
    vk, Binding, BindingTarget, CancelPolicy, KeyChord, ModifierSpec, MouseButton, TriggerMode,
};
use crate::spray::SpraySettings;
use crate::wheel::{
    SlotAction, SubWheelOpenMode, WheelCatalog, WheelCommand, WheelDef, WheelId, WheelSlot,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiThemeMode {
    #[default]
    Light,
    Dark,
}

/// Number of supported clean custom emote entrance/idle effects (`v0..v5`, matching `main` commit `36f8830`).
pub const EMOTE_FX_COUNT: u8 = 6;

pub fn emote_fx_name_zh(fx: u8) -> &'static str {
    match fx {
        1 => "旋转入场",
        2 => "弹跳落地",
        3 => "闪光聚焦",
        4 => "钟摆摇曳",
        5 => "心跳脉动",
        _ => "默认弹出",
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomSprayItem {
    pub id: String,
    pub name: String,
    pub file_path: String,
    #[serde(default)]
    pub sound: Option<String>,
    /// Signature entrance/idle effect for custom emotes (`0..=5`; `None` or out-of-range plays `0`).
    #[serde(default)]
    pub fx: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default = "default_true")]
    pub enabled_on_start: bool,
    #[serde(default = "default_drag_threshold")]
    pub drag_threshold_px: i32,
    #[serde(default = "default_true")]
    pub pause_in_fullscreen: bool,
    #[serde(default)]
    pub skip_apps: Vec<String>,
    #[serde(default = "default_ping_size")]
    pub ping_size_px: f32,
    #[serde(default = "default_ping_duration")]
    pub ping_duration_s: f32,
    #[serde(default = "default_emote_size")]
    pub emote_size_px: f32,
    #[serde(default = "default_volume")]
    pub volume: f32,
    #[serde(default)]
    pub muted: bool,
    #[serde(default = "default_true")]
    pub tick_sound: bool,
    #[serde(default)]
    pub colorblind_pings: bool,
    #[serde(default)]
    pub keep_last_ping: bool,
    #[serde(default)]
    pub theme_mode: UiThemeMode,
    #[serde(default)]
    pub show_wheel_labels: bool,
    #[serde(default)]
    pub launch_at_startup: bool,
    #[serde(default)]
    pub spray: SpraySettings,
    #[serde(default)]
    pub custom_sprays: Vec<CustomSprayItem>,
    #[serde(default)]
    pub custom_pings: Vec<CustomSprayItem>,
    #[serde(default)]
    pub custom_emotes: Vec<CustomSprayItem>,
    #[serde(default = "default_wheels")]
    pub wheels: Vec<WheelDef>,
    #[serde(default = "default_bindings")]
    pub bindings: Vec<Binding>,
}

fn default_version() -> u32 {
    1
}
fn default_true() -> bool {
    true
}
fn default_drag_threshold() -> i32 {
    8
}
fn default_ping_size() -> f32 {
    110.0
}
fn default_ping_duration() -> f32 {
    3.2
}
fn default_emote_size() -> f32 {
    150.0
}
fn default_volume() -> f32 {
    0.7
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            version: default_version(),
            enabled_on_start: true,
            drag_threshold_px: default_drag_threshold(),
            pause_in_fullscreen: true,
            skip_apps: Vec::new(),
            ping_size_px: default_ping_size(),
            ping_duration_s: default_ping_duration(),
            emote_size_px: default_emote_size(),
            volume: default_volume(),
            muted: false,
            tick_sound: true,
            colorblind_pings: false,
            keep_last_ping: false,
            theme_mode: UiThemeMode::Light,
            show_wheel_labels: false,
            launch_at_startup: false,
            spray: SpraySettings::default(),
            custom_sprays: Vec::new(),
            custom_pings: Vec::new(),
            custom_emotes: Vec::new(),
            wheels: default_wheels(),
            bindings: default_bindings(),
        }
    }
}

impl AppConfig {
    pub fn normalized(mut self) -> Self {
        self.drag_threshold_px = self.drag_threshold_px.clamp(2, 48);
        self.ping_size_px = self.ping_size_px.clamp(60.0, 220.0);
        self.ping_duration_s = self.ping_duration_s.clamp(1.0, 8.0);
        self.emote_size_px = self.emote_size_px.clamp(80.0, 300.0);
        self.volume = self.volume.clamp(0.0, 1.0);
        self.spray = self.spray.normalized();
        for item in self
            .custom_pings
            .iter_mut()
            .chain(self.custom_sprays.iter_mut())
            .chain(self.custom_emotes.iter_mut())
        {
            if let Some(fx) = item.fx
                && (fx == 0 || fx >= EMOTE_FX_COUNT)
            {
                item.fx = None;
            }
            if let Some(snd) = &item.sound
                && snd.trim().is_empty()
            {
                item.sound = None;
            }
        }
        if self.wheels.is_empty() || WheelCatalog::new(self.wheels.clone()).validate().is_err() {
            self.wheels = default_wheels();
        }
        if self.bindings.is_empty() {
            self.bindings = default_bindings();
        }
        self
    }

    /// Parses and validates a TOML configuration strictly (used for user-triggered config imports).
    /// Rejects syntax errors, empty wheel lists, or invalid wheel DAGs (cycles / missing targets).
    pub fn parse_strict_toml(text: &str) -> Result<Self, String> {
        let parsed: Self =
            toml::from_str(text).map_err(|e| format!("TOML 配置格式错误: {e}"))?;
        if parsed.wheels.is_empty() {
            return Err("配置无效：至少需要一个轮盘".into());
        }
        if let Err(errs) = WheelCatalog::new(parsed.wheels.clone()).validate() {
            return Err(format!("轮盘配置校验失败（存在循环或缺失子轮盘）: {errs:?}"));
        }
        Ok(parsed.normalized())
    }

    pub fn catalog(&self) -> WheelCatalog {
        WheelCatalog::new(self.wheels.clone())
    }

    pub fn default_path() -> PathBuf {
        if let Ok(appdata) = std::env::var("APPDATA") {
            PathBuf::from(appdata).join("lolPing-rs").join("config.toml")
        } else {
            PathBuf::from("config.toml")
        }
    }

    /// Loads TOML configuration from `path`, falling back to defaults and backing up corrupt files.
    pub fn load_or_default(path: &Path) -> (Self, Option<String>) {
        if !path.exists() {
            return (Self::default().normalized(), None);
        }
        match std::fs::read_to_string(path) {
            Ok(text) => match toml::from_str::<Self>(&text) {
                Ok(cfg) => (cfg.normalized(), None),
                Err(err) => {
                    let bak = path.with_extension("bak.toml");
                    let _ = std::fs::copy(path, &bak);
                    (
                        Self::default().normalized(),
                        Some(format!(
                            "配置文件解析失败（已备份到 {}）：{}",
                            bak.display(),
                            err
                        )),
                    )
                }
            },
            Err(err) => (
                Self::default().normalized(),
                Some(format!("读取配置失败：{err}")),
            ),
        }
    }

    /// Atomically persists configuration via a sibling `.tmp` file + rename.
    pub fn save_atomic(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("create config dir: {e}"))?;
        }
        let text = toml::to_string_pretty(self).map_err(|e| format!("serialize toml: {e}"))?;
        let tmp = path.with_extension("toml.tmp");
        std::fs::write(&tmp, text).map_err(|e| format!("write temp config: {e}"))?;
        std::fs::rename(&tmp, path).map_err(|e| format!("rename config: {e}"))?;
        Ok(())
    }
}

/// Default heterogeneous setup:
/// - Main Ping Wheel (includes a Level-2 Sub-Wheel slot for quick Emotes/Sprays!)
/// - Sub-Wheel for Sprays & Commands (Clear Sprays)
/// - Dedicated Emote Wheel
pub fn default_wheels() -> Vec<WheelDef> {
    let ping_slot = |id: &str, label: &str| WheelSlot {
        label: Some(label.into()),
        accent_color: None,
        action: SlotAction::Ping {
            ping_id: id.into(),
        },
    };

    vec![
        WheelDef {
            id: WheelId::new("ping_main"),
            name: "信号轮盘".into(),
            size_px: 580.0,
            dead_zone_ratio: 0.287,
            slots: vec![
                ping_slot("danger", "撤退"),
                ping_slot("push", "推进"),
                ping_slot("omw", "正在路上"),
                ping_slot("allin", "全力进攻"),
                ping_slot("assist", "协助我"),
                ping_slot("needvision", "需要视野"),
                ping_slot("missing", "敌人不见了"),
                WheelSlot {
                    label: Some("喷漆 ▸".into()),
                    accent_color: Some(0xFF4655),
                    action: SlotAction::SubWheel {
                        wheel_id: WheelId::new("spray_sub"),
                        open_mode: SubWheelOpenMode::default(),
                    },
                },
            ],
            center_action: Some(SlotAction::Ping {
                ping_id: "generic".into(),
            }),
        },
        WheelDef {
            id: WheelId::new("spray_sub"),
            name: "喷漆轮盘".into(),
            size_px: 460.0,
            dead_zone_ratio: 0.287,
            slots: vec![
                WheelSlot {
                    label: Some("复活我，捷风！".into()),
                    accent_color: Some(0x38BDF8),
                    action: SlotAction::Spray {
                        spray_id: "val_revive_jett".into(),
                    },
                },
                WheelSlot {
                    label: Some("拿下！".into()),
                    accent_color: Some(0xFF4655),
                    action: SlotAction::Spray {
                        spray_id: "val_clutch".into(),
                    },
                },
                WheelSlot {
                    label: Some("皮蛋萌舞".into()),
                    accent_color: Some(0xA855F7),
                    action: SlotAction::Spray {
                        spray_id: "val_wingman_dance".into(),
                    },
                },
                WheelSlot {
                    label: Some("笑哭了".into()),
                    accent_color: Some(0xFACC15),
                    action: SlotAction::Spray {
                        spray_id: "val_laugh_cry".into(),
                    },
                },
                WheelSlot {
                    label: Some("乖狗狗".into()),
                    accent_color: Some(0x17E5B4),
                    action: SlotAction::Spray {
                        spray_id: "val_good_boy".into(),
                    },
                },
                WheelSlot {
                    label: Some("清空喷漆".into()),
                    accent_color: Some(0xFF4655),
                    action: SlotAction::Command {
                        command: WheelCommand::ClearAllSprays,
                    },
                },
            ],
            center_action: Some(SlotAction::Spray {
                spray_id: "val_valorant_logo".into(),
            }),
        },
    ]
}

pub fn default_bindings() -> Vec<Binding> {
    vec![
        Binding {
            id: "ping_alt_drag".into(),
            enabled: true,
            trigger: TriggerMode::KeyDrag {
                chord: KeyChord::mods_only(ModifierSpec::alt()),
                button: MouseButton::Left,
            },
            click_action: None,
            cancel: CancelPolicy::Auto,
            target: BindingTarget::OpenWheel {
                wheel_id: WheelId::new("ping_main"),
            },
        },
        Binding {
            id: "spray_win_rmb".into(),
            enabled: true,
            trigger: TriggerMode::KeyDrag {
                chord: KeyChord::mods_only(ModifierSpec::win()),
                button: MouseButton::Right,
            },
            click_action: Some(SlotAction::Spray {
                spray_id: "val_revive_jett".into(),
            }),
            cancel: CancelPolicy::Auto,
            target: BindingTarget::OpenWheel {
                wheel_id: WheelId::new("spray_sub"),
            },
        },
        Binding {
            id: "toggle_enabled".into(),
            enabled: true,
            trigger: TriggerMode::InstantHotkey {
                chord: KeyChord::new(
                    ModifierSpec {
                        ctrl: crate::binding::ModifierSide::Any,
                        alt: crate::binding::ModifierSide::Any,
                        ..ModifierSpec::none()
                    },
                    0x50, // P
                ),
            },
            click_action: None,
            cancel: CancelPolicy::Auto,
            target: BindingTarget::ToggleEnabled,
        },
        Binding {
            id: "erase_spray_at_cursor".into(),
            enabled: true,
            trigger: TriggerMode::KeyClick {
                chord: KeyChord::mods_only(ModifierSpec::alt()),
                button: MouseButton::Middle,
            },
            click_action: None,
            cancel: CancelPolicy::Auto,
            target: BindingTarget::EraseSprayAtCursor,
        },
        Binding {
            id: "clear_sprays".into(),
            enabled: true,
            trigger: TriggerMode::InstantHotkey {
                chord: KeyChord::new(
                    ModifierSpec {
                        ctrl: crate::binding::ModifierSide::Any,
                        alt: crate::binding::ModifierSide::Any,
                        ..ModifierSpec::none()
                    },
                    vk::BACK,
                ),
            },
            click_action: None,
            cancel: CancelPolicy::Auto,
            target: BindingTarget::ClearAllSprays,
        },
    ]
}
