// basalt backend lifecycle: install paths, port probing, WSL bring-up of the
// pi-web services, local HTTP probes, config rewrite and engine start/stop.
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const LOCAL_HOSTS: [&str; 2] = ["127.0.0.1", "localhost"];
pub const BACKEND_WAIT_SECS: u64 = 60;

/// User-editable settings: `PiHarness.config.json` next to the executable.
/// Every field falls back to the documented default when the file or a key
/// is missing, so an empty or partial config still boots.
#[derive(Clone, Debug, serde::Deserialize)]
#[serde(default)]
pub struct AppConfig {
    /// basalt engine executable; its `<home>/bin/` parent is the install root
    /// (venv python and log dir are derived from it).
    pub basalt_exe: PathBuf,
    /// Serve config whose `models[0].model` a pack switch rewrites.
    pub basalt_config: PathBuf,
    pub basalt_port: u16,
    pub state_port: u16,
    pub ui_url: String,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            basalt_exe: PathBuf::from(r"D:\AI\basalt\bin\basalt.exe"),
            basalt_config: PathBuf::from(r"D:\AI\basalt\models\qwen4-35b.json"),
            basalt_port: 8080,
            state_port: 8505,
            ui_url: "http://127.0.0.1:8504".to_string(),
        }
    }
}

pub fn load_config() -> AppConfig {
    let path = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("PiHarness.config.json")))
        .unwrap_or_else(|| PathBuf::from("PiHarness.config.json"));
    std::fs::read_to_string(&path)
        .ok()
        .and_then(|t| serde_json::from_str::<AppConfig>(&t).ok())
        .unwrap_or_default()
}

/// Install root derived from the exe location: `<home>/bin/basalt.exe`.
pub fn basalt_home(exe: &std::path::Path) -> PathBuf {
    exe.parent()
        .and_then(|bin| bin.parent())
        .map(|home| home.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Split an http(s) URL into (host, port), applying default ports.
pub fn url_host_port(url: &str) -> Option<(String, u16)> {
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

pub fn port_open(host: &str, port: u16) -> bool {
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
pub fn ensure_backend(url: &str) {
    let Some((host, port)) = url_host_port(url) else {
        return;
    };
    if !LOCAL_HOSTS.contains(&host.as_str()) {
        return;
    }
    // Start both units unconditionally: `systemctl start` is a no-op on
    // active units, and an open pi-web port says nothing about the session
    // daemon, which the Terminal plugin needs separately.
    let script =
        "export XDG_RUNTIME_DIR=/run/user/$(id -u); systemctl --user start pi-web pi-web-sessiond";
    // Retries matter after a reboot: the first wsl.exe call boots the VM,
    // which can fail or arrive too late for the systemd units.
    for _attempt in 0..3 {
        let mut cmd = Command::new("wsl.exe");
        cmd.args(["--", "bash", "-lc", script]);
        no_window(&mut cmd);
        match cmd.output() {
            Ok(o) if o.status.success() => {}
            Ok(o) => eprintln!("pi-harness: wsl start exit {}", o.status),
            Err(e) => eprintln!("pi-harness: wsl start failed: {e}"),
        }
        let deadline = Instant::now() + Duration::from_secs(BACKEND_WAIT_SECS / 3);
        while Instant::now() < deadline {
            if port_open(&host, port) {
                return;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    }
    eprintln!(
        "pi-web did not accept connections on {}:{} within {}s",
        host, port, BACKEND_WAIT_SECS
    );
}

/// CREATE_NO_WINDOW for spawned console helpers.
pub fn no_window(cmd: &mut Command) {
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
pub fn http_get(port: u16, path: &str) -> Option<String> {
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

/// Rewrite `models[0].model` in the serve config (with a timestamped backup),
/// unless the pack already matches.
pub fn edit_config_model(path: &std::path::Path, pack: &str) -> std::io::Result<()> {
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

pub fn kill_basalt(exe_name: &str, port: u16) {
    let mut cmd = Command::new("taskkill.exe");
    cmd.args(["/IM", exe_name, "/F", "/T"]);
    no_window(&mut cmd);
    let _ = cmd.status();
    // Give the 27 GB engine time to release the port before relaunching.
    for _ in 0..60 {
        if !port_open("127.0.0.1", port) {
            break;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

pub fn launch_basalt(cfg: &AppConfig) -> std::io::Result<std::process::Child> {
    let bin = cfg.basalt_exe.clone();
    let home = basalt_home(&bin);
    let serve_cfg = cfg.basalt_config.clone();
    let py = home.join(r".venv\Scripts\python.exe");
    // The engine runs headless: no console window and no terminal tab is
    // ever created (CREATE_NO_WINDOW), and its output lands in a log file
    // under the basalt home so a failed launch stays diagnosable.
    let log_dir = home.join("logs");
    let _ = std::fs::create_dir_all(&log_dir);
    let log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_dir.join("basalt-harness.log"))?;
    let err = log.try_clone()?;
    let mut cmd = Command::new(&bin);
    cmd.args([
        "serve",
        "--config",
        serve_cfg.to_str().unwrap_or_default(),
        "--python",
        py.to_str().unwrap_or_default(),
    ]);
    cmd.current_dir(&home);
    cmd.stdout(std::process::Stdio::from(log));
    cmd.stderr(std::process::Stdio::from(err));
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.spawn()
}

/// Last non-empty log line: the honest reason a launch failed (e.g. the
/// dGPU being disabled in BIOS shows up here as a CUDA init error).
pub fn launch_error_tail(cfg: &AppConfig) -> Option<String> {
    let home = basalt_home(&cfg.basalt_exe);
    let path = home.join("logs").join("basalt-harness.log");
    let text = std::fs::read_to_string(&path).ok()?;
    let line = text.lines().rev().find(|l| !l.trim().is_empty())?;
    Some(line.trim().chars().take(90).collect())
}

/// Model switch flow (runs off the UI thread): kill a running engine, point
/// the config at the chosen pack, relaunch. The `switching` flag makes
/// overlapping clicks no-ops.
pub fn switch_model_thread(pack: String, switching: Arc<AtomicBool>, cfg: AppConfig) {
    if switching.swap(true, Ordering::SeqCst) {
        return;
    }
    if port_open("127.0.0.1", cfg.basalt_port) {
        let name = cfg
            .basalt_exe
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "basalt.exe".to_string());
        kill_basalt(&name, cfg.basalt_port);
    }
    if let Err(e) = edit_config_model(&cfg.basalt_config, &pack) {
        eprintln!("pi-harness: config edit failed: {e}");
    }
    if let Err(e) = launch_basalt(&cfg) {
        eprintln!("pi-web-app: basalt launch failed: {e}");
    }
    switching.store(false, Ordering::SeqCst);
}