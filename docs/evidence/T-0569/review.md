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

## Superseded clean input, 2026-12-17

Both `21faff2` output directories were removed. The following historical
record is not the current test input. See `d96820f` below.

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
| `b8fe966959d6ff56bb1c4ee8dc44104477ca02423249715e97f0288f5b445397` | B, superseded and removed |

Both sidecars matched. Setup, CLI and viewer reported `NotSigned`.
Inno compresses staged file metadata, including per-run modification times;
the setup wrappers differed by one byte in length despite identical file
contents and identical PE timestamps. Do not substitute A for B.
No installed behavior is inferred.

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

## Current test input: d96820f, 2026-12-17

Clean local `main`, `d96820f006b5237bc9d5d5bbf019f9796dbbd1cf`.
This revision supersedes the earlier candidate before any installed test.
The version is provisional: **private drafts are unknown**.

### Discovery and refusal

`powershell -NoProfile -File scripts/release.ps1` and the same command with
`-Publish` were captured in `target/integration/T0569-d96820f-discovery.log`.
Selected output (machine paths omitted):

```text
Version=0.1.16 commit=d96820f006b5237bc9d5d5bbf019f9796dbbd1cf branch=main dirty=False
Assets=pdfxi-setup-0.1.16-windows-x86_64.exe pdfxi-setup-0.1.16-windows-x86_64.exe.sha256 manifest.json
PublishRequested=False; full verification, fuzz, installer tests and approval required
rustc 1.100.0 (0ef1bc386 2026-11-09)
cargo 1.100.0 (3acc79c0c 2026-11-05)
FreeGiB=175 signingRequested=False
GitHub=public collision=False remoteMain=3a608c4c2fefdea3f62070dfadfc56a36cbf29cf	refs/heads/main
Drafts=unknown; install authenticated GitHub CLI before publication
DRY RUN: local preparation eligible; no changes
dry run exit=0
GitHub authentication required
publish exit=1
unchanged remote refs=4
```

Compared `git ls-remote --refs origin` before and after with `Compare-Object`.
No remote changes. No draft, tag or release was created.

### Two fresh output directories

Both invocations exited 0. Logs are `target/integration/T0569-d96820f-A.log`
and `target/integration/T0569-d96820f-B.log`. Both used the same Cargo cache.
The comparison below was printed by the parent shell, not by the two logs.

```powershell
$sha = 'd96820f006b5237bc9d5d5bbf019f9796dbbd1cf'
$base = 'target/integration/T0569-d96820f'
foreach ($suffix in 'A','B') {
    $dir = "$base-$suffix"
    powershell -NoProfile -File scripts/release.ps1 -Prepare -Commit $sha -OutputDir $dir
    if ($LASTEXITCODE) { exit $LASTEXITCODE }
    (Get-FileHash "$dir/manifest.json").Hash
}
if ((Get-FileHash "$base-A/manifest.json").Hash -ne (Get-FileHash "$base-B/manifest.json").Hash) { throw 'different manifests' }
'MATCH identical manifests'
```

Selected output in execution order:

```text
MANIFEST ok=True layout=True notices=True secret_free=True hashes_verified=30
INSTALLER SHA256 2f90bf1e618bd8de71a330b6a489f169729482d2c8ad582ce9138249cba136f6
Signature pdfxi-setup-0.1.16-windows-x86_64.exe NotSigned
Signature pdfxi.exe NotSigned
Signature pdfxi-ui.exe NotSigned
F2B97C2C5BABCD2DFE67E2FAA48A21DC97BA6B949A9FA7ED3D2BBE2F4D868AB6
MANIFEST ok=True layout=True notices=True secret_free=True hashes_verified=30
INSTALLER SHA256 ad6ec739276f180422321296ace7b1c29fcdf9536a9157496ddb43332701ddeb
Signature pdfxi-setup-0.1.16-windows-x86_64.exe NotSigned
Signature pdfxi.exe NotSigned
Signature pdfxi-ui.exe NotSigned
F2B97C2C5BABCD2DFE67E2FAA48A21DC97BA6B949A9FA7ED3D2BBE2F4D868AB6
MATCH identical manifests
```

`Compare-Object` on all staged file SHA-256 values also found no differences.
The installer wrappers differ, not the staged bytes. Inno can encode varying
file metadata; the precise differing fields were not isolated. Neither build
created a ZIP. A was removed after comparison. **Use only B** under
`target/integration/T0569-d96820f-B/`. The retained EXE is 12,649,056 bytes.
`Get-FileHash` on B matched the sidecar again during review follow-up:

```text
ad6ec739276f180422321296ace7b1c29fcdf9536a9157496ddb43332701ddeb  pdfxi-setup-0.1.16-windows-x86_64.exe
```

`cargo xtask verify` exited 0 (`target/integration/T0569-final-check.log`,
`VERIFY OK`). `cargo xtask goal-verify --all` exited 1 on this clean commit
(`target/integration/T0569-d96820f-parity.log`):

```text
unfinished feature: PLAT-002 (macOS and Linux desktop builds) status=deferred
Error: 1 feature rows are not verified or replaced
```

The installer is unsigned, not yet installed in a disposable Windows test,
and not approved for publication.

### End-to-end refusal tests, 2026-12-17

On `d96820f` with the expanded test harness, `powershell -NoProfile -File
scripts/tests/test-release.ps1` exited 0 with 34 PASS lines
(`target/integration/T0569-cli.log`). The 26 earlier checks remain.
The test invokes an unmodified copy of the release entry point against a
temporary synthetic repository layout, simulated Git and build gates, and a
compiled fake `gh.exe` that logs and rejects any unexpected operation.
The last scenario changes draft state after three downloaded files matched.
The two package tests use the actual locked build with a nonexistent
certificate and a fake compiler that returns success but emits nothing.

```text
PASS entry dry exit=0 reads=2 writes=0
PASS entry denied exit=1 reads=1 writes=0
PASS entry offline exit=1 reads=2 writes=0
PASS entry wrong-tag exit=1 reads=2 writes=0
PASS entry corrupt exit=1 reads=4 writes=0
PASS entry changed exit=1 reads=7 writes=0
PASS rejected code-signing certificate not found
PASS rejected ISCC reported success but .*missing
```

This exercises the refusal paths, not actual GitHub draft visibility or a
successful live publication. The frozen installer was not replaced.

### 2026-12-17 — Incomplete draft and uncertain publication

`powershell -NoProfile -File scripts/tests/test-release.ps1` exited 0 on
`d96820f` plus test changes: 37 PASS lines, nine entry-point scenarios
(`target/integration/T0569-retry.log`). New results:

```text
PASS entry partial exit=1 reads=3 simulatedWrites=0
PASS entry lost-response exit=1 reads=7 simulatedWrites=1
PASS entry retry-published exit=1 reads=3 simulatedWrites=0
```

The fake CLI accepted only the expected promotion of fixture draft 10 in
the lost-response case. It stored the public state locally but returned a
failure. The command reported unknown publication status. A fresh invocation
saw the public release and refused a second write. No GitHub request occurred.

### 2026-12-17 — Simulated promotion and public readback

On `d96820f` plus test changes, `powershell -NoProfile -File scripts/tests/test-release.ps1`
exited 0 with 48 PASS lines (20 entry-point cases; `target/integration/T0569-promotion.log`).
Each new case downloaded exactly the three fixture assets, promoted only
draft 10 once in the fake CLI, then requested the public release fields.
Only the matching response printed the exact expected release URL.

```text
PASS entry post-ok exit=0 reads=8 simulatedWrites=1
PASS entry post-id exit=1 reads=8 simulatedWrites=1
PASS entry post-url exit=1 reads=8 simulatedWrites=1
PASS entry post-tag exit=1 reads=8 simulatedWrites=1
PASS entry post-draft exit=1 reads=8 simulatedWrites=1
PASS entry post-prerelease exit=1 reads=8 simulatedWrites=1
PASS entry post-notes exit=1 reads=8 simulatedWrites=1
PASS entry post-missing exit=1 reads=8 simulatedWrites=1
PASS entry post-extra exit=1 reads=8 simulatedWrites=1
PASS entry post-duplicate exit=1 reads=8 simulatedWrites=1
PASS entry post-digest exit=1 reads=8 simulatedWrites=1
```

These failures happen **after** promotion. They do not roll it back. Inspect
the actual release before any recovery. No real GitHub writes or live proof.

### 2026-12-17 — Reject malformed release metadata

On `d96820f` with new tests only, `powershell -NoProfile -File scripts/tests/test-release.ps1`
exited 1: `Expected rejection: Unexpected release state`. PowerShell could
compare a number as a boolean, stringify an ID or unwrap array values.
`Read-DraftState` now checks the root, field types, positive integer ID
and asset metadata before comparing values on every release read.

After the fix the same command exited 0: 92 PASS lines, 31 fake CLI scenarios
(`target/integration/T0569-schema.log`). The 44 additions include 33 direct
checks, seven malformed drafts rejected before writing and four malformed
public responses rejected after one simulated promotion.

```text
PASS entry malformed-numeric-flag exit=1 reads=3 simulatedWrites=0
PASS entry malformed-string-id exit=1 reads=3 simulatedWrites=0
PASS entry malformed-zero-id exit=1 reads=3 simulatedWrites=0
PASS entry malformed-array-name exit=1 reads=3 simulatedWrites=0
PASS entry malformed-array-digest exit=1 reads=3 simulatedWrites=0
PASS entry malformed-short-digest exit=1 reads=3 simulatedWrites=0
PASS entry malformed-null-asset exit=1 reads=3 simulatedWrites=0
PASS entry post-ok exit=0 reads=8 simulatedWrites=1
PASS entry post-id-type exit=1 reads=8 simulatedWrites=1
PASS entry post-flag-type exit=1 reads=8 simulatedWrites=1
PASS entry post-url-type exit=1 reads=8 simulatedWrites=1
PASS entry post-digest-type exit=1 reads=8 simulatedWrites=1
```

No remote writes. This tests the changed release script, not an authenticated
draft or a new clean build. The earlier frozen candidate was not rebuilt.

### 2026-12-17 — GitHub CLI compatibility

On `d96820f` plus the release changes, checked the official Windows x64
GitHub CLI 2.108.0 binary (2026-12-16), unpacked only in temporary storage.
The in-memory download matched GitHub's published SHA-256
`fbf16c540c4c167fd0b55da15e52cd62ee47a36bdb54e3092583699eff301ef7`.
`gh version` and `gh release view --help` exited 0. All seven fields taken
from the actual command in `scripts/release.ps1` are supported:
`databaseId,tagName,isDraft,isPrerelease,body,assets,url`.

The [pinned CLI serializer](https://github.com/cli/cli/blob/v2.108.0/pkg/cmd/release/shared/fetch.go)
maps the numeric REST ID to `databaseId` and exports asset `name`, `state`,
`size` and nullable `digest`. See `target/integration/T0569-gh-contract.log`.
An anonymous GET of `repos/cli/cli/releases/tags/v2.108.0` provided a real
public sample. Projecting its fields and one asset into that CLI shape and
feeding it to `Read-DraftState` passed (ID 485503277, state `uploaded`,
original code page 437 restored). This was not an authenticated CLI read:
`gh release view v2.108.0 --repo github.com/cli/cli --json ...` exited 4
requiring sign-in. No private draft visibility or remote writes.

`powershell -NoProfile -File scripts/tests/test-release.ps1` exited 1 before
the state check (`Expected rejection: asset metadata`), then 1 when UTF-8
notes were misread under code page 437. With both fixes it exited 0:
99 PASS lines, 34 entry-point cases (`target/integration/T0569-gh2108.log`).
The fake executable emits UTF-8 notes with an em dash and accented text.

```text
PASS entry malformed-null-digest exit=1 reads=3 simulatedWrites=0
PASS entry malformed-starter exit=1 reads=3 simulatedWrites=0
PASS entry post-ok exit=0 reads=8 simulatedWrites=1
PASS entry post-starter exit=1 reads=8 simulatedWrites=1
```

### 2026-12-17 — Release materials and license inventory audit

Read-only audit of the frozen `target/integration/T0569-d96820f-B`:
the EXE, manifest and all 30 staged hashes matched, its five repository
notices matched the current files, both counts matched the lockfile
(572 crate entries), and its PDFium DLL and all 19 `pdfium-licenses`
files matched the pinned `chromium/8165` archive. `docs/releases/0.1.16.md`
is missing. `cargo deny --offline check licenses` exited 0 with only the
unused-allowance warning; see `target/integration/T0569-license-check.log`
and `target/integration/T0569-materials-audit.log`.

`Assert-Payload` now checks repository notices, lock digest, crates,
PDFium pin and license inventory. `Read-ReleaseNotes` requires the exact
version header and nonempty body before publication. `powershell -NoProfile
-File scripts/tests/test-release.ps1` exited 0: 123 PASS lines, 36 fake
CLI cases and 18 material rejections including missing notes, wrong version
and altered license inventory. The missing notes block publication; no
remote writes or acceptance of release gates occurred.

### 2026-12-18 — Authenticated draft visibility resolved

Owner asked to sign in to `gh` using Chrome. Installed GitHub CLI 2.108.0
(winget `GitHub.cli`), signed in to `chucky747` via the browser device flow
(token stored in keyring; scopes `gist`, `read:org`, `repo`). Read-only
authenticated calls:

- `gh api --hostname github.com repos/chucky747/pdfxi ...` exited 0:
  `admin=true push=true full_name=chucky747/pdfxi private=false`.
- `gh api --hostname github.com --method GET --paginate 'repos/chucky747/pdfxi/releases?per_page=100' ...`
  exited 0 with no rows: authenticated release list (including drafts) is
  empty; no `v0.1.16` draft.
- `gh api ... tags` returned `v0.1.2`, `v0.1.1`, `v0.1.0`; remote `main` is
  `3a608c4c2fefdea3f62070dfadfc56a36cbf29cf`.

No remote writes. `orchestration/blockers/T-0569.md` records resolution.
This unblocks private-draft verification but does not by itself accept T-0569
or authorize publication; existing review corrections and final clean gates
remain.

### 2026-12-18 - Final clean candidate b26b42d and authenticated preflight

Clean `main` at `b26b42d1dd44c80ea5c4b46374f1fa29ecc51bb0` (the T-0570
rail-scroll fix and current release docs/tests committed) passed the
authenticated read-only preflight. With the installed GitHub CLI directory
(`C:\Program Files\GitHub CLI`) on this session's PATH, `powershell -NoProfile
-File scripts/release.ps1` exited 0 and reported:

```text
Version=0.1.16 commit=b26b42d1dd44c80ea5c4b46374f1fa29ecc51bb0 branch=main dirty=False
rustc 1.100.0 (0ef1bc386 2026-11-09)
cargo 1.100.0 (3acc79c0c 2026-11-05)
FreeGiB=159 signingRequested=False
GitHub=authenticated collision=False remoteMain=3a608c4c2fefdea3f62070dfadfc56a36cbf29cf	refs/heads/main
DRY RUN: local preparation eligible; no changes
```

Log: `target/integration/T0570-b26b42d-preflight-auth.log`. Without the
GitHub CLI directory on the launched shell's PATH, the same preflight reported
`GitHub=public` and `Drafts=unknown` (`T0570-b26b42d-preflight.log`); adding
the installed CLI directory made the authenticated release list visible. No
remote write occurred.

Two fresh `-Prepare` runs from that clean commit exited 0:
`target/integration/T0570-b26b42d-A.log` and `T0570-b26b42d-B.log`. Both
reported `MANIFEST ... hashes_verified=30`, `NotSigned` for setup, CLI and
viewer, and the same manifest SHA-256
`cf2e0ed41d2307f9984df4f2e733020b05b439bb020da2c7fcf93ddc40896def`
(31 files under `staging` including `manifest.json`; all 30 payload SHA-256
values matched between runs and no difference was found). The setup wrappers
again differed because Inno embeds per-run metadata:
A `32df28890bd7b6fc2de25ba1629ae7ac566042453214a951f86dd918b934ccda`,
B `c90211b38ff80695112ca2d396df1d7aa54bd8c865e7377d4223b9e7f7a45782`
(12,645,770 bytes, matching sidecar). A was removed after comparison. **B is
the frozen candidate** at `target/integration/T0570-b26b42d-B` for T-0570 host
testing. `cargo xtask goal-verify --all` remains blocked by deferred
`PLAT-002` and no publication is authorized.
