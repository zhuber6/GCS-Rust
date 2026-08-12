#!/usr/bin/env bash
# Dev UI: HTTP bridge + Vite. Open http://localhost:1420 in a browser.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

BIND="${GCS_BRIDGE_BIND:-127.0.0.1:8787}"
UI_URL="${GCS_UI_URL:-http://localhost:1420}"

cleanup() {
  if [[ -n "${BRIDGE_PID:-}" ]] && kill -0 "$BRIDGE_PID" 2>/dev/null; then
    kill "$BRIDGE_PID" 2>/dev/null || true
  fi
}
trap cleanup EXIT INT TERM

echo "Starting GCS HTTP bridge on http://${BIND} ..."
cargo run -q -p gcs_cli -- serve --bind "$BIND" &
BRIDGE_PID=$!

for _ in $(seq 1 60); do
  if curl -sf "http://${BIND}/health" >/dev/null 2>&1; then
    break
  fi
  sleep 0.25
done

if ! curl -sf "http://${BIND}/health" >/dev/null 2>&1; then
  echo "error: bridge did not become ready on http://${BIND}" >&2
  exit 1
fi

echo
echo "Bridge ready. Open: ${UI_URL}"
echo

cd "$ROOT/gcs_app"
export VITE_GCS_API="http://${BIND}"
exec npm run dev -- --host 127.0.0.1 --port 1420
