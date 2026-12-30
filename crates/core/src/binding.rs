use serde::{Deserialize, Serialize};
use std::collections::HashSet;

use crate::wheel::{SlotAction, WheelId};

/// Windows virtual-key constants used by the platform-independent state machine.
pub mod vk {
    pub const BACK: u32 = 0x08;
    pub const TAB: u32 = 0x09;
    pub const SHIFT: u32 = 0x10;
    pub const CONTROL: u32 = 0x11;
    pub const MENU: u32 = 0x12; // Alt
    pub const CAPITAL: u32 = 0x14; // CapsLock
    pub const ESCAPE: u32 = 0x1B;
    pub const LWIN: u32 = 0x5B;
    pub const RWIN: u32 = 0x5C;
    pub const LSHIFT: u32 = 0xA0;
    pub const RSHIFT: u32 = 0xA1;
    pub const LCONTROL: u32 = 0xA2;
    pub const RCONTROL: u32 = 0xA3;
    pub const LMENU: u32 = 0xA4;
    pub const RMENU: u32 = 0xA5;
    /// Harmless mask key injected before Alt/Win key-up to suppress Windows menu/Start activation.
    pub const NONAME_MASK: u32 = 0xFC;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MouseButton {
    Left,
    Right,
    Middle,
    X1,
    X2,
}

/// Side-aware modifier specification.
/// Each modifier family can require either side (`Any`) or a specific physical side (`Left` / `Right`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct ModifierSpec {
    #[serde(default)]
    pub ctrl: ModifierSide,
    #[serde(default)]
    pub alt: ModifierSide,
    #[serde(default)]
    pub shift: ModifierSide,
    #[serde(default)]
    pub win: ModifierSide,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModifierSide {
    #[default]
    None,
    Any,
    Left,
    Right,
}

/// Snapshot of physical modifier keys currently held down.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ModifiersDown {
    pub lctrl: bool,
    pub rctrl: bool,
    pub lalt: bool,
    pub ralt: bool,
    pub lshift: bool,
    pub rshift: bool,
    pub lwin: bool,
    pub rwin: bool,
}

impl ModifiersDown {
    pub fn any_ctrl(self) -> bool {
        self.lctrl || self.rctrl
    }
    pub fn any_alt(self) -> bool {
        self.lalt || self.ralt
    }
    pub fn any_shift(self) -> bool {
        self.lshift || self.rshift
    }
    pub fn any_win(self) -> bool {
        self.lwin || self.rwin
    }
    pub fn is_empty(self) -> bool {
        !(self.any_ctrl() || self.any_alt() || self.any_shift() || self.any_win())
    }
    pub fn has_menu_key(self) -> bool {
        self.any_alt() || self.any_win()
    }
    pub fn from_key_table(table: &[bool; 256]) -> Self {
        Self {
            lctrl: table[vk::LCONTROL as usize] || table[vk::CONTROL as usize],
            rctrl: table[vk::RCONTROL as usize],
            lalt: table[vk::LMENU as usize] || table[vk::MENU as usize],
            ralt: table[vk::RMENU as usize],
            lshift: table[vk::LSHIFT as usize] || table[vk::SHIFT as usize],
            rshift: table[vk::RSHIFT as usize],
            lwin: table[vk::LWIN as usize],
            rwin: table[vk::RWIN as usize],
        }
    }
}

impl ModifierSide {
    fn matches(self, left: bool, right: bool) -> bool {
        match self {
            ModifierSide::None => !left && !right,
            ModifierSide::Any => left || right,
            ModifierSide::Left => left && !right,
            ModifierSide::Right => right && !left,
        }
    }

    fn is_required(self) -> bool {
        !matches!(self, ModifierSide::None)
    }

    fn overlaps(self, other: Self) -> bool {
        match (self, other) {
            (ModifierSide::None, ModifierSide::None) => true,
            (ModifierSide::None, _) | (_, ModifierSide::None) => false,
            (ModifierSide::Any, _) | (_, ModifierSide::Any) => true,
            (a, b) => a == b,
        }
    }
}

impl ModifierSpec {
    pub const fn none() -> Self {
        Self {
            ctrl: ModifierSide::None,
            alt: ModifierSide::None,
            shift: ModifierSide::None,
            win: ModifierSide::None,
        }
    }

    pub const fn alt() -> Self {
        Self {
            alt: ModifierSide::Any,
            ..Self::none()
        }
    }

    pub const fn ctrl() -> Self {
        Self {
            ctrl: ModifierSide::Any,
            ..Self::none()
        }
    }

    pub const fn win() -> Self {
        Self {
            win: ModifierSide::Any,
            ..Self::none()
        }
    }

    pub fn is_empty(self) -> bool {
        !(self.ctrl.is_required()
            || self.alt.is_required()
            || self.shift.is_required()
            || self.win.is_required())
    }

    /// Exact modifier match: prevents `Ctrl+Alt+Drag` from accidentally firing an `Alt+Drag` binding.
    pub fn matches_exact(self, down: ModifiersDown) -> bool {
        self.ctrl.matches(down.lctrl, down.rctrl)
            && self.alt.matches(down.lalt, down.ralt)
            && self.shift.matches(down.lshift, down.rshift)
            && self.win.matches(down.lwin, down.rwin)
    }

    pub fn contains_vk(self, code: u32) -> bool {
        match code {
            vk::LCONTROL | vk::CONTROL => matches!(self.ctrl, ModifierSide::Any | ModifierSide::Left),
            vk::RCONTROL => matches!(self.ctrl, ModifierSide::Any | ModifierSide::Right),
            vk::LMENU | vk::MENU => matches!(self.alt, ModifierSide::Any | ModifierSide::Left),
            vk::RMENU => matches!(self.alt, ModifierSide::Any | ModifierSide::Right),
            vk::LSHIFT | vk::SHIFT => matches!(self.shift, ModifierSide::Any | ModifierSide::Left),
            vk::RSHIFT => matches!(self.shift, ModifierSide::Any | ModifierSide::Right),
            vk::LWIN => matches!(self.win, ModifierSide::Any | ModifierSide::Left),
            vk::RWIN => matches!(self.win, ModifierSide::Any | ModifierSide::Right),
            _ => false,
        }
    }

    pub fn specificity(self) -> u8 {
        let mut s = 0u8;
        for m in [self.ctrl, self.alt, self.shift, self.win] {
            match m {
                ModifierSide::None => {}
                ModifierSide::Any => s += 1,
                ModifierSide::Left | ModifierSide::Right => s += 2,
            }
        }
        s
    }

    pub fn overlaps(self, other: Self) -> bool {
        self.ctrl.overlaps(other.ctrl)
            && self.alt.overlaps(other.alt)
            && self.shift.overlaps(other.shift)
            && self.win.overlaps(other.win)
    }
}

pub fn is_modifier_vk(code: u32) -> bool {
    matches!(
        code,
        vk::SHIFT
            | vk::CONTROL
            | vk::MENU
            | vk::LWIN
            | vk::RWIN
            | vk::LSHIFT
            | vk::RSHIFT
            | vk::LCONTROL
            | vk::RCONTROL
            | vk::LMENU
            | vk::RMENU
    )
}

pub fn is_menu_modifier_vk(code: u32) -> bool {
    matches!(code, vk::MENU | vk::LMENU | vk::RMENU | vk::LWIN | vk::RWIN)
}

/// A keyboard chord: zero or more modifiers plus an optional non-modifier virtual key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct KeyChord {
    #[serde(default)]
    pub mods: ModifierSpec,
    /// Optional non-modifier key (e.g. `0x47` for 'G', `0x14` for CapsLock).
    /// When `None`, the chord is modifier-only (e.g. `Alt`, `LWin`, `Ctrl+Shift`).
    #[serde(default)]
    pub key: Option<u32>,
}

impl KeyChord {
    pub const fn mods_only(mods: ModifierSpec) -> Self {
        Self { mods, key: None }
    }

    pub const fn key_only(vk_code: u32) -> Self {
        Self {
            mods: ModifierSpec::none(),
            key: Some(vk_code),
        }
    }

    pub const fn new(mods: ModifierSpec, vk_code: u32) -> Self {
        Self {
            mods,
            key: Some(vk_code),
        }
    }

    pub fn is_empty(self) -> bool {
        self.mods.is_empty() && self.key.is_none()
    }

    /// True if this chord is a single non-modifier key (needs tap-through holdback so typing still works).
    pub fn is_bare_custom_key(self) -> bool {
        self.mods.is_empty() && self.key.is_some()
    }

    pub fn is_held(self, mods_down: ModifiersDown, key_down: &[bool; 256], shortcut_vk: u32) -> bool {
        if self.is_empty() {
            return false;
        }
        if !self.mods.matches_exact(mods_down) {
            return false;
        }
        match self.key {
            Some(k) => (k as usize) < 256 && key_down[k as usize] && k != shortcut_vk,
            None => true,
        }
    }

    pub fn involves_vk(self, code: u32) -> bool {
        self.mods.contains_vk(code) || self.key == Some(code)
    }

    pub fn specificity(self) -> u8 {
        self.mods.specificity() + if self.key.is_some() { 3 } else { 0 }
    }
}

/// How a binding is activated.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum TriggerMode {
    /// Hold a keyboard chord (e.g. `Alt`, `LWin`, `Ctrl+Shift`, or custom key) and drag with any mouse button (including RMB).
    KeyDrag {
        chord: KeyChord,
        button: MouseButton,
    },
    /// Press and drag directly with a mouse button (e.g. RMB, Middle, X1, X2). Short click replays cleanly.
    MouseDrag {
        button: MouseButton,
    },
    /// Hold a keyboard chord to open the wheel at cursor; move mouse to pick; release chord to fire.
    KeyHold {
        chord: KeyChord,
    },
    /// Tap a keyboard chord to toggle wheel open; click confirm button or tap again to fire.
    KeyToggle {
        chord: KeyChord,
        #[serde(default = "default_confirm_button")]
        confirm_button: MouseButton,
    },
    /// Press a mouse button while holding a keyboard chord (e.g. `Alt + Middle Click`) to fire immediately.
    KeyClick {
        chord: KeyChord,
        button: MouseButton,
    },
    /// Instant fire on key-down (for quick spray, clear all sprays, global pause toggle).
    InstantHotkey {
        chord: KeyChord,
    },
}

fn default_confirm_button() -> MouseButton {
    MouseButton::Left
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CancelPolicy {
    /// Automatically picks a non-conflicting cancel button:
    /// if drag/confirm button is Right, cancel is Left + Esc; otherwise Right + Esc.
    #[default]
    Auto,
    Custom {
        buttons: Vec<MouseButton>,
        key: Option<u32>,
    },
}

impl CancelPolicy {
    pub fn cancel_mouse_buttons(&self, active_drag_btn: Option<MouseButton>) -> Vec<MouseButton> {
        match self {
            CancelPolicy::Auto => match active_drag_btn {
                Some(MouseButton::Right) => vec![MouseButton::Left],
                _ => vec![MouseButton::Right],
            },
            CancelPolicy::Custom { buttons, .. } => buttons.clone(),
        }
    }

    pub fn cancel_key(&self) -> Option<u32> {
        match self {
            CancelPolicy::Auto => Some(vk::ESCAPE),
            CancelPolicy::Custom { key, .. } => *key,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "target", rename_all = "snake_case")]
pub enum BindingTarget {
    OpenWheel { wheel_id: WheelId },
    QuickAction { action: SlotAction },
    EraseSprayAtCursor,
    ClearAllSprays,
    ToggleEnabled,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Binding {
    pub id: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub trigger: TriggerMode,
    /// Optional action executed when a drag binding is clicked without exceeding `drag_threshold_px`.
    /// When `None`, the short click is replayed transparently to the underlying app.
    #[serde(default)]
    pub click_action: Option<SlotAction>,
    #[serde(default)]
    pub cancel: CancelPolicy,
    pub target: BindingTarget,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BindingConflict {
    pub first_id: String,
    pub second_id: String,
    pub reason: String,
}

/// Detects overlapping/ambiguous trigger definitions across enabled bindings.
pub fn detect_conflicts(bindings: &[Binding]) -> Vec<BindingConflict> {
    let mut conflicts = Vec::new();
    let mut seen_ids = HashSet::new();
    for b in bindings {
        if !seen_ids.insert(b.id.as_str()) {
            conflicts.push(BindingConflict {
                first_id: b.id.clone(),
                second_id: b.id.clone(),
                reason: "duplicate binding id".into(),
            });
        }
    }

    let enabled: Vec<&Binding> = bindings.iter().filter(|b| b.enabled).collect();
    for i in 0..enabled.len() {
        for j in (i + 1)..enabled.len() {
            let a = enabled[i];
            let b = enabled[j];
            if triggers_conflict(&a.trigger, &b.trigger) {
                conflicts.push(BindingConflict {
                    first_id: a.id.clone(),
                    second_id: b.id.clone(),
                    reason: format!("overlapping triggers: {:?} vs {:?}", a.trigger, b.trigger),
                });
            }
        }
    }
    conflicts
}

fn chords_overlap(a: KeyChord, b: KeyChord) -> bool {
    a.key == b.key && a.mods.overlaps(b.mods)
}

fn triggers_conflict(a: &TriggerMode, b: &TriggerMode) -> bool {
    use TriggerMode::*;
    match (a, b) {
        (KeyDrag { chord: ca, button: ba }, KeyDrag { chord: cb, button: bb })
        | (KeyClick { chord: ca, button: ba }, KeyClick { chord: cb, button: bb })
        | (KeyDrag { chord: ca, button: ba }, KeyClick { chord: cb, button: bb })
        | (KeyClick { chord: ca, button: ba }, KeyDrag { chord: cb, button: bb }) => {
            ba == bb && chords_overlap(*ca, *cb)
        }
        (MouseDrag { button: ba }, MouseDrag { button: bb }) => ba == bb,
        (KeyHold { chord: ca }, KeyHold { chord: cb })
        | (KeyToggle { chord: ca, .. }, KeyToggle { chord: cb, .. })
        | (InstantHotkey { chord: ca }, InstantHotkey { chord: cb })
        | (KeyHold { chord: ca }, KeyToggle { chord: cb, .. })
        | (KeyToggle { chord: ca, .. }, KeyHold { chord: cb })
        | (KeyHold { chord: ca }, InstantHotkey { chord: cb })
        | (InstantHotkey { chord: ca }, KeyHold { chord: cb })
        | (KeyToggle { chord: ca, .. }, InstantHotkey { chord: cb })
        | (InstantHotkey { chord: ca }, KeyToggle { chord: cb, .. }) => chords_overlap(*ca, *cb),
        _ => false,
    }
}

pub fn mouse_button_label(btn: MouseButton) -> &'static str {
    match btn {
        MouseButton::Left => "左键",
        MouseButton::Right => "右键",
        MouseButton::Middle => "中键",
        MouseButton::X1 => "侧键4",
        MouseButton::X2 => "侧键5",
    }
}

pub fn vk_label(code: u32) -> String {
    match code {
        vk::BACK => "Backspace".into(),
        vk::TAB => "Tab".into(),
        vk::CAPITAL => "CapsLock".into(),
        vk::ESCAPE => "Esc".into(),
        0x20 => "Space".into(),
        0x30..=0x39 => ((code as u8) as char).to_string(),
        0x41..=0x5A => ((code as u8) as char).to_string(),
        0x70..=0x7B => format!("F{}", code - 0x6F),
        0xC0 => "`".into(),
        _ => format!("VK(0x{code:02X})"),
    }
}

pub fn format_chord(chord: KeyChord) -> String {
    let mut parts: Vec<String> = Vec::new();
    let push_mod = |parts: &mut Vec<String>, side: ModifierSide, name: &str| match side {
        ModifierSide::None => {}
        ModifierSide::Any => parts.push(name.into()),
        ModifierSide::Left => parts.push(format!("L{name}")),
        ModifierSide::Right => parts.push(format!("R{name}")),
    };
    push_mod(&mut parts, chord.mods.ctrl, "Ctrl");
    push_mod(&mut parts, chord.mods.alt, "Alt");
    push_mod(&mut parts, chord.mods.shift, "Shift");
    push_mod(&mut parts, chord.mods.win, "Win");
    if let Some(k) = chord.key {
        parts.push(vk_label(k));
    }
    if parts.is_empty() {
        "未设置".into()
    } else {
        parts.join(" + ")
    }
}

pub fn format_trigger(t: &TriggerMode) -> String {
    match t {
        TriggerMode::KeyDrag { chord, button } => {
            format!("{} + {}拖", format_chord(*chord), mouse_button_label(*button))
        }
        TriggerMode::MouseDrag { button } => format!("按住{}拖", mouse_button_label(*button)),
        TriggerMode::KeyHold { chord } => format!("按住 {}", format_chord(*chord)),
        TriggerMode::KeyToggle { chord, confirm_button } => {
            format!(
                "点按 {}（{}确认）",
                format_chord(*chord),
                mouse_button_label(*confirm_button)
            )
        }
        TriggerMode::KeyClick { chord, button } => {
            format!("{} + {}点击", format_chord(*chord), mouse_button_label(*button))
        }
        TriggerMode::InstantHotkey { chord } => format_chord(*chord),
    }
}

