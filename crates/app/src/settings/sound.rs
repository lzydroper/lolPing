use super::*;

impl SettingsView {
    // ==================== TAB 4: 声音 ====================
    pub(super) fn render_sound(
        &self,
        cx: &mut Context<Self>,
        st: &AppState,
        p: MacPalette,
    ) -> impl IntoElement {
        let vol_pct = (st.config.volume * 100.0).round() as i32;
        let muted = st.config.muted;
        let tick_sound = st.config.tick_sound;
        let spray_sound = st.config.spray.play_sound;
        let loaded_clips = st.sound_bank.loaded_count();
        let total_clips = st.sound_bank.total_known_count();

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
                        .child(self.telemetry_pill(
                            "已预解码音效",
                            format!("{loaded_clips} / {total_clips} 条"),
                            p,
                        ))
                        .child(self.telemetry_pill("并发上限", format!("{MAX_CONCURRENT_VOICES} 声道"), p))
                        .child(self.telemetry_pill("解码引擎", "WAV + 纯 Rust Opus".into(), p)),
                ),
            )
    }
}
