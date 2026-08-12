# gcs_rust

Minimal single-drone ground control system: **Rust MAVLink backend** first, **Tauri + React** UI later.

See [PLAN.md](PLAN.md) for the full roadmap and architecture/design rules.

## Status

Sections 0–3 work against Docker SITL:

- MAVLink connect + telemetry
- Typed vehicle state + flight commands
- Parameters (download / get / set / `.param`)
- Missions (download / upload / clear)

## Tests (run after big changes)

```bash
./scripts/test.sh                 # fmt + clippy + unit tests
GCS_SITL_TEST=1 ./scripts/test.sh # also exercises live Docker SITL
```

## Iterative SITL loop

```bash
./scripts/sitl_up.sh
cargo run -p gcs_cli -- monitor
cargo run -p gcs_cli -- mission upload-demo
cargo run -p gcs_cli -- mission download
./scripts/sitl_down.sh
```

## CLI commands

```bash
cargo run -p gcs_cli -- monitor
cargo run -p gcs_cli -- mode GUIDED
cargo run -p gcs_cli -- params get RTL_ALT
cargo run -p gcs_cli -- params download
cargo run -p gcs_cli -- mission clear
cargo run -p gcs_cli -- mission upload-demo --alt-m 25
cargo run -p gcs_cli -- mission download
```

## Layout

| Path | Role |
|------|------|
| `crates/gcs_core` | Domain + `Vehicle` session facade |
| `crates/gcs_core/src/vehicle/` | Link ownership + protocol orchestration |
| `crates/gcs_cli` | CLI over `Vehicle` |
| `sitl/` | Docker SITL |
| `scripts/test.sh` | fmt / clippy / tests (+ optional SITL) |
