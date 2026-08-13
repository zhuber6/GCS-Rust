# gcs_app (Tauri + React)

Minimal desktop UI over `gcs_core`: connect, map + HUD, mission editor, telemetry, flight commands.

## Dev UI (browser + HTTP bridge)

Day-to-day development path: Vite in a normal browser, backend via `gcs_cli serve`.

```bash
# repo root
./scripts/sitl_up.sh          # optional
./scripts/ui_browser.sh
# open http://localhost:1420
```

Connect with `tcpout:127.0.0.1:5760`.

## Native Tauri

Needs WebKit/GTK on Linux. On Ubuntu/Debian:

```bash
sudo apt update
sudo apt install -y \
  libwebkit2gtk-4.1-dev build-essential curl wget file \
  libxdo-dev libssl-dev libayatana-appindicator3-dev \
  librsvg2-dev patchelf
```

See also: https://tauri.app/start/prerequisites/

```bash
./scripts/tauri_dev.sh
# or: cd gcs_app && npm install && npm run tauri dev
```

A Windows installable / portable binary is planned later (build on Windows or cross-compile); that is the intended desktop deploy path.

## Design note

Blocking `Vehicle` stays in `gcs_core`. The Tauri process holds `Arc<Vehicle>` behind a mutex and a poll thread emits `telemetry` events (~4 Hz). Mission/param exchanges take a protocol lock so that poller does not steal replies. Revisit async if that becomes a bottleneck. The same commands are exposed over HTTP by `gcs_cli serve` for browser mode.
