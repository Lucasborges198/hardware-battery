use crate::domain::battery::{BatteryLevel, ChargeState};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DualSenseError {
    Length,
    ReportId,
    Crc,
    Level,
}
fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for b in bytes {
        crc ^= *b as u32;
        for _ in 0..8 {
            crc = (crc >> 1) ^ if crc & 1 == 1 { 0xedb88320 } else { 0 };
        }
    }
    !crc
}
pub fn decode_usb(report: &[u8]) -> Result<(BatteryLevel, ChargeState), DualSenseError> {
    if report.len() < 64 {
        return Err(DualSenseError::Length);
    }
    if report[0] != 1 {
        return Err(DualSenseError::ReportId);
    }
    decode_status(report[53])
}
pub fn decode_bt(report: &[u8]) -> Result<(BatteryLevel, ChargeState), DualSenseError> {
    if report.len() < 78 {
        return Err(DualSenseError::Length);
    }
    if report[0] != 0x31 {
        return Err(DualSenseError::ReportId);
    }
    let expected = u32::from_le_bytes(
        report[74..78]
            .try_into()
            .map_err(|_| DualSenseError::Length)?,
    );
    let mut data = Vec::with_capacity(75);
    data.push(0xa1);
    data.extend_from_slice(&report[..74]);
    if crc32(&data) != expected {
        return Err(DualSenseError::Crc);
    }
    decode_status(report[54])
}
pub fn decode_feature05(report: &[u8]) -> Result<(BatteryLevel, ChargeState), DualSenseError> {
    if report.len() < 41 {
        return Err(DualSenseError::Length);
    }
    if report[0] != 5 {
        return Err(DualSenseError::ReportId);
    }
    let expected = u32::from_le_bytes(
        report[37..41]
            .try_into()
            .map_err(|_| DualSenseError::Length)?,
    );
    let mut data = Vec::with_capacity(38);
    data.push(0xa3);
    data.extend_from_slice(&report[..37]);
    if crc32(&data) != expected {
        return Err(DualSenseError::Crc);
    }
    decode_status(report[6])
}
fn decode_status(s: u8) -> Result<(BatteryLevel, ChargeState), DualSenseError> {
    let nib = s & 15;
    let charge = match s >> 4 {
        0 => ChargeState::OnBattery,
        1 => ChargeState::Charging,
        2 => ChargeState::FullOnPower,
        _ => ChargeState::Unknown,
    };
    let level = match nib {
        0..=9 => {
            let min = nib * 10;
            BatteryLevel::Band {
                min,
                max: (min + 9).min(100),
                display: min + 5,
            }
        }
        10 => BatteryLevel::Exact(100),
        _ => return Err(DualSenseError::Level),
    };
    Ok((level, charge))
}
