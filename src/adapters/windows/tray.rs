use crate::{
    adapters::{
        icon::{self, IconColor},
        windows::notifications::truncate_utf16,
    },
    application::tray_model::TrayViewModel,
    ports::{PortError, PortErrorKind, TrayPort},
};
use std::sync::{
    atomic::{AtomicU32, Ordering},
    Mutex,
};
use windows_sys::Win32::{
    Foundation::{GetLastError, ERROR_CLASS_ALREADY_EXISTS, HWND, LPARAM, LRESULT, WPARAM},
    Graphics::Gdi::{
        CreateBitmap, CreateDIBSection, DeleteObject, GetDC, ReleaseDC, BITMAPINFO,
        BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
    },
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Shell::{
            Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
            NIM_SETVERSION, NIN_SELECT, NOTIFYICONDATAW, NOTIFYICON_VERSION_4,
        },
        WindowsAndMessaging::*,
    },
};
const CALLBACK: u32 = WM_APP + 11;
const ID: u32 = 1;
const CMD_REFRESH: u32 = 1001;
const CMD_SETTINGS: u32 = 1002;
const CMD_AUTOSTART: u32 = 1003;
const CMD_QUIT: u32 = 1004;
static COMMAND: AtomicU32 = AtomicU32::new(0);
static TASKBAR_MSG: AtomicU32 = AtomicU32::new(0);
static RESTORE: AtomicU32 = AtomicU32::new(0);
static MENU: Mutex<(Vec<String>, bool)> = Mutex::new((Vec::new(), false));
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayCommand {
    Refresh,
    OpenSettings,
    SetAutostart(bool),
    Quit,
}
pub fn take_command() -> Option<TrayCommand> {
    match COMMAND.swap(0, Ordering::AcqRel) {
        CMD_REFRESH => Some(TrayCommand::Refresh),
        CMD_SETTINGS => Some(TrayCommand::OpenSettings),
        CMD_AUTOSTART => Some(TrayCommand::SetAutostart(
            !MENU.lock().unwrap_or_else(|e| e.into_inner()).1,
        )),
        CMD_QUIT => Some(TrayCommand::Quit),
        _ => None,
    }
}
pub fn take_restore() -> bool {
    RESTORE.swap(0, Ordering::AcqRel) != 0
}
fn err(op: &'static str) -> PortError {
    PortError {
        kind: PortErrorKind::Io,
        operation: op,
        retryable: true,
    }
}
unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if msg == TASKBAR_MSG.load(Ordering::Acquire) && msg != 0 {
        RESTORE.store(1, Ordering::Release);
        return 0;
    }
    if msg == CALLBACK {
        let event = l as u32;
        if event == WM_RBUTTONUP
            || event == WM_CONTEXTMENU
            || event == NIN_SELECT
            || event == 0x0401
        {
            show_menu(hwnd)
        }
        return 0;
    }
    if msg == WM_COMMAND {
        let id = (w & 0xffff) as u32;
        if [CMD_REFRESH, CMD_SETTINGS, CMD_AUTOSTART, CMD_QUIT].contains(&id) {
            COMMAND.store(id, Ordering::Release);
        }
        return 0;
    }
    DefWindowProcW(hwnd, msg, w, l)
}
unsafe fn show_menu(hwnd: HWND) {
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return;
    }
    if let Ok(guard) = MENU.lock() {
        let devices = &guard.0;
        let autostart = guard.1;
        if devices.is_empty() {
            append(
                menu,
                MF_STRING | MF_GRAYED,
                "Nenhum dispositivo conectado",
                0,
            )
        } else {
            for x in devices.iter() {
                append(menu, MF_STRING | MF_GRAYED, x, 0)
            }
        }
        AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
        append(
            menu,
            MF_STRING,
            crate::application::tray_model::MENU_ACTION_LABELS[0],
            CMD_REFRESH,
        );
        append(
            menu,
            MF_STRING,
            crate::application::tray_model::MENU_ACTION_LABELS[1],
            CMD_SETTINGS,
        );
        append(
            menu,
            MF_STRING | if autostart { MF_CHECKED } else { 0 },
            crate::application::tray_model::MENU_ACTION_LABELS[2],
            CMD_AUTOSTART,
        );
        AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
        append(
            menu,
            MF_STRING,
            crate::application::tray_model::MENU_ACTION_LABELS[3],
            CMD_QUIT,
        );
    }
    let mut pt = windows_sys::Win32::Foundation::POINT::default();
    GetCursorPos(&mut pt);
    SetForegroundWindow(hwnd);
    let selected = TrackPopupMenu(
        menu,
        TPM_RIGHTBUTTON | TPM_RETURNCMD,
        pt.x,
        pt.y,
        0,
        hwnd,
        std::ptr::null(),
    );
    if selected != 0 {
        COMMAND.store(selected as u32, Ordering::Release);
    }
    PostMessageW(hwnd, WM_NULL, 0, 0);
    DestroyMenu(menu);
}
unsafe fn append(menu: HMENU, flags: u32, label: &str, id: u32) {
    let w = label.encode_utf16().chain([0]).collect::<Vec<_>>();
    AppendMenuW(menu, flags, id as usize, w.as_ptr());
}
#[allow(clippy::chunks_exact_to_as_chunks)]
fn make_icon(rgba: &[u8], w: u32, h: u32) -> Result<HICON, PortError> {
    unsafe {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w as i32,
                biHeight: -(h as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        let dc = GetDC(std::ptr::null_mut());
        if dc.is_null() {
            return Err(err("GetDC icon"));
        }
        let mut bits = std::ptr::null_mut();
        let color = CreateDIBSection(
            dc,
            &info,
            DIB_RGB_COLORS,
            &mut bits,
            std::ptr::null_mut(),
            0,
        );
        ReleaseDC(std::ptr::null_mut(), dc);
        if color.is_null() || bits.is_null() {
            return Err(err("CreateDIBSection"));
        }
        let dst = std::slice::from_raw_parts_mut(bits.cast::<u8>(), (w * h * 4) as usize);
        for (src, d) in rgba.chunks_exact(4).zip(dst.chunks_exact_mut(4)) {
            d.copy_from_slice(&[src[2], src[1], src[0], src[3]])
        }
        let mask = CreateBitmap(w as i32, h as i32, 1, 1, std::ptr::null());
        if mask.is_null() {
            DeleteObject(color);
            return Err(err("CreateBitmap icon mask"));
        }
        let ii = ICONINFO {
            fIcon: 1,
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask,
            hbmColor: color,
        };
        let icon = CreateIconIndirect(&ii);
        DeleteObject(mask);
        DeleteObject(color);
        if icon.is_null() {
            Err(err("CreateIconIndirect"))
        } else {
            Ok(icon)
        }
    }
}
pub struct Win32Tray {
    pub hwnd: HWND,
    icon: HICON,
    tooltip: String,
}
impl Win32Tray {
    pub fn new() -> Result<Self, PortError> {
        unsafe {
            let instance = GetModuleHandleW(std::ptr::null());
            let class = "HardwareBatteryHiddenWindow"
                .encode_utf16()
                .chain([0])
                .collect::<Vec<_>>();
            let wc = WNDCLASSW {
                lpfnWndProc: Some(window_proc),
                hInstance: instance,
                lpszClassName: class.as_ptr(),
                ..Default::default()
            };
            if RegisterClassW(&wc) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
                return Err(err("RegisterClassW tray"));
            }
            let hwnd = CreateWindowExW(
                0,
                class.as_ptr(),
                class.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                instance,
                std::ptr::null(),
            );
            if hwnd.is_null() {
                return Err(err("CreateWindowExW tray"));
            }
            let task = "TaskbarCreated"
                .encode_utf16()
                .chain([0])
                .collect::<Vec<_>>();
            TASKBAR_MSG.store(RegisterWindowMessageW(task.as_ptr()), Ordering::Release);
            let raster = icon::render(16, 0, IconColor::Gray, false);
            let icon = make_icon(&raster.rgba, 16, 16)?;
            let tray = Self {
                hwnd,
                icon,
                tooltip: String::new(),
            };
            tray.add()?;
            Ok(tray)
        }
    }
    fn data(&self, flags: u32) -> NOTIFYICONDATAW {
        let mut d = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: ID,
            uFlags: flags,
            ..Default::default()
        };
        d.hIcon = self.icon;
        let units = truncate_utf16(&self.tooltip, 127);
        d.szTip[..units.len()].copy_from_slice(&units);
        d
    }
    fn add(&self) -> Result<(), PortError> {
        unsafe {
            let mut d = self.data(NIF_MESSAGE | NIF_ICON | NIF_TIP);
            d.uCallbackMessage = CALLBACK;
            if Shell_NotifyIconW(NIM_ADD, &d) == 0 {
                return Err(err("NIM_ADD"));
            }
            d.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            if Shell_NotifyIconW(NIM_SETVERSION, &d) == 0 {
                return Err(err("NIM_SETVERSION"));
            }
            Ok(())
        }
    }
    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }
    pub fn restore(&self) -> Result<(), PortError> {
        self.add()
    }
}
impl TrayPort for Win32Tray {
    fn render(&mut self, m: &TrayViewModel) -> Result<(), PortError> {
        self.tooltip = m.tooltip.clone();
        if let Ok(mut menu) = MENU.lock() {
            menu.0 = m
                .lines
                .iter()
                .filter(|x| x.connected)
                .map(|x| x.text.clone())
                .collect();
            menu.1 = m.autostart
        }
        let color = match m.icon_severity {
            crate::application::tray_model::TraySeverity::Gray => IconColor::Gray,
            crate::application::tray_model::TraySeverity::Green => IconColor::Green,
            crate::application::tray_model::TraySeverity::Yellow => IconColor::Yellow,
            crate::application::tray_model::TraySeverity::Red => IconColor::Red,
        };
        let raster = icon::render(
            16,
            m.connected_count,
            color,
            m.lines.iter().any(|x| x.connected && x.charging),
        );
        let new = make_icon(&raster.rgba, 16, 16)?;
        let old = self.icon;
        self.icon = new;
        unsafe {
            let d = self.data(NIF_ICON | NIF_TIP);
            if Shell_NotifyIconW(NIM_MODIFY, &d) == 0 {
                self.icon = old;
                DestroyIcon(new);
                return Err(err("NIM_MODIFY"));
            }
            DestroyIcon(old);
        }
        Ok(())
    }
    fn remove(&mut self) {
        unsafe {
            let d = self.data(NIF_ICON);
            Shell_NotifyIconW(NIM_DELETE, &d);
            DestroyIcon(self.icon);
            DestroyWindow(self.hwnd);
        }
    }
}
