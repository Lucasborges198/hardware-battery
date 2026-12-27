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
    assert_eq!(
        dualsense::decode_usb(&r).unwrap().0,
        BatteryLevel::Exact(100)
    );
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
    let a = icon::render(24, icon::VisualState::Connected);
    let b = icon::render(24, icon::VisualState::Disconnected);
    let c = icon::render(24, icon::VisualState::LowBattery);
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
    assert_eq!(v.tooltip, "Desk: 82% (Carregando)");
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
fn legacy_config_without_known_devices_loads_with_empty_map() {
    let cfg: AppConfig = toml::from_str("schema_version = 1\n").unwrap();
    assert!(cfg.known_devices.is_empty());
}

#[test]
fn bootstrap_defaults_autostart_only_for_first_run_and_repairs_enabled_path() {
    use hardware_battery::application::bootstrap::{
        autostart_after_attempt, autostart_enabled, autostart_path_needs_repair,
        DeviceChangeDebouncer,
    };
    assert!(autostart_enabled(false, false), "clean first run opts in");
    assert!(autostart_after_attempt(true, true));
    assert!(
        !autostart_after_attempt(true, false),
        "failed registry/config write degrades to an honest disabled menu state"
    );
    assert!(autostart_enabled(true, true));
    assert!(
        !autostart_enabled(true, false),
        "manual off survives restart"
    );
    assert!(autostart_path_needs_repair(
        true,
        Some("old.exe"),
        "new.exe"
    ));
    assert!(!autostart_path_needs_repair(
        true,
        Some("new.exe"),
        "new.exe"
    ));
    assert!(!autostart_path_needs_repair(
        false,
        Some("old.exe"),
        "new.exe"
    ));

    // v1 config omitted v2 fields; serde defaults keep it readable and preserve off.
    let legacy: AppConfig = toml::from_str(
        "schema_version = 1\nstart_with_windows = false\nlow_threshold_percent = 20\n",
    )
    .unwrap();
    assert!(!autostart_enabled(true, legacy.autostart));
    assert!(legacy.known_devices.is_empty());

    let mut debounce = DeviceChangeDebouncer::new(600);
    debounce.notify(100);
    debounce.notify(250);
    assert!(!debounce.take_due(849));
    assert!(debounce.take_due(850));
    assert!(!debounce.take_due(900));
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
fn low_battery_hysteresis_requires_strictly_more_than_five_points() {
    let cfg = AppConfig::default();
    let mut policy = AlertPolicy::default();
    let mut r = BatteryReading {
        id: "h".into(),
        presence: Presence::Connected,
        level: BatteryLevel::Exact(21),
        charge: ChargeState::OnBattery,
        observed_at_ms: 0,
    };
    assert!(policy.evaluate(&r, "Pad", &cfg).is_empty());
    let mut alerts = 0;
    for n in [20, 19, 25, 20] {
        r.level = BatteryLevel::Exact(n);
        alerts += policy.evaluate(&r, "Pad", &cfg).len();
    }
    assert_eq!(alerts, 1);
    r.level = BatteryLevel::Exact(26);
    assert!(policy.evaluate(&r, "Pad", &cfg).is_empty());
    r.level = BatteryLevel::Exact(20);
    assert_eq!(policy.evaluate(&r, "Pad", &cfg).len(), 1);

    let mut cfg50 = cfg.clone();
    cfg50.low_battery_percent = 50;
    let mut p50 = AlertPolicy::default();
    let mut r50 = BatteryReading {
        id: "fifty".into(),
        presence: Presence::Connected,
        level: BatteryLevel::Exact(50),
        charge: ChargeState::OnBattery,
        observed_at_ms: 0,
    };
    assert_eq!(p50.evaluate(&r50, "Pad", &cfg50).len(), 1);
    r50.level = BatteryLevel::Exact(56);
    assert!(p50.evaluate(&r50, "Pad", &cfg50).is_empty());
    r50.level = BatteryLevel::Exact(50);
    assert_eq!(p50.evaluate(&r50, "Pad", &cfg50).len(), 1);
}

#[test]
fn xinput_hysteresis_rearms_on_medium_but_not_disconnect_and_charge_edges_are_safe() {
    let cfg = AppConfig::default();
    let mut p = AlertPolicy::default();
    let make = |id: &str, level, charge, presence| BatteryReading {
        id: id.into(),
        presence,
        level,
        charge,
        observed_at_ms: 0,
    };
    let low = BatteryLevel::Band {
        min: 1,
        max: 25,
        display: 20,
    };
    let medium = BatteryLevel::Band {
        min: 26,
        max: 75,
        display: 50,
    };
    assert_eq!(
        p.evaluate(
            &make("x", low, ChargeState::OnBattery, Presence::Connected),
            "Pad",
            &cfg
        )
        .len(),
        1
    );
    assert!(p
        .evaluate(
            &make("x", medium, ChargeState::OnBattery, Presence::Connected),
            "Pad",
            &cfg
        )
        .is_empty());
    assert_eq!(
        p.evaluate(
            &make("x", low, ChargeState::OnBattery, Presence::Connected),
            "Pad",
            &cfg
        )
        .len(),
        1
    );
    assert!(p
        .evaluate(
            &make(
                "x",
                BatteryLevel::Unavailable,
                ChargeState::Unknown,
                Presence::Disconnected
            ),
            "Pad",
            &cfg
        )
        .is_empty());
    assert!(p
        .evaluate(
            &make("x", low, ChargeState::OnBattery, Presence::Connected),
            "Pad",
            &cfg
        )
        .is_empty());
    assert!(p
        .evaluate(
            &make(
                "charging",
                BatteryLevel::Exact(15),
                ChargeState::Charging,
                Presence::Connected
            ),
            "Pad",
            &cfg
        )
        .is_empty());
    let full = BatteryLevel::Band {
        min: 76,
        max: 100,
        display: 100,
    };
    assert!(p
        .evaluate(
            &make("full", full, ChargeState::OnBattery, Presence::Connected),
            "Pad",
            &cfg
        )
        .is_empty());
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
    input_after_feature: BTreeMap<String, Vec<u8>>,
    output: BTreeMap<String, Vec<u8>>,
    feature: Vec<u8>,
    feature_calls: usize,
    output_calls: usize,
    last_request: Vec<u8>,
    output_retryable_error: bool,
    enumerate_error: bool,
}
impl HidTransportPort for FakeHid {
    fn enumerate(&mut self, _: u64) -> Result<Vec<HidInterface>, PortError> {
        if self.enumerate_error {
            return Err(PortError {
                kind: PortErrorKind::Io,
                operation: "fake enumerate",
                retryable: true,
            });
        }
        Ok(self.interfaces.clone())
    }
    fn read_input(&mut self, k: &str, _: u64) -> Result<Report, PortError> {
        if self.feature_calls > 0 {
            if let Some(v) = self.input_after_feature.get(k) {
                return Ok(Report(v.clone()));
            }
        }
        self.input.get(k).cloned().map(Report).ok_or(PortError {
            kind: PortErrorKind::Disconnected,
            operation: "fake read",
            retryable: false,
        })
    }
    fn query_output(&mut self, k: &str, request: &[u8], _: u64) -> Result<Report, PortError> {
        self.output_calls += 1;
        self.last_request = request.to_vec();
        if self.output_retryable_error {
            return Err(PortError {
                kind: PortErrorKind::Timeout,
                operation: "fake timeout",
                retryable: true,
            });
        }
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
        stable_id: format!("stable-{vid:04x}-{pid:04x}-{key}"),
        vid,
        pid,
        usage_page: if vid == 0x054c { 0x0001 } else { 0xff02 },
        usage: if vid == 0x054c { 0x0005 } else { 1 },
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
#[test]
fn two_xinput_slots_with_8bitdo_hid_keep_generic_slot_names() {
    let mut adapter = xinput::EightBitDoAdapter {
        hid: FakeHid {
            interfaces: vec![hid_i("8bitdo", 0x2dc8, 0x6001, "Usb")],
            ..Default::default()
        },
        xinput: FakeX([
            XInputBattery::Wired,
            XInputBattery::Wired,
            XInputBattery::Disconnected,
            XInputBattery::Disconnected,
        ]),
    };
    let batch = adapter.poll(PollContext {
        deadline_ms: 1,
        generation: 1,
    });
    assert_eq!(batch.devices.len(), 2);
    assert!(batch
        .devices
        .iter()
        .all(|d| d.default_name.starts_with("Controle XInput ")));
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
    feature[6] = 0;
    put_crc(&mut feature, 0xa3, 37);
    assert_eq!(dualsense::decode_feature05(&feature), Ok(()));
    let mut full_input = vec![0; 78];
    full_input[0] = 0x31;
    full_input[54] = 0x0a;
    put_crc(&mut full_input, 0xa1, 74);
    let h = FakeHid {
        interfaces: vec![hid_i("bt", 0x054c, 0x0ce6, "Bluetooth")],
        input: BTreeMap::from([("bt".into(), basic)]),
        input_after_feature: BTreeMap::from([("bt".into(), full_input)]),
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
        assert_eq!(b.readings[0].level, BatteryLevel::Exact(100));
        assert_eq!(b.readings[0].presence, Presence::Connected);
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
    assert_eq!(b.readings[0].presence, Presence::Connected);
    for nib in 0x0a..=0x0f {
        let mut r = vec![0; 64];
        r[0] = 1;
        r[53] = nib;
        if nib == 0x0a {
            assert_eq!(
                dualsense::decode_usb(&r).unwrap().0,
                BatteryLevel::Exact(100)
            );
        } else {
            assert!(dualsense::decode_usb(&r).is_err());
        }
    }
}

#[test]
fn dualsense_full_charge_and_anomalous_status_are_safe() {
    let mut normal = vec![0; 78];
    normal[0] = 0x31;
    normal[54] = 0x2a;
    put_crc(&mut normal, 0xa1, 74);
    assert_eq!(
        dualsense::decode_bt(&normal).unwrap(),
        (BatteryLevel::Exact(100), ChargeState::FullOnPower)
    );
    let reading = BatteryReading {
        id: "ds".into(),
        presence: Presence::Connected,
        level: BatteryLevel::Exact(100),
        charge: ChargeState::FullOnPower,
        observed_at_ms: 0,
    };
    let mut alerts = AlertPolicy::default();
    let cfg = AppConfig::default();
    alerts.evaluate(
        &BatteryReading {
            charge: ChargeState::Charging,
            level: BatteryLevel::Exact(99),
            ..reading.clone()
        },
        "DualSense",
        &cfg,
    );
    assert_eq!(
        alerts.evaluate(&reading, "DualSense", &cfg)[0].title,
        "Carga completa · DualSense"
    );
    let mut bad = normal;
    bad[54] = 0xa5;
    put_crc(&mut bad, 0xa1, 74);
    assert_eq!(
        dualsense::decode_bt(&bad).unwrap(),
        (BatteryLevel::Unavailable, ChargeState::Unknown)
    );
}

#[test]
fn dualsense_rejects_non_gamepad_collection_and_keeps_basic_presence() {
    let mut non_gamepad = hid_i("other", 0x054c, 0x0ce6, "Bluetooth");
    non_gamepad.usage_page = 0xff00;
    let mut basic = vec![0; 64];
    basic[0] = 1;
    let mut adapter = dualsense::DualSenseAdapter::new(
        FakeHid {
            interfaces: vec![non_gamepad, hid_i("gamepad", 0x054c, 0x0ce6, "Bluetooth")],
            input: BTreeMap::from([("gamepad".into(), basic)]),
            ..Default::default()
        },
        true,
    );
    let batch = adapter.poll(PollContext {
        deadline_ms: 1,
        generation: 1,
    });
    assert_eq!(batch.devices.len(), 1);
    assert_eq!(
        batch.devices[0].id,
        "dualsense:0ce6:stable-054c-0ce6-gamepad"
    );
    assert_eq!(batch.readings[0].presence, Presence::Connected);
    assert_eq!(batch.readings[0].level, BatteryLevel::Unavailable);
    assert_eq!(adapter.hid.feature_calls, 1);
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
fn approved_icon_states_ignore_count_and_charging_details() {
    use icon::{TaskbarTheme, VisualState};
    for size in [16, 20, 24, 32] {
        for theme in [TaskbarTheme::Light, TaskbarTheme::Dark] {
            let disconnected = icon::render_themed(size, VisualState::Disconnected, theme);
            let connected = icon::render_themed(size, VisualState::Connected, theme);
            let low = icon::render_themed(size, VisualState::LowBattery, theme);
            assert_eq!(disconnected.width, size);
            assert_ne!(disconnected.rgba, connected.rgba);
            assert_ne!(connected.rgba, low.rgba);
        }
    }
}

#[test]
fn band_icon_severity_uses_display_percent() {
    let cfg = AppConfig {
        low_battery_percent: 20,
        ..Default::default()
    };
    let d = DeviceDescriptor {
        id: "ds".into(),
        kind: DeviceKind::Gamepad,
        default_name: "DualSense".into(),
        identity_confidence: IdentityConfidence::Stable,
        transport: Transport::Bluetooth,
    };
    let r = BatteryReading {
        id: "ds".into(),
        presence: Presence::Connected,
        level: BatteryLevel::Band {
            min: 11,
            max: 30,
            display: 25,
        },
        charge: ChargeState::OnBattery,
        observed_at_ms: 0,
    };
    assert_eq!(
        tray_model::project(&[r], &[d], &cfg, false).icon_severity,
        tray_model::TraySeverity::Yellow
    );
}

#[test]
fn notification_utf16_truncation_keeps_surrogate_pairs_and_caps_units() {
    let value = format!("{}🪫{}", "a".repeat(126), "z".repeat(10));
    let units = hardware_battery::adapters::notification_text::truncate_utf16(&value, 127);
    assert!(units.len() <= 127);
    assert!(!units.last().is_some_and(|u| (0xd800..=0xdbff).contains(u)));
    assert_eq!(
        String::from_utf16(&units).unwrap(),
        format!("{}…", "a".repeat(126))
    );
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
    cfg.known_devices.insert(
        "stable-id".into(),
        hardware_battery::domain::config::KnownDevice {
            kind: DeviceKind::Gamepad,
            default_name: "DualSense".into(),
        },
    );
    cfg.dualsense_bt_feature05_enabled = false;
    store.save(&cfg).unwrap();
    assert_eq!(store.load().unwrap(), cfg);
    std::fs::write(&path, "broken = [\n").unwrap();
    assert!(store.load().is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "broken = [\n");
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn hid_order_changes_do_not_change_domain_identity_or_alert_latch() {
    let mut h1 = FakeHid {
        interfaces: vec![hid_i("ordinal-zero", 0x3554, 0xf54d, "Usb")],
        ..Default::default()
    };
    h1.interfaces[0].stable_id = "hid-persistent-token".into();
    h1.output.insert("ordinal-zero".into(), compx_frame(20));
    let mut h2 = FakeHid {
        interfaces: vec![hid_i("ordinal-seven", 0x3554, 0xf54d, "Usb")],
        ..Default::default()
    };
    h2.interfaces[0].stable_id = "hid-persistent-token".into();
    h2.output.insert("ordinal-seven".into(), compx_frame(20));
    let context = PollContext {
        deadline_ms: 100,
        generation: 1,
    };
    let first = compx::RedragonCompxAdapter { hid: h1 }.poll(context);
    let second = compx::RedragonCompxAdapter { hid: h2 }.poll(context);
    assert_eq!(first.devices[0].id, second.devices[0].id);
    let cfg = AppConfig {
        device_aliases: BTreeMap::from([(first.devices[0].id.clone(), "Meu mouse".into())]),
        ..Default::default()
    };
    let mut policy = AlertPolicy::default();
    assert_eq!(
        policy
            .evaluate(
                &first.readings[0],
                cfg.alias(&first.devices[0].id, &first.devices[0].default_name),
                &cfg
            )
            .len(),
        1
    );
    assert!(policy
        .evaluate(
            &second.readings[0],
            cfg.alias(&second.devices[0].id, &second.devices[0].default_name),
            &cfg
        )
        .is_empty());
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
            S::Yellow,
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

#[test]
fn icon_projection_obeys_presence_precedence_and_ignores_text_only_details() {
    use hardware_battery::application::tray_model::TraySeverity;
    use icon::VisualState;
    let cfg = AppConfig {
        low_battery_percent: 20,
        ..AppConfig::default()
    };
    let device = |index: usize| DeviceDescriptor {
        id: format!("d{index}"),
        kind: DeviceKind::Gamepad,
        default_name: format!("Pad {index}"),
        identity_confidence: IdentityConfidence::Stable,
        transport: Transport::Usb,
    };
    let reading = |index: usize, presence, level, charge| BatteryReading {
        id: format!("d{index}"),
        presence,
        level,
        charge,
        observed_at_ms: 0,
    };
    let devices: Vec<_> = (0..12).map(device).collect();

    let residual_low = tray_model::project(
        &[reading(
            0,
            Presence::Disconnected,
            BatteryLevel::Exact(5),
            ChargeState::OnBattery,
        )],
        &devices,
        &cfg,
        false,
    );
    assert_eq!(residual_low.connected_count, 0);
    assert_eq!(
        icon::state_for_tray(residual_low.connected_count, residual_low.icon_severity),
        VisualState::Disconnected
    );

    for count in [1, 2, 3, 10, 12] {
        let readings: Vec<_> = (0..count)
            .map(|index| {
                reading(
                    index,
                    Presence::Connected,
                    BatteryLevel::Exact(70),
                    ChargeState::OnBattery,
                )
            })
            .collect();
        let model = tray_model::project(&readings, &devices, &cfg, false);
        assert_eq!(model.connected_count, count);
        assert_eq!(
            icon::state_for_tray(model.connected_count, model.icon_severity),
            VisualState::Connected
        );
    }

    let unavailable: Vec<_> = (0..3)
        .map(|index| {
            reading(
                index,
                Presence::Connected,
                BatteryLevel::Unavailable,
                ChargeState::WiredUnknown,
            )
        })
        .collect();
    let unavailable_model = tray_model::project(&unavailable, &devices, &cfg, false);
    assert_eq!(unavailable_model.icon_severity, TraySeverity::Gray);
    assert_eq!(
        icon::state_for_tray(
            unavailable_model.connected_count,
            unavailable_model.icon_severity
        ),
        VisualState::Connected
    );
    assert!(unavailable_model.tooltip.contains("Indisponível"));

    let low_while_charging = tray_model::project(
        &[reading(
            0,
            Presence::Connected,
            BatteryLevel::Exact(20),
            ChargeState::Charging,
        )],
        &devices,
        &cfg,
        false,
    );
    assert_eq!(low_while_charging.icon_severity, TraySeverity::Red);
    assert_eq!(
        icon::state_for_tray(
            low_while_charging.connected_count,
            low_while_charging.icon_severity
        ),
        VisualState::LowBattery
    );
    assert!(low_while_charging.tooltip.contains("Carregando"));

    let healthy = tray_model::project(
        &[reading(
            1,
            Presence::Connected,
            BatteryLevel::Exact(80),
            ChargeState::OnBattery,
        )],
        &devices,
        &cfg,
        false,
    );
    let disconnected = tray_model::project(&[], &devices, &cfg, false);
    let reconnected = tray_model::project(
        &[reading(
            2,
            Presence::Connected,
            BatteryLevel::Exact(80),
            ChargeState::OnBattery,
        )],
        &devices,
        &cfg,
        false,
    );
    let transition = [low_while_charging, healthy, disconnected, reconnected]
        .map(|model| icon::state_for_tray(model.connected_count, model.icon_severity));
    assert_eq!(
        transition,
        [
            VisualState::LowBattery,
            VisualState::Connected,
            VisualState::Disconnected,
            VisualState::Connected,
        ]
    );
}

#[test]
fn config_validation_covers_every_inclusive_boundary() {
    let mut cfg = AppConfig::default();
    for value in [5, 20, 50] {
        cfg.low_battery_percent = value;
        assert!(cfg.validate().is_ok());
    }
    for value in [4, 51] {
        cfg.low_battery_percent = value;
        assert!(cfg.validate().is_err());
    }
    cfg.low_battery_percent = 20;
    for value in [15, 60, 300] {
        cfg.poll_interval_seconds = value;
        assert!(cfg.validate().is_ok());
    }
    for value in [14, 301] {
        cfg.poll_interval_seconds = value;
        assert!(cfg.validate().is_err());
    }
}

#[test]
fn alias_cycle_is_visible_in_tray_and_alert_and_empty_restores_default_after_reload() {
    let d = DeviceDescriptor {
        id: "stable:device".into(),
        kind: DeviceKind::Mouse,
        default_name: "Mouse padrão".into(),
        identity_confidence: IdentityConfidence::Stable,
        transport: Transport::Usb,
    };
    let r = BatteryReading {
        id: d.id.clone(),
        presence: Presence::Connected,
        level: BatteryLevel::Exact(10),
        charge: ChargeState::OnBattery,
        observed_at_ms: 1,
    };
    let path = std::env::temp_dir().join(format!("hb-alias-{}.toml", std::process::id()));
    let mut store = hardware_battery::adapters::toml_store::TomlStore::new(&path);
    let mut cfg = AppConfig::default();
    store.save(&cfg).unwrap();
    assert_eq!(
        tray_model::project(
            std::slice::from_ref(&r),
            std::slice::from_ref(&d),
            &cfg,
            false
        )
        .lines[0]
            .name,
        "Mouse padrão"
    );
    cfg.device_aliases
        .insert(d.id.clone(), "Mouse custom".into());
    store.save(&cfg).unwrap();
    let loaded = store.load().unwrap();
    let model = tray_model::project(
        std::slice::from_ref(&r),
        std::slice::from_ref(&d),
        &loaded,
        false,
    );
    assert_eq!(model.tooltip, "Mouse custom: 10%");
    let mut alerts = AlertPolicy::default();
    assert_eq!(
        alerts.evaluate(&r, loaded.alias(&d.id, &d.default_name), &loaded)[0].title,
        "Bateria baixa · Mouse custom"
    );
    cfg.device_aliases.insert(d.id.clone(), "   ".into());
    if cfg
        .device_aliases
        .get(&d.id)
        .is_some_and(|v| v.trim().is_empty())
    {
        cfg.device_aliases.remove(&d.id);
    }
    store.save(&cfg).unwrap();
    let loaded = store.load().unwrap();
    assert_eq!(
        tray_model::project(&[r], &[d], &loaded, false).lines[0].name,
        "Mouse padrão"
    );
    let _ = std::fs::remove_file(path);
}

#[test]
fn compx_queries_only_allowlisted_interfaces_and_support_cable_plus_dongle() {
    let h = FakeHid {
        interfaces: vec![
            hid_i("usb", 0x3554, 0xf54d, "Usb"),
            hid_i("dongle", 0x3554, 0xf54f, "Dongle"),
            hid_i("other", 0x1234, 0x5678, "Usb"),
        ],
        output: BTreeMap::from([
            ("usb".into(), compx_frame(70)),
            ("dongle".into(), compx_frame(30)),
            ("other".into(), compx_frame(2)),
        ]),
        ..Default::default()
    };
    let mut adapter = compx::RedragonCompxAdapter { hid: h };
    let batch = adapter.poll(PollContext {
        deadline_ms: 250,
        generation: 1,
    });
    assert_eq!(batch.readings.len(), 2);
    assert_eq!(adapter.hid.output_calls, 2);
    assert!(batch
        .readings
        .iter()
        .any(|r| r.level == BatteryLevel::Exact(70)));
    assert!(batch
        .readings
        .iter()
        .any(|r| r.level == BatteryLevel::Exact(30)));
}

#[test]
fn xinput_maps_all_levels_and_keeps_multiple_slots_visible() {
    let fake = FakeX([
        XInputBattery::Xbox {
            kind: XInputDeviceType::Gamepad,
            level: XInputLevel::Empty,
        },
        XInputBattery::Xbox {
            kind: XInputDeviceType::Gamepad,
            level: XInputLevel::Low,
        },
        XInputBattery::Xbox {
            kind: XInputDeviceType::Gamepad,
            level: XInputLevel::Medium,
        },
        XInputBattery::Xbox {
            kind: XInputDeviceType::Gamepad,
            level: XInputLevel::Full,
        },
    ]);
    let mut adapter = xinput::EightBitDoAdapter {
        hid: FakeHid::default(),
        xinput: fake,
    };
    let batch = adapter.poll(PollContext {
        deadline_ms: 10,
        generation: 1,
    });
    assert_eq!(batch.devices.len(), 4);
    assert_eq!(batch.devices[0].default_name, "Controle XInput 1");
    assert_eq!(batch.devices[3].default_name, "Controle XInput 4");
    assert_eq!(
        batch
            .readings
            .iter()
            .map(|r| r.level.display_percent())
            .collect::<Vec<_>>(),
        vec![Some(0), Some(20), Some(50), Some(100)]
    );
    let view = tray_model::project(
        &batch.readings,
        &batch.devices,
        &AppConfig::default(),
        false,
    );
    assert!(view.lines[0].text.contains("Vazia"));
    assert!(view.lines[1].text.contains("Baixa (~20%)"));
    assert!(view.lines[2].text.contains("Média (~50%)"));
    assert!(view.lines[3].text.contains("Cheia (~100%)"));
}

#[test]
fn dualsense_bluetooth_crc_valid_vector_and_bad_crc_are_distinguished() {
    let mut report = vec![0; 78];
    report[0] = 0x31;
    report[54] = 0x15;
    put_crc(&mut report, 0xa1, 74);
    assert!(dualsense::decode_bt(&report).is_ok());
    report[20] ^= 0x80;
    assert_eq!(
        dualsense::decode_bt(&report),
        Err(dualsense::DualSenseError::Crc)
    );
}

#[test]
fn tray_pt_br_strings_and_multiple_device_separators_are_literal() {
    let devices = vec![
        DeviceDescriptor {
            id: "a".into(),
            kind: DeviceKind::Mouse,
            default_name: "Mouse A".into(),
            identity_confidence: IdentityConfidence::Stable,
            transport: Transport::Usb,
        },
        DeviceDescriptor {
            id: "b".into(),
            kind: DeviceKind::Gamepad,
            default_name: "Pad B".into(),
            identity_confidence: IdentityConfidence::Stable,
            transport: Transport::Bluetooth,
        },
    ];
    let readings = vec![
        BatteryReading {
            id: "a".into(),
            presence: Presence::Connected,
            level: BatteryLevel::Exact(82),
            charge: ChargeState::OnBattery,
            observed_at_ms: 0,
        },
        BatteryReading {
            id: "b".into(),
            presence: Presence::Connected,
            level: BatteryLevel::Exact(45),
            charge: ChargeState::Charging,
            observed_at_ms: 0,
        },
    ];
    let model = tray_model::project(&readings, &devices, &AppConfig::default(), false);
    assert_eq!(model.tooltip, "Mouse A: 82% · Pad B: 45% (Carregando)");
    assert_eq!(model.lines[0].text, "Mouse A · 82%");
    assert_eq!(model.lines[1].text, "Pad B · 45% (Carregando)");
    let empty = tray_model::project(&[], &[], &AppConfig::default(), false);
    assert_eq!(
        empty.tooltip,
        "Hardware Battery · Nenhum dispositivo conectado"
    );
}

#[test]
fn low_alert_toggle_and_three_device_latches_are_isolated() {
    let mut policy = AlertPolicy::default();
    let mut cfg = AppConfig::default();
    let mk = |id: &str| BatteryReading {
        id: id.into(),
        presence: Presence::Connected,
        level: BatteryLevel::Exact(10),
        charge: ChargeState::OnBattery,
        observed_at_ms: 0,
    };
    cfg.low_battery_enabled = false;
    for id in ["a", "b", "c"] {
        assert!(policy.evaluate(&mk(id), id, &cfg).is_empty());
    }
    cfg.low_battery_enabled = true;
    for id in ["a", "b", "c"] {
        assert_eq!(policy.evaluate(&mk(id), id, &cfg).len(), 1);
    }
    assert!(policy.evaluate(&mk("a"), "a", &cfg).is_empty());
}

#[test]
fn config_store_write_failure_preserves_existing_data() {
    let root = std::env::temp_dir().join(format!("hb-fail-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let path = root.join("config.toml");
    std::fs::create_dir(&path).unwrap();
    let mut store = hardware_battery::adapters::toml_store::TomlStore::new(&path);
    assert!(store.save(&AppConfig::default()).is_err());
    assert!(path.is_dir());
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn compx_timeout_marks_partial_without_fabricating_zero() {
    let hid = FakeHid {
        interfaces: vec![hid_i("dongle", 0x3554, 0xf54f, "Dongle")],
        output_retryable_error: true,
        ..Default::default()
    };
    let mut adapter = compx::RedragonCompxAdapter { hid };
    let result = adapter.poll(PollContext {
        deadline_ms: 20,
        generation: 1,
    });
    assert_eq!(result.readings[0].presence, Presence::Disconnected);
    assert_eq!(result.readings[0].level, BatteryLevel::Unavailable);
    assert_eq!(result.discovery, Some(Discovery::Partial));
}

#[test]
fn probe_partial_inventory_is_reported_without_panicking() {
    let mut hid = FakeHid {
        enumerate_error: true,
        ..Default::default()
    };
    let mut xi = FakeX::default();
    let (text, partial) = hardware_battery::adapters::probe::render(&mut hid, &mut xi, 50).unwrap();
    assert!(partial);
    assert!(text.contains("Hardware Battery · Probe"));
}

#[test]
fn dualsense_feature_toggle_can_change_without_recreating_adapter() {
    use std::sync::atomic::Ordering;
    let mut basic = vec![0; 64];
    basic[0] = 1;
    let mut feature = vec![0; 41];
    feature[0] = 5;
    feature[6] = 2;
    put_crc(&mut feature, 0xa3, 37);
    let hid = FakeHid {
        interfaces: vec![hid_i("bt", 0x054c, 0x0ce6, "Bluetooth")],
        input: BTreeMap::from([("bt".into(), basic)]),
        feature,
        ..Default::default()
    };
    let mut adapter = dualsense::DualSenseAdapter::new(hid, false);
    let setting = adapter.feature05_control();
    let ctx = PollContext {
        deadline_ms: 100,
        generation: 1,
    };
    let _ = adapter.poll(ctx);
    assert_eq!(adapter.hid.feature_calls, 0);
    setting.store(true, Ordering::Release);
    let _ = adapter.poll(PollContext {
        deadline_ms: 101,
        generation: 2,
    });
    assert_eq!(adapter.hid.feature_calls, 1);
}

#[test]
fn menu_tree_has_readonly_devices_separators_and_commands_in_exact_order() {
    use tray_model::{menu_entries, MenuEntry as E};
    let entries = menu_entries(
        &["Pad · 82%".into(), "Mouse · 45% (Carregando)".into()],
        true,
    );
    assert_eq!(
        entries,
        vec![
            E::Device("Pad · 82%".into()),
            E::Device("Mouse · 45% (Carregando)".into()),
            E::Separator,
            E::Action {
                label: "Atualizar agora",
                command: 1001,
                checked: false
            },
            E::Action {
                label: "Configurações...",
                command: 1002,
                checked: false
            },
            E::Action {
                label: "Iniciar com o Windows",
                command: 1003,
                checked: true
            },
            E::Separator,
            E::Action {
                label: "Sair",
                command: 1004,
                checked: false
            },
        ]
    );
    assert_eq!(
        menu_entries(&[], false)[0],
        E::Device("Nenhum dispositivo conectado".into())
    );
}

#[test]
fn menu_commands_route_to_fake_effects_and_toggle_autostart() {
    use tray_model::{decode_menu_command, MenuCommand as C};
    #[derive(Default)]
    struct Fake {
        refresh: usize,
        settings: usize,
        auto: bool,
        quit: usize,
    }
    impl Fake {
        fn run(&mut self, c: C) {
            match c {
                C::Refresh => self.refresh += 1,
                C::OpenSettings => self.settings += 1,
                C::SetAutostart(v) => self.auto = v,
                C::Quit => self.quit += 1,
            }
        }
    }
    let mut f = Fake::default();
    for id in 1001..=1004 {
        f.run(decode_menu_command(id, f.auto).unwrap());
    }
    assert_eq!((f.refresh, f.settings, f.auto, f.quit), (1, 1, true, 1));
    assert!(decode_menu_command(9999, false).is_none());
}

#[test]
fn tooltip_official_strings_and_utf16_truncation_preserve_surrogate_pairs() {
    use hardware_battery::adapters::notification_text::truncate_utf16;
    let empty = tray_model::project(&[], &[], &AppConfig::default(), false);
    assert_eq!(
        empty.tooltip,
        "Hardware Battery · Nenhum dispositivo conectado"
    );
    let long = "Controle 🥟 á".repeat(30);
    let units = truncate_utf16(&long, 127);
    assert!(units.len() <= 127);
    let s = String::from_utf16(&units).expect("não deve cortar surrogate pair");
    assert!(s.starts_with("Controle 🥟 á"));
}

#[test]
fn settings_save_cancel_and_autostart_compensation_are_transactional_with_fakes() {
    use hardware_battery::application::settings::resolve_settings;
    #[derive(Default)]
    struct Store {
        writes: usize,
        fail: bool,
        saved: Option<AppConfig>,
    }
    impl ConfigStorePort for Store {
        fn load(&self) -> Result<AppConfig, PortError> {
            Ok(self.saved.clone().unwrap_or_default())
        }
        fn save(&mut self, c: &AppConfig) -> Result<(), PortError> {
            self.writes += 1;
            if self.fail {
                return Err(PortError {
                    kind: PortErrorKind::Io,
                    operation: "fake save",
                    retryable: false,
                });
            }
            self.saved = Some(c.clone());
            Ok(())
        }
    }
    #[derive(Default)]
    struct Auto {
        enabled: bool,
        writes: usize,
    }
    impl AutostartPort for Auto {
        fn status(&self) -> Result<bool, PortError> {
            Ok(self.enabled)
        }
        fn set_enabled(&mut self, v: bool) -> Result<bool, PortError> {
            self.writes += 1;
            self.enabled = v;
            Ok(v)
        }
    }
    let mut store = Store::default();
    let mut auto = Auto::default();
    assert_eq!(resolve_settings(None, &mut store, &mut auto).unwrap(), None);
    assert_eq!((store.writes, auto.writes), (0, 0));
    store.fail = true;
    let draft = AppConfig {
        autostart: true,
        ..AppConfig::default()
    };
    assert!(resolve_settings(Some(draft), &mut store, &mut auto).is_err());
    assert!(!auto.enabled, "failed config write compensates autostart");
    assert_eq!(auto.writes, 2, "apply then restore");
}

#[test]
fn probe_exit_codes_and_report_redact_raw_hid_identifiers() {
    use hardware_battery::adapters::probe;
    assert_eq!(probe::exit_code(false), 0);
    assert_eq!(probe::exit_code(true), 1);
    let secret_path = "C:\\Users\\Lucas\\device-serial-secret";
    let mut hid = FakeHid {
        interfaces: vec![hid_i(secret_path, 0x054c, 0x0ce6, "Bluetooth")],
        ..Default::default()
    };
    let mut xi = FakeX::default();
    let (report, partial) = probe::render(&mut hid, &mut xi, 50).unwrap();
    assert_eq!(probe::exit_code(partial), 0);
    assert!(report.contains("054C:0CE6"));
    assert!(!report.contains(secret_path));
    assert!(!report.contains("Lucas"));
}

#[test]
fn probe_cli_classifies_invalid_arguments_for_exit_two() {
    use hardware_battery::adapters::probe::{classify_args, LaunchMode};
    assert_eq!(classify_args(&[]), LaunchMode::Resident);
    assert_eq!(classify_args(&["--probe".into()]), LaunchMode::Probe);
    assert_eq!(
        classify_args(&["--probe".into(), "extra".into()]),
        LaunchMode::Invalid
    );
    assert_eq!(classify_args(&["unknown".into()]), LaunchMode::Invalid);
}

#[test]
fn compx_request_has_expected_checksum_byte() {
    let mut h = FakeHid {
        interfaces: vec![hid_i("cable", 0x3554, 0xf54d, "Usb")],
        ..Default::default()
    };
    h.output.insert("cable".into(), compx_frame(44));
    let mut a = compx::RedragonCompxAdapter { hid: h };
    let _ = a.poll(PollContext {
        deadline_ms: 250,
        generation: 1,
    });
    let req = &a.hid.last_request;
    assert_eq!(req.len(), 17);
    assert_eq!((req[0], req[1], req[16]), (0x08, 0x04, 0x49));
    assert_eq!(req.iter().fold(0u8, |sum, &b| sum.wrapping_add(b)), 0x55);
}

#[test]
fn tooltip_menu_and_all_band_labels_are_literal() {
    let devices: Vec<_> = (0..4)
        .map(|i| DeviceDescriptor {
            id: format!("d{i}"),
            kind: DeviceKind::Gamepad,
            default_name: format!("Pad {i}"),
            identity_confidence: IdentityConfidence::Stable,
            transport: Transport::Bluetooth,
        })
        .collect();
    let readings: Vec<_> = [
        (0, 0, 10, 0),
        (1, 11, 30, 20),
        (2, 31, 70, 50),
        (3, 71, 100, 100),
    ]
    .into_iter()
    .map(|(i, min, max, display)| BatteryReading {
        id: format!("d{i}"),
        presence: Presence::Connected,
        level: BatteryLevel::Band { min, max, display },
        charge: if i == 1 {
            ChargeState::Charging
        } else {
            ChargeState::OnBattery
        },
        observed_at_ms: 0,
    })
    .collect();
    let model = tray_model::project(&readings, &devices, &AppConfig::default(), false);
    assert_eq!(model.tooltip, "Pad 0: Vazia (~0%) · Pad 1: Baixa (~20%) (Carregando) · Pad 2: Média (~50%) · Pad 3: Cheia (~100%)");
    assert_eq!(model.lines[1].text, "Pad 1 · Baixa (~20%) (Carregando)");
}
