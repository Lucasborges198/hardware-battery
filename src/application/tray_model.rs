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
                r.charge == ChargeState::Charging || r.charge == ChargeState::FullOnPower,
                match r.level {
                    BatteryLevel::Exact(n) => format!("{n}%"),
                    BatteryLevel::Band { display, .. } => format!("Média (~{display}%)"),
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
    let tooltip = if n == 0 {
        "Hardware Battery · Nenhum dispositivo conectado".into()
    } else {
        lines
            .iter()
            .filter(|x| x.connected)
            .map(|x| x.text.clone())
            .collect::<Vec<_>>()
            .join(" · ")
    };
    TrayViewModel {
        connected_count: n,
        icon_percent: min,
        lines,
        tooltip,
        autostart,
        refreshing: false,
    }
}
