// Embeds assets/app.ico as the executable icon when building for
// windows-gnu (via mingw-windres). Other targets skip this step.
fn main() {
    println!("cargo:rerun-if-changed=assets/app.ico");

    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_os != "windows" {
        return;
    }

    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();

    // WebView2Loader.dll is imported dynamically: copy it next to the built
    // exe so the cargo output directory is directly runnable.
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

    if target_env != "gnu" {
        return;
    }

    let ico = format!("{manifest_dir}/assets/app.ico");
    let out_dir = std::env::var("OUT_DIR").unwrap();
    let rc = format!("{out_dir}/app_icon.rc");
    let obj = format!("{out_dir}/app_icon.o");

    std::fs::write(&rc, format!("1 ICON \"{ico}\"\n")).unwrap();

    let status = std::process::Command::new("x86_64-w64-mingw32-windres")
        .args(["-O", "coff", "-o", &obj, &rc])
        .status()
        .expect("failed to run x86_64-w64-mingw32-windres; install mingw-w64 tools");
    assert!(status.success(), "windres failed");

    println!("cargo:rustc-link-arg={obj}");
}
