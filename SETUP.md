# Setup

This file is for a developer or another agent setting up PDFXI on a fresh Windows machine; the whole setup plus a viewer launch is one line.

## One line (PowerShell)

```powershell
git clone https://github.com/chucky747/pdfxi.git; cd pdfxi; powershell -NoProfile -ExecutionPolicy Bypass -File scripts/bootstrap.ps1; powershell -NoProfile -File scripts/fetch-pdfium.ps1; cargo run -p pdfxi-app --bin pdfxi-ui --features ui,pdfium
```

## What each step does

- **Clone**: `git clone` downloads the repository and `cd pdfxi` enters it.
- **Bootstrap**: `scripts/bootstrap.ps1` (default mode) installs or locates Git, Rust, the pinned GNU toolchain and a linker, sets the current-session PATH and persists the user PATH. It is idempotent; use `powershell -NoProfile -File scripts/bootstrap.ps1 -Check` for a dry run that changes nothing.
- **PDFium**: `scripts/fetch-pdfium.ps1` caches the pinned PDFium under `%LOCALAPPDATA%\pdfxi\pdfium`. After the clone, the network is used only here or if bootstrap must install a tool.
- **Run**: `cargo run` builds and opens the viewer. Open a PDF with `Ctrl+O`, or pass a path:
  `cargo run -p pdfxi-app --bin pdfxi-ui --features ui,pdfium -- document.pdf`

## Check the build

- `cargo xtask verify` is the fast gate: formatting, clippy, workspace tests, `ui,pdfium` application tests, PDFium render tests, rustdoc and the documentation check.
- `cargo xtask goal-verify --all` is the full end-condition gate.
- The CLI: `cargo build -p pdfxi-cli`, then `target\debug\pdfxi.exe --help`.

## Notes

- Windows PowerShell 5.1 or PowerShell 7.
- No elevation is needed.
- No Adobe software is required or used.
- `rust-toolchain.toml` pins the toolchain (`stable-x86_64-pc-windows-gnu`); rustup installs it automatically on first cargo use.
- Re-running the one line is safe: bootstrap is idempotent, and fetch-pdfium reuses the cache (add `-Force` to refresh it).

## If something fails

- **cargo or gcc not found**: open a new terminal (bootstrap updates the user PATH), or re-run `scripts/bootstrap.ps1`.
- **PDFium load error**: re-run `powershell -NoProfile -File scripts/fetch-pdfium.ps1`.
- **The viewer does not open**: run `cargo build -p pdfxi-app --bin pdfxi-ui --features ui,pdfium` and launch the executable under `target\debug` directly to see the error.
- **Toolchain mismatch**: `rustup toolchain install stable-x86_64-pc-windows-gnu`.