# GCS Rust

Single-drone ground control for ArduPilot: **Rust MAVLink backend** + **browser / Tauri UI**.

Talks to Docker SITL or a real copter over TCP, UDP, or serial. The UI covers live map + HUD, flight commands, and waypoint missions. Parameters and onboard Lua scripts are driven from the CLI.

## Demo

Needs Docker, Rust, and Node 20+ (see [Prerequisites](#prerequisites)). First `sitl_up.sh local` build is slow; later starts are fast.

```bash
./scripts/sitl_up.sh local    # ArduCopter SITL on TCP 5760, Lua enabled
./scripts/ui_browser.sh       # HTTP bridge + Vite
# open http://localhost:1420
```

In the UI: **Connect** (`tcpout:127.0.0.1:5760`) → **Arm**. If `sitl/scripts/copter_pingpong.lua` is present, the vehicle takes off in GUIDED, flies ~10 m north and back twice, then lands. Watch the map and HUD — the browser has no STATUSTEXT console.

Lua printouts (optional second terminal; 5760 is already used by the UI):

```bash
cargo run -p gcs_cli -- --connection tcpout:127.0.0.1:5762 --log logs/sitl.jsonl monitor
```

Stop the sim with `./scripts/sitl_down.sh`. All CLI commands: `cargo run -p gcs_cli -- --help` (see [CLI](#cli)).

## What it does

|                                            | UI (browser / Tauri) | CLI (`gcs_cli`)                         |
| ------------------------------------------ | -------------------- | --------------------------------------- |
| Telemetry, map, HUD, link quality          | yes                  | `monitor`                               |
| Arm / disarm / mode / takeoff / RTL / land | yes                  | matching subcommands                    |
| Waypoint mission edit + upload/download    | yes                  | `mission …`                             |
| Parameters                                 | —                    | `params …`                              |
| Onboard Lua via MAVFTP                     | —                    | `scripts …`                             |
| Session log                                | —                    | `--log path.jsonl` or `--log path.tlog` |

SITL TCP **5760 waits for a GCS** before the firmware runs. Hardware does not; it flies with or without you.

## Prerequisites (Ubuntu / WSL)

```bash
sudo apt update
sudo apt install -y build-essential pkg-config libssl-dev curl

curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"
rustup component add rustfmt clippy

cd gcs_app && npm install && cd ..   # Node 20+
# Docker: add your user to the docker group, then log out/in (see sitl/README.md)
```

Native Tauri on Linux also needs WebKit/GTK — see [`gcs_app/README.md`](gcs_app/README.md). Skip that for browser demos.

## CLI

The full command list is **`--help`** (clap). The `--` after `gcs_cli` is required so Cargo does not steal the flags:

```bash
cargo run -p gcs_cli -- --help
cargo run -p gcs_cli -- params --help
cargo run -p gcs_cli -- mission --help
cargo run -p gcs_cli -- scripts --help
```

No subcommand means `monitor`. Global flags (before the subcommand):

| Flag                 | Default                 | Meaning                                                              |
| -------------------- | ----------------------- | -------------------------------------------------------------------- |
| `--connection <STR>` | `tcpout:127.0.0.1:5760` | MAVLink link                                                         |
| `--state-hz <N>`     | `1`                     | How often `monitor` prints the summary line                          |
| `--log <PATH>`       | none (repeatable)       | Session log: `.tlog` = Mission Planner binary, anything else = JSONL |

Other `--connection` values: `udpin:0.0.0.0:14550` (UDP), `serial:/dev/ttyUSB0:57600` (Linux radio), `serial:COM3:57600` (Windows).

| Command            | Examples                                                                                                                |
| ------------------ | ----------------------------------------------------------------------------------------------------------------------- |
| `monitor`          | `cargo run -p gcs_cli -- monitor`                                                                                       |
| `arm` / `disarm`   | `cargo run -p gcs_cli -- arm`                                                                                           |
| `mode <MODE>`      | `cargo run -p gcs_cli -- mode GUIDED`                                                                                   |
| `takeoff [alt_m]`  | `cargo run -p gcs_cli -- takeoff 10`                                                                                    |
| `rtl` / `land`     | `cargo run -p gcs_cli -- rtl`                                                                                           |
| `dump --seconds N` | `cargo run -p gcs_cli -- dump --seconds 5`                                                                              |
| `params …`         | `download`, `get RTL_ALT`, `set RTL_ALT 1500`, `list --filter RTL`, `export out.param`, `apply out.param`               |
| `mission …`        | `download`, `upload-demo --alt-m 20`, `clear`, `show`                                                                   |
| `scripts …`        | `list`, `upload sitl/scripts/hello_world.lua`, `download hello_world.lua ./out.lua`, `delete hello_world.lua`, `enable` |
| `serve`            | `cargo run -p gcs_cli -- serve --bind 127.0.0.1:8787` (used by `ui_browser.sh`)                                         |

Hardware Lua: `scripts enable` sets `SCR_ENABLE=1`; reboot so the scripting engine starts. SITL already enables it via [`sitl/extra.parm`](sitl/extra.parm).

## Tests

```bash
./scripts/test.sh
GCS_SITL_TEST=1 ./scripts/test.sh   # live vehicle on TCP 5760
```

## Native desktop / Windows

```bash
./scripts/tauri_dev.sh
```

Windows installer + `gcs_cli.exe`: [docs/windows-packaging.md](docs/windows-packaging.md) (GitHub Actions on `windows-latest`, not WSL cross-compile).

## Layout

| Path              | Role                                        |
| ----------------- | ------------------------------------------- |
| `crates/gcs_core` | Domain types + `Vehicle` session (MAVLink)  |
| `crates/gcs_cli`  | CLI + HTTP bridge (`serve`)                 |
| `gcs_app/`        | Tauri 2 + React UI                          |
| `sitl/`           | Docker SITL, `extra.parm`, sample Lua       |
| `scripts/`        | `sitl_up.sh`, `ui_browser.sh`, `test.sh`, … |
