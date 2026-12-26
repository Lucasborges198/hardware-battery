//! Pure part of the notification-area contract. Keeping these values outside
//! the Windows FFI module makes the coupled version/flag rules testable on CI hosts.
pub const NIF_MESSAGE: u32 = 0x0000_0001;
pub const NIF_ICON: u32 = 0x0000_0002;
pub const NIF_TIP: u32 = 0x0000_0004;
pub const NIF_INFO: u32 = 0x0000_0010;
pub const NIF_SHOWTIP: u32 = 0x0000_0080;
pub const NIM_ADD_OP: u8 = 0;
pub const NIM_SETVERSION_OP: u8 = 1;
pub const NIM_DELETE_OP: u8 = 2;
pub const DESTROY_ICON_OP: u8 = 3;
pub const DESTROY_WINDOW_OP: u8 = 4;

pub const fn add_flags() -> u32 {
    NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP
}
pub const fn modify_flags() -> u32 {
    NIF_ICON | NIF_TIP | NIF_SHOWTIP
}
pub const fn notification_flags() -> u32 {
    NIF_INFO | NIF_SHOWTIP
}
pub const fn callback_words(lparam: isize) -> (u16, u16) {
    let value = lparam as u32;
    (value as u16, (value >> 16) as u16)
}
pub const fn registration_steps(set_version_succeeded: bool) -> &'static [u32] {
    if set_version_succeeded {
        &[0, 1]
    } else {
        &[0, 1, 2]
    }
}
pub const fn teardown_steps() -> &'static [u8] {
    &[NIM_DELETE_OP, DESTROY_ICON_OP, DESTROY_WINDOW_OP]
}
pub const fn utf16_tip_is_valid(units: &[u16]) -> bool {
    units.len() == 128 && units[127] == 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::notification_text::truncate_utf16;

    #[test]
    fn add_and_modify_require_showtip() {
        assert_ne!(add_flags() & NIF_SHOWTIP, 0);
        assert_ne!(modify_flags() & NIF_SHOWTIP, 0);
        assert_ne!(add_flags() & NIF_TIP, 0);
        assert_ne!(modify_flags() & NIF_TIP, 0);
    }

    #[test]
    fn notification_keeps_info_and_showtip() {
        assert_eq!(
            notification_flags() & (NIF_INFO | NIF_SHOWTIP),
            NIF_INFO | NIF_SHOWTIP
        );
    }

    #[test]
    fn callback_splits_loword_event_and_hiword_id() {
        let lparam = ((1u32 << 16) | 0x0205) as isize;
        assert_eq!(callback_words(lparam), (0x0205, 1));
    }

    #[test]
    fn version_registration_rolls_back_with_delete() {
        assert_eq!(
            registration_steps(true),
            &[NIM_ADD_OP as u32, NIM_SETVERSION_OP as u32]
        );
        assert_eq!(
            registration_steps(false),
            &[
                NIM_ADD_OP as u32,
                NIM_SETVERSION_OP as u32,
                NIM_DELETE_OP as u32
            ]
        );
    }

    #[test]
    fn teardown_deletes_before_releasing_native_handles() {
        assert_eq!(
            teardown_steps(),
            &[NIM_DELETE_OP, DESTROY_ICON_OP, DESTROY_WINDOW_OP]
        );
    }

    #[test]
    fn tooltip_buffer_has_127_units_and_nul_without_split_surrogate() {
        let text = format!("{}🧩", "x".repeat(126));
        let units = truncate_utf16(&text, 127);
        let mut buffer = [0u16; 128];
        buffer[..units.len()].copy_from_slice(&units);
        assert!(units.len() <= 127);
        assert_eq!(buffer[units.len()], 0);
        assert!(utf16_tip_is_valid(&buffer));
        assert_ne!(units.last(), Some(&0xD83E));
    }
}
