use std::collections::HashSet;

use crate::binding::{
    is_menu_modifier_vk, is_modifier_vk, vk, Binding, BindingTarget, ModifiersDown,
    MouseButton, TriggerMode,
};
use crate::wheel::{SlotAction, WheelId};

pub const WATCHDOG_MS: u64 = 10_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputKind {
    MouseDown(MouseButton),
    MouseUp(MouseButton),
    MouseMove,
    KeyDown(u32),
    KeyUp(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InputEvent {
    pub kind: InputKind,
    pub x: i32,
    pub y: i32,
    pub self_injected: bool,
    pub time_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InjectEvent {
    MouseDown(MouseButton),
    MouseUp(MouseButton),
    KeyDown(u32),
    KeyUp(u32),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SmAction {
    WheelOpen {
        wheel_id: WheelId,
        x: i32,
        y: i32,
    },
    WheelMove {
        x: i32,
        y: i32,
    },
    WheelRelease {
        x: i32,
        y: i32,
    },
    WheelCancel,
    QuickAction {
        action: SlotAction,
        x: i32,
        y: i32,
    },
    EraseSprayAt {
        x: i32,
        y: i32,
    },
    ClearAllSprays,
    Toggled {
        enabled: bool,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StepResult {
    pub swallow: bool,
    pub actions: Vec<SmAction>,
    pub injects: Vec<InjectEvent>,
}

#[derive(Debug, Clone)]
pub struct InputConfig {
    pub enabled: bool,
    pub drag_threshold_px: i32,
    pub game_check: bool,
    pub skip_apps: Vec<String>,
    pub mask_menu_keys: bool,
    pub bindings: Vec<Binding>,
}

impl Default for InputConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            drag_threshold_px: 8,
            game_check: true,
            skip_apps: Vec::new(),
            mask_menu_keys: true,
            bindings: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActiveTriggerKind {
    Drag,
    KeyHold,
    KeyToggle { confirm_button: MouseButton },
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum GestureState {
    Idle,
    PendingDrag {
        binding_idx: usize,
        button: MouseButton,
        origin_x: i32,
        origin_y: i32,
        last_ms: u64,
    },
    WheelOpen {
        binding_idx: usize,
        kind: ActiveTriggerKind,
        drag_button: Option<MouseButton>,
        cancel_buttons: Vec<MouseButton>,
        cancel_key: Option<u32>,
        origin_x: i32,
        origin_y: i32,
        last_ms: u64,
    },
}

pub trait EnvironmentProbe {
    fn is_fullscreen_at(&self, _x: i32, _y: i32) -> bool {
        false
    }
    fn foreground_app_stem(&self) -> Option<String> {
        None
    }
}

#[derive(Default)]
pub struct NoopProbe;
impl EnvironmentProbe for NoopProbe {}

fn normalize_stem(s: &str) -> String {
    let trimmed = s.trim().to_ascii_lowercase();
    trimmed
        .strip_suffix(".exe")
        .unwrap_or(&trimmed)
        .to_string()
}

pub struct InputStateMachine {
    cfg: InputConfig,
    skip_stems: Vec<String>,
    enabled: bool,
    suspended: bool,
    state: GestureState,
    key_down: [bool; 256],
    /// Mouse buttons whose `Down` we swallowed and whose matching `Up` must still be swallowed.
    swallowed_mouse_ups: HashSet<MouseButton>,
    /// Keys whose `Down` we swallowed and whose matching `Up` must still be swallowed.
    swallowed_key_ups: HashSet<u32>,
    /// Single custom key currently held back waiting to see if it becomes a drag/chord or lone tap.
    held_back_vk: Option<u32>,
    /// Held-back key that was flushed during fast typing; let repeats and key-up pass through.
    typed_vk: Option<u32>,
    /// Custom trigger key pressed while a modifier was held (e.g. Ctrl+G): treat as external shortcut.
    shortcut_vk: Option<u32>,
    /// Non-modifier key pressed while a modifier trigger is held (e.g. Win+L, Alt+Tab).
    foreign_key: bool,
    /// Need to inject VK_NONAME before releasing Alt/Win because a gesture/hotkey was consumed.
    need_mask: bool,
    last_x: i32,
    last_y: i32,
}

impl InputStateMachine {
    pub fn new(cfg: InputConfig) -> Self {
        let mut sm = Self {
            skip_stems: Vec::new(),
            enabled: cfg.enabled,
            suspended: false,
            state: GestureState::Idle,
            key_down: [false; 256],
            swallowed_mouse_ups: HashSet::new(),
            swallowed_key_ups: HashSet::new(),
            held_back_vk: None,
            typed_vk: None,
            shortcut_vk: None,
            foreign_key: false,
            need_mask: false,
            last_x: 0,
            last_y: 0,
            cfg: InputConfig::default(),
        };
        sm.set_config(cfg);
        sm
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub fn is_idle(&self) -> bool {
        matches!(self.state, GestureState::Idle)
    }

    pub fn debug_summary(&self) -> String {
        let m = self.mods_down();
        format!(
            "en={} susp={} state={:?} foreign={} mods(C={},A={},S={},W={})",
            self.enabled,
            self.suspended,
            self.state,
            self.foreign_key,
            m.any_ctrl(),
            m.any_alt(),
            m.any_shift(),
            m.any_win()
        )
    }

    pub fn set_config(&mut self, cfg: InputConfig) -> StepResult {
        let mut res = StepResult::default();
        self.cancel_gesture(&mut res);
        self.skip_stems = cfg.skip_apps.iter().map(|s| normalize_stem(s)).collect();
        self.enabled = cfg.enabled;
        self.cfg = cfg;
        res
    }

    pub fn set_enabled(&mut self, on: bool) -> StepResult {
        let mut res = StepResult::default();
        if self.enabled == on {
            return res;
        }
        self.enabled = on;
        if !on {
            self.cancel_gesture(&mut res);
        }
        res
    }

    pub fn set_suspended(&mut self, on: bool) -> StepResult {
        let mut res = StepResult::default();
        self.suspended = on;
        if on {
            self.cancel_gesture(&mut res);
        }
        res
    }

    /// Resyncs physical key states against OS truth (recovers from missed key-ups like Win+L / UAC).
    pub fn sync_key_states<F: Fn(u32) -> bool>(&mut self, is_down_in_os: F) {
        for code in 0..256u32 {
            if self.key_down[code as usize]
                && !self.swallowed_key_ups.contains(&code)
                && !is_down_in_os(code)
            {
                self.key_down[code as usize] = false;
                if self.held_back_vk == Some(code) {
                    self.held_back_vk = None;
                }
                if self.typed_vk == Some(code) {
                    self.typed_vk = None;
                }
                if self.shortcut_vk == Some(code) {
                    self.shortcut_vk = None;
                }
            }
        }
        if ModifiersDown::from_key_table(&self.key_down).is_empty() {
            self.foreign_key = false;
            self.need_mask = false;
        }
    }

    pub fn tick(&mut self, now_ms: u64) -> StepResult {
        let mut res = StepResult::default();
        let last_ms = match self.state {
            GestureState::Idle => return res,
            GestureState::PendingDrag { last_ms, .. } | GestureState::WheelOpen { last_ms, .. } => {
                last_ms
            }
        };
        if now_ms.saturating_sub(last_ms) >= WATCHDOG_MS {
            self.cancel_gesture(&mut res);
        }
        res
    }

    pub fn on_event(&mut self, ev: InputEvent, probe: &dyn EnvironmentProbe) -> StepResult {
        let mut res = StepResult::default();
        if ev.self_injected {
            return res;
        }
        match ev.kind {
            InputKind::MouseMove => {
                self.last_x = ev.x;
                self.last_y = ev.y;
                self.on_mouse_move(ev, &mut res);
            }
            InputKind::MouseDown(btn) => {
                self.last_x = ev.x;
                self.last_y = ev.y;
                self.on_mouse_down(btn, ev, probe, &mut res);
            }
            InputKind::MouseUp(btn) => {
                self.last_x = ev.x;
                self.last_y = ev.y;
                self.on_mouse_up(btn, ev, &mut res);
            }
            InputKind::KeyDown(code) => {
                self.on_key_down(code, ev, probe, &mut res);
            }
            InputKind::KeyUp(code) => {
                self.on_key_up(code, ev, &mut res);
            }
        }
        res
    }

    fn mods_down(&self) -> ModifiersDown {
        ModifiersDown::from_key_table(&self.key_down)
    }

    fn in_skipped_app(&self, probe: &dyn EnvironmentProbe) -> bool {
        if self.skip_stems.is_empty() {
            return false;
        }
        probe
            .foreground_app_stem()
            .map(|s| {
                let stem = normalize_stem(&s);
                self.skip_stems.iter().any(|x| x == &stem)
            })
            .unwrap_or(false)
    }

    fn is_active(&self, probe: &dyn EnvironmentProbe) -> bool {
        self.enabled && !self.suspended && !self.in_skipped_app(probe)
    }

    fn mark_swallow_menu(&mut self) {
        if self.cfg.mask_menu_keys && self.mods_down().has_menu_key() {
            self.need_mask = true;
        }
    }

    fn cancel_gesture(&mut self, res: &mut StepResult) {
        let was_open = matches!(self.state, GestureState::WheelOpen { .. });
        self.state = GestureState::Idle;
        if was_open {
            res.actions.push(SmAction::WheelCancel);
        }
    }

    fn is_bare_custom_trigger_vk(&self, code: u32) -> bool {
        if is_modifier_vk(code) {
            return false;
        }
        self.cfg.bindings.iter().any(|b| {
            b.enabled
                && match &b.trigger {
                    TriggerMode::KeyDrag { chord, .. }
                    | TriggerMode::KeyClick { chord, .. }
                    | TriggerMode::KeyHold { chord }
                    | TriggerMode::KeyToggle { chord, .. } => {
                        chord.is_bare_custom_key() && chord.key == Some(code)
                    }
                    _ => false,
                }
        })
    }

    fn any_modifier_trigger_held(&self) -> bool {
        let mods = self.mods_down();
        if mods.is_empty() {
            return false;
        }
        self.cfg.bindings.iter().any(|b| {
            b.enabled
                && match &b.trigger {
                    TriggerMode::KeyDrag { chord, .. }
                    | TriggerMode::KeyClick { chord, .. }
                    | TriggerMode::KeyHold { chord }
                    | TriggerMode::KeyToggle { chord, .. } => {
                        !chord.mods.is_empty() && chord.mods.matches_exact(mods)
                    }
                    _ => false,
                }
        })
    }

    fn flush_held_back(&mut self, next_vk: u32, res: &mut StepResult) {
        if let Some(hb) = self.held_back_vk.take() {
            if hb != vk::CAPITAL {
                res.injects.push(InjectEvent::KeyDown(hb));
                self.swallowed_key_ups.remove(&hb);
                self.typed_vk = Some(hb);
                // Re-emit next_vk after hb so fast typing preserves key order.
                res.injects.push(InjectEvent::KeyDown(next_vk));
                res.swallow = true;
            }
        }
    }

    fn find_best_chord_binding<F>(&self, predicate: F) -> Option<usize>
    where
        F: Fn(&Binding, ModifiersDown) -> Option<u8>,
    {
        let mods = self.mods_down();
        self.cfg
            .bindings
            .iter()
            .enumerate()
            .filter(|(_, b)| b.enabled)
            .filter_map(|(idx, b)| predicate(b, mods).map(|spec| (idx, spec)))
            .max_by_key(|(_, spec)| *spec)
            .map(|(idx, _)| idx)
    }

    fn on_key_down(
        &mut self,
        code: u32,
        ev: InputEvent,
        probe: &dyn EnvironmentProbe,
        res: &mut StepResult,
    ) {
        if code >= 256 {
            return;
        }
        let repeat = self.key_down[code as usize];
        self.key_down[code as usize] = true;

        if self.suspended {
            return;
        }

        // 1. ToggleEnabled instant hotkey works even when disabled or in a skipped app.
        if !repeat {
            if let Some(idx) = self.find_best_chord_binding(|b, mods| match (&b.target, &b.trigger) {
                (BindingTarget::ToggleEnabled, TriggerMode::InstantHotkey { chord })
                    if chord.key == Some(code) && chord.mods.matches_exact(mods) =>
                {
                    Some(chord.specificity())
                }
                _ => None,
            }) {
                let _ = idx;
                self.enabled = !self.enabled;
                if !self.enabled {
                    self.cancel_gesture(res);
                }
                self.swallowed_key_ups.insert(code);
                self.mark_swallow_menu();
                res.swallow = true;
                res.actions.push(SmAction::Toggled {
                    enabled: self.enabled,
                });
                return;
            }
        }

        // 2. If wheel is open, check cancel key or KeyToggle confirm.
        if let GestureState::WheelOpen {
            binding_idx,
            kind,
            cancel_key,
            ..
        } = &self.state
        {
            if *cancel_key == Some(code) {
                self.cancel_gesture(res);
                self.swallowed_key_ups.insert(code);
                self.mark_swallow_menu();
                res.swallow = true;
                return;
            }
            if !repeat && matches!(kind, ActiveTriggerKind::KeyToggle { .. }) {
                let b = &self.cfg.bindings[*binding_idx];
                if let TriggerMode::KeyToggle { chord, .. } = &b.trigger {
                    if chord.key == Some(code) && chord.mods.matches_exact(self.mods_down()) {
                        self.state = GestureState::Idle;
                        self.swallowed_key_ups.insert(code);
                        self.mark_swallow_menu();
                        res.swallow = true;
                        res.actions.push(SmAction::WheelRelease {
                            x: self.last_x,
                            y: self.last_y,
                        });
                        return;
                    }
                }
            }
        }

        if !self.is_active(probe) {
            return;
        }

        // 3. Check InstantHotkey bindings (QuickAction, ClearAllSprays).
        if !repeat {
            if let Some(idx) = self.find_best_chord_binding(|b, mods| match &b.trigger {
                TriggerMode::InstantHotkey { chord }
                    if !matches!(b.target, BindingTarget::ToggleEnabled)
                        && chord.key == Some(code)
                        && chord.mods.matches_exact(mods) =>
                {
                    Some(chord.specificity())
                }
                _ => None,
            }) {
                if self.cfg.game_check && probe.is_fullscreen_at(self.last_x, self.last_y) {
                    return;
                }
                self.swallowed_key_ups.insert(code);
                self.mark_swallow_menu();
                res.swallow = true;
                match &self.cfg.bindings[idx].target {
                    BindingTarget::QuickAction { action } => {
                        res.actions.push(SmAction::QuickAction {
                            action: action.clone(),
                            x: self.last_x,
                            y: self.last_y,
                        });
                    }
                    BindingTarget::ClearAllSprays => {
                        res.actions.push(SmAction::ClearAllSprays);
                    }
                    _ => {}
                }
                return;
            }
        }

        // 4. Check KeyHold / KeyToggle wheel-open bindings.
        if matches!(self.state, GestureState::Idle) && !repeat {
            let shortcut_vk = self.shortcut_vk.unwrap_or(0);
            if let Some(idx) = self.find_best_chord_binding(|b, mods| match &b.trigger {
                TriggerMode::KeyHold { chord } | TriggerMode::KeyToggle { chord, .. }
                    if chord.involves_vk(code)
                        && chord.is_held(mods, &self.key_down, shortcut_vk) =>
                {
                    Some(chord.specificity())
                }
                _ => None,
            }) {
                if self.cfg.game_check && probe.is_fullscreen_at(self.last_x, self.last_y) {
                    return;
                }
                let b = &self.cfg.bindings[idx];
                if let BindingTarget::OpenWheel { wheel_id } = &b.target {
                    let wheel_id = wheel_id.clone();
                    let kind = match b.trigger {
                        TriggerMode::KeyHold { .. } => ActiveTriggerKind::KeyHold,
                        TriggerMode::KeyToggle { confirm_button, .. } => {
                            ActiveTriggerKind::KeyToggle { confirm_button }
                        }
                        _ => unreachable!(),
                    };
                    let cancel_buttons = b.cancel.cancel_mouse_buttons(None);
                    let cancel_key = b.cancel.cancel_key();
                    if !is_modifier_vk(code) {
                        self.swallowed_key_ups.insert(code);
                        res.swallow = true;
                    }
                    self.mark_swallow_menu();
                    self.state = GestureState::WheelOpen {
                        binding_idx: idx,
                        kind,
                        drag_button: None,
                        cancel_buttons,
                        cancel_key,
                        origin_x: self.last_x,
                        origin_y: self.last_y,
                        last_ms: ev.time_ms,
                    };
                    res.actions.push(SmAction::WheelOpen {
                        wheel_id,
                        x: self.last_x,
                        y: self.last_y,
                    });
                    return;
                }
            }
        }

        // 5. Bare custom key trigger holdback (tap-through typing preservation).
        if self.is_bare_custom_trigger_vk(code) {
            if self.typed_vk == Some(code) || self.shortcut_vk == Some(code) {
                return;
            }
            if !repeat && !self.mods_down().is_empty() {
                // Pressed with modifier (e.g. Ctrl+G): external shortcut, pass through untouched.
                self.shortcut_vk = Some(code);
                return;
            }
            if !repeat {
                self.held_back_vk = Some(code);
                self.swallowed_key_ups.insert(code);
            }
            // Swallow initial press and auto-repeats while held back.
            res.swallow = true;
            return;
        }

        // 6. Another key pressed while a custom trigger key is held back -> flush in order!
        if self.held_back_vk.is_some() && !is_modifier_vk(code) {
            self.flush_held_back(code, res);
            return;
        }

        // 7. Non-modifier key pressed while a modifier trigger is held -> foreign chord (Alt+Tab, Win+D, etc.).
        if !is_modifier_vk(code) && self.any_modifier_trigger_held() {
            self.foreign_key = true;
        }
    }

    fn on_key_up(&mut self, code: u32, _ev: InputEvent, res: &mut StepResult) {
        if code >= 256 {
            return;
        }
        self.key_down[code as usize] = false;

        // If KeyHold wheel is open and one of its chord keys just released, fire!
        if let GestureState::WheelOpen {
            binding_idx,
            kind: ActiveTriggerKind::KeyHold,
            ..
        } = self.state
        {
            let b = &self.cfg.bindings[binding_idx];
            if let TriggerMode::KeyHold { chord } = &b.trigger {
                if chord.involves_vk(code) {
                    self.state = GestureState::Idle;
                    self.mark_swallow_menu();
                    res.actions.push(SmAction::WheelRelease {
                        x: self.last_x,
                        y: self.last_y,
                    });
                }
            }
        }

        // If PendingDrag was using this key and trigger key was released early, treat as short click.
        if let GestureState::PendingDrag {
            binding_idx,
            button,
            origin_x,
            origin_y,
            ..
        } = self.state
        {
            let release_cancels_pending = match &self.cfg.bindings[binding_idx].trigger {
                TriggerMode::KeyDrag { chord, .. } => chord.involves_vk(code),
                _ => false,
            };
            if release_cancels_pending {
                self.finish_pending_click(binding_idx, button, origin_x, origin_y, false, res);
            }
        }

        // Release held-back custom key as a lone tap if not consumed by a gesture.
        if self.held_back_vk == Some(code) {
            self.held_back_vk = None;
            self.swallowed_key_ups.remove(&code);
            res.swallow = true;
            if code != vk::CAPITAL {
                res.injects.push(InjectEvent::KeyDown(code));
                res.injects.push(InjectEvent::KeyUp(code));
            }
            return;
        }

        if self.typed_vk == Some(code) {
            self.typed_vk = None;
        }
        if self.shortcut_vk == Some(code) {
            self.shortcut_vk = None;
        }

        // Swallow paired key-up if we swallowed its key-down.
        if self.swallowed_key_ups.remove(&code) {
            res.swallow = true;
        }

        // Inject VK_NONAME mask before releasing Alt/Win after consuming a gesture/hotkey.
        if self.need_mask && is_menu_modifier_vk(code) {
            self.need_mask = false;
            res.injects.push(InjectEvent::KeyDown(vk::NONAME_MASK));
            res.injects.push(InjectEvent::KeyUp(vk::NONAME_MASK));
        }

        if self.mods_down().is_empty() {
            self.foreign_key = false;
        }
    }

    fn on_mouse_down(
        &mut self,
        btn: MouseButton,
        ev: InputEvent,
        probe: &dyn EnvironmentProbe,
        res: &mut StepResult,
    ) {
        // 1. If a wheel is currently open, check cancel or KeyToggle confirm.
        if let GestureState::WheelOpen {
            kind,
            ref cancel_buttons,
            ..
        } = self.state
        {
            if cancel_buttons.contains(&btn) {
                self.cancel_gesture(res);
                self.swallowed_mouse_ups.insert(btn);
                self.mark_swallow_menu();
                res.swallow = true;
                return;
            }
            if let ActiveTriggerKind::KeyToggle { confirm_button } = kind {
                if btn == confirm_button {
                    self.state = GestureState::Idle;
                    self.swallowed_mouse_ups.insert(btn);
                    self.mark_swallow_menu();
                    res.swallow = true;
                    res.actions.push(SmAction::WheelRelease { x: ev.x, y: ev.y });
                    return;
                }
            }
            return;
        }

        if !matches!(self.state, GestureState::Idle) || !self.is_active(probe) || self.foreign_key {
            return;
        }

        // 2. Match KeyClick (instant chord+mouse click, e.g. Alt+MiddleClick to erase a spray),
        //    KeyDrag (higher specificity), or MouseDrag bindings for `btn`.
        let shortcut_vk = self.shortcut_vk.unwrap_or(0);
        let matched = self.find_best_chord_binding(|b, mods| match &b.trigger {
            TriggerMode::KeyClick { chord, button }
                if *button == btn && chord.is_held(mods, &self.key_down, shortcut_vk) =>
            {
                Some(chord.specificity().saturating_add(20))
            }
            TriggerMode::KeyDrag { chord, button }
                if *button == btn && chord.is_held(mods, &self.key_down, shortcut_vk) =>
            {
                Some(chord.specificity().saturating_add(10))
            }
            TriggerMode::MouseDrag { button } if *button == btn && mods.is_empty() => Some(1),
            _ => None,
        });

        let Some(binding_idx) = matched else {
            return;
        };

        if self.cfg.game_check && probe.is_fullscreen_at(ev.x, ev.y) {
            return;
        }

        // Consume held-back bare custom key if this trigger belongs to it.
        match &self.cfg.bindings[binding_idx].trigger {
            TriggerMode::KeyDrag { chord, .. } | TriggerMode::KeyClick { chord, .. } => {
                if let Some(k) = chord.key {
                    if self.held_back_vk == Some(k) {
                        self.held_back_vk = None;
                    }
                }
            }
            _ => {}
        }

        // Handle immediate KeyClick bindings without entering PendingDrag.
        if matches!(self.cfg.bindings[binding_idx].trigger, TriggerMode::KeyClick { .. }) {
            self.swallowed_mouse_ups.insert(btn);
            self.mark_swallow_menu();
            res.swallow = true;
            match &self.cfg.bindings[binding_idx].target {
                BindingTarget::EraseSprayAtCursor => {
                    res.actions.push(SmAction::EraseSprayAt { x: ev.x, y: ev.y });
                }
                BindingTarget::QuickAction { action } => {
                    res.actions.push(SmAction::QuickAction {
                        action: action.clone(),
                        x: ev.x,
                        y: ev.y,
                    });
                }
                BindingTarget::ClearAllSprays => {
                    res.actions.push(SmAction::ClearAllSprays);
                }
                _ => {}
            }
            return;
        }

        self.swallowed_mouse_ups.insert(btn);
        self.mark_swallow_menu();
        self.state = GestureState::PendingDrag {
            binding_idx,
            button: btn,
            origin_x: ev.x,
            origin_y: ev.y,
            last_ms: ev.time_ms,
        };
        res.swallow = true;
    }

    fn on_mouse_move(&mut self, ev: InputEvent, res: &mut StepResult) {
        match self.state {
            GestureState::Idle => {}
            GestureState::PendingDrag {
                binding_idx,
                button,
                origin_x,
                origin_y,
                ref mut last_ms,
            } => {
                *last_ms = ev.time_ms;
                let dx = (ev.x - origin_x) as f64;
                let dy = (ev.y - origin_y) as f64;
                if dx.hypot(dy) >= (self.cfg.drag_threshold_px.max(2) as f64) {
                    let b = &self.cfg.bindings[binding_idx];
                    if let BindingTarget::OpenWheel { wheel_id } = &b.target {
                        let cancel_buttons = b.cancel.cancel_mouse_buttons(Some(button));
                        let cancel_key = b.cancel.cancel_key();
                        let wheel_id = wheel_id.clone();
                        self.state = GestureState::WheelOpen {
                            binding_idx,
                            kind: ActiveTriggerKind::Drag,
                            drag_button: Some(button),
                            cancel_buttons,
                            cancel_key,
                            origin_x,
                            origin_y,
                            last_ms: ev.time_ms,
                        };
                        res.actions.push(SmAction::WheelOpen {
                            wheel_id,
                            x: origin_x,
                            y: origin_y,
                        });
                        res.actions.push(SmAction::WheelMove { x: ev.x, y: ev.y });
                    }
                }
            }
            GestureState::WheelOpen {
                ref mut last_ms, ..
            } => {
                *last_ms = ev.time_ms;
                res.actions.push(SmAction::WheelMove { x: ev.x, y: ev.y });
            }
        }
    }

    fn on_mouse_up(&mut self, btn: MouseButton, ev: InputEvent, res: &mut StepResult) {
        match self.state {
            GestureState::PendingDrag {
                binding_idx,
                button,
                origin_x,
                origin_y,
                ..
            } if button == btn => {
                self.finish_pending_click(binding_idx, button, origin_x, origin_y, true, res);
                return;
            }
            GestureState::WheelOpen {
                kind: ActiveTriggerKind::Drag,
                drag_button: Some(button),
                ..
            } if button == btn => {
                self.state = GestureState::Idle;
                self.swallowed_mouse_ups.remove(&btn);
                res.swallow = true;
                res.actions.push(SmAction::WheelRelease { x: ev.x, y: ev.y });
                return;
            }
            _ => {}
        }

        // Invariant: always swallow matching Up for any button whose Down was swallowed (e.g. after cancel/watchdog).
        if self.swallowed_mouse_ups.remove(&btn) {
            res.swallow = true;
        }
    }

    fn finish_pending_click(
        &mut self,
        binding_idx: usize,
        button: MouseButton,
        origin_x: i32,
        origin_y: i32,
        from_mouse_up: bool,
        res: &mut StepResult,
    ) {
        self.state = GestureState::Idle;
        let click_action = self.cfg.bindings[binding_idx].click_action.clone();
        if from_mouse_up {
            self.swallowed_mouse_ups.remove(&button);
            res.swallow = true;
        }
        if let Some(action) = click_action {
            self.mark_swallow_menu();
            res.actions.push(SmAction::QuickAction {
                action,
                x: origin_x,
                y: origin_y,
            });
        } else if from_mouse_up {
            // Replay clean Down + Up pair so underlying app (e.g. RMB context menu, X1 back) works normally.
            res.injects.push(InjectEvent::MouseDown(button));
            res.injects.push(InjectEvent::MouseUp(button));
        } else {
            // Trigger key released while mouse button is still physically held:
            // inject MouseDown now, and stop swallowing the upcoming real MouseUp so the app gets a real pair!
            self.swallowed_mouse_ups.remove(&button);
            res.injects.push(InjectEvent::MouseDown(button));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::binding::{CancelPolicy, KeyChord, ModifierSide, ModifierSpec};
    use proptest::prelude::*;

    fn kd(code: u32, t: u64) -> InputEvent {
        InputEvent {
            kind: InputKind::KeyDown(code),
            x: 100,
            y: 100,
            self_injected: false,
            time_ms: t,
        }
    }
    fn ku(code: u32, t: u64) -> InputEvent {
        InputEvent {
            kind: InputKind::KeyUp(code),
            x: 100,
            y: 100,
            self_injected: false,
            time_ms: t,
        }
    }
    fn md(btn: MouseButton, x: i32, y: i32, t: u64) -> InputEvent {
        InputEvent {
            kind: InputKind::MouseDown(btn),
            x,
            y,
            self_injected: false,
            time_ms: t,
        }
    }
    fn mu(btn: MouseButton, x: i32, y: i32, t: u64) -> InputEvent {
        InputEvent {
            kind: InputKind::MouseUp(btn),
            x,
            y,
            self_injected: false,
            time_ms: t,
        }
    }
    fn mv(x: i32, y: i32, t: u64) -> InputEvent {
        InputEvent {
            kind: InputKind::MouseMove,
            x,
            y,
            self_injected: false,
            time_ms: t,
        }
    }

    #[test]
    fn win_plus_rmb_drag_opens_wheel_cancels_with_lmb_and_masks_win() {
        let cfg = InputConfig {
            bindings: vec![Binding {
                id: "win_rmb".into(),
                enabled: true,
                trigger: TriggerMode::KeyDrag {
                    chord: KeyChord::mods_only(ModifierSpec::win()),
                    button: MouseButton::Right,
                },
                click_action: None,
                cancel: CancelPolicy::Auto,
                target: BindingTarget::OpenWheel {
                    wheel_id: WheelId::new("main"),
                },
            }],
            ..Default::default()
        };
        let mut sm = InputStateMachine::new(cfg);
        let probe = NoopProbe;

        assert!(!sm.on_event(kd(vk::LWIN, 1), &probe).swallow);
        let r_down = sm.on_event(md(MouseButton::Right, 500, 500, 2), &probe);
        assert!(r_down.swallow);

        let r_move = sm.on_event(mv(520, 500, 3), &probe);
        assert!(matches!(
            r_move.actions.first(),
            Some(SmAction::WheelOpen { x: 500, y: 500, .. })
        ));

        // CancelPolicy::Auto uses Left mouse button to cancel an RMB drag!
        let r_cancel = sm.on_event(md(MouseButton::Left, 520, 500, 4), &probe);
        assert!(r_cancel.swallow);
        assert!(r_cancel.actions.contains(&SmAction::WheelCancel));

        // Both Left Up and Right Up must still be swallowed so the underlying app sees zero orphan ups!
        assert!(sm.on_event(mu(MouseButton::Left, 520, 500, 5), &probe).swallow);
        assert!(sm.on_event(mu(MouseButton::Right, 520, 500, 6), &probe).swallow);

        // Releasing LWin must inject VK_NONAME mask so Start Menu does not pop up!
        let r_win_up = sm.on_event(ku(vk::LWIN, 7), &probe);
        assert!(!r_win_up.swallow);
        assert_eq!(
            r_win_up.injects,
            vec![
                InjectEvent::KeyDown(vk::NONAME_MASK),
                InjectEvent::KeyUp(vk::NONAME_MASK)
            ]
        );
    }

    #[test]
    fn pure_rmb_short_click_replays_cleanly_for_context_menu() {
        let cfg = InputConfig {
            bindings: vec![Binding {
                id: "rmb_drag".into(),
                enabled: true,
                trigger: TriggerMode::MouseDrag {
                    button: MouseButton::Right,
                },
                click_action: None,
                cancel: CancelPolicy::Auto,
                target: BindingTarget::OpenWheel {
                    wheel_id: WheelId::new("main"),
                },
            }],
            ..Default::default()
        };
        let mut sm = InputStateMachine::new(cfg);
        let probe = NoopProbe;

        assert!(sm.on_event(md(MouseButton::Right, 200, 200, 10), &probe).swallow);
        let r_up = sm.on_event(mu(MouseButton::Right, 202, 201, 20), &probe);
        assert!(r_up.swallow);
        assert_eq!(
            r_up.injects,
            vec![
                InjectEvent::MouseDown(MouseButton::Right),
                InjectEvent::MouseUp(MouseButton::Right)
            ]
        );
    }

    #[test]
    fn distinguishes_left_and_right_win_keys() {
        let cfg = InputConfig {
            bindings: vec![Binding {
                id: "rwin_only".into(),
                enabled: true,
                trigger: TriggerMode::KeyDrag {
                    chord: KeyChord::mods_only(ModifierSpec {
                        win: ModifierSide::Right,
                        ..ModifierSpec::none()
                    }),
                    button: MouseButton::Left,
                },
                click_action: None,
                cancel: CancelPolicy::Auto,
                target: BindingTarget::OpenWheel {
                    wheel_id: WheelId::new("main"),
                },
            }],
            ..Default::default()
        };
        let mut sm = InputStateMachine::new(cfg);
        let probe = NoopProbe;

        // LWin should NOT trigger RWin-only binding.
        sm.on_event(kd(vk::LWIN, 1), &probe);
        assert!(!sm.on_event(md(MouseButton::Left, 10, 10, 2), &probe).swallow);
        sm.on_event(mu(MouseButton::Left, 10, 10, 3), &probe);
        sm.on_event(ku(vk::LWIN, 4), &probe);

        // RWin SHOULD trigger it.
        sm.on_event(kd(vk::RWIN, 5), &probe);
        assert!(sm.on_event(md(MouseButton::Left, 10, 10, 6), &probe).swallow);
    }

    #[test]
    fn alt_middle_click_fires_erase_spray_and_masks_alt() {
        let cfg = InputConfig {
            bindings: vec![Binding {
                id: "erase_spray".into(),
                enabled: true,
                trigger: TriggerMode::KeyClick {
                    chord: KeyChord::mods_only(ModifierSpec::alt()),
                    button: MouseButton::Middle,
                },
                click_action: None,
                cancel: CancelPolicy::Auto,
                target: BindingTarget::EraseSprayAtCursor,
            }],
            ..Default::default()
        };
        let mut sm = InputStateMachine::new(cfg);
        let probe = NoopProbe;

        assert!(!sm.on_event(kd(vk::LMENU, 1), &probe).swallow);
        let r_down = sm.on_event(md(MouseButton::Middle, 320, 240, 2), &probe);
        assert!(r_down.swallow);
        assert_eq!(r_down.actions, vec![SmAction::EraseSprayAt { x: 320, y: 240 }]);
        assert!(sm.on_event(mu(MouseButton::Middle, 320, 240, 3), &probe).swallow);

        let r_alt_up = sm.on_event(ku(vk::LMENU, 4), &probe);
        assert_eq!(
            r_alt_up.injects,
            vec![
                InjectEvent::KeyDown(vk::NONAME_MASK),
                InjectEvent::KeyUp(vk::NONAME_MASK)
            ]
        );
    }

    #[test]
    fn foreign_chord_win_d_passes_through_without_swallowing_clicks() {
        let cfg = InputConfig {
            bindings: vec![Binding {
                id: "win_lmb".into(),
                enabled: true,
                trigger: TriggerMode::KeyDrag {
                    chord: KeyChord::mods_only(ModifierSpec::win()),
                    button: MouseButton::Left,
                },
                click_action: None,
                cancel: CancelPolicy::Auto,
                target: BindingTarget::OpenWheel {
                    wheel_id: WheelId::new("main"),
                },
            }],
            ..Default::default()
        };
        let mut sm = InputStateMachine::new(cfg);
        let probe = NoopProbe;

        sm.on_event(kd(vk::LWIN, 1), &probe);
        // Press 'D' -> foreign chord Win+D
        assert!(!sm.on_event(kd(0x44, 2), &probe).swallow);
        assert!(!sm.on_event(md(MouseButton::Left, 50, 50, 3), &probe).swallow);
    }

    #[derive(Debug, Clone)]
    enum Op {
        KeyToggle(u32),
        MouseToggle(MouseButton, i32, i32),
        Move(i32, i32),
        Tick(u64),
    }

    fn op_strategy() -> impl Strategy<Value = Op> {
        let keys = prop_oneof![
            Just(vk::LWIN),
            Just(vk::LMENU),
            Just(vk::LCONTROL),
            Just(vk::ESCAPE),
            Just(0x47u32), // 'G'
            Just(0x50u32), // 'P'
            Just(0x41u32), // 'A'
        ];
        let btns = prop_oneof![
            Just(MouseButton::Left),
            Just(MouseButton::Right),
            Just(MouseButton::X1),
        ];
        prop_oneof![
            keys.prop_map(Op::KeyToggle),
            (btns, 0..300i32, 0..300i32).prop_map(|(b, x, y)| Op::MouseToggle(b, x, y)),
            (0..300i32, 0..300i32).prop_map(|(x, y)| Op::Move(x, y)),
            (1..12_000u64).prop_map(Op::Tick),
        ]
    }

    proptest! {
        /// Core safety invariant: across arbitrary physical key/mouse sequences,
        /// after all physical buttons are released, the underlying OS never observes
        /// an unbalanced MouseDown/MouseUp pair!
        #[test]
        fn os_mouse_button_balance_invariant(ops in prop::collection::vec(op_strategy(), 1..80)) {
            let cfg = InputConfig {
                bindings: vec![
                    Binding {
                        id: "win_rmb".into(),
                        enabled: true,
                        trigger: TriggerMode::KeyDrag {
                            chord: KeyChord::mods_only(ModifierSpec::win()),
                            button: MouseButton::Right,
                        },
                        click_action: None,
                        cancel: CancelPolicy::Auto,
                        target: BindingTarget::OpenWheel { wheel_id: WheelId::new("main") },
                    },
                    Binding {
                        id: "x1_drag".into(),
                        enabled: true,
                        trigger: TriggerMode::MouseDrag { button: MouseButton::X1 },
                        click_action: None,
                        cancel: CancelPolicy::Auto,
                        target: BindingTarget::OpenWheel { wheel_id: WheelId::new("spray") },
                    },
                    Binding {
                        id: "g_drag".into(),
                        enabled: true,
                        trigger: TriggerMode::KeyDrag {
                            chord: KeyChord::key_only(0x47),
                            button: MouseButton::Left,
                        },
                        click_action: None,
                        cancel: CancelPolicy::Auto,
                        target: BindingTarget::OpenWheel { wheel_id: WheelId::new("emote") },
                    },
                ],
                ..Default::default()
            };
            let mut sm = InputStateMachine::new(cfg);
            let probe = NoopProbe;

            let mut phys_keys = HashSet::<u32>::new();
            let mut phys_btns = HashSet::<MouseButton>::new();
            let mut os_btn_balance = std::collections::HashMap::<MouseButton, i32>::new();
            let mut t = 0u64;

            let apply = |sm: &mut InputStateMachine, ev: InputEvent, bal: &mut std::collections::HashMap<MouseButton, i32>| {
                let r = sm.on_event(ev, &probe);
                if !r.swallow {
                    match ev.kind {
                        InputKind::MouseDown(b) => *bal.entry(b).or_insert(0) += 1,
                        InputKind::MouseUp(b) => *bal.entry(b).or_insert(0) -= 1,
                        _ => {}
                    }
                }
                for inj in r.injects {
                    match inj {
                        InjectEvent::MouseDown(b) => *bal.entry(b).or_insert(0) += 1,
                        InjectEvent::MouseUp(b) => *bal.entry(b).or_insert(0) -= 1,
                        _ => {}
                    }
                }
            };

            for op in ops {
                t += 50;
                match op {
                    Op::KeyToggle(k) => {
                        if phys_keys.remove(&k) {
                            apply(&mut sm, ku(k, t), &mut os_btn_balance);
                        } else {
                            phys_keys.insert(k);
                            apply(&mut sm, kd(k, t), &mut os_btn_balance);
                        }
                    }
                    Op::MouseToggle(b, x, y) => {
                        if phys_btns.remove(&b) {
                            apply(&mut sm, mu(b, x, y, t), &mut os_btn_balance);
                        } else {
                            phys_btns.insert(b);
                            apply(&mut sm, md(b, x, y, t), &mut os_btn_balance);
                        }
                    }
                    Op::Move(x, y) => {
                        apply(&mut sm, mv(x, y, t), &mut os_btn_balance);
                    }
                    Op::Tick(dt) => {
                        t += dt;
                        let _ = sm.tick(t);
                    }
                }
            }

            // Release all remaining physical buttons & keys cleanly.
            for b in phys_btns.drain() {
                t += 10;
                apply(&mut sm, mu(b, 0, 0, t), &mut os_btn_balance);
            }
            for k in phys_keys.drain() {
                t += 10;
                apply(&mut sm, ku(k, t), &mut os_btn_balance);
            }

            for (btn, count) in os_btn_balance {
                prop_assert_eq!(count, 0, "unbalanced OS mouse state for {:?}", btn);
            }
            prop_assert!(sm.is_idle(), "state machine did not return to Idle after releasing all inputs");
        }
    }
}
