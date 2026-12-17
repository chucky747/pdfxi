# T-0556 — portable toolchain pin and Windows-only WIA tests

Date: 2026-12-16. Fixes BUG-139 (`mxqozli8-9-cpe7wi`) and BUG-140
(`mxqozljc-f-h8ougz`) found on the Mom PC Linux host (T-0555).

## Cause

- `rust-toolchain.toml` pinned the full channel `stable-x86_64-pc-windows-gnu`.
  rustup rejects a target-triple channel on a non-Windows host, so plain
  `cargo check` failed on Linux with `target tuple in channel name`.
- Two CLI scanner tests invoke PowerShell and require Windows (`create_scan_acquires_pages_from_the_wia_sidecar`
  and `create_scan_reports_a_missing_scanner_as_a_hardware_error`) but had no
  platform gate, so the Linux `pages_` selection failed on the first one.

## Fix

- `rust-toolchain.toml`: `channel = "stable"` (host-native), with the Windows
  GNU host selected by `scripts/env.ps1` (`RUSTUP_TOOLCHAIN`) and the Windows
  bootstrap (`rustup set default-host x86_64-pc-windows-gnu`). Docs updated in
  `SETUP.md` and `docs/PLATFORMS.md`.
- `crates/pdfxi-cli/tests/cli.rs`: both WIA scanner tests are `#[cfg(windows)]`.
- Local Windows check: `cargo fmt --all --check`, `cargo xtask docs`,
  `cargo clippy -p pdfxi-cli --all-targets -- -D warnings` exit 0; `create_scan_`
  4 passed; `pages_` 21 passed. `scripts/bootstrap.ps1 -Check` PASS. Logs:
  `docs/evidence/T-0556/checks.log`.
- Linux verification on the MOM PC host (MintLinux-OptiPlex-7040, Linux Mint
  22.2, x86_64, rustc/cargo 1.100.1) with the updated tree (`pdfxi3.tar.gz`,
  sha256 `27b397dfdfb45bec361677f820dddcf35fb89608d0986b12e879f7e2ec0d1f17`,
  extracted to `/home/brajam/pdfxi-platform/current3`):
  - `grep -n '^channel = "stable"' current3/rust-toolchain.toml` matched line 5.
  - Plain default cargo (no `RUSTUP_TOOLCHAIN` override, login shell):
    `env -u RUSTUP_TOOLCHAIN CARGO_TARGET_DIR=/home/brajam/pdfxi-platform/target-current3 cargo check --workspace --all-targets`
    exit 0 (1m12s; 40.27s incremental re-run), log
    `/home/brajam/pdfxi-platform/evidence/current3-linux-check.log`.
  - `cargo test -p pdfxi-cli --test cli pages_` exit 0, 20 passed, 0 failed
    (the two `#[cfg(windows)]` WIA scanner tests are not compiled on Linux);
    log `evidence/current3-pages.log`.
  - `cargo test -p pdfxi-document --test session save_as_preserves_external_changes_to_the_open_file`
    exit 0 (1 passed); `cargo test -p pdfxi-cli --test cli pages_repeated_targets_do_not_expand_to_every_page`
    exit 0 (1 passed).
  - Both WIA tests in the source carry `#[cfg(windows)]` around lines 7765 and
    7819.
