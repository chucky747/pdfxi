# T-0555 — Mom PC Linux host and macOS VM discovery

Date: 2026-12-16. Owner request: test PDFXI on Mom PC (Linux host with macOS VM)
through Swarm, reading the existing session "Create ACCTledger folder" and the
VM setup in `.artifacts`. Card `mxqkzqnt-5n-5rlshg`.

## Swarm live access

Mom PC is a host-listed server in OpenCode Desktop (`opencode-swarm` v6). After
a clean Desktop restart the probe job `job_mxqop5um3krax9` completed on the
remote host `MintLinux-OptiPlex-7040`. The earlier `not a Swarm node` failures
were caused by a pre-v6 Swarm GUI main still running after the workspace was
updated; see BUG-138 (`mxqmg6yn-6c-km4ihr`).

## VM setup found (read-only discovery job `job_mxqoqvnkuc1u11`)

Source: session `ses_d83d47aeeffek2iVZPqxVIbGOb` ("Create ACCTledger folder")
and ACCTledger `.artifacts` evidence.

- Tooling: Docker container `dockurr/macos` v3.12 image digest
  `sha256:08d1bcaac74ad44d548b7ce683b3dded083512d2a0d26416f9a620b763f8ea3d`,
  running QEMU with KVM, OpenCore, macOS Sonoma (14.8.9, build 23J631) x86_64.
- Previous container `acctledger-mac` and `/.artifacts/vms/macos` were removed
  by an earlier cleanup on 2026-12-16 ("Host free space rose from ~123G to
  ~188G"). It is not installed and not running; reuse requires a fresh install.
- Previous run: `docker run -d --name acctledger-mac --device=/dev/kvm
  --device=/dev/net/tun --cap-add NET_ADMIN -p 127.0.0.1:18016:8006
  -p 127.0.0.1:15900:5900 -e VERSION=14 -e RAM_SIZE=5G -e CPU_CORES=3
  -e DISK_SIZE=64G -v "$PWD/.artifacts/vms/macos:/storage"
  docker.io/dockurr/macos:latest`.
- Guest GUI user `accttester`; GUI/terminal driven via `vncdotool` over VNC
  127.0.0.1:15900 (`--force-caps`, capture PNGs); file transfer to the guest was
  HTTP from host LAN IP; guest to host used `curl -T` to an upload server.
- Note: environment.txt in that evidence says `accttest` while actual paths use
  `/Users/accttester`.

## Linux host (read-only discovery)

| Item | Result |
|---|---|
| Host / OS / arch | `MintLinux-OptiPlex-7040`; Linux Mint 22.2 "Zara" (Ubuntu noble), x86_64, kernel 7.0.0-44-generic |
| CPU / RAM / swap | i5-6500 4 cores (VT-x `vmx`); 15 GiB RAM, 7.5 GiB available; 2.0 GiB swap fully used |
| Disk | `/home` and `/` 234G, 113G available (50%) |
| Rust / Cargo | rustc 1.100.1, cargo 1.100.1 (login-shell PATH) |
| Node / npm | v24.24.0 / 11.21.3 |
| Bun | missing (exit 127) |
| Linker / clang / pkg-config | gcc 13.3.0, GNU ld 2.42, pkg-config 1.8.1; clang missing |
| QEMU / KVM | host-native QEMU/virt tools missing; `/dev/kvm` rw and Docker 29.10.1 present; KVM used via containers |
| sudo | `sudo -n true` exit 1 (password required); no packages installed |

Missing GTK/X11 `-dev` pkg-config files did not block default-features cargo
check.

## Linux build and tests on the current working tree

Archive of the Windows working tree (HEAD `0f3519a` plus T-0553/T-0554 edits)
was transferred via the home Pi HTTP server (`192.168.0.221:18091`), sha256
`5d444e57df4a107dbd68dcbcd015d13aa0495976d74a27ca97d720c3ae8bef57`,
4,463,110 bytes; extracted to `/home/brajam/pdfxi-platform/current`.

Commands used `CARGO_TARGET_DIR=/home/brajam/pdfxi-platform/target-current`
and `RUSTUP_TOOLCHAIN=stable-x86_64-unknown-linux-gnu` because
`rust-toolchain.toml` pins `stable-x86_64-pc-windows-gnu` (BUG-139):

| Command | Exit | Result |
|---|---:|---|
| `cargo check --workspace --all-targets` | 0 | passed in 59.29 s (one pre-existing dead_code warning in pdfxi-app lib test) |
| `cargo test -p pdfxi-document --test session save_as_preserves_external_changes_to_the_open_file` | 0 | 1 passed |
| `cargo test -p pdfxi-cli --test cli pages_repeated_targets_do_not_expand_to_every_page` | 0 | 1 passed |
| `cargo test -p pdfxi-cli --test cli pages_rotate_writes_rotation_on_the_selected_page` | 0 | 1 passed |
| `cargo test -p pdfxi-cli --test cli pages_` | 101 | 20 passed, 1 failed: `create_scan_acquires_pages_from_the_wia_sidecar` requires PowerShell on Windows (BUG-140) |

Remote evidence logs: `/home/brajam/pdfxi-platform/evidence/current-linux-*.log`.
A baseline remote clone of public origin main (`3860205`) also passed
`RUSTUP_TOOLCHAIN=stable cargo check --workspace --all-targets` (exit 0, 1m03s)
and `cargo test -p pdfxi-core --lib` (exit 0, 443 passed) with the same
Windows-only test failure.

## Follow-ups

- BUG-139: fixed in T-0556 (`rust-toolchain.toml` now requests host `stable`;
  Windows GNU selected by `scripts/env.ps1` and the bootstrap default host).
- BUG-140: fixed in T-0556 (both WIA PowerShell scanner tests gated
  `#[cfg(windows)]`).
- Final Linux re-run on the fixed tree (`pdfxi3.tar.gz`, sha256
  `27b397df…`, `/home/brajam/pdfxi-platform/current3`, login shell, no
  `RUSTUP_TOOLCHAIN` override):
  - `cargo check --workspace --all-targets` exit 0 (1m12s; 40.27s incremental re-run)
    — `/home/brajam/pdfxi-platform/evidence/current3-linux-check.log`.
  - `cargo test -p pdfxi-cli --test cli pages_` exit 0, 20 passed, 0 failed
    (Windows WIA tests not compiled) — `evidence/current3-pages.log`.
  - `save_as_preserves_external_changes_to_the_open_file` 1 passed;
    `pages_repeated_targets_do_not_expand_to_every_page` 1 passed.
- macOS VM: the first job (`job_mxqparbt8eyjsy`) timed out while the fresh VM
  booted to Recovery; the next job (`job_mxqqiai8jrv6wx`) erased the disk and
  started the macOS 14 Sonoma installation (≈1h47m estimate, moving).
  Follow-up job `job_mxqqwfysb2dqiq` polls the installer and continues Setup
  Assistant; results will be appended here.
