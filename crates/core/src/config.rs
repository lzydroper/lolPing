use serde::{Deserialize, Serialize};

use crate::binding::{
    vk, Binding, BindingTarget, CancelPolicy, KeyChord, ModifierSpec, MouseButton, TriggerMode,
};
use crate::spray::SpraySettings;
use crate::wheel::{
    SlotAction, SubWheelOpenMode, WheelCatalog, WheelCommand, WheelDef, WheelId, WheelSlot,
};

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
    #[serde(default = "default_volume")]
    pub volume: f32,
    #[serde(default)]
    pub muted: bool,
    #[serde(default = "default_true")]
    pub tick_sound: bool,
    #[serde(default)]
    pub colorblind_pings: bool,
    #[serde(default)]
    pub spray: SpraySettings,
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
            volume: default_volume(),
            muted: false,
            tick_sound: true,
            colorblind_pings: false,
            spray: SpraySettings::default(),
            wheels: default_wheels(),
            bindings: default_bindings(),
        }
    }
}

impl AppConfig {
    pub fn normalized(mut self) -> Self {
        self.drag_threshold_px = self.drag_threshold_px.clamp(2, 48);
        self.volume = self.volume.clamp(0.0, 1.0);
        self.spray = self.spray.normalized();
        if self.wheels.is_empty() {
            self.wheels = default_wheels();
        }
        if self.bindings.is_empty() {
            self.bindings = default_bindings();
        }
        self
    }

    pub fn catalog(&self) -> WheelCatalog {
        WheelCatalog::new(self.wheels.clone())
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
            size_px: 540.0,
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
                    accent_color: Some(0xFF8A3FFC),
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
            size_px: 440.0,
            dead_zone_ratio: 0.287,
            slots: vec![
                WheelSlot {
                    label: Some("喷漆 1".into()),
                    accent_color: None,
                    action: SlotAction::Spray {
                        spray_id: "default_missing".into(),
                    },
                },
                WheelSlot {
                    label: Some("捂脸".into()),
                    accent_color: None,
                    action: SlotAction::Emote {
                        emote_ref: "facepalm".into(),
                    },
                },
                WheelSlot {
                    label: Some("弱爆".into()),
                    accent_color: None,
                    action: SlotAction::Emote {
                        emote_ref: "unworthy_cn".into(),
                    },
                },
                WheelSlot {
                    label: Some("清空喷漆".into()),
                    accent_color: Some(0xFFFF3B55),
                    action: SlotAction::Command {
                        command: WheelCommand::ClearAllSprays,
                    },
                },
            ],
            center_action: None,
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
                spray_id: "default_missing".into(),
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
