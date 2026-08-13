# Windows packaging

Ship path for a real desktop binary. **Do not cross-compile Tauri from WSL** — build on Windows or via GitHub Actions (`windows-latest`).

## What you get

| Artifact | Role |
|----------|------|
| `GCS Rust_…_x64-setup.exe` (NSIS) | Installable desktop UI (Tauri + WebView2) |
| `gcs_app.exe` | Portable app binary (also inside the installer) |
| `gcs_cli.exe` | CLI + HTTP bridge (`serve`) without the GUI |

## CI (recommended)

Workflow: [`.github/workflows/windows.yml`](../.github/workflows/windows.yml)

1. Push this repo to GitHub (already: `origin`).
2. Actions → **Windows packaging** → **Run workflow**.
3. Download artifacts:
   - `gcs_cli-windows-x64` → `gcs_cli.exe`
   - `gcs_app-windows-x64` → NSIS setup +/or `gcs_app.exe`

Tagged releases:

```bash
git tag v0.1.0
git push origin v0.1.0
```

That run also opens a **draft GitHub Release** with the Tauri installer attached.

## Build on a Windows machine

Prerequisites:

- [Rust](https://rustup.rs/) (MSVC toolchain: `stable-x86_64-pc-windows-msvc`)
- [Node.js 20+](https://nodejs.org/)
- Visual Studio Build Tools (C++ workload) — rustup usually prompts
- WebView2 Runtime (preinstalled on recent Windows 10/11; otherwise [Evergreen Bootstrapper](https://developer.microsoft.com/microsoft-edge/webview2/))

```powershell
# CLI
cargo build --release -p gcs_cli
# → target\release\gcs_cli.exe

# Desktop UI
cd gcs_app
npm ci
npm run tauri build
# → src-tauri\target\release\bundle\nsis\*.exe
```

Connect to SITL the same way as elsewhere (`tcpout:127.0.0.1:5760` if SITL is reachable from Windows, or a serial radio `serial:COM3:57600`).

## Notes

- Browser + `gcs_cli serve` remains the day-to-day path on WSL.
- NSIS is configured for **current-user** install (no admin required).
- Code signing is not configured yet; Windows SmartScreen may warn on first run until you sign builds.
