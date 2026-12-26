use crate::ports::{AutostartPort, PortError, PortErrorKind};
use windows_sys::Win32::{
    Foundation::ERROR_FILE_NOT_FOUND,
    System::{
        LibraryLoader::GetModuleFileNameW,
        Registry::{
            RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegQueryValueExW, RegSetValueExW, HKEY,
            HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ,
        },
    },
};
const SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const VALUE: &str = "HardwareBattery";
fn err(op: &'static str) -> PortError {
    PortError {
        kind: PortErrorKind::Io,
        operation: op,
        retryable: true,
    }
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
struct Key(HKEY);
impl Drop for Key {
    fn drop(&mut self) {
        unsafe {
            RegCloseKey(self.0);
        }
    }
}
pub struct WindowsAutostart;
impl WindowsAutostart {
    fn current_command() -> Result<String, PortError> {
        let mut buf = [0u16; 32768];
        let n =
            unsafe { GetModuleFileNameW(std::ptr::null_mut(), buf.as_mut_ptr(), buf.len() as u32) }
                as usize;
        if n == 0 || n >= buf.len() {
            return Err(err("get executable path"));
        }
        let path = String::from_utf16(&buf[..n]).map_err(|_| err("decode executable path"))?;
        let command = format!("\"{path}\"");
        if command.encode_utf16().count() > 260 {
            return Err(PortError {
                kind: PortErrorKind::InvalidFrame,
                operation: "autostart path too long",
                retryable: false,
            });
        }
        Ok(command)
    }

    /// Keeps an enabled Run value pointed at this executable after a move.
    pub fn ensure_enabled_path(&mut self) -> Result<bool, PortError> {
        let command = Self::current_command()?;
        if matches!(Self::read(), Ok(Some(current)) if current == command) {
            return Ok(true);
        }
        self.set_enabled(true)
    }

    fn open(create: bool) -> Result<Key, PortError> {
        let path = wide(SUBKEY);
        let mut key = std::ptr::null_mut();
        let rc = unsafe {
            if create {
                RegCreateKeyExW(
                    HKEY_CURRENT_USER,
                    path.as_ptr(),
                    0,
                    std::ptr::null(),
                    0,
                    KEY_QUERY_VALUE | KEY_SET_VALUE,
                    std::ptr::null(),
                    &mut key,
                    std::ptr::null_mut(),
                )
            } else {
                windows_sys::Win32::System::Registry::RegOpenKeyExW(
                    HKEY_CURRENT_USER,
                    path.as_ptr(),
                    0,
                    KEY_QUERY_VALUE,
                    &mut key,
                )
            }
        };
        if rc != 0 {
            Err(err("open autostart registry key"))
        } else {
            Ok(Key(key))
        }
    }
    fn read() -> Result<Option<String>, PortError> {
        let key = Self::open(false)?;
        let name = wide(VALUE);
        let mut kind = 0;
        let mut len = 0;
        let rc = unsafe {
            RegQueryValueExW(
                key.0,
                name.as_ptr(),
                std::ptr::null(),
                &mut kind,
                std::ptr::null_mut(),
                &mut len,
            )
        };
        if rc == ERROR_FILE_NOT_FOUND {
            return Ok(None);
        }
        if rc != 0 || kind != REG_SZ || !(2..=65536).contains(&len) {
            return Err(err("read autostart registry value"));
        }
        let mut data = vec![0u8; len as usize];
        let rc = unsafe {
            RegQueryValueExW(
                key.0,
                name.as_ptr(),
                std::ptr::null(),
                &mut kind,
                data.as_mut_ptr(),
                &mut len,
            )
        };
        if rc != 0 {
            return Err(err("read autostart registry value"));
        }
        #[allow(unknown_lints, clippy::chunks_exact_to_as_chunks)]
        let words = data[..len as usize]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .take_while(|c| *c != 0)
            .collect::<Vec<_>>();
        Ok(Some(String::from_utf16_lossy(&words)))
    }
    fn write_raw(value: Option<&str>) -> Result<(), PortError> {
        let key = Self::open(true)?;
        let name = wide(VALUE);
        if let Some(value) = value {
            let mut data = value
                .encode_utf16()
                .chain([0])
                .flat_map(u16::to_le_bytes)
                .collect::<Vec<_>>();
            let rc = unsafe {
                RegSetValueExW(
                    key.0,
                    name.as_ptr(),
                    0,
                    REG_SZ,
                    data.as_mut_ptr(),
                    data.len() as u32,
                )
            };
            if rc != 0 {
                return Err(err("restore autostart registry value"));
            }
        } else {
            let rc = unsafe { RegDeleteValueW(key.0, name.as_ptr()) };
            if rc != 0 && rc != ERROR_FILE_NOT_FOUND {
                return Err(err("restore autostart registry value"));
            }
        }
        if Self::read()?.as_deref() != value {
            return Err(err("verify autostart compensation"));
        }
        Ok(())
    }
    pub fn set_enabled_with_config<F>(&mut self, enabled: bool, save: F) -> Result<(), PortError>
    where
        F: FnOnce() -> Result<(), PortError>,
    {
        let before = Self::read()?;
        self.set_enabled(enabled)?;
        let written = Self::read()?;
        if let Err(error) = save() {
            if Self::read()? == written {
                Self::write_raw(before.as_deref())?;
            }
            return Err(error);
        }
        Ok(())
    }
}
impl AutostartPort for WindowsAutostart {
    fn status(&self) -> Result<bool, PortError> {
        Ok(Self::read()?.is_some())
    }
    fn set_enabled(&mut self, enabled: bool) -> Result<bool, PortError> {
        let key = Self::open(true)?;
        let name = wide(VALUE);
        if enabled {
            let command = Self::current_command()?;
            let mut data = command
                .encode_utf16()
                .chain([0])
                .flat_map(u16::to_le_bytes)
                .collect::<Vec<_>>();
            let rc = unsafe {
                RegSetValueExW(
                    key.0,
                    name.as_ptr(),
                    0,
                    REG_SZ,
                    data.as_mut_ptr(),
                    data.len() as u32,
                )
            };
            if rc != 0 {
                return Err(err("write autostart registry value"));
            }
        } else {
            let rc = unsafe { RegDeleteValueW(key.0, name.as_ptr()) };
            if rc != 0 && rc != ERROR_FILE_NOT_FOUND {
                return Err(err("delete autostart registry value"));
            }
        }
        let actual = Self::read()?.is_some();
        if actual != enabled {
            return Err(err("verify autostart registry value"));
        }
        Ok(actual)
    }
}
