# gcs_rust

Minimal single-drone ground control system: **Rust MAVLink backend** first, **Tauri + React** UI later.

See [PLAN.md](PLAN.md) for the full roadmap.

## Status

Sections 0–2 are working against Docker SITL:

- MAVLink connect + telemetry
- Typed vehicle state + flight commands
- Parameter download / get / set / `.param` export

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
cargo run -p gcs_cli -- params get RTL_ALT
cargo run -p gcs_cli -- params download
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

cargo run -p gcs_cli -- params download
cargo run -p gcs_cli -- params get RTL_ALT
cargo run -p gcs_cli -- params set RTL_ALT 1500
cargo run -p gcs_cli -- params list --filter RTL
cargo run -p gcs_cli -- params export /tmp/sitl.param
cargo run -p gcs_cli -- params apply /tmp/sitl.param
```

## Layout

| Path | Role |
|------|------|
| `crates/gcs_core` | Vehicle session, state, modes, commands, params |
| `crates/gcs_cli` | CLI for monitor + commands + params |
| `sitl/` | Docker Compose + optional local SITL Dockerfile |
| `scripts/test.sh` | Unit/clippy harness (+ optional SITL) |
| `scripts/sitl_*.sh` | Start / stop / smoke-test SITL |
