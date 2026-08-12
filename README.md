# gcs_rust

Minimal single-drone ground control system: **Rust MAVLink backend** first, **Tauri + React** UI later.

See [PLAN.md](PLAN.md) for the full roadmap.

## Status (iteration 0)

`gcs_cli` can:

- Connect to ArduPilot over MAVLink (`udpin`, `tcpout`, …)
- Send a GCS `HEARTBEAT` every second
- Lock onto the first vehicle heartbeat
- Request `DATA_STREAM_ALL`
- Print heartbeats, GPS, attitude, sys status, and status text

**Verified** against Docker ArduPilot SITL (`tcpout:127.0.0.1:5760`).

## Iterative test loop (recommended)

Requires Docker. No separate ArduPilot repo checkout.

```bash
./scripts/sitl_up.sh              # start ArduCopter SITL on TCP 5760
./scripts/sitl_smoke.sh           # confirm HEARTBEAT + telemetry
cargo run -p gcs_cli -- --connection tcpout:127.0.0.1:5760
./scripts/sitl_down.sh            # stop when done
```

Details: [sitl/README.md](sitl/README.md).

Optional local SITL image build (slow first time): `./scripts/sitl_up.sh local`

## Build / run

```bash
cargo run -p gcs_cli
# default: --connection udpin:0.0.0.0:14550  (Mission Planner–style UDP)

# Docker SITL path (what we use day-to-day):
cargo run -p gcs_cli -- --connection tcpout:127.0.0.1:5760
```

## Other SITL setups (optional)

If you already run ArduPilot outside Docker:

### UDP (MAVProxy / Mission Planner–compatible)

```bash
sim_vehicle.py -v ArduCopter --console --map
cargo run -p gcs_cli -- --connection udpin:0.0.0.0:14550
```

### TCP without MAVProxy

```bash
sim_vehicle.py -v ArduCopter --no-mavproxy
cargo run -p gcs_cli -- --connection tcpout:127.0.0.1:5760
```

## Layout

| Path | Role |
|------|------|
| `crates/gcs_core` | Connection helpers, heartbeat / stream request, message summaries |
| `crates/gcs_cli` | Thin CLI for SITL / link testing |
| `sitl/` | Docker Compose + optional local Dockerfile for ArduPilot SITL |
| `scripts/sitl_*.sh` | Start / stop / smoke-test SITL |

Tauri + React arrives in a later section once the backend link is solid.
