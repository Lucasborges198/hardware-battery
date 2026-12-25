use crate::domain::device::DeviceKind;
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct KnownDevice {
    pub kind: DeviceKind,
    pub default_name: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AppConfig {
    pub schema_version: u32,
    #[serde(rename = "low_alert_enabled")]
    pub low_battery_enabled: bool,
    #[serde(rename = "low_threshold_percent")]
    pub low_battery_percent: u8,
    #[serde(rename = "full_alert_enabled")]
    pub full_battery_enabled: bool,
    pub poll_interval_seconds: u16,
    #[serde(rename = "start_with_windows")]
    pub autostart: bool,
    pub device_aliases: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    pub known_devices: std::collections::BTreeMap<String, KnownDevice>,
    pub dualsense_bt_feature05_enabled: bool,
}
impl Default for AppConfig {
    fn default() -> Self {
        Self {
            schema_version: 1,
            low_battery_enabled: true,
            low_battery_percent: 20,
            full_battery_enabled: true,
            poll_interval_seconds: 60,
            autostart: false,
            device_aliases: Default::default(),
            known_devices: Default::default(),
            dualsense_bt_feature05_enabled: true,
        }
    }
}
impl AppConfig {
    pub fn validate(&self) -> Result<(), &'static str> {
        if !(5..=50).contains(&self.low_battery_percent) {
            return Err("low_battery_percent must be 5..=50");
        }
        if !(15..=300).contains(&self.poll_interval_seconds) {
            return Err("poll_interval_seconds must be 15..=300");
        }
        Ok(())
    }
    pub fn alias<'a>(&'a self, id: &str, default: &'a str) -> &'a str {
        self.device_aliases
            .get(id)
            .filter(|s| !s.trim().is_empty())
            .map(String::as_str)
            .unwrap_or(default)
    }
}
