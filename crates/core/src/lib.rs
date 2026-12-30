pub mod binding;
pub mod catalog;
pub mod config;
pub mod input_sm;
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
                spray_id: "default_missing".into()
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
}
