use std::path::Path;

fn main() {
    let windows = tauri_build::WindowsAttributes::new_without_app_manifest()
        .window_icon_path("icons/icon.ico");
    tauri_build::try_build(tauri_build::Attributes::new().windows_attributes(windows))
        .expect("failed to run tauri-build");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc")
    {
        println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg=/MANIFESTDEPENDENCY:type='win32' name='Microsoft.Windows.Common-Controls' version='6.0.0.0' processorArchitecture='*' publicKeyToken='6595b64144ccf1df' language='*'");
        let heap = Path::new(env!("CARGO_MANIFEST_DIR")).join("segment-heap.manifest");
        println!("cargo:rerun-if-changed={}", heap.display());
        println!("cargo:rustc-link-arg=/MANIFESTINPUT:{}", heap.display());
    }
}
