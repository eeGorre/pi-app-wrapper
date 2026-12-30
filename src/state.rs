// Shared bar state: the background poller that probes basalt and the tiny
// local HTTP surface the injected bar talks to.
use std::io::Read;
use std::net::TcpListener;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use tauri::Manager;

use crate::backend::{
    launch_basalt as launch_basalt_with, list_serve_configs, restart_engine_thread,
    select_serve_thread, Active, AppConfig, http_get, kill_basalt, launch_error_tail, port_open,
    switch_model_thread,
};
use crate::update::{check_sync, start_install};

pub const POLL_MS: u64 = 1000;

/// State shared between the poller thread and the bar page.
#[derive(Default, Clone, serde::Serialize)]
pub struct BarState {
    #[serde(default)]
    pub launch_error: Option<String>,
    pub(crate) packs: Vec<String>,
    pub(crate) cfg_pack: Option<String>,
    pub(crate) model: String,
    pub(crate) loaded: bool,
    pub(crate) loading: bool,
    pub(crate) running: bool,
    pub(crate) generating: bool,
    pub(crate) speed: Option<f64>,
    pub(crate) version: String,
    /// Base URL of the engine stats page; the bar's monitoring tab embeds it.
    pub(crate) stats_url: String,
    /// Live text of the background engine update, shown by the bar.
    pub(crate) update_status: String,
}
pub type Shared = Arc<Mutex<BarState>>;

/// Background poller: the active serve config, basalt health and the live
/// decode rate. The models folder is never scanned here — the picker reads
/// it on demand through `/models`.
pub fn poll_loop(state: Shared, basalt_port: u16, active: Active) {
    // All probing happens lock-free; the shared state is refreshed from a
    // snapshot in a short lock, so a slow or dead basalt cannot stall the
    // state server or the icon watcher.
    let mut snap = BarState::default();
    snap.stats_url = format!("http://127.0.0.1:{basalt_port}/");
    let mut alias: Option<String> = None;
    loop {
        let cfg = active.lock().map(|p| p.clone()).unwrap_or_default();
        if let Ok(text) = std::fs::read_to_string(&cfg) {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) {
                snap.cfg_pack = v["models"][0]["model"]
                    .as_str()
                    .map(|m| m.trim_end_matches(".basalt").to_string());
                // The model name is pulled from this config (alias field)
                // until the engine reports its own.
                if let Some(a) = v["models"][0]["alias"].as_str() {
                    alias = Some(a.to_string());
                }
            }
        }
        match http_get(basalt_port, "/health") {
            Some(body) => {
                snap.running = true;
                snap.launch_error = None;
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&body) {
                    snap.loaded = v["loaded"].as_bool().unwrap_or(false);
                    snap.loading = v["loading"].as_bool().unwrap_or(false);
                }
            }
            None => {
                snap.running = false;
                snap.loaded = false;
                snap.loading = false;
            }
        }
        if let Some(body) = http_get(basalt_port, "/v1/status") {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&body) {
                if let Some(ver) = v["engine"].as_str().map(|s| s.trim_start_matches('v').trim()) {
                    if !ver.is_empty() {
                        snap.version = ver.to_string();
                    }
                }
            }
        }
        if let Some(body) = http_get(basalt_port, "/metrics") {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&body) {
                if let Some(m) = v["engine"]["model"].as_str() {
                    snap.model = m.to_string();
                }
                snap.generating = v["live"]["state"].as_str().unwrap_or("idle") != "idle";
                // Mirror the stats page Speed card exactly: the live 2 s
                // window while generating, otherwise the newest finished
                // request's decode rate (requests[] is newest-first).
                let live_tok = v["live"]["tok_s"].as_f64().filter(|x| *x > 0.0);
                let last_decode = v["requests"].as_array().and_then(|arr| {
                    arr.iter()
                        .find_map(|r| r["decode_tok_s"].as_f64().filter(|x| *x > 0.0))
                });
                snap.speed = if snap.generating {
                    live_tok.or(last_decode)
                } else {
                    last_decode
                };
            }
        }
        if snap.model.is_empty() {
            if let Some(a) = alias.clone() {
                snap.model = a;
            }
        }
        {
            let mut guard = state.lock().unwrap();
            // update_status belongs to the background updater; carry it
            // forward so refreshing the engine snapshot never erases it.
            snap.update_status = guard.update_status.clone();
            *guard = snap.clone();
        }
        thread::sleep(Duration::from_millis(POLL_MS));
    }
}

/// Tiny local HTTP surface for the page: `GET /state` (bar data) and
/// `GET /switch?pack=X` (model switch). Plain std sockets: no tauri ACL in
/// the path, the page talks to it like any local service.
/// Minimal percent-decoding for query values (pack names may carry spaces).
fn pct_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok();
                match hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                    Some(b) => {
                        out.push(b);
                        i += 3;
                    }
                    None => {
                        out.push(bytes[i]);
                        i += 1;
                    }
                }
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[allow(unsafe_code)]
#[link(name = "user32")]
unsafe extern "system" {
    fn ShowWindow(hwnd: isize, cmd: u32) -> i32;
    fn IsIconic(hwnd: isize) -> i32;
    fn IsZoomed(hwnd: isize) -> i32;
}
const SW_RESTORE: u32 = 9;
const SW_MAXIMIZE: u32 = 3;

/// Window handle for direct Win32 window ops. The tauri window plugin paths
/// showed a multi-second delay applying the size change; ShowWindow from a
/// plain thread is what the native caption does.
pub type Hwnd = Arc<Mutex<Option<isize>>>;

#[allow(unsafe_code)]
pub fn window_op(op: &str, hwnd: Hwnd) {
    let hwnd = *hwnd.lock().unwrap();
    let Some(hwnd) = hwnd else { return };
    unsafe {
        match op {
            _ => {
                // toggle maximize/restore
                let cmd = if IsIconic(hwnd) != 0 || IsZoomed(hwnd) != 0 {
                    SW_RESTORE
                } else {
                    SW_MAXIMIZE
                };
                ShowWindow(hwnd, cmd);
            }
        }
    }
}

pub fn state_server(
    state: Shared,
    switching: Arc<AtomicBool>,
    updating: Arc<AtomicBool>,
    hwnd: Hwnd,
    app: tauri::AppHandle,
    cfg: AppConfig,
    active: Active,
) {
    let port = cfg.state_port;
    let Ok(listener) = TcpListener::bind(("127.0.0.1", port)) else {
        eprintln!("pi-harness: cannot bind state port {port}");
        return;
    };
    for stream in listener.incoming() {
        let Ok(mut stream) = stream else {
            continue;
        };
        let state = Arc::clone(&state);
        let switching = Arc::clone(&switching);
        let updating = Arc::clone(&updating);
        let hwnd = Arc::clone(&hwnd);
        let app = app.clone();
        let scfg = cfg.clone();
        let active = Arc::clone(&active);
        thread::spawn(move || {
            let _ = stream.set_read_timeout(Some(Duration::from_millis(3000)));
            let mut buf = [0u8; 2048];
            let Ok(n) = stream.read(&mut buf) else {
                return;
            };
            let req = String::from_utf8_lossy(&buf[..n]).into_owned();
            let line = req.lines().next().unwrap_or_default().to_string();
            let target = line.split(' ').nth(1).unwrap_or_default().to_string();
            let resp = if target.starts_with("/state") {
                let json = serde_json::to_string(&state.lock().unwrap().clone())
                    .unwrap_or_default();
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    json.len(),
                    json
                )
            } else if target.starts_with("/switch") {
                let pack = target
                    .split("pack=")
                    .nth(1)
                    .and_then(|s| s.split('&').next())
                    .map(pct_decode)
                    .unwrap_or_default();
                if !pack.is_empty() {
                    let sw_scfg = scfg.clone();
                    thread::spawn(move || switch_model_thread(pack, switching, sw_scfg));
                }
                "HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n".to_string()
            } else if target.starts_with("/models") {
                // The picker list, scanned on demand (menu open with the
                // engine stopped), never polled.
                let json = serde_json::to_string(&list_serve_configs(&scfg, &active))
                    .unwrap_or_else(|_| "[]".to_string());
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    json.len(),
                    json
                )
            } else if target.starts_with("/select") {
                let name = target
                    .split("cfg=")
                    .nth(1)
                    .and_then(|s| s.split('&').next())
                    .map(pct_decode)
                    .unwrap_or_default();
                if !name.is_empty() {
                    let scfg2 = scfg.clone();
                    let act2 = Arc::clone(&active);
                    let sw2 = Arc::clone(&switching);
                    thread::spawn(move || select_serve_thread(name, sw2, scfg2, act2));
                }
                "HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n".to_string()
            } else if target.starts_with("/restart") {
                let scfg2 = scfg.clone();
                let act2 = Arc::clone(&active);
                let sw2 = Arc::clone(&switching);
                thread::spawn(move || restart_engine_thread(sw2, scfg2, act2));
                "HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n".to_string()
            } else if target.starts_with("/max") {
                window_op("max", Arc::clone(&hwnd));
                "HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n".to_string()
            } else if target.starts_with("/start") {
                // Inactive engine: a pill click asks for a launch attempt.
                let st = Arc::clone(&state);
                let scfg = scfg.clone();
                std::thread::spawn(move || {
                    if port_open("127.0.0.1", scfg.basalt_port) {
                        return;
                    }
                    let serve = active.lock().map(|p| p.clone()).unwrap_or_else(|_| scfg.basalt_config.clone());
                    let mut child = match launch_basalt_with(&scfg, &serve) {
                        Ok(c) => c,
                        Err(e) => {
                            *st.lock().unwrap() = {
                                let mut s = st.lock().unwrap();
                                s.launch_error = Some(format!("launch failed: {e}"));
                                s.clone()
                            };
                            return;
                        }
                    };
                    let deadline =
                        std::time::Instant::now() + std::time::Duration::from_secs(90);
                    loop {
                        if port_open("127.0.0.1", scfg.basalt_port) {
                            return;
                        }
                        if let Ok(Some(status)) = child.try_wait() {
                            let tail = launch_error_tail(&scfg)
                                .unwrap_or_else(|| format!("exit {status}"));
                            let mut s = st.lock().unwrap();
                            s.launch_error = Some(tail);
                            return;
                        }
                        if std::time::Instant::now() > deadline {
                            let mut s = st.lock().unwrap();
                            s.launch_error =
                                launch_error_tail(&scfg).or_else(|| {
                                    Some("engine did not come up".to_string())
                                });
                            return;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(500));
                    }
                });
                "HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n".to_string()
            } else if target.starts_with("/stop") {
                // Stop the engine without relaunching it.
                let st_scfg = scfg.clone();
                std::thread::spawn(move || {
                    let name = st_scfg
                        .basalt_exe
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| "basalt.exe".to_string());
                    let _ = kill_basalt(&name, st_scfg.basalt_port);
                });
                "HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n".to_string()
            } else if target.starts_with("/check") {
                // Check-only, run inline: the returned text is applied by the
                // page straight from the fetch, so the outcome never waits on
                // a poll. The user triggers this by clicking "Check updates".
                let st = Arc::clone(&state);
                let scfg = scfg.clone();
                let text = check_sync(&st, &scfg);
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    text.len(),
                    text
                )
            } else if target.starts_with("/update") {
                // Install (user confirmed via the segment): download, swap, relaunch.
                let st = Arc::clone(&state);
                let up = Arc::clone(&updating);
                let scfg = scfg.clone();
                let act3 = Arc::clone(&active);
                start_install(st, up, scfg, act3);
                "HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n".to_string()
            } else if target.starts_with("/hide") {
                // Hide to tray: the tray icon appears only in this state.
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.hide();
                }
                if let Some(tray) = app.tray_by_id("main-tray") {
                    let _ = tray.set_visible(true);
                }
                "HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n".to_string()
            } else if target.starts_with("/flog") {
                // Passive freeze recorder (bar.js freezeWatch): append one
                // event line next to the exe so rare freezes can be read
                // back without having to catch them by hand.
                let q = |key: &str| {
                    target
                        .split(&format!("{key}="))
                        .nth(1)
                        .and_then(|s| s.split('&').next())
                        .map(pct_decode)
                        .unwrap_or_default()
                };
                let dir = std::env::current_exe()
                    .ok()
                    .and_then(|p| p.parent().map(|d| d.to_path_buf()))
                    .unwrap_or_else(std::env::temp_dir);
                let ms = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis())
                    .unwrap_or(0);
                let line = format!(
                    "{ms} kind={} dur_ms={} extra={}\n",
                    q("kind"),
                    q("dur"),
                    q("extra")
                );
                let _ = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(dir.join("wrapper-freeze.log"))
                    .and_then(|mut f| std::io::Write::write_all(&mut f, line.as_bytes()));
                "HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n".to_string()
            } else {
                "HTTP/1.1 404 Not Found\r\nConnection: close\r\n\r\n".to_string()
            };
            let _ = std::io::Write::write_all(&mut stream, resp.as_bytes());
        });
    }
}