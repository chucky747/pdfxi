# Platform support

Owner decision 2026-12-23 ([ADR 0021](decisions/0021-macos-and-linux-releases.md)): PDFXI
also gets Linux and macOS packages, built with `scripts/package-unix.sh` and published as
described in [Publishing the Linux and macOS files](releases/unix.md). The table says
what is ready. These parts
use Windows components and are not available there: text recognition in the viewer, reading
aloud and the virtual PDF printer. Print uses the CUPS `lp` command and the default printer.

PDFXI is developed Windows-first. The canonical workspace host is Windows 11
x64 with the GNU toolchain selected by the Windows bootstrap and `scripts/env.ps1`.
`rust-toolchain.toml` requests stable for the host platform, so Linux and macOS
checkouts can run cargo without a Windows-only override.

| Platform | Build | Test | Notes |
|---|---|---|---|
| Windows x86_64 GNU | yes | yes | canonical development host; supported release target |
| Windows x86_64 MSVC | developer probe | not run | not a release target; no GitHub CI |
| Linux x86_64 | `.deb` package | workspace and viewer tests, installed package on Linux Mint 22.2 | needs glibc 2.39 (Mint 22, Ubuntu 24.04 or newer); see [0.1.17 evidence](evidence/T-0618/review.md) |
| macOS x86_64 and arm64 | `.dmg` package for each | x86_64 only, on macOS 14.8.9: workspace and viewer tests, command line, viewer starts | macOS 13 or newer; ad hoc signed, not notarized; the viewer window is not tested by hand yet and arm64 was never started, so support is not claimed; see [0.1.17 evidence](evidence/T-0618/review.md) |

Earlier Linux check on the MOM PC host (2026-12-16): Linux Mint 22.2,
x86_64, rustc/cargo 1.100.1, no `RUSTUP_TOOLCHAIN` override. The Windows-only
WIA scanner tests are gated `#[cfg(windows)]`. Evidence:
`docs/evidence/T-0555/linux-host-discovery.md` and `docs/evidence/T-0556/`.

macOS check result in the MOM PC VM (2026-12-16): macOS 14.8.9 (build 23J631),
x86_64, Xcode CLT 15.3, Rust/cargo 1.100.1. `cargo check --workspace
--all-targets` exit 0 (3m30s, one pre-existing dead_code warning); targeted
session save_as and CLI repeated-page/rotate tests each passed; `cargo test -p
pdfxi-cli --test cli pages_` exit 0 (20 passed, 0 failed). No PDFium dylib,
desktop viewer build/run, installer or signing test was performed, so this is a
developer source probe, not a supported desktop build. Evidence:
`docs/evidence/T-0555/macos-vm.md`.

## Local Linux check

The Windows-hosted `--target x86_64-unknown-linux-gnu` check reaches `ring`'s C
build script, which needs a Linux C toolchain. The verified local path is a
native check in the installed WSL Ubuntu environment against the same canonical
workspace:

```bash
wsl -d Ubuntu-24.04 -- bash -lc \
  'cd /mnt/d/Documents/opencode-work && \
   CARGO_TARGET_DIR=$PWD/target/linux-wsl cargo check --workspace --all-targets'
```

It compiles every crate and test target for Linux and catches `cfg`-gated and
pointer-width problems that a Windows-only build hides. See
`evidence/platform/T-0354.md` for the recorded output.

## Renderer and OCR boundaries

PDFium and Tesseract are loaded dynamically at runtime through `pdfium.dll`,
`pdfium.so`, or `libpdfium.dylib`, and a Tesseract sidecar binary discovered by
the host. The libraries compile without either present; a missing renderer
returns a typed error.

## Platform integration rows

PLAT-001, PLAT-004, PLAT-005, PLAT-006, and PLAT-007 are delivered as
host-agnostic library contracts. PLAT-002 is delivered as the cross-platform
build matrix above plus the local cross-target check. Windows-specific
registry, shell, and single-instance behaviour stays a host boundary and is
listed verbatim in the affected row notes.

Earlier owner decision, changed by ADR 0021: 2026-12-19 ([ADR 0020](decisions/0020-windows-x64-release-scope-and-plat-002-waiver.md)):
Windows x86_64 GNU was the only supported release target. The MOM PC VM (plus
this Windows 11 x64 host) is the only external test resource; no requirement
may depend on additional hosts, hosted CI, Windows Sandbox or a clean
non-administrator guest. `PLAT-002` stays `deferred` (P3) and is explicitly
waived as a release gate; `cargo xtask goal-verify --all` accepts a deferred P3
row only when its notes cite an existing ADR under `docs/decisions/`.
