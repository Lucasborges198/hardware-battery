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
