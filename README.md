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
3 replaced and 1 deferred**. Of the verified rows, 40 are viewer features and
102 are command-line features. Under
[ADR 0009](docs/decisions/0009-feature-status-honesty.md), `verified` means the
capability runs on real document bytes and an end user can reach it through the
viewer or the CLI. `library` means a tested byte-level implementation with no
caller; `model` means an in-memory model, plan, or host-boundary stub.

Windows x64 is the main release target. By owner decision 2026-12-23
([ADR 0021](docs/decisions/0021-macos-and-linux-releases.md)) PDFXI also gets
Linux and macOS packages. [Platform support](docs/PLATFORMS.md) says what is ready
and tested on each. PLAT-002 stays deferred until both are proven, under the waiver in
[ADR 0020](docs/decisions/0020-windows-x64-release-scope-and-plat-002-waiver.md). Under
[AC-04](docs/GOAL.md), `goal-verify --all` accepts a deferred P3 row whose
notes cite an existing owner-waiver ADR; every other row stays verified or
replaced. See the [remaining platform work](orchestration/blockers/T-0553.md).

What works end to end today:

- **Viewer**: an empty Home screen; opening real PDFs through the native file
  picker, drag-and-drop, or a path argument; tabs; real page thumbnails; page
  navigation; zoom, fit page/width, actual size, and view rotation; find over
  the document's extracted text; light/dark/follow-system theme and Windows or
  macOS window controls persisted to `settings.toml` in
  the user's PDFXI settings folder (`%APPDATA%\PDFXI` on Windows); and a
  dismissible error banner. The viewer can open password-protected PDFs
  but cannot save an encrypted session.
- **Viewer tools**: Edit, Organize, Combine, Export, Convert to PDF, Protect,
  Redact, Sanitize, Print, text recognition, forms, comments, certificate
  signing and an optional AI Assistant that uses your own OpenCode service.
  Comments can be shared through a file in a folder you choose.
- **CLI**: examples include `info`, `text`, `pages rotate`, `pages crop`,
  `create text`, `create image`, `repair`, `export tagged`, `preflight`, and
  `marks`.
- **Packaging**: a GUI-subsystem executable with icon, version resource, and
  DPI manifest; pinned PDFium bundled next to the executable; a per-user Inno
  Setup installer with an uninstall entry. GitHub release publication is
  installer-only (no archive asset).

Check the `host` and `notes` fields in the matrix before relying on a
capability. A command-line feature may have no viewer control.

### In 0.1.17 (Linux and macOS), not yet in a Windows release

The newest Windows release is 0.1.16.
[0.1.17](https://github.com/chucky747/pdfxi/releases/tag/v0.1.17) for Linux and
macOS also has a redesigned viewer and fixes for 81 findings from a review of the whole app. The most important ones:

- Convert, Combine, Export, Extract, Split and Remove protection never silently
  replace an existing file.
- Print sends only the selected pages. Recognized text lands on the scan on
  cropped and rotated pages. A returned signature closes only its own request.
- Shared reviews merge comments instead of overwriting another reviewer's.
- Panels and menus stay inside small windows, and an action that failed or
  could not be saved says so.

The [review summary](docs/evidence/TASK-143/summary.md) lists every fix with its
commit, evidence and known limits. To use these changes on Windows now, build from source.

**Redact in Windows 0.1.16 can leave text in the file and still say "clean".** Search the
redacted copy for the removed words before you share it. The fix is in 0.1.17.

## Install on Linux or macOS

Download [PDFXI 0.1.17](https://github.com/chucky747/pdfxi/releases/tag/v0.1.17).
[Installing PDFXI](docs/book/src/install.md#linux-and-macos) has the steps, the
system versions and what is not available there yet. `bash scripts/package-unix.sh`
builds the package for the system it runs on.

## Install and run (Windows, user scope)

A published Windows release uses the installer-only preparation process in
[Release preparation](docs/releases/windows.md). At GitHub publication the
release contains exactly the setup executable, its `.sha256` sidecar and the
sanitized `manifest.json`; no portable archive or other-OS asset is produced,
staged or uploaded. Every publication requires the safeguards in
[Publication safeguards and recovery](docs/releases/publication.md): complete
verification, accepted Windows installer evidence, fuzz evidence, required CI
and explicit owner approval.

To install a published release, download the setup EXE, sidecar and manifest,
verify the hash, and run the per-user installer:

```powershell
Get-FileHash .\pdfxi-setup-0.1.16-windows-x86_64.exe -Algorithm SHA256
Get-Content .\pdfxi-setup-0.1.16-windows-x86_64.exe.sha256
.\pdfxi-setup-0.1.16-windows-x86_64.exe
```

For local development, prepare PDFium and the release binaries with the
locked toolchain, then run the installer-only release preparation:

```powershell
# Pinned PDFium for tests and packaging
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/fetch-pdfium.ps1

# Read-only release preflight (requires clean main and Inno Setup 6)
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/release.ps1

# After checking the displayed commit, build an installer-only candidate:
$sha = git rev-parse HEAD
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/release.ps1 -Prepare -Commit $sha -OutputDir "target/integration/release-$sha"
```

The prepared directory contains:

- `pdfxi-setup-0.1.16-windows-x86_64.exe` - per-user installer;
- `pdfxi-setup-0.1.16-windows-x86_64.exe.sha256` - installer checksum;
- `manifest.json` - sanitized payload manifest matching `staging\`.

See the [0.1.16 host qualification evidence](docs/evidence/T-0570/review.md)
for the current installer test record; this is preparation evidence, not
publication approval.

The installer needs no elevation and creates a Start Menu group, an optional
desktop icon, and a per-user uninstall entry under
`HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall`. Uninstall removes
the application payload and shortcuts while preserving user documents and
`%APPDATA%\PDFXI` settings; other files left in the application folder also
survive. The developer `scripts/package.ps1` also creates a local portable zip
for development, but that archive is never uploaded to GitHub and is not part
of the approved release scope.

The renderer loads PDFium from the executable's directory in release builds
(developer builds also honour `PDFIUM_PATH` and
`%LOCALAPPDATA%\pdfxi\pdfium\bin`). Documents larger than 2 GiB are rejected.

PDFXI 0.1.16 is published `NotSigned`: no publicly trusted code-signing
certificate is available, and a locally generated self-signed certificate is
not a publicly trusted publisher certificate. Windows SmartScreen may warn on
other machines; verify the downloaded installer against its `.sha256` sidecar
and `manifest.json` before running it. Published release notes state the actual
signature status (`NotSigned`).

The full procedure, including uninstall and recovery, is in
[Installing PDFXI](docs/book/src/install.md) and
[Publication safeguards and recovery](docs/releases/publication.md).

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

`cargo xtask goal-verify --all` checks the integrated workspace, including the
ADR-backed P3 waiver for `PLAT-002` under [AC-04](docs/GOAL.md). See the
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
