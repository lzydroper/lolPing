use std::f32::consts::TAU;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{Icon, Theme, ThemeMode, TitleBar};
use gpui_kit::{
    div, img, point, prelude::*, px, rgb, rgba, Context, FontWeight, ObjectFit, Rgba,
    ScrollHandle, SharedString, Window,
};
use lolping_audio::MAX_CONCURRENT_VOICES;
use lolping_core::binding::{
    detect_conflicts, format_trigger, Binding, BindingTarget, CancelPolicy, KeyChord,
    ModifierSpec, MouseButton, TriggerMode,
};
use lolping_core::catalog::{
    ALL_EMOTES, ALL_PINGS, BUILTIN_SPRAYS, SPRAY_ERASE_SOUND, SPRAY_SOUND, TICK_SOUND,
};
use lolping_core::config::{AppConfig, CustomSprayItem, UiThemeMode};
use lolping_core::wheel::{
    SlotAction, SubWheelOpenMode, WheelCommand, WheelDef, WheelId, WheelSlot,
};
use lolping_win_hook::{
    is_launch_at_startup_enabled, list_running_apps, pick_image_file_dialog, set_launch_at_startup,
    CaptureEvent, CaptureOptions,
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
            page_scroll: ScrollHandle::new(),
            pool_scroll: ScrollHandle::new(),
        }
    }

    fn stop_recording(&mut self) {
        if self.recording_binding_idx.take().is_some() {
            if let Ok(g) = self.shared.lock() {
                if let Some(h) = &g.hook {
                    h.stop_capture();
                }
            }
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
        if let Ok(mut g) = self.shared.lock() {
            if let Some(binding) = g.config.bindings.get_mut(idx) {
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

    // ==================== TAB 1: 快捷键 ====================
    fn render_shortcuts(
        &self,
        cx: &mut Context<Self>,
        st: &AppState,
        p: MacPalette,
    ) -> impl IntoElement {
        let enabled = st.enabled;
        let drag_px = st.config.drag_threshold_px;
        let notice = st.config_notice.clone();
        let bindings = st.config.bindings.clone();
        let conflicts = detect_conflicts(&bindings);
        let wheels_meta: Vec<(WheelId, String)> = st
            .config
            .wheels
            .iter()
            .map(|w| (w.id.clone(), w.name.clone()))
            .collect();

        // Compact active shortcut summary chips inside the hero status card
        let mut quick_chips = div().flex().flex_wrap().gap(px(6.0));
        for b in bindings.iter().filter(|b| b.enabled).take(4) {
            let trig = format_trigger(&b.trigger);
            let tgt = format_binding_target_short(&b.target, &wheels_meta);
            quick_chips = quick_chips.child(
                div()
                    .px(px(8.0))
                    .py(px(3.0))
                    .rounded(px(6.0))
                    .bg(p.tile_bg)
                    .border_1()
                    .border_color(p.card_border)
                    .flex()
                    .items_center()
                    .gap(px(5.0))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text_primary)
                            .child(trig),
                    )
                    .child(div().text_xs().text_color(p.text_secondary).child(tgt)),
            );
        }

        let mut list = div().flex().flex_col().gap(px(10.0));
        for (idx, b) in bindings.iter().enumerate() {
            let is_rec = self.recording_binding_idx == Some(idx);
            let trig_str = format_trigger(&b.trigger);
            let mode_label = trigger_mode_label(&b.trigger);
            let target_str = format_binding_target(&b.target, &wheels_meta);
            let mode_open = self.open_dropdown == Some(BindingDropdown::Mode(idx));
            let target_open = self.open_dropdown == Some(BindingDropdown::Target(idx));
            let is_drag = matches!(
                b.trigger,
                TriggerMode::KeyDrag { .. } | TriggerMode::MouseDrag { .. }
            );
            let has_click_action = b.click_action.is_some();

            let keycap_box = div()
                .id(SharedString::from(format!("b-rec-{idx}")))
                .px(px(12.0))
                .py(px(6.0))
                .rounded(px(8.0))
                .cursor_pointer()
                .bg(if is_rec {
                    rgba(0x007AFF1E)
                } else {
                    p.keycap_bg
                })
                .border_1()
                .border_color(if is_rec { p.accent } else { p.keycap_border })
                .flex()
                .items_center()
                .gap(px(6.0))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.recording_binding_idx == Some(idx) {
                        this.stop_recording();
                        cx.notify();
                    } else {
                        this.start_recording(idx, cx);
                    }
                }))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(if is_rec { p.accent } else { p.text_primary })
                        .child(if is_rec {
                            "请按下目标按键或鼠标组合…（Esc 取消）".to_string()
                        } else {
                            trig_str
                        }),
                );

            let mut card = self.mac_card(p).child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(8.0))
                            .child(keycap_box)
                            .when(is_rec, |el| {
                                el.child(
                                    self.mac_btn(format!("b-rec-cancel-{idx}"), "取消", p)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.stop_recording();
                                            cx.notify();
                                        })),
                                )
                            })
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(p.text_primary)
                                    .child(target_str.clone()),
                            ),
                    )
                    .child(
                        div().flex_shrink_0().child(
                            Switch::new(SharedString::from(format!("b-en-{idx}")))
                                .checked(b.enabled)
                                .on_click(cx.listener(move |this, checked: &bool, _, cx| {
                                    if let Ok(mut g) = this.shared.lock() {
                                        if let Some(item) = g.config.bindings.get_mut(idx) {
                                            item.enabled = *checked;
                                            g.apply_config_change();
                                        }
                                    }
                                    cx.notify();
                                })),
                        ),
                    ),
            );

            card = card.child(self.mac_divider(p)).child(
                div()
                    .w_full()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                self.mac_btn(
                                    format!("b-pick-mode-{idx}"),
                                    format!("模式：{mode_label} ▾"),
                                    p,
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.stop_recording();
                                    let target = BindingDropdown::Mode(idx);
                                    this.open_dropdown = if this.open_dropdown == Some(target) {
                                        None
                                    } else {
                                        Some(target)
                                    };
                                    cx.notify();
                                })),
                            )
                            .child(
                                self.mac_btn(
                                    format!("b-pick-tgt-{idx}"),
                                    format!("目标：{target_str} ▾"),
                                    p,
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.stop_recording();
                                    let target = BindingDropdown::Target(idx);
                                    this.open_dropdown = if this.open_dropdown == Some(target) {
                                        None
                                    } else {
                                        Some(target)
                                    };
                                    cx.notify();
                                })),
                            )
                            .when(is_drag, |el| {
                                el.child(
                                    self.mac_btn(
                                        format!("b-click-act-{idx}"),
                                        if has_click_action {
                                            "短按：触发中心动作"
                                        } else {
                                            "短按：透传原点击"
                                        },
                                        p,
                                    )
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let Ok(mut g) = this.shared.lock() {
                                            let default_center = g
                                                .config
                                                .bindings
                                                .get(idx)
                                                .and_then(|bd| match &bd.target {
                                                    BindingTarget::OpenWheel { wheel_id } => g
                                                        .config
                                                        .wheels
                                                        .iter()
                                                        .find(|w| w.id == *wheel_id)
                                                        .and_then(|w| w.center_action.clone()),
                                                    _ => None,
                                                })
                                                .unwrap_or(SlotAction::Ping {
                                                    ping_id: "generic".into(),
                                                });
                                            if let Some(item) = g.config.bindings.get_mut(idx) {
                                                item.click_action = if item.click_action.is_some() {
                                                    None
                                                } else {
                                                    Some(default_center)
                                                };
                                                g.apply_config_change();
                                            }
                                        }
                                        cx.notify();
                                    })),
                                )
                            }),
                    )
                    .child(
                        self.mac_danger_btn(format!("b-del-{idx}"), "删除", p)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.stop_recording();
                                this.open_dropdown = None;
                                if let Ok(mut g) = this.shared.lock() {
                                    if g.config.bindings.len() > 1
                                        && idx < g.config.bindings.len()
                                    {
                                        g.config.bindings.remove(idx);
                                        g.apply_config_change();
                                    }
                                }
                                cx.notify();
                            })),
                    ),
            );

            if mode_open {
                let modes: &[(&'static str, TriggerMode)] = &[
                    (
                        "按键 + 鼠标拖拽",
                        TriggerMode::KeyDrag {
                            chord: extract_chord(&b.trigger)
                                .unwrap_or_else(|| KeyChord::mods_only(ModifierSpec::alt())),
                            button: extract_button(&b.trigger).unwrap_or(MouseButton::Left),
                        },
                    ),
                    (
                        "纯鼠标拖拽",
                        TriggerMode::MouseDrag {
                            button: extract_button(&b.trigger).unwrap_or(MouseButton::Right),
                        },
                    ),
                    (
                        "按键 + 鼠标点击",
                        TriggerMode::KeyClick {
                            chord: extract_chord(&b.trigger)
                                .unwrap_or_else(|| KeyChord::mods_only(ModifierSpec::alt())),
                            button: extract_button(&b.trigger).unwrap_or(MouseButton::Middle),
                        },
                    ),
                    (
                        "按住按键呼出",
                        TriggerMode::KeyHold {
                            chord: extract_chord(&b.trigger)
                                .unwrap_or_else(|| KeyChord::key_only(0x14)),
                        },
                    ),
                    (
                        "点按切换呼出",
                        TriggerMode::KeyToggle {
                            chord: extract_chord(&b.trigger)
                                .unwrap_or_else(|| KeyChord::key_only(0x14)),
                            confirm_button: MouseButton::Left,
                        },
                    ),
                    (
                        "瞬间热键触发",
                        TriggerMode::InstantHotkey {
                            chord: extract_chord(&b.trigger)
                                .unwrap_or_else(|| KeyChord::new(ModifierSpec::alt(), 0x50)),
                        },
                    ),
                ];

                let mut grid = div()
                    .p(px(10.0))
                    .rounded(px(9.0))
                    .bg(p.tile_bg)
                    .border_1()
                    .border_color(p.card_border)
                    .flex()
                    .flex_wrap()
                    .gap(px(6.0));
                for (m_idx, (lbl, tm)) in modes.iter().enumerate() {
                    let is_cur = std::mem::discriminant(&b.trigger) == std::mem::discriminant(tm);
                    let tm_c = tm.clone();
                    grid = grid.child(
                        div()
                            .id(SharedString::from(format!("b-mopt-{idx}-{m_idx}")))
                            .px(px(10.0))
                            .py(px(5.0))
                            .rounded(px(6.0))
                            .cursor_pointer()
                            .bg(if is_cur { p.accent } else { p.btn_bg })
                            .border_1()
                            .border_color(if is_cur { p.accent } else { p.btn_border })
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(if is_cur { rgb(0xFFFFFF) } else { p.btn_text })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Ok(mut g) = this.shared.lock() {
                                    if let Some(item) = g.config.bindings.get_mut(idx) {
                                        item.trigger = tm_c.clone();
                                        g.apply_config_change();
                                    }
                                }
                                this.open_dropdown = None;
                                cx.notify();
                            }))
                            .child(*lbl),
                    );
                }
                card = card.child(grid);
            }

            if target_open {
                let mut opts: Vec<(String, BindingTarget)> = wheels_meta
                    .iter()
                    .map(|(wid, name)| {
                        (
                            format!("轮盘：{name}"),
                            BindingTarget::OpenWheel {
                                wheel_id: wid.clone(),
                            },
                        )
                    })
                    .collect();
                opts.push(("擦除光标处喷漆".into(), BindingTarget::EraseSprayAtCursor));
                opts.push(("一键清空所有喷漆".into(), BindingTarget::ClearAllSprays));
                opts.push(("全局启用 / 暂停".into(), BindingTarget::ToggleEnabled));

                let mut grid = div()
                    .p(px(10.0))
                    .rounded(px(9.0))
                    .bg(p.tile_bg)
                    .border_1()
                    .border_color(p.card_border)
                    .flex()
                    .flex_wrap()
                    .gap(px(6.0));
                for (t_idx, (lbl, tgt)) in opts.into_iter().enumerate() {
                    let is_cur = b.target == tgt;
                    grid = grid.child(
                        div()
                            .id(SharedString::from(format!("b-topt-{idx}-{t_idx}")))
                            .px(px(10.0))
                            .py(px(5.0))
                            .rounded(px(6.0))
                            .cursor_pointer()
                            .bg(if is_cur { p.accent } else { p.btn_bg })
                            .border_1()
                            .border_color(if is_cur { p.accent } else { p.btn_border })
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(if is_cur { rgb(0xFFFFFF) } else { p.btn_text })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Ok(mut g) = this.shared.lock() {
                                    if let Some(item) = g.config.bindings.get_mut(idx) {
                                        item.target = tgt.clone();
                                        g.apply_config_change();
                                    }
                                }
                                this.open_dropdown = None;
                                cx.notify();
                            }))
                            .child(lbl),
                    );
                }
                card = card.child(grid);
            }

            list = list.child(card);
        }

        div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .when_some(notice, |el, msg| {
                el.child(
                    div()
                        .rounded(px(10.0))
                        .bg(p.warn_bg)
                        .border_1()
                        .border_color(p.warn_border)
                        .px(px(14.0))
                        .py(px(10.0))
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.warn_text)
                        .child(msg),
                )
            })
            .child(self.mac_section_title("状态", p))
            .child(
                self.mac_card(p)
                    .child(
                        self.mac_row(
                            "启用全局桌面轮盘",
                            Some("关闭后所有热键与手势完全透传；也可点击左上角状态栏随时切换"),
                            p,
                        )
                        .child(
                            Switch::new("sw-enabled")
                                .checked(enabled)
                                .on_click(cx.listener(|this, checked: &bool, _, cx| {
                                    if let Ok(mut g) = this.shared.lock() {
                                        g.enabled = *checked;
                                        g.apply_config_change();
                                    }
                                    cx.notify();
                                })),
                        ),
                    )
                    .child(self.mac_divider(p))
                    .child(quick_chips),
            )
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(10.0))
                    .child(self.mac_section_title("绑定", p))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(10.0))
                            .child(
                                Switch::new("b-distinguish-sides")
                                    .checked(self.distinguish_sides)
                                    .label("区分左右修饰键")
                                    .on_click(cx.listener(|this, checked: &bool, _, cx| {
                                        this.distinguish_sides = *checked;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                self.mac_primary_btn("b-add", "+ 新增绑定", p).on_click(
                                    cx.listener(|this, _, _, cx| {
                                        this.stop_recording();
                                        let new_idx = if let Ok(mut g) = this.shared.lock() {
                                            let n = g.config.bindings.len() + 1;
                                            let first_w = g
                                                .config
                                                .wheels
                                                .first()
                                                .map(|w| w.id.clone())
                                                .unwrap_or_else(|| WheelId::new("ping_main"));
                                            g.config.bindings.push(Binding {
                                                id: format!("custom_bind_{n}"),
                                                enabled: true,
                                                trigger: TriggerMode::MouseDrag {
                                                    button: MouseButton::X1,
                                                },
                                                click_action: None,
                                                cancel: CancelPolicy::Auto,
                                                target: BindingTarget::OpenWheel {
                                                    wheel_id: first_w,
                                                },
                                            });
                                            g.apply_config_change();
                                            Some(g.config.bindings.len() - 1)
                                        } else {
                                            None
                                        };
                                        if let Some(i) = new_idx {
                                            this.start_recording(i, cx);
                                        }
                                    }),
                                ),
                            )
                            .child(
                                self.mac_btn("b-reset", "恢复默认", p).on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.stop_recording();
                                        this.open_dropdown = None;
                                        if let Ok(mut g) = this.shared.lock() {
                                            g.config.bindings = AppConfig::default().bindings;
                                            g.apply_config_change();
                                        }
                                        cx.notify();
                                    },
                                )),
                            ),
                    ),
            )
            .when(!conflicts.is_empty(), |el| {
                el.child(
                    div()
                        .rounded(px(10.0))
                        .bg(p.warn_bg)
                        .border_1()
                        .border_color(p.warn_border)
                        .px(px(14.0))
                        .py(px(10.0))
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.warn_text)
                        .child(format!(
                            "检测到 {} 处按键冲突：{}",
                            conflicts.len(),
                            conflicts
                                .iter()
                                .map(|c| c.reason.as_str())
                                .collect::<Vec<_>>()
                                .join("；")
                        )),
                )
            })
            .child(list)
            .child(self.mac_section_title("手感", p))
            .child(
                self.mac_card(p).child(
                    self.mac_row("拖拽判定阈值", Some("移动超过该像素才展开轮盘，短按自动回放或触发中心动作"), p)
                        .child(self.mac_meter_stepper(
                            "drag-down",
                            "drag-up",
                            format!("{drag_px} px"),
                            (drag_px as f32 - 2.0) / 46.0,
                            p,
                            cx.listener(|this, _, _, cx| {
                                if let Ok(mut g) = this.shared.lock() {
                                    g.config.drag_threshold_px =
                                        (g.config.drag_threshold_px - 2).clamp(2, 48);
                                    g.apply_config_change();
                                }
                                cx.notify();
                            }),
                            cx.listener(|this, _, _, cx| {
                                if let Ok(mut g) = this.shared.lock() {
                                    g.config.drag_threshold_px =
                                        (g.config.drag_threshold_px + 2).clamp(2, 48);
                                    g.apply_config_change();
                                }
                                cx.notify();
                            }),
                        )),
                ),
            )
    }

    // ==================== TAB 2: 轮盘 ====================
    fn render_wheels(
        &mut self,
        cx: &mut Context<Self>,
        st: &AppState,
        p: MacPalette,
    ) -> impl IntoElement {
        let wheels = st.config.wheels.clone();
        let cur_idx = self
            .selected_wheel_idx
            .min(wheels.len().saturating_sub(1));
        let colorblind = st.config.colorblind_pings;
        let show_labels = st.config.show_wheel_labels;
        let assets_dir = st.assets_dir.clone();
        let custom_pings = st.config.custom_pings.clone();
        let custom_sprays = st.config.custom_sprays.clone();
        let custom_emotes = st.config.custom_emotes.clone();

        let mut wheel_bar = div()
            .w_full()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(px(8.0));

        let mut tab_pills = div().flex().flex_wrap().items_center().gap(px(6.0));
        for (i, w) in wheels.iter().enumerate() {
            let active = i == cur_idx;
            tab_pills = tab_pills.child(
                div()
                    .id(SharedString::from(format!("w-sel-{i}")))
                    .px(px(12.0))
                    .py(px(6.0))
                    .rounded(px(8.0))
                    .cursor_pointer()
                    .bg(if active { p.accent } else { p.btn_bg })
                    .border_1()
                    .border_color(if active { p.accent } else { p.btn_border })
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(if active { rgb(0xFFFFFF) } else { p.btn_text })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.selected_wheel_idx = i;
                        this.wheel_selection = WheelSelection::Slot(0);
                        cx.notify();
                    }))
                    .child(w.name.clone()),
            );
        }

        let mut right_actions = div().flex_shrink_0().flex().items_center().gap(px(6.0));
        right_actions = right_actions
            .child(
                self.mac_primary_btn("w-new", "+ 新建轮盘", p)
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Ok(mut g) = this.shared.lock() {
                            let idx = g.config.wheels.len() + 1;
                            g.config.wheels.push(WheelDef {
                                id: WheelId::new(format!("custom_wheel_{idx}")),
                                name: format!("自定义轮盘 {idx}"),
                                size_px: 520.0,
                                dead_zone_ratio: 0.287,
                                slots: vec![
                                    WheelSlot {
                                        label: None,
                                        accent_color: None,
                                        action: SlotAction::Spray {
                                            spray_id: "val_revive_jett".into(),
                                        },
                                    },
                                    WheelSlot {
                                        label: None,
                                        accent_color: None,
                                        action: SlotAction::Spray {
                                            spray_id: "val_clutch".into(),
                                        },
                                    },
                                    WheelSlot {
                                        label: None,
                                        accent_color: None,
                                        action: SlotAction::Spray {
                                            spray_id: "val_wingman_dance".into(),
                                        },
                                    },
                                    WheelSlot {
                                        label: None,
                                        accent_color: None,
                                        action: SlotAction::Command {
                                            command: WheelCommand::ClearAllSprays,
                                        },
                                    },
                                ],
                                center_action: None,
                            });
                            this.selected_wheel_idx = g.config.wheels.len() - 1;
                            this.wheel_selection = WheelSelection::Slot(0);
                            g.apply_config_change();
                        }
                        cx.notify();
                    })),
            )
            .child(
                self.mac_btn("w-reset-all", "恢复默认", p)
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Ok(mut g) = this.shared.lock() {
                            g.config.wheels = AppConfig::default().wheels;
                            g.apply_config_change();
                        }
                        this.selected_wheel_idx = 0;
                        this.wheel_selection = WheelSelection::Slot(0);
                        cx.notify();
                    })),
            );
        if wheels.len() > 1 {
            right_actions = right_actions.child(
                self.mac_danger_btn("w-del-cur", "删除", p)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Ok(mut g) = this.shared.lock() {
                            if g.config.wheels.len() > 1 && cur_idx < g.config.wheels.len() {
                                g.config.wheels.remove(cur_idx);
                                g.apply_config_change();
                            }
                        }
                        this.selected_wheel_idx = cur_idx.saturating_sub(1);
                        this.wheel_selection = WheelSelection::Slot(0);
                        cx.notify();
                    })),
            );
        }

        wheel_bar = wheel_bar.child(tab_pills).child(right_actions);

        let mut root = div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(wheel_bar);

        let Some(w) = wheels.get(cur_idx) else {
            return root;
        };

        let n = w.slots.len().max(1);
        let sel = match self.wheel_selection {
            WheelSelection::Slot(i) if i < n => WheelSelection::Slot(i),
            WheelSelection::Center => WheelSelection::Center,
            _ => WheelSelection::Slot(0),
        };
        let sz_px = w.size_px.round() as i32;

        // Compact single-row 外观 card (Diameter + Slot Count + Slice Labels switch)
        // Leaves maximum vertical space so the 2-pane 布局 editor fits 100% inside the window with ZERO outer scroll!
        root = root.child(
            div()
                .w_full()
                .rounded(px(12.0))
                .bg(p.card_bg)
                .border_1()
                .border_color(p.card_border)
                .px(px(14.0))
                .py(px(10.0))
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.text_secondary)
                                .child("直径"),
                        )
                        .child(self.mac_meter_stepper(
                            "wsz-down",
                            "wsz-up",
                            format!("{sz_px} px"),
                            (sz_px as f32 - 320.0) / 440.0,
                            p,
                            cx.listener(move |this, _, _, cx| {
                                if let Ok(mut g) = this.shared.lock() {
                                    if let Some(wh) = g.config.wheels.get_mut(cur_idx) {
                                        wh.size_px = (wh.size_px - 20.0).clamp(320.0, 760.0);
                                        g.apply_config_change();
                                    }
                                }
                                cx.notify();
                            }),
                            cx.listener(move |this, _, _, cx| {
                                if let Ok(mut g) = this.shared.lock() {
                                    if let Some(wh) = g.config.wheels.get_mut(cur_idx) {
                                        wh.size_px = (wh.size_px + 20.0).clamp(320.0, 760.0);
                                        g.apply_config_change();
                                    }
                                }
                                cx.notify();
                            }),
                        )),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.text_secondary)
                                .child("槽位"),
                        )
                        .child(self.mac_meter_stepper(
                            "wcnt-down",
                            "wcnt-up",
                            format!("{n} 槽"),
                            (n as f32 - 4.0) / 8.0,
                            p,
                            cx.listener(move |this, _, _, cx| {
                                if let Ok(mut g) = this.shared.lock() {
                                    if let Some(wh) = g.config.wheels.get_mut(cur_idx) {
                                        if wh.slots.len() > 4 {
                                            wh.slots.pop();
                                            g.apply_config_change();
                                        }
                                    }
                                }
                                cx.notify();
                            }),
                            cx.listener(move |this, _, _, cx| {
                                if let Ok(mut g) = this.shared.lock() {
                                    if let Some(wh) = g.config.wheels.get_mut(cur_idx) {
                                        if wh.slots.len() < 12 {
                                            wh.slots.push(WheelSlot {
                                                label: None,
                                                accent_color: None,
                                                action: SlotAction::Empty,
                                            });
                                            g.apply_config_change();
                                        }
                                    }
                                }
                                cx.notify();
                            }),
                        )),
                )
                .child(
                    Switch::new("sw-wheel-labels")
                        .checked(show_labels)
                        .label("扇区文字")
                        .on_click(cx.listener(|this, checked: &bool, _, cx| {
                            if let Ok(mut g) = this.shared.lock() {
                                g.config.show_wheel_labels = *checked;
                                g.apply_config_change();
                            }
                            cx.notify();
                        })),
                ),
        );

        // === 布局 card: 2-Pane Interactive Visual Wheel Editor ===
        let editor_sz = 290.0f32;
        let half = editor_sz * 0.5;
        let inner_r = half * w.dead_zone_ratio.clamp(0.1, 0.7);
        let outer_r = half * 0.627;
        let icon_r = (inner_r + outer_r) * 0.5;
        let spray_cnt = w
            .slots
            .iter()
            .filter(|s| matches!(s.action, SlotAction::Spray { .. }))
            .count();
        let is_val_style = spray_cnt > 0 && spray_cnt * 2 >= n;
        let preview_tex =
            self.wheel_preview_gfx
                .wheel_base(editor_sz, w.dead_zone_ratio, n, is_val_style, false);

        let mut wheel_canvas = div()
            .relative()
            .w(px(editor_sz))
            .h(px(editor_sz))
            .child(img(preview_tex).size_full().object_fit(ObjectFit::Contain));

        let slice_rad = TAU / n as f32;
        for (i, slot) in w.slots.iter().enumerate() {
            let ang = -std::f32::consts::FRAC_PI_2 + slice_rad * (i as f32);
            let cx_pos = half + icon_r * ang.cos();
            let cy_pos = half + icon_r * ang.sin();
            let is_sel = sel == WheelSelection::Slot(i);
            let tile_sz = if n > 8 { 38.0 } else { 44.0 };
            let icon_path = resolve_slot_icon(
                &slot.action,
                colorblind,
                &assets_dir,
                &custom_pings,
                &custom_sprays,
                &custom_emotes,
            );

            let mut slot_btn = div()
                .id(SharedString::from(format!("we-slot-{cur_idx}-{i}")))
                .absolute()
                .left(px(cx_pos - tile_sz * 0.5))
                .top(px(cy_pos - tile_sz * 0.5))
                .w(px(tile_sz))
                .h(px(tile_sz))
                .rounded(px(999.0))
                .cursor_pointer()
                .bg(if is_sel {
                    rgba(0x007AFF44)
                } else {
                    rgba(0x00000028)
                })
                .border_2()
                .border_color(if is_sel {
                    rgb(0x38BDF8)
                } else {
                    rgba(0xFFFFFF24)
                })
                .hover(|s| s.bg(rgba(0xFFFFFF28)))
                .flex()
                .items_center()
                .justify_center()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.wheel_selection = WheelSelection::Slot(i);
                    cx.notify();
                }));

            if let Some(path) = icon_path {
                slot_btn = slot_btn.child(
                    img(path)
                        .w(px(tile_sz - 10.0))
                        .h(px(tile_sz - 10.0))
                        .object_fit(ObjectFit::Contain),
                );
            } else {
                slot_btn = slot_btn.child(div().text_xs().text_color(rgba(0xFFFFFF88)).child("空"));
            }

            wheel_canvas = wheel_canvas.child(slot_btn);
        }

        let center_sel = sel == WheelSelection::Center;
        let center_icon = w.center_action.as_ref().and_then(|a| {
            resolve_slot_icon(
                a,
                colorblind,
                &assets_dir,
                &custom_pings,
                &custom_sprays,
                &custom_emotes,
            )
        });
        let center_sz = 64.0f32;
        let mut center_btn = div()
            .id(SharedString::from(format!("we-center-{cur_idx}")))
            .absolute()
            .left(px(half - center_sz * 0.5))
            .top(px(half - center_sz * 0.5))
            .w(px(center_sz))
            .h(px(center_sz))
            .rounded(px(999.0))
            .cursor_pointer()
            .bg(if center_sel {
                rgba(0x007AFF44)
            } else {
                rgba(0x00000000)
            })
            .border_2()
            .border_color(if center_sel {
                rgb(0x38BDF8)
            } else {
                rgba(0xFFFFFF18)
            })
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(2.0))
            .on_click(cx.listener(|this, _, _, cx| {
                this.wheel_selection = WheelSelection::Center;
                cx.notify();
            }));
        if let Some(cp) = center_icon {
            center_btn = center_btn.child(
                img(cp)
                    .w(px(28.0))
                    .h(px(28.0))
                    .object_fit(ObjectFit::Contain),
            );
        }
        center_btn = center_btn.child(
            div()
                .text_size(px(9.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(0xECE8E1))
                .child("中心短按"),
        );
        wheel_canvas = wheel_canvas.child(center_btn);

        let sel_desc = match sel {
            WheelSelection::Slot(i) => {
                let s = &w.slots[i];
                let pos_name = slot_direction_name(i, n);
                let act_name = slot_display_name_with_customs(
                    &s.action,
                    s.label.as_deref(),
                    &custom_pings,
                    &custom_sprays,
                    &custom_emotes,
                );
                format!("已选槽位：#{} {pos_name} · {act_name}", i + 1)
            }
            WheelSelection::Center => {
                let act_name = w
                    .center_action
                    .as_ref()
                    .map(|a| {
                        slot_display_name_with_customs(
                            a,
                            None,
                            &custom_pings,
                            &custom_sprays,
                            &custom_emotes,
                        )
                    })
                    .unwrap_or_else(|| "无（未配置）".into());
                format!("已选：中心短按 · {act_name}")
            }
        };

        let left_pane = div()
            .w(px(300.0))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(10.0))
            .child(wheel_canvas)
            .child(
                div()
                    .w_full()
                    .px(px(10.0))
                    .py(px(7.0))
                    .rounded(px(8.0))
                    .bg(p.tile_bg)
                    .border_1()
                    .border_color(p.card_border)
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text_primary)
                    .flex()
                    .justify_center()
                    .child(sel_desc),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .when_some(
                        match sel {
                            WheelSelection::Slot(i) => Some(i),
                            WheelSelection::Center => None,
                        },
                        |el, s_idx| {
                            el.child(self.mac_btn("we-rot-l", "↺ 前移", p).on_click(
                                cx.listener(move |this, _, _, cx| {
                                    if let Ok(mut g) = this.shared.lock() {
                                        if let Some(wh) = g.config.wheels.get_mut(cur_idx) {
                                            let len = wh.slots.len();
                                            if len > 1 && s_idx < len {
                                                let prev = (s_idx + len - 1) % len;
                                                wh.slots.swap(s_idx, prev);
                                                this.wheel_selection = WheelSelection::Slot(prev);
                                                g.apply_config_change();
                                            }
                                        }
                                    }
                                    cx.notify();
                                }),
                            ))
                            .child(self.mac_btn("we-rot-r", "后移 ↻", p).on_click(
                                cx.listener(move |this, _, _, cx| {
                                    if let Ok(mut g) = this.shared.lock() {
                                        if let Some(wh) = g.config.wheels.get_mut(cur_idx) {
                                            let len = wh.slots.len();
                                            if len > 1 && s_idx < len {
                                                let next = (s_idx + 1) % len;
                                                wh.slots.swap(s_idx, next);
                                                this.wheel_selection = WheelSelection::Slot(next);
                                                g.apply_config_change();
                                            }
                                        }
                                    }
                                    cx.notify();
                                }),
                            ))
                        },
                    )
                    .child(self.mac_danger_btn("we-clear-sel", "置空", p).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.assign_action_to_selected_wheel_target(
                                SlotAction::Empty,
                                false,
                                cx,
                            );
                        }),
                    )),
            );

        let mut cat_bar = div()
            .p(px(3.0))
            .rounded(px(8.0))
            .bg(p.seg_track)
            .flex()
            .flex_wrap()
            .gap(px(2.0));
        for &cat in PoolCategory::all() {
            let active = cat == self.pool_category;
            cat_bar = cat_bar.child(
                div()
                    .id(SharedString::from(format!("pool-cat-{:?}", cat)))
                    .px(px(9.0))
                    .py(px(4.0))
                    .rounded(px(6.0))
                    .cursor_pointer()
                    .bg(if active { p.seg_active } else { rgba(0x00000000) })
                    .text_xs()
                    .font_weight(if active {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(p.text_primary)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.pool_category = cat;
                        this.pool_scroll.set_offset(point(px(0.0), px(0.0)));
                        cx.notify();
                    }))
                    .child(cat.label()),
            );
        }

        let badge_for_action = |act: &SlotAction| -> Option<String> {
            if let Some(pos) = w.slots.iter().position(|s| s.action == *act) {
                return Some(slot_direction_name(pos, n).to_string());
            }
            if w.center_action.as_ref() == Some(act) {
                return Some("中心".into());
            }
            None
        };

        let mut tile_grid = div().flex().flex_wrap().gap(px(8.0));

        match self.pool_category {
            PoolCategory::Pings => {
                for ping in ALL_PINGS {
                    let act = SlotAction::Ping {
                        ping_id: ping.id.into(),
                    };
                    let badge = badge_for_action(&act);
                    let icon = resolve_ping_texture(&assets_dir, ping.look(colorblind).icon);
                    tile_grid = tile_grid.child(self.pool_tile(
                        format!("pt-ping-{}", ping.id),
                        ping.name_zh,
                        Some(icon),
                        badge,
                        false,
                        p,
                        cx.listener(move |this, _, _, cx| {
                            this.assign_action_to_selected_wheel_target(act.clone(), true, cx);
                        }),
                    ));
                }
                for (c_idx, cp) in custom_pings.iter().enumerate() {
                    let act = SlotAction::Ping {
                        ping_id: cp.id.clone(),
                    };
                    let badge = badge_for_action(&act);
                    let icon = resolve_ping_image(&assets_dir, &cp.id, colorblind, &custom_pings);
                    let del_id = cp.id.clone();
                    tile_grid = tile_grid.child(
                        div()
                            .relative()
                            .child(self.pool_tile(
                                format!("pt-cping-{c_idx}"),
                                cp.name.clone(),
                                Some(icon),
                                badge,
                                false,
                                p,
                                cx.listener(move |this, _, _, cx| {
                                    this.assign_action_to_selected_wheel_target(
                                        act.clone(),
                                        true,
                                        cx,
                                    );
                                }),
                            ))
                            .child(
                                div()
                                    .id(SharedString::from(format!("pt-cping-del-{c_idx}")))
                                    .absolute()
                                    .right(px(4.0))
                                    .top(px(4.0))
                                    .w(px(18.0))
                                    .h(px(18.0))
                                    .rounded(px(999.0))
                                    .bg(rgba(0xFF3B30DD))
                                    .cursor_pointer()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(10.0))
                                    .text_color(rgb(0xFFFFFF))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let Ok(mut g) = this.shared.lock() {
                                            g.config
                                                .custom_pings
                                                .retain(|item| item.id != del_id);
                                            g.apply_config_change();
                                        }
                                        cx.notify();
                                    }))
                                    .child("×"),
                            ),
                    );
                }
            }
            PoolCategory::Sprays => {
                for sp in BUILTIN_SPRAYS {
                    let act = SlotAction::Spray {
                        spray_id: sp.id.into(),
                    };
                    let badge = badge_for_action(&act);
                    let icon = resolve_spray_image(&assets_dir, sp.id, &custom_sprays);
                    tile_grid = tile_grid.child(self.pool_tile(
                        format!("pt-sp-{}", sp.id),
                        sp.name_zh,
                        Some(icon),
                        badge,
                        false,
                        p,
                        cx.listener(move |this, _, _, cx| {
                            this.assign_action_to_selected_wheel_target(act.clone(), true, cx);
                        }),
                    ));
                }
                for (c_idx, sp) in custom_sprays.iter().enumerate() {
                    let act = SlotAction::Spray {
                        spray_id: sp.id.clone(),
                    };
                    let badge = badge_for_action(&act);
                    let icon = resolve_spray_image(&assets_dir, &sp.id, &custom_sprays);
                    let del_id = sp.id.clone();
                    tile_grid = tile_grid.child(
                        div()
                            .relative()
                            .child(self.pool_tile(
                                format!("pt-csp-{c_idx}"),
                                sp.name.clone(),
                                Some(icon),
                                badge,
                                false,
                                p,
                                cx.listener(move |this, _, _, cx| {
                                    this.assign_action_to_selected_wheel_target(
                                        act.clone(),
                                        true,
                                        cx,
                                    );
                                }),
                            ))
                            .child(
                                div()
                                    .id(SharedString::from(format!("pt-csp-del-{c_idx}")))
                                    .absolute()
                                    .right(px(4.0))
                                    .top(px(4.0))
                                    .w(px(18.0))
                                    .h(px(18.0))
                                    .rounded(px(999.0))
                                    .bg(rgba(0xFF3B30DD))
                                    .cursor_pointer()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(10.0))
                                    .text_color(rgb(0xFFFFFF))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let Ok(mut g) = this.shared.lock() {
                                            g.config
                                                .custom_sprays
                                                .retain(|item| item.id != del_id);
                                            g.apply_config_change();
                                        }
                                        cx.notify();
                                    }))
                                    .child("×"),
                            ),
                    );
                }
            }
            PoolCategory::Emotes => {
                for em in ALL_EMOTES {
                    let act = SlotAction::Emote {
                        emote_ref: em.slug.into(),
                    };
                    let badge = badge_for_action(&act);
                    let icon = resolve_emote_image(&assets_dir, em.slug, &custom_emotes);
                    tile_grid = tile_grid.child(self.pool_tile(
                        format!("pt-em-{}", em.slug),
                        em.name_zh,
                        Some(icon),
                        badge,
                        true,
                        p,
                        cx.listener(move |this, _, _, cx| {
                            this.assign_action_to_selected_wheel_target(act.clone(), true, cx);
                        }),
                    ));
                }
                for (c_idx, ce) in custom_emotes.iter().enumerate() {
                    let act = SlotAction::Emote {
                        emote_ref: ce.id.clone(),
                    };
                    let badge = badge_for_action(&act);
                    let icon = resolve_emote_image(&assets_dir, &ce.id, &custom_emotes);
                    let del_id = ce.id.clone();
                    tile_grid = tile_grid.child(
                        div()
                            .relative()
                            .child(self.pool_tile(
                                format!("pt-cem-{c_idx}"),
                                ce.name.clone(),
                                Some(icon),
                                badge,
                                true,
                                p,
                                cx.listener(move |this, _, _, cx| {
                                    this.assign_action_to_selected_wheel_target(
                                        act.clone(),
                                        true,
                                        cx,
                                    );
                                }),
                            ))
                            .child(
                                div()
                                    .id(SharedString::from(format!("pt-cem-del-{c_idx}")))
                                    .absolute()
                                    .right(px(4.0))
                                    .top(px(4.0))
                                    .w(px(18.0))
                                    .h(px(18.0))
                                    .rounded(px(999.0))
                                    .bg(rgba(0xFF3B30DD))
                                    .cursor_pointer()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(10.0))
                                    .text_color(rgb(0xFFFFFF))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let Ok(mut g) = this.shared.lock() {
                                            g.config
                                                .custom_emotes
                                                .retain(|item| item.id != del_id);
                                            g.apply_config_change();
                                        }
                                        cx.notify();
                                    }))
                                    .child("×"),
                            ),
                    );
                }
            }
            PoolCategory::SubWheels => {
                let cur_id = w.id.clone();
                let mut count = 0usize;
                for other in &wheels {
                    if other.id == cur_id {
                        continue;
                    }
                    count += 1;
                    let act = SlotAction::SubWheel {
                        wheel_id: other.id.clone(),
                        open_mode: SubWheelOpenMode::default(),
                    };
                    let badge = badge_for_action(&act);
                    let icon = resolve_ping_texture(&assets_dir, "generic_ping");
                    tile_grid = tile_grid.child(self.pool_tile(
                        format!("pt-sub-{}", other.id.0),
                        format!("▸ {}", other.name),
                        Some(icon),
                        badge,
                        false,
                        p,
                        cx.listener(move |this, _, _, cx| {
                            this.assign_action_to_selected_wheel_target(act.clone(), false, cx);
                        }),
                    ));
                }
                if count == 0 {
                    tile_grid = tile_grid.child(
                        div()
                            .text_xs()
                            .text_color(p.text_secondary)
                            .child("点击上方「+ 新建轮盘」后即可在此将其挂载为二级轮盘。"),
                    );
                }
            }
            PoolCategory::Commands => {
                let cmds = [
                    ("清空全部喷漆", WheelCommand::ClearAllSprays),
                    ("静音切换", WheelCommand::ToggleMute),
                    ("全局暂停切换", WheelCommand::ToggleEnabled),
                ];
                let icon = resolve_ping_texture(&assets_dir, "pingwheel_visionclearedrender");
                for (c_idx, (name, cmd)) in cmds.into_iter().enumerate() {
                    let act = SlotAction::Command { command: cmd };
                    let badge = badge_for_action(&act);
                    tile_grid = tile_grid.child(self.pool_tile(
                        format!("pt-cmd-{c_idx}"),
                        name,
                        Some(icon.clone()),
                        badge,
                        false,
                        p,
                        cx.listener(move |this, _, _, cx| {
                            this.assign_action_to_selected_wheel_target(act.clone(), false, cx);
                        }),
                    ));
                }
            }
            PoolCategory::Empty => {
                tile_grid = tile_grid.child(self.pool_tile(
                    "pt-empty",
                    "置为空槽位",
                    None,
                    None,
                    false,
                    p,
                    cx.listener(|this, _, _, cx| {
                        this.assign_action_to_selected_wheel_target(SlotAction::Empty, false, cx);
                    }),
                ));
            }
        }

        let can_import = matches!(
            self.pool_category,
            PoolCategory::Pings | PoolCategory::Sprays | PoolCategory::Emotes
        );
        let import_cat = self.pool_category;

        let right_pane = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .w_full()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(cat_bar)
                    .when(can_import, |el| {
                        el.child(
                            self.mac_primary_btn("pool-import-img", "+ 导入图片…", p)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(path) = pick_image_file_dialog() {
                                        if let Ok(mut g) = this.shared.lock() {
                                            let stem = path
                                                .file_stem()
                                                .and_then(|s| s.to_str())
                                                .unwrap_or("自定义图片")
                                                .to_string();
                                            let file_path = path.to_string_lossy().to_string();
                                            match import_cat {
                                                PoolCategory::Pings => {
                                                    let id = format!(
                                                        "custom_ping_{}",
                                                        g.config.custom_pings.len() + 1
                                                    );
                                                    g.config.custom_pings.push(CustomSprayItem {
                                                        id: id.clone(),
                                                        name: stem,
                                                        file_path,
                                                        sound: None,
                                                    });
                                                    g.apply_config_change();
                                                    g.spawn_preview_ping(&id);
                                                }
                                                PoolCategory::Sprays => {
                                                    let id = format!(
                                                        "custom_spray_{}",
                                                        g.config.custom_sprays.len() + 1
                                                    );
                                                    g.config.custom_sprays.push(CustomSprayItem {
                                                        id: id.clone(),
                                                        name: stem,
                                                        file_path,
                                                        sound: None,
                                                    });
                                                    g.apply_config_change();
                                                    g.spawn_preview_spray(&id);
                                                }
                                                PoolCategory::Emotes => {
                                                    let id = format!(
                                                        "custom_emote_{}",
                                                        g.config.custom_emotes.len() + 1
                                                    );
                                                    g.config.custom_emotes.push(CustomSprayItem {
                                                        id: id.clone(),
                                                        name: stem,
                                                        file_path,
                                                        sound: None,
                                                    });
                                                    g.apply_config_change();
                                                    g.spawn_preview_action(&SlotAction::Emote {
                                                        emote_ref: id,
                                                    });
                                                }
                                                _ => {}
                                            }
                                        }
                                        cx.notify();
                                    }
                                })),
                        )
                    }),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .text_xs()
                    .text_color(p.text_secondary)
                    .child("点击任意素材即刻替换左侧已选槽位并在桌面预览"),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(
                        div()
                            .id("wheel-asset-pool-scroll")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.pool_scroll)
                            .pr(px(12.0))
                            .py(px(2.0))
                            .child(tile_grid),
                    )
                    .vertical_scrollbar(&self.pool_scroll),
            );

        root = root.child(
            div()
                .flex_1()
                .min_h_0()
                .w_full()
                .rounded(px(12.0))
                .bg(p.card_bg)
                .border_1()
                .border_color(p.card_border)
                .px(px(16.0))
                .py(px(14.0))
                .flex()
                .items_stretch()
                .gap(px(18.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(left_pane),
                )
                .child(div().w(px(1.0)).h_full().bg(p.divider))
                .child(right_pane),
        );

        root
    }

    #[allow(clippy::too_many_arguments)]
    fn pool_tile<F>(
        &self,
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        icon: Option<std::path::PathBuf>,
        equipped_badge: Option<String>,
        round_icon: bool,
        p: MacPalette,
        on_click: F,
    ) -> impl IntoElement
    where
        F: Fn(&gpui_kit::ClickEvent, &mut Window, &mut gpui_kit::App) + 'static,
    {
        let equipped = equipped_badge.is_some();
        let mut tile = div()
            .id(id.into())
            .relative()
            .w(px(86.0))
            .px(px(6.0))
            .py(px(8.0))
            .rounded(px(9.0))
            .cursor_pointer()
            .bg(p.tile_bg)
            .border_1()
            .border_color(if equipped { p.accent } else { p.card_border })
            .hover(move |s| s.bg(p.tile_hover))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(5.0))
            .on_click(on_click);

        if let Some(b) = equipped_badge {
            tile = tile.child(
                div()
                    .absolute()
                    .left(px(4.0))
                    .top(px(4.0))
                    .px(px(4.0))
                    .py(px(1.0))
                    .rounded(px(4.0))
                    .bg(p.accent)
                    .text_size(px(9.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(0xFFFFFF))
                    .child(b),
            );
        }

        if let Some(path) = icon {
            let mut img_box = div()
                .w(px(42.0))
                .h(px(42.0))
                .flex()
                .items_center()
                .justify_center();
            if round_icon {
                img_box = img_box
                    .rounded(px(999.0))
                    .overflow_hidden()
                    .child(img(path).size_full().object_fit(ObjectFit::Cover));
            } else {
                img_box = img_box.child(img(path).size_full().object_fit(ObjectFit::Contain));
            }
            tile = tile.child(img_box);
        } else {
            tile = tile.child(
                div()
                    .w(px(42.0))
                    .h(px(42.0))
                    .rounded(px(8.0))
                    .border_1()
                    .border_color(p.divider)
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_xs()
                    .text_color(p.text_secondary)
                    .child("空"),
            );
        }

        tile.child(
            div()
                .w_full()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_center()
                .text_size(px(10.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.text_primary)
                .child(label.into()),
        )
    }

    // ==================== TAB 3: 效果 ====================
    fn render_effects(
        &self,
        cx: &mut Context<Self>,
        st: &AppState,
        p: MacPalette,
    ) -> impl IntoElement {
        let ping_sz = st.config.ping_size_px.round() as i32;
        let ping_dur = st.config.ping_duration_s;
        let keep_last = st.config.keep_last_ping;
        let colorblind = st.config.colorblind_pings;
        let emote_sz = st.config.emote_size_px.round() as i32;

        let sp = &st.config.spray;
        let max_sp = sp.max_sprays;
        let lifetime = sp.lifetime_secs;
        let sp_size_px = sp.size_px.round() as i32;
        let opacity_pct = (sp.opacity * 100.0).round() as i32;
        let mist_color = sp.mist_color;
        let active_count = st.sprays.len();

        // Top segmented filter: 全部 · 信号 · 喷漆 · 表情
        let mut filter_seg = div()
            .p(px(3.0))
            .rounded(px(8.0))
            .bg(p.seg_track)
            .flex()
            .gap(px(2.0));
        for &f in EffectsFilter::all() {
            let active = f == self.effects_filter;
            filter_seg = filter_seg.child(
                div()
                    .id(SharedString::from(format!("fx-flt-{:?}", f)))
                    .px(px(14.0))
                    .py(px(5.0))
                    .rounded(px(6.0))
                    .cursor_pointer()
                    .bg(if active { p.seg_active } else { rgba(0x00000000) })
                    .text_xs()
                    .font_weight(if active {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(p.text_primary)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.effects_filter = f;
                        cx.notify();
                    }))
                    .child(f.label()),
            );
        }

        let show_pings = matches!(self.effects_filter, EffectsFilter::All | EffectsFilter::Pings);
        let show_sprays = matches!(
            self.effects_filter,
            EffectsFilter::All | EffectsFilter::Sprays
        );
        let show_emotes = matches!(
            self.effects_filter,
            EffectsFilter::All | EffectsFilter::Emotes
        );

        let lifetime_presets: &[(Option<f32>, &'static str)] = &[
            (None, "常驻"),
            (Some(15.0), "15 秒"),
            (Some(30.0), "30 秒"),
            (Some(60.0), "60 秒"),
        ];
        let mut life_seg = div()
            .flex_shrink_0()
            .p(px(3.0))
            .rounded(px(8.0))
            .bg(p.seg_track)
            .flex()
            .gap(px(2.0));
        for &(val, lbl) in lifetime_presets {
            let active = match (lifetime, val) {
                (None, None) => true,
                (Some(a), Some(b)) => (a - b).abs() < 1.0,
                _ => false,
            };
            life_seg = life_seg.child(
                div()
                    .id(SharedString::from(format!("sp-life-{lbl}")))
                    .px(px(9.0))
                    .py(px(4.0))
                    .rounded(px(6.0))
                    .cursor_pointer()
                    .bg(if active { p.seg_active } else { rgba(0x00000000) })
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.text_primary)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Ok(mut g) = this.shared.lock() {
                            g.config.spray.lifetime_secs = val;
                            g.apply_config_change();
                        }
                        cx.notify();
                    }))
                    .child(lbl),
            );
        }

        let mist_presets: &[(Option<u32>, &'static str, Option<u32>)] = &[
            (None, "自动", Some(0x17E5B4)),
            (Some(0xFF4655), "瓦红", Some(0xFF4655)),
            (Some(0x17E5B4), "源能青", Some(0x17E5B4)),
            (Some(0xFACC15), "霓虹黄", Some(0xFACC15)),
            (Some(0xA855F7), "紫电", Some(0xA855F7)),
            (Some(0xECE8E1), "战术白", Some(0xECE8E1)),
            (Some(0), "关闭", None),
        ];
        let mut mist_row = div().flex().flex_wrap().items_center().gap(px(6.0));
        for (m_idx, &(val, lbl, swatch)) in mist_presets.iter().enumerate() {
            let active = mist_color == val;
            let mut chip = div()
                .id(SharedString::from(format!("sp-mist-{m_idx}")))
                .px(px(9.0))
                .py(px(5.0))
                .rounded(px(7.0))
                .cursor_pointer()
                .bg(if active { p.accent } else { p.btn_bg })
                .border_1()
                .border_color(if active { p.accent } else { p.btn_border })
                .flex()
                .items_center()
                .gap(px(5.0))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Ok(mut g) = this.shared.lock() {
                        g.config.spray.mist_color = val;
                        g.apply_config_change();
                    }
                    cx.notify();
                }));
            if let Some(hex) = swatch {
                chip = chip.child(
                    div()
                        .w(px(10.0))
                        .h(px(10.0))
                        .rounded(px(999.0))
                        .bg(rgb(hex))
                        .border_1()
                        .border_color(rgba(0x00000030)),
                );
            }
            chip = chip.child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(if active { rgb(0xFFFFFF) } else { p.btn_text })
                    .child(lbl),
            );
            mist_row = mist_row.child(chip);
        }

        let mut col = div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(div().flex().child(filter_seg));

        if show_pings {
            col = col.child(self.mac_section_title("信号", p)).child(
                self.mac_card(p)
                    .child(
                        self.mac_row("信号尺寸", Some("释放后桌面信号贴图与冲击波半径"), p)
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(self.mac_meter_stepper(
                                        "psz-down",
                                        "psz-up",
                                        format!("{ping_sz} px"),
                                        (ping_sz as f32 - 60.0) / 160.0,
                                        p,
                                        cx.listener(|this, _, _, cx| {
                                            if let Ok(mut g) = this.shared.lock() {
                                                g.config.ping_size_px =
                                                    (g.config.ping_size_px - 10.0)
                                                        .clamp(60.0, 220.0);
                                                g.apply_config_change();
                                            }
                                            cx.notify();
                                        }),
                                        cx.listener(|this, _, _, cx| {
                                            if let Ok(mut g) = this.shared.lock() {
                                                g.config.ping_size_px =
                                                    (g.config.ping_size_px + 10.0)
                                                        .clamp(60.0, 220.0);
                                                g.apply_config_change();
                                            }
                                            cx.notify();
                                        }),
                                    ))
                                    .child(self.mac_btn("psz-preview", "试发", p).on_click(
                                        cx.listener(|this, _, _, cx| {
                                            if let Ok(mut g) = this.shared.lock() {
                                                g.spawn_preview_ping("missing");
                                            }
                                            cx.notify();
                                        }),
                                    )),
                            ),
                    )
                    .child(self.mac_divider(p))
                    .child(
                        self.mac_row("停留时长", Some("单个信号的弹跳与淡出时间"), p)
                            .child(self.mac_meter_stepper(
                                "pdur-down",
                                "pdur-up",
                                format!("{ping_dur:.1} s"),
                                (ping_dur - 1.0) / 7.0,
                                p,
                                cx.listener(|this, _, _, cx| {
                                    if let Ok(mut g) = this.shared.lock() {
                                        g.config.ping_duration_s =
                                            (g.config.ping_duration_s - 0.4).clamp(1.0, 8.0);
                                        g.apply_config_change();
                                    }
                                    cx.notify();
                                }),
                                cx.listener(|this, _, _, cx| {
                                    if let Ok(mut g) = this.shared.lock() {
                                        g.config.ping_duration_s =
                                            (g.config.ping_duration_s + 0.4).clamp(1.0, 8.0);
                                        g.apply_config_change();
                                    }
                                    cx.notify();
                                }),
                            )),
                    )
                    .child(self.mac_divider(p))
                    .child(
                        self.mac_row(
                            "保留最后一个信号",
                            Some("最新信号一直钉在屏幕上，直到下一次打信号或暂停"),
                            p,
                        )
                        .child(
                            Switch::new("sw-keep-last")
                                .checked(keep_last)
                                .on_click(cx.listener(|this, checked: &bool, _, cx| {
                                    if let Ok(mut g) = this.shared.lock() {
                                        g.config.keep_last_ping = *checked;
                                        g.apply_config_change();
                                    }
                                    cx.notify();
                                })),
                        ),
                    )
                    .child(self.mac_divider(p))
                    .child(
                        self.mac_row(
                            "色盲模式贴图",
                            Some("切换为英雄联盟色盲高对比贴图与光环配色"),
                            p,
                        )
                        .child(
                            Switch::new("sw-cb")
                                .checked(colorblind)
                                .on_click(cx.listener(|this, checked: &bool, _, cx| {
                                    if let Ok(mut g) = this.shared.lock() {
                                        g.config.colorblind_pings = *checked;
                                        g.apply_config_change();
                                    }
                                    cx.notify();
                                })),
                        ),
                    ),
            );
        }

        if show_sprays {
            col = col.child(self.mac_section_title("喷漆", p)).child(
                self.mac_card(p)
                    .child(
                        self.mac_row(
                            format!("残留上限（当前 {active_count} 张）"),
                            Some("超出按 FIFO 自动淘汰最早一张；Alt + 中键单点擦除，Ctrl + Alt + Backspace 全清"),
                            p,
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(self.mac_meter_stepper(
                                    "sp-cap-dec",
                                    "sp-cap-inc",
                                    format!("{max_sp} 张"),
                                    (max_sp as f32 - 1.0) / 19.0,
                                    p,
                                    cx.listener(|this, _, _, cx| {
                                        if let Ok(mut g) = this.shared.lock() {
                                            g.config.spray.max_sprays =
                                                g.config.spray.max_sprays.saturating_sub(1).max(1);
                                            g.apply_config_change();
                                        }
                                        cx.notify();
                                    }),
                                    cx.listener(|this, _, _, cx| {
                                        if let Ok(mut g) = this.shared.lock() {
                                            g.config.spray.max_sprays =
                                                (g.config.spray.max_sprays + 1).min(20);
                                            g.apply_config_change();
                                        }
                                        cx.notify();
                                    }),
                                ))
                                .child(
                                    self.mac_danger_btn("sp-clear-all", "清空", p).on_click(
                                        cx.listener(|this, _, _, cx| {
                                            if let Ok(mut g) = this.shared.lock() {
                                                let n = g.sprays.clear_all().len();
                                                g.push_toast(
                                                    "已清空屏幕喷漆",
                                                    format!("共移除 {n} 张残留喷漆"),
                                                    0xFF4655,
                                                );
                                            }
                                            cx.notify();
                                        }),
                                    ),
                                ),
                        ),
                    )
                    .child(self.mac_divider(p))
                    .child(
                        self.mac_row("停留时间", Some("常驻桌面或定时淡出"), p)
                            .child(life_seg),
                    )
                    .child(self.mac_divider(p))
                    .child(
                        self.mac_row("喷漆尺寸", Some("控制喷漆贴图在屏幕上的直径"), p)
                            .child(self.mac_meter_stepper(
                                "sp-sz-dec",
                                "sp-sz-inc",
                                format!("{sp_size_px} px"),
                                (sp_size_px as f32 - 80.0) / 280.0,
                                p,
                                cx.listener(|this, _, _, cx| {
                                    if let Ok(mut g) = this.shared.lock() {
                                        g.config.spray.size_px =
                                            (g.config.spray.size_px - 20.0).clamp(80.0, 360.0);
                                        g.apply_config_change();
                                    }
                                    cx.notify();
                                }),
                                cx.listener(|this, _, _, cx| {
                                    if let Ok(mut g) = this.shared.lock() {
                                        g.config.spray.size_px =
                                            (g.config.spray.size_px + 20.0).clamp(80.0, 360.0);
                                        g.apply_config_change();
                                    }
                                    cx.notify();
                                }),
                            )),
                    )
                    .child(self.mac_divider(p))
                    .child(
                        self.mac_row("不透明度", Some("调节贴图叠加透明度"), p)
                            .child(self.mac_meter_stepper(
                                "sp-op-dec",
                                "sp-op-inc",
                                format!("{opacity_pct}%"),
                                (opacity_pct as f32 - 20.0) / 80.0,
                                p,
                                cx.listener(|this, _, _, cx| {
                                    if let Ok(mut g) = this.shared.lock() {
                                        g.config.spray.opacity =
                                            (g.config.spray.opacity - 0.1).clamp(0.2, 1.0);
                                        g.apply_config_change();
                                    }
                                    cx.notify();
                                }),
                                cx.listener(|this, _, _, cx| {
                                    if let Ok(mut g) = this.shared.lock() {
                                        g.config.spray.opacity =
                                            (g.config.spray.opacity + 0.1).clamp(0.2, 1.0);
                                        g.apply_config_change();
                                    }
                                    cx.notify();
                                }),
                            )),
                    )
                    .child(self.mac_divider(p))
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .w_full()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(12.0))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .flex()
                                            .flex_col()
                                            .gap(px(2.0))
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(p.text_primary)
                                                    .child("喷雾配色"),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(p.text_secondary)
                                                    .child("落画瞬间的瓦罗兰特气溶胶爆散颜色；在「轮盘」页可挑选全部 16 款原版喷漆"),
                                            ),
                                    )
                                    .child(
                                        self.mac_primary_btn("sp-test-mist", "试喷", p).on_click(
                                            cx.listener(|this, _, _, cx| {
                                                if let Ok(mut g) = this.shared.lock() {
                                                    g.spawn_preview_spray("val_wingman_dance");
                                                }
                                                cx.notify();
                                            }),
                                        ),
                                    ),
                            )
                            .child(mist_row),
                    ),
            );
        }

        if show_emotes {
            col = col.child(self.mac_section_title("表情", p)).child(
                self.mac_card(p).child(
                    self.mac_row("表情尺寸", Some("控制动态 WebP 表情在桌面播放的尺寸"), p)
                        .child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(self.mac_meter_stepper(
                                    "esz-down",
                                    "esz-up",
                                    format!("{emote_sz} px"),
                                    (emote_sz as f32 - 80.0) / 220.0,
                                    p,
                                    cx.listener(|this, _, _, cx| {
                                        if let Ok(mut g) = this.shared.lock() {
                                            g.config.emote_size_px =
                                                (g.config.emote_size_px - 15.0).clamp(80.0, 300.0);
                                            g.apply_config_change();
                                        }
                                        cx.notify();
                                    }),
                                    cx.listener(|this, _, _, cx| {
                                        if let Ok(mut g) = this.shared.lock() {
                                            g.config.emote_size_px =
                                                (g.config.emote_size_px + 15.0).clamp(80.0, 300.0);
                                            g.apply_config_change();
                                        }
                                        cx.notify();
                                    }),
                                ))
                                .child(self.mac_btn("esz-preview", "试播", p).on_click(
                                    cx.listener(|this, _, _, cx| {
                                        if let Ok(mut g) = this.shared.lock() {
                                            g.spawn_preview_action(&SlotAction::Emote {
                                                emote_ref: "facepalm".into(),
                                            });
                                        }
                                        cx.notify();
                                    }),
                                )),
                        ),
                ),
            );
        }

        col
    }

    // ==================== TAB 4: 声音 ====================
    fn render_sound(
        &self,
        cx: &mut Context<Self>,
        st: &AppState,
        p: MacPalette,
    ) -> impl IntoElement {
        let vol_pct = (st.config.volume * 100.0).round() as i32;
        let muted = st.config.muted;
        let tick_sound = st.config.tick_sound;
        let spray_sound = st.config.spray.play_sound;
        let total_clips = st.sound_bank.loaded_count();

        div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(self.mac_section_title("音量", p))
            .child(
                self.mac_card(p)
                    .child(
                        self.mac_row("主音量", Some("所有信号、切槽、喷罐与表情原声共享此音量"), p)
                            .child(self.mac_meter_stepper(
                                "vol-down",
                                "vol-up",
                                format!("{vol_pct}%"),
                                vol_pct as f32 / 100.0,
                                p,
                                cx.listener(|this, _, _, cx| {
                                    if let Ok(mut g) = this.shared.lock() {
                                        g.config.volume = (g.config.volume - 0.1).clamp(0.0, 1.0);
                                        g.apply_config_change();
                                    }
                                    cx.notify();
                                }),
                                cx.listener(|this, _, _, cx| {
                                    if let Ok(mut g) = this.shared.lock() {
                                        g.config.volume = (g.config.volume + 0.1).clamp(0.0, 1.0);
                                        g.apply_config_change();
                                    }
                                    cx.notify();
                                }),
                            )),
                    )
                    .child(self.mac_divider(p))
                    .child(
                        self.mac_row("全部静音", Some("关闭所有音频输出，仅保留视觉特效"), p)
                            .child(Switch::new("sw-mute").checked(muted).on_click(cx.listener(
                                |this, checked: &bool, _, cx| {
                                    if let Ok(mut g) = this.shared.lock() {
                                        g.config.muted = *checked;
                                        g.apply_config_change();
                                    }
                                    cx.notify();
                                },
                            ))),
                    ),
            )
            .child(self.mac_section_title("提示音", p))
            .child(
                self.mac_card(p)
                    .child(
                        self.mac_row("轮盘切槽音", Some("在轮盘扇区之间滑动时播放原版滴答声"), p)
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .flex()
                                    .items_center()
                                    .gap(px(10.0))
                                    .child(self.mac_btn("snd-test-tick", "试听", p).on_click(
                                        cx.listener(|this, _, _, _| {
                                            if let Ok(g) = this.shared.lock() {
                                                g.play_sound(&format!("sound:{TICK_SOUND}"), 0.7);
                                            }
                                        }),
                                    ))
                                    .child(
                                        Switch::new("sw-tick")
                                            .checked(tick_sound)
                                            .on_click(cx.listener(|this, checked: &bool, _, cx| {
                                                if let Ok(mut g) = this.shared.lock() {
                                                    g.config.tick_sound = *checked;
                                                    g.apply_config_change();
                                                }
                                                cx.notify();
                                            })),
                                    ),
                            ),
                    )
                    .child(self.mac_divider(p))
                    .child(
                        self.mac_row("喷漆与擦除音效", Some("喷涂时播放气雾声，擦除 / 清屏时播放轻柔擦除消散音"), p)
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(self.mac_btn("snd-test-spray", "试听喷涂", p).on_click(
                                        cx.listener(|this, _, _, _| {
                                            if let Ok(g) = this.shared.lock() {
                                                g.play_sound(&format!("sound:{SPRAY_SOUND}"), 0.85);
                                            }
                                        }),
                                    ))
                                    .child(self.mac_btn("snd-test-erase", "试听擦除", p).on_click(
                                        cx.listener(|this, _, _, _| {
                                            if let Ok(g) = this.shared.lock() {
                                                g.play_sound(
                                                    &format!("sound:{SPRAY_ERASE_SOUND}"),
                                                    0.85,
                                                );
                                            }
                                        }),
                                    ))
                                    .child(
                                        Switch::new("sp-sound")
                                            .checked(spray_sound)
                                            .on_click(cx.listener(|this, checked: &bool, _, cx| {
                                                if let Ok(mut g) = this.shared.lock() {
                                                    g.config.spray.play_sound = *checked;
                                                    g.apply_config_change();
                                                }
                                                cx.notify();
                                            })),
                                    ),
                            ),
                    ),
            )
            .child(self.mac_section_title("音效库", p))
            .child(
                self.mac_card(p).child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(10.0))
                        .child(self.telemetry_pill("已预解码音效", format!("{total_clips} 条"), p))
                        .child(self.telemetry_pill("并发上限", format!("{MAX_CONCURRENT_VOICES} 声道"), p))
                        .child(self.telemetry_pill("解码引擎", "WAV + 纯 Rust Opus".into(), p)),
                ),
            )
    }

    // ==================== TAB 5: 通用 ====================
    fn render_general(
        &self,
        cx: &mut Context<Self>,
        st: &AppState,
        p: MacPalette,
    ) -> impl IntoElement {
        let pause_fs = st.config.pause_in_fullscreen;
        let launch_startup = is_launch_at_startup_enabled();
        let theme_mode = st.config.theme_mode;
        let skipped = st.config.skip_apps.clone();
        let stats = st.hook_stats.clone();
        let cfg_path = st.config_path.clone();
        let cfg_path_str = cfg_path.display().to_string();
        let last_event = st.last_event.clone();

        let mut active_chips = div().flex().flex_wrap().gap(px(8.0));
        if skipped.is_empty() {
            active_chips = active_chips.child(
                div()
                    .text_xs()
                    .text_color(p.text_secondary)
                    .child("暂无例外应用，可从下方运行中应用列表一键添加。"),
            );
        } else {
            for (idx, app) in skipped.iter().enumerate() {
                active_chips = active_chips.child(
                    self.mac_danger_btn(format!("ex-rem-{idx}"), format!("{app}  ×"), p)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Ok(mut g) = this.shared.lock() {
                                if idx < g.config.skip_apps.len() {
                                    g.config.skip_apps.remove(idx);
                                    g.apply_config_change();
                                }
                            }
                            cx.notify();
                        })),
                );
            }
        }

        let mut running_chips = div().flex().flex_wrap().gap(px(8.0));
        for (idx, app) in self.running_apps.iter().enumerate() {
            let already = skipped.iter().any(|s| s.eq_ignore_ascii_case(app));
            let name = app.clone();
            running_chips = running_chips.child(
                div()
                    .id(SharedString::from(format!("ex-add-{idx}")))
                    .px(px(11.0))
                    .py(px(5.0))
                    .rounded(px(7.0))
                    .cursor_pointer()
                    .bg(if already { p.accent } else { p.btn_bg })
                    .border_1()
                    .border_color(if already { p.accent } else { p.btn_border })
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(if already { rgb(0xFFFFFF) } else { p.btn_text })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Ok(mut g) = this.shared.lock() {
                            if let Some(pos) = g
                                .config
                                .skip_apps
                                .iter()
                                .position(|s| s.eq_ignore_ascii_case(&name))
                            {
                                g.config.skip_apps.remove(pos);
                            } else {
                                g.config.skip_apps.push(name.clone());
                            }
                            g.apply_config_change();
                        }
                        cx.notify();
                    }))
                    .child(if already {
                        format!("✓ {app}")
                    } else {
                        format!("+ {app}")
                    }),
            );
        }

        div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(self.mac_section_title("退让", p))
            .child(
                self.mac_card(p)
                    .child(
                        self.mac_row(
                            "独占全屏游戏自动退让",
                            Some("检测到 D3D 独占全屏游戏时自动暂停；普通最大化软件不受影响"),
                            p,
                        )
                        .child(
                            Switch::new("sw-fs")
                                .checked(pause_fs)
                                .on_click(cx.listener(|this, checked: &bool, _, cx| {
                                    if let Ok(mut g) = this.shared.lock() {
                                        g.config.pause_in_fullscreen = *checked;
                                        g.apply_config_change();
                                    }
                                    cx.notify();
                                })),
                        ),
                    )
                    .child(self.mac_divider(p))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.text_secondary)
                                    .child("例外应用（在前台时自动完全退让）"),
                            )
                            .child(active_chips),
                    )
                    .child(self.mac_divider(p))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .w_full()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(p.text_secondary)
                                            .child("运行中的应用（点击切换加入 / 移出）"),
                                    )
                                    .child(self.mac_btn("ex-refresh", "刷新", p).on_click(
                                        cx.listener(|this, _, _, cx| {
                                            this.running_apps = list_running_apps();
                                            cx.notify();
                                        }),
                                    )),
                            )
                            .child(running_chips),
                    ),
            )
            .child(self.mac_section_title("系统", p))
            .child(
                self.mac_card(p)
                    .child(
                        self.mac_row(
                            "开机自动启动",
                            Some("登录 Windows 后静默驻留托盘；关闭设置窗口默认缩进托盘"),
                            p,
                        )
                        .child(
                            Switch::new("sw-startup")
                                .checked(launch_startup)
                                .on_click(cx.listener(|this, checked: &bool, _, cx| {
                                    if let Ok(mut g) = this.shared.lock() {
                                        match set_launch_at_startup(*checked) {
                                            Ok(()) => {
                                                g.config.launch_at_startup = *checked;
                                                g.apply_config_change();
                                            }
                                            Err(err) => {
                                                g.config_notice = Some(err);
                                            }
                                        }
                                    }
                                    cx.notify();
                                })),
                        ),
                    )
                    .child(self.mac_divider(p))
                    .child(
                        self.mac_row("外观", Some("苹果浅色 / 深色模式即时切换"), p)
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .p(px(3.0))
                                    .rounded(px(8.0))
                                    .bg(p.seg_track)
                                    .flex()
                                    .gap(px(3.0))
                                    .child(
                                        div()
                                            .id("gen-theme-light")
                                            .px(px(12.0))
                                            .py(px(4.0))
                                            .rounded(px(6.0))
                                            .cursor_pointer()
                                            .bg(if theme_mode == UiThemeMode::Light {
                                                p.seg_active
                                            } else {
                                                rgba(0x00000000)
                                            })
                                            .text_xs()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(p.text_primary)
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.set_theme_mode(UiThemeMode::Light, window, cx);
                                            }))
                                            .child("浅色"),
                                    )
                                    .child(
                                        div()
                                            .id("gen-theme-dark")
                                            .px(px(12.0))
                                            .py(px(4.0))
                                            .rounded(px(6.0))
                                            .cursor_pointer()
                                            .bg(if theme_mode == UiThemeMode::Dark {
                                                p.seg_active
                                            } else {
                                                rgba(0x00000000)
                                            })
                                            .text_xs()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(p.text_primary)
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.set_theme_mode(UiThemeMode::Dark, window, cx);
                                            }))
                                            .child("深色"),
                                    ),
                            ),
                    ),
            )
            .child(self.mac_section_title("诊断", p))
            .child(
                self.mac_card(p)
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(10.0))
                            .child(self.telemetry_pill(
                                "Hook 均值",
                                format!("{:.1} µs", stats.avg_us),
                                p,
                            ))
                            .child(self.telemetry_pill(
                                "P99 延迟",
                                format!("{:.1} µs", stats.p99_us),
                                p,
                            ))
                            .child(self.telemetry_pill(
                                "采样次数",
                                format!("{}", stats.samples),
                                p,
                            )),
                    )
                    .child(self.mac_divider(p))
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(12.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(p.text_secondary)
                                            .child(format!("最近事件：{last_event}")),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(p.text_secondary)
                                            .child(format!("配置：{cfg_path_str}")),
                                    ),
                            )
                            .child(self.mac_btn("gen-open-cfg", "打开目录", p).on_click(
                                move |_, _, _| {
                                    if let Some(dir) = cfg_path.parent() {
                                        let _ = std::fs::create_dir_all(dir);
                                        let _ = std::process::Command::new("explorer")
                                            .arg(dir)
                                            .spawn();
                                    }
                                },
                            )),
                    ),
            )
    }
}

fn slot_direction_name(idx: usize, total: usize) -> &'static str {
    if total == 8 {
        match idx {
            0 => "上",
            1 => "右上",
            2 => "右",
            3 => "右下",
            4 => "下",
            5 => "左下",
            6 => "左",
            7 => "左上",
            _ => "槽位",
        }
    } else if total == 4 {
        match idx {
            0 => "上",
            1 => "右",
            2 => "下",
            3 => "左",
            _ => "槽位",
        }
    } else if total == 6 {
        match idx {
            0 => "上",
            1 => "右上",
            2 => "右下",
            3 => "下",
            4 => "左下",
            5 => "左上",
            _ => "槽位",
        }
    } else {
        match idx {
            0 => "12点",
            1 => "1点",
            2 => "2点",
            3 => "3点",
            4 => "4点",
            5 => "5点",
            6 => "6点",
            7 => "7点",
            8 => "8点",
            9 => "9点",
            10 => "10点",
            11 => "11点",
            _ => "槽位",
        }
    }
}

fn trigger_mode_label(t: &TriggerMode) -> &'static str {
    match t {
        TriggerMode::KeyDrag { .. } => "按键 + 鼠标拖拽",
        TriggerMode::MouseDrag { .. } => "纯鼠标拖拽",
        TriggerMode::KeyClick { .. } => "按键 + 鼠标点击",
        TriggerMode::KeyHold { .. } => "按住按键呼出",
        TriggerMode::KeyToggle { .. } => "点按切换呼出",
        TriggerMode::InstantHotkey { .. } => "瞬间热键触发",
    }
}

fn format_binding_target(t: &BindingTarget, wheels: &[(WheelId, String)]) -> String {
    match t {
        BindingTarget::OpenWheel { wheel_id } => {
            let name = wheels
                .iter()
                .find(|(id, _)| id == wheel_id)
                .map(|(_, n)| n.as_str())
                .unwrap_or(&wheel_id.0);
            format!("打开轮盘：{name}")
        }
        BindingTarget::QuickAction { action } => {
            format!("动作：{}", slot_display_name(action, None))
        }
        BindingTarget::ToggleEnabled => "全局启用 / 暂停".into(),
        BindingTarget::ClearAllSprays => "一键清空屏幕所有喷漆".into(),
        BindingTarget::EraseSprayAtCursor => "擦除光标处顶层喷漆".into(),
    }
}

fn format_binding_target_short(t: &BindingTarget, wheels: &[(WheelId, String)]) -> String {
    match t {
        BindingTarget::OpenWheel { wheel_id } => wheels
            .iter()
            .find(|(id, _)| id == wheel_id)
            .map(|(_, n)| n.clone())
            .unwrap_or_else(|| wheel_id.0.clone()),
        BindingTarget::QuickAction { action } => slot_display_name(action, None),
        BindingTarget::ToggleEnabled => "全局暂停".into(),
        BindingTarget::ClearAllSprays => "清空喷漆".into(),
        BindingTarget::EraseSprayAtCursor => "擦除喷漆".into(),
    }
}

fn extract_chord(t: &TriggerMode) -> Option<KeyChord> {
    match t {
        TriggerMode::KeyDrag { chord, .. }
        | TriggerMode::KeyClick { chord, .. }
        | TriggerMode::KeyHold { chord }
        | TriggerMode::KeyToggle { chord, .. }
        | TriggerMode::InstantHotkey { chord } => Some(*chord),
        TriggerMode::MouseDrag { .. } => None,
    }
}

fn extract_button(t: &TriggerMode) -> Option<MouseButton> {
    match t {
        TriggerMode::KeyDrag { button, .. }
        | TriggerMode::MouseDrag { button }
        | TriggerMode::KeyClick { button, .. } => Some(*button),
        TriggerMode::KeyToggle { confirm_button, .. } => Some(*confirm_button),
        TriggerMode::KeyHold { .. } | TriggerMode::InstantHotkey { .. } => None,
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
                self.render_wheels(cx, &guard, p).into_any_element()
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
