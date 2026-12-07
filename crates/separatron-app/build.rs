//! On Windows, puts the app's icon and version into `separatron.exe`, so Explorer, the Start menu
//! and the taskbar show it (the window sets its own icon at run time on every system).
fn main() {
    println!("cargo:rerun-if-changed=icon/separatron.ico");
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("icon/separatron.ico");
        resource.set("ProductName", "Separatron");
        resource.set("FileDescription", "Separatron");
        if let Err(error) = resource.compile() {
            println!("cargo:warning=no icon in the exe: {error}");
        }
    }
}
