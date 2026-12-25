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
    seen_incomplete_charge: bool,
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
            return vec![];
        }
        let first = !s.was_connected;
        s.was_connected = true;
        let pct = reading.level.display_percent();
        let confirmed_recharge = match reading.level {
            BatteryLevel::Exact(n) => n > cfg.low_battery_percent.saturating_add(5),
            BatteryLevel::Band { min, .. } => min > cfg.low_battery_percent.saturating_add(5),
            BatteryLevel::Unavailable => false,
        };
        if confirmed_recharge && reading.charge == ChargeState::OnBattery {
            s.low_latched = false;
        }
        let eligible_low = match reading.level {
            BatteryLevel::Exact(n) => n <= cfg.low_battery_percent,
            BatteryLevel::Band { display, .. } => display <= cfg.low_battery_percent,
            BatteryLevel::Unavailable => false,
        };
        let mut out = Vec::new();
        if cfg.low_battery_enabled
            && eligible_low
            && reading.charge == ChargeState::OnBattery
            && !s.low_latched
        {
            let body = match reading.level {
                BatteryLevel::Exact(n) => {
                    format!("{name} está com {n}% de bateria. Conecte para carregar.")
                }
                BatteryLevel::Band { display, .. } => {
                    format!("{name} está com bateria baixa (~{display}%). Conecte para carregar.")
                }
                BatteryLevel::Unavailable => String::new(),
            };
            out.push(AlertMessage {
                title: format!("Bateria baixa · {name}"),
                body,
            });
            s.low_latched = true;
        }
        let full = reading.charge == ChargeState::FullOnPower
            || (pct == Some(100) && reading.charge == ChargeState::Charging);
        let incomplete = reading.charge == ChargeState::Charging && pct != Some(100);
        if incomplete {
            s.seen_incomplete_charge = true;
            s.full_latched = false;
        }
        if cfg.full_battery_enabled && full && !first && s.seen_incomplete_charge && !s.full_latched
        {
            out.push(AlertMessage {
                title: format!("Carga completa · {name}"),
                body: format!("{name} atingiu 100% de bateria. Já pode desconectar o cabo."),
            });
            s.full_latched = true;
            s.seen_incomplete_charge = false;
        }
        out
    }
}
