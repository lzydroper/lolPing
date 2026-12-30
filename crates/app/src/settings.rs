use std::sync::{Arc, Mutex};

use gpui_kit::assets::IconName;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{Icon, Theme, ThemeMode, TitleBar};
use gpui_kit::{
    div, img, prelude::*, px, rgb, rgba, Context, FontWeight, ObjectFit, Rgba, SharedString,
    Window,
};
use lolping_audio::MAX_CONCURRENT_VOICES;
use lolping_core::binding::{
    detect_conflicts, format_trigger, vk, Binding, BindingTarget, CancelPolicy, KeyChord,
    ModifierSide, ModifierSpec, MouseButton, TriggerMode,
};
use lolping_core::catalog::{ALL_EMOTES, ALL_PINGS, BUILTIN_SPRAYS};
use lolping_core::config::{AppConfig, CustomSprayItem, UiThemeMode};
use lolping_core::wheel::{
    SlotAction, SubWheelOpenMode, WheelCommand, WheelDef, WheelId, WheelSlot,
};
use lolping_win_hook::{list_running_apps, pick_image_file_dialog};

use crate::state::{
    resolve_ping_texture, resolve_slot_icon, resolve_spray_image, slot_display_name, AppState,
};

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SettingsTab {
    General,
    Bindings,
    Wheels,
    Sprays,
    Exceptions,
}

impl SettingsTab {
    fn all() -> &'static [Self] {
        &[
            Self::General,
            Self::Bindings,
            Self::Wheels,
            Self::Sprays,
            Self::Exceptions,
        ]
    }

    fn title(self) -> &'static str {
        match self {
            Self::General => "通用与音频",
            Self::Bindings => "快捷键与触发",
            Self::Wheels => "轮盘与二级菜单",
            Self::Sprays => "喷漆与表情",
            Self::Exceptions => "例外应用",
        }
    }

    fn subtitle(self) -> &'static str {
        match self {
            Self::General => "外观主题、全局开关、信号尺寸与音频池参数",
            Self::Bindings => "自由组合左/右/中/侧键与 Win/Alt/Ctrl/任意按键",
            Self::Wheels => "混合信号、表情、喷漆与二级嵌套子轮盘布局",
            Self::Sprays => "Valorant / CS2 风格桌面残留喷漆队列与自定义图库",
            Self::Exceptions => "前台运行指定应用时自动完全退让，不拦截任何操作",
        }
    }

    fn icon_name(self) -> IconName {
        match self {
            Self::General => IconName::Settings,
            Self::Bindings => IconName::Settings2,
            Self::Wheels => IconName::ChartPie,
            Self::Sprays => IconName::Palette,
            Self::Exceptions => IconName::Ban,
        }
    }

    fn badge_color(self) -> Rgba {
        match self {
            Self::General => rgb(0x8E8E93),
            Self::Bindings => rgb(0x007AFF),
            Self::Wheels => rgb(0xAF52DE),
            Self::Sprays => rgb(0xFF9500),
            Self::Exceptions => rgb(0xFF3B30),
        }
    }
}

pub struct SettingsView {
    pub shared: Arc<Mutex<AppState>>,
    active_tab: SettingsTab,
    selected_wheel_idx: usize,
    running_apps: Vec<String>,
    synced_theme: Option<UiThemeMode>,
}

impl SettingsView {
    pub fn new(shared: Arc<Mutex<AppState>>) -> Self {
        Self {
            shared,
            active_tab: SettingsTab::General,
            selected_wheel_idx: 0,
            running_apps: list_running_apps(),
            synced_theme: None,
        }
    }

    fn mac_card(&self, p: MacPalette) -> gpui_kit::Div {
        div()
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
            left = left.child(
                div()
                    .text_xs()
                    .text_color(p.text_secondary)
                    .child(sub),
            );
        }
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(16.0))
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

    /// Apple-style progress bar + value pill + crisp `−` / `+` stepper controls.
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
        let bar_w = 88.0f32;
        let fill_w = (bar_w * ratio_01.clamp(0.0, 1.0)).max(4.0);
        div()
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
                    .min_w(px(52.0))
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

        let mut nav_col = div().flex().flex_col().gap(px(3.0));
        for &tab in SettingsTab::all() {
            let active = tab == self.active_tab;
            nav_col = nav_col.child(
                div()
                    .id(SharedString::from(format!("nav-{:?}", tab)))
                    .px(px(10.0))
                    .py(px(7.0))
                    .rounded(px(8.0))
                    .cursor_pointer()
                    .bg(if active { p.accent } else { rgba(0x00000000) })
                    .hover(move |s| {
                        s.bg(if active { p.accent } else { p.nav_hover })
                    })
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.active_tab = tab;
                        if tab == SettingsTab::Exceptions {
                            this.running_apps = list_running_apps();
                        }
                        cx.notify();
                    }))
                    .child(
                        // Classic macOS System Settings colored rounded-square icon badge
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
                            .text_color(if active {
                                rgb(0xFFFFFF)
                            } else {
                                p.text_primary
                            })
                            .child(tab.title()),
                    ),
            );
        }

        // Compact Light / Dark segmented switcher at bottom of sidebar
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
            .w(px(228.0))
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
                    .gap(px(16.0))
                    .child(
                        // App identity header card
                        div()
                            .px(px(8.0))
                            .py(px(6.0))
                            .flex()
                            .items_center()
                            .gap(px(10.0))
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
                                                        "全局穿透运行中"
                                                    } else {
                                                        "已暂停"
                                                    }),
                                            ),
                                    ),
                            ),
                    )
                    .child(nav_col),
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

    fn render_general(
        &self,
        cx: &mut Context<Self>,
        st: &AppState,
        p: MacPalette,
    ) -> impl IntoElement {
        let enabled = st.enabled;
        let pause_fs = st.config.pause_in_fullscreen;
        let colorblind = st.config.colorblind_pings;
        let show_labels = st.config.show_wheel_labels;
        let theme_mode = st.config.theme_mode;
        let tick_sound = st.config.tick_sound;
        let muted = st.config.muted;
        let vol_pct = (st.config.volume * 100.0).round() as i32;
        let ping_sz = st.config.ping_size_px.round() as i32;
        let ping_dur = st.config.ping_duration_s;
        let drag_px = st.config.drag_threshold_px;
        let stats = st.hook_stats.clone();
        let cfg_path = st.config_path.display().to_string();
        let last_event = st.last_event.clone();
        let notice = st.config_notice.clone();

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
            .child(self.mac_section_title("核心开关", p))
            .child(
                self.mac_card(p)
                    .child(
                        self.mac_row(
                            "启用全局桌面信号轮盘",
                            Some("默认 Alt + 左键拖拽呼出信号轮盘，Win + 右键拖拽呼出喷漆轮盘；Ctrl + Alt + P 随时暂停"),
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
                    .child(
                        self.mac_row(
                            "独占全屏游戏自动退让",
                            Some("检测到 D3D 独占全屏游戏时自动暂停拦截；普通最大化窗口（浏览器 / IDE）不受影响"),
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
                    ),
            )
            .child(self.mac_section_title("外观与轮盘风格", p))
            .child(
                self.mac_card(p)
                    .child(
                        self.mac_row(
                            "设置界面外观",
                            Some("苹果 macOS 系统设置风格，支持浅色 / 深色即时切换"),
                            p,
                        )
                        .child(
                            div()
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
                    )
                    .child(self.mac_divider(p))
                    .child(
                        self.mac_row(
                            "轮盘扇区显示文字标签",
                            Some("默认关闭，1:1 还原英雄联盟纯净大图标风格（选中项名称固定显示在轮盘中心）"),
                            p,
                        )
                        .child(
                            Switch::new("sw-wheel-labels")
                                .checked(show_labels)
                                .on_click(cx.listener(|this, checked: &bool, _, cx| {
                                    if let Ok(mut g) = this.shared.lock() {
                                        g.config.show_wheel_labels = *checked;
                                        g.apply_config_change();
                                    }
                                    cx.notify();
                                })),
                        ),
                    )
                    .child(self.mac_divider(p))
                    .child(
                        self.mac_row(
                            "色盲模式信号贴图",
                            Some("切换为英雄联盟色盲高对比贴图与光环配色（粉 / 酸橙 / 柠檬黄 / 亮蓝）"),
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
            )
            .child(self.mac_section_title("音频与信号动效", p))
            .child(
                self.mac_card(p)
                    .child(
                        self.mac_row("主音量", Some("所有信号、切槽与喷漆原声共享此音量"), p)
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
                        self.mac_row("全部静音", Some("关闭所有提示音（不影响视觉特效）"), p)
                            .child(Switch::new("sw-mute").checked(muted).on_click(cx.listener(
                                |this, checked: &bool, _, cx| {
                                    if let Ok(mut g) = this.shared.lock() {
                                        g.config.muted = *checked;
                                        g.apply_config_change();
                                    }
                                    cx.notify();
                                },
                            ))),
                    )
                    .child(self.mac_divider(p))
                    .child(
                        self.mac_row("切槽滴答音效", Some("在轮盘各扇区之间滑动时播放原版 button.wav"), p)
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
                    )
                    .child(self.mac_divider(p))
                    .child(
                        self.mac_row("信号图标尺寸", Some("控制释放后桌面信号贴图与冲击波半径"), p)
                            .child(
                                div()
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
                                                    (g.config.ping_size_px - 10.0).clamp(60.0, 220.0);
                                                g.apply_config_change();
                                            }
                                            cx.notify();
                                        }),
                                        cx.listener(|this, _, _, cx| {
                                            if let Ok(mut g) = this.shared.lock() {
                                                g.config.ping_size_px =
                                                    (g.config.ping_size_px + 10.0).clamp(60.0, 220.0);
                                                g.apply_config_change();
                                            }
                                            cx.notify();
                                        }),
                                    ))
                                    .child(self.mac_btn("psz-preview", "试发信号", p).on_click(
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
                        self.mac_row("信号停留时长", Some("单个信号的完整弹跳与淡出时间"), p)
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
                        self.mac_row("拖拽判定阈值", Some("移动超过该像素才展开轮盘，短按自动回放原操作"), p)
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
            .child(self.mac_section_title("运行遥测与配置", p))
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
                                "已加载音效",
                                format!("{} 条（上限 {} 并发）", st.sound_bank.loaded_count(), MAX_CONCURRENT_VOICES),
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
                            .text_xs()
                            .text_color(p.text_secondary)
                            .child(format!("最近事件：{last_event}")),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(p.text_secondary)
                            .child(format!("配置文件：{cfg_path}")),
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

    fn render_bindings(
        &self,
        cx: &mut Context<Self>,
        st: &AppState,
        p: MacPalette,
    ) -> impl IntoElement {
        let bindings = st.config.bindings.clone();
        let conflicts = detect_conflicts(&bindings);
        let wheel_ids: Vec<WheelId> = st.config.wheels.iter().map(|w| w.id.clone()).collect();

        let mut list = div().flex().flex_col().gap(px(10.0));
        for (idx, b) in bindings.iter().enumerate() {
            let trig_str = format_trigger(&b.trigger);
            let target_str = match &b.target {
                BindingTarget::OpenWheel { wheel_id } => format!("打开轮盘：{}", wheel_id.0),
                BindingTarget::QuickAction { action } => {
                    format!("动作：{}", slot_display_name(action, None))
                }
                BindingTarget::ToggleEnabled => "全局启用 / 暂停".into(),
                BindingTarget::ClearAllSprays => "一键清空屏幕所有喷漆".into(),
                BindingTarget::EraseSprayAtCursor => "擦除光标处顶层喷漆".into(),
            };
            let wheel_ids_c = wheel_ids.clone();

            list = list.child(
                self.mac_card(p)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(12.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(10.0))
                                    .child(
                                        // Crisp macOS keycap pill
                                        div()
                                            .px(px(10.0))
                                            .py(px(4.0))
                                            .rounded(px(6.0))
                                            .bg(p.keycap_bg)
                                            .border_1()
                                            .border_color(p.keycap_border)
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(p.text_primary)
                                            .child(trig_str),
                                    )
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(p.text_primary)
                                            .child(target_str),
                                    ),
                            )
                            .child(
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
                    )
                    .child(self.mac_divider(p))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                self.mac_btn(format!("b-btn-{idx}"), "切换鼠标键", p)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let Ok(mut g) = this.shared.lock() {
                                            if let Some(item) = g.config.bindings.get_mut(idx) {
                                                item.trigger = cycle_mouse_button(&item.trigger);
                                                g.apply_config_change();
                                            }
                                        }
                                        cx.notify();
                                    })),
                            )
                            .child(
                                self.mac_btn(format!("b-mod-{idx}"), "切换修饰/按键", p)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let Ok(mut g) = this.shared.lock() {
                                            if let Some(item) = g.config.bindings.get_mut(idx) {
                                                item.trigger = cycle_modifier(&item.trigger);
                                                g.apply_config_change();
                                            }
                                        }
                                        cx.notify();
                                    })),
                            )
                            .child(
                                self.mac_btn(format!("b-mode-{idx}"), "切换触发模式", p)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let Ok(mut g) = this.shared.lock() {
                                            if let Some(item) = g.config.bindings.get_mut(idx) {
                                                item.trigger = cycle_mode(&item.trigger);
                                                g.apply_config_change();
                                            }
                                        }
                                        cx.notify();
                                    })),
                            )
                            .child(
                                self.mac_btn(format!("b-tgt-{idx}"), "切换目标", p)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let Ok(mut g) = this.shared.lock() {
                                            if let Some(item) = g.config.bindings.get_mut(idx) {
                                                item.target = match &item.target {
                                                    BindingTarget::OpenWheel { wheel_id } => {
                                                        if let Some(pos) = wheel_ids_c
                                                            .iter()
                                                            .position(|w| w == wheel_id)
                                                        {
                                                            if pos + 1 < wheel_ids_c.len() {
                                                                BindingTarget::OpenWheel {
                                                                    wheel_id: wheel_ids_c[pos + 1]
                                                                        .clone(),
                                                                }
                                                            } else {
                                                                BindingTarget::EraseSprayAtCursor
                                                            }
                                                        } else {
                                                            BindingTarget::EraseSprayAtCursor
                                                        }
                                                    }
                                                    BindingTarget::EraseSprayAtCursor => {
                                                        BindingTarget::ClearAllSprays
                                                    }
                                                    BindingTarget::ClearAllSprays => {
                                                        BindingTarget::ToggleEnabled
                                                    }
                                                    _ => BindingTarget::OpenWheel {
                                                        wheel_id: wheel_ids_c
                                                            .first()
                                                            .cloned()
                                                            .unwrap_or_else(|| {
                                                                WheelId::new("ping_main")
                                                            }),
                                                    },
                                                };
                                                g.apply_config_change();
                                            }
                                        }
                                        cx.notify();
                                    })),
                            )
                            .child(
                                self.mac_danger_btn(format!("b-del-{idx}"), "删除", p)
                                    .on_click(cx.listener(move |this, _, _, cx| {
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
                    ),
            );
        }

        div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(self.mac_section_title("快捷键与鼠标触发绑定（自动规避取消键冲突）", p))
                    .child(
                        div()
                            .flex()
                            .gap(px(8.0))
                            .child(
                                self.mac_primary_btn("b-add", "+ 新增绑定", p).on_click(
                                    cx.listener(|this, _, _, cx| {
                                        if let Ok(mut g) = this.shared.lock() {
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
                                        }
                                        cx.notify();
                                    }),
                                ),
                            )
                            .child(
                                self.mac_btn("b-reset", "恢复默认", p).on_click(cx.listener(
                                    |this, _, _, cx| {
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
    }

    fn render_wheels(
        &self,
        cx: &mut Context<Self>,
        st: &AppState,
        p: MacPalette,
    ) -> impl IntoElement {
        let wheels = st.config.wheels.clone();
        let all_ids: Vec<WheelId> = wheels.iter().map(|w| w.id.clone()).collect();
        let cur_idx = self
            .selected_wheel_idx
            .min(wheels.len().saturating_sub(1));

        let mut tabs = div().flex().flex_wrap().items_center().gap(px(8.0));
        for (i, w) in wheels.iter().enumerate() {
            let active = i == cur_idx;
            tabs = tabs.child(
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
                        cx.notify();
                    }))
                    .child(format!("{} ({} 槽)", w.name, w.slots.len())),
            );
        }
        tabs = tabs.child(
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
                                    action: SlotAction::Ping {
                                        ping_id: "missing".into(),
                                    },
                                },
                                WheelSlot {
                                    label: None,
                                    accent_color: None,
                                    action: SlotAction::Spray {
                                        spray_id: "default_missing".into(),
                                    },
                                },
                                WheelSlot {
                                    label: None,
                                    accent_color: None,
                                    action: SlotAction::Emote {
                                        emote_ref: "facepalm".into(),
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
                        g.apply_config_change();
                    }
                    cx.notify();
                })),
        );

        let mut body = div().flex().flex_col().gap(px(14.0)).child(tabs);

        if let Some(w) = wheels.get(cur_idx) {
            let cur_wheel_id = w.id.clone();
            let sz_px = w.size_px.round() as i32;

            let mut slot_rows = div().flex().flex_col().gap(px(8.0));
            for (s_idx, slot) in w.slots.iter().enumerate() {
                let kind_badge = match &slot.action {
                    SlotAction::Ping { .. } => ("信号", rgb(0x007AFF)),
                    SlotAction::Emote { .. } => ("表情", rgb(0x30B0C7)),
                    SlotAction::Spray { .. } => ("喷漆", rgb(0xFF9500)),
                    SlotAction::SubWheel { .. } => ("二级轮盘", rgb(0xAF52DE)),
                    SlotAction::Command { .. } => ("指令", rgb(0xFF3B30)),
                    SlotAction::Empty => ("空", rgb(0x8E8E93)),
                };
                let name = slot_display_name(&slot.action, slot.label.as_deref());
                let icon_path = resolve_slot_icon(
                    &slot.action,
                    st.config.colorblind_pings,
                    &st.assets_dir,
                    &st.config.custom_sprays,
                );
                let all_ids_c = all_ids.clone();
                let cur_wid_c = cur_wheel_id.clone();
                let all_ids_c2 = all_ids.clone();
                let cur_wid_c2 = cur_wheel_id.clone();

                let mut row = div()
                    .px(px(12.0))
                    .py(px(8.0))
                    .rounded(px(10.0))
                    .bg(p.tile_bg)
                    .border_1()
                    .border_color(p.card_border)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(10.0));

                let mut left = div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        div()
                            .w(px(22.0))
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text_secondary)
                            .child(format!("#{}", s_idx + 1)),
                    );
                if let Some(path) = icon_path {
                    left = left.child(
                        div()
                            .w(px(34.0))
                            .h(px(34.0))
                            .rounded(px(8.0))
                            .bg(rgba(0x11292CE0))
                            .border_1()
                            .border_color(rgba(0xC8AA6E88))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                img(path)
                                    .w(px(26.0))
                                    .h(px(26.0))
                                    .object_fit(ObjectFit::Contain),
                            ),
                    );
                }
                left = left
                    .child(
                        div()
                            .px(px(7.0))
                            .py(px(2.0))
                            .rounded(px(5.0))
                            .bg(kind_badge.1)
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(0xFFFFFF))
                            .child(kind_badge.0),
                    )
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.text_primary)
                            .child(name),
                    );

                row = row.child(left).child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            self.mac_btn(format!("s-kind-{cur_idx}-{s_idx}"), "换类型", p)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Ok(mut g) = this.shared.lock() {
                                        if let Some(wh) = g.config.wheels.get_mut(cur_idx) {
                                            if let Some(sl) = wh.slots.get_mut(s_idx) {
                                                sl.action = cycle_slot_kind(
                                                    &sl.action,
                                                    &cur_wid_c,
                                                    &all_ids_c,
                                                );
                                                sl.label = None;
                                                g.apply_config_change();
                                            }
                                        }
                                    }
                                    cx.notify();
                                })),
                        )
                        .child(
                            self.mac_btn(format!("s-item-{cur_idx}-{s_idx}"), "换素材", p)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Ok(mut g) = this.shared.lock() {
                                        let custom = g.config.custom_sprays.clone();
                                        if let Some(wh) = g.config.wheels.get_mut(cur_idx) {
                                            if let Some(sl) = wh.slots.get_mut(s_idx) {
                                                sl.action = cycle_slot_item(
                                                    &sl.action,
                                                    &cur_wid_c2,
                                                    &all_ids_c2,
                                                    &custom,
                                                );
                                                sl.label = None;
                                                g.apply_config_change();
                                            }
                                        }
                                    }
                                    cx.notify();
                                })),
                        )
                        .child(
                            self.mac_danger_btn(format!("s-del-{cur_idx}-{s_idx}"), "×", p)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Ok(mut g) = this.shared.lock() {
                                        if let Some(wh) = g.config.wheels.get_mut(cur_idx) {
                                            if wh.slots.len() > 2 && s_idx < wh.slots.len() {
                                                wh.slots.remove(s_idx);
                                                g.apply_config_change();
                                            }
                                        }
                                    }
                                    cx.notify();
                                })),
                        ),
                );
                slot_rows = slot_rows.child(row);
            }

            body = body.child(
                self.mac_card(p)
                    .child(
                        self.mac_row(
                            format!("{} — 轮盘直径", w.name),
                            Some("支持 4~12 个异构槽位；二级轮盘在悬停 150ms 或外推边缘时自动展开"),
                            p,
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
                    .child(self.mac_divider(p))
                    .child(slot_rows)
                    .child(
                        div().flex().justify_end().child(
                            self.mac_primary_btn("s-add-slot", "+ 添加槽位", p)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Ok(mut g) = this.shared.lock() {
                                        if let Some(wh) = g.config.wheels.get_mut(cur_idx) {
                                            if wh.slots.len() < 12 {
                                                wh.slots.push(WheelSlot {
                                                    label: None,
                                                    accent_color: None,
                                                    action: SlotAction::Ping {
                                                        ping_id: "generic".into(),
                                                    },
                                                });
                                                g.apply_config_change();
                                            }
                                        }
                                    }
                                    cx.notify();
                                })),
                        ),
                    ),
            );
        }

        body
    }

    fn render_sprays(
        &self,
        cx: &mut Context<Self>,
        st: &AppState,
        p: MacPalette,
    ) -> impl IntoElement {
        let sp = &st.config.spray;
        let max_sp = sp.max_sprays;
        let lifetime = sp.lifetime_secs;
        let size_px = sp.size_px.round() as i32;
        let opacity_pct = (sp.opacity * 100.0).round() as i32;
        let sound_on = sp.play_sound;
        let active_count = st.sprays.len();

        let lifetime_presets: &[(Option<f32>, &'static str)] = &[
            (None, "常驻"),
            (Some(15.0), "15 秒"),
            (Some(30.0), "30 秒"),
            (Some(60.0), "60 秒"),
        ];
        let mut life_seg = div()
            .p(px(3.0))
            .rounded(px(8.0))
            .bg(p.seg_track)
            .flex()
            .gap(px(3.0));
        for &(val, lbl) in lifetime_presets {
            let active = match (lifetime, val) {
                (None, None) => true,
                (Some(a), Some(b)) => (a - b).abs() < 1.0,
                _ => false,
            };
            life_seg = life_seg.child(
                div()
                    .id(SharedString::from(format!("sp-life-{lbl}")))
                    .px(px(10.0))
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

        let mut gallery = div().flex().flex_wrap().gap(px(10.0));
        for item in BUILTIN_SPRAYS {
            let id = item.id.to_string();
            let path = resolve_spray_image(&st.assets_dir, item.id, &st.config.custom_sprays);
            gallery = gallery.child(
                div()
                    .id(SharedString::from(format!("sp-bi-{}", item.id)))
                    .w(px(104.0))
                    .p(px(10.0))
                    .rounded(px(10.0))
                    .bg(p.tile_bg)
                    .border_1()
                    .border_color(p.card_border)
                    .cursor_pointer()
                    .hover(move |s| s.bg(p.tile_hover))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(8.0))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Ok(mut g) = this.shared.lock() {
                            g.spawn_preview_spray(&id);
                        }
                        cx.notify();
                    }))
                    .child(
                        img(path)
                            .w(px(56.0))
                            .h(px(56.0))
                            .object_fit(ObjectFit::Contain),
                    )
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.text_primary)
                            .child(item.name_zh),
                    ),
            );
        }

        for (c_idx, item) in st.config.custom_sprays.iter().enumerate() {
            let id = item.id.clone();
            let path = resolve_spray_image(&st.assets_dir, &item.id, &st.config.custom_sprays);
            gallery = gallery.child(
                div()
                    .id(SharedString::from(format!("sp-cu-{c_idx}")))
                    .w(px(104.0))
                    .p(px(10.0))
                    .rounded(px(10.0))
                    .bg(p.tile_bg)
                    .border_1()
                    .border_color(p.accent)
                    .cursor_pointer()
                    .hover(move |s| s.bg(p.tile_hover))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(8.0))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Ok(mut g) = this.shared.lock() {
                            g.spawn_preview_spray(&id);
                        }
                        cx.notify();
                    }))
                    .child(
                        img(path)
                            .w(px(56.0))
                            .h(px(56.0))
                            .object_fit(ObjectFit::Contain),
                    )
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.text_primary)
                            .child(item.name.clone()),
                    ),
            );
        }

        div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(self.mac_section_title("喷漆规则（CS2 / Valorant 风格桌面残留贴图）", p))
            .child(
                self.mac_card(p)
                    .child(
                        self.mac_row(
                            format!("同时残留上限（当前 {active_count} 张）"),
                            Some("超出上限按 FIFO 自动淘汰最早一张；Alt + 中键单点擦除，Ctrl + Alt + Backspace 全清"),
                            p,
                        )
                        .child(
                            div()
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
                                    self.mac_danger_btn("sp-clear-all", "清空全部", p)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            if let Ok(mut g) = this.shared.lock() {
                                                g.sprays.clear_all();
                                                g.last_event = "已清空屏幕所有喷漆".into();
                                            }
                                            cx.notify();
                                        })),
                                ),
                        ),
                    )
                    .child(self.mac_divider(p))
                    .child(
                        self.mac_row(
                            "喷漆停留时间",
                            Some("选择常驻桌面（直到顶掉或手动清除）或定时自动淡出"),
                            p,
                        )
                        .child(life_seg),
                    )
                    .child(self.mac_divider(p))
                    .child(
                        self.mac_row("喷漆尺寸", Some("控制新喷漆在屏幕上的默认直径"), p)
                            .child(self.mac_meter_stepper(
                                "sp-sz-dec",
                                "sp-sz-inc",
                                format!("{size_px} px"),
                                (size_px as f32 - 80.0) / 280.0,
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
                        self.mac_row("喷漆不透明度与音效", Some("调节贴图透明度及落画提示音"), p)
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(14.0))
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
                                    ))
                                    .child(
                                        Switch::new("sp-sound")
                                            .checked(sound_on)
                                            .label("音效")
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
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(self.mac_section_title("喷漆素材库（点击缩略图可直接在桌面试喷）", p))
                    .child(
                        self.mac_primary_btn("sp-import", "+ 导入自定义图片…", p)
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(path) = pick_image_file_dialog() {
                                    if let Ok(mut g) = this.shared.lock() {
                                        let stem = path
                                            .file_stem()
                                            .and_then(|s| s.to_str())
                                            .unwrap_or("自定义喷漆")
                                            .to_string();
                                        let id = format!(
                                            "custom_{}",
                                            g.config.custom_sprays.len() + 1
                                        );
                                        g.config.custom_sprays.push(CustomSprayItem {
                                            id: id.clone(),
                                            name: stem,
                                            file_path: path.to_string_lossy().to_string(),
                                            sound: None,
                                        });
                                        g.apply_config_change();
                                        g.spawn_preview_spray(&id);
                                    }
                                    cx.notify();
                                }
                            })),
                    ),
            )
            .child(self.mac_card(p).child(gallery))
    }

    fn render_exceptions(
        &self,
        cx: &mut Context<Self>,
        st: &AppState,
        p: MacPalette,
    ) -> impl IntoElement {
        let skipped = st.config.skip_apps.clone();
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
                            if !g
                                .config
                                .skip_apps
                                .iter()
                                .any(|s| s.eq_ignore_ascii_case(&name))
                            {
                                g.config.skip_apps.push(name.clone());
                                g.apply_config_change();
                            }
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
            .child(self.mac_section_title("已排除的应用（在前台时自动完全退让）", p))
            .child(self.mac_card(p).child(active_chips))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(self.mac_section_title("当前运行中的应用（点击一键加入排除列表）", p))
                    .child(self.mac_btn("ex-refresh", "刷新列表", p).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.running_apps = list_running_apps();
                            cx.notify();
                        },
                    ))),
            )
            .child(self.mac_card(p).child(running_chips))
    }
}

fn cycle_mouse_button(t: &TriggerMode) -> TriggerMode {
    let next = |b: MouseButton| match b {
        MouseButton::Left => MouseButton::Right,
        MouseButton::Right => MouseButton::Middle,
        MouseButton::Middle => MouseButton::X1,
        MouseButton::X1 => MouseButton::X2,
        MouseButton::X2 => MouseButton::Left,
    };
    match t.clone() {
        TriggerMode::KeyDrag { chord, button } => TriggerMode::KeyDrag {
            chord,
            button: next(button),
        },
        TriggerMode::MouseDrag { button } => TriggerMode::MouseDrag {
            button: next(button),
        },
        TriggerMode::KeyClick { chord, button } => TriggerMode::KeyClick {
            chord,
            button: next(button),
        },
        TriggerMode::KeyToggle {
            chord,
            confirm_button,
        } => TriggerMode::KeyToggle {
            chord,
            confirm_button: next(confirm_button),
        },
        other => other,
    }
}

fn cycle_modifier(t: &TriggerMode) -> TriggerMode {
    let presets = [
        KeyChord::mods_only(ModifierSpec::alt()),
        KeyChord::mods_only(ModifierSpec {
            alt: ModifierSide::Left,
            ..ModifierSpec::none()
        }),
        KeyChord::mods_only(ModifierSpec {
            alt: ModifierSide::Right,
            ..ModifierSpec::none()
        }),
        KeyChord::mods_only(ModifierSpec::win()),
        KeyChord::mods_only(ModifierSpec {
            win: ModifierSide::Left,
            ..ModifierSpec::none()
        }),
        KeyChord::mods_only(ModifierSpec {
            win: ModifierSide::Right,
            ..ModifierSpec::none()
        }),
        KeyChord::mods_only(ModifierSpec::ctrl()),
        KeyChord::mods_only(ModifierSpec {
            shift: ModifierSide::Any,
            ..ModifierSpec::none()
        }),
        KeyChord::key_only(vk::CAPITAL),
        KeyChord::key_only(0x47), // G
    ];
    let next_chord = |cur: KeyChord| {
        let pos = presets.iter().position(|c| *c == cur);
        presets[(pos.map(|i| i + 1).unwrap_or(0)) % presets.len()]
    };
    match t.clone() {
        TriggerMode::KeyDrag { chord, button } => TriggerMode::KeyDrag {
            chord: next_chord(chord),
            button,
        },
        TriggerMode::KeyClick { chord, button } => TriggerMode::KeyClick {
            chord: next_chord(chord),
            button,
        },
        TriggerMode::KeyHold { chord } => TriggerMode::KeyHold {
            chord: next_chord(chord),
        },
        TriggerMode::KeyToggle {
            chord,
            confirm_button,
        } => TriggerMode::KeyToggle {
            chord: next_chord(chord),
            confirm_button,
        },
        TriggerMode::InstantHotkey { mut chord } => {
            let k = chord.key.unwrap_or(0x50);
            chord.mods = next_chord(KeyChord::mods_only(chord.mods)).mods;
            chord.key = Some(k);
            TriggerMode::InstantHotkey { chord }
        }
        TriggerMode::MouseDrag { button } => TriggerMode::KeyDrag {
            chord: presets[0],
            button,
        },
    }
}

fn cycle_mode(t: &TriggerMode) -> TriggerMode {
    match t.clone() {
        TriggerMode::KeyDrag { button, .. } => TriggerMode::MouseDrag { button },
        TriggerMode::MouseDrag { .. } => TriggerMode::KeyHold {
            chord: KeyChord::key_only(vk::CAPITAL),
        },
        TriggerMode::KeyHold { chord } => TriggerMode::KeyToggle {
            chord,
            confirm_button: MouseButton::Left,
        },
        TriggerMode::KeyToggle { .. } => TriggerMode::KeyClick {
            chord: KeyChord::mods_only(ModifierSpec::alt()),
            button: MouseButton::Middle,
        },
        TriggerMode::KeyClick { chord, button } => TriggerMode::KeyDrag { chord, button },
        TriggerMode::InstantHotkey { chord } => TriggerMode::InstantHotkey { chord },
    }
}

fn cycle_slot_kind(cur: &SlotAction, self_wheel: &WheelId, all_wheels: &[WheelId]) -> SlotAction {
    let other_wheel = all_wheels.iter().find(|w| *w != self_wheel).cloned();
    match cur {
        SlotAction::Ping { .. } => SlotAction::Emote {
            emote_ref: ALL_EMOTES[0].slug.into(),
        },
        SlotAction::Emote { .. } => SlotAction::Spray {
            spray_id: BUILTIN_SPRAYS[0].id.into(),
        },
        SlotAction::Spray { .. } => {
            if let Some(target) = other_wheel {
                SlotAction::SubWheel {
                    wheel_id: target,
                    open_mode: SubWheelOpenMode::default(),
                }
            } else {
                SlotAction::Command {
                    command: WheelCommand::ClearAllSprays,
                }
            }
        }
        SlotAction::SubWheel { .. } => SlotAction::Command {
            command: WheelCommand::ClearAllSprays,
        },
        SlotAction::Command { .. } => SlotAction::Empty,
        SlotAction::Empty => SlotAction::Ping {
            ping_id: ALL_PINGS[0].id.into(),
        },
    }
}

fn cycle_slot_item(
    cur: &SlotAction,
    self_wheel: &WheelId,
    all_wheels: &[WheelId],
    custom_sprays: &[CustomSprayItem],
) -> SlotAction {
    match cur {
        SlotAction::Ping { ping_id } => {
            let pos = ALL_PINGS.iter().position(|p| p.id == ping_id).unwrap_or(0);
            let next = &ALL_PINGS[(pos + 1) % ALL_PINGS.len()];
            SlotAction::Ping {
                ping_id: next.id.into(),
            }
        }
        SlotAction::Emote { emote_ref } => {
            let pos = ALL_EMOTES
                .iter()
                .position(|e| e.slug == emote_ref)
                .unwrap_or(0);
            let next = &ALL_EMOTES[(pos + 1) % ALL_EMOTES.len()];
            SlotAction::Emote {
                emote_ref: next.slug.into(),
            }
        }
        SlotAction::Spray { spray_id } => {
            let mut all_ids: Vec<String> =
                BUILTIN_SPRAYS.iter().map(|s| s.id.to_string()).collect();
            all_ids.extend(custom_sprays.iter().map(|c| c.id.clone()));
            let pos = all_ids.iter().position(|id| id == spray_id).unwrap_or(0);
            SlotAction::Spray {
                spray_id: all_ids[(pos + 1) % all_ids.len()].clone(),
            }
        }
        SlotAction::SubWheel {
            wheel_id,
            open_mode,
        } => {
            let candidates: Vec<&WheelId> =
                all_wheels.iter().filter(|w| *w != self_wheel).collect();
            if candidates.is_empty() {
                cur.clone()
            } else {
                let pos = candidates
                    .iter()
                    .position(|w| *w == wheel_id)
                    .unwrap_or(0);
                SlotAction::SubWheel {
                    wheel_id: candidates[(pos + 1) % candidates.len()].clone(),
                    open_mode: *open_mode,
                }
            }
        }
        SlotAction::Command { command } => {
            let next = match command {
                WheelCommand::ClearAllSprays => WheelCommand::ToggleMute,
                WheelCommand::ToggleMute => WheelCommand::ToggleEnabled,
                WheelCommand::ToggleEnabled => WheelCommand::ClearAllSprays,
            };
            SlotAction::Command { command: next }
        }
        SlotAction::Empty => SlotAction::Ping {
            ping_id: ALL_PINGS[0].id.into(),
        },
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

        // Keep gpui-component global Theme in sync with our macOS Light/Dark palette
        if self.synced_theme != Some(theme_mode) {
            let gpui_mode = match theme_mode {
                UiThemeMode::Light => ThemeMode::Light,
                UiThemeMode::Dark => ThemeMode::Dark,
            };
            Theme::change(gpui_mode, Some(window), cx);
            self.synced_theme = Some(theme_mode);
        }

        let p = MacPalette::from_mode(theme_mode);

        let guard = self.shared.lock().unwrap();
        let content: gpui_kit::AnyElement = match self.active_tab {
            SettingsTab::General => self.render_general(cx, &guard, p).into_any_element(),
            SettingsTab::Bindings => self.render_bindings(cx, &guard, p).into_any_element(),
            SettingsTab::Wheels => self.render_wheels(cx, &guard, p).into_any_element(),
            SettingsTab::Sprays => self.render_sprays(cx, &guard, p).into_any_element(),
            SettingsTab::Exceptions => self.render_exceptions(cx, &guard, p).into_any_element(),
        };
        drop(guard);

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
                    .child(self.render_sidebar(cx, enabled, spray_count, theme_mode, &assets_dir, p))
                    .child(
                        div()
                            .id("settings-scroll-body")
                            .flex_1()
                            .h_full()
                            .overflow_y_scroll()
                            .px(px(26.0))
                            .py(px(20.0))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(16.0))
                                    .child(
                                        // Clean macOS page header
                                        div()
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
                                            ),
                                    )
                                    .child(content),
                            ),
                    ),
            )
    }
}
