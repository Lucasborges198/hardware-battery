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
    r[53] = 0x0a;
    assert_eq!(
        dualsense::decode_usb(&r).unwrap(),
        (BatteryLevel::Exact(100), ChargeState::OnBattery)
    );
    r[53] = 0x0b;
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
