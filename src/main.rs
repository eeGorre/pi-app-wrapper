// Pi Web desktop shell (Tauri 2 / WebView2).
//
// Frameless window with DWM shadow; the injected title bar (see BAR_SCRIPT)
// is the drag surface and the basalt control surface. Window operations and
// drag go through tauri core plugin commands via __TAURI_INTERNALS__ (the
// public __TAURI__ API is not exposed to remote pages, the internals are).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tauri::Manager;

const DEFAULT_URL: &str = "http://127.0.0.1:8504";
const LOCAL_HOSTS: [&str; 2] = ["127.0.0.1", "localhost"];
const BACKEND_WAIT_SECS: u64 = 60;
const POLL_MS: u64 = 1000;
const BASALT_PORT: u16 = 8080;

/// State shared between the poller thread and the `get_state` command.
#[derive(Default, Clone, serde::Serialize)]
struct BarState {
    packs: Vec<String>,
    cfg_pack: Option<String>,
    model: String,
    loaded: bool,
    loading: bool,
    running: bool,
    generating: bool,
    speed: Option<f64>,
}
type Shared = Arc<Mutex<BarState>>;

/// basalt installation root (override: `PIW_BASALT_HOME`).
fn basalt_home() -> PathBuf {
    std::env::var_os("PIW_BASALT_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"D:\AI\basalt"))
}

/// Serve config whose `models[0].model` the picker rewrites
/// (override: `PIW_BASALT_CONFIG`).
fn basalt_config() -> PathBuf {
    std::env::var_os("PIW_BASALT_CONFIG")
        .map(PathBuf::from)
        .unwrap_or_else(|| basalt_home().join("models").join("qwen4-35b.json"))
}

fn resolve_url() -> String {
    std::env::args()
        .nth(1)
        .or_else(|| std::env::var("PI_WEB_URL").ok())
        .filter(|u| !u.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_URL.to_string())
}

/// Split an http(s) URL into (host, port), applying default ports.
fn url_host_port(url: &str) -> Option<(String, u16)> {
    let (_, rest) = url.split_once("://")?;
    let hostport = rest.split(['/', '?', '#']).next()?;
    match hostport.split_once(':') {
        Some((h, p)) => Some((h.to_string(), p.parse().ok()?)),
        None => Some((
            hostport.to_string(),
            if url.starts_with("https") { 443 } else { 80 },
        )),
    }
}

fn port_open(host: &str, port: u16) -> bool {
    let Ok(addrs) = (host, port).to_socket_addrs() else {
        return false;
    };
    for addr in addrs {
        if TcpStream::connect_timeout(&addr, Duration::from_millis(700)).is_ok() {
            return true;
        }
    }
    false
}

/// Antigravity-style backend lifecycle: if PI WEB is not listening, ask WSL
/// to start its systemd user services and wait for the port. `systemctl
/// start` on an already-active unit is a no-op, so this stays safe when the
/// backend is merely slow to come up.
fn ensure_backend(url: &str) {
    let Some((host, port)) = url_host_port(url) else {
        return;
    };
    if !LOCAL_HOSTS.contains(&host.as_str()) {
        return;
    }
    if port_open(&host, port) {
        return;
    }
    let script =
        "export XDG_RUNTIME_DIR=/run/user/$(id -u); systemctl --user start pi-web pi-web-sessiond";
    let mut cmd = Command::new("wsl.exe");
    cmd.args(["--", "bash", "-lc", script]);
    no_window(&mut cmd);
    let _ = cmd.status();
    let deadline = Instant::now() + Duration::from_secs(BACKEND_WAIT_SECS);
    while Instant::now() < deadline {
        if port_open(&host, port) {
            return;
        }
        std::thread::sleep(Duration::from_millis(400));
    }
    eprintln!(
        "pi-web did not accept connections on {}:{} within {}s",
        host, port, BACKEND_WAIT_SECS
    );
}

/// CREATE_NO_WINDOW for spawned console helpers.
fn no_window(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    #[cfg(not(windows))]
    {
        let _ = cmd;
    }
}

/// Tiny HTTP GET against the local basalt server; `None` when unreachable.
fn http_get(port: u16, path: &str) -> Option<String> {
    let addr = ("127.0.0.1", port).to_socket_addrs().ok()?.next()?;
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(800)).ok()?;
    stream
        .set_read_timeout(Some(Duration::from_millis(1500)))
        .ok()?;
    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(req.as_bytes()).ok()?;
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).ok()?;
    let text = String::from_utf8_lossy(&raw).into_owned();
    let (_, body) = text.split_once("\r\n\r\n")?;
    Some(body.to_string())
}

/// Background poller: model packs on disk, config pack, basalt health and
/// the live decode speed.
fn poll_loop(state: Shared) {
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
        std::thread::sleep(Duration::from_millis(POLL_MS));
    }
}

/// Rewrite `models[0].model` in the serve config (with a timestamped backup),
/// unless the pack already matches.
fn edit_config_model(pack: &str) -> std::io::Result<()> {
    let path = basalt_config();
    let want = format!("{pack}.basalt");
    let text = std::fs::read_to_string(&path)?;
    let mut v: serde_json::Value = serde_json::from_str(&text)?;
    if v["models"][0]["model"].as_str() == Some(want.as_str()) {
        return Ok(());
    }
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let _ = std::fs::copy(&path, format!("{}.bak-panel-{ts}", path.display()));
    v["models"][0]["model"] = serde_json::json!(want);
    std::fs::write(&path, serde_json::to_string_pretty(&v)?)?;
    Ok(())
}

fn kill_basalt() {
    let mut cmd = Command::new("taskkill.exe");
    cmd.args(["/IM", "basalt.exe", "/F", "/T"]);
    no_window(&mut cmd);
    let _ = cmd.status();
    // Give the 27 GB engine time to release the port before relaunching.
    for _ in 0..60 {
        if !port_open("127.0.0.1", BASALT_PORT) {
            break;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

fn launch_basalt() -> std::io::Result<()> {
    let home = basalt_home();
    let cfg = basalt_config();
    let py = home.join(r".venv\Scripts\python.exe");
    // The engine runs in its own minimized PowerShell window: when Windows
    // routes consoles to the default terminal (Windows Terminal), the same
    // command shows up as a tab in the already open terminal instead. When
    // basalt exits, the wrapper exits with it and the window closes.
    let script = format!(
        "Set-Location '{}'; & '.\\bin\\basalt.exe' serve --config '{}' --python '{}'",
        home.display(),
        cfg.display(),
        py.display()
    );
    let mut cmd = Command::new("powershell.exe");
    cmd.args(["-NoProfile", "-WindowStyle", "Minimized", "-Command", &script]);
    cmd.current_dir(&home);
    cmd.spawn()?;
    Ok(())
}

/// Model switch flow (runs off the UI thread): kill a running engine, point
/// the config at the chosen pack, relaunch. The `switching` flag makes
/// overlapping clicks no-ops.
fn switch_model_thread(pack: String, switching: Arc<AtomicBool>) {
    if switching.swap(true, Ordering::SeqCst) {
        return;
    }
    if port_open("127.0.0.1", BASALT_PORT) {
        kill_basalt();
    }
    if let Err(e) = edit_config_model(&pack) {
        eprintln!("pi-web-app: config edit failed: {e}");
    }
    if let Err(e) = launch_basalt() {
        eprintln!("pi-web-app: basalt launch failed: {e}");
    }
    switching.store(false, Ordering::SeqCst);
}

/// Tiny local HTTP surface for the page: `GET /state` (bar data) and
/// `POST /switch?pack=X` (model switch). Plain std sockets: no tauri ACL in
/// the path, the page talks to it like any local service.
const STATE_PORT: u16 = 8505;

/// Bar/taskbar/tray icon pair: color when the model is reachable,
/// monochrome otherwise.
const COLOR_ICO: &[u8] = include_bytes!("../assets/pi-logo-48.png");
const MONO_ICO: &[u8] = include_bytes!("../assets/pi-logo-48-mono.png");

fn state_server(state: Shared, switching: Arc<AtomicBool>) {
    let Ok(listener) = std::net::TcpListener::bind(("127.0.0.1", STATE_PORT)) else {
        eprintln!("pi-web-app: cannot bind state port {STATE_PORT}");
        return;
    };
    for stream in listener.incoming() {
        let Ok(mut stream) = stream else {
            continue;
        };
        let state = Arc::clone(&state);
        let switching = Arc::clone(&switching);
        std::thread::spawn(move || {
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
                    .map(|s| s.to_string())
                    .unwrap_or_default();
                if !pack.is_empty() {
                    std::thread::spawn(move || switch_model_thread(pack, switching));
                }
                "HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n".to_string()
            } else {
                "HTTP/1.1 404 Not Found\r\nConnection: close\r\n\r\n".to_string()
            };
            let _ = stream.write_all(resp.as_bytes());
        });
    }
}

const BAR_SCRIPT: &str = r##"
(() => {
  // Bar height in physical pixels: divide by the page scale so the bar
  // stays 44 physical pixels tall on scaled displays.
  const H = Math.round(44 / (window.devicePixelRatio || 1));
  const MONO = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAADAAAAAwCAYAAABXAvmHAAAFYklEQVR4nO1ZPYwTRxT+3sx4vfYZKxFw0unQnQR1yqBElCkosKhIJAsJuYQGWTp+CjoQBZGcABESJUInrghVBEQRVEhu6JIUiYJSYJ0MxXG+A593vZ6dl8Je5+zd9d3ZvgNLfNJoVzu7M/PNm/fNm7fAJ3xYUP+DXC5Hly9fFo1GY08GkE6nUalU+PTp02ZPOvzY0LXAq1evaH5+nq9fv35wenr6K2Y2zByy0JjBlmWJlZWVysWLF39nZiIi3kkDKrgplUoCgJ/JZL6Ynp7+xZjdt6gxBrZtQ2v9M4DvHjx4IAHonbSh+h9YluW2Wi2f29htC2ittSKioR1OBDcnTpwAADSbzSkikswsAMg9Kt1xDE3g8ePHAADLst4zMxChUB8jQhZwXfczIgKAiZC1kAVs217rWGBos+4lQhZoNBqfCyGACbFAV4UCC6TT6fcdCaWOJSJBRAbAdjRbjjbEwegSmJmZAQAYY7rPOr4QPSopRcdSA6G1xqCJGBXdwR45cgQAUKvVNAD4vh/3jUkkEqLRaPwopSyjPcM9y42IwMzs+35mZmbmp2Qyuc/3faZBMzIqgWq1CgDY2NjwpJQwxkR2xsxs2zbevHnztFQq/bpVB4uLi98T0b6xjbgPoZ1YSklCiNjlw8wQQiCVSu27ffu2WllZUQcOHOjZ/t+9e0fZbJaXl5ezuzHrmxEiEKzXuHUbPDfGmPPnz+uFhQVcvXq1h0Aul6NHjx7xuXPnYtfhuDARWj8Inwh8aIR8YLsgIsrn88JxHJHP53smQmtN+XyejTECbYkNNr1+hzYADDOjWCyK1dVVUSwWYyf15s2boehgaALM7C0tLRkAXtw7Fy5ccACklFICCG+MzGwppSCEEJ3BxbYVh6EJGGNmC4XCXDKZVMzco0LB0bBWq2Vd1/1XSpnRWoc2Mmb2jTHKdd3GnTt35j3PE0QUqVytVgvMXL106VJPXzsmQETS8zxkMplbhw8f/iHmNZZSkuu6taWlpS+ePXu2euzYMSqXyz3afPToUfXixQt/cXHx27m5uX+azaZGdOzEUkpaXl7+BkD53r17slAo+EMRANp7gZRSKaUiv2dmKKVgjFGHDh3yAJhyuRx679q1a/7x48f9bDbbsm3bApAQQoQ2vqA9pVSI3NAqxMzwfZ+jimmDmdnU63UBgDqOTpvLkydPBAAyxpAxho0xvtaa+4sxxmit2bKskI+MJKMUg6AKAFmWxQA4n88z2krULbOzs8E9Nn8X0R6EEOQ4Tgr4P3IemcAegpgZU1NTGwDw+vXrbsWkEGAAqNfrU/0Vk0KAACCdTm/0V4yykfkD0oBBUmxHWbZB3QEgx3HS/RVDy6ht21LK6OMuMyORSKDZbB7UWo/jPEAAoJRy+yuGIWASiYRYW1v7jZn/ACCIiDfnUomIpZTUbDbfE5EDACdPnhzlYMxERK1WawroVaEdE2BmVkrB87xbN27c2PJIOS4wM4IwY7MKDb2ElFLZu3fvqrdv36r9+/dHrvWXL1+iVCqNww8IACzLavZXjOTEZ8+e1QsLC7hy5cq4nDW2OwDkeV6yv2KiZDTKiSeFABMRPM9LAxMcSti2XQcmOJRwXTcDbE9GmYg4KjfU2X13I9nJcW13AlJOpVKhYC6OQBCzB3nO7pWZFdD+QTcudNKYxMwqKmHcOaLCcRy7v65LoFgs+gCwvr7+Z6PR+JKIROfMKpnZEJEQQhjf90kpRVrrvwGgVCoNnX17/vy5DwDVavXp+vr618xs4nKyUkpUKpW/AODhw4cT8e9iW4hke+bMmS1/Sty/f3+7Pzi2RC6Xo1OnTm0pKIVCYWx9fsK48B+kJbGaeWhIbAAAAABJRU5ErkJggg==";
  const LOGO = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAADAAAAAwCAYAAABXAvmHAAAFfUlEQVR4nO1ZzW8bRRT/vdnZdeLETtLSQwE1ICFUhfbSHqAXQsSdA9KaUw/9A0DiUIkDwtkDEuJAqYqEypELUrYnBEJ8VGmQeukNUF1oRUFV1YBK2zQf/ljPvMfBdhLv2nFiO2kt9SeNZrWz82bevJnfe28WeIJHC4q/EIAwN6eAcI+m4ANXrwoFAe/RgI8X1i0gAiKC/Pz2qQOTT429ogyYhBMW6icMKUmlHLV4b/XWsTPnfxERIiLZiQzdeAhzvgJCuy+dOnpo38TXsLb/M46DGRgZAUc2BJDD7KwDwOxEhI6/GNVuGZXIsrBAkmekzzAqirRDVOxWgGo8+H6tXq7yCBQ5IqIAOLtZBFKvN+bRtQJhnXQyWq2ABQDt9ur3BQkLPIzsOJQCAQNBawkLjHnOEpjRi1n3EgkLPKhUJ+DsrQV62asbNNqwwJC3wixgIsIWjExgJmyLs51OH+yI+GNYV6BuAChT0UoMlNitJbspBdUwYPs1lGoVIr1McWtsWMD3gTDEuYljJp19FswW1GJgAdjxhtTkYuHMy0t/XDbKdRRs03ZzAAiTVMWOHt4/dm7Y0xlrrRD1n9k2FKjXF9OT0ZD3NIRty8FEIDqdxl/Z7I//vP/ud50GWP3w9MdQlBHb215vh4QnnrCGtEQQaR1KiACaNY6YpcxX+by+BOjXYu4/s7hIKwcPyt3bhSzR7nrzhAIGgAK1jSIEAINQhuKZIDDT+XkEwYyJfUMEyHnf3/WAaiC4fis8UeBRI3EGtg1FhHxe3cVdhXy+aSFyhQJhakru37ihADAgjBqBxQ8Wo5YVIJ+HuoqCyufbL2oQJKODrhUgpghBwAUgirc1KPm96clS6chbw3A9pVEFKDY3th48Fy6UCgJwgDAhqxO6VEAgtvLM8Xc+PUTpjBYxTSzkmSpF2pU3H97Jfh6t/olSaZSrtpa0Nsuxmkgv2WLx4mcnJk1Jq4rLrZmrDGRK+s5MsNA01o4VIIJjK2Xosf1nRzPjn6yzbcNpE0ACSWmX/iu+8ODVH749ev2bj+7D9wlh2OTa/akpHRYK9rcvT/gnDo1cN2VjACcZOwmJo4mu345eB3B5bs53crnQdqVATaBAaVeDvNb9RaBcD8xGjz8/GQFgXLiQ+Gxu9iVLuYLdn9HV4bTjGWbXUclwQwRQLsFzKaFc1ywkYiHWSMvClsUaIWauLN9XAAgffFCrN5UvfrqpAJBlIRgRZtiqEYkXy8JcFUlrTpyRHmiUACJqWYB6TaRTwwJAMDtbqzeVFw+ONp4BAoGkpUQAUIpotSzDwEbk3KMCewoSEYylnTWg+c5wMBQgCIhwr2hH4k2DoYCAIIJs3QKb0bUjE4Gl9jlb7VKMdnbL1hY1C1BxjdPxpq5pVA+POMpp010EykuhWl47YCqp3vOBugVSGuV4UzcKsHJTqnzv3+8h9lcCKSIS5k3GIBHleGQqxZW17M1S7d1WFwCd835SRCVDI0AzC+1YAREIuS6ksnb28uk3OqaUfQHVnRlqaeJmFurBE3vZ6fl5jb+h8VybvX4JWIhla63RIXGrb6Ehz6nEm3o4xGQXZmbMdH4eC6e2M8keUD/E5cim4k0DRaOtDvFgKAAIEaFYVWlggEOJTAqrwCCGEqiFEisVjALbo1EBkaDF1WL9J9xuXHZK/bI4IZuoZoLskCSCuXYK1Po0nkTWa2Gu9enjT0Bmh0BELNCOSjpuERCUwmoJQ4mJxl8cz59PKzcz5UCUsGvJVh0LYgeirEss1pJ2UsTVyu9XgpPLdRldWaSxLPNnpseHx81hxyg2nLi5AAC4Grh2K7p2Mriy3OjXzZiPHVpq6/tzHYOTMMwx+rQKAlA453cklFwu7NuYT9Av/A+7LYHoRkxLmAAAAABJRU5ErkJggg==";
  const CSS = `
    pi-web-app { top: ${H}px !important; height: calc(100dvh - ${H}px) !important; }
    #piw-bar {
      position: fixed; top: 0; left: 0; right: 0; height: ${H}px;
      z-index: 2147483647; display: flex; align-items: center;
      padding: 0 0 0 12px; background: var(--pi-bg, #f7f1e6);
      color: var(--pi-text, #15131b);
      font: 12.5px/1 var(--pi-font, system-ui, sans-serif);
      user-select: none; -webkit-user-select: none;
    }
    #piw-bar .piw-logo { width: 18px; height: 18px; flex: none; display: block; }
    #piw-bar .piw-spacer { flex: 1; }
    #piw-ctl {
      display: flex; align-items: center; height: 24px; padding: 0 9px;
      border: none; border-radius: 6px; cursor: pointer;
      background: transparent;
      color: inherit; font: inherit; white-space: nowrap;
      position: absolute; left: 50%; top: 50%;
      transform: translate(-50%, -50%);
    }
    #piw-ctl:hover { background: color-mix(in srgb, var(--pi-text) 10%, transparent); }
    #piw-ctl.piw-muted { opacity: .7; }
    #piw-label .piw-name {
      font-weight: 500;
      color: color-mix(in srgb, var(--pi-text, #15131b) 82%, transparent);
    }
    #piw-label .piw-speed {
      color: color-mix(in srgb, var(--pi-text, #15131b) 60%, transparent);
    }
    #piw-confirm { display: none; align-items: center; gap: 8px; white-space: nowrap; font-size: 13px; margin-right: 10px; }
    #piw-confirm.show { display: flex; }
    #piw-confirm button {
      font: inherit; border: none; border-radius: 6px;
      background: transparent; color: inherit; padding: 3px 10px; cursor: pointer;
    }
    #piw-confirm button:hover { background: color-mix(in srgb, var(--pi-text) 8%, transparent); }
    #piw-confirm button.piw-yes { color: var(--pi-accent, #7c3cff); font-weight: 500; }
    .piw-wbtn {
      width: 46px; height: ${H}px; border: none; border-radius: 0;
      background: transparent; color: inherit; cursor: pointer; display: flex;
      align-items: center; justify-content: center; padding: 0; flex: none;
      opacity: .8; margin: 0;
    }
    .piw-wbtn:hover { background: color-mix(in srgb, var(--pi-text) 10%, transparent); opacity: 1; }
    .piw-wbtn.piw-close:hover { background: #c42b1c; color: #fff; }
    .piw-wbtn svg { width: 11px; height: 11px; stroke: currentColor; stroke-width: 1; fill: none; }
  `;
  const BAR_HTML =
    '<img class="piw-logo" alt="" src="' + LOGO + '">' +
    '<button id="piw-ctl" title="basalt: выбор модели">' +
      '<span id="piw-label">basalt…</span>' +
    '</button>' +
    '<span class="piw-spacer"></span>' +
    '<span id="piw-confirm">Перезапустить basalt с <b id="piw-cname"></b>?' +
      '<button class="piw-yes" id="piw-yes">Да</button>' +
      '<button id="piw-no">Отмена</button></span>' +
    '<button class="piw-wbtn" id="piw-min" title="Свернуть"><svg viewBox="0 0 10 10"><path d="M0 5h10"/></svg></button>' +
    '<button class="piw-wbtn" id="piw-max" title="Развернуть/восстановить"><svg viewBox="0 0 10 10"><rect x=".5" y=".5" width="9" height="9"/></svg></button>' +
    '<button class="piw-wbtn piw-close" id="piw-close" title="Свернуть в трей"><svg viewBox="0 0 10 10"><path d="M0 0l10 10M10 0L0 10"/></svg></button>';

  let state = null;
  let pendingPack = null;

  // Host channel: tauri core JS is not exposed to remote pages, but the
  // IPC internals are; window operations go through core plugin commands,
  // app data through the two app commands below. Errors surface in the bar
  // label so a permission wall is visible instead of silent.
  const internals = () => window.__TAURI_INTERNALS__;
  const win = (cmd, args) =>
    internals().invoke("plugin:window|" + cmd, Object.assign({ label: "main" }, args || {}));
  const host = async (m) => {
    try {
      if (m === "min") await win("minimize");
      else if (m === "max") await win("toggle_maximize");
      else if (m === "hide") await win("hide");
      else if (m === "dragstart") await win("start_dragging");
      else if (m.startsWith("switch:")) {
        await fetch("http://127.0.0.1:8505/switch?pack=" + encodeURIComponent(m.slice(7)));
      }
      else throw new Error("unknown " + m);
    } catch (e) {
      const l = document.getElementById("piw-label");
      const msg = "ERR " + (e && e.message ? e.message : e);
      if (l) l.textContent = msg;
    }
  };
  const fmtSpeed = (s) => (s == null ? "—" : s >= 100 ? s.toFixed(0) : s.toFixed(1));

  // Everything DOM-side happens here: the initialization script runs at
  // document-creation time, when head/body do not exist yet.
  function boot() {
    const css = document.createElement("style");
    css.textContent = CSS;
    document.head.appendChild(css);

    const bar = document.createElement("div");
    bar.id = "piw-bar";
    bar.innerHTML = BAR_HTML;
    document.body.appendChild(bar);

    const $ = (id) => document.getElementById(id);

    // Label spans are built once; render() only writes what changed.
    const label = $("piw-label");
    label.innerHTML =
      '<span class="piw-name"></span><span class="piw-speed"></span>';
    const nameEl = label.querySelector(".piw-name");
    const speedEl = label.querySelector(".piw-speed");
    const logo = bar.querySelector(".piw-logo");
    let prevName = null;
    let prevSpeed = null;
    let prevMuted = null;
    let prevOk = null;

    function render() {
      if (!state) return;
      const ctl = $("piw-ctl");
      let name = "basalt";
      let speed = "остановлен";
      let muted = false;
      if (state.running && !state.loading && state.loaded) {
        name = state.model || "?";
        speed = state.speed ? fmtSpeed(state.speed) + " tok/s" : "idle";
      } else if (state.loading) {
        speed = "загрузка модели…";
      } else if (state.running && !state.loaded) {
        speed = "не загружен";
        muted = true;
      } else {
        muted = true;
      }
      if (name !== prevName) { nameEl.textContent = name; prevName = name; }
      const speedText = " · " + speed;
      if (speedText !== prevSpeed) { speedEl.textContent = speedText; prevSpeed = speedText; }
      if (muted !== prevMuted) {
        ctl.classList.toggle("piw-muted", muted);
        prevMuted = muted;
      }
      const ok = state.running && !state.loading && state.loaded;
      if (ok !== prevOk) {
        logo.src = ok ? LOGO : MONO;
        prevOk = ok;
      }
    }

    // Click on the model zone cycles to the next pack; the confirm strip
    // (inside the bar) guards a running engine.
    function nextPack() {
      const packs = (state && state.packs) || [];
      if (!packs.length) return null;
      const cur = packs.indexOf(state.cfg_pack);
      return packs[(cur + 1) % packs.length];
    }

    function choose(pack) {
      if (!state) return;
      if (state.running) {
        pendingPack = pack;
        $("piw-cname").textContent = pack;
        $("piw-confirm").classList.add("show");
      } else {
        host("switch:" + pack);
      }
    }

    $("piw-yes").onclick = () => {
      $("piw-confirm").classList.remove("show");
      if (pendingPack) host("switch:" + pendingPack);
      pendingPack = null;
    };
    $("piw-no").onclick = () => {
      $("piw-confirm").classList.remove("show");
      pendingPack = null;
    };
    $("piw-ctl").onclick = () => choose(nextPack());
    $("piw-min").onclick = () => host("min");
    $("piw-max").onclick = () => host("max");
    $("piw-close").onclick = () => host("hide");

    // Drag: the bar background hands the press to Windows' modal move loop
    // through the tauri window plugin, so the composited surface travels
    // with the frame at system cadence.
    bar.addEventListener("mousedown", (e) => {
      if (e.button !== 0) return;
      if (e.target.closest("#piw-ctl, .piw-wbtn, #piw-confirm")) return;
      e.preventDefault();
      host("dragstart");
    });

    let polling = false;
    async function poll() {
      if (polling || document.hidden) return;
      polling = true;
      try {
        const r = await fetch("http://127.0.0.1:8505/state");
        state = await r.json();
        render();
      } catch (e) {
        /* server not up yet */
      } finally {
        polling = false;
      }
    }
    poll();
    setInterval(poll, 1000);
    document.addEventListener("visibilitychange", poll);
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", boot);
  } else {
    boot();
  }
})();
"##;

fn main() {
    let url = resolve_url();
    let looks_like_url = url.contains("://") && url.split_once("://").is_some();
    let url = if looks_like_url {
        url
    } else {
        eprintln!("pi-web-app: bad url {url}, falling back to {DEFAULT_URL}");
        DEFAULT_URL.to_string()
    };
    let state: Shared = Arc::new(Mutex::new(BarState::default()));
    let switching = Arc::new(AtomicBool::new(false));
    {
        let s = Arc::clone(&state);
        std::thread::spawn(move || poll_loop(s));
    }
    {
        let s = Arc::clone(&state);
        let sw = switching.clone();
        std::thread::spawn(move || state_server(s, sw));
    }

    tauri::Builder::default()
        .manage(state)
        .manage(switching.clone())
        .setup(move |app| {
            let win = tauri::WebviewWindowBuilder::new(
                app,
                "main",
                tauri::WebviewUrl::External(url.parse().unwrap()),
            )
            .title("Pi Web")
            .decorations(false)
            .shadow(true)
            .resizable(true)
            .inner_size(1280.0, 800.0)
            .min_inner_size(640.0, 480.0)
            .visible(false)
            .initialization_script(BAR_SCRIPT)
            .build()?;

            let icon =
                tauri::image::Image::from_bytes(include_bytes!("../assets/app.ico"))?;
            tauri::tray::TrayIconBuilder::with_id("main-tray")
                .icon(icon)
                .tooltip("Pi Web")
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

            let w = win.clone();
            win.on_window_event(move |event| {
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = w.hide();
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
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
    }
}
