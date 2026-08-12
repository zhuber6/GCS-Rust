# gcs_rust

Minimal single-drone ground control system: **Rust MAVLink backend** first, **Tauri + React** UI later.

See [PLAN.md](PLAN.md) for the full roadmap.

## Status

Section 0 (link) and Section 1 (vehicle state + commands) are in progress/done:

- Connect over MAVLink (`tcpout` / `udpin` / …)
- Typed `VehicleState` (mode, armed, position, attitude, battery, GPS)
- Commands: arm/disarm, set mode, takeoff, RTL, land
- Docker ArduPilot SITL harness in-repo

## Tests (run after big changes)

```bash
./scripts/test.sh                 # fmt + clippy + unit/integration tests
GCS_SITL_TEST=1 ./scripts/test.sh # also exercises live Docker SITL
```

Fast path without scripts: `cargo test --workspace`

## Iterative SITL loop

```bash
./scripts/sitl_up.sh
cargo run -p gcs_cli -- monitor
cargo run -p gcs_cli -- mode GUIDED
cargo run -p gcs_cli -- arm          # real arm command — SITL only unless you mean it
./scripts/sitl_down.sh
```

Default connection is `tcpout:127.0.0.1:5760` (Docker SITL). Override with `--connection`.

Details: [sitl/README.md](sitl/README.md).

## CLI commands

```bash
cargo run -p gcs_cli -- monitor
cargo run -p gcs_cli -- dump --seconds 10
cargo run -p gcs_cli -- mode LOITER
cargo run -p gcs_cli -- arm | disarm
cargo run -p gcs_cli -- takeoff 10
cargo run -p gcs_cli -- rtl
cargo run -p gcs_cli -- land
```

## Layout

| Path                | Role                                            |
| ------------------- | ----------------------------------------------- |
| `crates/gcs_core`   | Vehicle session, state, modes, command builders |
| `crates/gcs_cli`    | CLI for monitor + commands                      |
| `sitl/`             | Docker Compose + optional local SITL Dockerfile |
| `scripts/test.sh`   | Unit/clippy harness (+ optional SITL)           |
| `scripts/sitl_*.sh` | Start / stop / smoke-test SITL                  |
