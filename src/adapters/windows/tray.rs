use crate::{
    adapters::{
        icon::{self, TaskbarTheme, VisualState},
        windows::notifications::truncate_utf16,
    },
    application::tray_model::TrayViewModel,
    ports::{PortError, PortErrorKind, TrayPort},
};
#[cfg(test)]
use std::cell::Cell;
use std::sync::{
    atomic::{AtomicU32, Ordering},
    Mutex,
};
use windows_sys::Win32::UI::HiDpi::{GetDpiForSystem, GetSystemMetricsForDpi};
use windows_sys::Win32::{
    Foundation::{GetLastError, ERROR_CLASS_ALREADY_EXISTS, HWND, LPARAM, LRESULT, WPARAM},
    Graphics::Gdi::{
        CreateBitmap, CreateDIBSection, DeleteObject, GetDC, ReleaseDC, BITMAPINFO,
        BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
    },
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Shell::{
            Shell_NotifyIconGetRect, Shell_NotifyIconW, NIM_ADD, NIM_DELETE, NIM_MODIFY,
            NIM_SETVERSION, NIN_SELECT, NOTIFYICONDATAW, NOTIFYICONIDENTIFIER,
            NOTIFYICON_VERSION_4,
        },
        WindowsAndMessaging::*,
    },
};
const CALLBACK: u32 = WM_APP + 11;
const ID: u32 = 1;
const INITIAL_TOOLTIP: &str = "Hardware Battery — carregando dispositivos...";
#[cfg(test)]
thread_local! {
    static MAKE_ICON_FAILURE: Cell<u8> = const { Cell::new(0) };
    static NOTIFY_FAILURE: Cell<Option<u32>> = const { Cell::new(None) };
    static DESTROY_ICON_CALLS: Cell<u32> = const { Cell::new(0) };
    static DESTROY_WINDOW_CALLS: Cell<u32> = const { Cell::new(0) };
    static NOTIFY_DELETE_CALLS: Cell<u32> = const { Cell::new(0) };
}
#[cfg(test)]
fn fail_make_icon_at(point: u8) -> bool {
    MAKE_ICON_FAILURE.with(|slot| {
        if slot.get() == point {
            slot.set(0);
            true
        } else {
            false
        }
    })
}
fn notify_icon(message: u32, data: &NOTIFYICONDATAW) -> bool {
    #[cfg(test)]
    if message == NIM_DELETE {
        NOTIFY_DELETE_CALLS.with(|count| count.set(count.get() + 1));
    }
    #[cfg(test)]
    if NOTIFY_FAILURE.with(|slot| {
        if slot.get() == Some(message) {
            slot.set(None);
            true
        } else {
            false
        }
    }) {
        return false;
    }
    unsafe { Shell_NotifyIconW(message, data) != 0 }
}
fn destroy_tray_icon(icon: HICON) {
    #[cfg(test)]
    DESTROY_ICON_CALLS.with(|count| count.set(count.get() + 1));
    unsafe {
        DestroyIcon(icon);
    }
}
fn destroy_tray_window(hwnd: HWND) {
    #[cfg(test)]
    DESTROY_WINDOW_CALLS.with(|count| count.set(count.get() + 1));
    unsafe {
        DestroyWindow(hwnd);
    }
}
const CMD_REFRESH: u32 = 1001;
const CMD_SETTINGS: u32 = 1002;
const CMD_AUTOSTART: u32 = 1003;
const CMD_QUIT: u32 = 1004;
static COMMAND: AtomicU32 = AtomicU32::new(0);
static TASKBAR_MSG: AtomicU32 = AtomicU32::new(0);
static RESTORE: AtomicU32 = AtomicU32::new(0);
static DEVICE_CHANGED: AtomicU32 = AtomicU32::new(0);
static MENU: Mutex<(Vec<String>, bool)> = Mutex::new((Vec::new(), false));
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayCommand {
    Refresh,
    OpenSettings,
    SetAutostart(bool),
    Quit,
}
pub fn take_command() -> Option<TrayCommand> {
    use crate::application::tray_model::{decode_menu_command, MenuCommand};
    let id = COMMAND.swap(0, Ordering::AcqRel);
    let auto = MENU.lock().unwrap_or_else(|e| e.into_inner()).1;
    match decode_menu_command(id, auto)? {
        MenuCommand::Refresh => Some(TrayCommand::Refresh),
        MenuCommand::OpenSettings => Some(TrayCommand::OpenSettings),
        MenuCommand::SetAutostart(value) => Some(TrayCommand::SetAutostart(value)),
        MenuCommand::Quit => Some(TrayCommand::Quit),
    }
}
pub fn take_restore() -> bool {
    RESTORE.swap(0, Ordering::AcqRel) != 0
}
pub fn take_device_change() -> bool {
    DEVICE_CHANGED.swap(0, Ordering::AcqRel) != 0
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
    if msg == WM_DPICHANGED || msg == WM_DISPLAYCHANGE {
        RESTORE.store(1, Ordering::Release);
        return 0;
    }
    if msg == WM_DEVICECHANGE {
        DEVICE_CHANGED.store(1, Ordering::Release);
        return 0;
    }
    if msg == CALLBACK {
        // NOTIFYICON_VERSION_4 packs the event in LOWORD(lParam) and the
        // icon identifier in HIWORD(lParam).
        let (event, _icon_id) = crate::adapters::tray_contract::callback_words(l);
        let event = event as u32;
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
        for entry in crate::application::tray_model::menu_entries(&guard.0, guard.1) {
            use crate::application::tray_model::MenuEntry;
            match entry {
                MenuEntry::Device(label) => append(menu, MF_STRING | MF_GRAYED, &label, 0),
                MenuEntry::Separator => {
                    AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
                }
                MenuEntry::Action {
                    label,
                    command,
                    checked,
                } => {
                    let flags = MF_STRING | if checked { MF_CHECKED } else { 0 };
                    append(menu, flags, label, command);
                }
            }
        }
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
#[allow(unknown_lints, clippy::chunks_exact_to_as_chunks)]
fn make_icon(rgba: &[u8], w: u32, h: u32) -> Result<HICON, PortError> {
    unsafe {
        if w == 0 || h == 0 || rgba.len() != w as usize * h as usize * 4 {
            return Err(PortError {
                kind: PortErrorKind::InvalidFrame,
                operation: "make_icon dimensions",
                retryable: false,
            });
        }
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
        #[cfg(test)]
        if fail_make_icon_at(1) {
            return Err(err("GetDC icon"));
        }
        let dc = GetDC(std::ptr::null_mut());
        if dc.is_null() {
            return Err(err("GetDC icon"));
        }
        #[cfg(test)]
        if fail_make_icon_at(2) {
            ReleaseDC(std::ptr::null_mut(), dc);
            return Err(err("CreateDIBSection"));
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
        if color.is_null() {
            return Err(err("CreateDIBSection"));
        }
        #[cfg(test)]
        if fail_make_icon_at(3) {
            bits = std::ptr::null_mut();
        }
        if bits.is_null() {
            DeleteObject(color);
            return Err(err("CreateDIBSection bits"));
        }
        let dst = std::slice::from_raw_parts_mut(bits.cast::<u8>(), (w * h * 4) as usize);
        for (src, d) in rgba.chunks_exact(4).zip(dst.chunks_exact_mut(4)) {
            d.copy_from_slice(&[src[2], src[1], src[0], src[3]])
        }
        // A monochrome AND mask must be initialized even when the color DIB
        // carries an alpha channel; a null source leaves undefined pixels.
        let mask_bits = vec![0u8; (w as usize).div_ceil(16) * 2 * h as usize];
        #[cfg(test)]
        if fail_make_icon_at(4) {
            DeleteObject(color);
            return Err(err("CreateBitmap icon mask"));
        }
        let mask = CreateBitmap(w as i32, h as i32, 1, 1, mask_bits.as_ptr().cast());
        if mask.is_null() {
            DeleteObject(color);
            return Err(err("CreateBitmap icon mask"));
        }
        #[cfg(test)]
        if fail_make_icon_at(5) {
            DeleteObject(mask);
            DeleteObject(color);
            return Err(err("CreateIconIndirect"));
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
    visual: Option<VisualKey>,
    registered: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct VisualKey {
    state: VisualState,
    size: u32,
    theme: TaskbarTheme,
}
fn icon_key_changed(current: Option<VisualKey>, desired: VisualKey) -> bool {
    current != Some(desired)
}
fn system_theme() -> icon::TaskbarTheme {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
    let path: Vec<u16> = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize\0"
        .encode_utf16()
        .collect();
    let name: Vec<u16> = "SystemUsesLightTheme\0".encode_utf16().collect();
    let mut value = 0u32;
    let mut kind = 0u32;
    let mut size = std::mem::size_of::<u32>() as u32;
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            path.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_DWORD,
            &mut kind,
            (&mut value as *mut u32).cast(),
            &mut size,
        )
    };
    if rc == 0 && kind == 4 && value != 0 {
        icon::TaskbarTheme::Light
    } else {
        icon::TaskbarTheme::Dark
    }
}
fn tray_icon_size(hwnd: HWND) -> u32 {
    unsafe {
        let id = NOTIFYICONIDENTIFIER {
            cbSize: std::mem::size_of::<NOTIFYICONIDENTIFIER>() as u32,
            hWnd: hwnd,
            uID: ID,
            guidItem: Default::default(),
        };
        let mut rect = windows_sys::Win32::Foundation::RECT::default();
        if Shell_NotifyIconGetRect(&id, &mut rect) >= 0 {
            let w = rect.right.saturating_sub(rect.left) as u32;
            if (16..=256).contains(&w) {
                return w;
            }
        }
        let dpi_metric = GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForSystem());
        if dpi_metric > 0 {
            dpi_metric.clamp(16, 256) as u32
        } else {
            GetSystemMetrics(SM_CXSMICON).clamp(16, 256) as u32
        }
    }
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
            let theme = system_theme();
            let size = tray_icon_size(hwnd);
            let raster = icon::render_themed(size, VisualState::Disconnected, theme);
            let icon = match make_icon(&raster.rgba, size, size) {
                Ok(icon) => icon,
                Err(error) => {
                    destroy_tray_window(hwnd);
                    return Err(error);
                }
            };
            let tray = Self {
                hwnd,
                icon,
                tooltip: INITIAL_TOOLTIP.to_string(),
                registered: false,
                visual: Some(VisualKey {
                    state: VisualState::Disconnected,
                    size,
                    theme,
                }),
            };
            let mut tray = tray;
            if let Err(error) = tray.add() {
                tray.remove();
                return Err(error);
            }
            Ok(tray)
        }
    }
    fn data(&self, flags: u32) -> NOTIFYICONDATAW {
        self.data_with_tooltip(flags, &self.tooltip)
    }
    fn data_with_tooltip(&self, flags: u32, tooltip: &str) -> NOTIFYICONDATAW {
        let mut d = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: ID,
            uFlags: flags,
            ..Default::default()
        };
        d.hIcon = self.icon;
        let units = truncate_utf16(tooltip, 127);
        d.szTip[..units.len()].copy_from_slice(&units);
        d
    }
    fn add(&mut self) -> Result<(), PortError> {
        let mut d = self.data(crate::adapters::tray_contract::add_flags());
        d.uCallbackMessage = CALLBACK;
        if !notify_icon(NIM_ADD, &d) {
            return Err(err("NIM_ADD"));
        }
        self.registered = true;
        d.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        if !notify_icon(NIM_SETVERSION, &d) {
            d.uFlags = 0;
            if notify_icon(NIM_DELETE, &d) {
                self.registered = false;
            }
            return Err(err("NIM_SETVERSION"));
        }
        Ok(())
    }
    #[cfg(test)]
    fn replace_visual(&mut self, desired: VisualKey) -> Result<(), PortError> {
        let tooltip = self.tooltip.clone();
        self.replace_visual_with_tooltip(desired, &tooltip)
    }
    fn replace_visual_with_tooltip(
        &mut self,
        desired: VisualKey,
        tooltip: &str,
    ) -> Result<(), PortError> {
        if self.visual == Some(desired) {
            return Ok(());
        }
        let raster = icon::render_themed(desired.size, desired.state, desired.theme);
        let candidate = make_icon(&raster.rgba, desired.size, desired.size)?;
        let previous = self.icon;
        self.icon = candidate;
        let data = self.data_with_tooltip(crate::adapters::tray_contract::modify_flags(), tooltip);
        if !notify_icon(NIM_MODIFY, &data) {
            self.icon = previous;
            destroy_tray_icon(candidate);
            return Err(err("NIM_MODIFY"));
        }
        destroy_tray_icon(previous);
        self.visual = Some(desired);
        self.tooltip = tooltip.to_string();
        Ok(())
    }
    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }
    pub fn restore(&mut self) -> Result<(), PortError> {
        let previous = self.visual.unwrap_or(VisualKey {
            state: VisualState::Disconnected,
            size: 16,
            theme: TaskbarTheme::Dark,
        });
        let size = tray_icon_size(self.hwnd);
        let theme = system_theme();
        let desired = VisualKey {
            state: previous.state,
            size,
            theme,
        };
        if desired != previous {
            let raster = icon::render_themed(size, desired.state, theme);
            let candidate = make_icon(&raster.rgba, size, size)?;
            let old = self.icon;
            self.icon = candidate;
            if let Err(error) = self.add() {
                self.icon = old;
                destroy_tray_icon(candidate);
                return Err(error);
            }
            destroy_tray_icon(old);
            self.visual = Some(desired);
            Ok(())
        } else {
            self.add()
        }
    }
}
impl TrayPort for Win32Tray {
    fn render(&mut self, m: &TrayViewModel) -> Result<(), PortError> {
        let size = tray_icon_size(self.hwnd);
        let theme = system_theme();
        let desired = VisualKey {
            state: icon::state_for_tray(m.connected_count, m.icon_severity),
            size,
            theme,
        };
        let visual_changed = icon_key_changed(self.visual, desired);
        if visual_changed {
            self.replace_visual_with_tooltip(desired, &m.tooltip)?;
        } else {
            let d = self.data_with_tooltip(
                crate::adapters::tray_contract::NIF_TIP
                    | crate::adapters::tray_contract::NIF_SHOWTIP,
                &m.tooltip,
            );
            if !notify_icon(NIM_MODIFY, &d) {
                return Err(err("NIM_MODIFY"));
            }
            self.tooltip = m.tooltip.clone();
        }
        if let Ok(mut menu) = MENU.lock() {
            menu.0 = m
                .lines
                .iter()
                .filter(|x| x.connected)
                .map(|x| x.text.clone())
                .collect();
            menu.1 = m.autostart;
        }
        Ok(())
    }
    fn remove(&mut self) {
        if self.registered && !self.hwnd.is_null() {
            let d = self.data(0);
            notify_icon(NIM_DELETE, &d);
            self.registered = false;
        }
        if !self.hwnd.is_null() {
            destroy_tray_window(self.hwnd);
            self.hwnd = std::ptr::null_mut();
        }
        if !self.icon.is_null() {
            destroy_tray_icon(self.icon);
            self.icon = std::ptr::null_mut();
        }
    }
}

impl Drop for Win32Tray {
    fn drop(&mut self) {
        self.remove();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex as TestMutex;

    // Every native GUI/resource-count test serializes on this process-local lock.
    static NATIVE_TEST_LOCK: TestMutex<()> = TestMutex::new(());

    fn resource_counts() -> (u32, u32) {
        use windows_sys::Win32::System::Threading::{
            GetCurrentProcess, GetGuiResources, GR_GDIOBJECTS, GR_USEROBJECTS,
        };
        unsafe fn count(flag: u32) -> u32 {
            windows_sys::Win32::Foundation::SetLastError(0);
            let count = GetGuiResources(GetCurrentProcess(), flag);
            let error = GetLastError();
            assert!(count != 0 || error == 0, "GetGuiResources failed: {error}");
            count
        }
        unsafe { (count(GR_GDIOBJECTS), count(GR_USEROBJECTS)) }
    }

    fn stable_resource_counts() -> (u32, u32) {
        use std::time::{Duration, Instant};
        let deadline = Instant::now() + Duration::from_secs(5);
        let stable_for = Duration::from_millis(250);
        let mut previous = resource_counts();
        let mut unchanged_since = Instant::now();
        loop {
            std::thread::sleep(Duration::from_millis(20));
            let current = resource_counts();
            if current != previous {
                previous = current;
                unchanged_since = Instant::now();
            } else if unchanged_since.elapsed() >= stable_for {
                return current;
            }
            assert!(
                Instant::now() < deadline,
                "GUI resource counts did not stabilize: last={previous:?}"
            );
        }
    }

    fn fail_next_notify(message: u32) {
        NOTIFY_FAILURE.with(|slot| slot.set(Some(message)));
    }

    fn fail_next_make_icon(point: u8) {
        MAKE_ICON_FAILURE.with(|slot| slot.set(point));
    }

    fn reset_cleanup_counts() {
        DESTROY_ICON_CALLS.with(|count| count.set(0));
        DESTROY_WINDOW_CALLS.with(|count| count.set(0));
        NOTIFY_DELETE_CALLS.with(|count| count.set(0));
    }

    fn cleanup_counts() -> (u32, u32, u32) {
        (
            DESTROY_ICON_CALLS.with(Cell::get),
            DESTROY_WINDOW_CALLS.with(Cell::get),
            NOTIFY_DELETE_CALLS.with(Cell::get),
        )
    }

    #[test]
    fn real_notifyicondata_has_initial_tip_and_showtip_flag() {
        let tray = Win32Tray {
            hwnd: std::ptr::null_mut(),
            icon: std::ptr::null_mut(),
            tooltip: INITIAL_TOOLTIP.to_string(),
            visual: None,
            registered: false,
        };
        let data = tray.data(crate::adapters::tray_contract::add_flags());
        assert_eq!(data.cbSize as usize, std::mem::size_of::<NOTIFYICONDATAW>());
        assert_ne!(data.uFlags & crate::adapters::tray_contract::NIF_SHOWTIP, 0);
        assert_ne!(data.szTip[0], 0);
        assert!(data.szTip.contains(&0), "szTip must be NUL terminated");
    }

    #[test]
    fn make_icon_returns_a_destroyable_gdi_icon() {
        let _guard = NATIVE_TEST_LOCK.lock().unwrap();
        let raster = icon::render(16, VisualState::Connected);
        let handle = make_icon(&raster.rgba, raster.width, raster.height)
            .expect("CreateIconIndirect should succeed on Windows");
        assert!(!handle.is_null());
        assert_ne!(unsafe { DestroyIcon(handle) }, 0);
    }

    #[test]
    fn visual_key_ignores_text_count_and_charging_when_state_is_unchanged() {
        let key = VisualKey {
            state: VisualState::Connected,
            size: 16,
            theme: TaskbarTheme::Dark,
        };
        assert!(!icon_key_changed(Some(key), key));
        assert!(icon_key_changed(Some(key), VisualKey { size: 20, ..key }));
        assert!(icon_key_changed(
            Some(key),
            VisualKey {
                state: VisualState::LowBattery,
                ..key
            }
        ));
    }

    #[test]
    fn product_precedence_uses_count_then_red_severity_only() {
        use crate::application::tray_model::TraySeverity;
        assert_eq!(
            icon::state_for_tray(0, TraySeverity::Red),
            VisualState::Disconnected
        );
        assert_eq!(
            icon::state_for_tray(1, TraySeverity::Gray),
            VisualState::Connected
        );
        assert_eq!(
            icon::state_for_tray(12, TraySeverity::Yellow),
            VisualState::Connected
        );
        assert_eq!(
            icon::state_for_tray(1, TraySeverity::Red),
            VisualState::LowBattery
        );
    }

    #[test]
    fn native_resource_probe_has_positive_and_invalid_handle_controls() {
        let _guard = NATIVE_TEST_LOCK.lock().unwrap();
        use windows_sys::Win32::Graphics::Gdi::{CreateCompatibleDC, DeleteDC};
        use windows_sys::Win32::System::Threading::{GetGuiResources, GR_GDIOBJECTS};
        let mut warmup =
            Win32Tray::new().expect("GUI warmup must create a real HWND and tray icon");
        warmup.remove();
        drop(warmup);
        let baseline = stable_resource_counts();
        unsafe {
            let dc = CreateCompatibleDC(std::ptr::null_mut());
            assert!(!dc.is_null(), "GDI positive control could not create DC");
            assert!(
                resource_counts().0 > baseline.0,
                "GDI control did not increase"
            );
            assert_ne!(DeleteDC(dc), 0);
            assert_eq!(
                stable_resource_counts().0,
                baseline.0,
                "GDI control did not return"
            );

            let mut user_control =
                Win32Tray::new().expect("USER positive control must create a real HWND");
            assert!(
                resource_counts().1 > baseline.1,
                "USER count did not increase after CreateWindowExW"
            );
            user_control.remove();
            drop(user_control);
            let after_user_control = stable_resource_counts();
            assert_eq!(
                after_user_control.1, baseline.1,
                "USER HWND control did not return to baseline"
            );

            windows_sys::Win32::Foundation::SetLastError(0);
            assert_eq!(GetGuiResources(std::ptr::null_mut(), GR_GDIOBJECTS), 0);
            assert_ne!(
                GetLastError(),
                0,
                "invalid process handle needs error control"
            );
        }
    }

    #[test]
    fn native_hicon_and_tray_cycles_balance_resources_and_rollback_failures() {
        let _guard = NATIVE_TEST_LOCK.lock().unwrap();
        use windows_sys::Win32::System::Threading::{
            GetCurrentProcess, GetGuiResources, GR_GDIOBJECTS,
        };
        let states = [
            VisualState::Disconnected,
            VisualState::Connected,
            VisualState::LowBattery,
        ];
        let sizes = [16, 20, 24, 32];
        let themes = [TaskbarTheme::Light, TaskbarTheme::Dark];

        // Warm the window class, GDI creation paths and notification shell before fixing baseline.
        {
            let mut warm = Win32Tray::new().expect("Windows notification shell must initialize");
            for state in states {
                warm.replace_visual(VisualKey {
                    state,
                    size: 16,
                    theme: TaskbarTheme::Dark,
                })
                .unwrap();
            }
            warm.remove();
        }
        let inactive_baseline = resource_counts();
        reset_cleanup_counts();
        fail_next_notify(NIM_ADD);
        assert!(
            Win32Tray::new().is_err(),
            "NIM_ADD injection must fail startup"
        );
        assert_eq!(
            resource_counts(),
            inactive_baseline,
            "NIM_ADD startup leaked"
        );
        assert_eq!(
            cleanup_counts(),
            (1, 1, 0),
            "NIM_ADD failure must release icon/window once and never delete an unadded icon"
        );
        reset_cleanup_counts();
        fail_next_notify(NIM_SETVERSION);
        assert!(
            Win32Tray::new().is_err(),
            "NIM_SETVERSION injection must fail startup"
        );
        assert_eq!(
            resource_counts(),
            inactive_baseline,
            "NIM_SETVERSION startup leaked"
        );
        assert_eq!(
            cleanup_counts(),
            (1, 1, 1),
            "NIM_SETVERSION failure must delete registration and release icon/window once"
        );

        // A zero return is valid only with a cleared last error; this handle is known-valid.
        unsafe {
            windows_sys::Win32::Foundation::SetLastError(0);
            let positive = GetGuiResources(GetCurrentProcess(), GR_GDIOBJECTS);
            assert!(positive != 0 || GetLastError() == 0);
        }

        let mut tray = Win32Tray::new().expect("Windows notification shell must initialize");
        let active_baseline = resource_counts();
        let accepted_icon = tray.icon;
        let accepted_visual = tray.visual;
        for point in 1..=5 {
            fail_next_make_icon(point);
            let target = VisualKey {
                state: VisualState::LowBattery,
                size: 24,
                theme: TaskbarTheme::Light,
            };
            assert!(
                tray.replace_visual(target).is_err(),
                "failure point {point}"
            );
            assert_eq!(
                tray.icon, accepted_icon,
                "failed candidate replaced accepted HICON"
            );
            assert_eq!(
                tray.visual, accepted_visual,
                "failed candidate changed visual key"
            );
            assert_eq!(
                resource_counts(),
                active_baseline,
                "failure point {point} leaked"
            );
        }

        fail_next_notify(NIM_MODIFY);
        let changed = VisualKey {
            state: VisualState::LowBattery,
            size: 24,
            theme: TaskbarTheme::Light,
        };
        assert!(tray.replace_visual(changed).is_err());
        assert_eq!(tray.icon, accepted_icon);
        assert_eq!(tray.visual, accepted_visual);
        assert_eq!(
            resource_counts(),
            active_baseline,
            "NIM_MODIFY failure leaked"
        );
        tray.replace_visual(changed).unwrap();
        let after_recovery = tray.icon;
        assert_ne!(after_recovery, accepted_icon);

        fail_next_notify(NIM_ADD);
        assert!(tray.add().is_err());
        assert_eq!(tray.icon, after_recovery);
        assert_eq!(tray.visual, Some(changed));
        let delete_data = tray.data(0);
        assert!(notify_icon(NIM_DELETE, &delete_data));
        fail_next_notify(NIM_SETVERSION);
        assert!(tray.add().is_err());
        assert_eq!(tray.icon, after_recovery);
        assert_eq!(tray.visual, Some(changed));
        tray.restore().unwrap();

        let text_model = |count, tooltip: &str, charging| TrayViewModel {
            connected_count: count,
            icon_percent: Some(80),
            low_threshold_percent: 20,
            icon_severity: crate::application::tray_model::TraySeverity::Green,
            lines: vec![crate::application::tray_model::TrayLine {
                id: "test".into(),
                name: "Pad".into(),
                text: tooltip.into(),
                connected: true,
                percent: Some(80),
                charging,
            }],
            tooltip: tooltip.into(),
            autostart: false,
            refreshing: false,
        };
        tray.render(&text_model(1, "Pad: 80%", false)).unwrap();
        let text_icon = tray.icon;
        let text_visual = tray.visual;
        let accepted_tooltip = tray.tooltip.clone();
        let accepted_menu = MENU.lock().unwrap().clone();
        let changed_text = text_model(12, "Alias: Indisponível (Carregando)", true);
        fail_next_notify(NIM_MODIFY);
        assert!(
            tray.render(&changed_text).is_err(),
            "text-only NIM_MODIFY failure must be reported"
        );
        assert_eq!(tray.icon, text_icon, "failed text update changed HICON");
        assert_eq!(
            tray.visual, text_visual,
            "failed text update changed visual key"
        );
        assert_eq!(
            tray.tooltip, accepted_tooltip,
            "failed text update committed tooltip"
        );
        assert_eq!(
            *MENU.lock().unwrap(),
            accepted_menu,
            "failed text update committed menu contents"
        );
        tray.render(&changed_text)
            .expect("text-only update should recover with current data");
        assert_eq!(tray.icon, text_icon, "text-only update replaced HICON");
        assert_eq!(
            tray.visual, text_visual,
            "text-only update changed visual key"
        );
        assert_eq!(tray.tooltip, changed_text.tooltip);
        assert_eq!(
            *MENU.lock().unwrap(),
            (vec!["Alias: Indisponível (Carregando)".to_string()], false)
        );

        for batch in 0..3 {
            for cycle in 0..100 {
                for state in states {
                    for size in sizes {
                        for theme in themes {
                            tray.replace_visual(VisualKey { state, size, theme })
                                .unwrap();
                        }
                    }
                }
                fail_next_make_icon((cycle % 5 + 1) as u8);
                let failed_candidate = VisualKey {
                    state: VisualState::Disconnected,
                    size: 20,
                    theme: TaskbarTheme::Light,
                };
                assert!(tray.replace_visual(failed_candidate).is_err());
                match cycle % 30 {
                    0 => {
                        fail_next_notify(NIM_ADD);
                        assert!(tray.add().is_err());
                    }
                    1 => {
                        let delete_data = tray.data(0);
                        assert!(notify_icon(NIM_DELETE, &delete_data));
                        fail_next_notify(NIM_SETVERSION);
                        assert!(tray.add().is_err());
                        tray.restore().unwrap();
                    }
                    2 => {
                        fail_next_notify(NIM_MODIFY);
                        let failed = VisualKey {
                            state: VisualState::Connected,
                            size: 24,
                            theme: TaskbarTheme::Light,
                        };
                        assert!(tray.replace_visual(failed).is_err());
                    }
                    _ => {}
                }
                if cycle % 2 == 0 {
                    tray.render(&text_model(1, "Pad: 80%", false)).unwrap();
                } else {
                    tray.render(&text_model(12, "Alias: 80% (Carregando)", true))
                        .unwrap();
                }
            }
            tray.replace_visual(VisualKey {
                state: VisualState::Connected,
                size: 16,
                theme: TaskbarTheme::Dark,
            })
            .unwrap();
            assert_eq!(
                resource_counts(),
                active_baseline,
                "active lot {batch} leaked"
            );
            eprintln!(
                "HB-002 GetGuiResources active lot {batch}: {:?}",
                resource_counts()
            );
        }
        reset_cleanup_counts();
        tray.remove();
        drop(tray);
        assert_eq!(
            cleanup_counts(),
            (1, 1, 1),
            "normal teardown and Drop must not double-release resources"
        );
        assert_eq!(
            resource_counts(),
            inactive_baseline,
            "active tray did not release"
        );

        for batch in 0..3 {
            for _ in 0..30 {
                let tray = Win32Tray::new().expect("tray open/close cycle");
                drop(tray);
            }
            assert_eq!(
                resource_counts(),
                inactive_baseline,
                "open/close lot {batch} leaked"
            );
            eprintln!(
                "HB-002 GetGuiResources open/close lot {batch}: {:?}",
                resource_counts()
            );
        }
    }
}
