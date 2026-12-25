use crate::ports::{HidInterface, HidTransportPort, PortError, PortErrorKind, Report};
use std::{
    collections::HashMap,
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Devices::{
        DeviceAndDriverInstallation::{
            SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInterfaces, SetupDiGetClassDevsW,
            SetupDiGetDeviceInterfaceDetailW, DIGCF_DEVICEINTERFACE, DIGCF_PRESENT, HDEVINFO,
            SP_DEVICE_INTERFACE_DATA, SP_DEVICE_INTERFACE_DETAIL_DATA_W,
        },
        HumanInterfaceDevice::{
            HidD_FreePreparsedData, HidD_GetAttributes, HidD_GetPreparsedData,
            HidD_GetSerialNumberString, HidP_GetCaps, GUID_DEVINTERFACE_HID, HIDD_ATTRIBUTES,
            HIDP_CAPS,
        },
    },
    Foundation::{
        CloseHandle, GetLastError, ERROR_IO_PENDING, GENERIC_READ, GENERIC_WRITE, HANDLE,
        INVALID_HANDLE_VALUE, WAIT_OBJECT_0, WAIT_TIMEOUT,
    },
    Storage::FileSystem::{
        CreateFileW, ReadFile, WriteFile, FILE_ATTRIBUTE_NORMAL, FILE_FLAG_OVERLAPPED,
        FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    },
    System::{
        SystemInformation::GetTickCount64,
        Threading::{CreateEventW, WaitForSingleObject},
        IO::{CancelIoEx, DeviceIoControl, GetOverlappedResult, OVERLAPPED},
    },
};
#[derive(Default)]
pub struct WindowsHidTransport {
    paths: HashMap<String, Vec<u16>>,
}

fn io_error(op: &'static str, retryable: bool) -> PortError {
    PortError {
        kind: PortErrorKind::Io,
        operation: op,
        retryable,
    }
}
fn timeout() -> PortError {
    PortError {
        kind: PortErrorKind::Timeout,
        operation: "HID I/O deadline",
        retryable: true,
    }
}
struct InfoSet(HDEVINFO);
impl Drop for InfoSet {
    fn drop(&mut self) {
        unsafe {
            SetupDiDestroyDeviceInfoList(self.0);
        }
    }
}
struct Handle(HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
fn open(path: &[u16]) -> Result<Handle, PortError> {
    let h = unsafe {
        CreateFileW(
            path.as_ptr(),
            GENERIC_READ | GENERIC_WRITE,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            null(),
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL | FILE_FLAG_OVERLAPPED,
            null_mut(),
        )
    };
    if h == INVALID_HANDLE_VALUE {
        Err(io_error("open HID interface", true))
    } else {
        Ok(Handle(h))
    }
}
fn stable_token(value: &[u16]) -> String {
    let mut hash = 0xcbf29ce484222325u64;
    for unit in value.iter().copied().take_while(|u| *u != 0) {
        for byte in unit.to_le_bytes() {
            hash ^= byte as u64;
            hash = hash.wrapping_mul(0x100000001b3);
        }
    }
    format!("hid-{hash:016x}")
}
fn remaining(deadline: u64) -> Result<u32, PortError> {
    let now = unsafe { GetTickCount64() };
    if deadline <= now {
        return Err(timeout());
    }
    Ok((deadline - now).min(3000) as u32)
}
unsafe fn io(
    handle: HANDLE,
    buffer: &mut [u8],
    write: bool,
    deadline: u64,
) -> Result<usize, PortError> {
    let evt = CreateEventW(null(), 1, 0, null());
    if evt.is_null() {
        return Err(io_error("CreateEventW", true));
    }
    let _evt = Handle(evt);
    let mut ov: OVERLAPPED = zeroed();
    ov.hEvent = evt;
    let mut transferred = 0u32;
    let ok = if write {
        WriteFile(
            handle,
            buffer.as_ptr(),
            buffer.len().min(u32::MAX as usize) as u32,
            &mut transferred,
            &mut ov,
        )
    } else {
        ReadFile(
            handle,
            buffer.as_mut_ptr(),
            buffer.len().min(u32::MAX as usize) as u32,
            &mut transferred,
            &mut ov,
        )
    };
    if ok == 0 && GetLastError() != ERROR_IO_PENDING {
        return Err(io_error(if write { "WriteFile" } else { "ReadFile" }, true));
    }
    let wait = match remaining(deadline) {
        Ok(ms) => WaitForSingleObject(evt, ms),
        Err(e) => {
            CancelIoEx(handle, &ov);
            let mut drain = 0;
            let _ = GetOverlappedResult(handle, &ov, &mut drain, 1);
            return Err(e);
        }
    };
    if wait == WAIT_TIMEOUT {
        CancelIoEx(handle, &ov);
        let mut drain = 0;
        let _ = GetOverlappedResult(handle, &ov, &mut drain, 1);
        return Err(timeout());
    }
    if wait != WAIT_OBJECT_0 {
        CancelIoEx(handle, &ov);
        let mut drain = 0;
        let _ = GetOverlappedResult(handle, &ov, &mut drain, 1);
        return Err(io_error("WaitForSingleObject", true));
    }
    if GetOverlappedResult(handle, &ov, &mut transferred, 0) == 0 {
        return Err(io_error("GetOverlappedResult", true));
    }
    Ok(transferred as usize)
}
unsafe fn get_feature_io(
    handle: HANDLE,
    report: &mut [u8],
    deadline: u64,
) -> Result<(), PortError> {
    const IOCTL_HID_GET_FEATURE: u32 = (0x0b << 16) | (100 << 2) | 2;
    let evt = CreateEventW(null(), 1, 0, null());
    if evt.is_null() {
        return Err(io_error("CreateEventW feature", true));
    }
    let _evt = Handle(evt);
    let mut ov: OVERLAPPED = zeroed();
    ov.hEvent = evt;
    let mut transferred = 0u32;
    let ok = DeviceIoControl(
        handle,
        IOCTL_HID_GET_FEATURE,
        null(),
        0,
        report.as_mut_ptr().cast(),
        report.len() as u32,
        &mut transferred,
        &mut ov,
    );
    if ok == 0 && GetLastError() != ERROR_IO_PENDING {
        return Err(io_error("DeviceIoControl HID feature", true));
    }
    let wait = match remaining(deadline) {
        Ok(ms) => WaitForSingleObject(evt, ms),
        Err(e) => {
            CancelIoEx(handle, &ov);
            let mut n = 0;
            let _ = GetOverlappedResult(handle, &ov, &mut n, 1);
            return Err(e);
        }
    };
    if wait == WAIT_TIMEOUT {
        CancelIoEx(handle, &ov);
        let mut n = 0;
        let _ = GetOverlappedResult(handle, &ov, &mut n, 1);
        return Err(timeout());
    }
    if wait != WAIT_OBJECT_0 {
        CancelIoEx(handle, &ov);
        let mut n = 0;
        let _ = GetOverlappedResult(handle, &ov, &mut n, 1);
        return Err(io_error("WaitForSingleObject feature", true));
    }
    if GetOverlappedResult(handle, &ov, &mut transferred, 0) == 0 {
        return Err(io_error("GetOverlappedResult feature", true));
    }
    if transferred as usize > report.len() {
        return Err(io_error("HID feature result length", false));
    }
    Ok(())
}

impl HidTransportPort for WindowsHidTransport {
    fn enumerate(&mut self, _deadline: u64) -> Result<Vec<HidInterface>, PortError> {
        unsafe {
            let set = SetupDiGetClassDevsW(
                &GUID_DEVINTERFACE_HID,
                null(),
                null_mut(),
                DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
            );
            if set == INVALID_HANDLE_VALUE as isize {
                return Err(io_error("SetupDiGetClassDevsW", true));
            }
            let _set = InfoSet(set);
            let mut out = Vec::new();
            let mut paths = HashMap::new();
            for index in 0..4096u32 {
                let mut it: SP_DEVICE_INTERFACE_DATA = zeroed();
                it.cbSize = size_of::<SP_DEVICE_INTERFACE_DATA>() as u32;
                if SetupDiEnumDeviceInterfaces(set, null(), &GUID_DEVINTERFACE_HID, index, &mut it)
                    == 0
                {
                    if GetLastError() == 259 {
                        break;
                    }
                    continue;
                }
                let mut required = 0;
                let _ = SetupDiGetDeviceInterfaceDetailW(
                    set,
                    &it,
                    null_mut(),
                    0,
                    &mut required,
                    null_mut(),
                );
                if !(8..=65536).contains(&required) {
                    continue;
                }
                let mut aligned = vec![0u32; (required as usize).div_ceil(4)];
                let detail = aligned
                    .as_mut_ptr()
                    .cast::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>();
                (*detail).cbSize = 8;
                if SetupDiGetDeviceInterfaceDetailW(
                    set,
                    &it,
                    detail,
                    required,
                    &mut required,
                    null_mut(),
                ) == 0
                {
                    continue;
                }
                let ptr = detail.cast::<u16>().add(2);
                let limit = (required as usize / 2).saturating_sub(2);
                let mut n = 0;
                while n < limit && *ptr.add(n) != 0 {
                    n += 1
                }
                let path = std::slice::from_raw_parts(ptr, n)
                    .iter()
                    .copied()
                    .chain([0])
                    .collect::<Vec<_>>();
                let h = CreateFileW(
                    path.as_ptr(),
                    0,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    null(),
                    OPEN_EXISTING,
                    FILE_ATTRIBUTE_NORMAL,
                    null_mut(),
                );
                if h == INVALID_HANDLE_VALUE {
                    continue;
                }
                let _h = Handle(h);
                let mut a = HIDD_ATTRIBUTES {
                    Size: size_of::<HIDD_ATTRIBUTES>() as u32,
                    ..Default::default()
                };
                if !HidD_GetAttributes(h, &mut a) {
                    continue;
                }
                let mut serial = [0u16; 256];
                let serial_present = HidD_GetSerialNumberString(
                    h,
                    serial.as_mut_ptr().cast(),
                    (serial.len() * size_of::<u16>()) as u32,
                );
                let stable_source = if serial_present && serial[0] != 0 {
                    serial.as_slice()
                } else {
                    path.as_slice()
                };
                let stable_id = stable_token(stable_source);
                let mut prep = 0isize;
                if !HidD_GetPreparsedData(h, &mut prep) {
                    continue;
                }
                let mut caps = HIDP_CAPS::default();
                let status = HidP_GetCaps(prep, &mut caps);
                HidD_FreePreparsedData(prep);
                if status < 0 {
                    continue;
                }
                let key = format!("hid:{:04x}:{:04x}:{}", a.VendorID, a.ProductID, index);
                paths.insert(key.clone(), path.clone());
                out.push(HidInterface {
                    key,
                    stable_id,
                    vid: a.VendorID,
                    pid: a.ProductID,
                    usage_page: caps.UsagePage,
                    usage: caps.Usage,
                    input_len: caps.InputReportByteLength as usize,
                    output_len: caps.OutputReportByteLength as usize,
                    feature_len: caps.FeatureReportByteLength as usize,
                    transport: {
                        let path_text = String::from_utf16_lossy(&path);
                        let upper = path_text.to_ascii_uppercase();
                        if upper.contains("BTHENUM")
                            || upper.contains("BTHLE")
                            || upper.contains("BLUETOOTH")
                        {
                            "Bluetooth".into()
                        } else if upper.contains("USB") {
                            "Usb".into()
                        } else {
                            "Unknown".into()
                        }
                    },
                });
            }
            self.paths = paths;
            Ok(out)
        }
    }
    fn read_input(&mut self, key: &str, deadline: u64) -> Result<Report, PortError> {
        let path = self.paths.get(key).ok_or(PortError {
            kind: PortErrorKind::Disconnected,
            operation: "HID interface lookup",
            retryable: true,
        })?;
        let h = open(path)?;
        let mut buf = vec![0u8; 512];
        let n = unsafe { io(h.0, &mut buf, false, deadline) }?;
        buf.truncate(n);
        Ok(Report(buf))
    }
    fn query_output(
        &mut self,
        key: &str,
        request: &[u8],
        deadline: u64,
    ) -> Result<Report, PortError> {
        let path = self.paths.get(key).ok_or(PortError {
            kind: PortErrorKind::Disconnected,
            operation: "HID interface lookup",
            retryable: true,
        })?;
        let h = open(path)?;
        let mut out = request.to_vec();
        unsafe { io(h.0, &mut out, true, deadline) }?;
        let mut response = vec![0; 4096];
        let n = unsafe { io(h.0, &mut response, false, deadline) }?;
        response.truncate(n);
        Ok(Report(response))
    }
    fn get_feature(
        &mut self,
        key: &str,
        id: u8,
        len: usize,
        deadline: u64,
    ) -> Result<Report, PortError> {
        let _ = remaining(deadline)?;
        let path = self.paths.get(key).ok_or(PortError {
            kind: PortErrorKind::Disconnected,
            operation: "HID interface lookup",
            retryable: true,
        })?;
        let h = open(path)?;
        if len == 0 || len > 4096 {
            return Err(PortError {
                kind: PortErrorKind::InvalidFrame,
                operation: "HID feature length",
                retryable: false,
            });
        }
        let mut report = vec![0u8; len];
        report[0] = id;
        unsafe {
            get_feature_io(h.0, &mut report, deadline)?;
        }
        Ok(Report(report))
    }
}
