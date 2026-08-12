# gcs_rust

Minimal single-drone ground control system: **Rust MAVLink backend** + **Tauri/React UI** (minimal).

See [PLAN.md](PLAN.md) for the full roadmap (including deferred Lua/MAVFTP as Section 8).

## Status

- Backend Sections 0–3: connect, telemetry, commands, params, missions (CLI + SITL)
- Section 4: minimal Tauri app + browser HTTP bridge in `gcs_app/`
- Section 5: map (OSM) + attitude HUD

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
```

## Desktop UI

Dev UI (browser + HTTP bridge):

```bash
./scripts/sitl_up.sh          # optional, for a live vehicle
./scripts/ui_browser.sh
# open http://localhost:1420
```

Native Tauri (Linux desktop today; Windows binary later):

```bash
# once: install Linux WebKit/GTK deps — see gcs_app/README.md
./scripts/tauri_dev.sh
```

## Layout

| Path | Role |
|------|------|
| `crates/gcs_core` | Domain + Vehicle session |
| `crates/gcs_cli` | CLI |
| `gcs_app/` | Tauri 2 + React UI |
| `sitl/` | Docker SITL |
| `scripts/test.sh` | fmt / clippy / tests |
