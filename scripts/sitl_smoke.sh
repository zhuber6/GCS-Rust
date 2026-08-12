#!/usr/bin/env bash
# Bring up SITL (if needed) and verify gcs_cli sees a vehicle HEARTBEAT.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

WAIT_SECS="${WAIT_SECS:-90}"
RUN_SECS="${RUN_SECS:-25}"
CONNECTION="${CONNECTION:-tcpout:127.0.0.1:5760}"

if ! docker compose -f sitl/docker-compose.yml ps --status running 2>/dev/null | grep -qE 'sitl|gcs_rust_sitl'; then
  echo "SITL not running — starting prebuilt image…"
  "$ROOT/scripts/sitl_up.sh" prebuilt
fi

echo "Waiting up to ${WAIT_SECS}s for TCP 5760…"
deadline=$((SECONDS + WAIT_SECS))
until (echo >/dev/tcp/127.0.0.1/5760) >/dev/null 2>&1; do
  if (( SECONDS >= deadline )); then
    echo "Timed out waiting for SITL on 127.0.0.1:5760" >&2
    docker compose -f sitl/docker-compose.yml logs --tail=80 || true
    exit 1
  fi
  sleep 1
done
echo "Port 5760 is open."

# Give sim_vehicle a few more seconds after the port opens.
sleep 3

echo "Running gcs_cli dump for ${RUN_SECS}s against ${CONNECTION}…"
set +e
OUT="$(timeout --signal=INT "${RUN_SECS}" cargo run -q -p gcs_cli -- --connection "$CONNECTION" dump --seconds "${RUN_SECS}" 2>&1)"
RC=$?
set -e

echo "$OUT"

if echo "$OUT" | grep -q "locked onto vehicle"; then
  echo
  echo "PASS: gcs_cli locked onto a vehicle heartbeat from SITL."
  exit 0
fi

if echo "$OUT" | grep -q "HEARTBEAT sys="; then
  echo
  echo "PASS: gcs_cli received HEARTBEAT from SITL."
  exit 0
fi

echo
echo "FAIL: no vehicle HEARTBEAT seen within ${RUN_SECS}s (timeout rc=$RC)." >&2
exit 1
