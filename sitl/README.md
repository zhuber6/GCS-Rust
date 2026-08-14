# ArduPilot SITL (Docker)

This folder is the in-repo way to run a vehicle simulator for GCS iteration.
You do **not** need a separate ArduPilot checkout for the default path.

## Quick start

```bash
# from repo root
./scripts/sitl_up.sh          # prebuilt image → TCP 5760
./scripts/sitl_smoke.sh       # verify gcs_cli sees HEARTBEAT
cargo run -p gcs_cli -- --connection tcpout:127.0.0.1:5760
./scripts/sitl_down.sh
```

## What runs

| Service                 | Image                    | Link                                           |
| ----------------------- | ------------------------ | ---------------------------------------------- |
| `sitl` (default)        | `radarku/ardupilot-sitl` | ArduCopter SITL, `--no-mavproxy`, **TCP 5760** |
| `sitl-local` (optional) | built from `Dockerfile`  | Same TCP 5760; builds ArduPilot inside Docker  |

Default connection string for this repo:

```text
tcpout:127.0.0.1:5760
```

## Optional: build SITL yourself

First build is slow (ArduPilot + deps). Use when you want a pinned firmware tag without relying on Docker Hub’s prebuilt tag:

```bash
./scripts/sitl_up.sh local
# or:
docker compose --profile build up -d --build sitl-local
```

Change `COPTER_TAG` in `docker-compose.yml` / `Dockerfile` to pin a different ArduPilot release.

## Extra SITL parameters

`sitl/extra.parm` is loaded on every start **after** `-w` wipes EEPROM (so values survive the wipe). Add one `NAME value` per line and recreate the container — no firmware rebuild:

```bash
# edit sitl/extra.parm, then:
./scripts/sitl_up.sh local    # or ./scripts/sitl_up.sh for the prebuilt image
```

`SCR_ENABLE 1` is already there so Lua is on from boot.

## Lua scripts (MAVFTP)

`sitl/scripts/` is bind-mounted into the container as both `scripts/` and `APM/scripts/`. Uploads and `hello_world.lua` live on the host, so they survive SITL recreate. Without that mount, FTP writes die with the container.

ArduPilot loads those `*.lua` files when `SCR_ENABLE=1` (from `extra.parm` on SITL). **Every file in the folder runs**; keep one test script unless you want several.

Scripts stay alive by returning themselves plus a delay in milliseconds:

```lua
local function update()
  gcs:send_text(6, "still here")
  return update, 2000
end
return update, 2000
```

`gcs:send_text` shows up as STATUSTEXT in `gcs_cli monitor`. `vehicle:get_mode()`, `arming:is_armed()`, `ahrs`, `gps`, `rc` are the usual bindings (Copter 4.5). Changing a file on the host is not enough: restart SITL so the VM reloads it.

```bash
# optional: also upload via MAVFTP (writes into sitl/scripts/)
cargo run -p gcs_cli -- scripts upload sitl/scripts/hello_world.lua
# restart SITL so the scripting engine loads / reloads files
./scripts/sitl_up.sh local
cargo run -p gcs_cli -- monitor   # STATUSTEXT every ~2s from hello_world.lua
```

On hardware, use `scripts enable` once (sets `SCR_ENABLE=1`) and reboot. SITL gets that from `extra.parm` instead.

**Note on the default Docker image (`radarku/ardupilot-sitl`):** it is an older ArduPilot build. Sending MAVFTP can crash the onboard FTP worker (`stack overflow in thread FTP` in `/tmp/ArduCopter.log`), after which FTP replies stop. Prefer a newer local SITL (`./scripts/sitl_up.sh local`), real hardware, or a newer image when verifying Lua upload. Sample script: `sitl/scripts/hello_world.lua`.

**Extra TCP ports:** this SITL also binds **5762** and **5763**, so you can run UI + CLI without sharing the single 5760 client slot (`tcpout:127.0.0.1:5762`).

