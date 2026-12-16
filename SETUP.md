# Setup

This file is for a developer or another agent setting up PDFXI on a Windows machine with Git; the whole setup plus a viewer launch is one line (the no-Git fallback below takes two).

## One line (PowerShell)

```powershell
git clone https://github.com/chucky747/pdfxi.git; cd pdfxi; powershell -NoProfile -ExecutionPolicy Bypass -File scripts/bootstrap.ps1; . .\scripts\env.ps1; powershell -NoProfile -ExecutionPolicy Bypass -File scripts/fetch-pdfium.ps1; cargo run -p pdfxi-app --bin pdfxi-ui --features ui,pdfium
```

## What each step does

- **Clone**: `git clone` downloads the repository and `cd pdfxi` enters it. This step needs Git; without it, use the no-Git fallback below.
- **Bootstrap**: `scripts/bootstrap.ps1` (default mode) installs or locates Git, Rust, the pinned GNU toolchain and a linker, sets the current-session PATH and persists the user PATH. It is idempotent; use `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/bootstrap.ps1 -Check` for a dry run that changes nothing.
- **Session environment**: `. .\scripts\env.ps1` dot-sources into the current session, so the later commands see it: it sets PATH (cargo, WinLibs, MinGit), `PDFIUM_PATH` when the pinned DLL is cached, and `CARGO_TARGET_DIR=target\integration` (the default lane).
- **PDFium**: `scripts/fetch-pdfium.ps1` caches the pinned PDFium under `%LOCALAPPDATA%\pdfxi\pdfium`. PDFium is the only pinned download outside the Rust crate registry; the first cargo build downloads crates from crates.io.
- **Run**: `cargo run` builds and opens the viewer. Open a PDF with `Ctrl+O`, or pass a path:
  `cargo run -p pdfxi-app --bin pdfxi-ui --features ui,pdfium -- document.pdf`

### No-Git fallback

If Git is missing and you cannot restart the line, download the source zip instead:

```powershell
iwr https://github.com/chucky747/pdfxi/archive/refs/heads/main.zip -OutFile pdfxi.zip; Expand-Archive pdfxi.zip .; cd pdfxi-main
```

Then run the same bootstrap, env, fetch and run steps:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/bootstrap.ps1; . .\scripts\env.ps1; powershell -NoProfile -ExecutionPolicy Bypass -File scripts/fetch-pdfium.ps1; cargo run -p pdfxi-app --bin pdfxi-ui --features ui,pdfium
```

## Check the build

- `cargo xtask verify` is the fast gate: formatting, clippy, workspace tests, `ui,pdfium` application tests, PDFium render tests, rustdoc and the feature-matrix check.
- `cargo xtask docs` checks that the required documentation pages exist and builds the mdBook (when mdBook is installed).
- `cargo xtask goal-verify --all` is the full end-condition gate.
- The CLI: `cargo build -p pdfxi-cli`, then `target\debug\pdfxi.exe --help` (or `target\integration\debug\pdfxi.exe` after `. .\scripts\env.ps1`).

## Notes

- Windows PowerShell 5.1 or PowerShell 7.
- No elevation is needed.
- No Adobe software is required or used.
- `rust-toolchain.toml` requests the current stable toolchain for the host platform; on Windows the bootstrap sets `x86_64-pc-windows-gnu` as the default host and `scripts/env.ps1` selects it.
- Re-running the one line is safe: bootstrap is idempotent, and fetch-pdfium reuses the cache (add `-Force` to refresh it).

## If something fails

- **cargo or gcc not found**: open a new terminal (bootstrap updates the user PATH), or re-run `scripts/bootstrap.ps1`.
- **PDFium load error**: re-run `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/fetch-pdfium.ps1`.
- **The viewer does not open**: run `cargo build -p pdfxi-app --bin pdfxi-ui --features ui,pdfium` and launch `pdfxi-ui.exe` from the build output directory directly to see the error (`target\integration\debug` after `. .\scripts\env.ps1`, otherwise `target\debug`).
- **Toolchain mismatch on Windows**: `rustup toolchain install stable-x86_64-pc-windows-gnu` and dot-source `scripts/env.ps1` (or run `scripts/bootstrap.ps1`).
