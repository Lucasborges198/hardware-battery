use crate::ports::{NotificationPort, PortError, PortErrorKind};
use windows_sys::Win32::{
    Foundation::HWND,
    UI::Shell::{Shell_NotifyIconW, NIF_INFO, NIF_TIP, NIM_MODIFY, NOTIFYICONDATAW},
};

pub use crate::adapters::notification_text::truncate_utf16;
fn put<const N: usize>(dst: &mut [u16; N], text: &str, limit: usize) {
    let units = truncate_utf16(text, limit.min(N.saturating_sub(1)));
    dst[..units.len()].copy_from_slice(&units);
}
fn io_error() -> PortError {
    PortError {
        kind: PortErrorKind::Io,
        operation: "Shell_NotifyIconW balloon",
        retryable: true,
    }
}
pub struct Win32Notifier {
    hwnd: HWND,
    id: u32,
}
impl Win32Notifier {
    pub fn new(hwnd: HWND, id: u32) -> Self {
        Self { hwnd, id }
    }
}
impl NotificationPort for Win32Notifier {
    fn submit(&mut self, msg: &crate::domain::alert::AlertMessage) -> Result<(), PortError> {
        let mut data = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: self.id,
            uFlags: NIF_INFO | NIF_TIP,
            ..Default::default()
        };
        put(&mut data.szInfoTitle, &msg.title, 63);
        put(&mut data.szInfo, &msg.body, 255);
        put(&mut data.szTip, &msg.title, 127);
        if unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) } == 0 {
            Err(io_error())
        } else {
            Ok(())
        }
    }
}
