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
//! The native caption is blended with the active web theme via DWM: an
//! injected script reports the page's `--pi-bg` color over wry IPC and the
//! host recolors the title bar (glyphs follow light/dark by luminance).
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
use tao::rwh_06::{HasWindowHandle, RawWindowHandle};

const DEFAULT_URL: &str = "http://127.0.0.1:8504";
/// Hosts for which the app knows how to start the backend itself.
const LOCAL_HOSTS: [&str; 2] = ["127.0.0.1", "localhost"];
/// How long to wait for WSL to bring pi-web up before giving up.
const BACKEND_WAIT_SECS: u64 = 30;

/// Injected into the page: reports the active theme background (`--pi-bg`)
/// to the host so the native caption can be blended with it. Polls because
/// pi-web swaps themes at runtime; the diff guard keeps IPC quiet.
const THEME_SCRIPT: &str = r#"
(() => {
  let last = "";
  const send = () => {
    if (!window.ipc || !window.ipc.postMessage) return;
    let rgb = "";
    const v = getComputedStyle(document.documentElement).getPropertyValue("--pi-bg").trim();
    const m6 = v.match(/^#?([0-9a-f]{6})$/i);
    const m3 = v.match(/^#?([0-9a-f]{3})$/i);
    if (m6) {
      const n = parseInt(m6[1], 16);
      rgb = [(n >> 16) & 255, (n >> 8) & 255, n & 255].join(",");
    } else if (m3) {
      const h = m3[1];
      rgb = [parseInt(h[0] + h[0], 16), parseInt(h[1] + h[1], 16), parseInt(h[2] + h[2], 16)].join(",");
    }
    if (rgb && rgb !== last) {
      last = rgb;
      window.ipc.postMessage("piweb-caption:" + rgb);
    }
  };
  window.addEventListener("DOMContentLoaded", send);
  setInterval(send, 500);
})();
"#;

/// DWM attributes used to blend the native title bar with the web theme.
const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
const DWMWA_CAPTION_COLOR: u32 = 35;

#[link(name = "dwmapi")]
extern "system" {
    fn DwmSetWindowAttribute(hwnd: isize, attr: u32, pv: *const u32, cb: u32) -> i32;
}

/// Blend the native caption with the page theme: background color from the
/// page, glyph color (light/dark) chosen by luminance. Best effort — older
/// Windows builds simply keep the default caption.
#[allow(unsafe_code)]
fn apply_caption(hwnd: isize, rgb: &str) {
    if hwnd == 0 {
        return;
    }
    let mut parts = rgb.split(',');
    let parse = |p: Option<&str>| p.and_then(|s| s.trim().parse::<u32>().ok());
    let (Some(r), Some(g), Some(b)) = (
        parse(parts.next()),
        parse(parts.next()),
        parse(parts.next()),
    ) else {
        return;
    };
    if r > 255 || g > 255 || b > 255 {
        return;
    }
    let colorref = (b << 16) | (g << 8) | r; // COLORREF is 0x00BBGGRR
    let luminance = (299 * r + 587 * g + 114 * b) / 1000;
    let dark = u32::from(luminance < 128);
    unsafe {
        DwmSetWindowAttribute(hwnd, DWMWA_CAPTION_COLOR, &colorref, 4);
        let hr = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark, 4);
        if hr != 0 {
            // Older builds expose the same attribute under id 19.
            DwmSetWindowAttribute(hwnd, 19, &dark, 4);
        }
    }
}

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

    // Blend the native title bar with the web theme (best effort). The page
    // reports its own --pi-bg over IPC once loaded; start with the light
    // palette so the bar never flashes the default gray.
    let hwnd_raw: isize = window
        .window_handle()
        .ok()
        .and_then(|h| match h.as_raw() {
            RawWindowHandle::Win32(w) => Some(w.hwnd.get() as isize),
            _ => None,
        })
        .unwrap_or(0);
    apply_caption(hwnd_raw, "247,241,230");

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
                .with_initialization_script(THEME_SCRIPT)
                .with_ipc_handler(move |req| {
                    if let Some(rgb) = req.body().strip_prefix("piweb-caption:") {
                        apply_caption(hwnd_raw, rgb);
                    }
                })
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
