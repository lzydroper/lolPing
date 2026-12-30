pub mod binding;
pub mod bundle;
pub mod catalog;
pub mod config;
pub mod input_sm;
pub mod paths;
pub mod spray;
pub mod wheel;

#[cfg(test)]
mod integration_tests {
    use crate::config::AppConfig;
    use crate::spray::{SprayQueue, SpraySettings};
    use crate::wheel::{
        CatalogError, NavEvent, SlotAction, SubWheelOpenMode, WheelCatalog, WheelDef, WheelId,
        WheelNavigator, WheelSlot,
    };

    #[test]
    fn default_config_roundtrips_toml_and_validates_dag() {
        let cfg = AppConfig::default().normalized();
        let text = toml::to_string_pretty(&cfg).expect("serialize toml");
        let parsed: AppConfig = toml::from_str(&text).expect("deserialize toml");
        assert_eq!(parsed.wheels.len(), cfg.wheels.len());
        assert!(parsed.catalog().validate().is_ok());
    }

    #[test]
    fn subwheel_cycle_is_rejected() {
        let a = WheelDef {
            id: WheelId::new("a"),
            name: "A".into(),
            size_px: 400.0,
            dead_zone_ratio: 0.25,
            slots: vec![WheelSlot {
                label: None,
                accent_color: None,
                action: SlotAction::SubWheel {
                    wheel_id: WheelId::new("b"),
                    open_mode: SubWheelOpenMode::default(),
                },
            }],
            center_action: None,
        };
        let b = WheelDef {
            id: WheelId::new("b"),
            name: "B".into(),
            size_px: 400.0,
            dead_zone_ratio: 0.25,
            slots: vec![WheelSlot {
                label: None,
                accent_color: None,
                action: SlotAction::SubWheel {
                    wheel_id: WheelId::new("a"),
                    open_mode: SubWheelOpenMode::default(),
                },
            }],
            center_action: None,
        };
        let cat = WheelCatalog::new(vec![a, b]);
        let errs = cat.validate().unwrap_err();
        assert!(errs
            .iter()
            .any(|e| matches!(e, CatalogError::CycleDetected { .. })));
    }

    #[test]
    fn nested_subwheel_preserves_level1_anchor_on_release() {
        let cfg = AppConfig::default();
        let cat = cfg.catalog();
        let mut nav = WheelNavigator::open(WheelId::new("ping_main"), (500.0, 500.0));

        // Slot 7 is NW (-dx, -dy): SubWheel("spray_sub")
        let evs = nav.on_move((420.0, 420.0), 1000, &cat);
        assert!(evs.contains(&NavEvent::HoverChanged {
            depth: 1,
            slice: Some(7)
        }));
        assert_eq!(nav.depth(), 1);

        // After dwell time (150ms), Level-2 opens centered at cursor (420, 420).
        let tick_evs = nav.on_tick((420.0, 420.0), 1160);
        assert!(tick_evs.contains(&NavEvent::SubWheelOpened {
            wheel_id: WheelId::new("spray_sub"),
            center: (420.0, 420.0),
        }));
        assert_eq!(nav.depth(), 2);

        // Move North from Level-2 center (420, 420) -> slice 0 ("default_missing" spray).
        nav.on_move((420.0, 320.0), 1200, &cat);
        let resolved = nav.resolve_release(&cat).expect("should resolve action");
        // Final action MUST anchor at original Level-1 open point (500, 500)!
        assert_eq!(resolved.0, (500.0, 500.0));
        assert_eq!(
            resolved.1,
            SlotAction::Spray {
                spray_id: "val_revive_jett".into()
            }
        );
    }

    #[test]
    fn spray_queue_evicts_fifo_and_respects_expiry() {
        let mut q = SprayQueue::new();
        let settings = SpraySettings {
            max_sprays: 2,
            lifetime_secs: Some(10.0),
            ..Default::default()
        };
        let (id1, ev1) = q.spawn("s1".into(), 1, 10.0, 10.0, 1000, &settings);
        assert!(ev1.is_empty());
        let (id2, ev2) = q.spawn("s2".into(), 1, 20.0, 20.0, 2000, &settings);
        assert!(ev2.is_empty());
        let (_id3, ev3) = q.spawn("s3".into(), 1, 30.0, 30.0, 3000, &settings);
        assert_eq!(ev3, vec![id1]);
        assert_eq!(q.len(), 2);

        let expired = q.tick(12_500);
        assert_eq!(expired, vec![id2]);
        assert_eq!(q.len(), 1);
    }

    #[test]
    fn spray_targeted_erase_removes_only_topmost_hit() {
        let mut q = SprayQueue::new();
        let settings = SpraySettings {
            max_sprays: 5,
            size_px: 100.0,
            ..Default::default()
        };
        let (id1, _) = q.spawn("s1".into(), 1, 200.0, 200.0, 1000, &settings);
        let (id2, _) = q.spawn("s2".into(), 1, 220.0, 200.0, 2000, &settings);
        // Click overlapping area (210, 200): should erase topmost (id2) first, leaving id1.
        assert_eq!(q.remove_topmost_at(1, 210.0, 200.0), Some(id2));
        assert_eq!(q.len(), 1);
        // Click outside id1: misses.
        assert_eq!(q.remove_topmost_at(1, 500.0, 500.0), None);
        // Click inside id1: erases id1.
        assert_eq!(q.remove_topmost_at(1, 180.0, 200.0), Some(id1));
        assert!(q.is_empty());
    }

    #[test]
    fn paths_resolve_portable_installed_system32_and_relocation() {
        use crate::paths::{AppPaths, RunMode, PORTABLE_MARKER};

        let tmp = tempfile::tempdir().expect("tempdir");
        let exe_dir = tmp.path().join("app_portable");
        let cwd_unrelated = tmp.path().join("System32_fake");
        let appdata = tmp.path().join("Roaming");
        std::fs::create_dir_all(exe_dir.join("assets").join("textures")).unwrap();
        std::fs::write(
            exe_dir.join("assets").join("textures").join("generic_ping.png"),
            b"png",
        )
        .unwrap();
        std::fs::create_dir_all(cwd_unrelated.join("assets")).unwrap(); // decoy unrelated assets/
        std::fs::create_dir_all(&appdata).unwrap();

        // 1. Installed mode (no portable.txt): data -> APPDATA/lolPing-rs, assets -> exe_dir/assets (beats decoy cwd/assets!)
        let installed = AppPaths::resolve(&exe_dir, &cwd_unrelated, Some(&appdata), None, None);
        assert_eq!(installed.mode, RunMode::Installed);
        assert_eq!(installed.data_dir, appdata.join("lolPing-rs"));
        assert_eq!(installed.config_path, appdata.join("lolPing-rs").join("config.toml"));
        assert_eq!(installed.assets_dir, exe_dir.join("assets"));

        // 2. Portable mode via portable.txt next to exe: data -> exe_dir/data
        std::fs::write(exe_dir.join(PORTABLE_MARKER), b"").unwrap();
        let portable = AppPaths::resolve(&exe_dir, &cwd_unrelated, Some(&appdata), None, None);
        assert_eq!(portable.mode, RunMode::Portable);
        assert_eq!(portable.data_dir, exe_dir.join("data"));
        assert_eq!(portable.config_path, exe_dir.join("data").join("config.toml"));

        // Store a custom spray asset -> relative path survives portable directory move/rename!
        let src_img = tmp.path().join("picked_cat.png");
        std::fs::write(&src_img, b"FAKEPNG123").unwrap();
        let rel = portable
            .store_custom_asset("sprays", "custom_spray_1", &src_img)
            .expect("store custom asset");
        assert_eq!(rel, "custom/sprays/custom_spray_1.png");
        assert_eq!(
            std::fs::read(portable.resolve_custom_path(&rel)).unwrap(),
            b"FAKEPNG123"
        );

        // Simulate renaming/moving the entire portable folder
        let moved_dir = tmp.path().join("USB_Drive_Renamed");
        std::fs::rename(&exe_dir, &moved_dir).unwrap();
        let after_move = AppPaths::resolve(&moved_dir, &cwd_unrelated, Some(&appdata), None, None);
        assert_eq!(after_move.mode, RunMode::Portable);
        assert_eq!(
            std::fs::read(after_move.resolve_custom_path(&rel)).unwrap(),
            b"FAKEPNG123"
        );
        // Legacy v1 absolute path still resolves untouched
        assert_eq!(
            after_move.resolve_custom_path(src_img.to_str().unwrap()),
            src_img
        );
    }

    #[test]
    fn legacy_v1_config_is_backward_compatible_and_normalizes_fx() {
        use crate::catalog::builtin_spray_by_id;

        // Simulated v1 config.toml lacking newer optional fields (`fx`, etc.) and using absolute path
        let v1_toml = r#"
version = 1
enabled_on_start = true
drag_threshold_px = 10
ping_size_px = 120.0
volume = 0.8

[[custom_emotes]]
id = "custom_emote_1"
name = "旧版自定义表情"
file_path = "C:\\Users\\Demo\\Desktop\\cat.png"

[[custom_sprays]]
id = "custom_spray_1"
name = "旧版喷漆"
file_path = "C:\\Users\\Demo\\Desktop\\spray.gif"
sound = "MIA"
fx = 99
"#;
        let cfg = AppConfig::parse_strict_toml(v1_toml).expect("parse legacy v1 toml");
        assert_eq!(cfg.custom_emotes.len(), 1);
        assert_eq!(cfg.custom_emotes[0].fx, None);
        assert_eq!(cfg.custom_sprays[0].fx, None); // out-of-range fx (>=6) normalized to None (v0)
        assert_eq!(cfg.custom_sprays[0].sound.as_deref(), Some("MIA"));
        // Legacy spray ID alias still resolves to curated VALORANT spray
        assert_eq!(
            builtin_spray_by_id("default_missing").map(|s| s.id),
            Some("val_revive_jett")
        );
    }

    #[test]
    fn bundle_zip_and_toml_export_import_roundtrip_and_security_guards() {
        use crate::bundle::{export_config_bundle, import_config_from_file, ImportFormat};
        use crate::config::CustomSprayItem;
        use crate::paths::AppPaths;

        let tmp = tempfile::tempdir().expect("tempdir");
        let dir_a = tmp.path().join("machine_a");
        let dir_b = tmp.path().join("machine_b");
        std::fs::create_dir_all(&dir_a).unwrap();
        std::fs::create_dir_all(&dir_b).unwrap();
        std::fs::write(dir_a.join("portable.txt"), b"").unwrap();
        std::fs::write(dir_b.join("portable.txt"), b"").unwrap();

        let paths_a = AppPaths::resolve(&dir_a, tmp.path(), None, None, None);
        let paths_b = AppPaths::resolve(&dir_b, tmp.path(), None, None, None);

        let src_png = tmp.path().join("external_emote.png");
        let src_wav = tmp.path().join("external_clip.wav");
        std::fs::write(&src_png, b"\x89PNG_TEST_DATA").unwrap();
        std::fs::write(&src_wav, b"RIFF_TEST_WAV_DATA").unwrap();

        let cfg = AppConfig {
            ping_size_px: 140.0,
            custom_emotes: vec![CustomSprayItem {
                id: "custom_emote_1".into(),
                name: "测试表情".into(),
                // Deliberately use a legacy external absolute path to verify bundle normalization
                file_path: src_png.to_string_lossy().to_string(),
                sound: Some(format!("file:{}", src_wav.to_string_lossy())),
                fx: Some(4),
            }],
            ..AppConfig::default()
        };

        // 1. Export .zip bundle on Machine A
        let bundle_path = tmp.path().join("backup.zip");
        let exp = export_config_bundle(&cfg, &paths_a, &bundle_path).expect("export zip");
        assert_eq!(exp.bundled_files, 2);

        // Delete original external files to prove the bundle is 100% self-contained!
        std::fs::remove_file(&src_png).unwrap();
        std::fs::remove_file(&src_wav).unwrap();

        // 2. Import .zip bundle on Machine B
        let imp = import_config_from_file(&bundle_path, &paths_b).expect("import zip");
        assert_eq!(imp.format, ImportFormat::ZipBundle);
        assert_eq!(imp.restored_files, 2);
        assert!((imp.config.ping_size_px - 140.0).abs() < 0.01);
        let ce = &imp.config.custom_emotes[0];
        assert_eq!(ce.fx, Some(4));
        assert_eq!(ce.file_path, "custom/emotes/custom_emote_1.png");
        assert_eq!(
            std::fs::read(paths_b.resolve_custom_path(&ce.file_path)).unwrap(),
            b"\x89PNG_TEST_DATA"
        );
        let snd_path = paths_b
            .resolve_custom_sound_path(ce.sound.as_deref().unwrap())
            .expect("custom sound path");
        assert_eq!(std::fs::read(snd_path).unwrap(), b"RIFF_TEST_WAV_DATA");

        // 3. Plain .toml import compatibility
        let plain_toml = tmp.path().join("plain.toml");
        cfg.save_atomic(&plain_toml).unwrap();
        let imp_toml = import_config_from_file(&plain_toml, &paths_b).expect("import toml");
        assert_eq!(imp_toml.format, ImportFormat::PlainToml);
        assert_eq!(imp_toml.restored_files, 0);

        // 4. Reject corrupt TOML & cycle DAG
        let bad_toml = tmp.path().join("corrupt.toml");
        std::fs::write(&bad_toml, b"not = [valid toml").unwrap();
        assert!(import_config_from_file(&bad_toml, &paths_b).is_err());

        let cycle_toml = tmp.path().join("cycle.toml");
        let bad_cfg = AppConfig {
            wheels: vec![WheelDef {
                id: WheelId::new("loop"),
                name: "Loop".into(),
                size_px: 400.0,
                dead_zone_ratio: 0.25,
                slots: vec![WheelSlot {
                    label: None,
                    accent_color: None,
                    action: SlotAction::SubWheel {
                        wheel_id: WheelId::new("loop"),
                        open_mode: SubWheelOpenMode::default(),
                    },
                }],
                center_action: None,
            }],
            ..AppConfig::default()
        };
        bad_cfg.save_atomic(&cycle_toml).unwrap();
        assert!(import_config_from_file(&cycle_toml, &paths_b).is_err());

        // 5. Reject malicious zip-slip entry (`../pwn.txt`)
        let evil_zip = tmp.path().join("evil.zip");
        // Craft minimal valid stored zip containing "../pwn.txt"
        let mut z = Vec::new();
        let name = b"../pwn.txt";
        let payload = b"evil";
        let crc = crc32fast::hash(payload);
        z.extend_from_slice(&0x0403_4B50u32.to_le_bytes());
        z.extend_from_slice(&20u16.to_le_bytes());
        z.extend_from_slice(&0u16.to_le_bytes());
        z.extend_from_slice(&0u16.to_le_bytes());
        z.extend_from_slice(&0u32.to_le_bytes());
        z.extend_from_slice(&crc.to_le_bytes());
        z.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        z.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        z.extend_from_slice(&(name.len() as u16).to_le_bytes());
        z.extend_from_slice(&0u16.to_le_bytes());
        z.extend_from_slice(name);
        z.extend_from_slice(payload);
        let cd_off = z.len() as u32;
        z.extend_from_slice(&0x0201_4B50u32.to_le_bytes());
        z.extend_from_slice(&20u16.to_le_bytes());
        z.extend_from_slice(&20u16.to_le_bytes());
        z.extend_from_slice(&0u16.to_le_bytes());
        z.extend_from_slice(&0u16.to_le_bytes());
        z.extend_from_slice(&0u32.to_le_bytes());
        z.extend_from_slice(&crc.to_le_bytes());
        z.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        z.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        z.extend_from_slice(&(name.len() as u16).to_le_bytes());
        z.extend_from_slice(&0u16.to_le_bytes());
        z.extend_from_slice(&0u16.to_le_bytes());
        z.extend_from_slice(&0u16.to_le_bytes());
        z.extend_from_slice(&0u16.to_le_bytes());
        z.extend_from_slice(&0u32.to_le_bytes());
        z.extend_from_slice(&0u32.to_le_bytes());
        z.extend_from_slice(name);
        let cd_sz = (z.len() as u32) - cd_off;
        z.extend_from_slice(&0x0605_4B50u32.to_le_bytes());
        z.extend_from_slice(&0u32.to_le_bytes());
        z.extend_from_slice(&1u16.to_le_bytes());
        z.extend_from_slice(&1u16.to_le_bytes());
        z.extend_from_slice(&cd_sz.to_le_bytes());
        z.extend_from_slice(&cd_off.to_le_bytes());
        z.extend_from_slice(&0u16.to_le_bytes());
        std::fs::write(&evil_zip, &z).unwrap();
        assert!(import_config_from_file(&evil_zip, &paths_b).is_err());
        assert!(!dir_b.join("pwn.txt").exists());
    }
}
