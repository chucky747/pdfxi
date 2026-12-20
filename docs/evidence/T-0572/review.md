# T-0572 — Published PDFXI 0.1.16 Windows x64 release and download verification

Status: **Published, download-verified and independently ACCEPTed on
2026-12-20.** The GitHub release
`https://github.com/chucky747/pdfxi/releases/tag/v0.1.16` is public (id
`489822340`, tag `v0.1.16` peels to `586313869ba66b29d68490b82f80b8ad63504955`)
with exactly three assets. Final independent Reviewer acceptance of this
evidence record and the published/downloaded outcome was granted after the
scratch-cleanup fix; T-0572 moved to Done and its claim was released.

## Owner decision and requirement changes

Owner decision 2026-12-19 (option 2, recorded in
`docs/decisions/0020-windows-x64-release-scope-and-plat-002-waiver.md` and
reviewed memory note `windows-x64-release-scope-and-plat-002-waiver`):
explicitly change/waive the AC-04 `PLAT-002` requirement and the publication
guard's matching check, and decide signing and AC-10/no-archive scope, with the
test-resource boundary: "We have the VM to test on MOM pc and that;s it. Build
requirements around that." The owner approval to publish the 0.1.16 Windows x64
installer-only release is recorded in `orchestration/blockers/T-0572.md`.

Implemented in clean commit `586313869ba66b29d68490b82f80b8ad63504955`:

- **ADR 0020:** Windows x86_64 GNU is the only supported release target;
  external test resources are the Windows 11 x64 host and the MOM PC VM; no
  additional host, hosted CI, Windows Sandbox or clean non-administrator guest
  is required. `PLAT-002` remains honestly `deferred` (P3), waived as a release
  gate under ADR 0020, never relabelled `verified`/`replaced`.
- **Guard (`xtask/src/main.rs`):** `goal-verify --all` and milestone gates
  accept a deferred P3 row only when its notes cite an existing ADR under
  `docs/decisions/`; P0/P1/P2 and unwaived deferred rows still fail. Unit test
  `deferred_parity_requires_a_p3_row_citing_an_existing_adr` covers valid,
  missing, nonexistent-ADR and wrong-priority/status cases. All other
  verification and feature gates were unchanged.
- **Signing:** 0.1.16 is published `NotSigned`; no public-trust certificate is
  available and local self-signed certificates are not public trust. Release
  notes and docs disclose the expected SmartScreen warning.
  `scripts/publish.ps1` binds the qualification `signing` field to the
  installer's actual Authenticode status in addition to the existing
  `NotSigned`/matching-thumbprint checks; `test-publish.ps1` covers the binding.
- **AC-10 / no archive:** approved distribution is installer-only: setup EXE,
  `.sha256` sidecar and sanitized `manifest.json`; no portable archive or ZIP is
  produced, staged or uploaded. `docs/GOAL.md` AC-10, docs and guard tests are
  aligned. `docs/releases/publication.md` was later corrected after publication
  to remove stale "clean host/guest" wording that contradicted ADR 0020.

Documentation and tests updated: `docs/GOAL.md`, `docs/PLAN.md`,
`docs/FEATURES.md`, `docs/PLATFORMS.md`, `docs/ASSUMPTIONS.md`,
`docs/TESTING.md`, `docs/features.toml` (PLAT-002 notes/docs), release docs,
`README.md`, `docs/book/src/install.md`, `scripts/publish.ps1`,
`scripts/tests/test-publish.ps1`, `xtask/src/main.rs`, ADR 0020, memory notes
(22 notes; `repo_memory.py check .` exit 0, `count=22 findings=[] source_changed=0`).

## Clean-commit gates (commit `586313869ba66b29d68490b82f80b8ad63504955`)

- `cargo xtask goal-verify --all` exit 0:
  `VERIFY OK`, `FEATURES OK: 146 rows, 142 verified (58 gui, 84 cli)`,
  `GOAL VERIFIED: 586313869ba66b29d68490b82f80b8ad63504955 unix=1797750096`
  (`target/integration/T0572-5863138-goal-verify.log`).
- Full local CI `cargo xtask ci` exit 0 in 510 s
  (`target/integration/T0572-5863138-ci.log`; `target/ci/ci-report.md` PASS):
  verify, deny (advisories/bans/licenses/sources ok), docs, bench, portable
  install, installer-test 26 assertions (UI smoke 33 PASS / 0 FAIL / 0 SKIP),
  e2e smoke 14 PASS / 2 expected capability SKIPs, NVDA screen-reader 14
  checks PASS, Authenticode check skipped unsigned.
- Bounded WSL Ubuntu 24.04 nightly + cargo-fuzz smoke on the clean commit, all
  seven targets exit 0, 0 crash artifacts, 3m41s total
  (`target/integration/T0572-5863138-fuzz-smoke/`): parser 90,003 runs; filters
  550,751; content 689,667; forms 70,479; crypto 453,992; redaction 288,278;
  edit 255,273. Each window `-max_total_time=30 -max_len=16384 -timeout=5
  -rss_limit_mb=2048`; whole run under one hour.
- `scripts/tests/test-publish.ps1` exit 0, 47 PASS
  (`target/integration/T0572-5863138-publish-tests.log`);
  `scripts/tests/test-release.ps1` exit 0, 122 PASS
  (`target/integration/T0572-5863138-release-tests.log`).
- `repo_memory.py check .` exit 0 (`T0572-5863138-memory-check.log`).
- Authenticated preflight (`gh.exe` 2.108.0 account chucky747) exit 0:
  `dirty=False`, `GitHub=authenticated collision=False`, Inno Setup 6.7.3,
  PDFium pinned, 50+ GiB free, `DRY RUN: local preparation eligible; no changes`
  (`T0572-5863138-preflight.log`).

## Exact frozen candidate

Two fresh preparations from clean commit `5863138...` both exited 0
(`target/integration/T0572-5863138-A.log`, `-B.log`), with identical manifest
SHA-256 `98d23a5bc57f6988c74d221089bfa146351272faf5355bea695b802a394123ea`
(30 manifest entries; 31 staging files including `manifest.json`; no ZIP;
payload diff 0). A was removed (46,183,983 bytes) after comparison; superseded
candidate `T0572-6b3f942-B` was removed (46,184,758 bytes). B is frozen at
`target/integration/T0572-5863138-B` and was live re-hashed after host testing
(`target/integration/T0572-5863138-candidate-check.log`):

- Installer `pdfxi-setup-0.1.16-windows-x86_64.exe`, 12,645,848 bytes, SHA-256
  `88c664a55d92a7cbf6341a465489776f29086ccd98c75415aad8eea19ded4813`;
  sidecar matches; `NotSigned`.
- Root entries only `staging/`, EXE, `.sha256`, `manifest.json`; ZIP count 0.
- Staged hashes: `pdfxi-ui.exe`
  `01d8bbbef66f46d70d4d2df4e49ea34c5150707302ee4ecdd8aab17863918c79`,
  `pdfxi.exe`
  `bb715763a83720d1071909589b6ee71200a29d2b858a17e39ea74afe48cf3ad2`,
  `pdfium.dll`
  `31d249b8535dd5f351ae7f4b714dc4bb1d76b6069b321a309bc99271dd65f566`,
  `README.md`
  `40586e4fc79e5d46d36e31d5244472051b796b5007025d4b8cc457157d113440`.

## Exact-candidate host qualification (2026-12-20)

- **Interactive human-tester (real mouse/keyboard via computer-use).**
  First pass: 7 PASS / 1 FAIL / 0 SKIP. The sole FAIL was a pre-existing Start
  Menu `PDFXI CLI.lnk` dated 2026-12-16; the current installer `[Icons]` creates
  only `PDFXI.lnk` and `Uninstall PDFXI.lnk`, so that legacy shortcut was not
  owned by the uninstaller (same legacy file documented and set aside in
  T-0570). It was moved to temporary hold; follow-up interactive install +
  uninstall **PASS** removing every candidate shortcut, app dir and HKCU key
  while preserving synthetic documents/settings. Interactive checks confirmed
  candidate hashes/signature, wizard pages, Cancel confirmation, installed
  0.1.16 version/shortcuts/registry, shortcut launch, PDFium loaded only from
  install dir, open synthetic `original.pdf`, text selection/highlight, Save As
  `edited.pdf`, reopen persisted highlight with original hash
  `66ac010cefc9420188edc0e840e87b52c58aeef8278965027804bf6675c494d4`
  unchanged, light theme and narrow rail scroll to Comments/AI Assistant.
  Observed pre-existing UI anomalies (non-blocking; no UI source changed, T-0570
  visual baseline remains): Save button center clicks ignored (Enter saved),
  rail wheel also scrolled document, document text clipped at narrow width by
  Tools panel, Light radio only hit on circle. Full report:
  `target/integration/T0572-5863138-human-tester.log`.
- **Silent lifecycle** using `scripts/installer-lab.ps1` pinned to this exact
  candidate (`target/integration/T0572-5863138-host-*.log`,
  `T0572-5863138-silent-lifecycle.log`): silent install exit 0; Installed exit
  0; synthetic `keep.pdf` added; Baseline
  `FACAD5DD6C502818BF665DD9EA5C61A2EA50521C9D3B3BE96FB3EE76521477E1`;
  same-version reinstall exit 0; Upgraded exit 0 with same preservation hash
  and no duplicate registration/shortcuts; silent uninstall exit 0;
  Uninstalled exit 0 with synthetic `keep.pdf`/documents/settings intact and no
  payload/shortcut/registry residue.
- **Owner state protection.** Backup before testing: 41 files (app 33, roaming
  4, menu 3, desktop 1) plus HKCU uninstall export, registry hash
  `1AE5B577A1EE5C2D2CDD6B21049E51DD8B8CC3F279ED318DBBE456BA8183F0F9`
  (`T0572-5863138-owner-backup.log`). Restore after testing:
  `RESTORE VERIFIED checked=41 mismatches=0`, registryExact=True same hash,
  appFiles=33 roamingFiles=4 menuFiles=3, original desktop target, processes 0,
  owner backup removed and synthetic docs removed (`T0572-5863138-owner-restore.log`);
  live recheck confirmed 33/4/3 files, registry present, no lab folder.

## Pre-publication independent review and publication

The independent Reviewer reviewed commit `5863138`, ADR 0020, xtask waiver,
signing/archive guards, clean logs, candidate directory and host evidence, and
returned **ACCEPT** for the qualification record with no blocking defects
(non-blocking follow-ups: fix stale `publication.md` clean-host/guest line,
append final evidence, update board, refresh memory counts). Qualification JSON
`target/integration/T0572-5863138-qualification.json` binds commit `5863138...`,
installer `88c664a5...`, manifest `98d23a5b...`, `signing: NotSigned`,
windows/fuzz/ci/legal/reproducible PASS, skips 0, review ACCEPT.

Publication actions:

- Pushed `main` fast-forward `3a608c4..5863138` to
  `https://github.com/chucky747/pdfxi.git` (remote main equals `5863138...`).
- Created annotated tag `v0.1.16` (`04e03cafa20be474ccc0a94f675c2f6fcfbd00a9`)
  and pushed it; peeled remote tag = `586313869ba66b29d68490b82f80b8ad63504955`.
- `scripts/publish.ps1`:
  - `-Mode DryRun` exit 0, no writes: `DRY RUN: draft missing for v0.1.16`.
  - `-Mode Draft` exit 0: `DRAFT VERIFIED tag=v0.1.16 id=489822340 assets=3`.
  - `-Mode Publish` exit 0: promoted exact draft id 489822340; printed
    `https://github.com/chucky747/pdfxi/releases/tag/v0.1.16`.
  Logs: `T0572-5863138-publish-dryrun.log`, `-publish-draft.log`,
  `T0572-5863138-publish.log`.
- Public API/HTML verification (`T0572-5863138-release-verify.log`):
  `isDraft=false`, `isPrerelease=false`, tag `v0.1.16`, 3 uploaded assets:
  EXE `sha256:88c664a5...` 12,645,848 bytes, sidecar
  `sha256:90d05a28afebe7097dd2178f60ad76cfbce3da3318de03e69120d1c7326a199f`
  104 bytes (line names the exact EXE SHA-256), manifest
  `sha256:98d23a5b...` 32,186 bytes; body equals `docs/releases/0.1.16.md`.
  Public release HTML contains release notes, `NotSigned`, no-archive text;
  public expanded-assets page lists all three download links.
- Unauthenticated public `curl.exe` download of all three assets matched frozen
  candidate B byte-for-byte; downloaded EXE signature `NotSigned`.

## Public downloaded-EXE verification and restore

Real-input human-tester qualification using the **publicly downloaded** EXE
(6 PASS / 0 FAIL / 0 SKIP; `T0572-5863138-download-test.log`): verified
downloaded hashes and signature; normal interactive wizard installed per-user;
desktop shortcut launched viewer 0.1.16; opened synthetic `original.pdf`,
drag-selected/highlighted text, saved `edited.pdf` via Ctrl+Shift+S (Enter),
reopened and confirmed highlight persisted with original hash unchanged
(`66ac010c...c494d4`); interactive uninstall removed app dir, desktop/menu
shortcuts and HKCU key while preserving synthetic original/edited documents and
`%APPDATA%\PDFXI` settings; zero processes remained. Screenshots were captured
in scratch and removed after review (`target/tmp` downloads/captures removed,
12,678,138 + 2,313,425 bytes).
A second owner backup (41 files, same registry hash) was restored after the
download test: `T0572-final-owner-restore.log` -> `RESTORE VERIFIED
checked=41 mismatches=0`, registryExact=True, 33/4/3 files, processes 0, backup
and synthetic docs removed; live recheck confirmed original owner state and no
lab folder.

## Result and follow-ups

- Published release URL:
  `https://github.com/chucky747/pdfxi/releases/tag/v0.1.16` (public, non-draft,
  non-prerelease); 3 assets only; installer SHA-256
  `88c664a55d92a7cbf6341a465489776f29086ccd98c75415aad8eea19ded4813`;
  manifest SHA-256
  `98d23a5bc57f6988c74d221089bfa146351272faf5355bea695b802a394123ea`;
  signing `NotSigned` with disclosure. No archive produced, staged or uploaded.
- Post-publication evidence commit corrects `docs/releases/publication.md`
  clean-host/guest wording to the ADR 0020 test boundary and refreshes memory
  notes with 47 PASS publish tests; non-blocking legacy-shortcut observation
  remains documented as pre-existing (not candidate-owned).
- Owner state remained protected throughout; all created scratch, downloads,
  screenshots, backups and WSL fuzz scratch were removed after verification.
- This record now claims card completion only after the independent Reviewer's
  final **ACCEPT** on 2026-12-20, which verified the published release and
  downloaded-EXE evidence and confirmed a one-time CHANGES REQUESTED finding
  (nine residual gitignored `target/tmp/T0572-*` scratch scripts) was fixed by
  deleting all of them with no tracked file, tag, candidate or release change.
  T-0572 moved to Done; `orchestration/tasks/T-0572.json` was marked `verified`
  in commit `907cf90` and claim `T-0572` was released via
  `cargo xtask release T-0572`. No further open gate or owner dependency
  remains for T-0572.
