use crate::ports::{
    PortError, PortErrorKind, XInputBattery, XInputDeviceType, XInputLevel, XInputTransportPort,
};
use windows_sys::Win32::Foundation::ERROR_DEVICE_NOT_CONNECTED;
use windows_sys::Win32::UI::Input::XboxController::{
    XInputGetBatteryInformation, BATTERY_DEVTYPE_GAMEPAD, BATTERY_LEVEL_EMPTY, BATTERY_LEVEL_FULL,
    BATTERY_LEVEL_LOW, BATTERY_LEVEL_MEDIUM, BATTERY_TYPE_ALKALINE, BATTERY_TYPE_DISCONNECTED,
    BATTERY_TYPE_NIMH, BATTERY_TYPE_UNKNOWN, BATTERY_TYPE_WIRED, XINPUT_BATTERY_INFORMATION,
};
pub struct WindowsXInputTransport;
impl XInputTransportPort for WindowsXInputTransport {
    fn battery(&mut self, slot: u8, _deadline_ms: u64) -> Result<XInputBattery, PortError> {
        if slot > 3 {
            return Err(PortError {
                kind: PortErrorKind::InvalidFrame,
                operation: "XInput slot",
                retryable: false,
            });
        }
        let mut info = XINPUT_BATTERY_INFORMATION::default();
        let result = unsafe {
            XInputGetBatteryInformation(u32::from(slot), BATTERY_DEVTYPE_GAMEPAD, &mut info)
        };
        if result == ERROR_DEVICE_NOT_CONNECTED {
            return Ok(XInputBattery::Disconnected);
        }
        if result != 0 {
            return Err(PortError {
                kind: PortErrorKind::Io,
                operation: "XInputGetBatteryInformation",
                retryable: true,
            });
        }
        let value = match info.BatteryType {
            BATTERY_TYPE_WIRED => XInputBattery::Wired,
            BATTERY_TYPE_DISCONNECTED => XInputBattery::Disconnected,
            BATTERY_TYPE_ALKALINE | BATTERY_TYPE_NIMH => XInputBattery::Xbox {
                kind: XInputDeviceType::Gamepad,
                level: match info.BatteryLevel {
                    BATTERY_LEVEL_EMPTY => XInputLevel::Empty,
                    BATTERY_LEVEL_LOW => XInputLevel::Low,
                    BATTERY_LEVEL_MEDIUM => XInputLevel::Medium,
                    BATTERY_LEVEL_FULL => XInputLevel::Full,
                    _ => XInputLevel::Unknown,
                },
            },
            BATTERY_TYPE_UNKNOWN => XInputBattery::Xbox {
                kind: XInputDeviceType::Gamepad,
                level: XInputLevel::Unknown,
            },
            _ => XInputBattery::Xbox {
                kind: XInputDeviceType::Unknown,
                level: XInputLevel::Unknown,
            },
        };
        Ok(value)
    }
}
