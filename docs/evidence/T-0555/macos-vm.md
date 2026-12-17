# T-0555 — macOS 14 VM on MOM PC

Card `mxqkzqnt-5n-5rlshg`. Date: 2026-12-16. Remote host:
`MintLinux-OptiPlex-7040` (Linux Mint 22.2); Swarm node `Mom PC`. Work under
`/home/brajam/pdfxi-platform` only; ACCTledger untouched; no subagents.

## Setup

- Reused the prior session's documented `dockurr/macos` 3.12 container pattern
  (QEMU/KVM, VNC `127.0.0.1:15900`, noVNC `127.0.0.1:18016`), fresh disk under
  `~/pdfxi-platform/.artifacts/vms/macos` (64G disk, 5G RAM, 3 cores).
- Disk Utility erased the 68.7 GB VirtIO disk as APFS/GUID (`Untitled`);
  Recovery installed macOS 14 Sonoma. First installer phase completed and the
  guest rebooted into the second boot phase (progress bar, active disk I/O).
- Setup Assistant completed (English/US, Apple ID skipped, Location Services
  off, analytics off, Light appearance): guest user `accttester` (full name
  "ACCT Tester", password stored only in the prior session's secret helper).
- Guest state: **macOS 14.8.9, build 23J631, x86_64**. Terminal works (`sw_vers`,
  `uname -m`); guest-to-host HTTP works: `curl
  http://192.168.0.242:18083/current3/rust-toolchain.toml` returns 200.
- Host HTTP server on port 18083 serves `~/pdfxi-platform` (source `current3`
  and archive `pdfxi3.tar.gz`, sha256
  `27b397dfdfb45bec361677f820dddcf35fb89608d0986b12e879f7e2ec0d1f17`), plus the
  upload endpoint used by the guest runner.

## Progress / evidence on the host

- Installation: `evidence/macos-current-01.png` (Recovery), `macos-05`–`08`
  (erase), `macos-12`–`22` (Reinstall progress), `macos-followup-*` (phase 1),
  `macos-poll2-*` (second boot phase; `macos-poll2-summary.log`).
- Setup Assistant: `evidence/macos-setup-*.png` (country, language, Apple ID
  skip, account filled, location off, analytics off, Light), desktop and
  Terminal checks `macos-desktop-*.png`, `macos-terminal-swift-*.png`,
  `macos-setup-summary.log`.
- Jobs: `job_mxqparbt8eyjsy` (booted Recovery, timed out), `job_mxqqiai8jrv6wx`
  (erased disk and started installer; also verified Linux T-0556 fixes),
  `job_mxqqwfysb2dqiq` (phase 1 polling), `job_mxqru12367oz65` (second boot
  phase progress), `job_mxqsj6lmnmvqjf` (Setup Assistant to desktop),
  `job_mxqt01jlvg72bx` (guest CLT/Rust/source and cargo check),
  `job_mxqtlfmjta1gry` (guest targeted tests, completed),
  `job_mxqtxil4qkcc49` and `job_mxqu01eev2t54m` (evidence readback and cleanup).

## Guest toolchain and cargo check

- Xcode Command Line Tools 15.3 installed (the 16.2 label was not offered by
  `softwareupdate --list`); `xcode-select -p` returns
  `/Library/Developer/CommandLineTools`; `cc --version` is Apple clang 15.0.0.
- Rust installed via rustup minimal/stable: `cargo 1.100.1`,
  `rustc 1.100.1`, active toolchain `stable-x86_64-apple-darwin`.
- Source fetched in guest from the host HTTP server:
  `/Users/accttester/pdfxi3.tar.gz` sha256 matches `27b397df…`, extracted to
  `/Users/accttester/pdfxi`; `rust-toolchain.toml` requests `stable`.
- Guest `CARGO_TARGET_DIR=/Users/accttester/pdfxi-target CARGO_BUILD_JOBS=2
  cargo check --workspace --all-targets` finished in 3m30s with exit 0
  (one pre-existing `dead_code` warning in pdfxi-app lib-test).
- Host evidence: `evidence/macos-build-summary-2026-12-16.txt`,
  `evidence/macos/uploads/macos-check.log` and stage logs,
  `evidence/macos-build-*.png` screenshots.

## Guest targeted tests (job `job_mxqtlfmjta1gry`)

An adapted runner `.artifacts/tools/guest/run-macos-tests.sh` set
`CARGO_TARGET_DIR=/Users/accttester/pdfxi-target`, `CARGO_BUILD_JOBS=2` and the
cargo PATH, then ran in `/Users/accttester/pdfxi`:

| Command (guest) | Exit | Result |
|---|---:|---|
| `cargo check --workspace --all-targets` | 0 | cached, finished 1.46s |
| `cargo test -p pdfxi-document --test session save_as_preserves_external_changes_to_the_open_file` | 0 | 1 passed, 0 failed (7 filtered out) |
| `cargo test -p pdfxi-cli --test cli pages_repeated_targets_do_not_expand_to_every_page` | 0 | 1 passed, 0 failed (286 filtered out) |
| `cargo test -p pdfxi-cli --test cli pages_rotate_writes_rotation_on_the_selected_page` | 0 | 1 passed, 0 failed (286 filtered out) |
| `cargo test -p pdfxi-cli --test cli pages_` | 0 | 20 passed, 0 failed, 0 ignored (267 filtered out) |

The two `#[cfg(windows)]` WIA scanner tests are excluded on macOS as expected;
no macOS-specific failure or compile/link issue occurred. Versions logged by
the runner: macOS 14.8.9 (23J631) x86_64, Apple clang 15.0.0, cargo/rustc
1.100.1.

Evidence on the Mom PC host under `~/pdfxi-platform/`:
`evidence/macos/uploads/macos-cargo-check.log` (sha256 `6a1099de…`),
`macos-test-session-save-as.log` (`046c6802…`), `macos-test-cli-repeated.log`
(`8d655df6…`), `macos-test-cli-rotate.log` (`f5de4212…`),
`macos-test-cli-pages-all.log` (`9357e31b…`), `macos-summary.txt`
(`18041976…`), `macos-tests-run.log` (`5890edbd…`), and
`evidence/macos-tests-summary.log` (sha256 `5ef947e2…`); Terminal screenshots
`evidence/macos-build-*.png`, `evidence/macos-setup-*.png`,
`evidence/macos-terminal-*.png`.

## Scope decision (card `mxql0304-5r-a8w7c6`)

Windows x86_64 GNU remains the only supported build and release target for
0.1.16. Linux and macOS are verified as developer source checks plus scoped
tests on the MOM PC host/VM; no Linux/macOS desktop viewer build, PDFium
runtime, installer or signing check was performed and no user support is
claimed. PLAT-002 therefore stays deferred under AC-04; row notes and
`docs/PLATFORMS.md` record these probe results. See also
`docs/evidence/T-0555/swarm-dispatch.md` (BUG-138) and
`docs/evidence/T-0555/linux-host-discovery.md`.

## Cleanup on Mom PC (job `job_mxqtxil4qkcc49`)

- Stopped the temporary host upload server on port 18083 (PID 1021881),
  removed container `pdfxi-macos`, and deleted `.artifacts/vms/macos` (65G),
  `current`, `current3`, `target-current`, `target-current3`, `repo` and the
  transfer archives; kept `evidence/` (26M) and small tools under
  `.artifacts/tools`.
- Free space on Mom PC `/home` rose from 113G to 183G, then to 186G after
  follow-up job `job_mxqu01eev2t54m` removed the old `target/` directory.
  Only `.artifacts/` (tools) and `evidence/` remain under `~/pdfxi-platform`.
