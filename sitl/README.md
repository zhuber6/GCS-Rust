# ArduPilot SITL (Docker)

In-repo copter simulator for GCS demos. No separate ArduPilot checkout required.

## Which image

| Command                      | Image                             | Use                                                              |
| ---------------------------- | --------------------------------- | ---------------------------------------------------------------- |
| `./scripts/sitl_up.sh local` | Built here (`Copter-4.5.7`)       | **Demos and Lua.** MAVFTP works; `SCR_ENABLE` from `extra.parm`. |
| `./scripts/sitl_up.sh`       | Prebuilt `radarku/ardupilot-sitl` | Fast heartbeat/telemetry only. Older firmware; MAVFTP can crash. |

Connect: `tcpout:127.0.0.1:5760`. SERIAL0 **waits for a GCS** before the sketch runs. Extra ports **5762** / **5763** are extra serials — use them so the UI can keep 5760.

```bash
./scripts/sitl_up.sh local
./scripts/sitl_smoke.sh
./scripts/sitl_down.sh
```

## Lua

`sitl/scripts/` is bind-mounted as both `./scripts` (what SITL loads) and `APM/scripts` (hardware-style MAVFTP path). Files persist on the host across container recreate.

`sitl/extra.parm` is applied **after** `-w` wipes EEPROM. `SCR_ENABLE 1` is already set. Add more params as `NAME value` lines, then recreate the container (no firmware rebuild).

**Every `*.lua` in that folder runs at boot.** Keep one active demo script (rename others to `*.lua.bak`). After editing Lua, recreate SITL so the VM reloads.

- `hello_world.lua` — STATUSTEXT tick (see it with `gcs_cli monitor` on 5762)
- `copter_pingpong.lua` — after **arm**, GUIDED takeoff, 10 m north/back twice, land (watch the UI map)

`gcs:send_text` does **not** appear in the browser. Second client:

```bash
cargo run -p gcs_cli -- --connection tcpout:127.0.0.1:5762 monitor
```

On real hardware: `cargo run -p gcs_cli -- scripts enable` once, reboot, scripts live on the SD card under `APM/scripts/`.

## Local image details

First `sitl_up.sh local` compiles ArduPilot (slow). Pin a tag with `COPTER_TAG` in `docker-compose.yml` / `Dockerfile`.
