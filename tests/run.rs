use hardware_battery::{
    adapters::{compx, dualsense, icon, xinput},
    application::{polling::PollingService, tray_model},
    domain::{alert::AlertPolicy, battery::*, config::AppConfig, device::*},
    ports::*,
};
use std::collections::BTreeMap;
struct SyntheticSource(&'static str);
impl DeviceSourcePort for SyntheticSource {
    fn poll(&mut self, _: PollContext) -> SourceBatch {
        SourceBatch {
            devices: vec![DeviceDescriptor {
                id: self.0.into(),
                kind: DeviceKind::Gamepad,
                default_name: "Test headset".into(),
                identity_confidence: IdentityConfidence::Stable,
                transport: Transport::Unknown,
            }],
            readings: vec![BatteryReading {
                id: self.0.into(),
                presence: Presence::Connected,
                level: BatteryLevel::Exact(77),
                charge: ChargeState::OnBattery,
                observed_at_ms: 0,
            }],
            discovery: Some(Discovery::Complete),
        }
    }
}
#[test]
fn source_port_extends_registry_and_projection() {
    let mut p = PollingService::new();
    p.register(Box::new(SyntheticSource("synthetic")));
    let b = p.poll(0, 2000);
    let reads = &b[0].readings;
    let dev = &b[0].devices;
    let model = tray_model::project(reads, dev, &AppConfig::default(), false);
    assert_eq!(model.connected_count, 1);
    assert!(model.tooltip.contains("Test headset"));
}
#[test]
fn compx_accepts_checksum_and_rejects_bad_frames() {
    let mut r = [0u8; 17];
    r[0] = 8;
    r[1] = 4;
    r[6] = 76;
    r[7] = 1;
    r[16] = 0x55u8.wrapping_sub(r[..16].iter().fold(0u8, |a, b| a.wrapping_add(*b)));
    assert_eq!(
        compx::decode(&r).unwrap(),
        (BatteryLevel::Exact(76), ChargeState::Charging)
    );
    r[6] = 101;
    assert!(compx::decode(&r).is_err());
    assert!(compx::decode(&r[..16]).is_err());
}
#[test]
fn xinput_wired_never_fabricates_level() {
    let (_, p, l, c) = xinput::decode_slot(0, XInputBattery::Wired);
    assert_eq!(p, Presence::Connected);
    assert_eq!(l, BatteryLevel::Unavailable);
    assert_eq!(c, ChargeState::WiredUnknown);
    assert_eq!(xinput::slot_default_name(0, false), "Controle XInput 1");
    assert_eq!(xinput::slot_default_name(0, true), "8BitDo Ultimate 2");
}
#[test]
fn dualsense_usb_levels_and_bad_report() {
    let mut r = [0u8; 64];
    r[0] = 1;
    r[53] = 9;
    assert_eq!(
        dualsense::decode_usb(&r).unwrap(),
        (
            BatteryLevel::Band {
                min: 90,
                max: 99,
                display: 95
            },
            ChargeState::OnBattery
        )
    );
    r[53] = 0x0a;
    assert!(dualsense::decode_usb(&r).is_err());
    r[0] = 2;
    assert!(dualsense::decode_usb(&r).is_err());
}
#[test]
fn dualsense_bt_crc_and_short_report() {
    let mut r = [0u8; 78];
    r[0] = 0x31;
    r[54] = 0x05;
    assert!(matches!(
        dualsense::decode_bt(&r),
        Err(dualsense::DualSenseError::Crc)
    ));
    assert!(dualsense::decode_bt(&r[..20]).is_err());
}
#[test]
fn icon_has_dimensions_distinct_counts_and_charge_marker() {
    let a = icon::render(24, 1, icon::IconColor::Green, false);
    let b = icon::render(24, 2, icon::IconColor::Green, false);
    let c = icon::render(24, 1, icon::IconColor::Green, true);
    assert_eq!(a.rgba.len(), 24 * 24 * 4);
    assert_ne!(a.rgba, b.rgba);
    assert_ne!(a.rgba, c.rgba);
}
#[test]
fn aliases_and_tooltip() {
    let d = DeviceDescriptor {
        id: "x".into(),
        kind: DeviceKind::Mouse,
        default_name: "Mouse".into(),
        identity_confidence: IdentityConfidence::Stable,
        transport: Transport::Usb,
    };
    let r = BatteryReading {
        id: "x".into(),
        presence: Presence::Connected,
        level: BatteryLevel::Exact(82),
        charge: ChargeState::Charging,
        observed_at_ms: 0,
    };
    let cfg = AppConfig {
        device_aliases: BTreeMap::from([("x".into(), "Desk".into())]),
        ..AppConfig::default()
    };
    let v = tray_model::project(&[r], &[d], &cfg, false);
    assert_eq!(v.tooltip, "Desk · 82% (Carregando)");
}
#[test]
fn exact_low_alert_has_official_text_and_latches() {
    let mut p = AlertPolicy::default();
    let mut c = AppConfig::default();
    let r = BatteryReading {
        id: "r".into(),
        presence: Presence::Connected,
        level: BatteryLevel::Exact(20),
        charge: ChargeState::OnBattery,
        observed_at_ms: 0,
    };
    let a = p.evaluate(&r, "Mouse", &c);
    assert_eq!(
        a[0].body,
        "Mouse está com 20% de bateria. Conecte para carregar."
    );
    assert!(p.evaluate(&r, "Mouse", &c).is_empty());
    c.low_battery_enabled = false;
}
#[test]
fn xinput_wired_does_not_alert() {
    let mut p = AlertPolicy::default();
    let r = BatteryReading {
        id: "x".into(),
        presence: Presence::Connected,
        level: BatteryLevel::Unavailable,
        charge: ChargeState::WiredUnknown,
        observed_at_ms: 0,
    };
    assert!(p.evaluate(&r, "Pad", &AppConfig::default()).is_empty());
}
#[test]
fn config_ranges() {
    let mut c = AppConfig::default();
    assert!(c.validate().is_ok());
    c.low_battery_percent = 4;
    assert!(c.validate().is_err());
    c.low_battery_percent = 50;
    c.poll_interval_seconds = 300;
    assert!(c.validate().is_ok());
    c.poll_interval_seconds = 301;
    assert!(c.validate().is_err());
}

#[test]
fn alert_full_requires_observed_charge_transition() {
    let mut p = AlertPolicy::default();
    let cfg = AppConfig::default();
    let mut r = BatteryReading {
        id: "full".into(),
        presence: Presence::Connected,
        level: BatteryLevel::Exact(100),
        charge: ChargeState::FullOnPower,
        observed_at_ms: 0,
    };
    assert!(p.evaluate(&r, "Pad", &cfg).is_empty());
    r.charge = ChargeState::Charging;
    r.level = BatteryLevel::Exact(99);
    assert!(p.evaluate(&r, "Pad", &cfg).is_empty());
    r.level = BatteryLevel::Exact(100);
    assert_eq!(p.evaluate(&r, "Pad", &cfg).len(), 1);
    assert!(p.evaluate(&r, "Pad", &cfg).is_empty());
}

#[test]
fn approximate_alert_uses_band_text() {
    let mut p = AlertPolicy::default();
    let r = BatteryReading {
        id: "x".into(),
        presence: Presence::Connected,
        level: BatteryLevel::Band {
            min: 11,
            max: 20,
            display: 15,
        },
        charge: ChargeState::OnBattery,
        observed_at_ms: 0,
    };
    let messages = p.evaluate(&r, "Pad", &AppConfig::default());
    assert_eq!(
        messages[0].body,
        "Pad está com bateria baixa (~15%). Conecte para carregar."
    );
}

#[derive(Default)]
struct FakeHid {
    interfaces: Vec<HidInterface>,
    input: BTreeMap<String, Vec<u8>>,
    output: BTreeMap<String, Vec<u8>>,
    feature: Vec<u8>,
    feature_calls: usize,
    output_calls: usize,
}
impl HidTransportPort for FakeHid {
    fn enumerate(&mut self, _: u64) -> Result<Vec<HidInterface>, PortError> {
        Ok(self.interfaces.clone())
    }
    fn read_input(&mut self, k: &str, _: u64) -> Result<Report, PortError> {
        self.input.get(k).cloned().map(Report).ok_or(PortError {
            kind: PortErrorKind::Disconnected,
            operation: "fake read",
            retryable: false,
        })
    }
    fn query_output(&mut self, k: &str, _: &[u8], _: u64) -> Result<Report, PortError> {
        self.output_calls += 1;
        self.output.get(k).cloned().map(Report).ok_or(PortError {
            kind: PortErrorKind::Disconnected,
            operation: "fake query",
            retryable: false,
        })
    }
    fn get_feature(&mut self, _: &str, _: u8, _: usize, _: u64) -> Result<Report, PortError> {
        self.feature_calls += 1;
        Ok(Report(self.feature.clone()))
    }
}
struct FakeX([XInputBattery; 4]);
impl Default for FakeX {
    fn default() -> Self {
        Self([XInputBattery::Disconnected; 4])
    }
}
impl XInputTransportPort for FakeX {
    fn battery(&mut self, s: u8, _: u64) -> Result<XInputBattery, PortError> {
        Ok(self.0[s as usize])
    }
}
fn hid_i(key: &str, vid: u16, pid: u16, transport: &str) -> HidInterface {
    HidInterface {
        key: key.into(),
        vid,
        pid,
        usage_page: 0xff02,
        usage: 1,
        input_len: 64,
        output_len: 64,
        feature_len: 41,
        transport: transport.into(),
    }
}
fn compx_frame(level: u8) -> Vec<u8> {
    let mut r = vec![0; 17];
    r[0] = 8;
    r[1] = 4;
    r[6] = level;
    r[16] = 0x55u8.wrapping_sub(r[..16].iter().fold(0u8, |a, b| a.wrapping_add(*b)));
    r
}
#[test]
fn compx_adapter_uses_scoped_query_and_marks_sleeping_dongle_disconnected() {
    let mut h = FakeHid {
        interfaces: vec![hid_i("dongle", 0x3554, 0xf54f, "Dongle")],
        ..Default::default()
    };
    h.output.insert("dongle".into(), compx_frame(44));
    let mut a = compx::RedragonCompxAdapter { hid: h };
    let b = a.poll(PollContext {
        deadline_ms: 100,
        generation: 1,
    });
    assert_eq!(a.hid.output_calls, 1);
    assert_eq!(b.readings[0].level, BatteryLevel::Exact(44));
    let h = FakeHid {
        interfaces: vec![hid_i("dongle", 0x3554, 0xf54f, "Dongle")],
        ..Default::default()
    };
    let mut a = compx::RedragonCompxAdapter { hid: h };
    let b = a.poll(PollContext {
        deadline_ms: 100,
        generation: 1,
    });
    assert_eq!(b.readings[0].presence, Presence::Disconnected);
    assert_eq!(b.readings[0].level, BatteryLevel::Unavailable);
}
#[test]
fn xinput_adapter_labels_8bitdo_and_wired_without_fake_percent() {
    let h = FakeHid {
        interfaces: vec![hid_i("8b", 0x2dc8, 0x6001, "Usb")],
        ..Default::default()
    };
    let xi = FakeX([
        XInputBattery::Wired,
        XInputBattery::Disconnected,
        XInputBattery::Disconnected,
        XInputBattery::Disconnected,
    ]);
    let mut a = xinput::EightBitDoAdapter { hid: h, xinput: xi };
    let b = a.poll(PollContext {
        deadline_ms: 9,
        generation: 0,
    });
    assert_eq!(b.devices[0].default_name, "8BitDo Ultimate 2");
    assert_eq!(b.readings[0].level, BatteryLevel::Unavailable);
    assert_eq!(b.readings[0].charge, ChargeState::WiredUnknown);
}
fn put_crc(report: &mut [u8], prefix: u8, at: usize) {
    let mut c = !0u32;
    for b in std::iter::once(&prefix).chain(report[..at].iter()) {
        c ^= *b as u32;
        for _ in 0..8 {
            c = (c >> 1) ^ if c & 1 == 1 { 0xedb88320 } else { 0 }
        }
    }
    let c = !c;
    report[at..at + 4].copy_from_slice(&c.to_le_bytes());
}
#[test]
fn dualsense_bt_feature05_only_on_basic_input_once_per_connection() {
    let mut basic = vec![0; 64];
    basic[0] = 1;
    let mut feature = vec![0; 41];
    feature[0] = 5;
    feature[6] = 3;
    put_crc(&mut feature, 0xa3, 37);
    assert!(dualsense::decode_feature05(&feature).is_ok());
    let h = FakeHid {
        interfaces: vec![hid_i("bt", 0x054c, 0x0ce6, "Bluetooth")],
        input: BTreeMap::from([("bt".into(), basic)]),
        feature,
        ..Default::default()
    };
    let mut a = dualsense::DualSenseAdapter::new(h, true);
    for n in 0..3 {
        let b = a.poll(PollContext {
            deadline_ms: n,
            generation: n,
        });
        assert_eq!(a.hid.feature_calls, 1);
        assert_eq!(
            b.readings[0].level,
            BatteryLevel::Band {
                min: 30,
                max: 39,
                display: 35
            }
        );
    }
    assert_eq!(a.hid.feature_calls, 1);
}
#[test]
fn dualsense_feature05_disabled_never_queries_and_unavailable_nibbles_rejected() {
    let mut basic = vec![0; 64];
    basic[0] = 1;
    let h = FakeHid {
        interfaces: vec![hid_i("bt", 0x054c, 0x0df2, "Bluetooth")],
        input: BTreeMap::from([("bt".into(), basic)]),
        ..Default::default()
    };
    let mut a = dualsense::DualSenseAdapter::new(h, false);
    let b = a.poll(PollContext {
        deadline_ms: 1,
        generation: 1,
    });
    assert_eq!(a.hid.feature_calls, 0);
    assert_eq!(b.readings[0].level, BatteryLevel::Unavailable);
    for nib in 0x0a..=0x0f {
        let mut r = vec![0; 64];
        r[0] = 1;
        r[53] = nib;
        assert!(dualsense::decode_usb(&r).is_err());
    }
}
#[test]
fn probe_output_lists_only_sanitized_hid_metadata_and_xinput_slots() {
    let hid = FakeHid {
        interfaces: vec![hid_i("private-path-secret", 0x3554, 0xf54d, "Usb")],
        ..Default::default()
    };
    let mut h = hid;
    let mut x = FakeX::default();
    let (s, partial) = hardware_battery::adapters::probe::render(&mut h, &mut x, 250).unwrap();
    assert!(!partial);
    assert!(s.contains("3554:F54D"));
    assert!(s.contains("XInput slot 4"));
    assert!(!s.contains("private-path-secret"));
}

#[test]
fn icon_color_threshold_boundaries_and_ten_plus_are_stable() {
    use icon::{color_for, IconColor};
    assert_eq!(color_for(None, 20), IconColor::Gray);
    assert_eq!(color_for(Some(5), 5), IconColor::Red);
    assert_eq!(color_for(Some(20), 20), IconColor::Red);
    assert_eq!(color_for(Some(21), 20), IconColor::Yellow);
    assert_eq!(color_for(Some(50), 20), IconColor::Yellow);
    assert_eq!(color_for(Some(51), 20), IconColor::Green);
    for count in [0, 1, 2, 3, 10, 99] {
        let a = icon::render(16, count, IconColor::Green, false);
        assert_eq!(a.rgba.len(), 16 * 16 * 4);
        assert!(a.rgba.iter().any(|x| *x != 0));
    }
}

#[test]
fn notification_utf16_truncation_keeps_surrogate_pairs_and_caps_units() {
    let value = format!("{}🪫{}", "a".repeat(126), "z".repeat(10));
    let units = hardware_battery::adapters::notification_text::truncate_utf16(&value, 127);
    assert!(units.len() <= 127);
    assert!(!units.last().is_some_and(|u| (0xd800..=0xdbff).contains(u)));
    assert_eq!(String::from_utf16(&units).unwrap(), "a".repeat(126));
}

#[test]
fn config_store_roundtrip_and_corrupt_file_is_reported_without_overwrite() {
    let root = std::env::temp_dir().join(format!(
        "hb-test-{}-{}",
        std::process::id(),
        std::thread::current().name().unwrap_or("test")
    ));
    std::fs::create_dir_all(&root).unwrap();
    let path = root.join("config.toml");
    let mut store = hardware_battery::adapters::toml_store::TomlStore::new(&path);
    let mut cfg = AppConfig::default();
    cfg.device_aliases
        .insert("stable-id".into(), "Alias".into());
    cfg.dualsense_bt_feature05_enabled = false;
    store.save(&cfg).unwrap();
    assert_eq!(store.load().unwrap(), cfg);
    std::fs::write(&path, "broken = [\n").unwrap();
    assert!(store.load().is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "broken = [\n");
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn menu_actions_keep_the_approved_order_and_pt_br_text() {
    assert_eq!(
        hardware_battery::application::tray_model::MENU_ACTION_LABELS,
        [
            "Atualizar agora",
            "Configurações...",
            "Iniciar com o Windows",
            "Sair"
        ]
    );
}

#[test]
fn tray_severity_uses_band_edges_and_all_threshold_boundaries() {
    use hardware_battery::application::tray_model::TraySeverity as S;
    let mut cfg = AppConfig::default();
    let reading = |level| BatteryReading {
        id: "d".into(),
        presence: Presence::Connected,
        level,
        charge: ChargeState::OnBattery,
        observed_at_ms: 0,
    };
    for (threshold, level, want) in [
        (5, BatteryLevel::Exact(5), S::Red),
        (20, BatteryLevel::Exact(20), S::Red),
        (50, BatteryLevel::Exact(50), S::Red),
        (20, BatteryLevel::Exact(21), S::Yellow),
        (50, BatteryLevel::Exact(51), S::Green),
        (
            20,
            BatteryLevel::Band {
                min: 20,
                max: 29,
                display: 25,
            },
            S::Red,
        ),
        (
            20,
            BatteryLevel::Band {
                min: 21,
                max: 30,
                display: 25,
            },
            S::Yellow,
        ),
        (
            50,
            BatteryLevel::Band {
                min: 51,
                max: 60,
                display: 55,
            },
            S::Green,
        ),
        (20, BatteryLevel::Unavailable, S::Gray),
    ] {
        cfg.low_battery_percent = threshold;
        let m = tray_model::project(
            &[reading(level)],
            &[DeviceDescriptor {
                id: "d".into(),
                kind: DeviceKind::Mouse,
                default_name: "Mouse".into(),
                identity_confidence: IdentityConfidence::Stable,
                transport: Transport::Usb,
            }],
            &cfg,
            false,
        );
        assert_eq!(m.icon_severity, want);
    }
}
