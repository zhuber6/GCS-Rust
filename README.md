# gcs_rust

Minimal single-drone ground control system: **Rust MAVLink backend** + **Tauri/React UI**.

See [PLAN.md](PLAN.md) for the full roadmap (Section 8 Lua/MAVFTP CLI is in progress).

## Prerequisites (Ubuntu / WSL)

Day-to-day loop is **Rust backend + browser UI + Docker SITL**. Native Tauri is optional.

```bash
# compilers + OpenSSL (needed to build gcs_cli)
sudo apt update
sudo apt install -y build-essential pkg-config libssl-dev curl

# Rust (stable). Restart the shell or: source "$HOME/.cargo/env"
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"
rustup component add rustfmt clippy

# Node 20+ (nvm is fine). Then UI deps:
cd gcs_app && npm install && cd ..

# Docker (SITL). Add your user to the docker group, then log out/in (or newgrp docker).
# See sitl/README.md
```

Confirm:

```bash
rustc --version    # 1.77+ is fine; 1.97 used in this repo
cargo --version
node --version     # 20+
docker --version
docker compose version
```

Native Tauri (Linux desktop binary) also needs WebKit/GTK — see `gcs_app/README.md`. Skip that for browser-mode development.

## Status

- Backend Sections 0–3: connect, telemetry, commands, params, missions (CLI + SITL)
- Section 4: Tauri app + browser HTTP bridge in `gcs_app/`
- Section 5: OSM map (vehicle, trail, home) + attitude HUD (incl. speed/climb)
- Section 6: waypoint list + map editing, upload/download, preflight checklist
- Section 7 (in progress): serial, link quality, COMMAND_ACK, JSONL/`tlog`, Windows packaging CI
- Section 8 (in progress): MAVFTP Lua scripts CLI (`scripts list|upload|download|delete|enable`)

## Tests

```bash
./scripts/test.sh
GCS_SITL_TEST=1 ./scripts/test.sh
```

## CLI + SITL

```bash
./scripts/sitl_up.sh
cargo run -p gcs_cli -- monitor
cargo run -p gcs_cli -- mission upload-demo
cargo run -p gcs_cli -- scripts list
cargo run -p gcs_cli -- scripts upload sitl/scripts/hello_world.lua
# SITL: SCR_ENABLE comes from sitl/extra.parm (restart after upload to load Lua)
# hardware: cargo run -p gcs_cli -- scripts enable  && reboot
```

Connection strings: `tcpout:127.0.0.1:5760` (Docker SITL), `udpin:0.0.0.0:14550` (UDP), `serial:/dev/ttyUSB0:57600` (Linux USB radio), `serial:COM3:57600` (Windows).

## Desktop UI

Dev UI (browser + HTTP bridge):

```bash
./scripts/sitl_up.sh          # optional, for a live vehicle
./scripts/ui_browser.sh
# open http://localhost:1420
```

Native Tauri (Linux desktop):

```bash
# once: install Linux WebKit/GTK deps — see gcs_app/README.md
./scripts/tauri_dev.sh
```

**Windows packaging** (NSIS installer + `gcs_cli.exe`): see [docs/windows-packaging.md](docs/windows-packaging.md). Prefer GitHub Actions on `windows-latest` (do not cross-compile Tauri from WSL).

## Layout

| Path | Role |
|------|------|
| `crates/gcs_core` | Domain + Vehicle session |
| `crates/gcs_cli` | CLI + HTTP bridge (`serve`) |
| `gcs_app/` | Tauri 2 + React UI |
| `sitl/` | Docker SITL |
| `scripts/test.sh` | fmt / clippy / tests |
