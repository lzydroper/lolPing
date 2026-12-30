use super::*;

impl SettingsView {
    // ==================== TAB 1: 快捷键 ====================
    pub(super) fn render_shortcuts(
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
                                    if let Ok(mut g) = this.shared.lock()
                                        && let Some(item) = g.config.bindings.get_mut(idx) {
                                            item.enabled = *checked;
                                            g.apply_config_change();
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
                                if let Ok(mut g) = this.shared.lock()
                                    && g.config.bindings.len() > 1
                                        && idx < g.config.bindings.len()
                                    {
                                        g.config.bindings.remove(idx);
                                        g.apply_config_change();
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
                                if let Ok(mut g) = this.shared.lock()
                                    && let Some(item) = g.config.bindings.get_mut(idx) {
                                        item.trigger = tm_c.clone();
                                        g.apply_config_change();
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
                                if let Ok(mut g) = this.shared.lock()
                                    && let Some(item) = g.config.bindings.get_mut(idx) {
                                        item.target = tgt.clone();
                                        g.apply_config_change();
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
