use super::*;

impl SettingsView {
    // ==================== TAB 3: 效果 ====================
    pub(super) fn render_effects(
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
}
