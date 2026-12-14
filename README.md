# Pi Harness

The goal of this shell is to bring the Antigravity workflow to local models:
the same clean, functional desktop interface, the pi harness perks (sessions,
subagents, tools), and an inference engine (**basalt**) that starts invisibly
in the background instead of in a terminal window.

Concretely: a frameless WebView2 window renders the **pi-web** UI served from
WSL; an injected status bar shows the engine state, drives it (Restart /
Stop) and switches between two tabs (chat / engine stats); closing the
window parks the app in the tray. The shell
is a wrapper, not a host: the pi stack runs independently inside WSL, and the
basalt engine runs as a plain Windows process — closing or quitting the
harness never stops either of them.

## What it is made of

- **[pi-web](https://github.com/jmfederico/pi-web)** UI (`@jmfederico/pi-web`)
  served from WSL at `ui_url` (default `http://127.0.0.1:8504`). WSL2 mirrored
  networking makes the WSL loopback reachable from Windows.
- **[pi](https://github.com/earendil-works/pi)** agent runtime — sessions,
  subagents and tools; the pi harness perks come from it. The pi-web UI above
  is its surface, and the WSL session daemon runs it in the background.
- **[basalt](https://github.com/jesdga95/basalt)** engine: a Windows console
  process that serves the model on `basalt_port` (default `8080`). It is
  launched headless — no console window, no terminal tab — with stdout/stderr
  appended to `<basalt home>/logs/basalt-harness.log`.
- **This shell** ([Tauri](https://tauri.app) 2): the frameless window, the
  status bar, the tray, the engine lifecycle and a small local HTTP surface on
  `state_port` (default `8505`) that the injected bar script talks to.

## The status bar

An HTML bar is injected into the pi-web page at startup. It blends with the
active pi-web theme and carries:

- the **model name** and the **live decode speed**. The speed mirrors the
  basalt stats page exactly: the live 2 s window while generating, otherwise
  the newest finished request's decode rate. The model name is pulled from the
  basalt serve config (`models[0].alias`) and overridden by the engine's
  `/metrics` while it runs.
- an **engine menu** opened by clicking the model pill (Restart / Stop).
  Restart kills and relaunches the engine with the current pack; Stop kills
  it without relaunching.
- two **tabs** at the left edge of the bar: the pi logo shows the pi-web
  page, the pulse icon shows the basalt stats page embedded in the window
  (an iframe over the page; it reloads whenever the engine comes up).
- the **window controls** (minimize / maximize / close). Close parks the app
  in the tray; the tray icon exists only in that state. The bar background
  drags the window natively.

## Engine lifecycle

- At harness start the pi-web services are (re)started in WSL with
  `systemctl --user start pi-web pi-web-sessiond` — a no-op on active units,
  so repeated launches are safe. basalt itself is only started/stopped
  through the bar menu.
- A pack switch rewrites `models[0].model` in the serve config (timestamped
  `.bak-panel-*` backup), kills the engine by image name and relaunches it.
- Kill uses `taskkill /IM <exe name> /F /T` with the name taken from the
  config, waits for the port to free, then relaunches.

## Tray

The tray icon is hidden by default and appears only while the window is hidden
via the close button. Right-click opens the menu (Open Pi Harness / Quit Pi
Harness); double-click shows the window again. Quit stops the harness only.
A single-instance plugin makes a second launch focus the running window.

## Configuration

`PiHarness.config.json` next to the executable. Missing file or missing keys
fall back to the defaults below, so an empty config still boots:

```json
{
  "basalt_exe": "D:\\AI\\basalt\\bin\\basalt.exe",
  "basalt_config": "D:\\AI\\basalt\\models\\qwen4-35b.json",
  "basalt_port": 8080,
  "state_port": 8505,
  "ui_url": "http://127.0.0.1:8504"
}
```

| Field | Meaning |
| --- | --- |
| `basalt_exe` | Engine executable. Its `<home>/bin/` parent is the install root; the venv python (`<home>/.venv/Scripts/python.exe`) and the log dir (`<home>/logs/`) are derived from it. |
| `basalt_config` | Serve config whose `models[0].model` a pack switch rewrites and whose `models[0].alias` seeds the model name. |
| `basalt_port` | Port of the basalt HTTP API (`/health`, `/metrics`, `/v1`). |
| `state_port` | Port of the shell's local bar surface (`/state`, `/switch`, `/max`, `/stop`, `/hide`). |
| `ui_url` | pi-web UI URL opened in the window. |

## Build and run (from WSL)

    cargo build --release --target x86_64-pc-windows-gnu

`scripts/relaunch.sh` stops any running instance, deploys the artifact to a
local Windows folder (`C:\Users\<you>\AppData\Local\Pi Harness\`, because
Explorer and Task Manager resolve icons only reliably from local paths),
copies `WebView2Loader.dll` next to the exe, seeds the config file once and
launches it.

## Requirements

- Windows 10/11 with the WebView2 runtime (preinstalled with Edge).
- WSL2 with `@jmfederico/pi-web` installed globally and the user units
  `pi-web.service` / `pi-web-sessiond.service` enabled.
- A basalt installation laid out as `<home>/bin/basalt.exe` with a venv at
  `<home>/.venv/`.
- mingw-w64 in WSL for cross-compilation (`x86_64-w64-mingw32-windres`).