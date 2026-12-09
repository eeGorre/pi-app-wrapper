// Tauri codegen (config, icon embedding, resources) plus the WebView2Loader
// runtime dll next to the exe: the webview2-com crate dlopen()s it at startup,
// and we run straight from the cargo output directory without an installer.
fn main() {
    tauri_build::build();

    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "windows" {
        return;
    }

    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let target_dir = std::env::var("CARGO_TARGET_DIR")
        .unwrap_or_else(|_| format!("{manifest_dir}/target"));
    let triple = std::env::var("TARGET").unwrap_or_default();
    let profile = std::env::var("PROFILE").unwrap_or_else(|_| "release".into());
    let exe_dir = format!("{target_dir}/{triple}/{profile}");
    let build_dir = format!("{exe_dir}/build");
    if let Ok(entries) = std::fs::read_dir(&build_dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if !name.starts_with("webview2-com-sys-") {
                continue;
            }
            let dll = entry.path().join("out").join("x64").join("WebView2Loader.dll");
            if dll.exists() {
                let _ = std::fs::copy(&dll, format!("{exe_dir}/WebView2Loader.dll"));
                break;
            }
        }
    }
}