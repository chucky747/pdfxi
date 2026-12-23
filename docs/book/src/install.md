# Installing PDFXI

PDFXI `0.1.18` is a Windows x64 build. The published delivery form is the
per-user Inno Setup installer. The 0.1.18 release contains only the installer,
its `.sha256` sidecar and the sanitized `manifest.json`; no portable archive or
other-OS asset is produced, staged or uploaded. The 0.1.18 release is published
`NotSigned` (no publicly trusted certificate is available), so Windows may
warn; verify the sidecar before running it. Read
[Signing and trust](#signing-and-trust) and
[Publication safeguards and recovery](../../releases/publication.md) before
running or distributing a build. Owner decision 2026-12-19
([ADR 0020](../../decisions/0020-windows-x64-release-scope-and-plat-002-waiver.md))
limits external test resources to the Windows 11 x64 host and the MOM PC VM.

PDFXI `0.1.17` is a separate release for [Linux and macOS](#linux-and-macos).

## Linux and macOS

Download the file for your system and its `.sha256` file from the
[0.1.17 release](https://github.com/chucky747/pdfxi/releases/tag/v0.1.17).

**Linux Mint 22, Ubuntu 24.04 or newer (x86_64)**

```bash
sha256sum -c pdfxi_0.1.17_amd64.deb.sha256
sudo apt install ./pdfxi_0.1.17_amd64.deb
```

PDFXI then appears in the menu under Office, and `pdfxi` works in a terminal. Remove it
with `sudo apt remove pdfxi`. Settings are in `~/.config/PDFXI`.
The `.deb` has no cryptographic signature: check the download with the `.sha256` file
above, which is what the first command does.

**macOS 13 or newer**

Use the `x86_64` file on an Intel Mac and the `arm64` file on Apple Silicon. Only the
Intel file was tested, on macOS 14.

```bash
shasum -a 256 -c PDFXI-0.1.17-macos-x86_64.dmg.sha256
```

Open the disk image and drag PDFXI to Applications. The app has no Apple Developer
signature, so macOS blocks the first start. Open **System Settings > Privacy &
Security**, choose **Open Anyway**, type your Mac password, and choose **Open**. The
command-line tool is
`/Applications/PDFXI.app/Contents/MacOS/pdfxi`.

Not available on these systems yet: text recognition in the viewer, reading aloud and the virtual
PDF printer. Print sends the pages to the default printer. On macOS, open files from
inside PDFXI or by dragging them onto the window; double-clicking in Finder does not
work yet.

To build a package yourself, run `bash scripts/package-unix.sh` on that system. On
Linux this was done with Rust, `curl`, `build-essential`, `pkg-config`, `libgtk-3-dev`,
`libxkbcommon-dev` and `libwayland-dev` installed.

## Installer

The installer-only candidate is built by `scripts/release.ps1 -Prepare` from a
clean pinned commit with Inno Setup 6's `ISCC.exe` and the locked toolchain.
The output directory contains:

```text
pdfxi-setup-0.1.18-windows-x86_64.exe
pdfxi-setup-0.1.18-windows-x86_64.exe.sha256
manifest.json
staging\   (private; never upload or redistribute)
```

Verify a download before running it:

```powershell
Get-FileHash .\pdfxi-setup-0.1.18-windows-x86_64.exe -Algorithm SHA256
Get-Content .\pdfxi-setup-0.1.18-windows-x86_64.exe.sha256
```

The two hashes must match, the sidecar must name the installer, and
`manifest.json` must match the `staging\manifest.json` in the frozen candidate.

It installs **for the current user only** (`PrivilegesRequired=lowest`): no
elevation, no UAC prompt, no machine-wide files.

- Default location: `%LOCALAPPDATA%\Programs\PDFXI`.
- Start Menu group **PDFXI**, with the viewer and an uninstall entry.
- A desktop icon is offered as a task (selected once, not forced).
- An optional "Open with" entry can be added. The installer does not claim the
  `.pdf` default handler.
- An uninstall entry is written under
  `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall`.
- After installation the viewer can be launched from the wizard or the
  shortcut.

The installed payload is the same file set staged by the release build:
`pdfxi-ui.exe`, `pdfxi.exe`, `pdfium.dll`, `pdfium-licenses\`, `LICENSE`,
`NOTICE`, `README.md`, `THIRD_PARTY.md`, `deny.toml`, `manifest.json`, and
`install.ps1`.

### Uninstall

Use **Settings > Apps > PDFXI > Uninstall**, the Start Menu uninstall entry, or
`unins000.exe` in the installation directory. The uninstaller removes the
application payload and the shortcuts it created. It uses `dirifempty` for the
application folder, so other files you placed there survive; it does **not**
remove `%APPDATA%\PDFXI`, so viewer settings survive a reinstall. Delete that
folder yourself to reset the viewer.

If an older uninstaller is broken (the 0.1.2 setup's uninstaller exits 1 after a
portable overlay), run the checked-in recovery script:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\uninstall.ps1
```

It removes only `%LOCALAPPDATA%\Programs\PDFXI`, the matching HKCU uninstall
entry, and shortcuts that point into that directory. Add `-RemoveSettings` to
delete `%APPDATA%\PDFXI` as well.

## Local packaging and release scope

The developer command `scripts/package.ps1` can still create a local portable
zip for development:

```text
target/package/pdfxi-portable-0.1.18-windows-x86_64.zip
```

That archive is a development convenience only. **Never upload it or any other
archive to a GitHub release.** The approved release scope is Windows x64
installer-only: the setup EXE, its `.sha256` sidecar and `manifest.json`.
Release creation, approval, draft recovery and rollback are documented in
[Publication safeguards and recovery](../../releases/publication.md) and
[Release preparation](../../releases/windows.md).

## Where PDFium comes from

PDFium is not built by this project. The Windows x64 binary is pinned and
fetched by `scripts/fetch-pdfium.ps1`:

| Item | Value |
|---|---|
| Release tag | `chromium/8165` (PDFium 160.0.8165.0) |
| Asset | `pdfium-win-x64.tgz` from `bblanchon/pdfium-binaries` |
| Archive check | SHA-256 pinned in `scripts/fetch-pdfium.ps1`; mismatch fails closed |
| Cache | `%LOCALAPPDATA%\pdfxi\pdfium\bin\pdfium.dll` by default |
| Licence | BSD-3-Clause (PDFium) plus wrapper notices, shipped in `pdfium-licenses\` |

The script does not use `releases/latest`, does not download an unhashed
archive, and does not modify `Path` or any other persistent environment
variable.

### Loading policy

- **Release builds** load `pdfium.dll` from the directory of the running
  executable only. There is no search of the current directory, `Path`, or an
  environment variable, which prevents DLL planting next to a document.
- **Developer builds** additionally accept `PDFIUM_PATH` and the per-user cache
  above, so tests and `cargo xtask verify` work without copying the DLL.
- Packaging verifies the DLL hash and fails if the bundled copy does not match
  the pin. `pdfium.dll` is third-party and is shipped unmodified, not signed.

PDFium also enforces the input size cap: a document larger than 2 GiB is
rejected before it is loaded. The same cap applies in the viewer and in the
library.

## Signing and trust

A freshly prepared build without a signing certificate is **unsigned**
(`NotSigned`). **The 0.1.18 release is published `NotSigned`**: no publicly
trusted code-signing certificate is available. To request signing, set
`PDFXI_SIGN_THUMBPRINT` to a certificate thumbprint in the current user's
certificate store before preparation; signing or verification failure stops the
build. The repository also includes `scripts/new-signing-cert.ps1` and
`scripts/trust-signing-cert.ps1` for a local self-signed development certificate
(`CN=PDFXI Local Build, O=PDFXI`).

- A local self-signed publisher is **not a publicly trusted one**. Other
  machines do not trust the certificate, and Windows SmartScreen can still warn
  there.
- A public OV/EV code-signing certificate is still required for public trust;
  see `orchestration/blockers/T-0202-code-signing.md`.
- Published release notes must state the actual signing status; never imply
  public trust or that Windows will not warn.
- `pdfium.dll` stays unsigned by design; it is shipped byte-identical to the
  pinned upstream archive.

Verify a download against the `.sha256` sidecar or `manifest.json`, and check
`Get-AuthenticodeSignature` to see the recorded status (`Valid` only when the
signing certificate is trusted on that machine; otherwise `NotSigned` or an
untrusted-certificate status).

## Build from source

Prerequisites: the pinned stable Rust toolchain from `rust-toolchain.toml`
(with `rustfmt` and `clippy`), PowerShell 7 or Windows PowerShell, and a working
Windows linker.

```powershell
# 1. Pinned PDFium for tests and the packaged viewer
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/fetch-pdfium.ps1

# 2. Viewer and CLI
cargo build --release -p pdfxi-app --bin pdfxi-ui --features ui,pdfium
cargo build --release -p pdfxi-cli

# 3. Developer local package (creates a local zip; not a GitHub release asset)
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/package.ps1 -SkipBuild
```

`-ExecutionPolicy Bypass` is ignored when an administrator enforces
MachinePolicy/UserPolicy; in that case use `pwsh -Command` or ask the
administrator for an exception.

`scripts/package.ps1` without `-SkipBuild` builds the workspace first. Set
`ISCC_PATH` if Inno Setup is installed somewhere the script does not find it;
without `ISCC.exe` the portable zip is still produced and the installer step is
skipped with a message.

The viewer binary has no console window in release builds. On a startup failure
it writes to `%LOCALAPPDATA%\PDFXI\logs\pdfxi-ui.log` and shows a message box.

### Resource compiler

The icon, VERSIONINFO resource, and per-monitor-v2 manifest are embedded by
`crates/pdfxi-app/build.rs` through a Windows resource compiler, normally
`windres` from the GNU toolchain. No resource crate is used.

- If no resource compiler is found, the build still succeeds with a warning,
  but the executable has no icon, version resource, or manifest.
- `scripts/package.ps1` rejects such an executable, so a package cannot silently
  ship an unversioned binary.
- `PDFXI_RC` can point at a specific resource compiler.

On Windows, only the `x86_64-pc-windows-gnu` target has been packaged. The MSVC
toolchain is tested but not packaged.

## Verify a build

```text
cargo xtask verify          # fmt, clippy, tests, docs; includes ui,pdfium tests
cargo xtask docs            # documentation page presence check
```

`cargo xtask verify` requires PDFium. It checks `PDFIUM_PATH`, the per-user
cache, the workspace root, the current directory, and `Path`, and fails with a
message pointing at `scripts/fetch-pdfium.ps1` when none is present.

See the [feature matrix](../../FEATURES.md) for supported features and
the [0.1.16 build record](../../evidence/release/T-0547.md) for the packaged
viewer. A Windows package does not establish macOS or Linux support.
