use crate::{
    domain::battery::{BatteryLevel, ChargeState, Presence},
    ports::XInputBattery,
};
pub fn decode_slot(slot: u8, r: XInputBattery) -> (String, Presence, BatteryLevel, ChargeState) {
    let id = format!("xinput:slot:{slot}");
    match r {
        XInputBattery::Disconnected => (
            id,
            Presence::Disconnected,
            BatteryLevel::Unavailable,
            ChargeState::Unknown,
        ),
        XInputBattery::Wired => (
            id,
            Presence::Connected,
            BatteryLevel::Unavailable,
            ChargeState::WiredUnknown,
        ),
        XInputBattery::Xbox { kind, level } => {
            if kind != crate::ports::XInputDeviceType::Gamepad {
                return (
                    id,
                    Presence::Unknown,
                    BatteryLevel::Unavailable,
                    ChargeState::Unknown,
                );
            }
            let (min, max, display) = match level {
                crate::ports::XInputLevel::Empty => (0, 0, 0),
                crate::ports::XInputLevel::Low => (1, 25, 20),
                crate::ports::XInputLevel::Medium => (26, 75, 50),
                crate::ports::XInputLevel::Full => (76, 100, 100),
                crate::ports::XInputLevel::Unknown => {
                    return (
                        id,
                        Presence::Connected,
                        BatteryLevel::Unavailable,
                        ChargeState::Unknown,
                    )
                }
            };
            (
                id,
                Presence::Connected,
                BatteryLevel::Band { min, max, display },
                ChargeState::OnBattery,
            )
        }
    }
}
pub fn slot_default_name(slot: u8, known_8bitdo: bool) -> String {
    if known_8bitdo {
        "8BitDo Ultimate 2".into()
    } else {
        format!("Controle XInput {}", slot.saturating_add(1))
    }
}

pub struct EightBitDoAdapter<H, X> {
    pub hid: H,
    pub xinput: X,
}
impl<H: crate::ports::HidTransportPort, X: crate::ports::XInputTransportPort>
    crate::ports::DeviceSourcePort for EightBitDoAdapter<H, X>
{
    fn poll(&mut self, ctx: crate::ports::PollContext) -> crate::ports::SourceBatch {
        use crate::{
            domain::{
                battery::BatteryReading,
                device::{DeviceDescriptor, DeviceKind, IdentityConfidence, Transport},
            },
            ports::{Discovery, SourceBatch},
        };
        let known = self
            .hid
            .enumerate(ctx.deadline_ms)
            .map(|v| v.iter().any(|x| x.vid == 0x2dc8))
            .unwrap_or(false);
        let mut b = SourceBatch {
            discovery: Some(Discovery::Complete),
            ..Default::default()
        };
        let mut active = Vec::new();
        for slot in 0..4 {
            match self.xinput.battery(slot, ctx.deadline_ms) {
                Ok(crate::ports::XInputBattery::Disconnected) => {}
                Ok(raw) => active.push((slot, raw)),
                Err(_) => b.discovery = Some(Discovery::Partial),
            }
        }
        let use_8bitdo_name = known && active.len() == 1;
        for (slot, raw) in active {
            let (id, presence, level, charge) = decode_slot(slot, raw);
            if presence == crate::domain::battery::Presence::Disconnected {
                continue;
            }
            b.devices.push(DeviceDescriptor {
                id: id.clone(),
                kind: DeviceKind::Gamepad,
                default_name: slot_default_name(slot, use_8bitdo_name),
                identity_confidence: IdentityConfidence::Ephemeral,
                transport: Transport::Unknown,
            });
            b.readings.push(BatteryReading {
                id,
                presence,
                level,
                charge,
                observed_at_ms: ctx.deadline_ms,
            });
        }
        b
    }
}
