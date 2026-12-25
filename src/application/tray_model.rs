#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TraySeverity {
    Gray,
    Green,
    Yellow,
    Red,
}
pub const MENU_ACTION_LABELS: [&str; 4] = [
    "Atualizar agora",
    "Configurações...",
    "Iniciar com o Windows",
    "Sair",
];
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuEntry {
    Device(String),
    Separator,
    Action {
        label: &'static str,
        command: u32,
        checked: bool,
    },
}
pub const MENU_COMMANDS: [u32; 4] = [1001, 1002, 1003, 1004];
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuCommand {
    Refresh,
    OpenSettings,
    SetAutostart(bool),
    Quit,
}
pub fn decode_menu_command(command: u32, autostart: bool) -> Option<MenuCommand> {
    Some(match command {
        1001 => MenuCommand::Refresh,
        1002 => MenuCommand::OpenSettings,
        1003 => MenuCommand::SetAutostart(!autostart),
        1004 => MenuCommand::Quit,
        _ => return None,
    })
}
pub fn menu_entries(devices: &[String], autostart: bool) -> Vec<MenuEntry> {
    let mut entries = if devices.is_empty() {
        vec![MenuEntry::Device("Nenhum dispositivo conectado".into())]
    } else {
        devices.iter().cloned().map(MenuEntry::Device).collect()
    };
    entries.push(MenuEntry::Separator);
    entries.push(MenuEntry::Action {
        label: MENU_ACTION_LABELS[0],
        command: MENU_COMMANDS[0],
        checked: false,
    });
    entries.push(MenuEntry::Action {
        label: MENU_ACTION_LABELS[1],
        command: MENU_COMMANDS[1],
        checked: false,
    });
    entries.push(MenuEntry::Action {
        label: MENU_ACTION_LABELS[2],
        command: MENU_COMMANDS[2],
        checked: autostart,
    });
    entries.push(MenuEntry::Separator);
    entries.push(MenuEntry::Action {
        label: MENU_ACTION_LABELS[3],
        command: MENU_COMMANDS[3],
        checked: false,
    });
    entries
}
use crate::domain::{
    battery::{BatteryLevel, BatteryReading, ChargeState, Presence},
    config::AppConfig,
    device::DeviceDescriptor,
};
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrayLine {
    pub id: String,
    pub name: String,
    pub text: String,
    pub connected: bool,
    pub percent: Option<u8>,
    pub charging: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrayViewModel {
    pub connected_count: usize,
    pub icon_percent: Option<u8>,
    pub low_threshold_percent: u8,
    pub icon_severity: TraySeverity,
    pub lines: Vec<TrayLine>,
    pub tooltip: String,
    pub autostart: bool,
    pub refreshing: bool,
}
pub fn project(
    readings: &[BatteryReading],
    devices: &[DeviceDescriptor],
    cfg: &AppConfig,
    autostart: bool,
) -> TrayViewModel {
    let mut lines = vec![];
    for d in devices {
        let r = readings.iter().find(|r| r.id == d.id);
        let connected = r.is_some_and(|x| x.presence == Presence::Connected);
        let name = cfg.alias(&d.id, &d.default_name).to_string();
        let (percent, charging, level) = if let Some(r) = r {
            let p = r.level.display_percent();
            (
                p,
                r.charge == ChargeState::Charging,
                match r.level {
                    BatteryLevel::Exact(n) => format!("{n}%"),
                    BatteryLevel::Band { min, display, .. } => match min {
                        0..=10 => format!("Vazia (~{display}%)"),
                        11..=30 => format!("Baixa (~{display}%)"),
                        31..=70 => format!("Média (~{display}%)"),
                        _ => format!("Cheia (~{display}%)"),
                    },
                    BatteryLevel::Unavailable => "Indisponível".into(),
                },
            )
        } else {
            (None, false, "Desconectado".into())
        };
        let charge = if charging { " (Carregando)" } else { "" };
        let text = format!("{name} · {level}{charge}");
        lines.push(TrayLine {
            id: d.id.clone(),
            name,
            text,
            connected,
            percent,
            charging,
        });
    }
    let n = lines.iter().filter(|x| x.connected).count();
    let min = lines
        .iter()
        .filter(|x| x.connected)
        .filter_map(|x| x.percent)
        .min();
    let severities = readings
        .iter()
        .filter(|r| r.presence == Presence::Connected)
        .filter_map(|r| match r.level {
            BatteryLevel::Exact(v) => Some(if v <= cfg.low_battery_percent {
                TraySeverity::Red
            } else if v <= 50 {
                TraySeverity::Yellow
            } else {
                TraySeverity::Green
            }),
            BatteryLevel::Band { min, max, .. } => Some(if min <= cfg.low_battery_percent {
                TraySeverity::Red
            } else if max > cfg.low_battery_percent && min <= 50 {
                TraySeverity::Yellow
            } else {
                TraySeverity::Green
            }),
            BatteryLevel::Unavailable => None,
        })
        .collect::<Vec<_>>();
    let icon_severity = if severities.is_empty() {
        TraySeverity::Gray
    } else if severities.contains(&TraySeverity::Red) {
        TraySeverity::Red
    } else if severities.contains(&TraySeverity::Yellow) {
        TraySeverity::Yellow
    } else {
        TraySeverity::Green
    };
    let tooltip = if n == 0 {
        "Hardware Battery · Nenhum dispositivo conectado".into()
    } else {
        lines
            .iter()
            .filter(|x| x.connected)
            .map(|x| {
                format!(
                    "{}: {}",
                    x.name,
                    x.text.split_once(" · ").map(|(_, v)| v).unwrap_or("")
                )
            })
            .collect::<Vec<_>>()
            .join(" · ")
    };
    TrayViewModel {
        connected_count: n,
        icon_percent: min,
        low_threshold_percent: cfg.low_battery_percent,
        icon_severity,
        lines,
        tooltip,
        autostart,
        refreshing: false,
    }
}
