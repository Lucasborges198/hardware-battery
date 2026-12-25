use crate::ports::{HidInterface, HidTransportPort, PortError, PortErrorKind, Report};
use std::{
    mem::size_of,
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
            HidD_FreePreparsedData, HidD_GetAttributes, HidD_GetPreparsedData, HidP_GetCaps,
            GUID_DEVINTERFACE_HID, HIDD_ATTRIBUTES, HIDP_CAPS,
        },
    },
    Foundation::{CloseHandle, GetLastError, HANDLE, INVALID_HANDLE_VALUE},
    Storage::FileSystem::{
        CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    },
};
pub struct WindowsHidTransport;
fn error(op: &'static str) -> PortError {
    PortError {
        kind: PortErrorKind::Io,
        operation: op,
        retryable: true,
    }
}
struct DeviceInfoSet(HDEVINFO);
impl Drop for DeviceInfoSet {
    fn drop(&mut self) {
        unsafe {
            SetupDiDestroyDeviceInfoList(self.0);
        }
    }
}
struct HidHandle(HANDLE);
impl Drop for HidHandle {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
impl HidTransportPort for WindowsHidTransport {
    fn enumerate(&mut self, _deadline_ms: u64) -> Result<Vec<HidInterface>, PortError> {
        unsafe {
            let set = SetupDiGetClassDevsW(
                &GUID_DEVINTERFACE_HID,
                null(),
                null_mut(),
                DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
            );
            if set == INVALID_HANDLE_VALUE as isize {
                return Err(error("SetupDiGetClassDevsW"));
            }
            let _set = DeviceInfoSet(set);
            let mut out = Vec::new();
            for index in 0..4096u32 {
                let mut interface: SP_DEVICE_INTERFACE_DATA = std::mem::zeroed();
                interface.cbSize = size_of::<SP_DEVICE_INTERFACE_DATA>() as u32;
                if SetupDiEnumDeviceInterfaces(
                    set,
                    null(),
                    &GUID_DEVINTERFACE_HID,
                    index,
                    &mut interface,
                ) == 0
                {
                    if GetLastError() == 259 {
                        break;
                    } else {
                        continue;
                    }
                }
                let mut required = 0u32;
                let _ = SetupDiGetDeviceInterfaceDetailW(
                    set,
                    &interface,
                    null_mut(),
                    0,
                    &mut required,
                    null_mut(),
                );
                if !(8..=65536).contains(&required) {
                    continue;
                }
                let words = (required as usize).div_ceil(4);
                let mut aligned = vec![0u32; words];
                let detail = aligned
                    .as_mut_ptr()
                    .cast::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>();
                (*detail).cbSize = 8;
                let ok = SetupDiGetDeviceInterfaceDetailW(
                    set,
                    &interface,
                    detail,
                    required,
                    &mut required,
                    null_mut(),
                );
                if ok == 0 {
                    continue;
                }
                let path_ptr = detail.cast::<u16>().add(2);
                let max = (required as usize / 2).saturating_sub(2);
                let mut path_len = 0;
                while path_len < max && *path_ptr.add(path_len) != 0 {
                    path_len += 1
                }
                let path = std::slice::from_raw_parts(path_ptr, path_len)
                    .iter()
                    .copied()
                    .chain(std::iter::once(0))
                    .collect::<Vec<_>>();
                let handle = CreateFileW(
                    path.as_ptr(),
                    0,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    null(),
                    OPEN_EXISTING,
                    FILE_ATTRIBUTE_NORMAL,
                    null_mut(),
                );
                if handle == INVALID_HANDLE_VALUE {
                    continue;
                }
                let _handle = HidHandle(handle);
                let mut attr = HIDD_ATTRIBUTES {
                    Size: size_of::<HIDD_ATTRIBUTES>() as u32,
                    ..Default::default()
                };
                if !HidD_GetAttributes(handle, &mut attr) {
                    continue;
                }
                let mut prep: isize = 0;
                if !HidD_GetPreparsedData(handle, &mut prep) {
                    continue;
                }
                let mut caps = HIDP_CAPS::default();
                let status = HidP_GetCaps(prep, &mut caps);
                HidD_FreePreparsedData(prep);
                if status < 0 {
                    continue;
                }
                out.push(HidInterface {
                    key: format!("hid:{:04x}:{:04x}:{}", attr.VendorID, attr.ProductID, index),
                    vid: attr.VendorID,
                    pid: attr.ProductID,
                    usage_page: caps.UsagePage,
                    usage: caps.Usage,
                    input_len: caps.InputReportByteLength as usize,
                    output_len: caps.OutputReportByteLength as usize,
                    feature_len: caps.FeatureReportByteLength as usize,
                    transport: "Unknown".into(),
                });
            }
            Ok(out)
        }
    }
    fn read_input(&mut self, _key: &str, _deadline_ms: u64) -> Result<Report, PortError> {
        Err(PortError {
            kind: PortErrorKind::Unsupported,
            operation: "HID input lookup not connected",
            retryable: false,
        })
    }
    fn query_output(
        &mut self,
        _key: &str,
        _request: &[u8],
        _deadline_ms: u64,
    ) -> Result<Report, PortError> {
        Err(PortError {
            kind: PortErrorKind::Unsupported,
            operation: "HID output lookup not connected",
            retryable: false,
        })
    }
    fn get_feature(
        &mut self,
        _key: &str,
        _id: u8,
        _len: usize,
        _deadline_ms: u64,
    ) -> Result<Report, PortError> {
        Err(PortError {
            kind: PortErrorKind::Unsupported,
            operation: "HID feature lookup not connected",
            retryable: false,
        })
    }
}
