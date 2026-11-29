// Embeds assets/icon.ico (and version info) into the .exe so Explorer, the
// taskbar, Task Manager and the Start-with-Windows list show the app icon.
fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=build.rs");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set("ProductName", "InstMeter");
        res.set(
            "FileDescription",
            "Live network speed meter in the Windows system tray",
        );
        res.set("CompanyName", "PixCapSoft Sri Lanka");
        res.set("LegalCopyright", "Copyright © 2026 PixCapSoft");
        res.set("OriginalFilename", "instmeter.exe");
        if let Err(e) = res.compile() {
            // Don't fail the whole build just because the resource compiler is missing.
            println!("cargo:warning=could not embed icon: {e}");
        }
    }
}
