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

**Current backend layering (keep this as the system grows):**

| Layer | Modules | Responsibility |
|-------|---------|----------------|
| Domain / pure | `state`, `mode`, `params`, `mission`, `commands` | Types, validation, message builders — unit-test without I/O |
| UI DTOs | `telemetry_snapshot`, `mission_snapshot` | Serde snapshots for Tauri events / HTTP bridge |
| Transport | `messages` | Connection strings, GCS heartbeat, summarize |
| Session facade | `vehicle/` (`mod`, `flight`, `params_ops`, `mission_ops`) | Owns the link; sequences send/recv; thin APIs |
| CLI / future UI | `gcs_cli`, later Tauri | Call `Vehicle` only — no MAVLink details in UI |

**Design rules (ongoing):**

1. Put new protocol knowledge in domain modules with unit tests first.
2. Keep `Vehicle` methods orchestration-only (timeouts, progress callbacks, store updates).
3. Prefer small focused files over growing god-modules (`vehicle.rs` was split for this reason).
4. Gate live SITL checks behind `GCS_SITL_TEST=1`; default `./scripts/test.sh` stays fast.
5. Document minor assumptions in the decision log; stop for system-level redesigns.

**CLI + planned Tauri UI.** Section 8 (Lua/MAVFTP) is in progress (CLI done; UI panel later).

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

### Section 2 — Parameters _(done)_

- Download full parameter set
- Read/write single params
- Persist/export `.param`-style files (optional)

### Section 3 — Missions _(done)_

- Upload / download / clear mission items
- Home handling (ArduPilot seq=0 conventions)
- Simple mission validation for single-drone WP missions

### Section 4 — Tauri + React shell (minimal) _(done)_

- Scaffold Tauri app
- Connect/disconnect from UI
- Live telemetry panel (text is fine)
- Send a few commands from buttons
- Browser + HTTP bridge for day-to-day UI; Windows Tauri binary later for deploy

### Section 5 — Map & HUD _(done)_

- Map with vehicle position / heading
- Basic attitude / altitude / mode HUD
- Still single-vehicle focused

### Section 6 — Mission editor UI _(done)_

- Waypoint list + map editing
- Upload/download to vehicle
- Pre-flight checklist lite

### Section 7 — Hardening & hardware _(mostly done)_

- Serial radio / USB links
- Logging (tlog-style or structured)
- Failures, timeouts, link quality
- Packaging / release

### Section 8 — Onboard Lua scripts (MAVFTP) _(in progress)_

ArduPilot can run Lua scripts from `APM/scripts/` (enable with `SCR_ENABLE=1`). Upload is **not** mission/param protocol — it is filesystem transfer via **MAVLink FTP** (same path Mission Planner / QGC use).

**Done:**

- MAVFTP client in `gcs_core` (`mavftp` + `vehicle/ftp_ops`) — list / put / get / delete under `APM/scripts/`
- `scripts enable` sets `SCR_ENABLE=1` via params (reboot still required)
- CLI: `scripts list|upload|download|delete|enable`
- Sample `sitl/scripts/hello_world.lua`

**Still open:**

- UI script manager panel (STATUSTEXT console would help for Lua)

SITL: `sitl_up.sh local` + `sitl/extra.parm` (`SCR_ENABLE 1`) + bind-mounted `sitl/scripts/`. Stock `radarku` image FTP worker can still crash.

**Out of scope initially:** editing Lua in-app, signing scripts, embedding scripts in custom firmware.

**Design note:** FTP uses the same `Vehicle` protocol lock as mission/params so the UI poller cannot steal `FILE_TRANSFER_PROTOCOL` replies.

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
| 2026-08-12 | Split `vehicle/` into session + ops modules                                         | Keeps growth maintainable: domain pure, Vehicle orchestrates only.                                                                                                        |
| 2026-08-12 | Missions use `MISSION_ITEM_INT` only                                                | Preferred MAVLink path; ArduPilot accepts INT. Float `MISSION_ITEM` not required for SITL.                                                                                |
| 2026-08-12 | ArduPilot may rewrite seq0 home frame/alt on download                               | Expected FC behavior; compare WP seq≥1 for upload verification, treat home as FC-owned.                                                                                   |
| 2026-08-12 | Lua scripts via MAVFTP → `APM/scripts/` (Section 8, deferred)                       | Not mission/param traffic; matches Mission Planner/QGC. Requires `SCR_ENABLE` + reboot.                                                                                    |
| 2026-08-12 | Tauri keeps blocking `Vehicle` + poll thread                                        | Avoids rewriting `gcs_core` to async for Section 4; emit `telemetry` events to React.                                                                                      |
| 2026-08-12 | Protocol lock on `Vehicle` for mission/param exchanges                              | UI poll thread must not steal `MISSION_*` / `PARAM_*` replies. `poll()` skips while an exchange holds the lock.                                                            |
| 2026-08-13 | HTTP telemetry uses `try_recv` + background poller; UI does not stack polls         | Blocking TCP `recv` (100ms timeout) plus a single-threaded bridge queued commands behind telemetry, so buttons stayed disabled for tens of seconds.                        |
| 2026-08-13 | UI adapters clone `Arc<Vehicle>` then drop session mutex before long ops            | Lets the poller call `poll()` during mission/param exchanges; protocol lock still prevents stealing replies.                                                                |
| 2026-08-13 | Enable mavlink `transport-direct-serial`                                            | Same connection-string path as UDP/TCP for USB radios (`serial:port:baud`).                                                                                               |
| 2026-08-13 | Link stale after 3s without HEARTBEAT                                               | Matches typical GCS “lost link” feel; exposed as `linkOk` / `heartbeatAgeMs`.                                                                                             |
| 2026-08-13 | Flight cmds wait for COMMAND_ACK (IN_PROGRESS keeps waiting)                        | Clearer failures than fire-and-forget; protocol lock avoids poller stealing ACKs.                                                                                         |
| 2026-08-13 | Session logs: JSONL by default; `.tlog` when path ends in `.tlog`                    | JSONL for grep/diff; binary tlog for Mission Planner Dataflash/tlog replay. Multiple `--log` paths allowed.                                                              |
| 2026-08-13 | Windows packages via GitHub Actions (`windows-latest`), not WSL cross-compile       | Tauri needs WebView2 + MSVC; CI builds NSIS + `gcs_cli.exe`. Local Windows build documented.                                                                               |
| 2026-08-12 | Mission editor uploads `NAV_WAYPOINT` items only                                    | Matches single-drone WP missions; downloaded non-WP commands are shown but rewritten on upload.                                                                            |
| 2026-08-12 | Leaflet OSM + SVG HUD; speeds from `VFR_HUD` with `GLOBAL_POSITION_INT` fallback    | Copters often have no airspeed; still show GS/climb. Home marker from `HOME_POSITION` (else mission seq0).                                                                 |

---

## Open / large decisions (discuss before committing)

1. **Async runtime & Tauri boundary** — how much state lives in `gcs_core` vs Tauri commands; event bus shape. *(Section 4 will assume: keep blocking `Vehicle` behind a mutex + background poll thread; revisit if that blocks UI.)*
2. **Mission model** — custom types vs thin MAVLink wrappers; home/seq=0 rules. *(Mostly decided: custom `Mission` types.)*
3. ~~**Map stack in React**~~ — decided: Leaflet + OSM (see decision log).
4. **Whether to adopt `mavkit`** once we hit mission/param complexity.
5. **MAVFTP + blocking link** — whether FTP transfers need a dedicated session/queue so they don’t starve telemetry (Section 8).

If anything forces a redesign, **stop and discuss**.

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
- [x] Wait-for-COMMAND_ACK helpers (flight commands; 5s timeout)

### Section 2

- [x] `ParamStore` + PARAM_VALUE ingest
- [x] Download full list (`PARAM_REQUEST_LIST`)
- [x] Get / set single params
- [x] Mission Planner–style `.param` export / apply
- [x] CLI: `params download|get|set|list|export|apply`
- [x] Verified on SITL (1176 params downloaded; `RTL_ALT` get/set)

### Section 3

- [x] `Mission` / `MissionItem` domain + validation
- [x] Download / upload / clear via `MISSION_*_INT`
- [x] Demo mission helper (`Mission::demo_around`)
- [x] CLI: `mission download|upload-demo|clear|show`
- [x] Refactor: `vehicle/` split (`flight`, `params_ops`, `mission_ops`) + architecture notes in PLAN
- [x] Verified on SITL (clear → upload 4 items → download)

### Section 8 (in progress)

- [x] MAVFTP client for `APM/scripts/` (list/upload/download/delete)
- [x] `SCR_ENABLE` helper (`scripts enable`) + reboot docs
- [x] CLI `scripts …` (UI panel later)
- [x] SITL verification on `sitl_up.sh local` (`hello_world.lua` + pingpong via bind-mounted `sitl/scripts/`)

### Section 4

- [x] Scaffold `gcs_app` (Tauri 2 + React/TS)
- [x] Connect / disconnect + live `telemetry` events
- [x] Minimal panel: mode/arm/position/battery + arm/disarm/mode/RTL/land
- [x] Browser dev UI: `gcs_cli serve` + `./scripts/ui_browser.sh`
- [x] Windows desktop binary (Tauri NSIS via Actions / local MSVC build)

### Section 5

- [x] Shared `TelemetrySnapshot` (attitude + alt MSL) for Tauri/HTTP
- [x] OSM map with vehicle marker + heading + follow
- [x] Attitude HUD (ADI + mode/arm/alt/heading readouts)
- [x] Trail + home marker (`HOME_POSITION` / mission seq0)
- [x] Airspeed / groundspeed / climb on HUD (`VFR_HUD`, else GPS velocity)

### Section 6

- [x] Mission DTO + HTTP/Tauri download / upload / clear
- [x] Waypoint list + map click-to-add + drag-to-move
- [x] Pre-flight checklist lite (link, GPS, battery, mode, mission, disarmed)

### Section 7

- [x] Serial transport enabled (`serial:/dev/ttyUSB0:57600` / `serial:COM3:57600`)
- [x] Link quality in telemetry (`linkOk`, heartbeat age, `rxCount`) + HUD/preflight
- [x] Structured JSONL session log (`SessionLog` + CLI `--log path.jsonl`)
- [x] Flight commands wait for `COMMAND_ACK` (5s, protocol-locked)
- [x] Binary Mission Planner `.tlog` writer (`--log foo.tlog`; JSONL for other extensions)
- [x] Packaging / Windows release binary (GitHub Actions NSIS + gcs_cli.exe; see docs/windows-packaging.md)

### Notes (2026-08-12)

- Workspace builds on WSL with `rustc`/`cargo` 1.97.
- Layering: domain modules stay I/O-free and unit-tested; `Vehicle` only sequences protocol.
- Live SITL verified for telemetry, modes, parameters, and missions.
- `.param` format: `NAME,value` lines. Missions: INT protocol; FC may alter home (seq0) on readback.
- `REQUEST_DATA_STREAM` still used intentionally; may switch to `MAV_CMD_SET_MESSAGE_INTERVAL` later.
- mavlink crate pinned at **0.18**.
- Day-to-day UI: browser + HTTP bridge. Native Tauri is for real desktops; Windows binary is the planned ship path.
- Section 5: Leaflet OSM map + SVG attitude HUD; telemetry DTO shared via `gcs_core::TelemetrySnapshot`.
- Section 6: editor is WP-only (`NAV_WAYPOINT`); protocol lock keeps the UI poller from racing mission traffic.
- Removed unused iteration-0 `legacy` link loop and unused Tauri opener plugin.
