#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum DeviceKind {
    Mouse,
    Gamepad,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transport {
    Usb,
    Dongle,
    Bluetooth,
    Unknown,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdentityConfidence {
    Stable,
    Ephemeral,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceDescriptor {
    pub id: String,
    pub kind: DeviceKind,
    pub default_name: String,
    pub identity_confidence: IdentityConfidence,
    pub transport: Transport,
}
