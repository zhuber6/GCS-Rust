#!/usr/bin/env bash
# Stop ArduPilot SITL containers started by this repo.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT/sitl"

docker compose --profile build down --remove-orphans 2>/dev/null || true
echo "SITL stopped."
