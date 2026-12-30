mod effects;
mod general;
mod shortcuts;
mod sound;
mod wheels;

use std::f32::consts::TAU;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{Icon, Theme, ThemeMode, TitleBar};
use gpui_kit::{
    div, img, point, prelude::*, px, rgb, rgba, Context, Entity, FontWeight, ObjectFit, Rgba,
    ScrollHandle, SharedString, Window,
};
use lolping_audio::MAX_CONCURRENT_VOICES;
use lolping_core::binding::{
    detect_conflicts, format_trigger, Binding, BindingTarget, CancelPolicy, KeyChord,
    ModifierSpec, MouseButton, TriggerMode,
};
use lolping_core::bundle::{export_config_bundle, import_config_from_file, ImportFormat};
use lolping_core::catalog::{
    ALL_EMOTES, ALL_PINGS, BUILTIN_SPRAYS, SPRAY_ERASE_SOUND, SPRAY_SOUND, TICK_SOUND,
};
use lolping_core::config::{
    emote_fx_name_zh, AppConfig, UiThemeMode, EMOTE_FX_COUNT,
};
use lolping_core::wheel::{
    SlotAction, SubWheelOpenMode, WheelCommand, WheelDef, WheelId, WheelSlot,
};
use lolping_win_hook::{
    is_launch_at_startup_enabled, list_running_apps, pick_audio_file_dialog,
    pick_export_bundle_dialog, pick_image_file_dialog, pick_import_bundle_dialog,
    set_launch_at_startup, CaptureEvent, CaptureOptions,
};

use crate::state::{
    resolve_emote_image, resolve_ping_image, resolve_ping_texture, resolve_slot_icon,
    resolve_spray_image, slot_display_name, slot_display_name_with_customs, AppState,
};
use crate::wheel_gfx::WheelGfxCache;

/// Apple macOS Sequoia System Settings color tokens (high-contrast Light & Dark).
#[derive(Clone, Copy)]
struct MacPalette {
    is_dark: bool,
    window_bg: Rgba,
    sidebar_bg: Rgba,
    sidebar_border: Rgba,
    card_bg: Rgba,
    card_border: Rgba,
    tile_bg: Rgba,
    tile_hover: Rgba,
    divider: Rgba,
    text_primary: Rgba,
    text_secondary: Rgba,
    text_section: Rgba,
    accent: Rgba,
    accent_hover: Rgba,
    nav_hover: Rgba,
    btn_bg: Rgba,
    btn_hover: Rgba,
    btn_border: Rgba,
    btn_text: Rgba,
    danger_bg: Rgba,
    danger_hover: Rgba,
    danger_border: Rgba,
    danger_text: Rgba,
    seg_track: Rgba,
    seg_active: Rgba,
    keycap_bg: Rgba,
    keycap_border: Rgba,
    bar_track: Rgba,
    warn_bg: Rgba,
    warn_border: Rgba,
    warn_text: Rgba,
}

impl MacPalette {
    fn from_mode(mode: UiThemeMode) -> Self {
        match mode {
            UiThemeMode::Light => Self {
                is_dark: false,
                window_bg: rgba(0xF5F5F7F2),
                sidebar_bg: rgba(0xEAEAEFE6),
                sidebar_border: rgba(0x00000014),
                card_bg: rgb(0xFFFFFF),
                card_border: rgba(0x00000014),
                tile_bg: rgb(0xF5F5F7),
                tile_hover: rgb(0xE8E8ED),
                divider: rgba(0x00000010),
                text_primary: rgb(0x1D1D1F),
                text_secondary: rgb(0x636366),
                text_section: rgb(0x6E6E73),
                accent: rgb(0x007AFF),
                accent_hover: rgb(0x0066D6),
                nav_hover: rgba(0x0000000C),
                btn_bg: rgb(0xFFFFFF),
                btn_hover: rgb(0xF2F2F7),
                btn_border: rgba(0x0000001F),
                btn_text: rgb(0x1D1D1F),
                danger_bg: rgba(0xFF3B3014),
                danger_hover: rgba(0xFF3B3024),
                danger_border: rgba(0xFF3B3038),
                danger_text: rgb(0xD70015),
                seg_track: rgb(0xE5E5EA),
                seg_active: rgb(0xFFFFFF),
                keycap_bg: rgb(0xF2F2F7),
                keycap_border: rgba(0x00000022),
                bar_track: rgb(0xE5E5EA),
                warn_bg: rgba(0xFF95001A),
                warn_border: rgba(0xFF950055),
                warn_text: rgb(0xB25000),
            },
            UiThemeMode::Dark => Self {
                is_dark: true,
                window_bg: rgba(0x18181BF2),
                sidebar_bg: rgba(0x202024E8),
                sidebar_border: rgba(0xFFFFFF16),
                card_bg: rgb(0x27272C),
                card_border: rgba(0xFFFFFF18),
                tile_bg: rgb(0x323238),
                tile_hover: rgb(0x3D3D45),
                divider: rgba(0xFFFFFF12),
                text_primary: rgb(0xF5F5F7),
                text_secondary: rgb(0xAEAEB2),
                text_section: rgb(0x98989D),
                accent: rgb(0x0A84FF),
                accent_hover: rgb(0x2E96FF),
                nav_hover: rgba(0xFFFFFF10),
                btn_bg: rgb(0x38383F),
                btn_hover: rgb(0x46464F),
                btn_border: rgba(0xFFFFFF20),
                btn_text: rgb(0xF5F5F7),
                danger_bg: rgba(0xFF453A22),
                danger_hover: rgba(0xFF453A36),
                danger_border: rgba(0xFF453A55),
                danger_text: rgb(0xFF6961),
                seg_track: rgb(0x1C1C20),
                seg_active: rgb(0x3A3A42),
                keycap_bg: rgb(0x323238),
                keycap_border: rgba(0xFFFFFF22),
                bar_track: rgb(0x38383F),
                warn_bg: rgba(0xFF9F0A22),
                warn_border: rgba(0xFF9F0A55),
                warn_text: rgb(0xFFD60A),
            },
        }
    }
}

/// Concise Apple macOS System Settings–style sidebar tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SettingsTab {
    Shortcuts,
    Wheels,
    Effects,
    Sound,
    General,
}

impl SettingsTab {
    fn core_tabs() -> &'static [Self] {
        &[Self::Shortcuts, Self::Wheels, Self::Effects, Self::Sound]
    }

    fn system_tabs() -> &'static [Self] {
        &[Self::General]
    }

    fn title(self) -> &'static str {
        match self {
            Self::Shortcuts => "快捷键",
            Self::Wheels => "轮盘",
            Self::Effects => "效果",
            Self::Sound => "声音",
            Self::General => "通用",
        }
    }

    fn subtitle(self) -> &'static str {
        match self {
            Self::Shortcuts => "全局呼出方式与触发手感",
            Self::Wheels => "尺寸、槽位与二级嵌套菜单",
            Self::Effects => "信号、喷漆与表情的屏幕表现",
            Self::Sound => "音量与反馈提示音",
            Self::General => "自动退让、启动与诊断",
        }
    }

    fn icon_name(self) -> IconName {
        match self {
            Self::Shortcuts => IconName::Settings2,
            Self::Wheels => IconName::ChartPie,
            Self::Effects => IconName::Palette,
            Self::Sound => IconName::Bell,
            Self::General => IconName::Settings,
        }
    }

    fn badge_color(self) -> Rgba {
        match self {
            Self::Shortcuts => rgb(0x007AFF), // Apple Blue
            Self::Wheels => rgb(0xAF52DE),    // Apple Purple
            Self::Effects => rgb(0xFF4655),   // VALORANT Crimson / Coral
            Self::Sound => rgb(0xFF2D55),     // Apple macOS Sound Pink
            Self::General => rgb(0x8E8E93),   // Apple macOS General Gray
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EffectsFilter {
    All,
    Pings,
    Sprays,
    Emotes,
}

impl EffectsFilter {
    fn all() -> &'static [Self] {
        &[Self::All, Self::Pings, Self::Sprays, Self::Emotes]
    }

    fn label(self) -> &'static str {
        match self {
            Self::All => "全部",
            Self::Pings => "信号",
            Self::Sprays => "喷漆",
            Self::Emotes => "表情",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PoolCategory {
    Pings,
    Sprays,
    Emotes,
    SubWheels,
    Commands,
    Empty,
}

impl PoolCategory {
    fn all() -> &'static [Self] {
        &[
            Self::Pings,
            Self::Sprays,
            Self::Emotes,
            Self::SubWheels,
            Self::Commands,
            Self::Empty,
        ]
    }

    fn label(self) -> &'static str {
        match self {
            Self::Pings => "信号",
            Self::Sprays => "喷漆",
            Self::Emotes => "表情",
            Self::SubWheels => "二级轮盘",
            Self::Commands => "指令",
            Self::Empty => "空",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WheelSelection {
    Slot(usize),
    Center,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BindingDropdown {
    Mode(usize),
    Target(usize),
}

pub struct SettingsView {
    pub shared: Arc<Mutex<AppState>>,
    active_tab: SettingsTab,
    effects_filter: EffectsFilter,
    selected_wheel_idx: usize,
    wheel_selection: WheelSelection,
    pool_category: PoolCategory,
    wheel_preview_gfx: WheelGfxCache,
    running_apps: Vec<String>,
    synced_theme: Option<UiThemeMode>,
    recording_binding_idx: Option<usize>,
    distinguish_sides: bool,
    open_dropdown: Option<BindingDropdown>,
    wheel_name_input: Option<Entity<InputState>>,
    wheel_name_synced_id: Option<String>,
    renaming_wheel: bool,
    editing_custom_item: Option<(PoolCategory, String)>,
    page_scroll: ScrollHandle,
    pool_scroll: ScrollHandle,
}

impl SettingsView {
    pub fn new(shared: Arc<Mutex<AppState>>) -> Self {
        Self {
            shared,
            active_tab: SettingsTab::Shortcuts,
            effects_filter: EffectsFilter::All,
            selected_wheel_idx: 0,
            wheel_selection: WheelSelection::Slot(0),
            pool_category: PoolCategory::Pings,
            wheel_preview_gfx: WheelGfxCache::default(),
            running_apps: list_running_apps(),
            synced_theme: None,
            recording_binding_idx: None,
            distinguish_sides: false,
            open_dropdown: None,
            wheel_name_input: None,
            wheel_name_synced_id: None,
            renaming_wheel: false,
            editing_custom_item: None,
            page_scroll: ScrollHandle::new(),
            pool_scroll: ScrollHandle::new(),
        }
    }

    fn stop_recording(&mut self) {
        if self.recording_binding_idx.take().is_some()
            && let Ok(g) = self.shared.lock()
                && let Some(h) = &g.hook {
                    h.stop_capture();
                }
    }

    fn start_recording(&mut self, idx: usize, cx: &mut Context<Self>) {
        self.stop_recording();
        self.open_dropdown = None;

        let (hook_opt, allow_mouse) = {
            let Ok(g) = self.shared.lock() else {
                return;
            };
            let allow_mouse = g
                .config
                .bindings
                .get(idx)
                .map(|b| !matches!(b.trigger, TriggerMode::InstantHotkey { .. }))
                .unwrap_or(true);
            (g.hook.clone(), allow_mouse)
        };

        let Some(hook) = hook_opt else {
            return;
        };

        let rx = hook.start_capture(CaptureOptions {
            distinguish_sides: self.distinguish_sides,
            allow_mouse,
        });
        self.recording_binding_idx = Some(idx);
        cx.notify();

        cx.spawn(async move |weak, cx| loop {
            cx.background_executor()
                .timer(Duration::from_millis(16))
                .await;
            match rx.try_recv() {
                Ok(ev) => {
                    let _ = weak.update(cx, |this, cx| {
                        if this.recording_binding_idx == Some(idx) {
                            this.recording_binding_idx = None;
                            this.apply_captured_event(idx, ev);
                            cx.notify();
                        }
                    });
                    break;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    let _ = weak.update(cx, |this, cx| {
                        if this.recording_binding_idx == Some(idx) {
                            this.recording_binding_idx = None;
                            cx.notify();
                        }
                    });
                    break;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    let still_active = weak
                        .read_with(cx, |this, _| this.recording_binding_idx == Some(idx))
                        .unwrap_or(false);
                    if !still_active {
                        break;
                    }
                }
            }
        })
        .detach();
    }

    fn apply_captured_event(&mut self, idx: usize, ev: CaptureEvent) {
        if matches!(ev, CaptureEvent::Cancelled) {
            return;
        }
        if let Ok(mut g) = self.shared.lock()
            && let Some(binding) = g.config.bindings.get_mut(idx) {
                match ev {
                    CaptureEvent::Cancelled => {}
                    CaptureEvent::MouseChord { chord, button } => {
                        if chord.is_empty() {
                            binding.trigger = TriggerMode::MouseDrag { button };
                        } else if matches!(binding.target, BindingTarget::EraseSprayAtCursor)
                            || matches!(binding.trigger, TriggerMode::KeyClick { .. })
                        {
                            binding.trigger = TriggerMode::KeyClick { chord, button };
                        } else {
                            binding.trigger = TriggerMode::KeyDrag { chord, button };
                        }
                    }
                    CaptureEvent::KeyChord(chord) => {
                        let prefer_instant = matches!(
                            binding.target,
                            BindingTarget::ToggleEnabled
                                | BindingTarget::ClearAllSprays
                                | BindingTarget::QuickAction { .. }
                        ) || matches!(
                            binding.trigger,
                            TriggerMode::InstantHotkey { .. }
                        );
                        if prefer_instant {
                            binding.trigger = TriggerMode::InstantHotkey { chord };
                        } else if let TriggerMode::KeyToggle { confirm_button, .. } =
                            binding.trigger
                        {
                            binding.trigger = TriggerMode::KeyToggle {
                                chord,
                                confirm_button,
                            };
                        } else {
                            binding.trigger = TriggerMode::KeyHold { chord };
                        }
                    }
                }
                g.apply_config_change();
            }
    }

    fn assign_action_to_selected_wheel_target(
        &mut self,
        action: SlotAction,
        preview: bool,
        cx: &mut Context<Self>,
    ) {
        let cur_idx = self.selected_wheel_idx;
        let sel = self.wheel_selection;
        if let Ok(mut g) = self.shared.lock() {
            let valid_idx = cur_idx.min(g.config.wheels.len().saturating_sub(1));
            if let Some(wh) = g.config.wheels.get_mut(valid_idx) {
                match sel {
                    WheelSelection::Slot(s_idx) => {
                        if let Some(sl) = wh.slots.get_mut(s_idx) {
                            sl.action = action.clone();
                            sl.label = None;
                            sl.accent_color = None;
                        }
                    }
                    WheelSelection::Center => {
                        wh.center_action = if matches!(action, SlotAction::Empty) {
                            None
                        } else {
                            Some(action.clone())
                        };
                    }
                }
                g.apply_config_change();
                if preview {
                    g.spawn_preview_action(&action);
                }
            }
        }
        cx.notify();
    }

    fn mac_card(&self, p: MacPalette) -> gpui_kit::Div {
        div()
            .w_full()
            .rounded(px(12.0))
            .bg(p.card_bg)
            .border_1()
            .border_color(p.card_border)
            .px(px(16.0))
            .py(px(14.0))
            .flex()
            .flex_col()
            .gap(px(12.0))
    }

    fn mac_section_title(&self, title: &'static str, p: MacPalette) -> gpui_kit::Div {
        div()
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(p.text_section)
            .px(px(4.0))
            .child(title)
    }

    fn mac_row(
        &self,
        title: impl Into<SharedString>,
        subtitle: Option<&'static str>,
        p: MacPalette,
    ) -> gpui_kit::Div {
        let mut left = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(3.0))
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.text_primary)
                    .child(title.into()),
            );
        if let Some(sub) = subtitle {
            left = left.child(div().text_xs().text_color(p.text_secondary).child(sub));
        }
        div()
            .w_full()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(14.0))
            .child(left)
    }

    fn mac_divider(&self, p: MacPalette) -> gpui_kit::Div {
        div().w_full().h(px(1.0)).bg(p.divider)
    }

    fn mac_btn(
        &self,
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        p: MacPalette,
    ) -> gpui_kit::Stateful<gpui_kit::Div> {
        div()
            .id(id.into())
            .flex_shrink_0()
            .px(px(11.0))
            .py(px(5.0))
            .rounded(px(7.0))
            .bg(p.btn_bg)
            .border_1()
            .border_color(p.btn_border)
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .text_color(p.btn_text)
            .cursor_pointer()
            .hover(move |s| s.bg(p.btn_hover))
            .flex()
            .items_center()
            .justify_center()
            .child(label.into())
    }

    fn mac_primary_btn(
        &self,
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        p: MacPalette,
    ) -> gpui_kit::Stateful<gpui_kit::Div> {
        div()
            .id(id.into())
            .flex_shrink_0()
            .px(px(12.0))
            .py(px(6.0))
            .rounded(px(7.0))
            .bg(p.accent)
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgb(0xFFFFFF))
            .cursor_pointer()
            .hover(move |s| s.bg(p.accent_hover))
            .flex()
            .items_center()
            .justify_center()
            .child(label.into())
    }

    fn mac_danger_btn(
        &self,
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        p: MacPalette,
    ) -> gpui_kit::Stateful<gpui_kit::Div> {
        div()
            .id(id.into())
            .flex_shrink_0()
            .px(px(11.0))
            .py(px(5.0))
            .rounded(px(7.0))
            .bg(p.danger_bg)
            .border_1()
            .border_color(p.danger_border)
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .text_color(p.danger_text)
            .cursor_pointer()
            .hover(move |s| s.bg(p.danger_hover))
            .flex()
            .items_center()
            .justify_center()
            .child(label.into())
    }

    #[allow(clippy::too_many_arguments)]
    fn mac_meter_stepper<F1, F2>(
        &self,
        minus_id: &'static str,
        plus_id: &'static str,
        value_label: impl Into<SharedString>,
        ratio_01: f32,
        p: MacPalette,
        on_minus: F1,
        on_plus: F2,
    ) -> impl IntoElement
    where
        F1: Fn(&gpui_kit::ClickEvent, &mut Window, &mut gpui_kit::App) + 'static,
        F2: Fn(&gpui_kit::ClickEvent, &mut Window, &mut gpui_kit::App) + 'static,
    {
        let bar_w = 72.0f32;
        let fill_w = (bar_w * ratio_01.clamp(0.0, 1.0)).max(4.0);
        div()
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(
                div()
                    .w(px(bar_w))
                    .h(px(6.0))
                    .rounded(px(999.0))
                    .bg(p.bar_track)
                    .overflow_hidden()
                    .child(
                        div()
                            .w(px(fill_w))
                            .h_full()
                            .rounded(px(999.0))
                            .bg(p.accent),
                    ),
            )
            .child(
                div()
                    .min_w(px(46.0))
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text_primary)
                    .flex()
                    .justify_end()
                    .child(value_label.into()),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .rounded(px(7.0))
                    .bg(p.btn_bg)
                    .border_1()
                    .border_color(p.btn_border)
                    .overflow_hidden()
                    .child(
                        div()
                            .id(minus_id)
                            .w(px(26.0))
                            .h(px(24.0))
                            .cursor_pointer()
                            .hover(move |s| s.bg(p.btn_hover))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_sm()
                            .text_color(p.btn_text)
                            .on_click(on_minus)
                            .child("−"),
                    )
                    .child(div().w(px(1.0)).h(px(16.0)).bg(p.divider))
                    .child(
                        div()
                            .id(plus_id)
                            .w(px(26.0))
                            .h(px(24.0))
                            .cursor_pointer()
                            .hover(move |s| s.bg(p.btn_hover))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_sm()
                            .text_color(p.btn_text)
                            .on_click(on_plus)
                            .child("+"),
                    ),
            )
    }

    fn telemetry_pill(
        &self,
        label: &'static str,
        value: String,
        p: MacPalette,
    ) -> impl IntoElement {
        div()
            .px(px(10.0))
            .py(px(6.0))
            .rounded(px(8.0))
            .bg(p.tile_bg)
            .border_1()
            .border_color(p.card_border)
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(div().text_xs().text_color(p.text_secondary).child(label))
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text_primary)
                    .child(value),
            )
    }

    fn set_theme_mode(&mut self, mode: UiThemeMode, window: &mut Window, cx: &mut Context<Self>) {
        if let Ok(mut g) = self.shared.lock() {
            g.config.theme_mode = mode;
            g.apply_config_change();
        }
        let gpui_mode = match mode {
            UiThemeMode::Light => ThemeMode::Light,
            UiThemeMode::Dark => ThemeMode::Dark,
        };
        Theme::change(gpui_mode, Some(window), cx);
        self.synced_theme = Some(mode);
        cx.notify();
    }

    fn render_nav_item(&self, tab: SettingsTab, cx: &mut Context<Self>, p: MacPalette) -> impl IntoElement {
        let active = tab == self.active_tab;
        div()
            .id(SharedString::from(format!("nav-{:?}", tab)))
            .px(px(10.0))
            .py(px(7.0))
            .rounded(px(8.0))
            .cursor_pointer()
            .bg(if active { p.accent } else { rgba(0x00000000) })
            .hover(move |s| s.bg(if active { p.accent } else { p.nav_hover }))
            .flex()
            .items_center()
            .gap(px(10.0))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.stop_recording();
                this.open_dropdown = None;
                this.active_tab = tab;
                this.page_scroll.set_offset(point(px(0.0), px(0.0)));
                if tab == SettingsTab::General {
                    this.running_apps = list_running_apps();
                }
                cx.notify();
            }))
            .child(
                div()
                    .w(px(24.0))
                    .h(px(24.0))
                    .rounded(px(6.0))
                    .bg(if active {
                        rgba(0xFFFFFF30)
                    } else {
                        tab.badge_color()
                    })
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        Icon::new(tab.icon_name())
                            .size(px(14.0))
                            .text_color(rgb(0xFFFFFF)),
                    ),
            )
            .child(
                div()
                    .text_sm()
                    .font_weight(if active {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(if active { rgb(0xFFFFFF) } else { p.text_primary })
                    .child(tab.title()),
            )
    }

    fn render_sidebar(
        &self,
        cx: &mut Context<Self>,
        enabled: bool,
        spray_count: usize,
        theme_mode: UiThemeMode,
        assets_dir: &std::path::Path,
        p: MacPalette,
    ) -> impl IntoElement {
        let logo_path = resolve_ping_texture(assets_dir, "generic_ping");

        let mut core_nav = div().flex().flex_col().gap(px(3.0));
        for &tab in SettingsTab::core_tabs() {
            core_nav = core_nav.child(self.render_nav_item(tab, cx, p));
        }

        let mut sys_nav = div().flex().flex_col().gap(px(3.0));
        for &tab in SettingsTab::system_tabs() {
            sys_nav = sys_nav.child(self.render_nav_item(tab, cx, p));
        }

        let theme_seg = div()
            .p(px(3.0))
            .rounded(px(8.0))
            .bg(p.seg_track)
            .flex()
            .gap(px(3.0))
            .child(
                div()
                    .id("sb-theme-light")
                    .flex_1()
                    .py(px(4.0))
                    .rounded(px(6.0))
                    .cursor_pointer()
                    .bg(if theme_mode == UiThemeMode::Light {
                        p.seg_active
                    } else {
                        rgba(0x00000000)
                    })
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(4.0))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.set_theme_mode(UiThemeMode::Light, window, cx);
                    }))
                    .child(
                        Icon::new(IconName::Sun)
                            .size(px(12.0))
                            .text_color(p.text_primary),
                    )
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.text_primary)
                            .child("浅色"),
                    ),
            )
            .child(
                div()
                    .id("sb-theme-dark")
                    .flex_1()
                    .py(px(4.0))
                    .rounded(px(6.0))
                    .cursor_pointer()
                    .bg(if theme_mode == UiThemeMode::Dark {
                        p.seg_active
                    } else {
                        rgba(0x00000000)
                    })
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(4.0))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.set_theme_mode(UiThemeMode::Dark, window, cx);
                    }))
                    .child(
                        Icon::new(IconName::Moon)
                            .size(px(12.0))
                            .text_color(p.text_primary),
                    )
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.text_primary)
                            .child("深色"),
                    ),
            );

        div()
            .w(px(212.0))
            .flex_shrink_0()
            .h_full()
            .bg(p.sidebar_bg)
            .border_r_1()
            .border_color(p.sidebar_border)
            .px(px(12.0))
            .py(px(14.0))
            .flex()
            .flex_col()
            .justify_between()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .child(
                        // App identity + 1-click quick pause/resume pill
                        div()
                            .id("sb-quick-toggle")
                            .px(px(8.0))
                            .py(px(6.0))
                            .rounded(px(9.0))
                            .cursor_pointer()
                            .hover(move |s| s.bg(p.nav_hover))
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Ok(mut g) = this.shared.lock() {
                                    g.enabled = !g.enabled;
                                    g.apply_config_change();
                                    let en = g.enabled;
                                    g.push_toast(
                                        if en { "lolPing 已启用" } else { "lolPing 已暂停" },
                                        if en {
                                            "全局信号与喷漆轮盘已恢复"
                                        } else {
                                            "所有热键与手势已暂时退让"
                                        },
                                        if en { 0x34C759 } else { 0xFF9500 },
                                    );
                                }
                                cx.notify();
                            }))
                            .child(
                                img(logo_path)
                                    .w(px(30.0))
                                    .h(px(30.0))
                                    .object_fit(ObjectFit::Contain),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(1.0))
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(p.text_primary)
                                            .child("lolPing"),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(5.0))
                                            .child(
                                                div()
                                                    .w(px(7.0))
                                                    .h(px(7.0))
                                                    .rounded(px(999.0))
                                                    .bg(if enabled {
                                                        rgb(0x34C759)
                                                    } else {
                                                        rgb(0xFF9500)
                                                    }),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(p.text_secondary)
                                                    .child(if enabled {
                                                        "运行中 · 点此暂停"
                                                    } else {
                                                        "已暂停 · 点此启用"
                                                    }),
                                            ),
                                    ),
                            ),
                    )
                    .child(core_nav)
                    .child(
                        // Classic macOS sidebar group divider
                        div().px(px(6.0)).py(px(2.0)).child(self.mac_divider(p)),
                    )
                    .child(sys_nav),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .px(px(10.0))
                            .py(px(8.0))
                            .rounded(px(9.0))
                            .bg(p.card_bg)
                            .border_1()
                            .border_color(p.card_border)
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(p.text_secondary)
                                    .child("屏幕残留喷漆"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(p.text_primary)
                                    .child(format!("{spray_count} 张")),
                            ),
                    )
                    .child(theme_seg),
            )
    }
}

impl Render for SettingsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (enabled, spray_count, theme_mode, assets_dir) = {
            let guard = self.shared.lock().unwrap();
            (
                guard.enabled,
                guard.sprays.len(),
                guard.config.theme_mode,
                guard.assets_dir.clone(),
            )
        };

        if self.synced_theme != Some(theme_mode) {
            let gpui_mode = match theme_mode {
                UiThemeMode::Light => ThemeMode::Light,
                UiThemeMode::Dark => ThemeMode::Dark,
            };
            Theme::change(gpui_mode, Some(window), cx);
            self.synced_theme = Some(theme_mode);
        }

        let p = MacPalette::from_mode(theme_mode);

        let content: gpui_kit::AnyElement = match self.active_tab {
            SettingsTab::Shortcuts => {
                let guard = self.shared.lock().unwrap();
                self.render_shortcuts(cx, &guard, p).into_any_element()
            }
            SettingsTab::Wheels => {
                let snap = self.shared.clone();
                let guard = snap.lock().unwrap();
                self.render_wheels(window, cx, &guard, p).into_any_element()
            }
            SettingsTab::Effects => {
                let guard = self.shared.lock().unwrap();
                self.render_effects(cx, &guard, p).into_any_element()
            }
            SettingsTab::Sound => {
                let guard = self.shared.lock().unwrap();
                self.render_sound(cx, &guard, p).into_any_element()
            }
            SettingsTab::General => {
                let guard = self.shared.lock().unwrap();
                self.render_general(cx, &guard, p).into_any_element()
            }
        };

        let title_bar = TitleBar::new()
            .bg(if p.is_dark {
                rgba(0x1C1C20F5)
            } else {
                rgba(0xEFEFF4F5)
            })
            .border_b_1()
            .border_color(p.sidebar_border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        img(resolve_ping_texture(&assets_dir, "generic_ping"))
                            .w(px(16.0))
                            .h(px(16.0))
                            .object_fit(ObjectFit::Contain),
                    )
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text_primary)
                            .child("lolPing 设置"),
                    ),
            );

        let page_header = div()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(px(3.0))
            .child(
                div()
                    .text_xl()
                    .font_weight(FontWeight::BOLD)
                    .text_color(p.text_primary)
                    .child(self.active_tab.title()),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(p.text_secondary)
                    .child(self.active_tab.subtitle()),
            );

        // Wheels tab uses a fixed single-screen viewport so ONLY the right asset grid scrolls
        // (eliminating nested scroll-chaining completely!). Other tabs scroll cleanly as one page.
        let main_body: gpui_kit::AnyElement = if self.active_tab == SettingsTab::Wheels {
            div()
                .id("settings-fixed-body")
                .flex_1()
                .min_w_0()
                .h_full()
                .overflow_hidden()
                .px(px(24.0))
                .py(px(16.0))
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(page_header)
                .child(content)
                .into_any_element()
        } else {
            div()
                .relative()
                .flex_1()
                .min_w_0()
                .h_full()
                .child(
                    div()
                        .id("settings-scroll-body")
                        .size_full()
                        .overflow_y_scroll()
                        .track_scroll(&self.page_scroll)
                        .px(px(24.0))
                        .py(px(18.0))
                        .child(
                            div()
                                .w_full()
                                .flex()
                                .flex_col()
                                .gap(px(16.0))
                                .child(page_header)
                                .child(content),
                        ),
                )
                .vertical_scrollbar(&self.page_scroll)
                .into_any_element()
        };

        div()
            .size_full()
            .bg(p.window_bg)
            .text_color(p.text_primary)
            .flex()
            .flex_col()
            .child(title_bar)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .child(self.render_sidebar(
                        cx,
                        enabled,
                        spray_count,
                        theme_mode,
                        &assets_dir,
                        p,
                    ))
                    .child(main_body),
            )
    }
}
