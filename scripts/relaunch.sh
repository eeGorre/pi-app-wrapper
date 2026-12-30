#!/usr/bin/env bash
# Deploy the built harness to a local Windows folder and relaunch it.
# Task Manager (and Explorer) resolve exe icons reliably only from local
# paths; launching from \\wsl.localhost UNC shows a generic icon.
set -eu
REL="target/x86_64-pc-windows-gnu/release"
DEST="/mnt/c/Users/Dreamo/AppData/Local/Pi Harness"
mkdir -p "$DEST"
# Windows locks a running exe: stop first, then replace.
/mnt/c/Windows/System32/WindowsPowerShell/v1.0/powershell.exe -NoProfile -Command \
  'Get-Process "PiHarness","Pi Harness","pi-web-app","pi-harness" -ErrorAction SilentlyContinue | Stop-Process -Force' || true
sleep 1
# Deploy under a space-free name: the Windows icon cache keys on the full
# path, so overwriting the same file keeps stale icons; a new path misses.
# The displayed name comes from the version resource (FileDescription),
# not from the file name.
for _ in $(seq 1 20); do
  /mnt/c/Windows/System32/WindowsPowerShell/v1.0/powershell.exe -NoProfile -Command \
    'if (Get-Process "PiHarness","Pi Harness","pi-web-app","pi-harness" -ErrorAction SilentlyContinue) { exit 1 } else { exit 0 }' && break
  sleep 0.5
done
for _ in $(seq 1 30); do
  cp "$REL/pi-harness.exe" "$DEST/PiHarness.exe" && break
  sleep 0.5
done
cp "$REL/WebView2Loader.dll" "$DEST/WebView2Loader.dll"
# Seed the user-editable config once; existing files are never touched.
if [ ! -f "$DEST/PiHarness.config.json" ]; then
  cat > "$DEST/PiHarness.config.json" <<'JSON'
{
  "basalt_exe": "D:\\AI\\basalt\\bin\\basalt.exe",
  "basalt_config": "D:\\AI\\basalt\\models\\qwen4-35b.json",
  "basalt_port": 8080,
  "state_port": 8505,
  "ui_url": "http://127.0.0.1:8504"
}
JSON
fi
# GPU experiment: force the full hardware path inside WebView2 so the wrapper
# streams as smoothly as the standalone browser (closes the FPS gap). The
# WebView2 loader reads these args at environment creation. Remove the export
# once the real cause of the freeze/FPS gap is confirmed.
export WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS="--ignore-gpu-blocklist --enable-gpu-rasterization --use-angle=vulkan"
cd "$DEST" && setsid nohup "./PiHarness.exe" >/dev/null 2>&1 </dev/null &
sleep 6
echo "relaunched from local path"
