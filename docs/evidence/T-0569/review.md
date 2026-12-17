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

## Clean input, 2026-12-17

`cargo xtask verify` before checkpoint: exit 0, `VERIFY OK` in
`target/integration/T0569-checkpoint.log`. Source checkpoint
`21faff22d3df9fcbf95aab79cad57aeddcea926f` on clean main.
`powershell -NoProfile -File scripts/release.ps1` returned 0. `git ls-remote
--refs origin` returned the same four refs before and after. No public release
or tag collision; GitHub Releases displayed “There aren’t any releases here”
and “Sign in”. This does **not** check private drafts.

Ran `powershell -NoProfile -File scripts/release.ps1 -Prepare -Commit
21faff22d3df9fcbf95aab79cad57aeddcea926f -OutputDir target/integration/T0569-21faff2-B`
and the identical command with `-A` as the output suffix first. Both exited 0.
Logs: `target/integration/T0569-21faff2-A.log` and `T0569-21faff2-B.log`.
Fresh output directories, shared Cargo cache. All 30 file hashes and the
manifest matched byte for byte; no absolute machine paths or ZIP output.

| SHA-256 | File |
| --- | --- |
| `f2b97c2c5babcd2dfe67e2faa48a21dc97ba6b949a9fa7ed3d2bbe2f4d868ab6` | Both manifests |
| `8dac89cd9a3c2003f56d4275264f667734761def09f17a627bae858424bfb91f` | A, duplicate removed |
| `b8fe966959d6ff56bb1c4ee8dc44104477ca02423249715e97f0288f5b445397` | B, retained for testing |

Both sidecars matched. Setup, CLI and viewer reported `NotSigned`.
Inno compresses staged file metadata, including per-run modification times;
the setup wrappers differed by one byte in length despite identical file
contents and identical PE timestamps. Do not substitute A for B.
Retain B's `pdfxi-setup-0.1.16-windows-x86_64.exe`, `.exe.sha256` and
`manifest.json` together. No installed behavior is inferred.

`cargo xtask goal-verify --all` exited 1 on this clean commit:
`unfinished feature: PLAT-002 (macOS and Linux desktop builds) status=deferred`.
See `target/integration/T0569-parity.log`. No public trust, AC-10
compliance, release tag or publication is claimed.

## Draft promotion entry point

2026-12-17: `powershell -NoProfile -File scripts/tests/test-release.ps1`
exited 0 with 26 rejection cases, including incomplete qualification records,
changed input digests, skipped checks, already-public releases and partial
asset sets. GitHub responses for draft state were synthetic. The initial
negative run failed on the missing `Assert-Qualification` function; the
subsequent ambiguous PowerShell parameter set was fixed by making preparation
the default set with an explicit opt-in switch. `cargo xtask verify` exited 0
(`target/integration/T0569-publish-check.log`). No GitHub write attempted.
