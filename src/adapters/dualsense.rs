use crate::domain::battery::{BatteryLevel, ChargeState};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DualSenseError {
    Length,
    ReportId,
    Crc,
    Level,
}
fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for b in bytes {
        crc ^= *b as u32;
        for _ in 0..8 {
            crc = (crc >> 1) ^ if crc & 1 == 1 { 0xedb88320 } else { 0 };
        }
    }
    !crc
}
pub fn decode_usb(report: &[u8]) -> Result<(BatteryLevel, ChargeState), DualSenseError> {
    if report.len() < 64 {
        return Err(DualSenseError::Length);
    }
    if report[0] != 1 {
        return Err(DualSenseError::ReportId);
    }
    decode_status(report[53])
}
pub fn decode_bt(report: &[u8]) -> Result<(BatteryLevel, ChargeState), DualSenseError> {
    if report.len() < 78 {
        return Err(DualSenseError::Length);
    }
    if report[0] != 0x31 {
        return Err(DualSenseError::ReportId);
    }
    let expected = u32::from_le_bytes(
        report[74..78]
            .try_into()
            .map_err(|_| DualSenseError::Length)?,
    );
    let mut data = Vec::with_capacity(75);
    data.push(0xa1);
    data.extend_from_slice(&report[..74]);
    if crc32(&data) != expected {
        return Err(DualSenseError::Crc);
    }
    decode_status(report[54])
}
pub fn decode_feature05(report: &[u8]) -> Result<(), DualSenseError> {
    if report.len() < 41 {
        return Err(DualSenseError::Length);
    }
    if report[0] != 5 {
        return Err(DualSenseError::ReportId);
    }
    let expected = u32::from_le_bytes(
        report[37..41]
            .try_into()
            .map_err(|_| DualSenseError::Length)?,
    );
    let mut data = Vec::with_capacity(38);
    data.push(0xa3);
    data.extend_from_slice(&report[..37]);
    if crc32(&data) != expected {
        return Err(DualSenseError::Crc);
    }
    Ok(())
}
fn decode_status(s: u8) -> Result<(BatteryLevel, ChargeState), DualSenseError> {
    let nib = s & 15;
    let high = s >> 4;
    let charge = match high {
        0 => ChargeState::OnBattery,
        1 => ChargeState::Charging,
        2 => ChargeState::FullOnPower,
        _ => return Ok((BatteryLevel::Unavailable, ChargeState::Unknown)),
    };
    let level = match nib {
        0..=9 => {
            let min = nib * 10;
            BatteryLevel::Band {
                min,
                max: (min + 9).min(100),
                display: min + 5,
            }
        }
        10 => BatteryLevel::Exact(100),
        _ => return Err(DualSenseError::Level),
    };
    Ok((level, charge))
}

pub struct DualSenseAdapter<T> {
    pub hid: T,
    pub feature05_enabled: std::sync::Arc<std::sync::atomic::AtomicBool>,
    feature05_tried: std::collections::HashSet<String>,
    feature05_ready: std::collections::HashSet<String>,
}
impl<T> DualSenseAdapter<T> {
    pub fn new(hid: T, feature05_enabled: bool) -> Self {
        Self {
            hid,
            feature05_enabled: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(
                feature05_enabled,
            )),
            feature05_tried: Default::default(),
            feature05_ready: Default::default(),
        }
    }
    pub fn feature05_control(&self) -> std::sync::Arc<std::sync::atomic::AtomicBool> {
        self.feature05_enabled.clone()
    }
}
#[allow(unknown_lints, clippy::possible_missing_else)]
impl<T: crate::ports::HidTransportPort> crate::ports::DeviceSourcePort for DualSenseAdapter<T> {
    fn poll(&mut self, ctx: crate::ports::PollContext) -> crate::ports::SourceBatch {
        use crate::{
            domain::{
                battery::{BatteryLevel, BatteryReading, ChargeState, Presence},
                device::{DeviceDescriptor, DeviceKind, IdentityConfidence, Transport},
            },
            ports::{Discovery, SourceBatch},
        };
        let interfaces = match self.hid.enumerate(ctx.deadline_ms) {
            Ok(v) => v,
            Err(_) => {
                return SourceBatch {
                    discovery: Some(Discovery::Partial),
                    ..Default::default()
                }
            }
        };
        let mut seen = std::collections::HashSet::new();
        let mut b = SourceBatch {
            discovery: Some(Discovery::Complete),
            ..Default::default()
        };
        for i in interfaces.into_iter().filter(|i| {
            i.vid == 0x054c
                && matches!(i.pid, 0x0ce6 | 0x0df2)
                && i.usage_page == 0x0001
                && i.usage == 0x0005
        }) {
            seen.insert(i.key.clone());
            let id = format!("dualsense:{:04x}:{}", i.pid, i.stable_id);
            let transport = match i.transport.as_str() {
                "Bluetooth" => Transport::Bluetooth,
                "Usb" => Transport::Usb,
                _ => Transport::Unknown,
            };
            b.devices.push(DeviceDescriptor {
                id: id.clone(),
                kind: DeviceKind::Gamepad,
                default_name: "DualSense".into(),
                identity_confidence: IdentityConfidence::Stable,
                transport,
            });
            let mut input = self.hid.read_input(&i.key, ctx.deadline_ms).ok();
            let basic_bt = transport == Transport::Bluetooth
                && input.as_ref().is_some_and(|r| r.0.first() == Some(&1));
            let mut decoded = input.and_then(|r| match transport {
                Transport::Bluetooth => {
                    if r.0.first() == Some(&0x31) {
                        decode_bt(&r.0).ok()
                    } else {
                        None
                    }
                }
                Transport::Usb => {
                    if r.0.first() == Some(&1) {
                        decode_usb(&r.0).ok()
                    } else {
                        None
                    }
                }
                _ => None,
            });
            if basic_bt
                && self
                    .feature05_enabled
                    .load(std::sync::atomic::Ordering::Acquire)
            {
                if !self.feature05_tried.contains(&i.key) {
                    self.feature05_tried.insert(i.key.clone());
                    if let Ok(r) = self.hid.get_feature(&i.key, 5, 41, ctx.deadline_ms) {
                        if decode_feature05(&r.0).is_ok() {
                            self.feature05_ready.insert(i.key.clone());
                        }
                    }
                }
                if self.feature05_ready.contains(&i.key) {
                    input = self.hid.read_input(&i.key, ctx.deadline_ms).ok();
                    decoded = input.and_then(|r| {
                        (r.0.first() == Some(&0x31))
                            .then(|| decode_bt(&r.0).ok())
                            .flatten()
                    });
                }
            }
            let (level, charge, presence) = match decoded {
                Some((l, c)) => (l, c, Presence::Connected),
                None => (
                    BatteryLevel::Unavailable,
                    ChargeState::Unknown,
                    Presence::Connected,
                ),
            };
            b.readings.push(BatteryReading {
                id,
                presence,
                level,
                charge,
                observed_at_ms: ctx.deadline_ms,
            });
        }
        self.feature05_tried.retain(|k| seen.contains(k));
        self.feature05_ready.retain(|k| seen.contains(k));
        b
    }
}
