#!/usr/bin/env bash
# Unit / integration test harness for gcs_rust.
#
# Default: fast tests only (no Docker SITL required).
# Optional: GCS_SITL_TEST=1 also runs live SITL checks (starts SITL if needed).
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

echo "==> cargo fmt --check"
cargo fmt --all -- --check

echo "==> cargo clippy (-D warnings)"
cargo clippy -p gcs_core -p gcs_cli --all-targets -- -D warnings

echo "==> cargo test --workspace"
cargo test --workspace

if [[ "${GCS_SITL_TEST:-}" == "1" ]]; then
  echo "==> SITL smoke (GCS_SITL_TEST=1)"
  "$ROOT/scripts/sitl_smoke.sh"

  echo "==> SITL ignored integration test"
  GCS_SITL_TEST=1 cargo test -p gcs_core --test sitl_vehicle -- --ignored --nocapture

  echo "==> SITL mode command via gcs_cli (GUIDED)"
  timeout --signal=INT 20 cargo run -q -p gcs_cli -- --connection tcpout:127.0.0.1:5760 mode GUIDED \
    | tee /tmp/gcs_mode_out.txt
  grep -E "sent SET_MODE GUIDED|mode=GUIDED|COMMAND_ACK" /tmp/gcs_mode_out.txt >/dev/null
  echo "PASS: mode GUIDED command path exercised against SITL"
fi

echo
echo "All requested tests passed."
