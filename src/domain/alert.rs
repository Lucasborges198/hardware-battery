use super::{
    battery::{BatteryLevel, BatteryReading, ChargeState, Presence},
    config::AppConfig,
};
use std::collections::HashMap;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlertMessage {
    pub title: String,
    pub body: String,
}
#[derive(Clone, Copy, Debug, Default)]
struct State {
    low_latched: bool,
    full_latched: bool,
    was_connected: bool,
}
#[derive(Default)]
pub struct AlertPolicy {
    states: HashMap<String, State>,
}
impl AlertPolicy {
    pub fn evaluate(
        &mut self,
        reading: &BatteryReading,
        name: &str,
        cfg: &AppConfig,
    ) -> Vec<AlertMessage> {
        let s = self.states.entry(reading.id.clone()).or_default();
        if reading.presence != Presence::Connected {
            s.was_connected = false;
            s.low_latched = false;
            s.full_latched = false;
            return vec![];
        }
        if !s.was_connected {
            s.low_latched = false;
            s.full_latched = false;
            s.was_connected = true;
        }
        let mut out = vec![];
        let pct = reading.level.display_percent();
        if let Some(n) = pct {
            if n > cfg.low_battery_percent.saturating_add(5) {
                s.low_latched = false;
            }
            if cfg.low_battery_enabled
                && n <= cfg.low_battery_percent
                && reading.charge == ChargeState::OnBattery
                && !s.low_latched
            {
                let body = match reading.level {
                    BatteryLevel::Exact(v) => {
                        format!("{name} está com {v}% de bateria. Conecte para carregar.")
                    }
                    BatteryLevel::Band { display, .. } => format!(
                        "{name} está com bateria baixa (~{display}%). Conecte para carregar."
                    ),
                    _ => String::new(),
                };
                out.push(AlertMessage {
                    title: format!("Bateria baixa · {name}"),
                    body,
                });
                s.low_latched = true;
            }
        }
        let full = reading.charge == ChargeState::FullOnPower
            || (pct == Some(100) && reading.charge == ChargeState::Charging);
        if cfg.full_battery_enabled && full && !s.full_latched {
            out.push(AlertMessage {
                title: format!("Carga completa · {name}"),
                body: format!("{name} atingiu 100% de bateria. Já pode desconectar o cabo."),
            });
            s.full_latched = true;
        }
        if !full {
            s.full_latched = false;
        }
        out
    }
}
