#!/usr/bin/env bash
# Start ArduPilot SITL (Docker) for local GCS iteration.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT/sitl"

MODE="${1:-prebuilt}" # prebuilt | local

case "$MODE" in
  prebuilt)
    echo "Starting prebuilt ArduPilot SITL on TCP 5760…"
    docker compose up -d sitl
    ;;
  local)
    echo "Building/starting local SITL image (first build is slow)…"
    docker compose --profile build up -d --build sitl-local
    ;;
  *)
    echo "usage: $0 [prebuilt|local]" >&2
    exit 2
    ;;
esac

echo
echo "SITL starting. Connect with:"
echo "  cargo run -p gcs_cli -- --connection tcpout:127.0.0.1:5760"
echo
echo "Stop with:  scripts/sitl_down.sh"
echo "Smoke test: scripts/sitl_smoke.sh"
