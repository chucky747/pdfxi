# PDFXI

> **Quick start for agents and developers:** paste this into PowerShell to set up the repo and launch the viewer:
> `git clone https://github.com/chucky747/pdfxi.git; cd pdfxi; powershell -NoProfile -ExecutionPolicy Bypass -File scripts/bootstrap.ps1; . .\scripts\env.ps1; powershell -NoProfile -ExecutionPolicy Bypass -File scripts/fetch-pdfium.ps1; cargo run -p pdfxi-app --bin pdfxi-ui --features ui,pdfium`
> Full setup, tests and troubleshooting: [SETUP.md](SETUP.md).

PDFXI is a clean-room, Rust-native remake of the Adobe Acrobat XI Pro feature
set. It is organised as a headless core, feature libraries, a command-line
binary (`pdfxi`), and a native desktop viewer (`pdfxi-ui`). It uses no Adobe
code, assets, services, or trademarks, and normal operation needs no network
access.

## Status

The [feature matrix](docs/features.toml) records **146 rows: 142 verified,
3 replaced and 1 deferred**. Under
[ADR 0009](docs/decisions/0009-feature-status-honesty.md), `verified` means the
capability runs on real document bytes and an end user can reach it through the
viewer or the CLI. `library` means a tested byte-level implementation with no
caller; `model` means an in-memory model, plan, or host-boundary stub.

Windows x64 is the supported release target. macOS and Linux builds
(PLAT-002) remain deferred. Full verification requires every row to be
verified or replaced under [AC-04](docs/GOAL.md). See the
[remaining platform work](orchestration/blockers/T-0553.md).

What works end to end today:

- **Viewer**: an empty Home screen; opening real PDFs through the native file
  picker, drag-and-drop, or a path argument; tabs; real page thumbnails; page
  navigation; zoom, fit page/width, actual size, and view rotation; find over
  the document's extracted text; light/dark/follow-system theme and Windows or
  macOS window controls persisted to `%APPDATA%\PDFXI\settings.toml`; and a
  dismissible error banner. The viewer can open password-protected PDFs
  but cannot save an encrypted session.
- **CLI**: examples include `info`, `text`, `pages rotate`, `pages crop`,
  `create text`, `create image`, `repair`, `export tagged`, `preflight`, and
  `marks`.
- **Packaging**: a GUI-subsystem executable with icon, version resource, and
  DPI manifest; pinned PDFium bundled next to the executable; a portable zip
  and a per-user Inno Setup installer with an uninstall entry.

Check the `host` and `notes` fields in the matrix before relying on a
capability. A command-line feature may have no viewer control.

## Install and run (Windows, user scope)

```powershell
# Pinned PDFium for tests and packaging
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/fetch-pdfium.ps1

# Viewer and CLI
cargo build --release -p pdfxi-app --bin pdfxi-ui --features ui,pdfium
cargo build --release -p pdfxi-cli

# Portable zip, plus the installer when Inno Setup's ISCC.exe is available
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/package.ps1 -SkipBuild
```

Artefacts are written under `target/package/`:

- `pdfxi-setup-0.1.16-windows-x86_64.exe` - per-user installer;
- `pdfxi-portable-0.1.16-windows-x86_64.zip` - portable payload.

See the [0.1.16 build record](docs/evidence/release/T-0547.md).

The installer needs no elevation and creates a Start Menu group, an optional
desktop icon, and an uninstall entry under
`HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall`. The portable
archive can be extracted and run directly; keep `pdfium.dll` next to
`pdfxi-ui.exe`.

The renderer loads PDFium from the executable's directory in release builds
(developer builds also honour `PDFIUM_PATH` and
`%LOCALAPPDATA%\pdfxi\pdfium\bin`). Documents larger than 2 GiB are rejected.

The recorded 0.1.16 release build uses a local self-signed certificate, not a
publicly trusted publisher certificate; a fresh package build on a machine
without that certificate is unsigned. Windows may warn on other machines.

The full procedure, including uninstall and the resource-compiler note, is in
[Installing PDFXI](docs/book/src/install.md).

### Using the viewer

- **Open a PDF** or `Ctrl+O` opens the native picker; several files become tabs.
- Drag one or more PDFs from Explorer onto the window.
- `pdfxi-ui.exe <file.pdf>` opens that document.
- The gear menu sets Light/Dark/Follow system and Windows/macOS window controls;
  `--light`, `--dark`, and `--controls=windows|macos` override them for one run
  without being saved.

See [Desktop viewer](docs/book/src/gui.md) for the tool panels,
[comments](docs/book/src/comments.md) and [printing](docs/book/src/open-save-print.md).

### CLI

```powershell
pdfxi --help
pdfxi info document.pdf
pdfxi text document.pdf
pdfxi create text notes.txt out.pdf
```

See [`docs/CLI.md`](docs/CLI.md) for the full command reference.

## Build and verify

```powershell
.\scripts\bootstrap.ps1
cargo xtask verify
cargo xtask docs
```

`cargo xtask verify` runs formatting, clippy with `-D warnings`, the workspace
tests, the `ui,pdfium` application tests, the PDFium render tests, rustdoc, and
the documentation check. It also fails when a cited feature test does not
exist. It requires PDFium; `scripts/fetch-pdfium.ps1` installs the pinned copy.

`cargo xtask goal-verify --all` checks the integrated workspace. See the
platform exception under [Status](#status) before interpreting its result.

The project is developed by an asynchronous multi-agent orchestra in one
canonical workspace. Read [`RULES.md`](RULES.md) before contributing.

## Documentation

- [Installing PDFXI](docs/book/src/install.md)
- [Desktop viewer](docs/book/src/gui.md)
- [Plan](docs/PLAN.md)
- [Architecture](docs/ARCHITECTURE.md)
- [Feature matrix](docs/FEATURES.md)
- [Feature status decision (ADR 0009)](docs/decisions/0009-feature-status-honesty.md)
- [Platforms](docs/PLATFORMS.md)
- [Orchestration](docs/ORCHESTRATION.md)
- [Testing](docs/TESTING.md)

## License

Original code is dual-licensed under MIT or Apache-2.0. Third-party components
retain their own licenses; see `NOTICE`. PDFXI is not affiliated with Adobe.
