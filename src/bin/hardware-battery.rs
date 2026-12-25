#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "--probe") {
        if args.len() != 1 {
            eprintln!("Uso: hardware-battery.exe [--probe]");
            std::process::exit(2)
        }
        #[cfg(windows)]
        {
            use windows_sys::Win32::{
                Storage::FileSystem::{GetFileType, FILE_TYPE_CHAR},
                System::Console::{
                    AttachConsole, GetStdHandle, ATTACH_PARENT_PROCESS, STD_ERROR_HANDLE,
                    STD_OUTPUT_HANDLE,
                },
            };
            let stdout = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) };
            let stderr = unsafe { GetStdHandle(STD_ERROR_HANDLE) };
            let unredirected = unsafe {
                GetFileType(stdout) == FILE_TYPE_CHAR && GetFileType(stderr) == FILE_TYPE_CHAR
            };
            if unredirected {
                unsafe {
                    let _ = AttachConsole(ATTACH_PARENT_PROCESS);
                }
            }
            let mut hid = hardware_battery::adapters::windows::hid::WindowsHidTransport::default();
            let mut xi = hardware_battery::adapters::windows::xinput::WindowsXInputTransport;
            match hardware_battery::adapters::probe::render(
                &mut hid,
                &mut xi,
                unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount64() } + 250,
            ) {
                Ok((text, partial)) => {
                    print!("{text}");
                    std::process::exit(if partial { 1 } else { 0 })
                }
                Err(_) => std::process::exit(1),
            }
        }
        #[cfg(not(windows))]
        {
            println!("Hardware Battery · Probe\nProbe exige Windows.");
            std::process::exit(1)
        }
    }
    if !args.is_empty() {
        eprintln!("Uso: hardware-battery.exe [--probe]");
        std::process::exit(2)
    }
    #[cfg(not(windows))]
    {
        eprintln!("Hardware Battery requer Windows 10/11.");
        std::process::exit(1)
    }
    #[cfg(windows)]
    {
        eprintln!("Interface da bandeja ainda não conectada.");
        std::process::exit(1)
    }
}
