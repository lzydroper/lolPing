use super::*;

impl SettingsView {
    // ==================== TAB 5: 通用 ====================
    pub(super) fn render_general(
        &self,
        cx: &mut Context<Self>,
        st: &AppState,
        p: MacPalette,
    ) -> impl IntoElement {
        let pause_fs = st.config.pause_in_fullscreen;
        let is_portable = st.paths.is_portable();
        let launch_startup = !is_portable && is_launch_at_startup_enabled();
        let theme_mode = st.config.theme_mode;
        let skipped = st.config.skip_apps.clone();
        let stats = st.hook_stats.clone();
        let cfg_path = st.config_path.clone();
        let logs_dir = st.paths.logs_dir.clone();
        let cfg_path_str = cfg_path.display().to_string();
        let last_event = st.last_event.clone();
        let config_notice = st.config_notice.clone();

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
                            if let Ok(mut g) = this.shared.lock()
                                && idx < g.config.skip_apps.len() {
                                    g.config.skip_apps.remove(idx);
                                    g.apply_config_change();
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
                            if is_portable {
                                "开机自动启动（便携模式已禁用）"
                            } else {
                                "开机自动启动"
                            },
                            Some(if is_portable {
                                "当前为便携模式（检测到 portable.txt）：数据保存在程序旁 data/ 目录，目录可随时移动故不注册系统自启"
                            } else {
                                "登录 Windows 后静默驻留托盘；关闭设置窗口默认缩进托盘"
                            }),
                            p,
                        )
                        .child(if is_portable {
                            div()
                                .px(px(10.0))
                                .py(px(4.0))
                                .rounded(px(6.0))
                                .bg(p.tile_bg)
                                .border_1()
                                .border_color(p.card_border)
                                .text_xs()
                                .text_color(p.text_secondary)
                                .child("便携模式")
                                .into_any_element()
                        } else {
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
                                }))
                                .into_any_element()
                        }),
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
            .child(self.mac_section_title("配置备份与迁移", p))
            .child(
                self.mac_card(p)
                    .child(
                        self.mac_row(
                            "导出 / 导入配置迁移包",
                            Some("默认导出 .zip 完整迁移包（含 config.toml 与所有自定义图片/音效）；导入同时兼容 .zip 迁移包与纯 .toml 配置"),
                            p,
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(self.mac_primary_btn("gen-export-zip", "导出 .zip…", p).on_click(
                                    cx.listener(|this, _, _, cx| {
                                        if let Some(dest) = pick_export_bundle_dialog("lolPing-backup.zip")
                                            && let Ok(mut g) = this.shared.lock()
                                        {
                                            match export_config_bundle(&g.config, &g.paths, &dest) {
                                                Ok(rep) => {
                                                    let msg = format!(
                                                        "已导出至 {}（打包 {} 个自定义素材）",
                                                        rep.path.display(),
                                                        rep.bundled_files
                                                    );
                                                    g.config_notice = None;
                                                    g.last_event = msg.clone();
                                                    g.push_toast("配置迁移包已导出", msg, 0x34C759);
                                                }
                                                Err(err) => {
                                                    g.config_notice = Some(format!("导出失败：{err}"));
                                                }
                                            }
                                        }
                                        cx.notify();
                                    }),
                                ))
                                .child(self.mac_btn("gen-import-cfg", "导入配置…", p).on_click(
                                    cx.listener(|this, _, _, cx| {
                                        if let Some(src) = pick_import_bundle_dialog()
                                            && let Ok(mut g) = this.shared.lock()
                                        {
                                            match import_config_from_file(&src, &g.paths) {
                                                Ok(rep) => {
                                                    g.config = rep.config;
                                                    g.apply_config_change();
                                                    let fmt = match rep.format {
                                                        ImportFormat::ZipBundle => "ZIP 迁移包",
                                                        ImportFormat::PlainToml => "TOML 配置",
                                                    };
                                                    let msg = format!(
                                                        "已导入{fmt}（恢复 {} 个自定义素材）",
                                                        rep.restored_files
                                                    );
                                                    g.last_event = msg.clone();
                                                    g.push_toast("配置导入成功", msg, 0x007AFF);
                                                    this.selected_wheel_idx = 0;
                                                    this.wheel_selection = WheelSelection::Slot(0);
                                                    this.wheel_name_synced_id = None;
                                                    this.renaming_wheel = false;
                                                    this.editing_custom_item = None;
                                                }
                                                Err(err) => {
                                                    g.config_notice = Some(format!("导入失败：{err}"));
                                                }
                                            }
                                        }
                                        cx.notify();
                                    }),
                                )),
                        ),
                    )
                    .when_some(config_notice, |el, notice| {
                        el.child(self.mac_divider(p)).child(
                            div()
                                .w_full()
                                .px(px(10.0))
                                .py(px(7.0))
                                .rounded(px(8.0))
                                .bg(p.warn_bg)
                                .border_1()
                                .border_color(p.warn_border)
                                .text_xs()
                                .text_color(p.warn_text)
                                .child(notice),
                        )
                    }),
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
                                "运行模式",
                                if is_portable {
                                    "便携模式".into()
                                } else {
                                    "安装模式".into()
                                },
                                p,
                            ))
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
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .child(self.mac_btn("gen-open-logs", "日志目录", p).on_click(
                                        move |_, _, _| {
                                            let _ = std::fs::create_dir_all(&logs_dir);
                                            let _ = std::process::Command::new("explorer")
                                                .arg(&logs_dir)
                                                .spawn();
                                        },
                                    ))
                                    .child(self.mac_btn("gen-open-cfg", "配置目录", p).on_click(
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
                    ),
            )
    }
}
