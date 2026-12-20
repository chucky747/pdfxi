# T-0572 - Owner decision 2 implemented; fresh candidate qualification and publication outstanding

Status: **In Progress, not published (updated 2026-12-19).** The owner
approved publication of the PDFXI 0.1.16 Windows x64 installer-only target on
2026-12-19 and then selected option 2: explicitly change/waive the AC-04
`PLAT-002` requirement and the guard's matching check, and decide the signing
and AC-10/no-archive scope, with the MOM PC VM as the only external test
resource. Those changes are implemented below. No tag, draft, release, archive
or remote write was created. The prior `6b3f942` candidate qualification is
historical and superseded for publication because requirement/docs/guard/source
files changed.

## Owner decision 2 changes (2026-12-19)

- **ADR 0020** (`docs/decisions/0020-windows-x64-release-scope-and-plat-002-waiver.md`):
  Windows x86_64 GNU is the only supported release target; external test
  resources are limited to this Windows 11 x64 host and the MOM PC VM.
- **AC-04 / `PLAT-002`**: `PLAT-002` stays `deferred` (P3), explicitly waived
  as a release gate by ADR 0020; `xtask goal-verify --all` and milestone gates
  accept a deferred P3 row only when its notes cite an existing ADR in
  `docs/decisions/`. Unwaived deferred rows and P0/P1/P2 deferred rows still
  fail. `xtask` unit test `deferred_parity_requires_a_p3_row_citing_an_existing_adr`
  exercises valid, missing, nonexistent-ADR and wrong-status cases.
- **Signing**: 0.1.16 is published `NotSigned` with disclosed SmartScreen
  warning; a local self-signed certificate is not public trust.
  `scripts/publish.ps1` now requires the qualification `signing` field to equal
  the installer's actual Authenticode status.
- **AC-10 / no archive**: approved distribution is installer-only (setup EXE,
  `.sha256` sidecar, sanitized `manifest.json`); no portable archive/ZIP is
  produced, staged or uploaded.
- Updated docs/tests: `docs/GOAL.md` AC-04/AC-10, `docs/PLAN.md`,
  `docs/FEATURES.md`, `docs/PLATFORMS.md`, `docs/ASSUMPTIONS.md`,
  `docs/TESTING.md`, `docs/features.toml` (PLAT-002 notes/docs), release docs,
  `README.md`, `docs/book/src/install.md`, `scripts/publish.ps1`,
  `scripts/tests/test-publish.ps1`.

Dirty-tree validation before the final clean commit:
- `cargo xtask goal-verify --all --allow-dirty` exit 0 -> `VERIFY OK`,
  `GOAL VERIFIED: 637e09d...` (`target/integration/T0572-owner2-goal-verify-dirty.log`).
- `cargo test -p xtask` 47 passed (`target/integration/T0572-owner2-xtask-tests.log`
  to be captured with final logs).
- `cargo xtask features verify` -> `FEATURES OK: 146 rows, 142 verified (58 gui,
  84 cli)`; `cargo xtask docs` -> `DOCS OK`.
- `scripts/tests/test-publish.ps1` exit 0 including new signing-binding direct
  and runtime tests; `scripts/tests/test-release.ps1` exit 0 122 PASS
  (`target/integration/T0572-ownerc2-release-tests.log`).

## Earlier candidate and qualification (historical, superseded)

The following evidence for source commit
`6b3f942ad94a4110315bf869301593511c6a17d9` and candidate
`target/integration/T0572-6b3f942-B` was valid at that commit but is not a
publication candidate after the owner-decision changes above:

- Final source commit: `6b3f942ad94a4110315bf869301593511c6a17d9`
  (follows `de11045` memory/blocker refresh and `c16c73f` bounded-fuzz/docs and
  smoke-harness fixes; `2115d86` fixed the three serde_json advisories).
- Two fresh preparations from `6b3f942` exited 0
  (`target/integration/T0572-6b3f942-A.log`, `-B.log`,
  `-preflight.log`). Their normalized manifests and all staging hashes match:
  `03a8ed4bd62cf531036a9afaee92717a8cff9f149f42130068a8e8b8f8cfb773`
  (30 payload files, no ZIP). A was removed (46,184,758 bytes); B is frozen at
  `target/integration/T0572-6b3f942-B`.
- Frozen B installer:
  `pdfxi-setup-0.1.16-windows-x86_64.exe`, 12,647,175 bytes, SHA-256
  `e6cc47e6e2fadf5fca7549cddc85c27f10b9a9b12c913d201449905096dbb8c5`,
  sidecar matches, signature `NotSigned`.
- Staged hashes: `pdfxi-ui.exe`
  `c0d06e68d2e370a2e4d71d49ed4c8536e238911c949969a432e17426b24127c5`,
  `pdfxi.exe`
  `bb715763a83720d1071909589b6ee71200a29d2b858a17e39ea74afe48cf3ad2`,
  `pdfium.dll`
  `31d249b8535dd5f351ae7f4b714dc4bb1d76b6069b321a309bc99271dd65f566`,
  `README.md`
  `9c45d6fa170eb436bf2d79e236d0f66e6c08a4b1ff884671ec5ce9c24c0d8683`.
- Root entries are only `staging/`, the setup EXE, its `.sha256` and
  `manifest.json`.

## Changes made in this pass

- `c16c73f`: owner direction 2026-12-19 ("remove this 24 hour fuzz test" and
  "no tests longer than an hour") removed the 24-hour duration from
  `scripts/publish.ps1`, `scripts/release.ps1`, release docs, README, testing,
  book and fuzz README; `fuzz: PASS` remains required and the bounded smoke
  evidence replaces the campaign. Fixed `-ExecutionPolicy Bypass` before
  `-File` in release docs/scripts named by the docs policy check. `c16c73f`
  also added the UI smoke framework-chrome predicate and self-test.
- `de11045`: refreshed `docs/memory/publication-safeguards.md` and
  `docs/memory/release-preflight.md` through the reviewed `repo_memory.py`
  `save` path (`repo_memory.py check .` exit 0, count 21, findings 0,
  source_changed 0; `target/integration/T0572-memory-check.log`). Recorded
  `orchestration/blockers/T-0572.md`.
- `6b3f942`: force `--dark` for the UI smoke selection fixture, because a saved
  light theme or the host system theme made the whole screenshot white and
  broke `Get-PageWhiteBounds`. This is an upstream test-harness fix; the UI
  smoke passed in the synthetic light profile before commit
  (`target/integration/T0572-ui-smoke-lightprofile.log`, 33 PASS / 0 FAIL /
  0 SKIP, 70 s) and again in full CI after commit.

## Test and CI evidence

All commands used the final files and final clean commit `6b3f942`.

- Full local CI:
  `cargo xtask ci` exit 0 in 509 s
  (`target/integration/T0572-6b3f942-ci.log`; `target/ci/ci-report.md`
  status PASS). It includes:
  - `cargo xtask verify` -> `VERIFY OK` (fmt, clippy, workspace/UI/PDFium tests,
    docs, feature matrix 146 rows / 142 verified);
  - `cargo deny check` exit 0 (advisories, bans, licenses, sources ok);
  - `cargo xtask docs` -> `DOCS OK`;
  - `cargo xtask bench` -> `BENCH OK`;
  - `test-portable-install.ps1` 18 PASS / 0 FAIL;
  - `test-installer.ps1` 26 assertions passed / 0 failed, including
    `UI SMOKE PASS: passes=33 failures=0 skips=0`;
  - e2e smoke: 14 PASS, 0 FAIL, 2 expected capability SKIPs
    (`pointer_input_unavailable`, `shared_folder_unavailable`);
  - NVDA screen-reader smoke: 14 checks PASS
    (`target/tmp/screen-reader-ci/screen-reader.log`);
  - signature check skipped (`PDFXI_SIGN_THUMBPRINT` not set, unsigned build).
- `cargo xtask goal-verify --all` exit 1 on final clean commit
  (`target/integration/T0572-6b3f942-goal-verify.log`):
  `unfinished feature: PLAT-002 (macOS and Linux desktop builds) status=deferred`.
- Release guard tests after the owner-directed change:
  `scripts/tests/test-publish.ps1` 44 PASS
  (`target/integration/T0572-publish-tests.log`);
  `scripts/tests/test-release.ps1` 122 PASS
  (`target/integration/T0572-release-tests.log`);
  `scripts/ui-smoke.ps1 -SelfTest` 4 PASS / 0 FAIL / 1 expected forced skip
  (`target/integration/T0572-ui-smoke-selftest.log`, exit 2).
- Bounded fuzz smoke on `6b3f942` via WSL Ubuntu 24.04 nightly + cargo-fuzz:
  `parser` 41,956 runs; `filters` 293,248; `content` 261,689; `forms` 65,354;
  `crypto` 241,712; `redaction` 20,405; `edit` 118,587, each window 30 s
  (redaction log 52 s) and exit 0, zero crash artifacts
  (`target/integration/T0572-6b3f942-fuzz-smoke-final-summary.txt`,
  `...-fuzz-smoke/`). The first parser wrapper invocation hit its 60 s wrapper
  timeout while compiling (`summary.log` `EXIT=124`); parser was rerun after
  the build and finished 41,956 runs with exit 0 (`parser-final.txt`). The
  whole bounded run stayed under six minutes; no test run exceeded one hour.

## Exact-candidate Windows host qualification

All host checks used frozen candidate `6b3f942-B` (EXE SHA-256 `e6cc47e6...`).

- **Interactive human-tester**, real mouse/keyboard: 30 PASS / 0 FAIL / 0 SKIP.
  Verified candidate hashes; welcome, per-user destination, additional tasks,
  Cancel, full install progress/finish; version 0.1.16, desktop and Start Menu
  shortcut targets, HKCU uninstall entry, PDFium loaded from the install
  directory; shortcut launch; clean Home; open synthetic `original.pdf`, text
  selection, highlight, Save As `edited.pdf`, reopen persists highlight with
  `original.pdf` unchanged; light theme; narrow 1200x768 scrolling rail with
  Comments and AI Assistant reachable; interactive uninstall removed program,
  shortcuts and registry while preserving synthetic documents/settings; zero
  processes remained. Raw screenshots were captured in scratch
  `target/tmp/T0572-human-final2` and removed after review because they contain
  the local account path; no visual/UX change was made by this task (the visual
  baseline remains T-0570's accepted screenshots). Itemized interactive results:
  1. installer SHA-256 exact; 2. manifest SHA-256 exact; 3-6. welcome,
     per-user destination, additional tasks, Cancel-once exit confirmation;
  7-9. Ready, installing progress, finish; 10-14. installed files, version
     0.1.16, desktop shortcut target, Start Menu viewer/uninstaller shortcuts,
     HKCU uninstall entry; 15. PDFium loaded from install directory with a
     document open; 16-17. clean Home via shortcut launch; 18-20. open
     `original.pdf`, drag-select text, add highlight; 21-23. Save As
     `edited.pdf`, reopen persists highlight, original hash unchanged; 24.
     light theme readable; 25-27. narrow 1200x768 scrollable rail, Comments
     reachable, AI Assistant reachable; 28-29. uninstall confirm/success;
  30-34. program files, shortcuts, HKCU key removed, synthetic documents and
     settings preserved, zero processes. All 30 checks PASS; no FAIL or SKIP.
- **Silent lifecycle** using `scripts/installer-lab.ps1` pinned to the candidate
  manifest and installer hash:
  - `T0572-6b3f942-host-silent.log`: silent per-user setup exit 0; Inno log
    `...-host-inno.log`.
  - `T0572-6b3f942-host-installed.log`: `Verified Installed ...` exit 0.
  - Added synthetic `keep.pdf`; `T0572-6b3f942-host-baseline.log`:
    `PreservedHash=BC4DE68D7C1BD4262D7D13670F64FE64A788E88C825735063C1CC27495F02C32`.
  - Same-version reinstall exit 0 (`...-host-reinstall.log`); `-Phase Upgraded`
    exit 0 (`...-host-upgraded.log`) with the same preservation hash and no
    duplicate registration/shortcuts.
  - Silent uninstaller exit 0 (`...-host-uninstall.log`); `-Phase Uninstalled`
    exit 0 (`...-host-uninstalled.log`) with `keep.pdf` and synthetic
    documents/settings intact and no payload, shortcut or registry residue.
- **Owner state protection:** backup was verified before removal, then restored
  after all tests (`target/integration/T0572-host-restore3.log`):
  `RESTORE VERIFIED checked=41 mismatches=0`, registry export hash exact
  `1AE5B577A1EE5C2D2CDD6B21049E51DD8B8CC3F279ED318DBBE456BA8183F0F9`,
  app 33 / roaming 4 / menu 3 files, processes=0, owner backup and synthetic
  docs removed. Live recheck confirmed 33/4/3 files, original desktop shortcut,
  original `PDFXI 0.1.16` HKCU entry, zero processes and no smoke shortcut.

## Publication status and unresolved gates

- `scripts/publish.ps1` is the only documented publication guard. It requires
  `cargo xtask goal-verify --all` exit 0 and a matching annotated tag before
  draft/publish; that check exits 1 on `PLAT-002`. No tag or remote write was
  attempted; no `v0.1.16` draft or release exists.
- Remaining dependencies are recorded in `orchestration/blockers/T-0572.md`:
  deferred `PLAT-002`/AC-04, public signing trust (`NotSigned`),
  AC-10 portable-archive versus no-archive scope, and the exact approved target
  binding. This evidence does not claim publication or a downloaded release.
- No library/UI source code was changed; the final clean check is
  `cargo xtask verify` (part of the passing local CI above).

## Independent review and follow-up

Independent Reviewer returned **CHANGES REQUESTED** on 2026-12-19 because the
card acceptance (publish exact draft and verify download) is not met while
`cargo xtask goal-verify --all` exits 1 on `PLAT-002`; the Reviewer confirmed
the owner-directed bounded-fuzz change, execution-policy fix, UI-smoke fixes and
exact-candidate evidence are honest and do not weaken unrelated gates. It asked
for the following non-blocking items before closure:
- stale 24-hour wording in `RULES.md` and `crates/pdfxi-testkit/src/fuzz.rs`,
  and the wrong RULES section citation in `docs/book/src/security.md` — updated
  in the follow-up commit (candidate staging inputs unchanged);
- privacy-bearing raw captures and scratch under `target/tmp/T0572-human*` —
  removed after review;
- parser fuzz timeout disclosure — added above; the A/B manifest comparison was
  computed in-session before A removal and the retained A log records only the
  A installer hash (low-traceability limitation, disclosed);
- itemized interactive pass list — added above;
- authenticated preflight/draft visibility, public signing trust and
  AC-10/no-archive remain open owner/publication dependencies in
  `orchestration/blockers/T-0572.md`.

T-0572 remains In Progress and is **not** marked Done or accepted; no tag,
draft, release, archive or remote write occurred.
