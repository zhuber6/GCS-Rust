#!/usr/bin/env bash
# Dev UI: HTTP bridge + Vite. Open http://localhost:1420 in a browser.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

# rustup is often missing from PATH in a fresh shell / `newgrp docker`.
if [[ -f "$HOME/.cargo/env" ]]; then
  # shellcheck source=/dev/null
  . "$HOME/.cargo/env"
fi

BIND="${GCS_BRIDGE_BIND:-127.0.0.1:8787}"
UI_URL="${GCS_UI_URL:-http://localhost:1420}"
# First `cargo run` on a new PC can take a few minutes.
WAIT_SECS="${GCS_BRIDGE_WAIT_SECS:-180}"

need() {
  if ! command -v "$1" >/dev/null 2>&1; then
    echo "error: '$1' not found in PATH." >&2
    case "$1" in
      cargo)
        echo "Install Rust:  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh" >&2
        echo "Then:          source \"\$HOME/.cargo/env\"" >&2
        ;;
      npm)
        echo "Install Node 20+ (nvm is fine), then: cd gcs_app && npm install" >&2
        ;;
      curl)
        echo "Install curl:  sudo apt install -y curl" >&2
        ;;
    esac
    exit 1
  fi
}

need cargo
need curl
need npm

cleanup() {
  if [[ -n "${BRIDGE_PID:-}" ]] && kill -0 "$BRIDGE_PID" 2>/dev/null; then
    kill "$BRIDGE_PID" 2>/dev/null || true
  fi
}
trap cleanup EXIT INT TERM

echo "Starting GCS HTTP bridge on http://${BIND} ..."
echo "(first compile can take a while — waiting up to ${WAIT_SECS}s)"
cargo run -p gcs_cli -- serve --bind "$BIND" &
BRIDGE_PID=$!

deadline=$((SECONDS + WAIT_SECS))
while (( SECONDS < deadline )); do
  if ! kill -0 "$BRIDGE_PID" 2>/dev/null; then
    echo "error: bridge process exited before becoming ready. See cargo output above." >&2
    wait "$BRIDGE_PID" || true
    exit 1
  fi
  if curl -sf "http://${BIND}/health" >/dev/null 2>&1; then
    break
  fi
  sleep 0.5
done

if ! curl -sf "http://${BIND}/health" >/dev/null 2>&1; then
  echo "error: bridge did not become ready on http://${BIND} within ${WAIT_SECS}s" >&2
  echo "Try: cargo run -p gcs_cli -- serve --bind ${BIND}" >&2
  exit 1
fi

echo
echo "Bridge ready. Open: ${UI_URL}"
echo

cd "$ROOT/gcs_app"
if [[ ! -d node_modules ]]; then
  echo "Installing UI deps (npm install)…"
  npm install
fi
export VITE_GCS_API="http://${BIND}"
exec npm run dev -- --host 127.0.0.1 --port 1420
