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

## Build / run

```bash
cargo run -p gcs_cli
# default: --connection udpin:0.0.0.0:14550

cargo run -p gcs_cli -- --connection tcpout:127.0.0.1:5760
cargo run -p gcs_cli -- --connection udpin:0.0.0.0:14550 --stream-rate 4
```

## Connect to ArduPilot SITL

Yes — SITL speaks the same MAVLink link Mission Planner uses.

### UDP (default, Mission Planner–compatible)

With MAVProxy (typical `sim_vehicle.py`):

```bash
cd /path/to/ardupilot
sim_vehicle.py -v ArduCopter --console --map
```

Then in this repo:

```bash
cargo run -p gcs_cli -- --connection udpin:0.0.0.0:14550
```

MAVProxy usually forwards GCS traffic to UDP `14550` on localhost.

### TCP (no MAVProxy)

```bash
sim_vehicle.py -v ArduCopter --no-mavproxy
cargo run -p gcs_cli -- --connection tcpout:127.0.0.1:5760
```

### UDP without MAVProxy

```bash
sim_vehicle.py -v ArduCopter -A "--serial0=udpclient:127.0.0.1:14550" --no-mavproxy
cargo run -p gcs_cli -- --connection udpin:0.0.0.0:14550
```

## Layout

| Crate | Role |
|-------|------|
| `gcs_core` | Connection helpers, heartbeat / stream request, message summaries |
| `gcs_cli` | Thin CLI for SITL / link testing |

Tauri + React arrives in a later section once the backend link is solid.

## Note

ArduPilot SITL is **not** bundled here. Install/build ArduPilot separately, then point `gcs_cli` at it with `--connection`.
