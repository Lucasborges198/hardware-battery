#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if hardware_battery::adapters::probe::classify_args(&args)
        == hardware_battery::adapters::probe::LaunchMode::Probe
    {
        #[cfg(windows)]
        {
            if !ensure_probe_stdout() {
                std::process::exit(1);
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
                    std::process::exit(hardware_battery::adapters::probe::exit_code(partial))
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
    if hardware_battery::adapters::probe::classify_args(&args)
        == hardware_battery::adapters::probe::LaunchMode::Invalid
    {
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
        if let Err(code) = resident() {
            std::process::exit(code);
        }
    }
}

#[cfg(windows)]
fn ensure_probe_stdout() -> bool {
    use windows_sys::Win32::{
        Foundation::{GENERIC_WRITE, INVALID_HANDLE_VALUE},
        Storage::FileSystem::{
            CreateFileW, GetFileType, FILE_SHARE_READ, FILE_SHARE_WRITE, FILE_TYPE_UNKNOWN,
            OPEN_EXISTING,
        },
        System::Console::{
            AttachConsole, GetStdHandle, SetStdHandle, ATTACH_PARENT_PROCESS, STD_OUTPUT_HANDLE,
        },
    };
    unsafe fn valid(handle: windows_sys::Win32::Foundation::HANDLE) -> bool {
        !handle.is_null()
            && handle != INVALID_HANDLE_VALUE
            && GetFileType(handle) != FILE_TYPE_UNKNOWN
    }
    unsafe {
        let current = GetStdHandle(STD_OUTPUT_HANDLE);
        if valid(current) {
            return true;
        }
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        let attached = GetStdHandle(STD_OUTPUT_HANDLE);
        if valid(attached) {
            return true;
        }
        let console_out: Vec<u16> = "CONOUT$\0".encode_utf16().collect();
        let handle = CreateFileW(
            console_out.as_ptr(),
            GENERIC_WRITE,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            std::ptr::null(),
            OPEN_EXISTING,
            0,
            std::ptr::null_mut(),
        );
        valid(handle) && SetStdHandle(STD_OUTPUT_HANDLE, handle) != 0
    }
}

#[cfg(windows)]
fn resident() -> Result<(), i32> {
    use hardware_battery::{
        adapters::{
            compx::RedragonCompxAdapter,
            dualsense::DualSenseAdapter,
            toml_store::TomlStore,
            windows::{
                autostart::WindowsAutostart,
                hid::WindowsHidTransport,
                notifications::Win32Notifier,
                settings::{self, SettingsEvent, Win32Settings},
                storage::SingleInstance,
                tray::{self, TrayCommand, Win32Tray},
                xinput::WindowsXInputTransport,
            },
            xinput::EightBitDoAdapter,
        },
        application::{polling::PollingService, tray_model},
        domain::alert::AlertPolicy,
        ports::{AutostartPort, ConfigStorePort, NotificationPort, SettingsUiPort, TrayPort},
    };
    use std::{
        sync::{
            atomic::{AtomicBool, Ordering},
            mpsc, Arc, Condvar, Mutex,
        },
        thread,
        time::Duration,
    };
    use windows_sys::Win32::{
        System::SystemInformation::GetTickCount64, UI::WindowsAndMessaging::*,
    };
    let Some(_instance) = SingleInstance::acquire().map_err(|_| 1)? else {
        return Ok(());
    };
    let mut store = TomlStore::windows_default().map_err(|_| 1)?;
    let config_exists = store.exists();
    let mut cfg = store.load().map_err(|_| 1)?;
    let mut autostart = WindowsAutostart;
    cfg.autostart =
        hardware_battery::application::bootstrap::autostart_enabled(config_exists, cfg.autostart);
    let autostart_requested = cfg.autostart;
    let autostart_succeeded = if config_exists {
        if autostart_requested {
            // Update a moved executable's Run path, but preserve an explicit off choice.
            autostart.ensure_enabled_path().is_ok()
        } else {
            true
        }
    } else {
        let first_run = cfg.clone();
        autostart
            .set_enabled_with_config(true, || store.save(&first_run))
            .is_ok()
    };
    cfg.autostart = hardware_battery::application::bootstrap::autostart_after_attempt(
        autostart_requested,
        autostart_succeeded,
    );
    let mut tray = Win32Tray::new().map_err(|_| 1)?;
    let mut settings = Win32Settings::default();
    let mut notifier = Win32Notifier::new(tray.hwnd(), 1);
    let mut alert_policy = AlertPolicy::default();
    let (tx, rx) = mpsc::channel();
    let wake = Arc::new((Mutex::new(false), Condvar::new()));
    let wake_worker = wake.clone();
    let refresh = Arc::new(AtomicBool::new(true));
    let worker_refresh = refresh.clone();
    let interval_seconds = Arc::new(std::sync::atomic::AtomicU64::new(
        cfg.poll_interval_seconds as u64,
    ));
    let worker_interval = interval_seconds.clone();
    let feature05_setting = Arc::new(AtomicBool::new(cfg.dualsense_bt_feature05_enabled));
    let worker_feature05 = feature05_setting.clone();
    let stop = Arc::new(AtomicBool::new(false));
    let worker_stop = stop.clone();
    let initial = cfg.clone();
    thread::Builder::new()
        .name("hardware-battery-poll".into())
        .spawn(move || {
            let mut service = PollingService::new();
            let h1 = WindowsHidTransport::default();
            service.register(Box::new(RedragonCompxAdapter {
                hid: WindowsHidTransport::default(),
            }));
            service.register(Box::new(EightBitDoAdapter {
                hid: WindowsHidTransport::default(),
                xinput: WindowsXInputTransport,
            }));
            let dualsense = DualSenseAdapter::new(h1, initial.dualsense_bt_feature05_enabled);
            let feature_control = dualsense.feature05_control();
            service.register(Box::new(dualsense));
            loop {
                feature_control.store(worker_feature05.load(Ordering::Acquire), Ordering::Release);
                let interval = worker_interval.load(Ordering::Acquire).clamp(15, 300);
                let batches = service.poll(unsafe { GetTickCount64() }, 2000);
                if tx.send(batches).is_err() {
                    break;
                }
                if worker_stop.load(Ordering::Acquire) {
                    break;
                }
                let (lock, cv) = &*wake_worker;
                let guard = lock.lock().unwrap_or_else(|e| e.into_inner());
                let (mut guard, _) = cv
                    .wait_timeout_while(guard, Duration::from_secs(interval), |v| {
                        !*v && !worker_stop.load(Ordering::Acquire)
                            && !worker_refresh.swap(false, Ordering::AcqRel)
                    })
                    .unwrap_or_else(|e| e.into_inner());
                if *guard {
                    *guard = false;
                }
                if worker_stop.load(Ordering::Acquire) {
                    break;
                }
            }
        })
        .map_err(|_| 1)?;
    let mut devices = Vec::new();
    let mut readings = Vec::new();
    let mut device_debounce =
        hardware_battery::application::bootstrap::DeviceChangeDebouncer::new(600);
    loop {
        unsafe {
            let mut msg = std::mem::zeroed();
            while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                if msg.message == WM_QUIT {
                    tray.remove();
                    stop.store(true, Ordering::Release);
                    wake.1.notify_one();
                    settings.close();
                    return Ok(());
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        if tray::take_restore() {
            let _ = tray.restore();
            let model = tray_model::project(&readings, &devices, &cfg, cfg.autostart);
            let _ = tray.render(&model);
        }
        let now_ms = unsafe { GetTickCount64() };
        if tray::take_device_change() {
            device_debounce.notify(now_ms);
        }
        if device_debounce.take_due(now_ms) {
            refresh.store(true, Ordering::Release);
            let (lock, cv) = &*wake;
            *lock.lock().unwrap_or_else(|e| e.into_inner()) = true;
            cv.notify_one();
        }
        match tray::take_command() {
            Some(TrayCommand::Quit) => {
                tray.remove();
                stop.store(true, Ordering::Release);
                wake.1.notify_one();
                settings.close();
                return Ok(());
            }
            Some(TrayCommand::Refresh) => {
                refresh.store(true, Ordering::Release);
                let (lock, cv) = &*wake;
                *lock.lock().unwrap_or_else(|e| e.into_inner()) = true;
                cv.notify_one();
            }
            Some(TrayCommand::OpenSettings) => settings.open_for_devices(&cfg, &devices),
            Some(TrayCommand::SetAutostart(enabled)) => {
                let mut next = cfg.clone();
                next.autostart = enabled;
                if autostart
                    .set_enabled_with_config(enabled, || store.save(&next))
                    .is_ok()
                {
                    let confirmed = autostart.status().unwrap_or(enabled);
                    next.autostart = confirmed;
                    cfg = next;
                    interval_seconds.store(cfg.poll_interval_seconds as u64, Ordering::Release);
                    feature05_setting.store(cfg.dualsense_bt_feature05_enabled, Ordering::Release);
                    let model = tray_model::project(&readings, &devices, &cfg, confirmed);
                    let _ = tray.render(&model);
                }
            }
            None => {}
        }
        if let Ok(batches) = rx.try_recv() {
            devices.clear();
            readings.clear();
            for b in batches {
                devices.extend(b.devices);
                readings.extend(b.readings);
            }
            let mut known_changed = false;
            for device in &devices {
                let known = hardware_battery::domain::config::KnownDevice {
                    kind: device.kind,
                    default_name: device.default_name.clone(),
                };
                if cfg.known_devices.get(&device.id) != Some(&known) {
                    cfg.known_devices.insert(device.id.clone(), known);
                    known_changed = true;
                }
                if !cfg.device_aliases.contains_key(&device.id) {
                    cfg.device_aliases.insert(device.id.clone(), String::new());
                    known_changed = true;
                }
            }
            if known_changed {
                let _ = store.save(&cfg);
            }
            for reading in &readings {
                if let Some(device) = devices.iter().find(|d| d.id == reading.id) {
                    for alert in alert_policy.evaluate(
                        reading,
                        cfg.alias(&device.id, &device.default_name),
                        &cfg,
                    ) {
                        let _ = notifier.submit(&alert);
                    }
                }
            }
            let model = tray_model::project(&readings, &devices, &cfg, cfg.autostart);
            let _ = tray.render(&model);
        }
        if let Some(event) = settings::take_event() {
            match event {
                SettingsEvent::Cancel => {
                    let _ = hardware_battery::application::settings::resolve_settings(
                        None,
                        &mut store,
                        &mut autostart,
                    );
                    settings.close();
                }
                SettingsEvent::Save => match settings.collect() {
                    Ok(next) => {
                        let result = if cfg.autostart == next.autostart {
                            hardware_battery::application::settings::resolve_settings(
                                Some(next.clone()),
                                &mut store,
                                &mut autostart,
                            )
                        } else {
                            autostart
                                .set_enabled_with_config(next.autostart, || store.save(&next))
                                .map(|_| Some(next.clone()))
                        };
                        if let Ok(Some(next)) = result {
                            cfg = next;
                            interval_seconds
                                .store(cfg.poll_interval_seconds as u64, Ordering::Release);
                            feature05_setting
                                .store(cfg.dualsense_bt_feature05_enabled, Ordering::Release);
                            refresh.store(true, Ordering::Release);
                            let (lock, cv) = &*wake;
                            *lock.lock().unwrap_or_else(|e| e.into_inner()) = true;
                            cv.notify_one();
                            settings.close();
                        } else {
                            settings.show_error("Não foi possível salvar configurações");
                        }
                    }
                    Err(e) => settings.show_error(e),
                },
            }
        }
        thread::sleep(Duration::from_millis(25));
    }
}
