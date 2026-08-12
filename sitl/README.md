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
