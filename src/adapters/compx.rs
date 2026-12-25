use crate::domain::battery::{BatteryLevel, ChargeState};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompXError {
    Length,
    ReportId,
    Opcode,
    Checksum,
    Value,
}
pub fn decode(report: &[u8]) -> Result<(BatteryLevel, ChargeState), CompXError> {
    if report.len() != 17 {
        return Err(CompXError::Length);
    }
    if report[0] != 8 {
        return Err(CompXError::ReportId);
    }
    if report[1] != 4 {
        return Err(CompXError::Opcode);
    }
    let sum = report.iter().fold(0u8, |a, b| a.wrapping_add(*b));
    if sum != 0x55 {
        return Err(CompXError::Checksum);
    }
    let p = report[6];
    if p > 100 {
        return Err(CompXError::Value);
    }
    let charge = match report[7] {
        0 => ChargeState::OnBattery,
        1 => ChargeState::Charging,
        _ => ChargeState::Unknown,
    };
    Ok((BatteryLevel::Exact(p), charge))
}
