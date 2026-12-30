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
/// backend is merely slow to come up. Returns `true` once the port accepts
/// connections, `false` when every attempt timed out.
pub fn ensure_backend(url: &str) -> bool {
    let Some((host, port)) = url_host_port(url) else {
        return true;
    };
    if !LOCAL_HOSTS.contains(&host.as_str()) {
        return true;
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
        // Null stdin: wsl.exe must never attach to the (hidden) console.
        cmd.stdin(std::process::Stdio::null());
        no_window(&mut cmd);
        match cmd.output() {
            Ok(o) if o.status.success() => {}
            Ok(o) => {
                let err = String::from_utf8_lossy(&o.stderr);
                let err = err.trim();
                if err.is_empty() {
                    eprintln!("pi-harness: wsl start exit {}", o.status);
                } else {
                    eprintln!("pi-harness: wsl start exit {}: {err}", o.status);
                }
            }
            Err(e) => eprintln!("pi-harness: wsl start failed: {e}"),
        }
        let deadline = Instant::now() + Duration::from_secs(BACKEND_WAIT_SECS / 3);
        while Instant::now() < deadline {
            if port_open(&host, port) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    }
    eprintln!(
        "pi-web did not accept connections on {}:{} within {}s",
        host, port, BACKEND_WAIT_SECS
    );
    false
}

/// True when the UI is reachable right now (or the URL is not a local one,
/// in which case there is nothing for WSL to bring up).
pub fn backend_ready(url: &str) -> bool {
    let Some((host, port)) = url_host_port(url) else {
        return true;
    };
    if !LOCAL_HOSTS.contains(&host.as_str()) {
        return true;
    }
    port_open(&host, port)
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

/// The serve config the engine launches with. Chosen at start from
/// `PiHarness.config.json`, changed at runtime by the bar's model picker
/// (`/select`); every launch site follows it.
pub type Active = Arc<std::sync::Mutex<PathBuf>>;

pub fn launch_basalt(cfg: &AppConfig, serve_cfg: &std::path::Path) -> std::io::Result<std::process::Child> {
    let bin = cfg.basalt_exe.clone();
    let home = basalt_home(&bin);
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
    if let Err(e) = launch_basalt(&cfg, &cfg.basalt_config.clone()) {
        eprintln!("pi-web-app: basalt launch failed: {e}");
    }
    switching.store(false, Ordering::SeqCst);
}

/// The basalt models folder: `<home>/models`, where the serve configs and
/// the packs live.
pub fn models_dir(cfg: &AppConfig) -> PathBuf {
    basalt_home(&cfg.basalt_exe).join("models")
}

/// One entry of the model picker: a serve config file.
#[derive(serde::Serialize)]
pub struct ServeCfg {
    pub cfg: String,
    pub title: String,
    pub current: bool,
}

/// The display alias of a serve config (models[0].alias, falling back to
/// the file stem).
fn config_alias(path: &std::path::Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    let m = &v["models"][0];
    m["alias"]
        .as_str()
        .map(str::to_string)
        .or_else(|| path.file_stem().map(|s| s.to_string_lossy().to_string()))
}

/// List the picker: every `*.json` serve config in the models folder,
/// excluding the engine's `*.totals.json` sidecars and `.bak-*` backups.
/// Titled by `models[0].alias`. Scanned on demand only (menu open), never
/// polled in the background.
pub fn list_serve_configs(cfg: &AppConfig, active: &Active) -> Vec<ServeCfg> {
    let dir = models_dir(cfg);
    let want = active
        .lock()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string()));
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if !name.ends_with(".json")
                || name.ends_with(".totals.json")
                || name.contains(".bak-")
            {
                continue;
            }
            if !e.path().is_file() {
                continue;
            }
            let title =
                config_alias(&e.path()).unwrap_or_else(|| name.trim_end_matches(".json").to_string());
            let current = Some(&name) == want.as_ref();
            out.push(ServeCfg { cfg: name, title, current });
        }
    }
    out.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
    out
}

/// Best-effort sync of pi's config to the selected model, so pi keeps
/// requesting the alias the engine serves: the basalt provider gains an
/// entry for the alias (cloned from an existing one), settings.json's
/// defaultModel follows. Runs inside WSL, where pi lives; a one-time
/// `.bak-wrapper` backup guards the first edit. Failures are logged, never
/// fatal — the engine launch continues either way.
fn sync_pi_config(alias: &str) {
    const PY: &str = r#"
import json, sys, shutil, pathlib
alias = sys.argv[1]
agent = pathlib.Path.home() / ".pi" / "agent"
def load(p):
    return json.loads(p.read_text(encoding="utf-8"))
def save(p, v):
    bak = p.with_name(p.name + ".bak-wrapper")
    if not bak.exists():
        shutil.copy2(p, bak)
    p.write_text(json.dumps(v, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
mp, sp = agent / "models.json", agent / "settings.json"
try:
    models = load(mp)
except Exception:
    sys.exit(0)
prov = models.get("providers", {}).get("basalt")
if not prov:
    sys.exit(0)
entries = prov.setdefault("models", [])
if entries and not any(e.get("id") == alias for e in entries):
    base = dict(entries[0])
    base["id"] = alias
    base["name"] = alias
    entries.append(base)
    save(mp, models)
try:
    settings = load(sp)
except Exception:
    settings = {}
settings["defaultProvider"] = "basalt"
settings["defaultModel"] = alias
save(sp, settings)
"#;
    let mut cmd = Command::new("wsl.exe");
    cmd.args(["--", "python3", "-c", PY, alias]);
    no_window(&mut cmd);
    match cmd.output() {
        Ok(o) if o.status.success() => {}
        Ok(o) => eprintln!(
            "pi-harness: pi config sync exit {}: {}",
            o.status,
            String::from_utf8_lossy(&o.stderr).trim()
        ),
        Err(e) => eprintln!("pi-harness: pi config sync failed: {e}"),
    }
}

/// Picker selection (off the UI thread): point the active serve config at
/// the chosen file, restart the engine on it and sync pi to its alias. The
/// `switching` flag makes overlapping picks no-ops.
pub fn select_serve_thread(
    name: String,
    switching: Arc<AtomicBool>,
    cfg: AppConfig,
    active: Active,
) {
    if switching.swap(true, Ordering::SeqCst) {
        return;
    }
    // A bare file name in the models folder, nothing else.
    let path = models_dir(&cfg).join(&name);
    if name.contains(['/', '\\'])
        || !name.ends_with(".json")
        || name.ends_with(".totals.json")
        || !path.is_file()
    {
        eprintln!("pi-harness: reject select {name:?}");
        switching.store(false, Ordering::SeqCst);
        return;
    }
    if let Ok(mut p) = active.lock() {
        *p = path.clone();
    }
    if port_open("127.0.0.1", cfg.basalt_port) {
        let exe = cfg
            .basalt_exe
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "basalt.exe".to_string());
        kill_basalt(&exe, cfg.basalt_port);
    }
    if let Err(e) = launch_basalt(&cfg, &path) {
        eprintln!("pi-harness: select launch failed: {e}");
    }
    if let Some(alias) = config_alias(&path) {
        sync_pi_config(&alias);
    }
    switching.store(false, Ordering::SeqCst);
}

/// Restart the engine on the active serve config (off the UI thread).
pub fn restart_engine_thread(switching: Arc<AtomicBool>, cfg: AppConfig, active: Active) {
    if switching.swap(true, Ordering::SeqCst) {
        return;
    }
    let serve = active
        .lock()
        .map(|p| p.clone())
        .unwrap_or_else(|_| cfg.basalt_config.clone());
    let exe = cfg
        .basalt_exe
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "basalt.exe".to_string());
    kill_basalt(&exe, cfg.basalt_port);
    if let Err(e) = launch_basalt(&cfg, &serve) {
        eprintln!("pi-harness: restart launch failed: {e}");
    }
    switching.store(false, Ordering::SeqCst);
}