//! Standalone desktop wrapper for the PI WEB web UI.
//!
//! Opens `http://127.0.0.1:8504` (or a URL from the first CLI argument /
//! `PI_WEB_URL` environment variable) in a native window backed by
//! WebView2 on Windows — no browser tabs, no address bar.
//!
//! The window is frameless: the native caption is stripped (keeping the
//! resizable frame, so DWM shadow, border-resize and rounding stay native)
//! and replaced by an HTML title bar injected into the page. The bar blends
//! with the active pi-web theme (`--pi-bg`), carries the window controls,
//! and hosts a basalt control: a model picker over the `.basalt` packs in
//! the models directory plus the running model name and live decode speed
//! (polled from basalt's `/health` and `/metrics`).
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

use std::borrow::Cow;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tao::rwh_06::{HasWindowHandle, RawWindowHandle};
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoop},
    window::WindowBuilder,
};
use wry::http::{header, Response, StatusCode};

const DEFAULT_URL: &str = "http://127.0.0.1:8504";
/// Hosts for which the app knows how to start the backend itself.
const LOCAL_HOSTS: [&str; 2] = ["127.0.0.1", "localhost"];
/// How long to wait for WSL to bring pi-web up before giving up.
const BACKEND_WAIT_SECS: u64 = 30;
/// basalt's default port (health/metrics polling and the model switch flow).
const BASALT_PORT: u16 = 8080;
/// Bar state polling interval.
const POLL_MS: u64 = 1500;

/// Minimal Win32 surface: frameless style surgery, window controls and the
/// caption-drag trick. Everything else goes through tao/wry.
#[allow(unsafe_code, non_snake_case)]
mod win32 {
    pub const GWL_STYLE: i32 = -16;
    pub const WS_CAPTION: usize = 0x00C0_0000;
    pub const SWP_NOSIZE: u32 = 0x0001;
    pub const SWP_NOMOVE: u32 = 0x0002;
    pub const SWP_NOZORDER: u32 = 0x0004;
    pub const SWP_NOACTIVATE: u32 = 0x0010;
    pub const SWP_FRAMECHANGED: u32 = 0x0020;
    pub const SW_MINIMIZE: i32 = 6;
    pub const SW_RESTORE: i32 = 9;
    pub const SW_MAXIMIZE: i32 = 3;
    pub const SW_HIDE: i32 = 0;
    pub const SW_SHOW: i32 = 5;
    pub const WM_CLOSE: u32 = 0x0010;
    pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    pub const GW_CHILD: u32 = 5;
    pub const GWLP_WNDPROC: i32 = -4;
    pub const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
    pub const GCLP_HBRBACKGROUND: i32 = -10;
    pub const DWMWA_CAPTION_COLOR: u32 = 35;
    pub const DWMWA_BORDER_COLOR: u32 = 34;
    pub const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
    // Tray machinery
    pub const HWND_MESSAGE: isize = -3;
    pub const WM_APP_TRAY: u32 = 0x8001;
    pub const TRAY_RBUTTONUP: u32 = 0x0205;
    pub const TRAY_LBUTTONDBLCLK: u32 = 0x0203;
    pub const NIF_MESSAGE: u32 = 0x01;
    pub const NIF_ICON: u32 = 0x02;
    pub const NIF_TIP: u32 = 0x04;
    pub const NIM_ADD: u32 = 0x00;
    pub const NIM_DELETE: u32 = 0x02;
    pub const IMAGE_ICON: u32 = 1;
    pub const LR_SHARED: u32 = 0x8000;
    pub const MF_STRING: u32 = 0x0000;
    pub const ID_OPEN: isize = 1;
    pub const ID_QUIT: isize = 2;
    pub const ICON_RES_ID: isize = 1; // resource id written by build.rs

    #[repr(C)]
    pub struct POINT {
        pub x: i32,
        pub y: i32,
    }

    #[repr(C)]
    pub struct RECT {
        pub L: i32,
        pub T: i32,
        pub R: i32,
        pub B: i32,
    }

    #[repr(C)]
    pub struct WNDCLASSW {
        pub style: u32,
        pub lpfnWndProc: isize,
        pub cbClsExtra: i32,
        pub cbWndExtra: i32,
        pub hInstance: isize,
        pub hIcon: isize,
        pub hCursor: isize,
        pub hbrBackground: isize,
        pub lpszMenuName: *const u16,
        pub lpszClassName: *const u16,
    }

    #[repr(C)]
    pub struct NOTIFYICONDATAW {
        pub cb_size: u32,
        pub hwnd: isize,
        pub u_id: u32,
        pub u_flags: u32,
        pub u_callback_message: u32,
        pub h_icon: isize,
        pub sz_tip: [u16; 128],
        pub dw_state: u32,
        pub dw_state_mask: u32,
        pub sz_info: [u16; 256],
        pub u_timeout_or_version: u32,
        pub sz_info_title: [u16; 64],
        pub dw_info_flags: u32,
        pub guid_item: [u32; 4],
        pub h_balloon_icon: isize,
    }

    extern "system" {
        pub fn GetWindowLongPtrW(hwnd: isize, index: i32) -> isize;
        pub fn SetWindowLongPtrW(hwnd: isize, index: i32, value: isize) -> isize;
        pub fn SetWindowPos(
            hwnd: isize,
            after: isize,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            flags: u32,
        ) -> i32;
        pub fn ShowWindow(hwnd: isize, cmd: i32) -> i32;
        pub fn IsZoomed(hwnd: isize) -> i32;
        pub fn IsIconic(hwnd: isize) -> i32;
        pub fn PostMessageW(hwnd: isize, msg: u32, wparam: isize, lparam: isize) -> i32;
        pub fn RegisterClassW(cls: *const WNDCLASSW) -> u16;
        pub fn CreateWindowExW(
            ex: u32,
            cls: *const u16,
            name: *const u16,
            style: u32,
            x: i32,
            y: i32,
            w: i32,
            h: i32,
            parent: isize,
            menu: isize,
            inst: isize,
            param: isize,
        ) -> isize;
        pub fn DefWindowProcW(hwnd: isize, msg: u32, wp: isize, lp: isize) -> isize;
        pub fn Shell_NotifyIconW(msg: u32, data: *const NOTIFYICONDATAW) -> bool;
        pub fn LoadImageW(
            inst: isize,
            name: *const u16,
            type_: u32,
            cx: i32,
            cy: i32,
            flags: u32,
        ) -> isize;
        pub fn GetModuleHandleW(name: *const u16) -> isize;
        pub fn GetWindowRect(hwnd: isize, rect: *mut RECT) -> i32;
        pub fn GetWindow(hwnd: isize, cmd: u32) -> isize;
        pub fn GetClientRect(hwnd: isize, rect: *mut RECT) -> i32;
        pub fn ClientToScreen(hwnd: isize, point: *mut POINT) -> bool;
        pub fn SendMessageW(hwnd: isize, msg: u32, wp: isize, lp: isize) -> isize;
        pub fn GetCursorPos(pt: *mut POINT) -> bool;
        pub fn CreatePopupMenu() -> isize;
        pub fn AppendMenuW(menu: isize, flags: u32, id: isize, text: *const u16) -> bool;
        pub fn SetForegroundWindow(hwnd: isize) -> bool;
        pub fn TrackPopupMenu(
            menu: isize,
            flags: u32,
            x: i32,
            y: i32,
            reserved: i32,
            hwnd: isize,
            rect: *const (),
        ) -> i32;
        pub fn DestroyMenu(menu: isize) -> bool;
        pub fn SetClassLongPtrW(hwnd: isize, index: i32, value: isize) -> isize;
        pub fn CreateSolidBrush(color: u32) -> isize;
        pub fn DeleteObject(obj: isize) -> bool;
    }

    #[link(name = "dwmapi")]
    extern "system" {
        pub fn DwmSetWindowAttribute(hwnd: isize, attr: u32, value: *const u32, size: u32) -> i32;
    }
}

/// Main window handle, shared with the tray window procedure.
static MAIN_HWND: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
/// Leaked NOTIFYICONDATAW pointer (as usize: raw pointers are not Send).
static TRAY_NID: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
/// Whether the tray icon was successfully registered.
static TRAY_OK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Current window-class background brush, replaced on theme change.
static CURRENT_BRUSH: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
static CHILD_HWND: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

fn wide(s: &str) -> Vec<u16> {
    let mut v: Vec<u16> = s.encode_utf16().collect();
    v.push(0);
    v
}

/// Paint the frameless window's top strip and DWM caption area with the
/// theme background color so no contrasting band shows above the HTML bar.
fn apply_caption(hwnd: isize, r: u8, g: u8, b: u8) {
    let colorref = ((b as u32) << 16) | ((g as u32) << 8) | (r as u32);
    let lum = (299 * r as u32 + 587 * g as u32 + 114 * b as u32) / 1000;
    let dark = if lum < 128 { 1u32 } else { 0u32 };
    #[allow(unsafe_code)]
    unsafe {
        win32::DwmSetWindowAttribute(hwnd, win32::DWMWA_CAPTION_COLOR, &colorref, 4);
        win32::DwmSetWindowAttribute(hwnd, win32::DWMWA_BORDER_COLOR, &colorref, 4);
        win32::DwmSetWindowAttribute(hwnd, win32::DWMWA_USE_IMMERSIVE_DARK_MODE, &dark, 4);
    }
    apply_bg(hwnd, r, g, b);
}

/// Repaint the window-class background brush with the theme color; covers
/// the few-pixel strip above the webview that would otherwise show the
/// default brush.
fn apply_bg(hwnd: isize, r: u8, g: u8, b: u8) {
    let colorref = ((b as u32) << 16) | ((g as u32) << 8) | (r as u32);
    #[allow(unsafe_code)]
    unsafe {
        let new_brush = win32::CreateSolidBrush(colorref);
        let old = CURRENT_BRUSH.swap(new_brush, Ordering::SeqCst);
        win32::SetClassLongPtrW(hwnd, win32::GCLP_HBRBACKGROUND, new_brush);
        if old != 0 {
            win32::DeleteObject(old);
        }
    }
}

/// Edge hit-testing for the borderless window: the WebView2 child covers
/// the whole client area, so the parent never sees WM_NCHITTEST over it.
/// Subclassing the child lets edge zones report resize hit codes; those
/// are forwarded to the parent, whose DefWindowProc runs the sizing loop.
static CHILD_ORIG_WNDPROC: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

const WM_NCHITTEST: u32 = 0x0084;
const WM_NCLBUTTONDOWN: u32 = 0x00A1;
const HTCAPTION: isize = 2;
const HTLEFT: isize = 10;
const HTRIGHT: isize = 11;
const HTTOP: isize = 12;
const HTTOPLEFT: isize = 13;
const HTTOPRIGHT: isize = 14;
const HTBOTTOM: isize = 15;
const HTBOTTOMLEFT: isize = 16;
const HTBOTTOMRIGHT: isize = 17;
const RESIZE_EDGE: i32 = 8;

fn edge_hit(hwnd: isize, lp: isize) -> isize {
    let x = (lp & 0xFFFF) as i16 as i32;
    let y = ((lp >> 16) & 0xFFFF) as i16 as i32;
    let mut wr;
    #[allow(unsafe_code)]
    unsafe {
        wr = std::mem::zeroed::<win32::RECT>();
        win32::GetWindowRect(hwnd, &mut wr);
    }
    let left = x - wr.L < RESIZE_EDGE;
    let right = wr.R - x < RESIZE_EDGE;
    let top = y - wr.T < RESIZE_EDGE;
    let bottom = wr.B - y < RESIZE_EDGE;
    if top && left {
        HTTOPLEFT
    } else if top && right {
        HTTOPRIGHT
    } else if bottom && left {
        HTBOTTOMLEFT
    } else if bottom && right {
        HTBOTTOMRIGHT
    } else if top {
        HTTOP
    } else if bottom {
        HTBOTTOM
    } else if left {
        HTLEFT
    } else if right {
        HTRIGHT
    } else {
        0
    }
}

extern "system" fn child_wndproc(hwnd: isize, msg: u32, wp: isize, lp: isize) -> isize {
    if msg == WM_NCHITTEST {
        let code = edge_hit(hwnd, lp);
        if code != 0 {
            return code;
        }
        // The bar strip belongs to the parent: report it transparent so the
        // hit-test falls through to the top-level window, whose subclass
        // answers HTCAPTION and lets DWM run the native move loop.
        if in_bar_strip(hwnd, lp) {
            return HTTRANSPARENT;
        }
    } else if msg == WM_NCLBUTTONDOWN && (HTLEFT..=HTBOTTOMRIGHT).contains(&wp) {
        let parent = MAIN_HWND.load(Ordering::SeqCst);
        if parent != 0 {
            #[allow(unsafe_code)]
            unsafe {
                win32::SendMessageW(parent, WM_NCLBUTTONDOWN, wp, lp);
            }
            return 0;
        }
    }
    #[allow(unsafe_code)]
    let orig = CHILD_ORIG_WNDPROC.load(Ordering::SeqCst);
    if orig == 0 {
        return 0;
    }
    #[allow(unsafe_code)]
    unsafe {
        let f: unsafe extern "system" fn(isize, u32, isize, isize) -> isize =
            std::mem::transmute(orig);
        f(hwnd, msg, wp, lp)
    }
}

/// Stretch the WebView2 child over the whole window rect: the DWM inset
/// between window rect and client rect is part of the window surface and
/// shows whatever is behind the window, so the content must cover it. The
/// per-side border widths are measured, not guessed.
fn position_child(hwnd: isize) {
    #[allow(unsafe_code)]
    unsafe {
        let child = win32::GetWindow(hwnd, win32::GW_CHILD);
        if child == 0 {
            return;
        }
        let mut wr = std::mem::zeroed::<win32::RECT>();
        let mut cr = std::mem::zeroed::<win32::RECT>();
        win32::GetWindowRect(hwnd, &mut wr);
        win32::GetClientRect(hwnd, &mut cr);
        let mut origin = std::mem::zeroed::<win32::POINT>();
        win32::ClientToScreen(hwnd, &mut origin);
        let left = origin.x - wr.L;
        let top = origin.y - wr.T;
        let right = wr.R - (origin.x + cr.R);
        let bottom = wr.B - (origin.y + cr.B);
        win32::SetWindowPos(
            child,
            0,
            -left,
            -top,
            (cr.R - cr.L) + left + right,
            (cr.B - cr.T) + top + bottom,
            win32::SWP_NOZORDER | win32::SWP_NOACTIVATE,
        );
    }
}

/// Subclass the WebView2 child once it exists so edge zones resize the
/// borderless window.
/// Rects of the interactive controls inside the bar, reported by the page in
/// physical pixels; clicks on them must stay with the page (HTCLIENT).
static BAR_CONTROLS: std::sync::Mutex<Vec<(i32, i32, i32, i32)>> =
    std::sync::Mutex::new(Vec::new());

/// Height of the bar in physical pixels, reported by the page together with
/// the control rects.
static BAR_HEIGHT: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);

fn in_bar_strip(hwnd: isize, lp: isize) -> bool {
    let h = BAR_HEIGHT.load(Ordering::SeqCst);
    if h <= 0 {
        return false;
    }
    let x = (lp & 0xFFFF) as i16 as i32;
    let y = ((lp >> 16) & 0xFFFF) as i16 as i32;
    let mut wr = std::mem::zeroed::<win32::RECT>();
    #[allow(unsafe_code)]
    unsafe {
        win32::GetWindowRect(hwnd, &mut wr);
    }
    if y - wr.T >= h {
        return false;
    }
    let rel_x = x - wr.L;
    let controls = BAR_CONTROLS.lock().unwrap();
    !controls.iter().any(|(l, t, r, b)| rel_x >= *l && rel_x < *r && y - wr.T >= *t && y - wr.T < *b)
}

fn install_child_subclass(hwnd: isize) {
    CHILD_HWND.store(hwnd, Ordering::SeqCst);
    position_child(hwnd);
    #[allow(unsafe_code)]
    unsafe {
        let child = win32::GetWindow(hwnd, win32::GW_CHILD);
        if child == 0 {
            return;
        }
        let orig = win32::GetWindowLongPtrW(child, win32::GWLP_WNDPROC);
        CHILD_ORIG_WNDPROC.store(orig, Ordering::SeqCst);
        win32::SetWindowLongPtrW(
            child,
            win32::GWLP_WNDPROC,
            child_wndproc as *const () as isize,
        );
    }
}

/// Parent window procedure: the bar strip is caption territory, so a press
/// there starts Windows' modal move loop and the composited surface travels
/// with the frame (no tearing, system-vsync drag cadence).
extern "system" fn parent_wndproc(hwnd: isize, msg: u32, wp: isize, lp: isize) -> isize {
    if msg == WM_NCHITTEST {
        let h = BAR_HEIGHT.load(Ordering::SeqCst);
        if h > 0 {
            let y = ((lp >> 16) & 0xFFFF) as i16 as i32;
            let mut wr = std::mem::zeroed::<win32::RECT>();
            #[allow(unsafe_code)]
            unsafe {
                win32::GetWindowRect(hwnd, &mut wr);
            }
            if y - wr.T < h {
                return HTCAPTION;
            }
        }
    }
    #[allow(unsafe_code)]
    let orig = PARENT_ORIG_WNDPROC.load(Ordering::SeqCst);
    if orig == 0 {
        return win32::DefWindowProcW(hwnd, msg, wp, lp);
    }
    #[allow(unsafe_code)]
    unsafe {
        let f: unsafe extern "system" fn(isize, u32, isize, isize) -> isize =
            std::mem::transmute(orig);
        f(hwnd, msg, wp, lp)
    }
}

static PARENT_ORIG_WNDPROC: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

fn show_main() {
    #[allow(unsafe_code)]
    unsafe {
        let h = MAIN_HWND.load(Ordering::SeqCst);
        if h != 0 {
            if win32::IsIconic(h) != 0 {
                win32::ShowWindow(h, win32::SW_RESTORE);
            } else {
                win32::ShowWindow(h, win32::SW_SHOW);
            }
            win32::SetForegroundWindow(h);
        }
    }
}

fn quit_app() {
    #[allow(unsafe_code)]
    unsafe {
        if let Some(nid_usize) = {
            let v = TRAY_NID.load(Ordering::SeqCst);
            if v == 0 { None } else { Some(v as *const win32::NOTIFYICONDATAW) }
        } {
            win32::Shell_NotifyIconW(win32::NIM_DELETE, nid_usize);
        }
        let h = MAIN_HWND.load(Ordering::SeqCst);
        if h != 0 {
            win32::PostMessageW(h, win32::WM_CLOSE, 0, 0);
        }
    }
}

extern "system" fn tray_wndproc(hwnd: isize, msg: u32, wp: isize, lp: isize) -> isize {
    if msg == win32::WM_APP_TRAY {
        match lp as u32 {
            win32::TRAY_LBUTTONDBLCLK => show_main(),
            win32::TRAY_RBUTTONUP => {
                #[allow(unsafe_code)]
                unsafe {
                    let mut pt = win32::POINT { x: 0, y: 0 };
                    win32::GetCursorPos(&mut pt);
                    let menu = win32::CreatePopupMenu();
                    let t_open = wide("Open Pi Web");
                    let t_quit = wide("Quit Pi Web");
                    win32::AppendMenuW(menu, win32::MF_STRING, win32::ID_OPEN, t_open.as_ptr());
                    win32::AppendMenuW(menu, win32::MF_STRING, win32::ID_QUIT, t_quit.as_ptr());
                    win32::SetForegroundWindow(hwnd);
                    let sel = win32::TrackPopupMenu(menu, 0, pt.x, pt.y, 0, hwnd, std::ptr::null());
                    win32::DestroyMenu(menu);
                    match sel as isize {
                        win32::ID_OPEN => show_main(),
                        win32::ID_QUIT => quit_app(),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
        return 0;
    }
    #[allow(unsafe_code)]
    unsafe {
        win32::DefWindowProcW(hwnd, msg, wp, lp)
    }
}

/// Hidden message-only window + tray icon (Strata-style: the close button
/// parks the app in the tray; the icon menu opens or quits it).
fn init_tray(tao_hwnd: isize) {
    MAIN_HWND.store(tao_hwnd, Ordering::SeqCst);
    #[allow(unsafe_code, function_casts_as_integer)]
    unsafe {
        let hinst = win32::GetModuleHandleW(std::ptr::null());
        let class_name = wide("PiWebTrayClass");
        let cls = win32::WNDCLASSW {
            style: 0,
            lpfnWndProc: tray_wndproc as isize,
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: 0,
            hCursor: 0,
            hbrBackground: 0,
            lpszMenuName: std::ptr::null(),
            lpszClassName: class_name.as_ptr(),
        };
        win32::RegisterClassW(&cls);
        let msgwin = win32::CreateWindowExW(
            0,
            class_name.as_ptr(),
            std::ptr::null(),
            0,
            0,
            0,
            0,
            0,
            win32::HWND_MESSAGE,
            0,
            hinst,
            0,
        );
        if msgwin == 0 {
            return;
        }
        let icon = win32::LoadImageW(
            hinst,
            (win32::ICON_RES_ID) as *const u16,
            win32::IMAGE_ICON,
            0,
            0,
            win32::LR_SHARED,
        );
        let tip = wide("Pi Web");
        let mut nid = win32::NOTIFYICONDATAW {
            cb_size: std::mem::size_of::<win32::NOTIFYICONDATAW>() as u32,
            hwnd: msgwin,
            u_id: 1,
            u_flags: win32::NIF_MESSAGE | win32::NIF_ICON | win32::NIF_TIP,
            u_callback_message: win32::WM_APP_TRAY,
            h_icon: icon,
            sz_tip: [0; 128],
            dw_state: 0,
            dw_state_mask: 0,
            sz_info: [0; 256],
            u_timeout_or_version: 0,
            sz_info_title: [0; 64],
            dw_info_flags: 0,
            guid_item: [0; 4],
            h_balloon_icon: 0,
        };
        for (i, ch) in tip.iter().enumerate().take(128) {
            nid.sz_tip[i] = *ch;
        }
        let nid_ptr: *const win32::NOTIFYICONDATAW = Box::leak(Box::new(nid));
        let added = win32::Shell_NotifyIconW(win32::NIM_ADD, nid_ptr);
        TRAY_NID.store(nid_ptr as usize, Ordering::SeqCst);
        TRAY_OK.store(added, Ordering::SeqCst);
    }
}

/// State shared between the poller threads and the `piw://` protocol handler.
#[derive(Default, Clone)]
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
        cmd.creation_flags(win32::CREATE_NO_WINDOW);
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
/// the live decode speed. Keeps `state` fresh for the `piw://` handler.
fn poll_loop(state: Shared) {
    let cfg = basalt_config();
    loop {
        {
            let mut s = state.lock().unwrap();
            if let Some(dir) = cfg.parent() {
                if let Ok(rd) = std::fs::read_dir(dir) {
                    let mut packs: Vec<String> = rd
                        .flatten()
                        .filter_map(|e| e.file_name().to_str().map(str::to_string))
                        .filter(|n| n.ends_with(".basalt"))
                        .map(|n| n.trim_end_matches(".basalt").to_string())
                        .collect();
                    packs.sort();
                    s.packs = packs;
                }
            }
            if let Ok(text) = std::fs::read_to_string(&cfg) {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) {
                    s.cfg_pack = v["models"][0]["model"]
                        .as_str()
                        .map(|m| m.trim_end_matches(".basalt").to_string());
                }
            }
            match http_get(BASALT_PORT, "/health") {
                Some(body) => {
                    s.running = true;
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&body) {
                        s.loaded = v["loaded"].as_bool().unwrap_or(false);
                        s.loading = v["loading"].as_bool().unwrap_or(false);
                    }
                }
                None => {
                    s.running = false;
                    s.loaded = false;
                    s.loading = false;
                }
            }
            if let Some(body) = http_get(BASALT_PORT, "/metrics") {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&body) {
                    if let Some(m) = v["engine"]["model"].as_str() {
                        s.model = m.to_string();
                    }
                    s.generating = v["live"]["state"].as_str().unwrap_or("idle") != "idle";
                    if let Some(t) = v["live"]["tok_s"].as_f64() {
                        s.speed = Some(t);
                    } else if let Some(arr) = v["requests"].as_array() {
                        s.speed = arr.first().and_then(|r| r["decode_tok_s"].as_f64());
                    }
                }
            }
        }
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
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(win32::CREATE_NO_WINDOW);
    }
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
    let exe = home.join("bin").join("basalt.exe");
    let cfg = basalt_config();
    let py = home.join(r".venv\Scripts\python.exe");
    let mut cmd = Command::new(exe);
    cmd.args([
        "serve",
        "--config",
        cfg.to_str().unwrap_or_default(),
        "--python",
        py.to_str().unwrap_or_default(),
    ]);
    cmd.current_dir(&home);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(win32::CREATE_NO_WINDOW);
    }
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
    let _ = edit_config_model(&pack);
    let _ = launch_basalt();
    switching.store(false, Ordering::SeqCst);
}

/// Injected title bar: theme-blended strip with the window controls, the
/// basalt model picker (packs from disk, running model + decode speed) and
/// a confirm step before restarting basalt. State arrives by polling the
/// `piw://` custom protocol; actions leave through wry IPC.
const BAR_SCRIPT: &str = r##"
(() => {
  // Bar height in physical pixels: divide by the page scale so the bar
  // stays 38 device-independent pixels tall on scaled displays.
  const H = Math.round(38 / (window.devicePixelRatio || 1));
  const LOGO = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAADAAAAAwCAYAAABXAvmHAAAFfUlEQVR4nO1ZzW8bRRT/vdnZdeLETtLSQwE1ICFUhfbSHqAXQsSdA9KaUw/9A0DiUIkDwtkDEuJAqYqEypELUrYnBEJ8VGmQeukNUF1oRUFV1YBK2zQf/ljPvMfBdhLv2nFiO2kt9SeNZrWz82bevJnfe28WeIJHC4q/EIAwN6eAcI+m4ANXrwoFAe/RgI8X1i0gAiKC/Pz2qQOTT429ogyYhBMW6icMKUmlHLV4b/XWsTPnfxERIiLZiQzdeAhzvgJCuy+dOnpo38TXsLb/M46DGRgZAUc2BJDD7KwDwOxEhI6/GNVuGZXIsrBAkmekzzAqirRDVOxWgGo8+H6tXq7yCBQ5IqIAOLtZBFKvN+bRtQJhnXQyWq2ABQDt9ur3BQkLPIzsOJQCAQNBawkLjHnOEpjRi1n3EgkLPKhUJ+DsrQV62asbNNqwwJC3wixgIsIWjExgJmyLs51OH+yI+GNYV6BuAChT0UoMlNitJbspBdUwYPs1lGoVIr1McWtsWMD3gTDEuYljJp19FswW1GJgAdjxhtTkYuHMy0t/XDbKdRRs03ZzAAiTVMWOHt4/dm7Y0xlrrRD1n9k2FKjXF9OT0ZD3NIRty8FEIDqdxl/Z7I//vP/ud50GWP3w9MdQlBHb215vh4QnnrCGtEQQaR1KiACaNY6YpcxX+by+BOjXYu4/s7hIKwcPyt3bhSzR7nrzhAIGgAK1jSIEAINQhuKZIDDT+XkEwYyJfUMEyHnf3/WAaiC4fis8UeBRI3EGtg1FhHxe3cVdhXy+aSFyhQJhakru37ihADAgjBqBxQ8Wo5YVIJ+HuoqCyufbL2oQJKODrhUgpghBwAUgirc1KPm96clS6chbw3A9pVEFKDY3th48Fy6UCgJwgDAhqxO6VEAgtvLM8Xc+PUTpjBYxTSzkmSpF2pU3H97Jfh6t/olSaZSrtpa0Nsuxmkgv2WLx4mcnJk1Jq4rLrZmrDGRK+s5MsNA01o4VIIJjK2Xosf1nRzPjn6yzbcNpE0ACSWmX/iu+8ODVH749ev2bj+7D9wlh2OTa/akpHRYK9rcvT/gnDo1cN2VjACcZOwmJo4mu345eB3B5bs53crnQdqVATaBAaVeDvNb9RaBcD8xGjz8/GQFgXLiQ+Gxu9iVLuYLdn9HV4bTjGWbXUclwQwRQLsFzKaFc1ywkYiHWSMvClsUaIWauLN9XAAgffFCrN5UvfrqpAJBlIRgRZtiqEYkXy8JcFUlrTpyRHmiUACJqWYB6TaRTwwJAMDtbqzeVFw+ONp4BAoGkpUQAUIpotSzDwEbk3KMCewoSEYylnTWg+c5wMBQgCIhwr2hH4k2DoYCAIIJs3QKb0bUjE4Gl9jlb7VKMdnbL1hY1C1BxjdPxpq5pVA+POMpp010EykuhWl47YCqp3vOBugVSGuV4UzcKsHJTqnzv3+8h9lcCKSIS5k3GIBHleGQqxZW17M1S7d1WFwCd835SRCVDI0AzC+1YAREIuS6ksnb28uk3OqaUfQHVnRlqaeJmFurBE3vZ6fl5jb+h8VybvX4JWIhla63RIXGrb6Ehz6nEm3o4xGQXZmbMdH4eC6e2M8keUD/E5cim4k0DRaOtDvFgKAAIEaFYVWlggEOJTAqrwCCGEqiFEisVjALbo1EBkaDF1WL9J9xuXHZK/bI4IZuoZoLskCSCuXYK1Po0nkTWa2Gu9enjT0Bmh0BELNCOSjpuERCUwmoJQ4mJxl8cz59PKzcz5UCUsGvJVh0LYgeirEss1pJ2UsTVyu9XgpPLdRldWaSxLPNnpseHx81hxyg2nLi5AAC4Grh2K7p2Mriy3OjXzZiPHVpq6/tzHYOTMMwx+rQKAlA453cklFwu7NuYT9Av/A+7LYHoRkxLmAAAAABJRU5ErkJggg==";
  const CSS = `
    pi-web-app { top: ${H}px !important; height: calc(100dvh - ${H}px) !important; }
    #piw-bar {
      position: fixed; top: 0; left: 0; right: 0; height: ${H}px;
      z-index: 2147483647; display: flex; align-items: center; gap: 10px;
      padding: 0 4px 0 12px; background: var(--pi-bg, #f7f1e6);
      color: var(--pi-text, #15131b); font: 13px system-ui, sans-serif;
      user-select: none; -webkit-user-select: none;
    }
    #piw-bar .piw-logo { width: 18px; height: 18px; flex: none; display: block; }
    #piw-bar .piw-spacer { flex: 1; }
    #piw-ctl {
      display: flex; align-items: center; gap: 7px; height: 28px; padding: 0 10px;
      border: none; border-radius: 6px; cursor: pointer;
      background: transparent; color: inherit; font: inherit; white-space: nowrap;
    }
    #piw-ctl:hover { background: color-mix(in srgb, var(--pi-text) 8%, transparent); }
    #piw-ctl.piw-muted { opacity: .55; }
    #piw-pop {
      position: fixed; top: ${H + 6}px; left: 12px; min-width: 240px;
      z-index: 2147483647; background: var(--pi-surface, #fff);
      border: none; border-radius: 10px; padding: 6px;
      display: none; box-shadow: 0 12px 32px rgba(0,0,0,.18); color: var(--pi-text, #111);
      font: 13.5px system-ui, sans-serif;
    }
    #piw-pop.open { display: block; }
    .piw-item {
      padding: 9px 14px; border-radius: 7px; cursor: pointer;
      display: flex; gap: 8px; align-items: center; font: inherit;
    }
    .piw-item:hover { background: color-mix(in srgb, var(--pi-text) 6%, transparent); }
    .piw-item.cur { background: color-mix(in srgb, var(--pi-text) 6%, transparent); }
    #piw-confirm { display: none; align-items: center; gap: 8px; white-space: nowrap; font-size: 13px; }
    #piw-confirm.show { display: flex; }
    #piw-confirm button {
      font: inherit; border: none; border-radius: 6px;
      background: transparent; color: inherit; padding: 3px 10px; cursor: pointer;
    }
    #piw-confirm button:hover { background: color-mix(in srgb, var(--pi-text) 8%, transparent); }
    #piw-confirm button.piw-yes { color: var(--pi-accent, #7c3cff); font-weight: 500; }
    .piw-wbtn {
      width: 40px; height: ${H}px; border: none; background: transparent;
      color: inherit; cursor: pointer; display: flex; align-items: center;
      justify-content: center; padding: 0; flex: none; opacity: .8;
    }
    .piw-wbtn:hover { background: color-mix(in srgb, var(--pi-text) 10%, transparent); opacity: 1; }
    .piw-wbtn.piw-close:hover { background: #c42b1c; color: #fff; }
    .piw-wbtn svg { width: 10px; height: 10px; stroke: currentColor; stroke-width: 1; fill: none; }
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
  let packsKey = "";

  const send = (m) => {
    if (window.ipc && window.ipc.postMessage) window.ipc.postMessage(m);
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
    const pop = document.createElement("div");
    pop.id = "piw-pop";
    document.body.appendChild(bar);
    document.body.appendChild(pop);

    const $ = (id) => document.getElementById(id);

    function render() {
      if (!state) return;
      const label = $("piw-label");
      const ctl = $("piw-ctl");
      ctl.classList.remove("piw-muted");
      if (!state.running) {
        label.textContent = "basalt · остановлен";
        ctl.classList.add("piw-muted");
      } else if (state.loading) {
        label.textContent = "загрузка модели…";
      } else if (!state.loaded) {
        label.textContent = "basalt · не загружен";
        ctl.classList.add("piw-muted");
      } else {
        const name = state.model || "?";
        label.textContent = name + " · " + fmtSpeed(state.speed) + " tok/s";
      }
      sendThemeCaption();
      const key = state.packs.join("|") + "#" + (state.cfg_pack || "");
      if (key !== packsKey) {
        packsKey = key;
        pop.innerHTML = "";
        for (const p of state.packs) {
          const it = document.createElement("div");
          it.className = "piw-item";
          it.textContent = p;
          it.onclick = () => choose(p);
          pop.appendChild(it);
        }
        if (!state.packs.length) {
          const it = document.createElement("div");
          it.className = "piw-item";
          it.style.opacity = ".6";
          it.textContent = "нет .basalt моделей";
          pop.appendChild(it);
        }
      }
      for (const it of pop.children) {
        it.classList.toggle("cur", it.textContent === state.cfg_pack);
      }
    }

    // Report the theme background to the host: it paints the frameless
    // window's top strip and DWM caption color with it so no contrasting
    // band shows above the bar.
    let lastCaption = "";
    function sendThemeCaption() {
      let bg = "";
      try {
        bg = getComputedStyle(document.documentElement).getPropertyValue("--pi-bg").trim();
        if (!bg) bg = getComputedStyle(document.body).getPropertyValue("--pi-bg").trim();
      } catch (e) {}
      const m = bg.match(/^#([0-9a-f]{6}|[0-9a-f]{3})$/i);
      if (!m) return;
      const hex = m[1].length === 3 ? m[1].split("").map((c) => c + c).join("") : m[1];
      const rgb =
        parseInt(hex.slice(0, 2), 16) + "," +
        parseInt(hex.slice(2, 4), 16) + "," +
        parseInt(hex.slice(4, 6), 16);
      if (rgb !== lastCaption) {
        lastCaption = rgb;
        send("caption:" + rgb);
      }
    }

    function choose(pack) {
      pop.classList.remove("open");
      if (!state) return;
      if (state.running) {
        pendingPack = pack;
        $("piw-cname").textContent = pack;
        $("piw-confirm").classList.add("show");
      } else {
        send("switch:" + pack);
      }
    }

    $("piw-yes").onclick = () => {
      $("piw-confirm").classList.remove("show");
      if (pendingPack) send("switch:" + pendingPack);
      pendingPack = null;
    };
    $("piw-no").onclick = () => {
      $("piw-confirm").classList.remove("show");
      pendingPack = null;
    };
    $("piw-ctl").onclick = (e) => {
      e.stopPropagation();
      pop.classList.toggle("open");
    };
    document.addEventListener("click", (e) => {
      if (!pop.contains(e.target)) pop.classList.remove("open");
    });
    $("piw-min").onclick = () => send("min");
    $("piw-max").onclick = () => send("max");
    $("piw-close").onclick = () => send("hide");

    // Drag: the page reports press/release; a native loop follows the cursor.
    document.addEventListener("mousedown", (e) => {
      send("md:" + (e.target.id || e.target.className || e.target.tagName));
    }, true);
    bar.addEventListener("mousedown", (e) => {
      if (e.button !== 0) return;
      if (e.target.closest("#piw-ctl, .piw-wbtn, #piw-confirm")) return;
      send("dragstart");
      e.preventDefault();
    });
    document.addEventListener("pointerup", () => send("dragend"));
    document.addEventListener("pointercancel", () => send("dragend"));

    async function poll() {
      try {
        // WebView2 custom-scheme workaround: the host registers the filter as
        // `http://piw.*`, so the page must fetch the http form; wry reverts
        // the prefix before calling the native handler.
        const r = await fetch("http://piw.localhost/state");
        state = await r.json();
        render();
      } catch (e) {
        /* host not ready yet */
      }
    }
    poll();
    sendThemeCaption();
    setInterval(poll, 1000);
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", boot);
  } else {
    boot();
  }
})();
"##;

#[allow(unsafe_code)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let url = resolve_url();

    let event_loop = EventLoop::new();
    let window = WindowBuilder::new()
        .with_decorations(false)
        .with_title("Pi Web")
        .with_inner_size(LogicalSize::new(1280.0, 800.0))
        .with_min_inner_size(LogicalSize::new(640.0, 480.0))
        .build(&event_loop)?;

    let hwnd_raw: isize = window
        .window_handle()
        .ok()
        .and_then(|h| match h.as_raw() {
            RawWindowHandle::Win32(w) => Some(w.hwnd.get() as isize),
            _ => None,
        })
        .unwrap_or(0);

    // tao leaves WS_THICKFRAME in the creation style even for undecorated
    // windows; the caption bit is stripped here. The frame stays: its shadow
    // and Win11 rounding are native, and the transparent DWM inset it adds
    // is part of the window surface, so the webview child is stretched over
    // the whole window rect in position_child().
    #[allow(unsafe_code)]
    unsafe {
        let style = win32::GetWindowLongPtrW(hwnd_raw, win32::GWL_STYLE) as usize;
        win32::SetWindowLongPtrW(
            hwnd_raw,
            win32::GWL_STYLE,
            (style & !win32::WS_CAPTION) as isize,
        );
        win32::SetWindowPos(
            hwnd_raw,
            0,
            0,
            0,
            0,
            0,
            win32::SWP_NOMOVE
                | win32::SWP_NOSIZE
                | win32::SWP_NOZORDER
                | win32::SWP_NOACTIVATE
                | win32::SWP_FRAMECHANGED,
        );
    }

    // Win11 rounding for the borderless window.
    {
        let round: u32 = 2; // DWMWCP_ROUND
        #[allow(unsafe_code)]
        unsafe {
            win32::DwmSetWindowAttribute(hwnd_raw, win32::DWMWA_WINDOW_CORNER_PREFERENCE, &round, 4);
        }
    }

    // Tray icon: the close button parks the window here.
    init_tray(hwnd_raw);

    // Theme-colored top strip until the page reports the real theme.
    apply_caption(hwnd_raw, 247, 241, 230);

    let data_dir = user_data_dir();
    std::fs::create_dir_all(&data_dir)?;
    let mut web_context = wry::WebContext::new(Some(data_dir));

    // Bring the pi-web backend up off the UI thread; the window is visible
    // already.
    let ready = Arc::new(AtomicBool::new(false));
    {
        let ready = Arc::clone(&ready);
        let url_bg = url.clone();
        std::thread::spawn(move || {
            ensure_backend(&url_bg);
            ready.store(true, Ordering::SeqCst);
        });
    }

    // Bar state: poller keeps it fresh, the `piw://` handler serves it to
    // the page.
    let state: Shared = Arc::new(Mutex::new(BarState::default()));
    {
        let s = Arc::clone(&state);
        std::thread::spawn(move || poll_loop(s));
    }
    let switching = Arc::new(AtomicBool::new(false));

    let mut webview: Option<wry::WebView> = None;
    event_loop.run(move |event, _, control_flow| {
        match event {
            Event::WindowEvent {
                window_id,
                event: WindowEvent::CloseRequested,
                ..
            } if window_id == window.id() => *control_flow = ControlFlow::Exit,
            Event::WindowEvent {
                window_id,
                event: WindowEvent::Resized(_),
                ..
            } if window_id == window.id() => {
                position_child(hwnd_raw);
            }
            _ => {}
        }

        if webview.is_some() {
            *control_flow = ControlFlow::Wait;
            return;
        }
        if ready.load(Ordering::SeqCst) {
            let state_proto = Arc::clone(&state);
            let switching_cmd = Arc::clone(&switching);
            match wry::WebViewBuilder::new_with_web_context(&mut web_context)
                .with_url(&url)
                .with_initialization_script(BAR_SCRIPT)
                .with_custom_protocol("piw".to_string(), move |_id, _req| {
                    let s = state_proto.lock().unwrap();
                    let json = serde_json::json!({
                        "packs": s.packs,
                        "cfg_pack": s.cfg_pack,
                        "model": s.model,
                        "loaded": s.loaded,
                        "loading": s.loading,
                        "running": s.running,
                        "generating": s.generating,
                        "speed": s.speed,
                    });
                    let body = serde_json::to_vec(&json).unwrap_or_else(|_| b"{}".to_vec());
                    Response::builder()
                        .status(StatusCode::OK)
                        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
                        .header(header::CONTENT_TYPE, "application/json")
                        .body(Cow::Owned(body))
                        .expect("valid state response")
                })
                .with_ipc_handler(move |req| {
                    let body = req.body();
                    {
                        use std::io::Write;
                        if let Ok(mut f) = std::fs::OpenOptions::new()
                            .create(true)
                            .append(true)
                            .open(r"C:\Users\Dreamo\AppData\Local\Temp\piw-ipc.log")
                        {
                            let _ = writeln!(f, "{body}");
                        }
                    }
                    if body == "dragstart" {
                        // Let Windows' modal move loop take over: DWM then
                        // moves the frame and the WebView2 surface as one
                        // unit, so the surface can never tear behind the
                        // frame. tao swallows this message on the top-level
                        // window, so it is posted to the webview child, whose
                        // default proc honours it.
                        let h = CHILD_HWND.load(Ordering::SeqCst);
                        if h != 0 {
                            #[allow(unsafe_code)]
                            unsafe {
                                win32::PostMessageW(h as isize, WM_NCLBUTTONDOWN, HTCAPTION, 0);
                            }
                        }
                    } else if body == "dragend" {
                        // The modal move loop ends by itself on mouse-up.
                    } else if body == "min" {
                        unsafe {
                            win32::ShowWindow(hwnd_raw, win32::SW_MINIMIZE);
                        };
                    } else if body == "max" {
                        let zoomed = unsafe { win32::IsZoomed(hwnd_raw) };
                        unsafe {
                            win32::ShowWindow(
                                hwnd_raw,
                                if zoomed != 0 {
                                    win32::SW_RESTORE
                                } else {
                                    win32::SW_MAXIMIZE
                                },
                            );
                        };
                    } else if body == "hide" {
                        // Park in the tray; fall back to exiting when the
                        // icon never registered (otherwise the window would
                        // be unreachable).
                        if TRAY_OK.load(Ordering::SeqCst) {
                            unsafe {
                                win32::ShowWindow(hwnd_raw, win32::SW_HIDE);
                            };
                        } else {
                            unsafe {
                                win32::PostMessageW(hwnd_raw, win32::WM_CLOSE, 0, 0);
                            };
                        }
                    } else if let Some(rest) = body.strip_prefix("caption:") {
                        let mut it = rest.split(',').map(|s| s.trim().parse::<u8>().ok());
                        if let (Some(Some(r)), Some(Some(g)), Some(Some(b))) =
                            (it.next(), it.next(), it.next())
                        {
                            apply_caption(hwnd_raw, r, g, b);
                        }
                    } else if let Some(pack) = body.strip_prefix("switch:") {
                        let pack = pack.to_string();
                        let sw = Arc::clone(&switching_cmd);
                        std::thread::spawn(move || switch_model_thread(pack, sw));
                    }
                })
                .build(&window)
            {
                Ok(wv) => {
                    install_child_subclass(hwnd_raw);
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
