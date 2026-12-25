#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#[cfg(windows)]
use std::io::IsTerminal;
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--probe") {
        #[cfg(windows)]
        {
            if !std::io::stdout().is_terminal() {
                use windows_sys::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
                unsafe {
                    let _ = AttachConsole(ATTACH_PARENT_PROCESS);
                }
            }
        }
        println!("Hardware Battery · Probe\nProbe Windows indisponível nesta compilação inicial.");
        std::process::exit(1);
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
        eprintln!("Interface da bandeja ainda não está conectada.");
        std::process::exit(1);
    }
}
