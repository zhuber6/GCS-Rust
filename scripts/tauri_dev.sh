#!/usr/bin/env bash
# Launch the native Tauri app (Linux desktop). Prefer ./scripts/ui_browser.sh for day-to-day UI.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT/gcs_app"
exec npm run tauri dev
