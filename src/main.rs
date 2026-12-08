//! Standalone desktop wrapper for the PI WEB web UI.
//!
//! Opens `http://127.0.0.1:8504` (or a URL from the first CLI argument /
//! `PI_WEB_URL` environment variable) in a native window backed by
//! WebView2 on Windows — no browser tabs, no address bar.
//!
//! Backend lifecycle (Antigravity-style): PI WEB runs inside WSL as systemd
//! user services (`pi-web`, `pi-web-sessiond`). If the port is not answering
//! at launch, the app starts the services through `wsl.exe` and waits for
//! the backend before creating the webview; the window itself appears
//! immediately. WSL2 mirrored networking makes the WSL loopback reachable
//! from Windows at 127.0.0.1.
//!
//! Build for Windows from WSL/Linux with:
//!   cargo build --release --target x86_64-pc-windows-gnu
//! then place WebView2Loader.dll next to the exe (see README.md).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::net::{TcpStream, ToSocketAddrs};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoop},
    window::WindowBuilder,
};

const DEFAULT_URL: &str = "http://127.0.0.1:8504";
/// Hosts for which the app knows how to start the backend itself.
const LOCAL_HOSTS: [&str; 2] = ["127.0.0.1", "localhost"];
/// How long to wait for WSL to bring pi-web up before giving up.
const BACKEND_WAIT_SECS: u64 = 30;

/// Persistent WebView2 user-data directory (cache, localStorage, cookies).
/// Without it WebView2 runs an ephemeral profile and everything is lost on
/// exit, so the app keeps its own stable cache across launches.
fn user_data_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(|base| PathBuf::from(base).join("PiWebApp").join("UserData"))
        .unwrap_or_else(|| std::env::temp_dir().join("pi-web-app-userdata"))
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
        return; // unparseable URL: let WebView2 report the error
    };
    if !LOCAL_HOSTS.contains(&host.as_str()) {
        return; // remote URL: nothing to start locally
    }
    if port_open(&host, port) {
        return;
    }

    let script = "export XDG_RUNTIME_DIR=/run/user/$(id -u); systemctl --user start pi-web pi-web-sessiond";
    let mut cmd = Command::new("wsl.exe");
    cmd.args(["--", "bash", "-lc", script]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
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

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let url = resolve_url();

    let event_loop = EventLoop::new();
    let window = WindowBuilder::new()
        .with_title("PI WEB")
        .with_inner_size(LogicalSize::new(1280.0, 800.0))
        .with_min_inner_size(LogicalSize::new(640.0, 480.0))
        .build(&event_loop)?;

    let data_dir = user_data_dir();
    std::fs::create_dir_all(&data_dir)?;
    let mut web_context = wry::WebContext::new(Some(data_dir));

    // Bring the backend up off the UI thread; the window is visible already.
    let ready = Arc::new(AtomicBool::new(false));
    {
        let ready = Arc::clone(&ready);
        let url_bg = url.clone();
        std::thread::spawn(move || {
            ensure_backend(&url_bg);
            ready.store(true, Ordering::SeqCst);
        });
    }

    let mut webview: Option<wry::WebView> = None;
    event_loop.run(move |event, _, control_flow| {
        match event {
            Event::WindowEvent {
                window_id,
                event: WindowEvent::CloseRequested,
                ..
            } if window_id == window.id() => *control_flow = ControlFlow::Exit,
            _ => {}
        }

        if webview.is_some() {
            *control_flow = ControlFlow::Wait;
            return;
        }
        if ready.load(Ordering::SeqCst) {
            match wry::WebViewBuilder::new_with_web_context(&mut web_context)
                .with_url(&url)
                .build(&window)
            {
                Ok(wv) => {
                    webview = Some(wv);
                    *control_flow = ControlFlow::Wait;
                }
                Err(e) => {
                    eprintln!("failed to create the WebView2 control: {e}");
                    *control_flow = ControlFlow::Exit;
                }
            }
        } else {
            // Tick while the backend starts so the webview appears promptly;
            // the blank window is the "loading" state.
            *control_flow = ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(250));
        }
    })
}
