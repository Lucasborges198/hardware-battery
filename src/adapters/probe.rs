#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LaunchMode {
    Resident,
    Probe,
    Invalid,
}
pub fn classify_args(args: &[String]) -> LaunchMode {
    match args {
        [] => LaunchMode::Resident,
        [flag] if flag == "--probe" => LaunchMode::Probe,
        _ => LaunchMode::Invalid,
    }
}
pub fn exit_code(partial: bool) -> i32 {
    if partial {
        1
    } else {
        0
    }
}
use crate::ports::{HidTransportPort, XInputTransportPort};
pub fn render<T: HidTransportPort, X: XInputTransportPort>(
    hid: &mut T,
    xinput: &mut X,
    deadline_ms: u64,
) -> Result<(String, bool), String> {
    let mut partial = false;
    let interfaces = match hid.enumerate(deadline_ms) {
        Ok(v) => v,
        Err(_) => {
            partial = true;
            Vec::new()
        }
    };
    let mut out = String::from("Hardware Battery · Probe\n");
    for i in &interfaces {
        out.push_str(&format!(
            "HID {:04X}:{:04X} usage={:04X}:{:04X} transport={} reports(in={},out={},feature={})\n",
            i.vid,
            i.pid,
            i.usage_page,
            i.usage,
            i.transport,
            i.input_len,
            i.output_len,
            i.feature_len
        ));
    }
    for slot in 0..4 {
        match xinput.battery(slot, deadline_ms) {
            Ok(state) => out.push_str(&format!("XInput slot {}: {:?}\n", slot + 1, state)),
            Err(_) => {
                partial = true;
                out.push_str(&format!("XInput slot {}: erro de consulta\n", slot + 1));
            }
        }
    }
    out.push_str("Adaptadores detectados:\n");
    let mut found = false;
    for i in &interfaces {
        let name = match (i.vid, i.pid) {
            (0x3554, 0xf54d | 0xf54f) => Some("Redragon CompX"),
            (0x054c, 0x0ce6 | 0x0df2) => Some("DualSense"),
            (0x2dc8, _) => Some("8BitDo (HID/PnP)"),
            _ => None,
        };
        if let Some(name) = name {
            found = true;
            out.push_str(&format!("- {name}\n"));
        }
    }
    if !found {
        out.push_str("- nenhum identificador compatível\n");
    }
    Ok((out, partial))
}
