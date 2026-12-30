// Pi Web desktop shell (Tauri 2 / WebView2).
//
// Frameless window with DWM shadow; the injected title bar (see assets/bar.js)
// is the drag surface and the basalt control surface. Window operations and
// drag go through tauri core plugin commands via __TAURI_INTERNALS__ (the
// public __TAURI__ API is not exposed to remote pages, the internals are).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod backend;
mod state;
mod update;

use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Duration;

use tauri::Manager;

use backend::{ensure_backend, load_config, AppConfig};
use state::{poll_loop, state_server, Hwnd, Shared};

/// Window/taskbar/tray icon pair: the colorful logo when the model is
/// reachable, monochrome otherwise (user's call: color wins over 16 px
/// legibility).
const COLOR_ICO: &[u8] = include_bytes!("../assets/pi-logo-48.png");
const MONO_ICO: &[u8] = include_bytes!("../assets/pi-logo-48-mono.png");

/// The injected title bar / control surface.
const BAR_SCRIPT: &str = include_str!("../assets/bar.js");

/// Dark loading page painted onto the cold-start `about:blank` document
/// (bar.js stays out of non-http documents, see its protocol guard).
const LOADING_PAGE: &str = r#"
document.title = "Pi Harness";
document.body.style.cssText = "margin:0;min-height:100vh;background:#131118;color:#e8e4f0;font:14px/1.6 system-ui,sans-serif;display:flex;align-items:center;justify-content:center";
document.body.innerHTML = "<div style='text-align:center'>Starting WSL &amp; pi-web&hellip;<div style='opacity:.55;margin-top:8px'>this window opens automatically once the backend is listening</div></div>";
"#;

/// Painted when the backend never came up within the wait budget.
const LOADING_FAILED: &str = r#"
document.body.innerHTML = "<div style='text-align:center'>pi-web did not start<div style='opacity:.55;margin-top:8px'>WSL is unreachable or the pi-web units failed; check the WSL state and retry</div></div>";
"#;

fn main() {
    let cfg = load_config();
    let url = cfg.ui_url.clone();
    let url = match url.parse::<tauri::Url>() {
        Ok(_) => url,
        Err(_) => {
            let fallback = AppConfig::default().ui_url;
            eprintln!("pi-harness: bad url {url}, falling back to {fallback}");
            fallback
        }
    };
    let state: Shared = Arc::new(std::sync::Mutex::new(state::BarState::default()));
    let switching = Arc::new(AtomicBool::new(false));
    let updating = Arc::new(AtomicBool::new(false));
    let hwnd: Hwnd = Arc::new(std::sync::Mutex::new(None));
    // The serve config the engine launches with; the bar's model picker
    // changes it at runtime.
    let active: backend::Active = Arc::new(std::sync::Mutex::new(cfg.basalt_config.clone()));

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main(app);
        }))
        .manage(state.clone())
        .manage(switching.clone())
        .manage(hwnd.clone())
        .setup(move |app| {
            // Spawned after the single-instance check: a duplicate launch
            // must not even touch the state port.
            {
                let s = Arc::clone(&state);
                let sw = switching.clone();
                let up = updating.clone();
                let h = Arc::clone(&hwnd);
                let ah = app.handle().clone();
                let scfg = cfg.clone();
                let act = Arc::clone(&active);
                std::thread::spawn(move || state_server(s, sw, up, h, ah, scfg, act));
            }
            {
                let s = Arc::clone(&state);
                let act = Arc::clone(&active);
                std::thread::spawn(move || poll_loop(s, cfg.basalt_port, act));
            }
            let win_icon = tauri::image::Image::from_bytes(COLOR_ICO)?;
            // Cold start: when the backend is not listening yet, open a dark
            // loading page and navigate to the real UI once WSL is up.
            let ready_now = backend::backend_ready(&url);
            let parsed_url = url
                .parse()
                .unwrap_or_else(|_| AppConfig::default().ui_url.parse().unwrap());
            let initial_url = if ready_now {
                parsed_url
            } else {
                "about:blank".parse().unwrap()
            };
            let win = tauri::WebviewWindowBuilder::new(
                app,
                "main",
                tauri::WebviewUrl::External(initial_url),
            )
            .title("Pi Harness")
            .icon(win_icon.clone())?
            .decorations(false)
            .shadow(true)
            .resizable(true)
            .inner_size(1280.0, 800.0)
            .min_inner_size(640.0, 480.0)
            .visible(false)
            .initialization_script(&BAR_SCRIPT.replace(
                "__STATE_ORIGIN__",
                &format!("http://127.0.0.1:{}", cfg.state_port),
            ))
            .build()?;
            if !ready_now {
                let _ = win.eval(LOADING_PAGE);
            }

            let icon = tauri::image::Image::from_bytes(COLOR_ICO)?;
            let open_item = tauri::menu::MenuItem::with_id(
                app.handle(),
                "open",
                "Expand",
                true,
                None::<&str>,
            )?;
            let quit_item = tauri::menu::MenuItem::with_id(
                app.handle(),
                "quit",
                "Close",
                true,
                None::<&str>,
            )?;
            let tray_menu =
                tauri::menu::Menu::with_items(app.handle(), &[&open_item, &quit_item])?;
            tauri::tray::TrayIconBuilder::with_id("main-tray")
                .icon(icon)
                .tooltip("Pi Harness")
                .menu(&tray_menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "open" => show_main(app),
                    // Quit stops the harness only; the pi stack is independent.
                    "quit" => std::process::exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let tauri::tray::TrayIconEvent::DoubleClick { .. } = event {
                        show_main(tray.app_handle());
                    }
                })
                .build(app)?;
            // The tray icon lives only while the window is hidden via close.
            if let Some(tray) = app.tray_by_id("main-tray") {
                let _ = tray.set_visible(false);
            }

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
                            tauri::image::Image::from_bytes(if ok { COLOR_ICO } else { MONO_ICO })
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

            let w = win.clone();
            let ah = app.handle().clone();
            win.on_window_event(move |event| {
                // Closing the harness hides it to the tray; the pi stack is
                // independent and keeps running.
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = w.hide();
                    if let Some(tray) = ah.tray_by_id("main-tray") {
                        let _ = tray.set_visible(true);
                    }
                }
            });

            // Bring the pi-web backend up off the UI thread. On a cold start
            // the loading page navigates to the real UI once the port opens;
            // when already warm this only ensures pi-web-sessiond is active.
            let url_bg = url;
            let win_boot = win.clone();
            let cold = !ready_now;
            std::thread::spawn(move || {
                let ready = ensure_backend(&url_bg);
                if !cold {
                    return;
                }
                if ready {
                    let target = url_bg
                        .parse()
                        .unwrap_or_else(|_| AppConfig::default().ui_url.parse().unwrap());
                    let _ = win_boot.navigate(target);
                } else {
                    let _ = win_boot.eval(LOADING_FAILED);
                }
            });

            show_main(app.handle());
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("pi-web-app: tauri runtime failed");
}

fn show_main(app: &tauri::AppHandle) {
    if let Some(tray) = app.tray_by_id("main-tray") {
        let _ = tray.set_visible(false);
    }
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
    }
}