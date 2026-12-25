use crate::domain::battery::{BatteryLevel, ChargeState};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompXError {
    Length,
    ReportId,
    Opcode,
    Checksum,
    Value,
}
pub fn decode(report: &[u8]) -> Result<(BatteryLevel, ChargeState), CompXError> {
    if report.len() != 17 {
        return Err(CompXError::Length);
    }
    if report[0] != 8 {
        return Err(CompXError::ReportId);
    }
    if report[1] != 4 {
        return Err(CompXError::Opcode);
    }
    let sum = report.iter().fold(0u8, |a, b| a.wrapping_add(*b));
    if sum != 0x55 {
        return Err(CompXError::Checksum);
    }
    let p = report[6];
    if p > 100 {
        return Err(CompXError::Value);
    }
    let charge = match report[7] {
        0 => ChargeState::OnBattery,
        1 => ChargeState::Charging,
        _ => ChargeState::Unknown,
    };
    Ok((BatteryLevel::Exact(p), charge))
}

pub struct RedragonCompxAdapter<T> {
    pub hid: T,
}
impl<T: crate::ports::HidTransportPort> crate::ports::DeviceSourcePort for RedragonCompxAdapter<T> {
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
        let mut batch = SourceBatch {
            discovery: Some(Discovery::Complete),
            ..Default::default()
        };
        for i in interfaces.into_iter().filter(|i| {
            i.vid == 0x3554
                && matches!(i.pid, 0xf54d | 0xf54f)
                && (i.usage_page == 0xff02 || i.usage_page == 0xff03)
        }) {
            let id = format!("compx:{:04x}:{:04x}:{}", i.vid, i.pid, i.stable_id);
            let transport = if i.pid == 0xf54d {
                Transport::Usb
            } else {
                Transport::Dongle
            };
            batch.devices.push(DeviceDescriptor {
                id: id.clone(),
                kind: DeviceKind::Mouse,
                default_name: "Redragon M916-PRO-1K".into(),
                identity_confidence: IdentityConfidence::Stable,
                transport,
            });
            let mut request = [0u8; 17];
            request[0] = 0x08;
            request[1] = 0x04;
            request[16] = 0x55u8.wrapping_sub(
                request[..16]
                    .iter()
                    .fold(0u8, |sum, b| sum.wrapping_add(*b)),
            );
            match self
                .hid
                .query_output(&i.key, &request, ctx.deadline_ms)
                .and_then(|r| {
                    decode(&r.0).map_err(|_| crate::ports::PortError {
                        kind: crate::ports::PortErrorKind::InvalidFrame,
                        operation: "CompX decode",
                        retryable: false,
                    })
                }) {
                Ok((level, charge)) => batch.readings.push(BatteryReading {
                    id,
                    presence: Presence::Connected,
                    level,
                    charge,
                    observed_at_ms: ctx.deadline_ms,
                }),
                Err(e) => {
                    batch.readings.push(BatteryReading {
                        id,
                        presence: if i.pid == 0xf54f {
                            Presence::Disconnected
                        } else {
                            Presence::Unknown
                        },
                        level: BatteryLevel::Unavailable,
                        charge: ChargeState::Unknown,
                        observed_at_ms: ctx.deadline_ms,
                    });
                    if e.retryable {
                        batch.discovery = Some(Discovery::Partial)
                    }
                }
            }
        }
        batch
    }
}
