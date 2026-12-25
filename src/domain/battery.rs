#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BatteryLevel {
    Exact(u8),
    Band { min: u8, max: u8, display: u8 },
    Unavailable,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChargeState {
    OnBattery,
    Charging,
    FullOnPower,
    WiredUnknown,
    Unknown,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presence {
    Connected,
    Disconnected,
    Unknown,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BatteryReading {
    pub id: String,
    pub presence: Presence,
    pub level: BatteryLevel,
    pub charge: ChargeState,
    pub observed_at_ms: u64,
}
impl BatteryLevel {
    pub fn display_percent(self) -> Option<u8> {
        match self {
            Self::Exact(n) => Some(n),
            Self::Band { display, .. } => Some(display),
            Self::Unavailable => None,
        }
    }
}
