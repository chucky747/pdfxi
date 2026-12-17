# T-0569 — Windows installer preparation

2026-12-17, development tree based on `3a608c4` (not a publication candidate).

- `git ls-remote --tags origin`: latest remote tag `v0.1.2` peels to
  `ba2881373471cfee068ac4196cef038132cfcbea`. Local `v0.1.3` is not on origin.
  `main` matched `3a608c4c2fefdea3f62070dfadfc56a36cbf29cf`. CI runs on
  main pushes and pull requests, not version tags.
- `powershell -NoProfile -File scripts/release.ps1` reported version 0.1.16,
  public GitHub API, no visible collision, 175 GiB free, GNU Rust and Cargo
  1.100.0, Inno Setup 6 and pinned PDFium chromium/8165. Exit 1 on a dirty
  tree as required. No authenticated draft visibility on this host.
- `powershell -NoProfile -File scripts/tests/test-release.ps1` exited 0:
  rejected wrong origin, wrong branch, dirty tree, collision, missing compiler,
  authentication and network failures, stale output, missing DLL and a changed
  payload. The first seven use synthetic inputs. Before the fix, the uninstall
  safety assertion exited 1: `filesandordirs` would delete user documents.
- `scripts/package.ps1 -InstallerOnly -OutputDir target/integration/T0569-dev`
  exited 0. Checked 30 payload hashes; setup SHA-256
  `e41a8b43e0285ca86591c4a7b2e60164bc47956c38a7557ef043ed7a4f1e868c`,
  `NotSigned`. Only setup, checksum and manifest at output root. No ZIP.

This is build evidence only. A clean commit must still be prepared twice.
Public API results do not certify draft availability. No installation,
public trust, AC-10 compliance, release tag or publication is claimed.
