# gcs_app (Tauri + React)

Map, attitude HUD, flight commands, waypoint editor, and a light preflight checklist. Same UI in a browser (HTTP bridge) or a native Tauri window.

**Not in the UI:** parameter editor, Lua script manager, STATUSTEXT / message log. Use `gcs_cli` for those.

## Browser (demo path)

```bash
# repo root
./scripts/sitl_up.sh local    # vehicle
./scripts/ui_browser.sh
# http://localhost:1420
```

Connect with `tcpout:127.0.0.1:5760`. That port is a single client; CLI logging should use `tcpout:127.0.0.1:5762`.

## Native Tauri

Linux needs WebKit/GTK:

```bash
sudo apt update
sudo apt install -y \
  libwebkit2gtk-4.1-dev build-essential curl wget file \
  libxdo-dev libssl-dev libayatana-appindicator3-dev \
  librsvg2-dev patchelf
```

See https://tauri.app/start/prerequisites/

```bash
./scripts/tauri_dev.sh
```

Windows installer: [docs/windows-packaging.md](../docs/windows-packaging.md).

## How it talks to the vehicle

`gcs_core::Vehicle` is blocking. Tauri (and `gcs_cli serve`) hold `Arc<Vehicle>`, poll telemetry on a background thread, and take a **protocol lock** during mission / param / FTP exchanges so the poller does not steal replies.
