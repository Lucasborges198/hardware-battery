use crate::ports::{HidTransportPort, XInputTransportPort};
pub fn render<T: HidTransportPort, X: XInputTransportPort>(
    hid: &mut T,
    xinput: &mut X,
    deadline_ms: u64,
) -> Result<String, String> {
    let interfaces = hid
        .enumerate(deadline_ms)
        .map_err(|_| "HID enumeration failed")?;
    let mut out = String::from("Hardware Battery · Probe\n");
    for i in interfaces {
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
        let state = xinput
            .battery(slot, deadline_ms)
            .map_err(|_| "XInput query failed")?;
        out.push_str(&format!("XInput slot {}: {:?}\n", slot + 1, state));
    }
    Ok(out)
}
