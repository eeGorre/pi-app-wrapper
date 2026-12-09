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
  'Get-Process "Pi Harness" -ErrorAction SilentlyContinue | Stop-Process -Force' || true
sleep 1
cp "$REL/Pi Harness.exe" "$DEST/Pi Harness.exe"
cp "$REL/WebView2Loader.dll" "$DEST/WebView2Loader.dll"
cd "$DEST" && setsid nohup "./Pi Harness.exe" >/dev/null 2>&1 &
sleep 6
echo "relaunched from local path"
