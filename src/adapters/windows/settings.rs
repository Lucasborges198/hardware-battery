use crate::{
    domain::{config::AppConfig, device::DeviceDescriptor},
    ports::SettingsUiPort,
};
use std::sync::atomic::{AtomicU32, Ordering};
use windows_sys::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::*,
};
const SAVE: u32 = 1;
const CANCEL: u32 = 2;
static EVENT: AtomicU32 = AtomicU32::new(0);
pub enum SettingsEvent {
    Save,
    Cancel,
}
pub fn take_event() -> Option<SettingsEvent> {
    match EVENT.swap(0, Ordering::AcqRel) {
        SAVE => Some(SettingsEvent::Save),
        CANCEL => Some(SettingsEvent::Cancel),
        _ => None,
    }
}
unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_DPICHANGED => {
            let dpi = (w & 0xffff) as u32;
            apply_window_icons(hwnd, dpi);
            if l != 0 {
                let suggested = *(l as *const windows_sys::Win32::Foundation::RECT);
                SetWindowPos(
                    hwnd,
                    std::ptr::null_mut(),
                    suggested.left,
                    suggested.top,
                    suggested.right - suggested.left,
                    suggested.bottom - suggested.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            return 0;
        }
        WM_NCDESTROY => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut SettingsIcons;
            if !ptr.is_null() {
                let icons = Box::from_raw(ptr);
                if !icons.small.is_null() {
                    DestroyIcon(icons.small);
                }
                if !icons.large.is_null() {
                    DestroyIcon(icons.large);
                }
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            }
        }
        WM_COMMAND => {
            let id = (w & 0xffff) as u32;
            if id == 1 {
                EVENT.store(SAVE, Ordering::Release);
                ShowWindow(hwnd, SW_HIDE);
                return 0;
            }
            if id == 2 {
                EVENT.store(CANCEL, Ordering::Release);
                ShowWindow(hwnd, SW_HIDE);
                return 0;
            }
        }
        WM_CLOSE => {
            EVENT.store(CANCEL, Ordering::Release);
            ShowWindow(hwnd, SW_HIDE);
            return 0;
        }
        WM_KEYDOWN if w == 0x1b => {
            EVENT.store(CANCEL, Ordering::Release);
            ShowWindow(hwnd, SW_HIDE);
            return 0;
        }
        WM_KEYDOWN if w == 0x0d => {
            EVENT.store(SAVE, Ordering::Release);
            ShowWindow(hwnd, SW_HIDE);
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, w, l)
}
struct SettingsIcons {
    small: HICON,
    large: HICON,
}
unsafe fn apply_window_icons(hwnd: HWND, dpi: u32) {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut SettingsIcons;
    if ptr.is_null() {
        return;
    }
    let hinstance = GetModuleHandleW(std::ptr::null());
    let resource = std::ptr::with_exposed_provenance::<u16>(1);
    let small_px = GetSystemMetricsForDpi(SM_CXSMICON, dpi.max(96)).max(16);
    let big_px = GetSystemMetricsForDpi(SM_CXICON, dpi.max(96)).max(32);
    let small = LoadImageW(hinstance, resource, IMAGE_ICON, small_px, small_px, 0) as HICON;
    let large = LoadImageW(hinstance, resource, IMAGE_ICON, big_px, big_px, 0) as HICON;
    if small.is_null() || large.is_null() {
        if !small.is_null() {
            DestroyIcon(small);
        }
        if !large.is_null() {
            DestroyIcon(large);
        }
        return;
    }
    SendMessageW(hwnd, WM_SETICON, ICON_SMALL as usize, small as LPARAM);
    SendMessageW(hwnd, WM_SETICON, ICON_BIG as usize, large as LPARAM);
    let old = &mut *ptr;
    if !old.small.is_null() {
        DestroyIcon(old.small);
    }
    if !old.large.is_null() {
        DestroyIcon(old.large);
    }
    old.small = small;
    old.large = large;
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
#[allow(clippy::too_many_arguments)]
unsafe fn control(
    parent: HWND,
    class: &str,
    text: &str,
    style: u32,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    id: usize,
) -> HWND {
    let c = wide(class);
    let t = wide(text);
    CreateWindowExW(
        0,
        c.as_ptr(),
        t.as_ptr(),
        WS_CHILD | WS_VISIBLE | style,
        x,
        y,
        w,
        h,
        parent,
        id as HMENU,
        GetModuleHandleW(std::ptr::null()),
        std::ptr::null(),
    )
}
struct Form {
    low: HWND,
    threshold: HWND,
    full: HWND,
    interval: HWND,
    autostart: HWND,
    feature05: HWND,
    aliases: Vec<(String, HWND)>,
}
pub struct Win32Settings {
    hwnd: HWND,
    form: Option<Form>,
    base: AppConfig,
}
impl Default for Win32Settings {
    fn default() -> Self {
        Self {
            hwnd: std::ptr::null_mut(),
            form: None,
            base: AppConfig::default(),
        }
    }
}
impl Win32Settings {
    pub fn open(&mut self, cfg: &AppConfig) {
        self.open_for_devices(cfg, &[]);
    }
    pub fn open_for_devices(&mut self, cfg: &AppConfig, devices: &[DeviceDescriptor]) {
        if !self.hwnd.is_null() && unsafe { IsWindow(self.hwnd) } != 0 {
            unsafe {
                ShowWindow(self.hwnd, SW_SHOWNORMAL);
                SetForegroundWindow(self.hwnd);
            }
            return;
        }
        self.base = cfg.clone();
        for id in self.base.known_devices.keys() {
            self.base.device_aliases.entry(id.clone()).or_default();
        }
        for d in devices {
            self.base.device_aliases.entry(d.id.clone()).or_default();
        }
        unsafe {
            let name = wide("HardwareBatterySettings");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(proc),
                hInstance: GetModuleHandleW(std::ptr::null()),
                lpszClassName: name.as_ptr(),
                ..Default::default()
            };
            RegisterClassW(&wc);
            self.hwnd = CreateWindowExW(
                WS_EX_DLGMODALFRAME,
                name.as_ptr(),
                wide("Configurações...").as_ptr(),
                WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU,
                200,
                160,
                520,
                470,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                GetModuleHandleW(std::ptr::null()),
                std::ptr::null(),
            );
            if self.hwnd.is_null() {
                return;
            }
            let icons = Box::new(SettingsIcons {
                small: std::ptr::null_mut(),
                large: std::ptr::null_mut(),
            });
            SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, Box::into_raw(icons) as isize);
            apply_window_icons(self.hwnd, GetDpiForWindow(self.hwnd).max(96));
            let mut y = 14;
            let low = control(
                self.hwnd,
                "BUTTON",
                "Alertar quando a bateria estiver baixa",
                BS_AUTOCHECKBOX as u32,
                16,
                y,
                340,
                24,
                10,
            );
            SendMessageW(
                low,
                BM_SETCHECK,
                if cfg.low_battery_enabled { 1 } else { 0 },
                0,
            );
            y += 34;
            control(
                self.hwnd,
                "STATIC",
                "Limite de bateria baixa (%)",
                0,
                34,
                y,
                210,
                22,
                11,
            );
            let threshold = control(
                self.hwnd,
                "EDIT",
                &cfg.low_battery_percent.to_string(),
                WS_BORDER | ES_NUMBER as u32,
                250,
                y - 2,
                70,
                24,
                12,
            );
            y += 36;
            let full = control(
                self.hwnd,
                "BUTTON",
                "Alertar ao completar a carga",
                BS_AUTOCHECKBOX as u32,
                16,
                y,
                340,
                24,
                13,
            );
            SendMessageW(
                full,
                BM_SETCHECK,
                if cfg.full_battery_enabled { 1 } else { 0 },
                0,
            );
            y += 34;
            control(
                self.hwnd,
                "STATIC",
                "Intervalo de consulta (s)",
                0,
                34,
                y,
                210,
                22,
                14,
            );
            let interval = control(
                self.hwnd,
                "EDIT",
                &cfg.poll_interval_seconds.to_string(),
                WS_BORDER | ES_NUMBER as u32,
                250,
                y - 2,
                70,
                24,
                15,
            );
            y += 36;
            let autostart = control(
                self.hwnd,
                "BUTTON",
                "Iniciar com o Windows",
                BS_AUTOCHECKBOX as u32,
                16,
                y,
                300,
                24,
                16,
            );
            SendMessageW(autostart, BM_SETCHECK, if cfg.autostart { 1 } else { 0 }, 0);
            y += 34;
            let feature05 = control(
                self.hwnd,
                "BUTTON",
                "DualSense Bluetooth: GET_FEATURE 05",
                BS_AUTOCHECKBOX as u32,
                16,
                y,
                380,
                24,
                17,
            );
            SendMessageW(
                feature05,
                BM_SETCHECK,
                if cfg.dualsense_bt_feature05_enabled {
                    1
                } else {
                    0
                },
                0,
            );
            y += 34;
            control(
                self.hwnd,
                "STATIC",
                "Dispositivos (Renomear): ID estável · vazio restaura padrão",
                0,
                16,
                y,
                470,
                22,
                18,
            );
            y += 24;
            let mut aliases = Vec::new();
            for (id, alias) in &self.base.device_aliases {
                if y > 340 {
                    break;
                }
                let default_name = self
                    .base
                    .known_devices
                    .get(id)
                    .map(|d| d.default_name.as_str())
                    .unwrap_or("Dispositivo");
                control(self.hwnd, "STATIC", default_name, 0, 18, y, 260, 22, 0);
                let edit = control(self.hwnd, "EDIT", alias, WS_BORDER, 280, y - 2, 200, 24, 0);
                aliases.push((id.clone(), edit));
                y += 28
            }
            control(
                self.hwnd,
                "BUTTON",
                "Salvar",
                BS_DEFPUSHBUTTON as u32,
                300,
                390,
                90,
                28,
                1,
            );
            control(self.hwnd, "BUTTON", "Cancelar", 0, 395, 390, 90, 28, 2);
            self.form = Some(Form {
                low,
                threshold,
                full,
                interval,
                autostart,
                feature05,
                aliases,
            });
            ShowWindow(self.hwnd, SW_SHOWNORMAL);
            SetForegroundWindow(self.hwnd);
        }
    }
    pub fn collect(&self) -> Result<AppConfig, &'static str> {
        let Some(f) = &self.form else {
            return Err("settings form unavailable");
        };
        unsafe {
            let read = |h: HWND| {
                let mut b = [0u16; 64];
                let n = GetWindowTextW(h, b.as_mut_ptr(), b.len() as i32);
                String::from_utf16_lossy(&b[..n as usize])
            };
            let checked = |h| SendMessageW(h, BM_GETCHECK, 0, 0) == 1;
            let mut c = self.base.clone();
            c.low_battery_enabled = checked(f.low);
            c.full_battery_enabled = checked(f.full);
            c.autostart = checked(f.autostart);
            c.dualsense_bt_feature05_enabled = checked(f.feature05);
            c.low_battery_percent = read(f.threshold).parse().map_err(|_| "limite inválido")?;
            c.poll_interval_seconds = read(f.interval).parse().map_err(|_| "intervalo inválido")?;
            for (id, h) in &f.aliases {
                let v = read(*h);
                if v.trim().is_empty() {
                    c.device_aliases.remove(id);
                } else {
                    c.device_aliases.insert(id.clone(), v);
                }
            }
            c.validate()?;
            Ok(c)
        }
    }
    pub fn close(&mut self) {
        if !self.hwnd.is_null() {
            unsafe {
                DestroyWindow(self.hwnd);
            }
            self.hwnd = std::ptr::null_mut();
            self.form = None
        }
    }
}
impl SettingsUiPort for Win32Settings {
    fn open_or_focus(&mut self, m: &AppConfig) {
        self.open(m)
    }
    fn show_error(&mut self, error: &str) {
        let body = wide(error);
        let title = wide("Hardware Battery · Configurações");
        unsafe {
            MessageBoxW(
                self.hwnd,
                body.as_ptr(),
                title.as_ptr(),
                MB_OK | MB_ICONERROR,
            );
            if !self.hwnd.is_null() {
                ShowWindow(self.hwnd, SW_SHOWNORMAL);
                SetForegroundWindow(self.hwnd);
            }
        }
    }
    fn close(&mut self) {
        self.close()
    }
}
