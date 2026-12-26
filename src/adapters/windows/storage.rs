use crate::ports::{PortError, PortErrorKind};
use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf};
use windows_sys::core::PWSTR;
use windows_sys::Win32::{
    Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE},
    Storage::FileSystem::{MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH},
    System::Com::CoTaskMemFree,
    System::Threading::CreateMutexW,
    UI::Shell::{FOLDERID_RoamingAppData, SHGetKnownFolderPath},
};
fn err(op: &'static str) -> PortError {
    PortError {
        kind: PortErrorKind::Io,
        operation: op,
        retryable: true,
    }
}
pub fn config_path() -> Result<PathBuf, PortError> {
    unsafe {
        let mut raw: PWSTR = std::ptr::null_mut();
        let hr = SHGetKnownFolderPath(&FOLDERID_RoamingAppData, 0, std::ptr::null_mut(), &mut raw);
        if hr < 0 || raw.is_null() {
            return Err(err("SHGetKnownFolderPath"));
        }
        let mut n = 0usize;
        while *raw.add(n) != 0 {
            n += 1
        }
        let path = OsString::from_wide(std::slice::from_raw_parts(raw, n));
        CoTaskMemFree(raw.cast());
        Ok(PathBuf::from(path)
            .join("hardware-battery")
            .join("config.toml"))
    }
}
pub fn promote_temp(temp: &std::path::Path, dest: &std::path::Path) -> Result<(), PortError> {
    use std::os::windows::ffi::OsStrExt;
    let src = temp
        .as_os_str()
        .encode_wide()
        .chain([0])
        .collect::<Vec<_>>();
    let dst = dest
        .as_os_str()
        .encode_wide()
        .chain([0])
        .collect::<Vec<_>>();
    let flags = MOVEFILE_WRITE_THROUGH
        | if dest.exists() {
            MOVEFILE_REPLACE_EXISTING
        } else {
            0
        };
    if unsafe { MoveFileExW(src.as_ptr(), dst.as_ptr(), flags) } == 0 {
        Err(err("MoveFileExW config promotion"))
    } else {
        Ok(())
    }
}
pub struct SingleInstance {
    handle: HANDLE,
}
impl SingleInstance {
    pub fn acquire() -> Result<Option<Self>, PortError> {
        let name = "Local\\HardwareBattery.Singleton.v1"
            .encode_utf16()
            .chain([0])
            .collect::<Vec<_>>();
        let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
        if handle.is_null() {
            return Err(err("CreateMutexW"));
        }
        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            unsafe {
                CloseHandle(handle);
            }
            return Ok(None);
        }
        Ok(Some(Self { handle }))
    }
}
impl Drop for SingleInstance {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.handle);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::SingleInstance;

    #[test]
    fn single_instance_rejects_second_owner_and_releases_on_drop() {
        let first = SingleInstance::acquire()
            .expect("first mutex acquisition should succeed")
            .expect("no earlier instance should be active");
        assert!(SingleInstance::acquire()
            .expect("second acquisition should be observable")
            .is_none());
        drop(first);
        assert!(SingleInstance::acquire()
            .expect("mutex should be reacquirable after Drop")
            .is_some());
    }
}
