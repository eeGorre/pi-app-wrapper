// Shared bar state: the background poller that probes basalt and the tiny
// local HTTP surface the injected bar talks to.
use std::io::Read;
use std::net::TcpListener;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use crate::backend::{http_get, switch_model_thread, BASALT_PORT, basalt_config};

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
                // Only report a speed while something actually runs;
                // requests[] keeps finished entries with their own
                // decode stats, which is not the current rate.
                let active = v["live"]["slots"]["active"].as_i64().unwrap_or(0) > 0
                    || v["engine"]["running"].as_i64().unwrap_or(0) > 0;
                snap.speed = if active {
                    v["live"]["tok_s"].as_f64().or_else(|| {
                        v["requests"].as_array().and_then(|arr| {
                            arr.last().and_then(|r| r["decode_tok_s"].as_f64())
                        })
                    })
                } else {
                    None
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
const SW_HIDE: u32 = 0;
const SW_SHOW: u32 = 5;
const SW_MINIMIZE: u32 = 6;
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
            "min" => {
                ShowWindow(hwnd, SW_MINIMIZE);
            }
            "hide" => {
                ShowWindow(hwnd, SW_HIDE);
            }
            "show" => {
                ShowWindow(hwnd, if IsIconic(hwnd) != 0 { SW_RESTORE } else { SW_SHOW });
            }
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

/// Stop the pi-web systemd user services in WSL and exit the process. The
/// wsl child is spawned detached so it outlives the harness exit.
pub fn shutdown_pi_and_exit() {
    let script =
        "export XDG_RUNTIME_DIR=/run/user/$(id -u); systemctl --user stop pi-web pi-web-sessiond";
    let mut cmd = std::process::Command::new("wsl.exe");
    cmd.args(["--", "bash", "-lc", script]);
    crate::backend::no_window(&mut cmd);
    let _ = cmd.spawn();
    std::process::exit(0);
}

pub fn state_server(state: Shared, switching: Arc<AtomicBool>, hwnd: Hwnd) {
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
            } else if target.starts_with("/min") {
                window_op("min", Arc::clone(&hwnd));
                "HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n".to_string()
            } else if target.starts_with("/exit") {
                shutdown_pi_and_exit();
                "HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n".to_string()
            } else if target.starts_with("/hide") {
                window_op("hide", Arc::clone(&hwnd));
                "HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n".to_string()
            } else if target.starts_with("/show") {
                window_op("show", Arc::clone(&hwnd));
                "HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n".to_string()
            } else {
                "HTTP/1.1 404 Not Found\r\nConnection: close\r\n\r\n".to_string()
            };
            let _ = std::io::Write::write_all(&mut stream, resp.as_bytes());
        });
    }
}