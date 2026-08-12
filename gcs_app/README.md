# gcs_app (Tauri + React)

Minimal desktop UI over `gcs_core`. Not polished — connect, live telemetry text, a few command buttons.

## Prerequisites (Linux / WSL)

Tauri needs WebKit/GTK. On Ubuntu/Debian:

```bash
sudo apt update
sudo apt install -y \
  libwebkit2gtk-4.1-dev build-essential curl wget file \
  libxdo-dev libssl-dev libayatana-appindicator3-dev \
  librsvg2-dev patchelf
```

See also: https://tauri.app/start/prerequisites/

## Run (with Docker SITL)

```bash
# repo root
./scripts/sitl_up.sh

cd gcs_app
npm install
npm run tauri dev
```

Connect with `tcpout:127.0.0.1:5760`.

## Design note

Blocking `Vehicle` stays in `gcs_core`. The Tauri process holds `Arc<Vehicle>` behind a mutex and a poll thread emits `telemetry` events (~4 Hz). Revisit async if that becomes a bottleneck.
