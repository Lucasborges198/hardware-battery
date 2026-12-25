pub fn truncate_utf16(text: &str, max_units: usize) -> Vec<u16> {
    let mut out = Vec::new();
    for ch in text.chars() {
        if out.len() + ch.len_utf16() > max_units {
            break;
        }
        let mut buf = [0u16; 2];
        out.extend_from_slice(ch.encode_utf16(&mut buf));
    }
    out
}
