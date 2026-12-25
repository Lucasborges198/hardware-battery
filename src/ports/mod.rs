use crate::{
    application::tray_model::TrayViewModel,
    domain::{battery::BatteryReading, config::AppConfig, device::DeviceDescriptor},
};
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PortErrorKind {
    Timeout,
    Disconnected,
    Unsupported,
    Ambiguous,
    InvalidFrame,
    Permission,
    Busy,
    Io,
    Cancelled,
}
#[derive(Clone, Debug)]
pub struct PortError {
    pub kind: PortErrorKind,
    pub operation: &'static str,
    pub retryable: bool,
}
#[derive(Clone, Copy, Debug)]
pub struct PollContext {
    pub deadline_ms: u64,
    pub generation: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Discovery {
    Complete,
    Partial,
}
#[derive(Clone, Debug, Default)]
pub struct SourceBatch {
    pub readings: Vec<BatteryReading>,
    pub devices: Vec<DeviceDescriptor>,
    pub discovery: Option<Discovery>,
}
pub trait DeviceSourcePort: Send {
    fn poll(&mut self, ctx: PollContext) -> SourceBatch;
}
#[derive(Clone, Debug)]
pub struct HidInterface {
    pub key: String,
    pub stable_id: String,
    pub vid: u16,
    pub pid: u16,
    pub usage_page: u16,
    pub usage: u16,
    pub input_len: usize,
    pub output_len: usize,
    pub feature_len: usize,
    pub transport: String,
}
#[derive(Clone, Debug)]
pub struct Report(pub Vec<u8>);
pub trait HidTransportPort: Send {
    fn enumerate(&mut self, deadline_ms: u64) -> Result<Vec<HidInterface>, PortError>;
    fn read_input(&mut self, key: &str, deadline_ms: u64) -> Result<Report, PortError>;
    fn query_output(
        &mut self,
        key: &str,
        request: &[u8],
        deadline_ms: u64,
    ) -> Result<Report, PortError>;
    fn get_feature(
        &mut self,
        key: &str,
        id: u8,
        len: usize,
        deadline_ms: u64,
    ) -> Result<Report, PortError>;
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum XInputDeviceType {
    Gamepad,
    Unknown,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum XInputLevel {
    Empty,
    Low,
    Medium,
    Full,
    Unknown,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum XInputBattery {
    Disconnected,
    Wired,
    Xbox {
        kind: XInputDeviceType,
        level: XInputLevel,
    },
}
pub trait XInputTransportPort: Send {
    fn battery(&mut self, slot: u8, deadline_ms: u64) -> Result<XInputBattery, PortError>;
}
pub trait TrayPort {
    fn render(&mut self, model: &TrayViewModel) -> Result<(), PortError>;
    fn remove(&mut self);
}
pub trait NotificationPort {
    fn submit(&mut self, msg: &crate::domain::alert::AlertMessage) -> Result<(), PortError>;
}
pub trait SettingsUiPort {
    fn open_or_focus(&mut self, model: &AppConfig);
    fn show_error(&mut self, error: &str);
    fn close(&mut self);
}
pub trait ConfigStorePort {
    fn load(&self) -> Result<AppConfig, PortError>;
    fn save(&mut self, cfg: &AppConfig) -> Result<(), PortError>;
}
pub trait AutostartPort {
    fn status(&self) -> Result<bool, PortError>;
    fn set_enabled(&mut self, enabled: bool) -> Result<bool, PortError>;
}
pub trait ClockPort {
    fn now_ms(&self) -> u64;
}
