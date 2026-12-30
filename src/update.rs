// basalt engine auto-update: GitHub latest release, background download,
// in-place swap, engine restart. Exactly one backup of the previous version
// is kept at <home>/update-backup; a previous backup is deleted before the
// new one is written, so only the immediately previous version ever
// survives. models/, logs/ and .venv/ are never touched.

use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::backend::{
    basalt_home, kill_basalt, launch_basalt, launch_error_tail, no_window, port_open, Active,
    AppConfig,
};
use crate::state::Shared;

const API: &str = "https://api.github.com/repos/jesdga95/basalt/releases/latest";
const BACKUP: &str = "update-backup";

fn set_status(state: &Shared, text: &str) {
    state.lock().unwrap().update_status = text.to_string();
}

fn hidden(cmd: &mut Command) {
    no_window(cmd);
}

fn run(program: &str, args: &[&str]) -> std::io::Result<std::process::Output> {
    let mut c = Command::new(program);
    c.args(args);
    hidden(&mut c);
    c.output()
}

/// The version the on-disk (or staged) engine reports: `basalt.exe --version`.
fn engine_version(exe: &Path) -> Option<String> {
    let mut c = Command::new(exe);
    c.arg("--version");
    hidden(&mut c);
    let out = c.output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if text.is_empty() {
        None
    } else {
        Some(text.trim_start_matches('v').to_string())
    }
}

/// Leading numeric run of a dot-separated version; "4-rc1" yields 4.
fn seg(s: &str) -> Option<u32> {
    s.split(|c: char| !c.is_ascii_digit())
        .next()
        .and_then(|n| if n.is_empty() { None } else { n.parse().ok() })
}

fn parse_ver(s: &str) -> Option<Vec<u32>> {
    let mut it = s.trim().trim_start_matches('v').split('.');
    Some(vec![seg(it.next()?)?, seg(it.next().unwrap_or("0"))?, seg(it.next().unwrap_or("0"))?])
}

fn ver_lt(a: &str, b: &str) -> bool {
    match (parse_ver(a), parse_ver(b)) {
        (Some(x), Some(y)) => x < y,
        _ => a < b,
    }
}

/// Copy a release entry into place: directories recurse, plain files are
/// copied as-is. The release zips carry top-level files (LICENSE, README.md,
/// pyproject.toml, uv.lock), so the swap loop meets both kinds.
fn copy_dir(src: &Path, dst: &Path) -> std::io::Result<()> {
    let md = fs::symlink_metadata(src)?;
    if !md.is_dir() {
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(src, dst)?;
        return Ok(());
    }
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let to = dst.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &to)?;
        } else {
            fs::copy(entry.path(), to)?;
        }
    }
    Ok(())
}

fn rm_rf(path: &Path) {
    match fs::symlink_metadata(path) {
        Ok(md) if md.is_dir() => {
            if let Ok(rd) = fs::read_dir(path) {
                for e in rd.flatten() {
                    rm_rf(&e.path());
                }
            }
            let _ = fs::remove_dir(path);
        }
        Ok(_) => {
            let _ = fs::remove_file(path);
        }
        Err(_) => {}
    }
}

fn mib(bytes: u64) -> String {
    format!("{:.1}", bytes as f64 / 1_048_576.0)
}

/// curl.exe to a file, with the bar status refreshed from the file size.
fn download(state: &Shared, url: &str, total: u64, dest: &Path) -> std::io::Result<()> {
    let mut c = Command::new("curl.exe");
    c.args(["-sSL", "-o"]).arg(dest).arg(url);
    hidden(&mut c);
    let mut child = c.spawn()?;
    loop {
        if let Some(status) = child.try_wait()? {
            if !status.success() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::Other,
                    format!("curl exit {status}"),
                ));
            }
            return Ok(());
        }
        if let Ok(md) = fs::metadata(dest) {
            let have = md.len();
            if total > 0 {
                set_status(
                    state,
                    &format!("Downloading {} / {} MB…", mib(have), mib(total)),
                );
            } else {
                set_status(state, &format!("Downloading {} MB…", mib(have)));
            }
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// `uv sync` in the installed source tree so the Python environment matches
/// the new uv.lock (v0.11.0+ bumps deps; the old venv then fails doctor).
/// UV_PROJECT_ENVIRONMENT keeps the existing .venv location (source tree or
/// its parent) instead of letting uv create a fresh one elsewhere.
/// Project-local uv first (D:\AI\basalt\uv.exe), then home, then PATH.
/// The machine policy is uv-per-project, not system-wide.
fn uv_path(home: &Path) -> Option<std::path::PathBuf> {
    [
        home.parent().map(|p| p.join("uv.exe")),
        Some(home.join("uv.exe")),
        None,
    ]
    .into_iter()
    .flatten()
    .find(|p| p.exists())
    .or_else(|| {
        ["uv.exe", "uv"]
            .iter()
            .find(|n| {
                let mut c = Command::new(*n);
                c.arg("--version");
                hidden(&mut c);
                c.output().map(|o| o.status.success()).unwrap_or(false)
            })
            .map(|n| std::path::PathBuf::from(*n))
    })
}

/// Sync the venv to the lock found in `proj` (used both forward — the new
/// tree — and backward — the restored tree — so a rollback never leaves the
/// venv paired with the wrong engine).
fn uv_sync_at(proj: &Path, venv: &Path) -> Result<(), String> {
    let uv = uv_path(proj).ok_or("uv not found: put uv.exe in the project root")?;
    let mut c = Command::new(&uv);
    c.current_dir(proj);
    c.env("UV_PROJECT_ENVIRONMENT", venv);
    c.args(["sync"]);
    hidden(&mut c);
    let out = c.output().map_err(|e| format!("uv sync failed to start: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "uv sync failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(())
}

/// uv must exist before we stop the engine, so a missing tool never leaves
/// the machine half-updated.
fn uv_available(home: &Path) -> bool {
    uv_path(home).is_some()
}

/// Launch the engine and wait for its port, like the bar's start flow.
fn relaunch_wait(cfg: &AppConfig, active: &Active) -> Result<(), String> {
    let serve = active
        .lock()
        .map(|p| p.clone())
        .unwrap_or_else(|_| cfg.basalt_config.clone());
    let mut child = launch_basalt(cfg, &serve).map_err(|e| format!("launch failed: {e}"))?;
    let deadline = std::time::Instant::now() + Duration::from_secs(300);
    loop {
        if port_open("127.0.0.1", cfg.basalt_port) {
            return Ok(());
        }
        if let Ok(Some(status)) = child.try_wait() {
            let tail = launch_error_tail(cfg).unwrap_or_else(|| format!("exit {status}"));
            return Err(tail);
        }
        if std::time::Instant::now() > deadline {
            return Err(launch_error_tail(cfg)
                .unwrap_or_else(|| "engine did not come up".to_string()));
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// Undo a half-finished swap: drop what was installed, put the backup back.
fn rollback(home: &Path, backup: &Path, moved: &[String], installed: &[String]) {
    for name in installed {
        rm_rf(&home.join(name));
    }
    for name in moved {
        let _ = fs::rename(backup.join(name), home.join(name));
    }
}

/// Run the check inline (the synchronous /check endpoint) and return the
/// result text so the page can apply it directly from the fetch; also
/// records it in `state.update_status`. Downloads nothing.
pub fn check_sync(state: &Shared, cfg: &AppConfig) -> String {
    let text = match do_check(state, cfg) {
        Ok(t) => t,
        Err(e) => format!("Check failed: {e}"),
    };
    set_status(state, &text);
    text
}

/// Kick off an install (download + swap + relaunch) unless one is running.
/// The user confirms via the "Update available" segment before this fires.
pub fn start_install(state: Shared, updating: Arc<AtomicBool>, cfg: AppConfig, active: Active) {
    if updating.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        let text = match do_install(&state, &cfg, &active) {
            Ok(t) => t,
            Err(e) => format!("Update failed: {e}"),
        };
        set_status(&state, &text);
        updating.store(false, Ordering::SeqCst);
    });
}

/// Query the latest GitHub release: tag, windows-x64 asset URL and size.
fn fetch_latest() -> Result<(String, String, u64), String> {
    let out = run("curl.exe", &["-s", "-H", "User-Agent: pi-harness", API])
        .map_err(|e| format!("check request failed: {e}"))?;
    if !out.status.success() {
        return Err("check request failed".to_string());
    }
    let json: serde_json::Value = serde_json::from_slice(&out.stdout)
        .map_err(|e| format!("bad release json: {e}"))?;
    let tag = json["tag_name"]
        .as_str()
        .unwrap_or_default()
        .trim_start_matches('v')
        .to_string();
    if tag.is_empty() {
        return Err("no release tag".to_string());
    }
    let asset = json["assets"]
        .as_array()
        .and_then(|arr| {
            arr.iter().find(|a| {
                a["name"]
                    .as_str()
                    .unwrap_or_default()
                    .ends_with("windows-x64.zip")
            })
        })
        .cloned();
    let (url, total) = match asset {
        Some(a) => (
            a["browser_download_url"].as_str().unwrap_or_default().to_string(),
            a["size"].as_u64().unwrap_or(0),
        ),
        None => return Err("no windows-x64 asset in the release".to_string()),
    };
    if url.is_empty() {
        return Err("asset has no download url".to_string());
    }
    Ok((tag, url, total))
}

/// Check-only: report whether a newer release exists, downloading nothing.
fn do_check(state: &Shared, cfg: &AppConfig) -> Result<String, String> {
    set_status(state, "Checking…");
    let (tag, _url, _total) = fetch_latest()?;
    let current =
        engine_version(&cfg.basalt_exe).ok_or("cannot read the installed version")?;
    if !ver_lt(&current, &tag) {
        let shown = parse_ver(&current)
            .map(|v| v.iter().map(|n| n.to_string()).collect::<Vec<_>>().join("."))
            .unwrap_or_else(|| current.clone());
        return Ok(format!("Up to date — v{shown}"));
    }
    Ok(format!("Update available — v{tag}"))
}

/// Install (user-confirmed): download the newer release, swap it in, relaunch.
fn do_install(state: &Shared, cfg: &AppConfig, active: &Active) -> Result<String, String> {
    set_status(state, "Checking…");
    let (tag, url, total) = fetch_latest()?;
    let current =
        engine_version(&cfg.basalt_exe).ok_or("cannot read the installed version")?;
    if !ver_lt(&current, &tag) {
        let shown = parse_ver(&current)
            .map(|v| v.iter().map(|n| n.to_string()).collect::<Vec<_>>().join("."))
            .unwrap_or_else(|| current.clone());
        return Ok(format!("Up to date — v{shown}"));
    }

    let home = basalt_home(&cfg.basalt_exe);
    let exe_name = cfg
        .basalt_exe
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "basalt.exe".to_string());

    // 3. Temp staging on the system drive.
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let tmp = std::env::temp_dir().join(format!("pi-harness-basalt-{stamp}"));
    rm_rf(&tmp);
    fs::create_dir_all(&tmp).map_err(|e| format!("temp dir failed: {e}"))?;
    let zip = tmp.join("release.zip");

    // 4. Download.
    set_status(state, &format!("Downloading v{tag}…"));
    download(state, &url, total, &zip)
        .map_err(|e| format!("download failed: {e}"))?;

    // 5. Extract: bsdtar first, PowerShell Expand-Archive as fallback.
    set_status(state, "Extracting…");
    let zip_s = zip.to_string_lossy().to_string();
    let tmp_s = tmp.to_string_lossy().to_string();
    let tar_ok = run("tar.exe", &["-xf", &zip_s, "-C", &tmp_s])
        .map(|o| o.status.success())
        .unwrap_or(false);
    if !tar_ok {
        let ps = format!("Expand-Archive -LiteralPath '{zip_s}' -DestinationPath '{tmp_s}' -Force");
        let _ = run("powershell.exe", &["-NoProfile", "-Command", &ps]);
    }
    let src = match fs::read_dir(&tmp)
        .ok()
        .and_then(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .find(|p| p.join("bin").join(&exe_name).exists())
        }) {
        Some(p) => p,
        None => {
            rm_rf(&tmp);
            return Err("release layout unexpected (no bin/basalt.exe)".to_string());
        }
    };

    // 6. The staged binary must report the new version. v0.11.0+ appends a
    //    git hash ("v0.11.0 (14a54d7236)"), so compare parsed versions, not
    //    raw strings.
    let staged_ver = engine_version(&src.join("bin").join(&exe_name));
    let staged_ok = match (&staged_ver, parse_ver(tag.as_str())) {
        (Some(s), Some(tv)) => parse_ver(s).as_deref() == Some(tv.as_slice()),
        _ => false,
    };
    if !staged_ok {
        rm_rf(&tmp);
        return Err(format!(
            "staged binary reports {:?}, expected v{tag}",
            staged_ver
        ));
    }

    // 7. Stop the engine, then swap. The old backup goes away first: only
    //    the immediately previous version is ever kept. uv is required for
    //    the post-swap venv sync, so check before killing anything.
    if !uv_available(&home) {
        rm_rf(&tmp);
        return Err(
            "update needs uv for `uv sync` after the swap; put uv.exe in the project root".to_string(),
        );
    }
    let venv = home
        .join(".venv")
        .exists()
        .then(|| home.join(".venv"))
        .or_else(|| {
            home.parent()
                .map(|p| p.join(".venv"))
                .filter(|p| p.exists())
        })
        .unwrap_or_else(|| home.join(".venv"));
    set_status(state, "Installing…");
    kill_basalt(&exe_name, cfg.basalt_port);
    let backup = home.join(BACKUP);
    rm_rf(&backup);
    fs::create_dir_all(&backup).map_err(|e| format!("backup dir failed: {e}"))?;
    let _ = fs::write(backup.join("VERSION"), format!("{current}\n"));

    let mut moved: Vec<String> = Vec::new();
    let mut installed: Vec<String> = Vec::new();
    let swap = (|| -> Result<(), String> {
        for entry in fs::read_dir(&src).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let name = entry.file_name().to_string_lossy().to_string();
            let dst = home.join(&name);
            if dst.exists() {
                // Same volume, so rename is instant; retry briefly in case
                // Windows is still releasing handles from the killed engine,
                // then fall back to copy + delete.
                let mut renamed = false;
                for _ in 0..20 {
                    if fs::rename(&dst, backup.join(&name)).is_ok() {
                        renamed = true;
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(250));
                }
                if !renamed {
                    copy_dir(&dst, &backup.join(&name))
                        .map_err(|e| format!("{name} backup failed: {e}"))?;
                    rm_rf(&dst);
                }
                moved.push(name.clone());
            }
            copy_dir(&entry.path(), &dst)
                .map_err(|e| format!("{name} install failed: {e}"))?;
            installed.push(name);
        }
        Ok(())
    })();
    if let Err(e) = swap {
        rollback(&home, &backup, &moved, &installed);
        if home.join("uv.lock").exists() {
            let _ = uv_sync_at(&home, &venv);
        }
        let _ = relaunch_wait(cfg, active);
        rm_rf(&tmp);
        return Err(format!("{e} (rolled back)"));
    }

    // 7b. Sync the Python environment to the new uv.lock. On failure the
    //    swap stays in place (venv and lock now agree only after a manual
    //    uv sync); rolling back would pair the old engine with the new
    //    venv, which fails doctor just as loudly.
    set_status(state, "Syncing Python environment…");
    if let Err(e) = uv_sync_at(&home, &venv) {
        rm_rf(&tmp);
        return Err(format!(
            "{e}; run `uv sync` in {} manually, then start the engine",
            home.display()
        ));
    }

    // 8. Relaunch; a new engine that does not come up rolls the swap back,
    //    venv included, so the old engine starts against its own lock.
    set_status(state, "Restarting engine…");
    if let Err(e) = relaunch_wait(cfg, active) {
        rollback(&home, &backup, &moved, &installed);
        if home.join("uv.lock").exists() {
            if let Err(ve) = uv_sync_at(&home, &venv) {
                rm_rf(&tmp);
                return Err(format!(
                    "engine did not come up on v{tag}: {e}; rollback venv sync failed: {ve}; run `uv sync` in {} manually",
                    home.display()
                ));
            }
        }
        let _ = relaunch_wait(cfg, active);
        rm_rf(&tmp);
        return Err(format!("engine did not come up on v{tag}: {e} (rolled back)"));
    }
    rm_rf(&tmp);
    Ok(format!("Updated to v{tag}"))
}
