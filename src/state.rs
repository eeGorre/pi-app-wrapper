// Shared bar state: the background poller that probes basalt and the tiny
// local HTTP surface the injected bar talks to.
use std::io::Read;
use std::net::TcpListener;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use tauri::Manager;

use crate::backend::{http_get, kill_basalt, switch_model_thread, BASALT_PORT, basalt_config};

pub const POLL_MS: u64 = 1000;

/// State shared between the poller thread and the bar page.
#[derive(Default, Clone, serde::Serialize)]
pub struct BarState {
    pub(crate) packs: Vec<String>,
    pub(crate) cfg_pack: Option<String>,
    pub(crate) model: String,
    pub(crate) loaded: bool,
    pub(crate) loading: bool,
    pub(crate) running: bool,
    pub(crate) generating: bool,
    pub(crate) speed: Option<f64>,
}
pub type Shared = Arc<Mutex<BarState>>;

/// Background poller: model packs on disk, config pack, basalt health and
/// the live decode speed.
pub fn poll_loop(state: Shared) {
    let cfg = basalt_config();
    // All probing happens lock-free; the shared state is refreshed from a
    // snapshot in a short lock, so a slow or dead basalt cannot stall the
    // state server or the icon watcher.
    let mut snap = BarState::default();
    loop {
        if let Some(dir) = cfg.parent() {
            if let Ok(rd) = std::fs::read_dir(dir) {
                let mut packs: Vec<String> = rd
                    .flatten()
                    .filter_map(|e| e.file_name().to_str().map(str::to_string))
                    .filter(|n| n.ends_with(".basalt"))
                    .map(|n| n.trim_end_matches(".basalt").to_string())
                    .collect();
                packs.sort();
                snap.packs = packs;
            }
        }
        if let Ok(text) = std::fs::read_to_string(&cfg) {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) {
                snap.cfg_pack = v["models"][0]["model"]
                    .as_str()
                    .map(|m| m.trim_end_matches(".basalt").to_string());
            }
        }
        match http_get(BASALT_PORT, "/health") {
            Some(body) => {
                snap.running = true;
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
        if let Some(body) = http_get(BASALT_PORT, "/metrics") {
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
        *state.lock().unwrap() = snap.clone();
        thread::sleep(Duration::from_millis(POLL_MS));
    }
}

/// Tiny local HTTP surface for the page: `GET /state` (bar data) and
/// `GET /switch?pack=X` (model switch). Plain std sockets: no tauri ACL in
/// the path, the page talks to it like any local service.
pub const STATE_PORT: u16 = 8505;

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
    hwnd: Hwnd,
    app: tauri::AppHandle,
) {
    let Ok(listener) = TcpListener::bind(("127.0.0.1", STATE_PORT)) else {
        eprintln!("pi-web-app: cannot bind state port {STATE_PORT}");
        return;
    };
    for stream in listener.incoming() {
        let Ok(mut stream) = stream else {
            continue;
        };
        let state = Arc::clone(&state);
        let switching = Arc::clone(&switching);
        let hwnd = Arc::clone(&hwnd);
        let app = app.clone();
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
                    thread::spawn(move || switch_model_thread(pack, switching));
                }
                "HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n".to_string()
            } else if target.starts_with("/max") {
                window_op("max", Arc::clone(&hwnd));
                "HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n".to_string()
            } else if target.starts_with("/stop") {
                // Stop the engine without relaunching it.
                std::thread::spawn(|| {
                    let _ = kill_basalt();
                });
                "HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n".to_string()
            } else if target.starts_with("/monitor") {
                let url = format!("http://127.0.0.1:{}/", BASALT_PORT);
                let _ = std::process::Command::new("explorer.exe").arg(url).spawn();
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
            } else {
                "HTTP/1.1 404 Not Found\r\nConnection: close\r\n\r\n".to_string()
            };
            let _ = std::io::Write::write_all(&mut stream, resp.as_bytes());
        });
    }
}