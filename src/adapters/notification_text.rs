pub fn truncate_utf16(text: &str, max_units: usize) -> Vec<u16> {
    let total = text.encode_utf16().count();
    if total <= max_units {
        return text.encode_utf16().collect();
    }
    if max_units == 0 {
        return Vec::new();
    }
    let mut out = Vec::new();
    for ch in text.chars() {
        if out.len() + ch.len_utf16() > max_units - 1 {
            break;
        }
        let mut buf = [0u16; 2];
        out.extend_from_slice(ch.encode_utf16(&mut buf));
    }
    out.push('…' as u16);
    out
}
