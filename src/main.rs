// Pi Web desktop shell (Tauri 2 / WebView2).
//
// Frameless window with DWM shadow; the injected title bar (see assets/bar.js)
// is the drag surface and the basalt control surface. Window operations and
// drag go through tauri core plugin commands via __TAURI_INTERNALS__ (the
// public __TAURI__ API is not exposed to remote pages, the internals are).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod backend;
mod state;

use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Duration;

use tauri::Manager;

use backend::{ensure_backend, resolve_url, DEFAULT_URL};
use state::{Hwnd, Shared, poll_loop, state_server};

/// Window/taskbar/tray icon pair: readable silhouettes at small sizes —
/// salmon when the model is reachable, gray otherwise. The colorful logo
/// lives in the bar (and in the exe resource for large sizes); the 48 px
/// color blocks turn to confetti at 16 px, which is where the Task Manager
/// process row renders the window icon.
const SALMON_ICO: &[u8] = include_bytes!("../assets/pi-logo-32-salmon.png");
const GRAY_ICO: &[u8] = include_bytes!("../assets/pi-logo-32-gray.png");

/// The injected title bar / control surface.
const BAR_SCRIPT: &str = include_str!("../assets/bar.js");

fn main() {
    let url = resolve_url();
    let url = match url.parse::<tauri::Url>() {
        Ok(_) => url,
        Err(_) => {
            eprintln!("pi-web-app: bad url {url}, falling back to {DEFAULT_URL}");
            DEFAULT_URL.to_string()
        }
    };
    let state: Shared = Arc::new(std::sync::Mutex::new(state::BarState::default()));
    let switching = Arc::new(AtomicBool::new(false));
    {
        let s = Arc::clone(&state);
        std::thread::spawn(move || poll_loop(s));
    }
    let hwnd: Hwnd = Arc::new(std::sync::Mutex::new(None));
    {
        let s = Arc::clone(&state);
        let sw = switching.clone();
        let h = Arc::clone(&hwnd);
        std::thread::spawn(move || state_server(s, sw, h));
    }

    tauri::Builder::default()
        .manage(state)
        .manage(switching.clone())
        .manage(hwnd.clone())
        .setup(move |app| {
            let win_icon = tauri::image::Image::from_bytes(SALMON_ICO)?;
            let win = tauri::WebviewWindowBuilder::new(
                app,
                "main",
                tauri::WebviewUrl::External(
                    url.parse().unwrap_or_else(|_| DEFAULT_URL.parse().unwrap()),
                ),
            )
            .title("Pi Harness")
            .icon(win_icon.clone())?
            .decorations(false)
            .shadow(true)
            .resizable(true)
            .inner_size(1280.0, 800.0)
            .min_inner_size(640.0, 480.0)
            .visible(false)
            .initialization_script(BAR_SCRIPT)
            .build()?;

            let icon = tauri::image::Image::from_bytes(SALMON_ICO)?;
            tauri::tray::TrayIconBuilder::with_id("main-tray")
                .icon(icon)
                .tooltip("Pi Harness")
                .on_tray_icon_event(|tray, event| {
                    if let tauri::tray::TrayIconEvent::DoubleClick { .. } = event {
                        show_main(tray.app_handle());
                    }
                })
                .build(app)?;

            // Icon watcher: taskbar and tray follow the basalt reachability,
            // the page swaps the bar logo on its own.
            let app_handle = app.handle().clone();
            let win_for_icons = win.clone();
            std::thread::spawn(move || {
                let mut last: Option<bool> = None;
                loop {
                    let ok = {
                        let st = app_handle.state::<Shared>();
                        let s = st.lock().unwrap();
                        s.running && s.loaded && !s.loading
                    };
                    if last != Some(ok) {
                        last = Some(ok);
                        if let Ok(img) =
                            tauri::image::Image::from_bytes(if ok { SALMON_ICO } else { GRAY_ICO })
                        {
                            let _ = win_for_icons.set_icon(img.clone());
                            if let Some(t) = app_handle.tray_by_id("main-tray") {
                                let _ = t.set_icon(Some(img));
                            }
                        }
                    }
                    std::thread::sleep(Duration::from_millis(1000));
                }
            });

            *hwnd.lock().unwrap() = win.hwnd().ok().map(|h| h.0 as isize);

            win.on_window_event(move |event| {
                // Closing the harness hides it to the tray; the pi stack is
                // independent and keeps running.
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    state::window_op("hide", hwnd.clone());
                }
            });

            // Bring the pi-web backend up off the UI thread.
            let url_bg = url;
            std::thread::spawn(move || ensure_backend(&url_bg));

            show_main(app.handle());
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("pi-web-app: tauri runtime failed");
}

fn show_main(app: &tauri::AppHandle) {
    let h: Hwnd = app.state::<Hwnd>().inner().clone();
    state::window_op("show", h);
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.set_focus();
    }
}