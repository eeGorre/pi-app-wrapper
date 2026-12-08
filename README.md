# pi-app-wrapper

Windows desktop shell for PI WEB (`@jmfederico/pi-web`): a native window
(tao + WebView2 via wry) rendering the PI WEB UI served from WSL. No browser
tabs, no address bar — the same "Windows app on top of a WSL backend"
principle as Antigravity's desktop client.

## How it works

- The window opens `http://127.0.0.1:8504` (override: first CLI argument or
  `PI_WEB_URL`).
- The backend (`pi-web-server`, `pi-web-sessiond`) runs inside WSL as systemd
  user services. WSL2 mirrored networking makes the WSL loopback reachable
  from Windows at `127.0.0.1`.
- If the port is not answering at launch, the app runs
  `wsl.exe -- bash -lc "export XDG_RUNTIME_DIR=/run/user/$(id -u); systemctl --user start pi-web pi-web-sessiond"`
  and waits up to 30 s before creating the webview. The window itself appears
  immediately (blank = "loading"). `systemctl start` on an active unit is a
  no-op, so repeated launches are safe.
- WebView2 keeps a persistent profile in `%LOCALAPPDATA%\PiWebApp\UserData`
  (cache, localStorage, cookies survive restarts).
- The native title bar is recolored via DWM to match the active pi-web theme
  (`--pi-bg`): an injected script reports the color over wry IPC, and the
  caption background plus light/dark glyphs follow it. The caption color
  needs Windows 11 22H2+; older builds keep the default bar.

## Build (from WSL)

    cargo build --release --target x86_64-pc-windows-gnu

`WebView2Loader.dll` is imported dynamically — copy it next to the exe:

    cp target/x86_64-pc-windows-gnu/release/build/webview2-com-sys-*/out/x64/WebView2Loader.dll \
       target/x86_64-pc-windows-gnu/release/

## Run

    target/x86_64-pc-windows-gnu/release/pi-web-app.exe [URL]

## Requirements

- Windows 10/11 with the WebView2 runtime (preinstalled with Edge).
- WSL2 with `@jmfederico/pi-web` installed globally and the user units
  `pi-web.service` / `pi-web-sessiond.service` enabled.
- mingw-w64 in WSL for cross-compilation (`x86_64-w64-mingw32-windres`).
