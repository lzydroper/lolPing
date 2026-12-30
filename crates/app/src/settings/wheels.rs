use super::*;

impl SettingsView {
    // ==================== TAB 2: 轮盘 ====================
    pub(super) fn render_wheels(
        &mut self,
        window: &mut Window,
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
        let paths = st.paths.clone();
        let assets_dir = st.assets_dir.clone();
        let custom_pings = st.config.custom_pings.clone();
        let custom_sprays = st.config.custom_sprays.clone();
        let custom_emotes = st.config.custom_emotes.clone();

        // Sync Wheel Rename InputState whenever active wheel changes
        let cur_wheel_id_and_name = wheels
            .get(cur_idx)
            .map(|w| (w.id.0.clone(), w.name.clone()));
        if let Some((ref wid, ref wname)) = cur_wheel_id_and_name {
            let input_entity = match &self.wheel_name_input {
                Some(e) => e.clone(),
                None => {
                    let e = cx.new(|cx| InputState::new(window, cx).placeholder("轮盘名称"));
                    self.wheel_name_input = Some(e.clone());
                    e
                }
            };
            if self.wheel_name_synced_id.as_deref() != Some(wid.as_str()) {
                let val = wname.clone();
                input_entity.update(cx, |state, cx| {
                    state.set_value(val, window, cx);
                });
                self.wheel_name_synced_id = Some(wid.clone());
            }
        }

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
            if active
                && self.renaming_wheel
                && let Some(input_state) = &self.wheel_name_input
            {
                let input_clone = input_state.clone();
                tab_pills = tab_pills.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(5.0))
                        .child(
                            div()
                                .w(px(136.0))
                                .child(Input::new(input_state).cleanable(false)),
                        )
                        .child(self.mac_primary_btn("w-rename-save", "保存", p).on_click(
                            cx.listener(move |this, _, _, cx| {
                                let new_name = input_clone.read(cx).value().trim().to_string();
                                if !new_name.is_empty()
                                    && let Ok(mut g) = this.shared.lock()
                                    && let Some(wh) = g.config.wheels.get_mut(cur_idx)
                                {
                                    wh.name = new_name.chars().take(24).collect();
                                    g.apply_config_change();
                                }
                                this.renaming_wheel = false;
                                cx.notify();
                            }),
                        ))
                        .child(self.mac_btn("w-rename-cancel", "取消", p).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.renaming_wheel = false;
                                this.wheel_name_synced_id = None;
                                cx.notify();
                            }),
                        )),
                );
            } else {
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
                            this.renaming_wheel = false;
                            cx.notify();
                        }))
                        .child(w.name.clone()),
                );
            }
        }

        let mut right_actions = div().flex_shrink_0().flex().items_center().gap(px(6.0));
        if !self.renaming_wheel {
            right_actions = right_actions.child(self.mac_btn("w-rename-start", "重命名", p).on_click(
                cx.listener(|this, _, _, cx| {
                    this.wheel_name_synced_id = None;
                    this.renaming_wheel = true;
                    cx.notify();
                }),
            ));
        }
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
                            this.renaming_wheel = false;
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
                        this.renaming_wheel = false;
                        cx.notify();
                    })),
            );
        if wheels.len() > 1 {
            right_actions = right_actions.child(
                self.mac_danger_btn("w-del-cur", "删除", p)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Ok(mut g) = this.shared.lock()
                            && g.config.wheels.len() > 1
                            && cur_idx < g.config.wheels.len()
                        {
                            g.config.wheels.remove(cur_idx);
                            g.apply_config_change();
                        }
                        this.selected_wheel_idx = cur_idx.saturating_sub(1);
                        this.wheel_selection = WheelSelection::Slot(0);
                        this.renaming_wheel = false;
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
                                if let Ok(mut g) = this.shared.lock()
                                    && let Some(wh) = g.config.wheels.get_mut(cur_idx) {
                                        wh.size_px = (wh.size_px - 20.0).clamp(320.0, 760.0);
                                        g.apply_config_change();
                                    }
                                cx.notify();
                            }),
                            cx.listener(move |this, _, _, cx| {
                                if let Ok(mut g) = this.shared.lock()
                                    && let Some(wh) = g.config.wheels.get_mut(cur_idx) {
                                        wh.size_px = (wh.size_px + 20.0).clamp(320.0, 760.0);
                                        g.apply_config_change();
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
                                if let Ok(mut g) = this.shared.lock()
                                    && let Some(wh) = g.config.wheels.get_mut(cur_idx)
                                        && wh.slots.len() > 4 {
                                            wh.slots.pop();
                                            g.apply_config_change();
                                        }
                                cx.notify();
                            }),
                            cx.listener(move |this, _, _, cx| {
                                if let Ok(mut g) = this.shared.lock()
                                    && let Some(wh) = g.config.wheels.get_mut(cur_idx)
                                        && wh.slots.len() < 12 {
                                            wh.slots.push(WheelSlot {
                                                label: None,
                                                accent_color: None,
                                                action: SlotAction::Empty,
                                            });
                                            g.apply_config_change();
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
                &paths,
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
                &paths,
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
                                    if let Ok(mut g) = this.shared.lock()
                                        && let Some(wh) = g.config.wheels.get_mut(cur_idx) {
                                            let len = wh.slots.len();
                                            if len > 1 && s_idx < len {
                                                let prev = (s_idx + len - 1) % len;
                                                wh.slots.swap(s_idx, prev);
                                                this.wheel_selection = WheelSelection::Slot(prev);
                                                g.apply_config_change();
                                            }
                                        }
                                    cx.notify();
                                }),
                            ))
                            .child(self.mac_btn("we-rot-r", "后移 ↻", p).on_click(
                                cx.listener(move |this, _, _, cx| {
                                    if let Ok(mut g) = this.shared.lock()
                                        && let Some(wh) = g.config.wheels.get_mut(cur_idx) {
                                            let len = wh.slots.len();
                                            if len > 1 && s_idx < len {
                                                let next = (s_idx + 1) % len;
                                                wh.slots.swap(s_idx, next);
                                                this.wheel_selection = WheelSelection::Slot(next);
                                                g.apply_config_change();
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
            )
            .when_some(
                match sel {
                    WheelSelection::Slot(s_idx) => match w.slots.get(s_idx).map(|s| &s.action) {
                        Some(SlotAction::SubWheel { open_mode, .. }) => Some((s_idx, *open_mode)),
                        _ => None,
                    },
                    WheelSelection::Center => None,
                },
                |el, (s_idx, open_mode)| {
                    let (mode_kind, cur_ms, cur_pct) = match open_mode {
                        SubWheelOpenMode::HoverDwell { ms } => (0u8, ms, 100u16),
                        SubWheelOpenMode::OuterPush { radius_pct } => (1u8, 150u64, radius_pct),
                        SubWheelOpenMode::DwellOrPush { ms, radius_pct } => (2u8, ms, radius_pct),
                    };
                    let mode_chips: &[(u8, &'static str)] = &[
                        (2, "悬停+外推"),
                        (0, "仅悬停"),
                        (1, "仅外推"),
                    ];
                    let mut mode_row = div().flex().items_center().gap(px(4.0));
                    for &(mk, lbl) in mode_chips {
                        let active = mk == mode_kind;
                        mode_row = mode_row.child(
                            div()
                                .id(SharedString::from(format!("sw-mode-{mk}")))
                                .px(px(7.0))
                                .py(px(3.0))
                                .rounded(px(6.0))
                                .cursor_pointer()
                                .bg(if active { p.accent } else { p.btn_bg })
                                .border_1()
                                .border_color(if active { p.accent } else { p.btn_border })
                                .text_size(px(10.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(if active { rgb(0xFFFFFF) } else { p.btn_text })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Ok(mut g) = this.shared.lock()
                                        && let Some(wh) = g.config.wheels.get_mut(cur_idx)
                                        && let Some(slot) = wh.slots.get_mut(s_idx)
                                        && let SlotAction::SubWheel { open_mode, .. } =
                                            &mut slot.action
                                    {
                                        *open_mode = match mk {
                                            0 => SubWheelOpenMode::HoverDwell { ms: cur_ms },
                                            1 => SubWheelOpenMode::OuterPush {
                                                radius_pct: cur_pct,
                                            },
                                            _ => SubWheelOpenMode::DwellOrPush {
                                                ms: cur_ms,
                                                radius_pct: cur_pct,
                                            },
                                        };
                                        g.apply_config_change();
                                    }
                                    cx.notify();
                                }))
                                .child(lbl),
                        );
                    }

                    let show_dwell = mode_kind == 0 || mode_kind == 2;
                    let show_push = mode_kind == 1 || mode_kind == 2;

                    el.child(
                        div()
                            .w_full()
                            .p(px(8.0))
                            .rounded(px(8.0))
                            .bg(p.tile_bg)
                            .border_1()
                            .border_color(p.card_border)
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .w_full()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .text_size(px(10.5))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(p.text_secondary)
                                            .child("二级触发"),
                                    )
                                    .child(mode_row),
                            )
                            .when(show_dwell, |d| {
                                d.child(
                                    div()
                                        .w_full()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .child(
                                            div()
                                                .text_size(px(10.5))
                                                .text_color(p.text_secondary)
                                                .child(format!("悬停时长：{cur_ms} ms")),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .gap(px(4.0))
                                                .child(self.mac_btn("sw-ms-dec", "−", p).on_click(
                                                    cx.listener(move |this, _, _, cx| {
                                                        if let Ok(mut g) = this.shared.lock()
                                                            && let Some(wh) =
                                                                g.config.wheels.get_mut(cur_idx)
                                                            && let Some(slot) =
                                                                wh.slots.get_mut(s_idx)
                                                            && let SlotAction::SubWheel {
                                                                open_mode,
                                                                ..
                                                            } = &mut slot.action
                                                        {
                                                            let next = cur_ms
                                                                .saturating_sub(25)
                                                                .clamp(50, 500);
                                                            match open_mode {
                                                                SubWheelOpenMode::HoverDwell {
                                                                    ms,
                                                                }
                                                                | SubWheelOpenMode::DwellOrPush {
                                                                    ms,
                                                                    ..
                                                                } => *ms = next,
                                                                _ => {}
                                                            }
                                                            g.apply_config_change();
                                                        }
                                                        cx.notify();
                                                    }),
                                                ))
                                                .child(self.mac_btn("sw-ms-inc", "+", p).on_click(
                                                    cx.listener(move |this, _, _, cx| {
                                                        if let Ok(mut g) = this.shared.lock()
                                                            && let Some(wh) =
                                                                g.config.wheels.get_mut(cur_idx)
                                                            && let Some(slot) =
                                                                wh.slots.get_mut(s_idx)
                                                            && let SlotAction::SubWheel {
                                                                open_mode,
                                                                ..
                                                            } = &mut slot.action
                                                        {
                                                            let next = (cur_ms + 25).clamp(50, 500);
                                                            match open_mode {
                                                                SubWheelOpenMode::HoverDwell {
                                                                    ms,
                                                                }
                                                                | SubWheelOpenMode::DwellOrPush {
                                                                    ms,
                                                                    ..
                                                                } => *ms = next,
                                                                _ => {}
                                                            }
                                                            g.apply_config_change();
                                                        }
                                                        cx.notify();
                                                    }),
                                                )),
                                        ),
                                )
                            })
                            .when(show_push, |d| {
                                d.child(
                                    div()
                                        .w_full()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .child(
                                            div()
                                                .text_size(px(10.5))
                                                .text_color(p.text_secondary)
                                                .child(format!("外推半径：{cur_pct}%")),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .gap(px(4.0))
                                                .child(self.mac_btn("sw-r-dec", "−", p).on_click(
                                                    cx.listener(move |this, _, _, cx| {
                                                        if let Ok(mut g) = this.shared.lock()
                                                            && let Some(wh) =
                                                                g.config.wheels.get_mut(cur_idx)
                                                            && let Some(slot) =
                                                                wh.slots.get_mut(s_idx)
                                                            && let SlotAction::SubWheel {
                                                                open_mode,
                                                                ..
                                                            } = &mut slot.action
                                                        {
                                                            let next = cur_pct
                                                                .saturating_sub(5)
                                                                .clamp(85, 140);
                                                            match open_mode {
                                                                SubWheelOpenMode::OuterPush {
                                                                    radius_pct,
                                                                }
                                                                | SubWheelOpenMode::DwellOrPush {
                                                                    radius_pct,
                                                                    ..
                                                                } => *radius_pct = next,
                                                                _ => {}
                                                            }
                                                            g.apply_config_change();
                                                        }
                                                        cx.notify();
                                                    }),
                                                ))
                                                .child(self.mac_btn("sw-r-inc", "+", p).on_click(
                                                    cx.listener(move |this, _, _, cx| {
                                                        if let Ok(mut g) = this.shared.lock()
                                                            && let Some(wh) =
                                                                g.config.wheels.get_mut(cur_idx)
                                                            && let Some(slot) =
                                                                wh.slots.get_mut(s_idx)
                                                            && let SlotAction::SubWheel {
                                                                open_mode,
                                                                ..
                                                            } = &mut slot.action
                                                        {
                                                            let next = (cur_pct + 5).clamp(85, 140);
                                                            match open_mode {
                                                                SubWheelOpenMode::OuterPush {
                                                                    radius_pct,
                                                                }
                                                                | SubWheelOpenMode::DwellOrPush {
                                                                    radius_pct,
                                                                    ..
                                                                } => *radius_pct = next,
                                                                _ => {}
                                                            }
                                                            g.apply_config_change();
                                                        }
                                                        cx.notify();
                                                    }),
                                                )),
                                        ),
                                )
                            }),
                    )
                },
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
                    let icon = resolve_ping_image(&paths, &cp.id, colorblind, &custom_pings);
                    let del_id = cp.id.clone();
                    let edit_id = cp.id.clone();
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
                                    .id(SharedString::from(format!("pt-cping-cfg-{c_idx}")))
                                    .absolute()
                                    .left(px(4.0))
                                    .top(px(4.0))
                                    .w(px(18.0))
                                    .h(px(18.0))
                                    .rounded(px(999.0))
                                    .bg(rgba(0x007AFFDD))
                                    .cursor_pointer()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(10.0))
                                    .text_color(rgb(0xFFFFFF))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.editing_custom_item =
                                            Some((PoolCategory::Pings, edit_id.clone()));
                                        cx.notify();
                                    }))
                                    .child("⚙"),
                            )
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
                                        if this
                                            .editing_custom_item
                                            .as_ref()
                                            .is_some_and(|(_, id)| *id == del_id)
                                        {
                                            this.editing_custom_item = None;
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
                    let icon = resolve_spray_image(&paths, sp.id, &custom_sprays);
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
                    let icon = resolve_spray_image(&paths, &sp.id, &custom_sprays);
                    let del_id = sp.id.clone();
                    let edit_id = sp.id.clone();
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
                                    .id(SharedString::from(format!("pt-csp-cfg-{c_idx}")))
                                    .absolute()
                                    .left(px(4.0))
                                    .top(px(4.0))
                                    .w(px(18.0))
                                    .h(px(18.0))
                                    .rounded(px(999.0))
                                    .bg(rgba(0x007AFFDD))
                                    .cursor_pointer()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(10.0))
                                    .text_color(rgb(0xFFFFFF))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.editing_custom_item =
                                            Some((PoolCategory::Sprays, edit_id.clone()));
                                        cx.notify();
                                    }))
                                    .child("⚙"),
                            )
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
                                        if this
                                            .editing_custom_item
                                            .as_ref()
                                            .is_some_and(|(_, id)| *id == del_id)
                                        {
                                            this.editing_custom_item = None;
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
                    let icon = resolve_emote_image(&paths, em.slug, &custom_emotes);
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
                    let icon = resolve_emote_image(&paths, &ce.id, &custom_emotes);
                    let del_id = ce.id.clone();
                    let edit_id = ce.id.clone();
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
                                    .id(SharedString::from(format!("pt-cem-cfg-{c_idx}")))
                                    .absolute()
                                    .left(px(4.0))
                                    .top(px(4.0))
                                    .w(px(18.0))
                                    .h(px(18.0))
                                    .rounded(px(999.0))
                                    .bg(rgba(0x007AFFDD))
                                    .cursor_pointer()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(10.0))
                                    .text_color(rgb(0xFFFFFF))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.editing_custom_item =
                                            Some((PoolCategory::Emotes, edit_id.clone()));
                                        cx.notify();
                                    }))
                                    .child("⚙"),
                            )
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
                                        if this
                                            .editing_custom_item
                                            .as_ref()
                                            .is_some_and(|(_, id)| *id == del_id)
                                        {
                                            this.editing_custom_item = None;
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

        // Optional inline Custom Asset Sound & 6-Variant Emote FX inspector
        let custom_inspector = self.editing_custom_item.clone().and_then(|(cat, item_id)| {
            let (cat_key, list) = match cat {
                PoolCategory::Pings => ("pings", &custom_pings),
                PoolCategory::Sprays => ("sprays", &custom_sprays),
                PoolCategory::Emotes => ("emotes", &custom_emotes),
                _ => return None,
            };
            let item = list.iter().find(|i| i.id == item_id)?.clone();
            let sound_presets: &[(Option<&'static str>, &'static str)] = &[
                (None, "默认"),
                (Some("none"), "静音"),
                (Some("sound:MIA"), "问号"),
                (Some("sound:SRP_12"), "撤退"),
                (Some("sound:OnMyWay"), "在路上"),
                (Some("sound:spray_hiss"), "喷罐"),
                (Some("emote:facepalm"), "捂脸"),
                (Some("emote:gg_heart"), "GG"),
            ];
            let mut snd_row = div().flex().flex_wrap().items_center().gap(px(4.0));
            for (idx, &(spec, lbl)) in sound_presets.iter().enumerate() {
                let active = item.sound.as_deref() == spec;
                let id_c = item.id.clone();
                let spec_owned = spec.map(str::to_string);
                snd_row = snd_row.child(
                    div()
                        .id(SharedString::from(format!("ci-snd-{idx}")))
                        .px(px(7.0))
                        .py(px(3.0))
                        .rounded(px(6.0))
                        .cursor_pointer()
                        .bg(if active { p.accent } else { p.btn_bg })
                        .border_1()
                        .border_color(if active { p.accent } else { p.btn_border })
                        .text_size(px(10.5))
                        .text_color(if active { rgb(0xFFFFFF) } else { p.btn_text })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Ok(mut g) = this.shared.lock() {
                                g.set_custom_item_sound(cat_key, &id_c, spec_owned.clone());
                                match cat {
                                    PoolCategory::Pings => g.spawn_preview_ping(&id_c),
                                    PoolCategory::Sprays => g.spawn_preview_spray(&id_c),
                                    PoolCategory::Emotes => {
                                        g.spawn_preview_action(&SlotAction::Emote {
                                            emote_ref: id_c.clone(),
                                        });
                                    }
                                    _ => {}
                                }
                            }
                            cx.notify();
                        }))
                        .child(lbl),
                );
            }
            let id_file = item.id.clone();
            let has_custom_file = item
                .sound
                .as_deref()
                .is_some_and(|s| s.starts_with("file:"));
            snd_row = snd_row.child(
                div()
                    .id("ci-snd-custom-file")
                    .px(px(8.0))
                    .py(px(3.0))
                    .rounded(px(6.0))
                    .cursor_pointer()
                    .bg(if has_custom_file { p.accent } else { p.btn_bg })
                    .border_1()
                    .border_color(if has_custom_file {
                        p.accent
                    } else {
                        p.btn_border
                    })
                    .text_size(px(10.5))
                    .text_color(if has_custom_file {
                        rgb(0xFFFFFF)
                    } else {
                        p.btn_text
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(audio_path) = pick_audio_file_dialog()
                            && let Ok(mut g) = this.shared.lock()
                        {
                            match g.bind_custom_sound_file(cat_key, &id_file, &audio_path) {
                                Ok(()) => {
                                    g.push_toast(
                                        "自定义音效已绑定",
                                        audio_path
                                            .file_name()
                                            .and_then(|n| n.to_str())
                                            .unwrap_or("自定义音频"),
                                        0x34C759,
                                    );
                                }
                                Err(err) => {
                                    g.config_notice = Some(err);
                                }
                            }
                        }
                        cx.notify();
                    }))
                    .child(if has_custom_file {
                        "♪ 自定义音频 ✓"
                    } else {
                        "+ 自定义音频…"
                    }),
            );

            let mut panel = div()
                .flex_shrink_0()
                .w_full()
                .p(px(9.0))
                .rounded(px(8.0))
                .bg(p.tile_bg)
                .border_1()
                .border_color(p.accent)
                .flex()
                .flex_col()
                .gap(px(6.0))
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
                                .text_color(p.text_primary)
                                .child(format!("自定义素材属性：{}", item.name)),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child({
                                    let preview_id = item.id.clone();
                                    self.mac_btn("ci-preview", "桌面试播", p).on_click(
                                        cx.listener(move |this, _, _, cx| {
                                            if let Ok(mut g) = this.shared.lock() {
                                                match cat {
                                                    PoolCategory::Pings => {
                                                        g.spawn_preview_ping(&preview_id)
                                                    }
                                                    PoolCategory::Sprays => {
                                                        g.spawn_preview_spray(&preview_id)
                                                    }
                                                    PoolCategory::Emotes => g.spawn_preview_action(
                                                        &SlotAction::Emote {
                                                            emote_ref: preview_id.clone(),
                                                        },
                                                    ),
                                                    _ => {}
                                                }
                                            }
                                            cx.notify();
                                        }),
                                    )
                                })
                                .child(self.mac_btn("ci-close", "完成", p).on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.editing_custom_item = None;
                                        cx.notify();
                                    },
                                ))),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_size(px(10.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.text_secondary)
                                .child("音效"),
                        )
                        .child(snd_row),
                );

            if cat == PoolCategory::Emotes {
                let cur_fx = item.fx.unwrap_or(0);
                let mut fx_row = div().flex().flex_wrap().items_center().gap(px(4.0));
                for v in 0..EMOTE_FX_COUNT {
                    let active = cur_fx == v;
                    let id_fx = item.id.clone();
                    fx_row = fx_row.child(
                        div()
                            .id(SharedString::from(format!("ci-fx-{v}")))
                            .px(px(7.0))
                            .py(px(3.0))
                            .rounded(px(6.0))
                            .cursor_pointer()
                            .bg(if active { p.accent } else { p.btn_bg })
                            .border_1()
                            .border_color(if active { p.accent } else { p.btn_border })
                            .text_size(px(10.5))
                            .text_color(if active { rgb(0xFFFFFF) } else { p.btn_text })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Ok(mut g) = this.shared.lock() {
                                    g.set_custom_emote_fx(&id_fx, v);
                                    g.spawn_preview_action(&SlotAction::Emote {
                                        emote_ref: id_fx.clone(),
                                    });
                                }
                                cx.notify();
                            }))
                            .child(emote_fx_name_zh(v)),
                    );
                }
                panel = panel.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_size(px(10.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.text_secondary)
                                .child("动效"),
                        )
                        .child(fx_row),
                );
            }

            Some(panel)
        });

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
                                    if let Some(path) = pick_image_file_dialog()
                                        && let Ok(mut g) = this.shared.lock()
                                    {
                                        let cat_str = match import_cat {
                                            PoolCategory::Pings => "pings",
                                            PoolCategory::Sprays => "sprays",
                                            PoolCategory::Emotes => "emotes",
                                            _ => return,
                                        };
                                        match g.import_custom_image(cat_str, &path) {
                                            Ok(id) => {
                                                this.editing_custom_item =
                                                    Some((import_cat, id.clone()));
                                                match import_cat {
                                                    PoolCategory::Pings => {
                                                        g.spawn_preview_ping(&id)
                                                    }
                                                    PoolCategory::Sprays => {
                                                        g.spawn_preview_spray(&id)
                                                    }
                                                    PoolCategory::Emotes => {
                                                        g.spawn_preview_action(
                                                            &SlotAction::Emote { emote_ref: id },
                                                        );
                                                    }
                                                    _ => {}
                                                }
                                            }
                                            Err(err) => {
                                                g.config_notice = Some(err);
                                            }
                                        }
                                    }
                                    cx.notify();
                                })),
                        )
                    }),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .text_xs()
                    .text_color(p.text_secondary)
                    .child("点击素材替换选中槽位并预览；自定义素材点 ⚙ 配音效与动效"),
            )
            .when_some(custom_inspector, |el, panel| el.child(panel))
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
