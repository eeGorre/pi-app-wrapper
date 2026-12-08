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
- The window is **frameless**: the native caption is stripped at runtime
  (keeping `WS_THICKFRAME`, so DWM shadow, border-resize and Win11 rounding
  stay native) and replaced by an HTML title bar injected into the page.
  The bar blends with the active pi-web theme (`--pi-bg` / `--pi-text`),
  carries the window controls (minimize / maximize, and close which parks
  the app in the system tray — the tray icon menu opens or quits it) and is
  draggable (native cursor-follow loop while the bar is pressed).
- The bar hosts a **basalt control**: a model picker over the `.basalt`
  packs in the models directory, plus the running model name and live
  decode speed. State is polled natively from basalt's `/health` and
  `/metrics` and served to the page through a custom protocol; the page
  must fetch the WebView2 workaround form `http://piw.localhost/state`
  (wry registers the filter as `http://piw.*`, not `piw://*`).
- Picking a model asks for confirmation, then kills the running engine
  (`taskkill /IM basalt.exe /F /T`), rewrites `models[0].model` in the
  serve config (timestamped `.bak-panel-*` backup) and relaunches
  `basalt.exe serve --config … --python …` as a Windows process.
  Paths override with `PIW_BASALT_HOME` / `PIW_BASALT_CONFIG`.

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
