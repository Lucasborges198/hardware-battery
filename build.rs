use std::{env, fs, path::PathBuf};

fn rc_path(path: &std::path::Path) -> String {
    path.to_string_lossy()
        .replace('\\', "/")
        .replace('"', "\\\"")
}

fn main() {
    println!("cargo:rerun-if-changed=assets/hardware-battery.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let icon = PathBuf::from("assets/hardware-battery.ico");
    assert!(
        icon.is_file(),
        "required Windows icon resource is missing: {}",
        icon.display()
    );
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR is required"));
    let manifest = out.join("hardware-battery.manifest");
    fs::write(
        &manifest,
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity version="0.2.0.0" processorArchitecture="*" name="HardwareBattery" type="win32"/>
  <description>Hardware Battery</description>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges><requestedExecutionLevel level="asInvoker" uiAccess="false"/></requestedPrivileges></security></trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application><supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/></application></compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings>
    <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
    <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2, PerMonitor</dpiAwareness>
  </windowsSettings></application>
  <dependency><dependentAssembly><assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/></dependentAssembly></dependency>
</assembly>
"#,
    )
    .expect("write application manifest");
    let rc = out.join("hardware-battery.rc");
    let content = format!(
        "1 ICON \"{}\"\n1 24 \"{}\"\n\
1 VERSIONINFO\nFILEVERSION 0,2,0,0\nPRODUCTVERSION 0,2,0,0\nFILEFLAGSMASK 0x3fL\nFILEFLAGS 0x0L\nFILEOS 0x40004L\nFILETYPE 0x1L\nFILESUBTYPE 0x0L\nBEGIN\n  BLOCK \"StringFileInfo\" BEGIN\n    BLOCK \"040904B0\" BEGIN\n      VALUE \"CompanyName\", \"OpenBot\\0\"\n      VALUE \"FileDescription\", \"Hardware Battery\\0\"\n      VALUE \"FileVersion\", \"0.2.0\\0\"\n      VALUE \"InternalName\", \"hardware-battery\\0\"\n      VALUE \"LegalCopyright\", \"Copyright OpenBot\\0\"\n      VALUE \"OriginalFilename\", \"hardware-battery.exe\\0\"\n      VALUE \"ProductName\", \"Hardware Battery\\0\"\n      VALUE \"ProductVersion\", \"0.2.0\\0\"\n    END\n  END\n  BLOCK \"VarFileInfo\" BEGIN VALUE \"Translation\", 0x0409, 1200 END\nEND\n",
        rc_path(&icon),
        rc_path(&manifest)
    );
    fs::write(&rc, content).expect("write Windows resource script");
    embed_resource::compile(&rc, embed_resource::NONE)
        .manifest_required()
        .expect("compile and embed required Windows resources");
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bins=/MANIFEST:NO");
    }
}
