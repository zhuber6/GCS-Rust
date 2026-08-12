# GCS Rust — Ground Control System Plan

A stripped-down Mission Planner–style ground control system for **single-mission drones**, with a **Rust backend** and **Tauri + TypeScript/React** UI.

## Goal

Replace Mission Planner for day-to-day single-drone workflows: connect to an ArduPilot vehicle (SITL first, then real hardware), send commands, receive telemetry, plan/upload missions, and monitor flight — without the multi-vehicle / multi-platform surface area of Mission Planner.

## Can we connect to ArduPilot SITL?

**Yes.** ArduPilot SITL speaks MAVLink over UDP or TCP. That is the same protocol Mission Planner uses.

| Method                     | How SITL is started                                                     | How this GCS connects            |
| -------------------------- | ----------------------------------------------------------------------- | -------------------------------- |
| **UDP (default GCS path)** | `sim_vehicle.py` (often with MAVProxy forwarding to `14550`)            | Listen: `udpin:0.0.0.0:14550`    |
| **UDP without MAVProxy**   | `sim_vehicle.py -A "--serial0=udpclient:127.0.0.1:14550" --no-mavproxy` | Listen: `udpin:0.0.0.0:14550`    |
| **TCP**                    | `sim_vehicle.py --no-mavproxy` (SITL listens on `5760`)                 | Connect: `tcpout:127.0.0.1:5760` |

**Iteration 0 assumption:** Prefer **UDP listen on `14550`** (Mission Planner–compatible). Also support **`tcpout:127.0.0.1:5760`** via CLI flag for `--no-mavproxy` SITL.

---

## Architecture (target)

```
┌─────────────────────────────────────────────────────────┐
│  Tauri shell (React/TS UI)                              │
│  map · HUD · mission editor · params · status           │
└─────────────────────┬───────────────────────────────────┘
                      │ Tauri commands / events
┌─────────────────────▼───────────────────────────────────┐
│  Rust core (gcs_core)                                   │
│  connection · vehicle state · commands · missions       │
└─────────────────────┬───────────────────────────────────┘
                      │ MAVLink (UDP / TCP / later serial)
┌─────────────────────▼───────────────────────────────────┐
│  ArduPilot (SITL or hardware)                           │
└─────────────────────────────────────────────────────────┘
```

**Iteration 0:** Rust CLI only (optional tiny status printout). No Tauri yet.

---

## Large sections (roadmap)

### Section 0 — Foundation & SITL link _(done)_

- Repo layout, `PLAN.md`, Rust workspace
- MAVLink connection (UDP/TCP) via official `mavlink` crate
- Receive heartbeats / basic telemetry
- Send GCS heartbeat + stream request
- In-repo Docker SITL + smoke scripts
- Decision log for minor choices

### Section 1 — Vehicle state & command API _(done)_

- Typed vehicle state (mode, armed, position, attitude, battery, GPS)
- Request/rate-limit telemetry streams
- High-level command API: set mode, arm/disarm, takeoff, RTL, land
- Connection lifecycle (connect / disconnect / reconnect)
- Unit test harness (`./scripts/test.sh`) + optional live SITL tests

### Section 2 — Parameters _(current)_

- Download full parameter set
- Read/write single params
- Persist/export `.param`-style files (optional)

### Section 3 — Missions

- Upload / download / clear mission items
- Home handling (ArduPilot seq=0 conventions)
- Simple mission validation for single-drone WP missions

### Section 4 — Tauri + React shell (minimal)

- Scaffold Tauri app
- Connect/disconnect from UI
- Live telemetry panel (text is fine)
- Send a few commands from buttons

### Section 5 — Map & HUD

- Map with vehicle position / heading
- Basic attitude / altitude / mode HUD
- Still single-vehicle focused

### Section 6 — Mission editor UI

- Waypoint list + map editing
- Upload/download to vehicle
- Pre-flight checklist lite

### Section 7 — Hardening & hardware

- Serial radio / USB links
- Logging (tlog-style or structured)
- Failures, timeouts, link quality
- Packaging / release

---

## Iteration 0 acceptance criteria

1. `cargo run` connects to ArduPilot SITL (UDP `14550` or TCP `5760`).
2. Prints received HEARTBEAT (and ideally GPS/ATTITUDE if streams are on).
3. Sends GCS HEARTBEAT periodically.
4. Can send at least one command (e.g. `REQUEST_DATA_STREAM` or `MAV_CMD_REQUEST_MESSAGE`).
5. README / PLAN documents how to start SITL and point this GCS at it.
6. Commits land as work progresses.

**Out of scope for iteration 0:** polished UI, multi-vehicle, Rover/Sub/Boat, full mission editor, param UI.

---

## Decision log (minor — assumed)

| Date       | Decision                                                                            | Rationale                                                                                                                                                                 |
| ---------- | ----------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 2026-08-12 | Use official [`mavlink`](https://crates.io/crates/mavlink) crate (not `mavkit` yet) | Stable, dialect bindings (`ardupilotmega`), explicit UDP/TCP strings; keep control of abstractions. Revisit `mavkit` later if command/mission helpers save a lot of time. |
| 2026-08-12 | Workspace crate `gcs_core` + binary `gcs_cli`                                       | Core logic reusable by future Tauri process; CLI for SITL testing without UI.                                                                                             |
| 2026-08-12 | Default dialect: `ardupilotmega`                                                    | Matches ArduPilot / Mission Planner; drones only.                                                                                                                         |
| 2026-08-12 | Default link: `udpin:0.0.0.0:14550`                                                 | Matches common SITL → GCS path and Mission Planner defaults.                                                                                                              |
| 2026-08-12 | Blocking I/O first; async later                                                     | Faster to get a working link; Tokio/async can wait until Tauri integration needs it.                                                                                      |
| 2026-08-12 | Defer Tauri until backend proves SITL round-trip                                    | User priority: send/receive from Rust first.                                                                                                                              |
| 2026-08-12 | Single vehicle (sysid from first heartbeat)                                         | Matches “single mission drones”; multi-vehicle is a later redesign if needed.                                                                                             |
| 2026-08-12 | Docker SITL as default test harness (`tcpout:127.0.0.1:5760`)                       | No ArduPilot git checkout for day-to-day iteration; recipe lives under `sitl/`. Prebuilt image for speed; optional in-repo Dockerfile for pinned local builds.            |
| 2026-08-12 | CLI default connection = Docker SITL TCP                                            | Matches day-to-day loop; UDP `14550` still available via `--connection`.                                                                                                  |
| 2026-08-12 | Pure `VehicleState::apply` + command builders unit-tested                           | Fast feedback without SITL; live checks gated by `GCS_SITL_TEST=1`.                                                                                                       |
| 2026-08-12 | ArduCopter modes via `MAV_CMD_DO_SET_MODE`                                          | Matches common GCS practice; mode map limited to copter.                                                                                                                  |
| 2026-08-12 | `.param` files use Mission Planner `NAME,value` lines                               | Simple, ArduPilot-common; QGC multi-column format can be added later if needed.                                                                                           |

---

## Open / large decisions (discuss before committing)

None blocking iteration 0 yet. Candidates for later:

1. **Async runtime & Tauri boundary** — how much state lives in `gcs_core` vs Tauri commands; event bus shape.
2. **Mission model** — custom types vs thin MAVLink wrappers; home/seq=0 rules.
3. **Map stack in React** — Leaflet vs MapLibre vs Cesium (affects UI section only).
4. **Whether to adopt `mavkit`** once we hit mission/param complexity.

If anything forces a redesign during Section 0 (e.g. dialect/API mismatch, SITL link semantics), **stop and discuss**.

---

## SITL quick start (in-repo Docker — preferred)

```bash
./scripts/sitl_up.sh
cargo run -p gcs_cli -- --connection tcpout:127.0.0.1:5760
./scripts/sitl_smoke.sh   # automated HEARTBEAT check
./scripts/sitl_down.sh
```

See `sitl/README.md`. Optional: `./scripts/sitl_up.sh local` builds SITL from a pinned ArduPilot tag inside Docker.

### Alternate: external ArduPilot tree

```bash
# Typical ArduPilot SITL (with MAVProxy; GCS often gets UDP 14550)
cd ardupilot
sim_vehicle.py -v ArduCopter --console --map
cargo run -p gcs_cli -- --connection udpin:0.0.0.0:14550

# Or TCP, no MAVProxy:
sim_vehicle.py -v ArduCopter --no-mavproxy
cargo run -p gcs_cli -- --connection tcpout:127.0.0.1:5760
```

---

## Progress

### Section 0

- [x] PLAN.md created
- [x] Rust toolchain / workspace scaffold (`gcs_core` + `gcs_cli`, mavlink 0.18)
- [x] MAVLink UDP/TCP connect + receive loop
- [x] GCS heartbeat + request streams / basic command
- [x] README for running against SITL
- [x] UDP MAVLink round-trip smoke test (no SITL)
- [x] In-repo Docker SITL (`sitl/` + `scripts/sitl_*.sh`)
- [x] Verified against live SITL (Docker `tcpout:127.0.0.1:5760` — HEARTBEAT, GPS, ATTITUDE, SYS_STATUS)

### Section 1

- [x] Typed `VehicleState` + `CopterMode`
- [x] `Vehicle` session (connect, heartbeat wait, poll/monitor, stream request)
- [x] Commands: arm/disarm, set mode, takeoff, RTL, land
- [x] CLI subcommands (`monitor`, `mode`, `arm`, …)
- [x] Unit test harness (`scripts/test.sh`: fmt, clippy `-D warnings`, `cargo test`)
- [x] Optional SITL integration (`GCS_SITL_TEST=1`, including set GUIDED)
- [ ] Explicit reconnect / clean disconnect API polish (Drop stops HB thread today)
- [ ] Wait-for-COMMAND_ACK helpers (currently fire-and-observe)

### Section 2

- [x] `ParamStore` + PARAM_VALUE ingest
- [x] Download full list (`PARAM_REQUEST_LIST`)
- [x] Get / set single params
- [x] Mission Planner–style `.param` export / apply
- [x] CLI: `params download|get|set|list|export|apply`
- [x] Verified on SITL (1176 params downloaded; `RTL_ALT` get/set)

### Notes (2026-08-12)

- Workspace builds on WSL with `rustc`/`cargo` 1.97.
- Local unit tests cover mode parsing, state apply, command builders, and param file I/O.
- Live SITL verified for telemetry, `mode GUIDED`, and parameters.
- `.param` format assumed: `NAME,value` lines (Mission Planner–style); documented in decision log.
- `REQUEST_DATA_STREAM` still used intentionally; may switch to `MAV_CMD_SET_MESSAGE_INTERVAL` later.
- mavlink crate pinned at **0.18**.
