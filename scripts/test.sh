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

  echo "==> SITL params get via gcs_cli"
  timeout --signal=INT 30 cargo run -q -p gcs_cli -- --connection tcpout:127.0.0.1:5760 params get RTL_ALT \
    | tee /tmp/gcs_param_out.txt
  grep -E "RTL_ALT =" /tmp/gcs_param_out.txt >/dev/null
  echo "PASS: params get RTL_ALT against SITL"

  echo "==> SITL mission upload-demo + download"
  timeout --signal=INT 60 cargo run -q -p gcs_cli -- mission clear >/dev/null
  timeout --signal=INT 60 cargo run -q -p gcs_cli -- mission upload-demo --alt-m 20 \
    | tee /tmp/gcs_mission_out.txt
  grep -E "upload complete|Mission \\(4 items\\)" /tmp/gcs_mission_out.txt >/dev/null
  echo "PASS: mission upload-demo against SITL"
fi

echo
echo "All requested tests passed."
