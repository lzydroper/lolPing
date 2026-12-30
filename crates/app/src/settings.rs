use std::sync::{Arc, Mutex};

use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::switch::Switch;
use gpui_kit::{div, img, prelude::*, px, rgb, rgba, Context, ObjectFit, SharedString, Window};
use lolping_audio::MAX_CONCURRENT_VOICES;
use lolping_core::binding::{
    detect_conflicts, format_trigger, vk, Binding, BindingTarget, CancelPolicy, KeyChord,
    ModifierSide, ModifierSpec, MouseButton, TriggerMode,
};
use lolping_core::catalog::{ALL_EMOTES, ALL_PINGS, BUILTIN_SPRAYS};
use lolping_core::config::{AppConfig, CustomSprayItem};
use lolping_core::wheel::{SlotAction, SubWheelOpenMode, WheelCommand, WheelDef, WheelId, WheelSlot};
use lolping_win_hook::{list_running_apps, pick_image_file_dialog};

use crate::state::{resolve_slot_icon, resolve_spray_image, slot_display_name, AppState};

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

    fn icon_glyph(self) -> &'static str {
        match self {
            Self::General => "⚙",
            Self::Bindings => "⌘",
            Self::Wheels => "◎",
            Self::Sprays => "✦",
            Self::Exceptions => "⊘",
        }
    }
}

pub struct SettingsView {
    pub shared: Arc<Mutex<AppState>>,
    active_tab: SettingsTab,
    selected_wheel_idx: usize,
    running_apps: Vec<String>,
}

impl SettingsView {
    pub fn new(shared: Arc<Mutex<AppState>>) -> Self {
        Self {
            shared,
            active_tab: SettingsTab::General,
            selected_wheel_idx: 0,
            running_apps: list_running_apps(),
        }
    }

    fn mac_card(&self) -> gpui_kit::Div {
        div()
            .rounded(px(12.0))
            .bg(rgba(0x2C2C2ECC))
            .border_1()
            .border_color(rgba(0xFFFFFF18))
            .p(px(16.0))
            .flex()
            .flex_col()
            .gap(px(12.0))
    }

    fn mac_section_title(&self, title: &'static str) -> gpui_kit::Div {
        div()
            .text_xs()
            .text_color(rgb(0x8E8E93))
            .px(px(4.0))
            .child(title)
    }

    fn mac_row(&self, title: impl Into<SharedString>, subtitle: Option<&'static str>) -> gpui_kit::Div {
        let mut left = div()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(div().text_sm().text_color(rgb(0xF5F5F7)).child(title.into()));
        if let Some(sub) = subtitle {
            left = left.child(div().text_xs().text_color(rgb(0x8E8E93)).child(sub));
        }
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .child(left)
    }

    fn mac_divider(&self) -> gpui_kit::Div {
        div().w_full().h(px(1.0)).bg(rgba(0xFFFFFF12))
    }

    fn render_sidebar(&self, cx: &mut Context<Self>, enabled: bool, spray_count: usize) -> impl IntoElement {
        let mut nav_col = div().flex().flex_col().gap(px(4.0));
        for &tab in SettingsTab::all() {
            let active = tab == self.active_tab;
            nav_col = nav_col.child(
                div()
                    .id(SharedString::from(format!("nav-{:?}", tab)))
                    .px(px(12.0))
                    .py(px(8.0))
                    .rounded(px(8.0))
                    .cursor_pointer()
                    .bg(if active {
                        rgba(0x0A84FF38)
                    } else {
                        rgba(0x00000000)
                    })
                    .hover(|s| {
                        s.bg(if active {
                            rgba(0x0A84FF44)
                        } else {
                            rgba(0xFFFFFF0D)
                        })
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
                        div()
                            .w(px(20.0))
                            .text_sm()
                            .text_color(if active { rgb(0x409CFF) } else { rgb(0x98989D) })
                            .child(tab.icon_glyph()),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(if active { rgb(0xFFFFFF) } else { rgb(0xD1D1D6) })
                            .child(tab.title()),
                    ),
            );
        }

        div()
            .w(px(212.0))
            .h_full()
            .bg(rgba(0x1C1C1ECC))
            .border_r_1()
            .border_color(rgba(0xFFFFFF18))
            .p(px(14.0))
            .flex()
            .flex_col()
            .justify_between()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .child(
                        div()
                            .px(px(8.0))
                            .py(px(4.0))
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .w(px(10.0))
                                    .h(px(10.0))
                                    .rounded(px(999.0))
                                    .bg(if enabled { rgb(0x30D158) } else { rgb(0xFF9F0A) }),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(rgb(0xFFFFFF))
                                    .child("lolPing"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(0x8E8E93))
                                    .child("Rust"),
                            ),
                    )
                    .child(nav_col),
            )
            .child(
                div()
                    .p(px(10.0))
                    .rounded(px(10.0))
                    .bg(rgba(0xFFFFFF0A))
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(0xAEAEB2))
                            .child(if enabled { "状态：全局穿透已启用" } else { "状态：已暂停" }),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(0x8E8E93))
                            .child(format!("屏幕残留喷漆：{spray_count} 张")),
                    ),
            )
    }

    fn render_general(&self, cx: &mut Context<Self>, st: &AppState) -> impl IntoElement {
        let enabled = st.enabled;
        let pause_fs = st.config.pause_in_fullscreen;
        let colorblind = st.config.colorblind_pings;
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
            .child(self.mac_section_title("状态与总开关"))
            .child(
                self.mac_card()
                    .child(
                        self.mac_row(
                            "启用全局信号轮盘与喷漆",
                            Some("支持 Ctrl + Alt + P 快速全局暂停或恢复，最小化后仍常驻系统托盘"),
                        )
                        .child(
                            Switch::new("master-enabled")
                                .checked(enabled)
                                .on_change(cx.listener(|this, checked: &bool, _, cx| {
                                    if let Ok(mut g) = this.shared.lock() {
                                        g.enabled = *checked;
                                        g.config.enabled_on_start = *checked;
                                        g.apply_config_change();
                                    }
                                    cx.notify();
                                })),
                        ),
                    )
                    .child(self.mac_divider())
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(div().text_xs().text_color(rgb(0xAEAEB2)).child(format!(
                                "Hook 性能实测 (samples={}): avg={:.1}µs | P99={:.1}µs | max={:.1}µs  ·  音频已加载 {} 个（并发上限 {}）",
                                stats.samples,
                                stats.avg_us,
                                stats.p99_us,
                                stats.max_us,
                                st.sound_bank.loaded_count(),
                                MAX_CONCURRENT_VOICES
                            )))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(0x64D2FF))
                                    .child(format!("最近事件：{last_event}")),
                            ),
                    ),
            )
            .when_some(notice, |el, msg| {
                el.child(
                    div()
                        .p(px(10.0))
                        .rounded(px(10.0))
                        .bg(rgba(0xFF453A26))
                        .border_1()
                        .border_color(rgba(0xFF453A66))
                        .text_xs()
                        .text_color(rgb(0xFF6961))
                        .child(msg),
                )
            })
            .child(self.mac_section_title("外观与音效"))
            .child(
                self.mac_card()
                    .child(
                        self.mac_row(
                            format!("音量：{vol_pct}%"),
                            Some("预解码内存音频池零延迟播放"),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(Button::new("vol-down").label("−").on_click(cx.listener(
                                    |this, _, _, cx| {
                                        if let Ok(mut g) = this.shared.lock() {
                                            g.config.volume = (g.config.volume - 0.1).clamp(0.0, 1.0);
                                            g.apply_config_change();
                                            g.play_sound("sound:button", 0.7);
                                        }
                                        cx.notify();
                                    },
                                )))
                                .child(Button::new("vol-up").label("+").on_click(cx.listener(
                                    |this, _, _, cx| {
                                        if let Ok(mut g) = this.shared.lock() {
                                            g.config.volume = (g.config.volume + 0.1).clamp(0.0, 1.0);
                                            g.apply_config_change();
                                            g.play_sound("sound:button", 0.7);
                                        }
                                        cx.notify();
                                    },
                                )))
                                .child(Switch::new("mute-sw").checked(muted).label("静音").on_change(
                                    cx.listener(|this, checked: &bool, _, cx| {
                                        if let Ok(mut g) = this.shared.lock() {
                                            g.config.muted = *checked;
                                            g.apply_config_change();
                                        }
                                        cx.notify();
                                    }),
                                )),
                        ),
                    )
                    .child(self.mac_divider())
                    .child(
                        self.mac_row(
                            format!("信号尺寸：{ping_sz} px  ·  停留时长：{ping_dur:.1} s"),
                            Some("点击右侧按钮可直接在桌面预览信号动效"),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(Button::new("ping-sz-dec").label("小").on_click(cx.listener(
                                    |this, _, _, cx| {
                                        if let Ok(mut g) = this.shared.lock() {
                                            g.config.ping_size_px -= 10.0;
                                            g.apply_config_change();
                                        }
                                        cx.notify();
                                    },
                                )))
                                .child(Button::new("ping-sz-inc").label("大").on_click(cx.listener(
                                    |this, _, _, cx| {
                                        if let Ok(mut g) = this.shared.lock() {
                                            g.config.ping_size_px += 10.0;
                                            g.apply_config_change();
                                        }
                                        cx.notify();
                                    },
                                )))
                                .child(Button::new("ping-preview").primary().label("预览信号").on_click(
                                    cx.listener(|this, _, _, cx| {
                                        if let Ok(mut g) = this.shared.lock() {
                                            g.spawn_preview_ping("missing");
                                        }
                                        cx.notify();
                                    }),
                                )),
                        ),
                    )
                    .child(self.mac_divider())
                    .child(
                        self.mac_row("色盲模式配色", Some("使用英雄联盟色盲纹理（粉 / 青柠 / 柠檬黄 / 亮蓝）"))
                            .child(Switch::new("cb-sw").checked(colorblind).on_change(cx.listener(
                                |this, checked: &bool, _, cx| {
                                    if let Ok(mut g) = this.shared.lock() {
                                        g.config.colorblind_pings = *checked;
                                        g.apply_config_change();
                                    }
                                    cx.notify();
                                },
                            ))),
                    )
                    .child(self.mac_divider())
                    .child(
                        self.mac_row("轮盘切槽滴答声", Some("滑动经过不同扇区时播放清脆提示音"))
                            .child(Switch::new("tick-sw").checked(tick_sound).on_change(cx.listener(
                                |this, checked: &bool, _, cx| {
                                    if let Ok(mut g) = this.shared.lock() {
                                        g.config.tick_sound = *checked;
                                        g.apply_config_change();
                                    }
                                    cx.notify();
                                },
                            ))),
                    ),
            )
            .child(self.mac_section_title("交互与配置"))
            .child(
                self.mac_card()
                    .child(
                        self.mac_row(
                            "全屏游戏中自动退让",
                            Some("检测到 Direct3D 独占全屏或无边框全屏游戏时放行全部点击，不影响普通最大化桌面应用"),
                        )
                        .child(Switch::new("fs-sw").checked(pause_fs).on_change(cx.listener(
                            |this, checked: &bool, _, cx| {
                                if let Ok(mut g) = this.shared.lock() {
                                    g.config.pause_in_fullscreen = *checked;
                                    g.apply_config_change();
                                }
                                cx.notify();
                            },
                        ))),
                    )
                    .child(self.mac_divider())
                    .child(
                        self.mac_row(
                            format!("拖拽展开阈值：{drag_px} px"),
                            Some("低于该距离松手视为短按并自动补发原始点击（保住右键菜单与正常点击）"),
                        )
                        .child(
                            div()
                                .flex()
                                .gap(px(6.0))
                                .child(Button::new("drag-dec").label("−2").on_click(cx.listener(
                                    |this, _, _, cx| {
                                        if let Ok(mut g) = this.shared.lock() {
                                            g.config.drag_threshold_px -= 2;
                                            g.apply_config_change();
                                        }
                                        cx.notify();
                                    },
                                )))
                                .child(Button::new("drag-inc").label("+2").on_click(cx.listener(
                                    |this, _, _, cx| {
                                        if let Ok(mut g) = this.shared.lock() {
                                            g.config.drag_threshold_px += 2;
                                            g.apply_config_change();
                                        }
                                        cx.notify();
                                    },
                                ))),
                        ),
                    )
                    .child(self.mac_divider())
                    .child(
                        self.mac_row(format!("配置文件：{cfg_path}"), Some("所有改动即时原子写入 TOML"))
                            .child(Button::new("reset-all").label("恢复默认").on_click(cx.listener(
                                |this, _, _, cx| {
                                    if let Ok(mut g) = this.shared.lock() {
                                        g.config = AppConfig::default();
                                        g.enabled = g.config.enabled_on_start;
                                        g.apply_config_change();
                                    }
                                    cx.notify();
                                },
                            ))),
                    ),
            )
    }

    fn render_bindings(&self, cx: &mut Context<Self>, st: &AppState) -> impl IntoElement {
        let conflicts = detect_conflicts(&st.config.bindings);
        let bindings = st.config.bindings.clone();
        let wheel_ids: Vec<WheelId> = st.config.wheels.iter().map(|w| w.id.clone()).collect();

        let mut list = div().flex().flex_col().gap(px(10.0));
        for (idx, b) in bindings.iter().enumerate() {
            let target_label = match &b.target {
                BindingTarget::OpenWheel { wheel_id } => format!("打开轮盘：{}", wheel_id.0),
                BindingTarget::QuickAction { action } => {
                    format!("瞬发动作：{}", slot_display_name(action, None))
                }
                BindingTarget::EraseSprayAtCursor => "精准擦除点到的喷漆".into(),
                BindingTarget::ClearAllSprays => "一键清空全部喷漆".into(),
                BindingTarget::ToggleEnabled => "全局启用 / 暂停".into(),
            };
            let trigger_text = format_trigger(&b.trigger);
            let is_enabled = b.enabled;
            let b_id = b.id.clone();

            // Quick trigger cycling buttons so user can freely bind Left/Right/Middle/X1/X2, Win/LWin/RWin/Alt/Ctrl/CapsLock!
            let next_btn_trigger = cycle_mouse_button(&b.trigger);
            let next_mod_trigger = cycle_modifier(&b.trigger);
            let next_mode_trigger = cycle_mode(&b.trigger);

            list = list.child(
                self.mac_card()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(4.0))
                                    .child(div().text_sm().text_color(rgb(0xFFFFFF)).child(target_label))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(6.0))
                                            .child(
                                                div()
                                                    .px(px(8.0))
                                                    .py(px(3.0))
                                                    .rounded(px(6.0))
                                                    .bg(rgba(0x0A84FF33))
                                                    .border_1()
                                                    .border_color(rgba(0x0A84FF66))
                                                    .text_xs()
                                                    .text_color(rgb(0x64D2FF))
                                                    .child(trigger_text),
                                            )
                                            .child(div().text_xs().text_color(rgb(0x8E8E93)).child(format!("ID: {b_id}"))),
                                    ),
                            )
                            .child(
                                Switch::new(SharedString::from(format!("b-en-{idx}")))
                                    .checked(is_enabled)
                                    .on_change(cx.listener(move |this, checked: &bool, _, cx| {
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
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(6.0))
                            .child(
                                Button::new(SharedString::from(format!("b-mod-{idx}")))
                                    .label("换修饰/触发键 (Alt/Win/LWin/RWin/Ctrl/Caps)")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let Ok(mut g) = this.shared.lock() {
                                            if let Some(item) = g.config.bindings.get_mut(idx) {
                                                item.trigger = next_mod_trigger.clone();
                                                g.apply_config_change();
                                            }
                                        }
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new(SharedString::from(format!("b-btn-{idx}")))
                                    .label("换鼠标键 (左/右/中/侧4/侧5)")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let Ok(mut g) = this.shared.lock() {
                                            if let Some(item) = g.config.bindings.get_mut(idx) {
                                                item.trigger = next_btn_trigger.clone();
                                                g.apply_config_change();
                                            }
                                        }
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new(SharedString::from(format!("b-mode-{idx}")))
                                    .label("换形态 (键+拖 / 纯鼠标拖 / 按住展开 / 键+点击)")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let Ok(mut g) = this.shared.lock() {
                                            if let Some(item) = g.config.bindings.get_mut(idx) {
                                                item.trigger = next_mode_trigger.clone();
                                                g.apply_config_change();
                                            }
                                        }
                                        cx.notify();
                                    })),
                            )
                            .when(bindings.len() > 1, |row| {
                                row.child(
                                    Button::new(SharedString::from(format!("b-del-{idx}")))
                                        .label("删除")
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            if let Ok(mut g) = this.shared.lock() {
                                                if idx < g.config.bindings.len() {
                                                    g.config.bindings.remove(idx);
                                                    g.apply_config_change();
                                                }
                                            }
                                            cx.notify();
                                        })),
                                )
                            }),
                    ),
            );
        }

        let default_wheel_id = wheel_ids
            .first()
            .cloned()
            .unwrap_or_else(|| WheelId::new("ping_main"));

        div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(self.mac_section_title("自由快捷键与鼠标触发绑定"))
                    .child(Button::new("add-binding").primary().label("+ 新增绑定").on_click(
                        cx.listener(move |this, _, _, cx| {
                            if let Ok(mut g) = this.shared.lock() {
                                let n = g.config.bindings.len() + 1;
                                g.config.bindings.push(Binding {
                                    id: format!("custom_{n}"),
                                    enabled: true,
                                    trigger: TriggerMode::MouseDrag {
                                        button: MouseButton::X1,
                                    },
                                    click_action: None,
                                    cancel: CancelPolicy::Auto,
                                    target: BindingTarget::OpenWheel {
                                        wheel_id: default_wheel_id.clone(),
                                    },
                                });
                                g.apply_config_change();
                            }
                            cx.notify();
                        }),
                    )),
            )
            .when(!conflicts.is_empty(), |el| {
                let msg = conflicts
                    .iter()
                    .map(|c| format!("{} 与 {} 冲突", c.first_id, c.second_id))
                    .collect::<Vec<_>>()
                    .join("；");
                el.child(
                    div()
                        .p(px(10.0))
                        .rounded(px(10.0))
                        .bg(rgba(0xFF9F0A26))
                        .border_1()
                        .border_color(rgba(0xFF9F0A66))
                        .text_xs()
                        .text_color(rgb(0xFFD60A))
                        .child(format!("⚠ 检测到快捷键重叠：{msg}")),
                )
            })
            .child(list)
    }

    fn render_wheels(&self, cx: &mut Context<Self>, st: &AppState) -> impl IntoElement {
        let wheels = st.config.wheels.clone();
        let sel_idx = self.selected_wheel_idx.min(wheels.len().saturating_sub(1));
        let all_wheel_ids: Vec<WheelId> = wheels.iter().map(|w| w.id.clone()).collect();

        // Wheel selector pills
        let mut pills = div().flex().flex_wrap().items_center().gap(px(8.0));
        for (i, w) in wheels.iter().enumerate() {
            let active = i == sel_idx;
            pills = pills.child(
                Button::new(SharedString::from(format!("w-sel-{i}")))
                    .label(format!("{} ({}槽)", w.name, w.slots.len()))
                    .when(active, |b| b.primary())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.selected_wheel_idx = i;
                        cx.notify();
                    })),
            );
        }
        pills = pills.child(Button::new("w-new").label("+ 新建轮盘").on_click(cx.listener(
            |this, _, _, cx| {
                if let Ok(mut g) = this.shared.lock() {
                    let n = g.config.wheels.len() + 1;
                    g.config.wheels.push(WheelDef {
                        id: WheelId::new(format!("wheel_{n}")),
                        name: format!("自定义轮盘 {n}"),
                        size_px: 460.0,
                        dead_zone_ratio: 0.287,
                        slots: vec![
                            WheelSlot {
                                label: None,
                                accent_color: None,
                                action: SlotAction::Ping { ping_id: "missing".into() },
                            },
                            WheelSlot {
                                label: None,
                                accent_color: None,
                                action: SlotAction::Spray { spray_id: "default_missing".into() },
                            },
                            WheelSlot {
                                label: None,
                                accent_color: None,
                                action: SlotAction::Emote { emote_ref: "facepalm".into() },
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
            },
        )));

        let Some(wheel) = wheels.get(sel_idx) else {
            return div().child("无轮盘配置");
        };

        let mut slot_rows = div().flex().flex_col().gap(px(8.0));
        for (slot_idx, slot) in wheel.slots.iter().enumerate() {
            let icon_path = resolve_slot_icon(
                &slot.action,
                st.config.colorblind_pings,
                &st.assets_dir,
                &st.config.custom_sprays,
            );
            let name = slot_display_name(&slot.action, slot.label.as_deref());
            let kind_tag = match &slot.action {
                SlotAction::Ping { .. } => "信号",
                SlotAction::Emote { .. } => "表情",
                SlotAction::Spray { .. } => "喷漆",
                SlotAction::SubWheel { .. } => "二级轮盘",
                SlotAction::Command { .. } => "命令",
                SlotAction::Empty => "空",
            };

            let next_kind = cycle_slot_kind(&slot.action, &wheel.id, &all_wheel_ids);
            let next_item = cycle_slot_item(
                &slot.action,
                &wheel.id,
                &all_wheel_ids,
                &st.config.custom_sprays,
            );

            slot_rows = slot_rows.child(
                div()
                    .p(px(10.0))
                    .rounded(px(10.0))
                    .bg(rgba(0xFFFFFF0A))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .w(px(24.0))
                                    .text_xs()
                                    .text_color(rgb(0x8E8E93))
                                    .child(format!("#{}", slot_idx + 1)),
                            )
                            .when_some(icon_path, |r, p| {
                                r.child(img(p).w(px(28.0)).h(px(28.0)).object_fit(ObjectFit::Contain))
                            })
                            .child(
                                div()
                                    .px(px(6.0))
                                    .py(px(2.0))
                                    .rounded(px(5.0))
                                    .bg(rgba(0xA855F733))
                                    .text_xs()
                                    .text_color(rgb(0xE9D5FF))
                                    .child(kind_tag),
                            )
                            .child(div().text_sm().text_color(rgb(0xF5F5F7)).child(name)),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(6.0))
                            .child(
                                Button::new(SharedString::from(format!("sl-kind-{sel_idx}-{slot_idx}")))
                                    .label("换类型")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let Ok(mut g) = this.shared.lock() {
                                            if let Some(w) = g.config.wheels.get_mut(sel_idx) {
                                                if let Some(s) = w.slots.get_mut(slot_idx) {
                                                    s.action = next_kind.clone();
                                                    s.label = None;
                                                    g.apply_config_change();
                                                }
                                            }
                                        }
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new(SharedString::from(format!("sl-item-{sel_idx}-{slot_idx}")))
                                    .label("换具体项")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let Ok(mut g) = this.shared.lock() {
                                            if let Some(w) = g.config.wheels.get_mut(sel_idx) {
                                                if let Some(s) = w.slots.get_mut(slot_idx) {
                                                    s.action = next_item.clone();
                                                    s.label = None;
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

        div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(self.mac_section_title("异构混合轮盘与二级菜单配置"))
            .child(pills)
            .child(
                self.mac_card()
                    .child(
                        self.mac_row(
                            format!("{} — 尺寸 {:.0} px · {} 个槽位", wheel.name, wheel.size_px, wheel.slots.len()),
                            Some("同一轮盘可混放信号、表情、喷漆、命令或二级轮盘（支持 4~12 槽）"),
                        )
                        .child(
                            div()
                                .flex()
                                .gap(px(6.0))
                                .child(Button::new("w-slot-add").label("+ 槽位").on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        if let Ok(mut g) = this.shared.lock() {
                                            if let Some(w) = g.config.wheels.get_mut(sel_idx) {
                                                if w.slots.len() < 12 {
                                                    w.slots.push(WheelSlot {
                                                        label: None,
                                                        accent_color: None,
                                                        action: SlotAction::Ping { ping_id: "generic".into() },
                                                    });
                                                    g.apply_config_change();
                                                }
                                            }
                                        }
                                        cx.notify();
                                    },
                                )))
                                .child(Button::new("w-slot-rem").label("− 槽位").on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        if let Ok(mut g) = this.shared.lock() {
                                            if let Some(w) = g.config.wheels.get_mut(sel_idx) {
                                                if w.slots.len() > 4 {
                                                    w.slots.pop();
                                                    g.apply_config_change();
                                                }
                                            }
                                        }
                                        cx.notify();
                                    },
                                ))),
                        ),
                    )
                    .child(self.mac_divider())
                    .child(slot_rows),
            )
    }

    fn render_sprays(&self, cx: &mut Context<Self>, st: &AppState) -> impl IntoElement {
        let sp = &st.config.spray;
        let max_sp = sp.max_sprays;
        let sz = sp.size_px.round() as i32;
        let op_pct = (sp.opacity * 100.0).round() as i32;
        let life_label = match sp.lifetime_secs {
            None => "常驻（直到顶掉或手动清除）".to_string(),
            Some(s) => format!("{:.0} 秒后自动淡出", s),
        };
        let play_snd = sp.play_sound;
        let cur_count = st.sprays.len();

        let mut gallery = div().flex().flex_wrap().gap(px(10.0));
        for b in BUILTIN_SPRAYS {
            let p = resolve_spray_image(&st.assets_dir, b.id, &st.config.custom_sprays);
            let sid = b.id.to_string();
            gallery = gallery.child(
                div()
                    .id(SharedString::from(format!("sp-tile-{}", b.id)))
                    .w(px(106.0))
                    .p(px(10.0))
                    .rounded(px(10.0))
                    .bg(rgba(0xFFFFFF0D))
                    .border_1()
                    .border_color(rgba(0xFFFFFF18))
                    .hover(|s| s.bg(rgba(0x0A84FF28)))
                    .cursor_pointer()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(6.0))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Ok(mut g) = this.shared.lock() {
                            g.spawn_preview_spray(&sid);
                        }
                        cx.notify();
                    }))
                    .child(img(p).w(px(56.0)).h(px(56.0)).object_fit(ObjectFit::Contain))
                    .child(div().text_xs().text_color(rgb(0xE5E5EA)).child(b.name_zh)),
            );
        }
        for c in &st.config.custom_sprays {
            let p = resolve_spray_image(&st.assets_dir, &c.id, &st.config.custom_sprays);
            let sid = c.id.clone();
            let cname = c.name.clone();
            gallery = gallery.child(
                div()
                    .id(SharedString::from(format!("sp-custom-{}", c.id)))
                    .w(px(106.0))
                    .p(px(10.0))
                    .rounded(px(10.0))
                    .bg(rgba(0xA855F71E))
                    .border_1()
                    .border_color(rgba(0xA855F755))
                    .hover(|s| s.bg(rgba(0xA855F738)))
                    .cursor_pointer()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(6.0))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Ok(mut g) = this.shared.lock() {
                            g.spawn_preview_spray(&sid);
                        }
                        cx.notify();
                    }))
                    .child(img(p).w(px(56.0)).h(px(56.0)).object_fit(ObjectFit::Contain))
                    .child(div().text_xs().text_color(rgb(0xE9D5FF)).child(cname)),
            );
        }

        div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(self.mac_section_title("喷漆规则（CS2 / Valorant 风格桌面残留贴图）"))
            .child(
                self.mac_card()
                    .child(
                        self.mac_row(
                            format!("同时残留上限：{max_sp} 张（当前 {cur_count} 张）"),
                            Some("超出上限按 FIFO 顺序自动淘汰最早一张；Alt+中键单点擦除，Ctrl+Alt+Backspace 全清"),
                        )
                        .child(
                            div()
                                .flex()
                                .gap(px(6.0))
                                .child(Button::new("sp-cap-dec").label("−1").on_click(cx.listener(
                                    |this, _, _, cx| {
                                        if let Ok(mut g) = this.shared.lock() {
                                            g.config.spray.max_sprays = g.config.spray.max_sprays.saturating_sub(1).max(1);
                                            g.apply_config_change();
                                        }
                                        cx.notify();
                                    },
                                )))
                                .child(Button::new("sp-cap-inc").label("+1").on_click(cx.listener(
                                    |this, _, _, cx| {
                                        if let Ok(mut g) = this.shared.lock() {
                                            g.config.spray.max_sprays = (g.config.spray.max_sprays + 1).min(20);
                                            g.apply_config_change();
                                        }
                                        cx.notify();
                                    },
                                )))
                                .child(Button::new("sp-clear-now").label("清空屏幕喷漆").on_click(
                                    cx.listener(|this, _, _, cx| {
                                        if let Ok(mut g) = this.shared.lock() {
                                            let n = g.sprays.clear_all().len();
                                            if n > 0 {
                                                g.play_sound("sound:SRP_6", 0.8);
                                            }
                                            g.last_event = format!("已手动清空 {n} 张喷漆");
                                        }
                                        cx.notify();
                                    }),
                                )),
                        ),
                    )
                    .child(self.mac_divider())
                    .child(
                        self.mac_row(format!("停留时间：{life_label}"), Some("支持常驻或定时自动淡出"))
                            .child(Button::new("sp-life-cycle").label("切换模式").on_click(cx.listener(
                                |this, _, _, cx| {
                                    if let Ok(mut g) = this.shared.lock() {
                                        g.config.spray.lifetime_secs = match g.config.spray.lifetime_secs {
                                            None => Some(15.0),
                                            Some(s) if s < 25.0 => Some(30.0),
                                            Some(s) if s < 50.0 => Some(60.0),
                                            Some(s) if s < 120.0 => Some(180.0),
                                            _ => None,
                                        };
                                        g.apply_config_change();
                                    }
                                    cx.notify();
                                },
                            ))),
                    )
                    .child(self.mac_divider())
                    .child(
                        self.mac_row(
                            format!("尺寸：{sz} px  ·  不透明度：{op_pct}%"),
                            Some("可实时调节喷漆大小与透明度"),
                        )
                        .child(
                            div()
                                .flex()
                                .gap(px(6.0))
                                .child(Button::new("sp-sz-dec").label("小").on_click(cx.listener(
                                    |this, _, _, cx| {
                                        if let Ok(mut g) = this.shared.lock() {
                                            g.config.spray.size_px -= 20.0;
                                            g.apply_config_change();
                                        }
                                        cx.notify();
                                    },
                                )))
                                .child(Button::new("sp-sz-inc").label("大").on_click(cx.listener(
                                    |this, _, _, cx| {
                                        if let Ok(mut g) = this.shared.lock() {
                                            g.config.spray.size_px += 20.0;
                                            g.apply_config_change();
                                        }
                                        cx.notify();
                                    },
                                )))
                                .child(Button::new("sp-op-dec").label("淡").on_click(cx.listener(
                                    |this, _, _, cx| {
                                        if let Ok(mut g) = this.shared.lock() {
                                            g.config.spray.opacity -= 0.1;
                                            g.apply_config_change();
                                        }
                                        cx.notify();
                                    },
                                )))
                                .child(Button::new("sp-op-inc").label("浓").on_click(cx.listener(
                                    |this, _, _, cx| {
                                        if let Ok(mut g) = this.shared.lock() {
                                            g.config.spray.opacity += 0.1;
                                            g.apply_config_change();
                                        }
                                        cx.notify();
                                    },
                                )))
                                .child(Switch::new("sp-snd").checked(play_snd).label("音效").on_change(
                                    cx.listener(|this, checked: &bool, _, cx| {
                                        if let Ok(mut g) = this.shared.lock() {
                                            g.config.spray.play_sound = *checked;
                                            g.apply_config_change();
                                        }
                                        cx.notify();
                                    }),
                                )),
                        ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(self.mac_section_title("喷漆素材库（点击缩略图可直接在桌面试喷）"))
                    .child(Button::new("sp-import").primary().label("+ 导入自定义图片…").on_click(
                        cx.listener(|this, _, _, cx| {
                            if let Some(path) = pick_image_file_dialog() {
                                if let Ok(mut g) = this.shared.lock() {
                                    let stem = path
                                        .file_stem()
                                        .and_then(|s| s.to_str())
                                        .unwrap_or("自定义喷漆")
                                        .to_string();
                                    let id = format!("custom_{}", g.config.custom_sprays.len() + 1);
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
                        }),
                    )),
            )
            .child(self.mac_card().child(gallery))
    }

    fn render_exceptions(&self, cx: &mut Context<Self>, st: &AppState) -> impl IntoElement {
        let skipped = st.config.skip_apps.clone();
        let mut active_chips = div().flex().flex_wrap().gap(px(8.0));
        if skipped.is_empty() {
            active_chips = active_chips.child(
                div()
                    .text_xs()
                    .text_color(rgb(0x8E8E93))
                    .child("暂无例外应用，可从下方运行中应用列表一键添加。"),
            );
        } else {
            for (idx, app) in skipped.iter().enumerate() {
                active_chips = active_chips.child(
                    Button::new(SharedString::from(format!("ex-rem-{idx}")))
                        .label(format!("{app}  ×"))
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
                Button::new(SharedString::from(format!("ex-add-{idx}")))
                    .label(if already {
                        format!("✓ {app}")
                    } else {
                        format!("+ {app}")
                    })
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
                    })),
            );
        }

        div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(self.mac_section_title("已排除的应用（在前台时自动完全退让）"))
            .child(self.mac_card().child(active_chips))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(self.mac_section_title("当前运行中的应用（点击一键加入排除列表）"))
                    .child(Button::new("ex-refresh").label("刷新列表").on_click(cx.listener(
                        |this, _, _, cx| {
                            this.running_apps = list_running_apps();
                            cx.notify();
                        },
                    ))),
            )
            .child(self.mac_card().child(running_chips))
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

fn cycle_slot_kind(
    cur: &SlotAction,
    self_wheel: &WheelId,
    all_wheels: &[WheelId],
) -> SlotAction {
    let other_wheel = all_wheels
        .iter()
        .find(|w| *w != self_wheel)
        .cloned();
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
            let pos = ALL_EMOTES.iter().position(|e| e.slug == emote_ref).unwrap_or(0);
            let next = &ALL_EMOTES[(pos + 1) % ALL_EMOTES.len()];
            SlotAction::Emote {
                emote_ref: next.slug.into(),
            }
        }
        SlotAction::Spray { spray_id } => {
            let mut all_ids: Vec<String> = BUILTIN_SPRAYS.iter().map(|s| s.id.to_string()).collect();
            all_ids.extend(custom_sprays.iter().map(|c| c.id.clone()));
            let pos = all_ids.iter().position(|id| id == spray_id).unwrap_or(0);
            SlotAction::Spray {
                spray_id: all_ids[(pos + 1) % all_ids.len()].clone(),
            }
        }
        SlotAction::SubWheel { wheel_id, open_mode } => {
            let candidates: Vec<&WheelId> = all_wheels.iter().filter(|w| *w != self_wheel).collect();
            if candidates.is_empty() {
                cur.clone()
            } else {
                let pos = candidates.iter().position(|w| *w == wheel_id).unwrap_or(0);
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
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let guard = self.shared.lock().unwrap();
        let enabled = guard.enabled;
        let spray_count = guard.sprays.len();

        let content: gpui_kit::AnyElement = match self.active_tab {
            SettingsTab::General => self.render_general(cx, &guard).into_any_element(),
            SettingsTab::Bindings => self.render_bindings(cx, &guard).into_any_element(),
            SettingsTab::Wheels => self.render_wheels(cx, &guard).into_any_element(),
            SettingsTab::Sprays => self.render_sprays(cx, &guard).into_any_element(),
            SettingsTab::Exceptions => self.render_exceptions(cx, &guard).into_any_element(),
        };
        drop(guard);

        div()
            .size_full()
            .bg(rgba(0x1E1E20D8))
            .text_color(rgb(0xF5F5F7))
            .flex()
            .child(self.render_sidebar(cx, enabled, spray_count))
            .child(
                div()
                    .id("settings-scroll-body")
                    .flex_1()
                    .h_full()
                    .overflow_y_scroll()
                    .p(px(22.0))
                    .child(content),
            )
    }
}
