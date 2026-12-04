# PDFXI handoff — 2026-11-29

> **Start here.** This top section is the live state for a fresh session. The
> 2026-11-20/21 campaign logs are kept below under
> [Historical checkpoints](#historical-checkpoints-2026-11-20--2026-11-21) for
> provenance; do not treat them as current.
>
> Durable sources of truth: `docs/GOAL.md`, `docs/PLAN.md`,
> `docs/features.toml`, the Kanban board, and `orchestration/tasks/*.json`.
> Follow `KANBAN-WORKFLOW.md`: every bug needs a card before work starts.
> `docs/bugs/TRACKER.md` is history only since 2026-12-03.

## Live state

- Repository: `https://github.com/chucky747/pdfxi`, branch `main`, no branches,
  no worktrees. Everything since 0.1.4 is local and **not pushed**.
- HEAD before this docs-only handoff commit: `53215fe`
  (`docs(board): record 0.1.9 verification [T-0395 T-0396]`). Check
  `git log -1 --oneline`; the commit on top of `53215fe` only touches this file,
  `RULES.md` and `docs/bugs/TRACKER.md`.
- Worktree: clean after this handoff commit. `docs/bugs/TRACKER.md` and the
  RULES.md bug-tracker change were introduced in the same commit.
- Claims: none (`orchestration/claims/` is empty).
- Features: **146 rows, 142 verified (58 gui, 84 cli)**
  (`cargo xtask features verify` prints `FEATURES OK`).
- Gates on the current tree:
  - `cargo xtask goal-verify --all` was green at the 0.1.9 release commit
    `eddc8f0`: `GOAL VERIFIED: eddc8f05f4c4b7698f65310515331ea6fa288bf9`.
    `db78fa9`, `53215fe` and this handoff commit are docs/board only.
  - `cargo test -p pdfxi-app --features ui,pdfium`: 699 passed, 0 failed
    (662 in the lib; 5 ignored, including the real OCR test).
  - `cargo test -p pdfxi-edit`: 429 passed, 0 failed.
  - clippy `--all-targets --all-features -- -D warnings` and
    `cargo fmt --all --check`: clean.
- Installed build: **0.1.9**, upgraded in place per-user at
  `%LOCALAPPDATA%\Programs\PDFXI` (setup exit 0). Signed with the local
  self-signed certificate `CN=PDFXI Local Build, O=PDFXI`
  (thumbprint `95A135FA8A63BFCDBE7AB9E874BA5D743A4783C3`), signature `Valid`.
  Desktop and Start Menu shortcuts target
  `%LOCALAPPDATA%\Programs\PDFXI\pdfxi-ui.exe`.
  - setup `pdfxi-setup-0.1.9-windows-x86_64.exe` sha256
    `D920085B6E543A431F3E99656C4C80B599C57AE10A6BCC7ACFF66FA2D5EE344F`
  - portable `pdfxi-portable-0.1.9-windows-x86_64.zip` sha256
    `A7F7F0D9F6E6A558C6368607C4A52CB66E7E70E9205C55B3854D32B52E2BCBF4`
  - install, probe and screenshots: `docs/evidence/release/T-0396.md` and
    `docs/evidence/release/T-0396/`.
- Old bug tracker (history only): `docs/bugs/TRACKER.md`. Open on 2026-11-29: BUG-001 (Recent tiles), BUG-003
  (Edit text needs a separate Recognize step), BUG-004 (whole-page image
  selection on scans), BUG-006 (no top-bar zoom buttons), TASK-002
  (taste-skill audit/install), TASK-005 (human-like e2e test framework).
  Recently fixed: BUG-007 (Ctrl+wheel zoom, 0.1.9), BUG-008 (inline edits and
  reflow resize, 0.1.8).

### Release line

| Version | Checkpoint | Headline |
| --- | --- | --- |
| 0.1.6 | `b5ec217` | Wheel-down scrolls forward; visible **Edit text**; ASCII85/ASCIIHex/RunLength streams |
| 0.1.7 | `52bc720` | Viewer **Recognize text**: searchable layer or editable page |
| 0.1.8 | `281bcc7` | Inline edits extend the line; text resize reflows at the same font size |
| 0.1.9 | `eddc8f0` | Ctrl+wheel / trackpad-pinch zoom around the pointer |

Recent code commits: `2af0083`+`c426346` (T-0388), `71e66f3` (T-0390),
`014e8de` (T-0391), `1beb627` (T-0393), `dcaed00` (T-0395). Evidence/gate
commits: `5f4bdf0`, `7d9fde2`, `db78fa9`; board commits `8bb7fca`, `53215fe`.

## What the installed 0.1.9 does

- **Navigation:** real page rasters at the current zoom; wheel scrolls toward
  later content; Ctrl+wheel and trackpad pinch zoom around the pointer
  (10%-800%, `Zoom: N%`); bottom bar has zoom in/out, fit page, fit width,
  actual size, rotate, page layout, split view and page controls.
- **Edit PDF:** select, move, resize and delete text blocks and images; in-place
  **Edit text** keeps added words on the line and updates the original font;
  text resize changes the wrap width (images scale); **Add text**; **Recognize
  text** with **Add searchable text** and **Make page editable**; **Add image**.
- **Comments, forms, signing:** notes/highlights/replies, AcroForm fill and
  flatten, FDF/XFDF import/export, PFX signing with a verification readout and
  an E-signed badge, signature placement, request-signature mail handoff and a
  local tracker.
- **Other shipped tools:** Organize Pages (rotate/delete/move/extract/split/add
  pages/combine), Export (8 targets), Convert to PDF, Protect/redact/sanitize,
  bookmarks and document properties, notifications and shared-folder review,
  Find, assistant panel with a bounded fenced document excerpt.

Verified end-to-end on the installed builds this session: wheel direction,
filter pages, OCR on a scanned page, inline edit + resize, Ctrl+wheel routing.

## Known limits and open work

1. **Ctrl+wheel installed gesture is not directly automatable.** winit's
   `WM_MOUSEWHEEL` handler calls `update_modifiers`, which reads the physical
   keyboard; posted key messages do not change it, and OS input injection is
   forbidden. The routing is covered by
   `ui::widget_tests::ctrl_wheel_zooms_the_canvas_and_plain_wheel_still_scrolls`;
   the installed build was checked for plain-wheel scroll and the zoom pipeline
   (100% -> 150%).
2. **Edits are block-level, not caret-level.** A block can only be edited as a
   whole; an edited block extends to the page edge, so in a narrow column it can
   grow into the next column until resized.
3. **OCR quality is basic.** Windows OCR at 300 DPI, editable mode rebuilds the
   page in Courier Prime with approximated positions; no deskew, rotation or
   language picker. Searchable mode leaves the image, so Edit PDF still selects
   the image there. The thumbnail can show the old scan until rerender; the
   bottom status can keep a stale label.
4. **Setup cannot replace a running viewer.** Inno exits 5 when a viewer holds
   the files; close it or install the portable package beside it (as done for
   0.1.8 while 0.1.7 had unsaved work). Never force-close a session with unsaved
   work.
5. **CLI has no PDFium.** The packaged `pdfxi.exe` is built without the
   `pdfium` feature, so CLI `render` fails; viewer rendering uses its own
   PDFium. CLI `create ocr` accepts JPEG but rejects RGBA PNG.
6. **Signing proves integrity only.** No trust anchor/store, timestamps, CRL or
   OCSP (T-0267 territory); the badge means the digest matches and the signed
   range covers the file, not that the identity is trusted.
7. **Redaction limits:** vector paths under a mark are not removed; the
   independent verifier scans UTF-8/UTF-16LE text only.
8. **Open tracker items** are the next user-facing queue: BUG-001, BUG-003,
   BUG-004, BUG-006, TASK-002, TASK-005. BUG-003 and BUG-004 overlap: make Edit
   text auto-run OCR on an image-only page and prefer recognized text runs in
   text-edit hit-testing.
9. **Releases 0.1.4-0.1.9 are untagged local checkpoints.** Tag only after a
   clean `goal-verify --all` and the project's release policy allows it.

## Fresh-session checklist

Run from the repository root on Windows/PowerShell:

```powershell
git status --short                     # must be empty before gating
. .\scripts\env.ps1 -Lane integration  # per-lane CARGO_TARGET_DIR
$env:TEMP = (Resolve-Path .\target\tmp).Path; $env:TMP = $env:TEMP
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test -p pdfxi-app --features ui,pdfium
cargo xtask features verify
cargo xtask goal-verify --all
```

Before starting a reported defect: add a Kanban card with the next `BUG-NNN`,
then `cargo xtask claim <task> --lane <lane>`. Put tests, evidence paths and the
installed-build result on the card. Follow `KANBAN-WORKFLOW.md`. A stale or
missing card invalidates acceptance (RULES §2 and
§10).

For UI probes, the posted-message harness lives at
`target\tmp\ui-fix\harness.ps1` (not committed; recreate from
`docs/evidence/app/T-0393.md` and the T-0394/T-0396 evidence if missing).
Two rules learned this session:

- Post mouse-down and mouse-up in **separate frames** (a same-frame pair leaves
  egui's drag state open and buttons never click).
- Keep the test window **under the real cursor**; otherwise winit emits
  `WM_MOUSELEAVE` after each synthetic move and egui drops the release.
- Use UIA `Invoke` for buttons, and read values through `ValuePattern`.
- Never inject OS-level mouse or keyboard input, and never close a user session
  with unsaved changes.

## Packaging and install

```powershell
. .\scripts\env.ps1 -Lane integration
$env:TEMP = (Resolve-Path .\target\tmp).Path; $env:TMP = $env:TEMP
cargo build --workspace --release
cargo build --release -p pdfxi-app --bin pdfxi-ui --features ui,pdfium
$env:PDFXI_SIGN_THUMBPRINT = '95A135FA8A63BFCDBE7AB9E874BA5D743A4783C3'
.\scripts\package.ps1 -SkipBuild
# install (close any running viewer first):
.\target\package\pdfxi-setup-<version>-windows-x86_64.exe /VERYSILENT `
  /SUPPRESSMSGBOXES /CURRENTUSER /NORESTART /TASKS=desktopicon
```

Then verify `pdfxi --version`, the `pdfxi-ui.exe` file version, Authenticode
`Valid`, the desktop shortcut target, and one real UI journey with posted
messages/UIA. Record hashes, signature status, shortcut and screenshots under
`docs/evidence/release/T-XXXX/`.

## Historical checkpoints (2026-11-20 .. 2026-11-21)

The sections below are the Phase 1/feature-acceptance campaign logs. They are
kept for provenance only; counts, commits, blockers (including the old
"unsigned" blocker) and next actions in them are historical.

---

## Phase 1 snapshot (2026-11-20)

- Repository: https://github.com/chucky747/pdfxi (public), branch `main`, no branches.
- HEAD: the commit that added this file; check `git log -1 --oneline`. The release
  evidence commit immediately before it is `91c2639`.
- Worktree: clean when this file was committed (docs-writer's T-0206 changes are in
  the same commit).
- Features: 143 rows - 25 `verified`, 18 `library`, 96 `model`, 3 `replaced`,
  1 `in-progress`.
- `cargo xtask verify`: green (fmt, clippy with `-D warnings`, workspace tests, the
  `ui,pdfium` tests, the PDFium render tests, rustdoc, docs check, citation check).
- `cargo xtask goal-verify --all`: intentionally **red**. It stops with
  `115 feature rows are not verified or replaced` and does not print
  `GOAL VERIFIED`, per ADR 0009.
- Installed build: `986c550` (built before this evidence commit). Installer and
  portable hashes, install layout, shortcut targets, smoke and captures are in
  `docs/evidence/release/T-0202-final-install.md`.
  - setup `pdfxi-setup-0.1.0-windows-x86_64.exe` sha256
    `72e4a613fe6b68b73cecb96bb774b7e7c18705ae9b3bb1ce82679c9475daf91a`
  - portable `pdfxi-portable-0.1.0-windows-x86_64.zip` sha256
    `1171f797ebd51cc01fd2e0df0e5903cf87b222705013049ce13a624fe1be0fb0`
  - installed `pdfxi-ui.exe` sha256
    `B8C82C134CF1428F26EC360C68E93933876DF5EC029D594CC6724975D6BB3ABD`, equals the
    `target/integration/release` build, PE subsystem 2.
- Unsigned: `orchestration/blockers/T-0202-code-signing.md`.

## What this campaign did

- **T-0200** - baseline: release viewer build plus `ui,pdfium` and PDFium test
  suites on the campaign base commit (`docs/evidence/hardening/T-0200.md`).
- **T-0201** - window controls: Windows caption buttons on the right or macOS
  traffic lights on the left, title-bar settings, persisted light/dark/system
  theme and `--controls`/`--light`/`--dark` flags
  (`docs/evidence/ui/T-0201.md`).
- **T-0202** - packaging: GUI-subsystem exe with icon/version/DPI manifest,
  pinned PDFium chromium/8165 loaded from the exe directory, portable zip and
  per-user Inno Setup installer, signing recorded as a blocker
  (`docs/evidence/release/T-0202.md`, final install in
  `T-0202-final-install.md`).
- **T-0203** - honest shell: empty Home, native open, real page sizes, real
  thumbnails and PDFium text for find/selection; all demo and plan-only content,
  including Print and split/tile, removed (`docs/evidence/ui/T-0203.md`).
- **T-0204** - gate: `xtask verify` and CI run the `ui,pdfium` tests; `features
  verify` resolves every cited test against a `#[test]` index; real-world Excel
  PDF fixture; JS wall-clock busy-loop test (`docs/evidence/hardening/T-0204.md`).
- **T-0205** - honest matrix: ADR 0009 adds `library` and `model`; the matrix now
  reflects end-user reachability (`docs/evidence/hardening/T-0205.md`).
- **T-0206** - docs: README, mdBook pages, install page, security page,
  ACCEPTANCE, T-0192 banner, UI review note and this handoff match the shipped
  viewer (`docs/evidence/hardening/T-0206.md`).
- **T-0207** - core: incremental save accepts cross-reference-stream sources and
  appends a matching section; the Excel hybrid fixture round-trips with text
  intact (`docs/evidence/hardening/T-0207.md`).

## Open items

1. **Code signing** - no certificate. Blocker:
   `orchestration/blockers/T-0202-code-signing.md`. Never claim signed binaries.
2. **cargo-deny bans** - `cargo deny check` reports `advisories ok, bans FAILED,
   licenses ok, sources ok`; the bans failure is wildcard `path` dependencies.
   Blocker: `orchestration/blockers/cargo-deny-bans.md`. `deny.toml` unchanged.
3. **115 rows not verified** - 18 `library`, 96 `model`, 1 `in-progress`, minus
   3 `replaced`; the campaign's end condition is not met. Follow-ups are listed in
   ADR 0009 (end-to-end redaction, production signature crypto, forms/CLI and
   GUI wiring, PRINT titles, split bundled rows).
4. **PKG-003 is `in-progress`** - the installer is smoke-tested manually but has
   no automated test; add one before promoting the row.
5. **Password-protected PDFs** - unsupported; detection is a lowercase
   `"password"` string check because pdfium-render exposes no typed load error.
6. **Full rewrite paths** - `save()`, `optimize()` and page-plan output still
   reject xref-stream sources; only incremental save was extended (T-0207).
7. **Find coverage** - progressive: the first 8 pages on open, then two pages per
   frame, so very large documents become searchable gradually.
8. **Native file picker** - implemented with `rfd`, not verified interactively.
9. **`rfd` without `ui`** - `rfd` is a hard dependency, so the non-`ui` build
   warns `unused dependency rfd`; make it optional under the `ui` feature.
10. **mdBook build** - not run; mdbook is not installed. Only `cargo xtask docs`
    (page existence) was checked.
11. **Real install uninstaller** - not exercised in the final round; only the
    isolated `Smoke` AppId install/uninstall in T-0202 R4.2 covers uninstall.

## Resume checklist

Run from the repository root, Windows, PowerShell:

    git status --short                 # must be empty before gating
    cargo fmt --all --check
    cargo clippy --workspace --all-targets --all-features -- -D warnings
    cargo test --workspace
    cargo test -p pdfxi-app --features ui,pdfium
    cargo test -p pdfxi-render --features pdfium
    cargo xtask verify
    cargo xtask goal-verify --all      # expected red: 115 rows, per ADR 0009

Packaging and install (from a clean tree; release build commit first):

    cargo build --release -p pdfxi-app --bin pdfxi-ui --features ui,pdfium
    powershell -NoProfile -File scripts/package.ps1 -Installer -TargetDir target/integration
    powershell -NoProfile -File scripts/package.ps1 -SelfTest
    # then run the produced pdfxi-setup-*.exe /VERYSILENT /SUPPRESSMSGBOXES
    # /CURRENTUSER /NORESTART /TASKS="desktopicon" and verify the Desktop shortcut.

TEMP workaround for restricted agent sessions: Inno Setup (ISCC, the setup exe and
the uninstaller) and `cargo install` refuse to execute helpers from the default
`%TEMP%` with `Access is denied (os error 5)`. Before running them, set:

    $env:TEMP = "$PWD\target\tmp\inno-temp"; $env:TMP = $env:TEMP; New-Item -ItemType Directory -Force $env:TEMP

Captures from the installed build:

    powershell -NoProfile -File scripts/capture-ui.ps1 `
      -Exe "$env:LOCALAPPDATA\Programs\PDFXI\pdfxi-ui.exe" `
      -Out docs/evidence/ui/final-doc-light-windows.png `
      -Arguments '"<repo>\fixtures\realworld\microsoft-excel-2019-sample.pdf" --light --controls=windows'

## Campaign checkpoint (2026-11-20, feature acceptance)

Durable resume point for the feature-acceptance campaign. The live state is
`orchestration/BOARD.md` and `orchestration/claims/`; this section is a summary,
not a replacement.

### Verified in this campaign

Phase 1-3 tasks T-0210..T-0256 as shown on the board, plus T-0269 (docs). Key
commits: `8c1f43b` T-0242 comments UI, `a7f75fa` T-0212 harness coverage,
`e3f665e` T-0237 redaction, `b61322e` T-0254 assistant lockdown, `a5801c3` +
`b1e3ed0` T-0269 security/privacy docs, `390443f` Word COM/signing fallbacks,
`b34abd3` T-0242 status fix. Do not re-derive from chat; use the board.

### In flight right now

- T-0243 forms UI (app lane), T-0265 edit transforms (author lane), T-0249 PFX
  identity (security lane) hold claims. T-0212 form-command coverage is being
  extended by QA.
- T-0242, T-0237, T-0254 and T-0269 claims are released and their work is
  committed.

### Remaining queue

- App: T-0243, T-0244, T-0245, T-0246, T-0231, T-0252, T-0253, T-0255, T-0263,
  T-0264, T-0266. T-0263 needs T-0257; T-0264 needs T-0265.
- Security: T-0257 (depends T-0237).
- Follow-ups: T-0267 (signature trust/store/timestamps/revocation), T-0268
  (redaction form XObject and inline images).
- Final: T-0260 (acceptance scenario/fuzz/perf), T-0261 (docs/notices),
  T-0262 (package/install/captures/handoff/archive).

### Acceptance gates

`cargo xtask verify` and `cargo deny check` are the final gates. Full-workspace
clippy is currently blocked only by the in-flight T-0249
`crates/pdfxi-security/src/pkcs12/decrypt.rs` lint; app and library crates are
clean with `--no-deps`. `cargo xtask goal-verify --all` exits 1 with **113
unfinished rows outside the campaign's acceptance surface**; the covered A-/O-
rows must be verified and the output pasted verbatim, not all 145 rows.

### Open blockers

- T-0202 code signing: no certificate, installer unsigned; never claim signed
  binaries.
- T-0215 Word COM save/export: unavailable on this host; the scenario route and
  any A-27 Word check must state what was actually exercised.
- T-0241 RSA advisory: scoped `deny.toml` ignore plus the `rsa_usage_scope`
  guard; revisit if RSA decryption is added or `rsa` is fixed.
- chrono: resolved; remains transitive through `pdfium-render` only, no ignore.

### Next action

Finish T-0243 rounds A/B, then T-0252/T-0253 assistant work, then the remaining
app tasks. Check each lane's output yourself (tests plus a real-fixture or
installed-build check) before checkpointing; do not trust a summary alone.

### Checkpoint update (2026-11-20, later)

- **T-0249** verified as the narrowed PFX/PKCS#12 slice, commit `c8448d6`:
  `from_pfx` imports Windows PBES1/3DES and PBES2/AES-256 fixtures, signs and
  verifies, typed errors. Trust anchors, Windows certificate store, RFC 3161
  timestamps and CRL/OCSP are T-0267.
- **T-0212** harness form coverage committed `0e426f9`: 94 discovered / 79
  covered / 15 pending / allowlist exactly 2, 23 tests, app gate 481 lib + 23
  harness, exact clippy green for the harness state.
- **Packaging** bundles the user guide, commit `1331a82`: `package.ps1 -Check`
  PASS, installer test 28 assertions PASS (installed `docs\README.md`,
  `security.md`, `privacy.md` hash-equal), staging manifest 46 hashes. Installed
  A-03 (Help opens `exe\docs`) is part of the T-0262 final check.
- **In flight:** T-0243 forms UI (Round A evidence/captures done, Round B
  pending), T-0265 edit transforms (Round A docs done, Round B
  resize/replace), T-0257 sanitize/verification.
- **Counts:** 29 feature rows verified; `cargo xtask goal-verify --all` baseline
  113 unfinished rows outside the campaign acceptance surface.
- **Next:** finish T-0243 Round B, then T-0252/T-0253 assistant work, then the
  remaining app tasks. T-0263 needs T-0257; T-0264 needs T-0265.

### Checkpoint update (2026-11-20, forms, sanitize and markup round)

Durable summary of the round that added forms closure, sanitize/verification and
the first markup batch. `orchestration/BOARD.md` remains the live state.

- **HEAD:** `cafc009` (`fix(orchestration): close the T-0204 fragment notes`).
  Linear history this round: `7fb867c` rules, `0975c34` T-0247 Round A,
  `cafc009` T-0204 fragment repair. Nothing was pushed, rebased or amended.
- **Verified commits this round:**
  - T-0243 forms UI A+B: `2f4da28` (fill text and checkboxes with appearances)
    and `e3a42de` (choice/radio, tab order, reset, flatten, FDF/XFDF import and
    export).
  - T-0257 sanitize and independent verification: `9f5167f` (sanitize hidden
    data, fail-closed residual check, second reader) and `bcf48ab` (scrub XMP on
    every reachable object).
  - T-0268 redaction depth: `baceb98` (form XObject recursion) and `96cf730`
    (inline image pixel redaction, hardened form geometry).
  - T-0247 Round A: `0975c34` (underline, strikeout and ink with indirect `/AP`
    appearances, fail-closed validation, PDFium proof). The task stays
    `in_progress`: Round B owns Line, Square, Circle, Polygon, arrow line
    endings and Stamp.
  - T-0051 external corpora: `d757a52` (pinned and smoke-tested downloads).
  - Earlier in the same campaign: T-0249 `c8448d6` (PFX identity) and T-0265
    `da7834f` (page object transforms).
  - `7fb867c` moved the subagent-model rule from §12 to §2 of `RULES.md`.
- **Feature counts:** 145 rows - 32 `verified`, 30 `library`, 80 `model`,
  3 `replaced`. `cargo xtask verify` reports VERIFY OK and
  `cargo xtask features verify` reports `FEATURES OK: 145 rows, 32 verified`.
- **In flight (claims held, nothing of theirs committed here):**
  - T-0252 assistant Connect screen and model picker (app lane).
  - T-0267 trust anchors, Windows certificate store and revocation (security
    lane).
  - T-0247 Round B shapes and stamps (author lane).
- **Remaining app queue after T-0252:** T-0253 assistant panel, T-0245
  signatures and E-signed badge, T-0231 organize/combine, T-0244 export card,
  T-0255 bookmarks and properties, T-0246 shared review, T-0266 convert,
  T-0263 protect/redact, T-0264 edit UI. Then the final tasks: T-0260
  acceptance scenario/fuzz/perf, T-0261 docs, T-0262 package, install,
  captures and archive.
- **Blockers and documented limits:**
  - T-0202: installer and binaries are unsigned; never claim signed output.
  - T-0215: Word COM save/export is unavailable on this host, so A-27 Word
    coverage is open/read only.
  - T-0241: scoped `deny.toml` RSA advisory ignore with the `rsa_usage_scope`
    guard; revisit if RSA decryption is added.
  - T-0243: flatten removes active fields, but incremental save may retain
    unreferenced bytes; documented in the T-0243 evidence.
  - T-0268: vector paths under a redaction mark are not removed; documented
    limit.
  - T-0257: the independent verifier scans UTF-8 and UTF-16LE text only.
- **Subagent rule:** dispatch subagents only with `opencode-go/hy4-flash-free`
  or `opencode-go/deepseek-v4.1-flash`, never a Claude model
  (`RULES.md` §2).
- **Fragment repair:** `orchestration/feature-updates/T-0204.toml` had an
  unterminated `notes` block that aborted every full `features apply`; it is
  repaired and committed in `cafc009`, and a full apply parses again.

### T-0253A checkpoint (2026-11-20, assistant panel Round A)

- **Commit:** `feat(app): add assistant panel with ask stop and citations
  [T-0253]`, a direct child of `0111386` (T-0252). Linear history, not pushed,
  no amend/rebase. HEAD after = that commit (`git log -1 --oneline`).
- **Task state:** T-0253 stays `in_progress` for Round B. The fragment
  `orchestration/feature-updates/T-0253.toml` carries empty `feature_rows` and
  `promoted_rows`, so no matrix row changed and `docs/features.toml` is not in
  the commit. SEC-013 is not claimed.
- **Integrator gates** (`target/integration`, `PDFIUM_PATH` set, TEMP/TMP under
  `target/tmp`): `cargo fmt -p pdfxi-app -- --check` EXIT=0;
  `cargo clippy -p pdfxi-app --all-targets --features ui,pdfium -- -D warnings`
  EXIT=0; `cargo test -p pdfxi-app --features ui,pdfium` EXIT=0 with
  **517 lib + 24 harness + 0 doctests, 0 failed**;
  `RUSTDOCFLAGS=-D warnings cargo doc -p pdfxi-app --no-deps` EXIT=0.
  `cargo xtask features verify` reports `FEATURES OK: 145 rows, 32 verified`.
- **Captures:** the four `docs/evidence/ui/t0253-assistant-{light,dark}-{windows,macos}.png`
  were retaken from the final release binary
  `target/lanes/app6/release/pdfxi-ui.exe` (22:22:07, 10,177,024 B), all
  1920x1200 and 124-141 KB, reviewed with no user path or invented document
  content. The first set predated that binary and was replaced.
- **Evidence:** `docs/evidence/ui/T-0253.md` (517 in the Gates block);
  `docs/evidence/ui/T-0252.md` records the removed auto-probe; ADR 0011 has the
  credential-lifetime amendment. `orchestration/blockers/T-0253.md` and
  `T-0253-harness-coverage.md` are resolved records kept for the permission gap.
- **What landed:** three placements (command-bar pill, Tools row, rail) dispatch
  `AppCommand::AiAssistant`; connected conversation with ask/Enter, "Thinking..."
  and exactly one Stop; page-citation chips dispatch `AssistantCitation(page)` ->
  `GoToPage(page - 1)` and disable past the page count; one session per
  conversation reset on tab change; six panel commands routed through dispatch so
  the T-0212 gate passes; the harness lists the six variants in `PENDING_COVERAGE`
  with `all_commands()` unchanged.
- **Round B queue:** locked session (`create_locked_session`, `attach_locked_mcp`,
  `BudgetedTools`), document-grounded answers, summarize and key-insights
  presets, streaming, a session-reuse + `set_model` test, explicit session delete
  on stop/disconnect, SEC-013 promotion, then the docs refresh (`shell/help.rs`
  privacy text, `docs/book/src/privacy.md`, `docs/book/src/security.md`) which
  still describe the panel as inert.
- **Carried limits:** no document text is sent yet (the captures use a greeting
  on purpose); citations are text-only, not coordinate-based; the pending
  harness reasons for connect/ask/stop/disconnect are stale and can be promoted
  with a `status`/`active_rail` proof once a headless seam exists.

### T-0253B checkpoint (2026-11-20, assistant document grounding)

- **Commit:** `feat(app): ground the assistant with a fenced document excerpt
  [T-0253]`, a direct child of `35e721c` (T-0253A). Linear history, not pushed,
  no amend/rebase. HEAD after = that commit (`git log -1 --oneline`).
- **Task state:** T-0253 is `verified`; its claim is released. T-0270 stays
  `verified` - its diagnostic probe is deleted from the tree and the captured
  probe output lives in `target/tmp/t0253-visibility.txt`, summarised in
  `orchestration/blockers/T-0253-grounding.md`. T-0245 (signature UI, E-signed
  badge, request-signature tracker) is the next app task.
- **ADR 0013 (accepted):** assistant grounding does not use OpenCode's
  client-MCP tool route. Live on OpenCode 2.3.2 with `opencode-go/hy4-flash-free`
  the attach completes and the service lists all five tools, but the model never
  receives their schemas (`tool_names=[]`, `tool_calls=[]`), with prefixed
  allows, unprefixed allows, attach-before-session and a second prompt. The app
  therefore sends a bounded, fenced prompt excerpt: `DocumentSnapshot` plus
  `prompt_excerpt(24_000)` built on the UI thread at Ask time, an
  untrusted-document instruction, an `<untrusted-document-text>` fence with a
  neutralised terminator, the included page range and a truncation marker. The
  session stays locked deny-all with an exact read-back and no MCP, shell, file,
  network or edit tool wired. `BudgetedTools` and the MCP attach stay library
  capabilities in `pdfxi-assistant` that the app does not call.
- **Matrix:** `cargo xtask features verify` reports `FEATURES OK: 145 rows,
  33 verified`. `cargo xtask features apply --clean --task T-0253` merged 0
  `[[feature]]` rows because the fragment's `feature_rows` list is empty; the
  fragment carries the decision, tests and captures, and the integrator promoted
  **SEC-013** to `verified` directly against the ADR 0013 design (locked session
  plus bounded fenced excerpt - never active pdfxi tools). No other row changed
  (row-by-row diff: only SEC-013).
- **Integrator gates** (`target/integration`, `PDFIUM_PATH` set): `cargo fmt
  --all --check` EXIT=0; `cargo clippy --workspace --all-targets --all-features
  -- -D warnings` EXIT=0; `cargo test -p pdfxi-app --features ui,pdfium` EXIT=0
  with **537 lib + 24 harness, 0 failed**; `RUSTDOCFLAGS=-D warnings cargo doc
  -p pdfxi-app --no-deps` EXIT=0; `cargo build --release -p pdfxi-app --bin
  pdfxi-ui --features ui,pdfium` EXIT=0.
- **`cargo xtask verify` is red at this checkpoint for an environment reason, not
  code:** the workspace suites and the app/PDFium suites pass, then
  `cargo test -p pdfxi-assistant --doc` exits 101 immediately after "all
  doctests ran" - the host blocks executing the merged doctest binary from the
  default `%TEMP%` (the documented `TEMP`/`TMP` restriction in the project
  memory). That crate was not touched by this checkpoint. The T-0253B commit is
  therefore made on the green app gates that the orchestrator also ran
  independently; re-run `cargo xtask verify` with `TEMP`/`TMP` under
  `target/tmp` at quiescence.
- **`cargo deny check`:** not re-run here for this checkpoint (no dependency,
  `Cargo.lock` or `Cargo.toml` change; green at `35e721c`).
- **Captures:** the four `docs/evidence/ui/t0253-assistant-{light,dark}-{windows,macos}.png`
  were retaken with the B2 presets against the local OpenCode 2.3.2 service and
  `opencode-go/hy4-flash-free`, and reviewed by the orchestrator. All four are
  1920x1200 and 161-182 KB; light/macos shows Page 1 and Page 2 citation chips.
  The grounded proof is the page-1 sentence "amber compass lantern", which exists
  only in the fixture.
- **What landed:** `assistant_tools.rs` (snapshot, page text, search, selection,
  outline, fenced 24K excerpt with a neutralised terminator), the locked-session
  turn in `assistant_chat.rs` (version gate, deny-all ruleset, exact read-back,
  session reuse, summarize and key-insights presets), a locked-session stub in
  `assistant_stub.rs`, command and help text updates, and the harness coverage in
  `tests/ui_controls.rs`.
- **Docs:** `docs/decisions/0013-assistant-document-grounding-fallback.md`,
  `docs/evidence/ui/T-0253.md` (Round B section), and the privacy/security pages
  now state that the question plus a bounded excerpt go to the local service and
  nothing else.
- **Limits:** the excerpt is 24K chars, so very large documents are partially
  grounded and the prompt says which pages were included; there is no on-demand
  page fetch. If a later OpenCode build exposes client-MCP tools to the model,
  revisit ADR 0013.

### T-0245A checkpoint (2026-11-20, document session signing, T-0245 round A)

- **HEAD before:** `3b7c595` (`feat(app): ground the assistant with a fenced
  document excerpt [T-0253]`). **HEAD after:** this checkpoint commit
  (`feat(document): add session signing with incremental revisions [T-0245A]`;
  `git log -1 --oneline`). Linear history, not pushed, no amend/rebase.
- **Task state:** T-0245A is `verified`; its claim is released. T-0255 (app
  lane, bookmarks panel and document-properties dialog) is `in_progress` and
  holds its claim. T-0245 (signature UI, E-signed badge, request-signature
  tracker) stays `queued` as round B.
- **What landed:** `DocumentSession::sign(&SigningIdentity, &SignOptions) ->
  Result<SignatureReport, SessionError>` in `crates/pdfxi-document/src/session.rs`.
  It calls `pdfxi_security::sign_pdf` on the session document and keeps the
  original session bytes as the exact prefix plus one incremental revision;
  it never calls `edit_full`/`Document::save`. On success it reparses the signed
  bytes, sets `current_digest` (so `is_dirty()` is true), pushes one
  `Revision { start_len, delta, before, after }` and clears redo. On any error
  the unchanged bytes are reparsed, so document, history and redo are intact.
  Encrypted sessions are refused before any byte is produced with the new typed
  `SessionError::EncryptedSignUnsupported` (a signature over decrypted plaintext
  would not cover the bytes on disk). Prefix mismatch reloads and returns
  `RevisionMismatch`. ADR 0010 point 3 remains the design basis.
- **Test:** `crates/pdfxi-document/tests/signing.rs` ->
  `session_signs_saves_reopens_and_detects_tampering` (`#[ignore]`, because
  `crates/pdfxi-security/tests/fixtures/pfx/leaf-aes256.pfx` holds a private key
  and `.pfx` is gitignored; public password `pdfxi-test-pfx`). It signs
  `fixtures/realworld/microsoft-excel-2019-sample.pdf`, asserts the exact
  prefix, one revision, redo cleared and dirty, saves and reopens with unchanged
  page count and page-1 text, gets `Valid`/`bytes_match`/`covers_entire_file`,
  then flips one byte inside the signed range and asserts `Tampered`. Run it
  explicitly with:
  `cargo test -p pdfxi-document --test signing -- --ignored --nocapture`.
- **Integrator gates** (`target/integration`, `PDFIUM_PATH` set, TEMP/TMP under
  `target/tmp`): `cargo fmt -p pdfxi-document -- --check` EXIT=0;
  `cargo clippy -p pdfxi-document --all-targets --all-features -- -D warnings`
  EXIT=0; `cargo test -p pdfxi-document` EXIT=0 with **2 lib + 6 session,
  1 ignored signing, 0 failed**; the ignored signing test EXIT=0
  (**1 passed**); `RUSTDOCFLAGS=-D warnings cargo doc -p pdfxi-document
  --no-deps` EXIT=0. `cargo xtask features verify` reports `FEATURES OK: 145
  rows, 33 verified` - unchanged, because T-0245A is a library slice of T-0245
  and the signing row stays `library` until the app shell verifies it. No
  `orchestration/feature-updates/T-0245A.toml` fragment was written by the lane;
  nothing was merged into `docs/features.toml`.
- **Evidence:** `docs/evidence/core/T-0245A.md`.
- **Scope discipline:** the app workspace (`crates/pdfxi-app/**`) was neither
  staged nor tested here; the T-0255 in-flight work stays out of this commit.
- **Next:** finish T-0255 (bookmarks panel and document-properties dialog), then
  T-0245 round B (Sign panel, E-signed badge, request-signature tracker) on top
  of `DocumentSession::sign`.

### T-0255A checkpoint (2026-11-20, real-PDF outline reader and writer)

- **HEAD before:** `ed06a67` (`feat(document): add session signing with
  incremental revisions [T-0245A]`). **HEAD after:** this checkpoint commit
  (`checkpoint(acceptance): real-PDF outline reader and writer [T-0255A]`;
  `git log -1 --oneline`). Linear history, not pushed, no amend/rebase.
- **Task state:** T-0255A is `verified`; its claim is released after this
  checkpoint. T-0255 (app lane, bookmarks panel and document-properties dialog)
  is back to `queued` and now `depends_on` T-0255A. T-0245 (signature UI,
  E-signed badge, request-signature tracker) stays `queued` as round B and keeps
  its app claim, which is deliberately left held and uncommitted here.
- **What landed:** `crates/pdfxi-edit/src/navigation/document_outline.rs` adds a
  document-backed outline bridge to `pdfxi_edit::navigation`:
  `read_outline(&Document) -> Result<OutlineRead, OutlineReadError>` and
  `write_outline(&mut Document, &Outline) -> Result<(), OutlineWriteError>`,
  with `OutlineRead`, `OutlineIssue`, `OutlineIssueReason`, `OutlineReadError`,
  `OutlineWriteError` and the `MAX_OUTLINE_ITEMS`/`MAX_OUTLINE_DEPTH` bounds.
  The reader walks the catalog `/Outlines` tree, resolves `/Dest` and `/A` GoTo
  page references to zero-based indexes (including named destinations) and
  reports unresolvable ones as typed issues; the writer installs the edited
  tree as real catalog `/Outlines` with `/Parent`/`/First`/`/Last`/`/Next`/
  `/Prev` and page references, creating `/Outlines` on first add. Malformed
  trees are typed errors, never panics.
- **Tests:** `cargo test -p pdfxi-edit` EXIT=0 with **405 passed, 0 failed**
  (359 lib + 5 object_render + 13 annotations + 27 redaction + 1 text_render +
  0 doctests). All 13 `document_outline` tests pass, including
  `f32_overflow_coordinate_is_an_issue_and_other_items_still_read`, the
  PowerPoint read -> edit -> write -> PDFium-reopen round trip, the no-outline
  case and the malformed-input cases. `cargo fmt -p pdfxi-edit -- --check`
  EXIT=0; `cargo clippy -p pdfxi-edit --all-targets --all-features -- -D
  warnings` EXIT=0; `RUSTDOCFLAGS=-D warnings cargo doc -p pdfxi-edit
  --no-deps` EXIT=0. These were rerun in `target/integration` after the final
  fix; the full workspace was intentionally not rerun while the app lane is
  mid-edit.
- **PDFium limit:** this workspace's PDFium binding exposes no bookmark
  traversal, so PDFium cannot independently read outline titles/pages. PDFium
  is the independent file-validity and page-tree check on the saved bytes (3
  pages on the PowerPoint fixture); PDFXI's reader asserts the outline order,
  titles and destination pages. The writer also leaves superseded outline
  objects unreachable in the file.
- **Matrix:** `cargo xtask features verify` reports `FEATURES OK: 145 rows, 33
  verified` - unchanged, because the T-0255A fragment promotes nothing
  (VIEW-008 stays `model`, MANAGE-001 stays `library` until the app lane lands
  the visible surface). Nothing was merged into `docs/features.toml`.
- **Evidence:** `docs/evidence/hardening/T-0255A.md`;
  `orchestration/feature-updates/T-0255A.toml`;
  `orchestration/blockers/T-0255-outline-bridge.md` records the library gap as
  resolved with the app pane still outstanding.
- **Scope discipline:** no `crates/pdfxi-app/**` path was staged. The in-progress
  signature UI work (T-0245) stays uncommitted and its claim held.
- **Next:** T-0245 round B (Sign panel, E-signed badge, request-signature
  tracker), then T-0255 app (bookmarks panel wired to the new bridge, plus the
  document-properties dialog).

### T-0260A checkpoint (2026-11-21, fuzz targets for redaction and edit paths)

- **HEAD before:** `b26a24d` (`checkpoint(acceptance): real-PDF outline reader and
  writer [T-0255A]`). **HEAD after:** this checkpoint commit
  (`checkpoint(acceptance): fuzz targets for redaction and edit paths [T-0260A]`;
  `git log -1 --oneline`). Linear history, not pushed, no amend/rebase.
- **Task state:** T-0260A is `verified` and its claim is released. T-0245
  (signature UI, E-signed badge, request-signature tracker) is `in_progress`
  and its app claim stays held and uncommitted. T-0261A (docs) and T-0255
  (bookmarks/properties) are `queued`. The board was regenerated with
  `cargo xtask board` and shows T-0260A `verified`, T-0245 `in_progress`,
  T-0255 `queued`.
- **What landed:** fuzz targets for `content`, `crypto`, `filters`, `forms`,
  `parser` (harness updates) plus new `edit` and `redaction` targets driving
  `pdfxi-edit` redaction and annotation/content-edit paths on real bytes. New
  `fuzz/entry` harness with a `seed_corpus` test and committed seed corpora
  under `fuzz/corpus/edit` and `fuzz/corpus/redaction`.
- **Verification (cited from the lane, not rerun here):** `cargo test
  --manifest-path fuzz/entry/Cargo.toml` -> 7 passed, 0 failed;
  `cargo check --manifest-path fuzz/Cargo.toml --all-targets` exits 101 in the
  pre-existing `libfuzzer-sys` build with MinGW g++, recorded verbatim in
  `orchestration/blockers/T-0260A-fuzz-toolchain.md`; fuzz-entry `cargo fmt`
  and `cargo clippy` are green per the lane and its evidence. The full
  workspace was intentionally not rerun while the app and docs lanes are
  mid-edit.
- **Matrix:** `cargo xtask features verify` reports `FEATURES OK: 145 rows,
  33 verified` - unchanged; this fuzz slice promotes no matrix row and
  `docs/features.toml` is not in the commit.
- **Evidence:** `docs/evidence/acceptance/T-0260A.md`;
  `orchestration/feature-updates/T-0260A.toml`;
  `orchestration/blockers/T-0260A-fuzz-toolchain.md`.
- **Scope discipline:** no `crates/pdfxi-app/**`, `docs/book/**`, or
  `docs/evidence/ui/**` path was staged. The in-flight T-0245 app work and
  T-0261A docs work stay uncommitted with their claims held.
- **Next:** T-0245 round B and T-0261A docs land, then T-0262 final
  package/install/captures/handoff.

### T-0245B checkpoint (2026-11-21, signing card, verification and E-signed badge)

- **HEAD before:** `6ed8e82` (`checkpoint(acceptance): fuzz targets for redaction
  and edit paths [T-0260A]`). **HEAD after:** this checkpoint commit
  (`checkpoint(acceptance): signing card, verification and E-signed badge
  [T-0245B]`; `git log -1 --oneline`). Linear history on `main`, not pushed, no
  amend/rebase.
- **Task state:** T-0245 stays `in_progress` - this is a partial round-B slice:
  A-20 (signing card, verification readout and E-signed badge) is served, while
  A-25 (drawn/typed/image signature placement) and A-31 (request-signature by
  email plus the returned-copy tracker) remain open. T-0245A (document session
  signing) stays `verified`; T-0267 (trust/store/timestamps/revocation) stays
  `in_progress`; T-0255 stays `queued`. T-0245 is **not released** and no claim
  is released here.
- **What landed:** a signing card reachable from the command bar, the Tools row
  and `--tool=sign` through `AppCommand::Sign` under the new `Capability::Signing`;
  PKCS#12 import via `SigningIdentity::from_pfx` with immediate password clear;
  a typed signature appearance plus incremental signature revision through
  `DocumentSession::sign`; a verification readout (status, signer, SHA-256,
  time, whole-file coverage, append-after check, honest "identity not verified"
  while no trust anchor exists); an E-signed badge gated on
  `Valid && bytes_match && covers_entire_file && !appended_after_signature` and
  scoped to the active tab/byte state; and `verify_signature_on_open` so the
  badge shows on open for a signed file and clears for an unsigned one. New
  `crates/pdfxi-app/src/shell/signing.rs` plus capabilities, commands,
  document_view, session, mod and ui.rs wiring.
- **Verification (cited from the orchestrator's final run in `target/integration`,
  not rerun here):** `cargo fmt --all --check` EXIT=0; `cargo clippy -p pdfxi-app
  --all-targets --features ui,pdfium -- -D warnings` EXIT=0; `cargo test -p
  pdfxi-app --features ui,pdfium` EXIT=0 with **546 lib + 24 harness passed,
  0 failed, 4 ignored**. The four ignored signing tests pass:
  `write_signed_capture_fixture`,
  `signed_badge_and_readout_are_scoped_to_the_signing_tab`,
  `signed_document_verifies_and_tampering_clears_the_badge`, and
  `signature_is_verified_when_the_signed_document_opens`. The six captures were
  reviewed by the orchestrator. (The lane fragment's inline note records an
  earlier 544-lib count; 546 is the authoritative final figure.)
- **Matrix:** `cargo xtask features verify` reports `FEATURES OK: 145 rows,
  33 verified` - unchanged; this partial slice promotes no row. The T-0245
  fragment has empty `feature_rows`/`promoted_rows`, `status = "partial"`; SEC-005
  and FORMS-010 stay as they are until A-25/A-31 land, and SEC-006 is T-0267.
  `docs/features.toml` is not in the commit.
- **Evidence:** `docs/evidence/ui/T-0245.md` and the six
  `docs/evidence/ui/t0245-{sign,badge}-{light,dark}-{windows,macos}.png`
  captures; fragment `orchestration/feature-updates/T-0245.toml`.
- **Scope discipline:** only the approved paths were staged. `docs/book/**`,
  `docs/evidence/acceptance/**` and `orchestration/feature-updates/T-0261A.toml`
  were explicitly excluded - the T-0261A docs lane is mid-edit and its claim
  stays held. The regenerated board shows T-0245 `in_progress` and T-0255
  `queued`.
- **Next:** finish T-0245 (A-25 placement and A-31 request/tracker), then T-0261A
  docs, T-0255, and T-0262 final package/install/captures/handoff.

### T-0261A checkpoint (2026-11-21, shipped-tool guides and security pages)

- **HEAD before:** `fc59072` (`checkpoint(acceptance): signing card, verification
  and E-signed badge [T-0245B]`). **HEAD after:** this checkpoint commit
  (`checkpoint(docs): shipped-tool guides and security pages [T-0261A]`;
  `git log -1 --oneline`). Linear history on `main`, not pushed, no amend/rebase.
- **Task state:** T-0261A is `verified`; its claim is released after this
  checkpoint. T-0245 stays `in_progress` with its app claim held and untouched;
  T-0245 round C has not started. T-0261 stays `queued` as the final close-out
  that will re-check these pages against the installed build. The regenerated
  board shows T-0261A `verified`, T-0245 `in_progress`.
- **What landed:** a task page per viewer surface reachable in the current build
  (open/save/print, library, pages panel, comments, Fill & Sign, signing, search,
  assistant), nested under a rewritten `SUMMARY.md` and `gui.md` overview; a
  rewritten `security.md` plus `security/signatures.md`,
  `security/assistant-data.md` and `security/redaction.md`; `notices.md` for the
  bundled Courier Prime font and the seven assistant crates; and corrections to
  `privacy.md` and `forms.md`. The pages describe the shipped code, not the plan:
  the stale `Ctrl+O` hint, 2 GiB input cap, atomic save, exact encrypted-save
  refusal, 8 MiB XFDF/FDF cap, 10,000 search-match cap, 24,000-character fenced
  assistant excerpt, and the `Valid && bytes_match && covers_entire_file &&
  !appended` E-signed badge condition. Signing proves integrity, not identity;
  vector paths under a redaction mark are a named limit.
- **Integrator gates:** `cargo xtask board` regenerated `orchestration/BOARD.md`
  and confirms T-0261A `verified`. `cargo xtask features verify` reports
  `FEATURES OK: 145 rows, 33 verified` (unchanged; three non-test `tests`
  citations skipped). `cargo xtask docs` was run by the lane in
  `target/integration` and printed `DOCS OK` (exit 0); the lane's recursive
  relative-link pass over `docs/book/src` printed `ALL LOCAL LINKS RESOLVE`.
  Both are cited from the lane and its evidence; the workspace was not rerun.
- **Matrix:** the T-0261A fragment carries empty `feature_rows` and
  `promoted_rows`; no feature-row status changed and `docs/features.toml` is not
  in the commit.
- **Evidence:** `docs/evidence/acceptance/T-0261A.md` (full verification block);
  fragment `orchestration/feature-updates/T-0261A.toml`.
- **Scope discipline:** only the approved paths were staged. No `crates/**`,
  `fuzz/**` or `docs/evidence/ui/**` path was staged; `git status` before staging
  showed nothing staged at all. The T-0245 app work stays uncommitted with its
  claim held.
- **Next:** T-0245 round C (A-25 placement, A-31 request/tracker) on the app
  lane, then T-0261 close-out and T-0262 final package/install/captures/handoff.

### T-0260B checkpoint (2026-11-21, open/edit/save performance budgets)

- **HEAD before:** `85a8d3c` (`checkpoint(docs): shipped-tool guides and security
  pages [T-0261A]`). **HEAD after:** this checkpoint commit
  (`checkpoint(acceptance): open, edit and save performance budgets [T-0260B]`;
  `git log -1 --oneline`). Linear history on `main`, not pushed, no amend/rebase.
- **Task state:** T-0260B is `verified`; its claim is released after this
  checkpoint with `cargo xtask release T-0260B`. T-0245 stays `in_progress` with
  its app claim held and uncommitted (A-25 placement and A-31 request/tracker are
  mid-edit). T-0267 stays `in_progress`; T-0260, T-0261 and T-0262 stay `queued`.
  The regenerated board shows T-0260B `verified` and T-0245 `in_progress`.
- **What landed:** a measurement-only slice - no shipping code and no feature
  row. `docs/evidence/acceptance/T-0260B.md` records the method, toolchain and
  every number; `T-0260B-measure.rs` + `T-0260B-measure.ps1` are a docs-only
  harness that drives the shipping crates (`pdfxi-core`, `pdfxi-document`,
  `pdfxi-edit`) over `fixtures/realworld/**` (2 warm-up + 7 measured iterations
  per case, five independent rounds, page count / annotation count / single
  revision / save-reopen checked each run); `orchestration/blockers/T-0260B-budget.md`
  records the two derived-budget save breaches; the fragment is empty; the task
  JSON carries status `verified`.
- **Verification (cited from the QA lane's recorded run, not rerun here):**
  `cargo xtask bench --report` -> 18 metrics, 0 breaches, 0 regressions, baseline
  present, in-memory harness (it has no edit case and never reads the real
  corpus, so it cannot answer this task alone). Real-corpus measurement: open and
  one incremental annotation edit pass every derived and absolute budget on all
  five fixtures (worst tracked medians 0.6685 ms open, 0.5661 ms edit). Save has
  two breaches of the derived 5 ms-floor rule only - `browser-print.pdf` 15.1668
  ms vs 6.25 ms and `microsoft-excel-2019-sample.pdf` 10.4397 ms vs 10.0 ms - both
  under 1% of the 2000 ms absolute budget, recorded in the blocker; no budget was
  weakened. `pdfxi-testkit` -> 155 passed, 0 failed. The 500-page reference row
  re-measured through `bench_open_500`: `open_median_ms=1.2816`, `first_page_ms=0.0044`.
- **Integrator gates (run here):** `cargo xtask board` regenerated
  `orchestration/BOARD.md` and confirms T-0260B `verified`;
  `cargo xtask features verify` reports `FEATURES OK: 145 rows, 33 verified`
  (three non-test `tests` citations skipped). No app/core/workspace rerun while
  T-0245 is mid-edit.
- **Matrix:** the T-0260B fragment carries empty `feature_rows` and
  `promoted_rows`; no feature-row status changed and `docs/features.toml` is not
  in the commit.
- **Evidence:** `docs/evidence/acceptance/T-0260B.md`,
  `docs/evidence/acceptance/T-0260B-measure.rs`,
  `docs/evidence/acceptance/T-0260B-measure.ps1`,
  `orchestration/feature-updates/T-0260B.toml`,
  `orchestration/blockers/T-0260B-budget.md`, `orchestration/tasks/T-0260B.json`.
- **Scope discipline:** `git status` before staging showed nothing staged at all.
  Only the approved paths were staged: no `crates/**`, no `docs/evidence/ui/**`,
  and `orchestration/feature-updates/T-0245.toml` was explicitly excluded. The
  in-flight T-0245 A-25/A-31 app work stays uncommitted with its claim held.
- **Next:** T-0245 round C (A-25 placement, A-31 request/tracker) on the app
  lane, then T-0261 close-out and T-0262 final package/install/captures/handoff.

### T-0245C checkpoint (2026-11-21, Fill & Sign signature placement and request tracker model)

- **HEAD before:** `7620c38` (`checkpoint(acceptance): open, edit and save performance budgets [T-0260B]`). **HEAD after:** this checkpoint commit (`checkpoint(acceptance): Fill & Sign signature placement and request tracker model [T-0245C]`; `git log -1 --oneline`). Linear history on `main`, not pushed, no amend/rebase.
- **Task state:** T-0245 stays `in_progress` - another partial round-B/C slice: A-20 (signing card, verification readout and E-signed badge) and A-25 (Fill & Sign typed/drawn/image signature placement) are served, and the A-31 request-signature **tracker data model** is added. The A-31 UI/tracker panel (request-by-email handoff plus returned-copy import/notification) remains, so T-0245 is **not released** and no claim is released here. T-0245A stays `verified`; T-0267 stays `in_progress`; T-0255 stays `queued`. The regenerated board shows T-0245 `in_progress`.
- **What landed:** a separate Place-signature card and `AppCommand::PlaceSignature` with its own `signature_place` state, so Fill & Sign placement never loads a PFX or calls `DocumentSession::sign`. Type commits a stamp, Draw maps the pad's normalized points to an `/Ink` stroke, and Image magic-detects PNG/JPEG and embeds page content; each placement is one undoable session edit that marks the document dirty and survives save/reopen (fixed bottom-right; no drag, resize or multi-page). New `crates/pdfxi-app/src/shell/sign_request.rs` adds the A-31 request-signature tracker data model. Capability/command/mod/tools-panel/ui.rs wiring plus `tests/ui_controls.rs` coverage.
- **Verification (cited from the orchestrator's final run in `target/integration`, not rerun here):** `cargo fmt --all --check` EXIT=0; `cargo clippy -p pdfxi-app --all-targets --features ui,pdfium -- -D warnings` EXIT=0; `cargo test -p pdfxi-app --features ui,pdfium` EXIT=0 with **553 lib + 25 ui_controls passed, 0 failed, 4 ignored**. The three `signature_place` tests and four `sign_request` tests pass.
- **Integrator gates (run here):** `cargo xtask board` regenerated `orchestration/BOARD.md` and confirms T-0245 `in_progress`; `cargo xtask features verify` reports `FEATURES OK: 145 rows, 33 verified` (three non-test `tests` citations skipped). A-25/A-31 promote nothing this slice; `docs/features.toml` is not in the commit.
- **Matrix:** the T-0245 fragment carries empty `feature_rows` and `promoted_rows`; no feature-row status changed. SEC-005/FORMS-010 stay as they are until the A-31 UI/tracker panel lands; SEC-006 is T-0267.
- **Evidence:** `docs/evidence/ui/T-0245.md`; fragment `orchestration/feature-updates/T-0245.toml`. Task JSON `orchestration/tasks/T-0245.json` carries status `in_progress` (already committed, unchanged here).
- **Scope discipline:** `git status` before staging showed nothing staged at all, and no modified/untracked path was under `docs/evidence/acceptance/**`, `docs/book/**` or `fuzz/**`. Only the approved paths were staged; those three directories were excluded. The A-31 UI/tracker-panel work stays out of this commit.
- **Next:** finish the A-31 request-by-email handoff and returned-copy tracker panel, then release T-0245; then T-0261 close-out and T-0262 final package/install/captures/handoff.

### T-0245D checkpoint (2026-11-21, signature request by email and local tracker)

- **HEAD before:** `9c2103a` (`checkpoint(acceptance): Fill & Sign signature placement and request tracker model [T-0245C]`). **HEAD after:** this checkpoint commit (`checkpoint(acceptance): signature request by email and local tracker [T-0245D]`; `git log -1 --oneline`). Linear history on `main`, not pushed, no amend/rebase.
- **Task state:** T-0245 is `verified`; its claim is released after this checkpoint with `cargo xtask release T-0245`. All three acceptance items are served: A-20 (signature with an E-signed badge only when the digest check passes on an unmodified document), A-25 (Fill & Sign typed/drawn/image signature placement) and A-31 (request signature by email with a local tracker that updates on import of the signed copy). T-0245A stays `verified`; T-0267 stays `in_progress`; T-0255 stays `queued`. The regenerated board shows T-0245 `verified`.
- **What landed:** the A-31 request-by-email UI handoff on the Sign card. "Request signature" takes recipient, optional subject and message and passes a `mailto:` URL built by `request_mailto_url` to the platform mail client (Simple MAPI with a reveal-in-folder fallback); PDFXI makes no network call and a request is recorded only after the launcher accepts the URL. The local TSV tracker at `%APPDATA%\PDFXI\sign-requests.tsv` (Windows) or `$XDG_CONFIG_HOME/PDFXI/sign-requests.tsv` (elsewhere) escapes fields and loads corrupt files as empty. The "Tracked requests" list shows recipient, document file name and pending/signed. `open_document_session` marks a pending request signed when a returned copy's path matches or its signer subject contains the recipient (`mark_signed_for`), saves and reports the match. `AppCommand::RequestSignature` ("request-signature", alias "request-sign") opens the card from the Tools row (hidden without a document) and `--tool=request-signature`; the command never sends. New shell wiring in `settings.rs`, `shell/capabilities.rs`, `shell/commands.rs`, `shell/session.rs`, `shell/sign_request.rs`, `shell/signing.rs`, `shell/tools_panel.rs`, `ui.rs`, plus `tests/ui_controls.rs`. No `sign_request_ui.rs` file exists in the tree (it was deleted before commit and is absent from `git status`).
- **Verification (cited from the orchestrator's final run in `target/integration`, not rerun here):** `cargo fmt -p pdfxi-app -- --check` EXIT=0; `cargo clippy -p pdfxi-app --all-targets --features ui,pdfium -- -D warnings` EXIT=0; `cargo test -p pdfxi-app --features ui,pdfium` EXIT=0 with **556 lib passed / 0 failed / 4 ignored** and **26 ui_controls passed / 0 failed**; the signing filter reports **12 passed / 4 ignored**. The ignored signing tests cover the real PFX fixture; the T-0245 evidence records the A-31 request panel, `mailto` launch, local TSV tracker, tracked-requests list and returned-copy marking.
- **Integrator gates (run here):** `cargo xtask board` regenerated `orchestration/BOARD.md` and confirms T-0245 `verified`; `cargo xtask features verify` reports `FEATURES OK: 145 rows, 33 verified` (three non-test `tests` citations skipped). This slice promotes no matrix row; `docs/features.toml` is not in the commit.
- **Matrix:** the T-0245 fragment carries empty `feature_rows` and `promoted_rows`; no feature-row status changed. Fragment notes record A-20/A-25/A-31 as served; SEC-006 (timestamps/revocation) remains T-0267.
- **Evidence:** `docs/evidence/ui/T-0245.md`; fragment `orchestration/feature-updates/T-0245.toml`. Task JSON `orchestration/tasks/T-0245.json` carries status `verified`.
- **Scope discipline:** `git status` before staging showed nothing staged. No modified/untracked path was under `docs/evidence/acceptance/**`, `docs/book/**` or `fuzz/**`; those three directories were excluded. Only the approved paths were staged.
- **Next:** T-0261 close-out, then T-0262 final package/install/captures/handoff.

### T-0255 checkpoint (2026-11-21, bookmarks panel and document properties)

- **HEAD before:** `1953cca` (`checkpoint(acceptance): signature request by email and local tracker [T-0245D]`). **HEAD after:** this checkpoint commit (`checkpoint(acceptance): bookmarks panel and document properties [T-0255]`; `git log -1 --oneline`). Linear history on `main`, not pushed, no amend/rebase.
- **Task state:** T-0255 is `verified` (task JSON status set before regenerating the board); its claim is released after this checkpoint with `cargo xtask release T-0255`. T-0245 stays `verified`, T-0245A stays `verified`, T-0267 stays `in_progress`. The regenerated board shows T-0255 `verified`.
- **What landed:** `crates/pdfxi-app/src/shell/bookmarks_panel.rs` adds `BookmarksPanelState` as a collapsible Bookmarks group at the bottom of the Pages side panel, backed by T-0255A's `pdfxi_edit::navigation::read_outline`/`write_outline` bridge. Rows flatten the outline in depth order; a row with a zero-based destination dispatches `AppCommand::SelectThumbnailPage(page)` to navigate, while a destination-less row is weak-styled, non-navigating but selectable so Rename/Delete stay reachable, with the matching `OutlineIssue` reason as a tooltip. Add/Rename/Delete/Move up/Move down clone the session `Document`, edit a cloned `Outline`, write it back and commit via `session.edit(|document| { *document = candidate; Ok(()) })` then `after_session_edit(id)`; the tab is dirty and save/reopen preserves the tree. A read/write/`SessionError` failure reports the error and leaves the previous outline untouched. `AppCommand::DocumentProperties` ("document-properties", `Capability::Documents`, hidden while no document is open) opens a read-only Document properties window showing real session/document values only: file name, page count, byte size, PDF version, `/Info` fields, encrypted and XMP-present yes/no; absent values read "not set". Wiring in capabilities, commands, mod, session, side_panel, tools_panel and ui.rs plus harness coverage.
- **Verification (cited from the orchestrator's final run in `target/lanes/app9`, not rerun here):** `cargo fmt -p pdfxi-app` exit 0; `cargo clippy -p pdfxi-app --all-targets --features ui,pdfium -- -D warnings` exit 0; `cargo test -p pdfxi-app --features ui,pdfium` = **560 lib passed / 0 failed / 4 ignored** and **27 ui_controls passed / 0 failed**; the `bookmarks_panel` filter reports **4 passed**. Independent PDFium 8125 reader opened `target/tmp/bookmarks/evidence-powerpoint-outline.pdf` (122047 bytes): `pages=3`, bookmarks `"Slide 1: Lantern Slide" p1`, `"Slide 2: Harbor Slide" p2`, `"Renamed bookmark" p1`, `"Slide 3: Meadow Slide" p3`.
- **Integrator gates (run here):** `cargo xtask board` regenerated `orchestration/BOARD.md` and confirms T-0255 `verified`; `cargo xtask features verify` reports `FEATURES OK: 145 rows, 33 verified` (three non-test `tests` citations skipped). T-0255 promotes no matrix row this slice; `docs/features.toml` is not in the commit.
- **Matrix:** the T-0255 fragment lists `feature_rows = ["VIEW-008", "MANAGE-001"]` for review but `promoted_rows = []`; VIEW-008 stays `model` and MANAGE-001 stays `library` until the integrator reviews the UI evidence. The post-T-0245D evidence refinement only marks that fragment `status = verified` and adds the `place_signature_tool_row_appears_with_a_document_and_opens_the_card` test citation; no feature-row status changed.
- **Evidence:** `docs/evidence/ui/T-0255.md`; fragment `orchestration/feature-updates/T-0255.toml`; post-commit refinements to `docs/evidence/ui/T-0245.md` (A-31 `--tool` test citation) and `orchestration/feature-updates/T-0245.toml` (status `verified`, A-25/A-31 test citations). Task JSON `orchestration/tasks/T-0255.json` carries status `verified`.
- **Scope discipline:** `git status` before staging showed nothing staged and every modified/untracked path was in the approved list. `docs/evidence/acceptance/**`, `docs/book/**`, `fuzz/**` and `target/**` were excluded. Only the approved paths were staged.
- **Next:** T-0261 close-out, then T-0262 final package/install/captures/handoff.

### T-0244 checkpoint (2026-11-21, export card and all eight export targets)

- **HEAD before:** `bbcfedd` (`checkpoint(acceptance): bookmarks panel and document properties [T-0255]`). **HEAD after:** this checkpoint commit (`checkpoint(acceptance): export card and all eight export targets [T-0244]`; `git log -1 --oneline`). Linear history on `main`, not pushed, no amend/rebase.
- **Task state:** T-0244 is `verified` (task JSON status set before regenerating the board); its claim is released after this checkpoint with `cargo xtask release T-0244`. T-0255 stays `verified`, T-0245 stays `verified`, T-0267 stays `in_progress`. The regenerated board shows T-0244 `verified`.
- **What landed:** `crates/pdfxi-app/src/shell/export_card.rs` adds `ExportUiState` and `ExportChoice` with eight A-27 targets (text, Word, Excel, PowerPoint, PNG, JPEG, HTML, RTF) and `label()`/`extension()`/`to_format()`. `AppCommand::Export` dispatches `handle_export_command`: with no document it sets "Open a document to export" and changes nothing; with an open document it shows the Export card under the Tools panel, offering only `ExportFormat::is_implemented()` formats so an unimplemented format is absent rather than a disabled ghost. `choose_export_path` opens `rfd` with the chosen extension and tab stem (never in tests); `export_document_to` builds `ExportOptions` (tab title, `TextPageSelection::All`, card DPI and JPEG quality) and calls `export_pdf` once; `export_to_path` writes one part or every `<stem>-<part>.<ext>` page part, creates missing parent directories, records `last_path`, reports `Exported N page(s) to <path>`, and maps typed converter/I/O errors to the card error and status. The app's `pdfium` feature now forwards `pdfxi-convert/pdfium`, so PNG/JPEG `is_implemented()` is true under `--features ui,pdfium` and all eight targets are offered; a build without pdfium offers six and no ghost. Wiring in commands, mod, ui.rs and `tests/ui_controls.rs`; the Export command branch no longer calls `not_available`. The stale comment above the `pdfxi-convert` dependency was corrected to state the `pdfium` forward.
- **Verification (cited from the orchestrator's final run in `target/lanes/app9`, not rerun here):** `cargo fmt -p pdfxi-app` exit 0; `cargo clippy -p pdfxi-app --all-targets --features ui,pdfium -- -D warnings` exit 0; `cargo test -p pdfxi-app --features ui,pdfium` = **564 lib passed / 0 failed / 4 ignored** and **28 ui_controls passed / 0 failed**; the `export_card` filter reports **4 passed**. PNG and JPEG outputs are asserted by real signature (`89 50 4E 47`, `FF D8`) after the feature forward.
- **Integrator gates (run here):** `cargo xtask board` regenerated `orchestration/BOARD.md` and confirms T-0244 `verified`; `cargo xtask features verify` reports `FEATURES OK: 145 rows, 33 verified`. T-0244 promotes no matrix row; `docs/features.toml` is not in the commit.
- **Matrix:** the T-0244 fragment lists `feature_rows = ["EXPORT-001".."EXPORT-006"]` for review but `promoted_rows = []`; the export rows stay `library` until the integrator reviews the UI evidence. `status = "partial"` in the fragment reflects that no row was promoted, not an incomplete task.
- **Evidence:** `docs/evidence/ui/T-0244.md`; fragment `orchestration/feature-updates/T-0244.toml`. Task JSON `orchestration/tasks/T-0244.json` carries status `verified`.
- **Scope discipline:** `git status` before staging showed nothing staged and every modified/untracked path was in the approved list. `docs/evidence/acceptance/**`, `docs/book/**`, `fuzz/**` and `target/**` were excluded. Only the approved paths were staged.
- **Next:** T-0261 close-out, then T-0262 final package/install/captures/handoff.

### T-0246 checkpoint (2026-11-21, local notifications and shared-folder review)

- **HEAD before:** `dc3284c` (`checkpoint(acceptance): export card and all eight export targets [T-0244]`). **HEAD after:** this checkpoint commit (`checkpoint(acceptance): local notifications and shared-folder review [T-0246]`; `git log -1 --oneline`). Linear history on `main`, not pushed, no amend/rebase.
- **Task state:** T-0246 is `verified` (task JSON status set before regenerating the board); its claim is released after this checkpoint with `cargo xtask release T-0246`. T-0244 stays `verified`, T-0245 stays `verified`, T-0267 stays `in_progress`. The regenerated board shows T-0246 `verified`.
- **What landed:** `crates/pdfxi-app/src/shell/notifications.rs` adds `Notification`, `NotificationStore` (capped, escaped TSV at the platform config path) and `NotificationsUiState`; `notify_real_event` records only real events (open, save, export finish, signature requested/returned, print finish) and cannot fail the raising action. `Icon::Bell` dispatches `AppCommand::ToggleNotifications` with unread count, UTC rows, an explicit empty state and Mark all read. `settings.shared_folder` is chosen in the title-bar gear popup and persisted; `shared_panel_ui` lists and opens the folder's PDFs with honest empty/error states. For an active document inside the shared folder, the Shared review block exports annotations to `<stem>.xfdf` with `export_xfdf` and imports them with `import_xfdf` through a cloned document and `DocumentSession::edit`; no silent conflict merge (last writer wins, documented). The T-0243 form-field XFDF commands remain separate. Wiring across commands, side_panel, title_bar, session, export_card, print_dialog, signing, mod and ui.rs plus harness coverage. The reachable `shared_panel_ui` / `future_panel` placeholder copy is gone.
- **Verification (cited from the orchestrator's final run in `target/lanes/app9`, not rerun here):** `cargo fmt -p pdfxi-app` exit 0; `cargo clippy -p pdfxi-app --all-targets --features ui,pdfium -- -D warnings` exit 0; `cargo test -p pdfxi-app --features ui,pdfium` = **574 lib passed / 0 failed / 4 ignored** and **29 ui_controls passed / 0 failed**; the notifications filter reports **6 passed** and the side_panel filter **4 passed**.
- **Integrator gates (run here):** `cargo xtask board` regenerated `orchestration/BOARD.md` and confirms T-0246 `verified`; `cargo xtask features verify` reports `FEATURES OK: 145 rows, 33 verified`. This slice promotes no matrix row; `docs/features.toml` is not in the commit.
- **Matrix:** the T-0246 fragment lists `feature_rows = ["REVIEW-005", "REVIEW-006", "REVIEW-007", "MANAGE-006"]` and `acceptance_items = ["A-02", "A-11", "A-32"]` for review but `promoted_rows = []`; those rows stay at their current status. A-02 has no dedicated matrix row. `status = "verified"` in the fragment records the task state, not a row promotion.
- **Evidence:** `docs/evidence/ui/T-0246.md`; fragment `orchestration/feature-updates/T-0246.toml`. Task JSON `orchestration/tasks/T-0246.json` carries status `verified`. No capture is claimed; T-0262 captures the installed build.
- **Scope discipline:** `git status` before staging showed nothing staged and every modified/untracked path was in the approved list. `docs/evidence/acceptance/**`, `docs/book/**`, `fuzz/**` and `target/**` were excluded. Only the approved paths were staged.
- **Next:** T-0261 close-out, then T-0262 final package/install/captures/handoff.

### T-0266 checkpoint (2026-11-21, Convert to PDF window)

- **HEAD before:** `044d247` (`checkpoint(acceptance): local notifications and shared-folder review [T-0246]`). **HEAD after:** this checkpoint commit (`checkpoint(acceptance): convert to PDF window [T-0266]`; `git log -1 --oneline`). Linear history on `main`, not pushed, no amend/rebase.
- **Task state:** T-0266 is `verified` (task JSON status set before regenerating the board); its claim is released after this checkpoint with `cargo xtask release T-0266`. T-0246 stays `verified`, T-0245 stays `verified`, T-0267 stays `in_progress`. The regenerated board shows T-0266 `verified`.
- **What landed:** `crates/pdfxi-app/src/shell/convert_card.rs` adds `ConvertUiState` (sources, source_names, output, page_size_letter, title, error, progress) and `handle_convert_command`. `AppCommand::ConvertToPdf` (`convert-to-pdf`) opens the Convert to PDF window and sets "Convert to PDF: choose files, then Convert" without requiring an open document, because conversion creates one. The window offers Add files (`rfd` multi-select filtered to png/jpg/jpeg/txt/md/html/htm), a per-row Remove, Choose output (defaults to the first source stem `.pdf`), an optional title, a fixed "Page size: Letter" line, and Convert enabled only with at least one source and an output. Sources are read and classified at add time and sent in order to `pdfxi_convert::convert_to_pdf`, written with `ConvertedPdf::write_to`, with a typed error and the "PDF converted" notification; Office input is absent rather than a disabled ghost because the app has no extractor. Wiring in commands, mod, ui.rs and `tests/ui_controls.rs`.
- **Verification (cited from the orchestrator's final run, not rerun here):** `cargo fmt` exit 0; `cargo clippy` exit 0; `cargo test -p pdfxi-app --features ui,pdfium` = **578 lib passed / 0 failed / 4 ignored** and **30 ui_controls passed / 0 failed**; the `convert_card` filter reports **4 passed**.
- **Integrator gates (run here):** `cargo xtask board` regenerated `orchestration/BOARD.md` and confirms T-0266 `verified`; `cargo xtask features verify` reports `FEATURES OK: 145 rows, 33 verified`. This slice promotes no matrix row; `docs/features.toml` is not in the commit.
- **Matrix:** the T-0266 fragment lists `feature_rows = ["CREATE-003", "CREATE-004", "CREATE-005"]` for review but `promoted_rows = []`; those rows stay at their current status. `status = "partial"` in the fragment records that no row was promoted, not an incomplete task.
- **Evidence:** `docs/evidence/ui/T-0266.md`; fragment `orchestration/feature-updates/T-0266.toml`. Task JSON `orchestration/tasks/T-0266.json` carries status `verified`. No capture is claimed; T-0262 captures the installed build.
- **Scope discipline:** `git status` before staging showed every modified/untracked path in the approved list. `docs/evidence/acceptance/**`, `docs/book/**`, `fuzz/**` and `target/**` were excluded. Only the approved paths were staged.
- **Next:** T-0261 close-out, then T-0262 final package/install/captures/handoff.

### T-0263 checkpoint (2026-11-21, Protect PDF and Redact windows)

- **HEAD before:** `4197a93` (`checkpoint(acceptance): convert to PDF window [T-0266]`). **HEAD after:** this checkpoint commit (`checkpoint(acceptance): protect PDF, redaction and sanitize windows [T-0263]`; `git log -1 --oneline`). Linear history on `main`, not pushed, no amend/rebase.
- **Task state:** T-0263 is `verified` (task JSON status set before regenerating the board); its claim is released after this checkpoint with `cargo xtask release T-0263`. T-0266 stays `verified`, T-0245 stays `verified`, T-0267 stays `in_progress`. The regenerated board shows T-0263 `verified`.
- **What landed:** `crates/pdfxi-app/src/shell/protect_card.rs` adds `ProtectUiState` and `handle_protect_command`. `AppCommand::Protect` ("protect") opens a Protect PDF window with masked user/owner password fields, print/copy/annotate/forms permission checkboxes, "Protect and save as..." and a Remove protection section. `protect_to_path` calls `pdfxi_security::protect_document` and writes the bytes, checked back with `open_encrypted` for role, page count and exactly the selected permission grants; `remove_protection_from` writes and opens a `<stem>-unprotected.pdf` copy. `crates/pdfxi-app/src/shell/redact_card.rs` adds `RedactUiState` and `handle_redact_command`. `AppCommand::Redact` ("redact") opens a Redact and sanitize window: a non-empty selection becomes `RedactionMark`s, `apply_redaction` runs on a cloned document, `verify_redaction` must report clean and the candidate is saved with `save()` (full rewrite) to a new `<stem>-redacted.pdf` opened as a new tab, leaving the source untouched. Sanitize calls `sanitize_document_full` with `SanitizeRequest::all()` and writes/opens `<stem>-sanitized.pdf`. Wiring in capabilities, commands, comments, mod, tools_panel, ui.rs and `tests/ui_controls.rs`.
- **Verification (cited from the orchestrator's final run, not rerun here):** fmt exit 0; clippy exit 0; `cargo test -p pdfxi-app --features ui,pdfium` = lib **585 passed / 0 failed / 4 ignored** and **32 ui_controls passed / 0 failed**; the `protect_card` filter reports **4 passed** and the `redact_card` filter **3 passed**.
- **Integrator gates (run here):** `cargo xtask board` regenerated `orchestration/BOARD.md` and confirms T-0263 `verified`; `cargo xtask features verify` reports `FEATURES OK: 145 rows, 33 verified`. This slice promotes no matrix row; `docs/features.toml` is not in the commit.
- **Matrix:** the T-0263 fragment lists `feature_rows = ["SEC-012", "SEC-001", "EDIT-013", "SEC-008", "SEC-009"]` for review but `promoted_rows = []`; protection, open/permissions and redaction stay `library` and XMP scrub stays `model`. `status = "verified"` in the fragment records the task state, not a row promotion.
- **Evidence:** `docs/evidence/ui/T-0263.md`; fragment `orchestration/feature-updates/T-0263.toml`. Task JSON `orchestration/tasks/T-0263.json` carries status `verified`. No capture is claimed; T-0262 captures the installed build.
- **Scope discipline:** `git status` before staging showed every modified/untracked path in the approved list. `docs/evidence/acceptance/**`, `docs/book/**`, `fuzz/**` and `target/**` were excluded. Only the approved paths were staged.
- **Next:** T-0261 close-out, then T-0262 final package/install/captures/handoff.

### T-0231 checkpoint (2026-11-21, Organize Pages and Combine Files windows)

- **HEAD before:** `fca6f76` (`checkpoint(acceptance): edit PDF tool with object and text editing [T-0264]`). **HEAD after:** this checkpoint commit (`checkpoint(acceptance): organize pages and combine files [T-0231]`; `git log -1 --oneline`). Linear history on `main`, not pushed, no amend/rebase.
- **Task state:** T-0231 is `verified` (task JSON status set before regenerating the board); its claim is released after this checkpoint with `cargo xtask release T-0231`. The regenerated board shows T-0231 `verified`.
- **What landed:** `crates/pdfxi-app/src/shell/organize_card.rs` adds `OrganizeUiState`, `CombineUiState` and `handle_organize_command`. `AppCommand::Organize` ("organize") opens the Organize Pages window with Rotate left/right, Delete, Move up/down, Extract selected, Split each page and Combine Files; a thumbnail click toggles under Ctrl and fills a range under Shift while the card is open, otherwise it navigates. `AppCommand::CombineFiles` ("combine-files") opens a window with Add files (rfd PDF multi-select), Remove, an output path and Combine. Every page mutation clones the session `Document`, builds a `pdfxi_core::pages::PagePlan`, applies it with `apply_page_plan`, reparses, commits through `session.edit` and calls `after_session_edit` - the `comments.rs::commit_annotation` pattern. A page plan is a full rewrite (fresh object numbers), so it marks the tab dirty and undo does not cross the rewrite boundary (ADR 0010, point 5). `combine_to_path` merges extra documents into the first with `PagePlan::merge` and opens the result; fewer than two sources is a typed error. Wiring in commands, mod, ui.rs and `tests/ui_controls.rs`.
- **Verification (cited from the orchestrator's final run, not rerun here):** fmt exit 0; clippy exit 0; `cargo test -p pdfxi-app --features ui,pdfium` = lib **606 passed / 0 failed / 4 ignored** and **34 ui_controls passed / 0 failed**; the `organize_card` filter reports **12 passed**. The organize tests reopen their written PDFs with `pdfxi_core::Document` and assert page count and extracted text.
- **Integrator gates (run here):** `cargo xtask board` regenerated `orchestration/BOARD.md` and confirms T-0231 `verified`; `cargo xtask features verify` reports `FEATURES OK: 145 rows, 33 verified`. This slice promotes no matrix row; `docs/features.toml` is not in the commit.
- **Matrix:** the T-0231 fragment lists `feature_rows = ["VIEW-007", "CREATE-009"]` for review but `promoted_rows = []`; those rows stay at their current status, and the edit rows EDIT-005/EDIT-006/EDIT-007 named in the task notes are likewise held for integrator review. `status = "verified"` in the fragment records the task state, not a row promotion.
- **Evidence:** `docs/evidence/ui/T-0231.md`; fragment `orchestration/feature-updates/T-0231.toml`. Task JSON `orchestration/tasks/T-0231.json` carries status `verified`. No capture is claimed; T-0262 captures the installed build.
- **Scope discipline:** `git status` before staging showed every modified/untracked path in the approved list. `docs/evidence/acceptance/**`, `docs/book/**`, `fuzz/**` and `target/**` were excluded. Only the approved paths were staged.
- **Next:** T-0261 close-out, then T-0262 final package/install/captures/handoff.

### T-0260 checkpoint (2026-11-21, end-to-end scenario, fuzz and budgets)

- **HEAD before:** `eb2b32a` (`docs(acceptance): correct T-0231 evidence to edit_full boundary [T-0231]`). **HEAD after:** this checkpoint commit (`checkpoint(acceptance): end-to-end scenario, fuzz and budgets [T-0260]`; `git log -1 --oneline`). Linear history on `main`, not pushed, no amend/rebase.
- **Task state:** T-0260 is `verified` (task JSON status set `queued` -> `verified` before regenerating the board); its claim is released after this checkpoint with `cargo xtask release T-0260`. T-0260A and T-0260B stay `verified`; T-0267 stays `in_progress`; T-0261 and T-0262 stay `queued`. The regenerated board shows T-0260 `verified`. All blocker files were left untouched, including `orchestration/blockers/T-0261-claim-gate.md` (owned by T-0260's claim glob but belonging to the T-0261 lane).
- **What landed:** the campaign section 6 end-to-end scenario as a docs-only instrument (`docs/evidence/acceptance/T-0260-scenario.rs`, `T-0260-pdfium-reopen.rs`, `T-0260-scenario.ps1`) that compiles against lane release rlibs and drives the same shipping functions the shell calls, in the shell's own clone -> library mutation -> `DocumentSession::edit` -> save -> reopen commit pattern. Route is the committed `fixtures/realworld/powerpoint-slides.pdf` (3 pages, 119,341 bytes, producer PowerPoint 16.0), a **declared deviation** from a Word-produced document because Word COM PDF save is blocked on this host (`orchestration/blockers/T-0215-word-com.md`); no Word document is claimed. Fuzz (T-0260A) and budgets (T-0260B) are cited from their own verified evidence, not rerun.
- **Verification (cited from the QA lane's recorded run, not rerun here):** scenario runner `script_exit=0` with **SCENARIO OK** and all seven executable steps pass - open (3 pages, 208 text chars, session == `Document::from_bytes`), edit text (`replace_object` on `text:0`, save, reopen, marker present), highlight (`pdfxi-highlight-79` listed after reopen), comment thread (note `pdfxi-t0260-note-1` plus reply `pdfxi-reply-81` with `/IRT`), fill form (XFDF import -> `text-field` = "T-0260 form value" after reopen), sign (`Valid`, `signature_valid=true`, `bytes_match=true`, `covers_entire_file=true` over the whole 214,603-byte file), export to Word (`ExportFormat::Docx`, `PK` magic, 7,921 bytes, edited marker in the archive, `unsupported=[]`); step 8 (assistant summary) **skipped**, never faked (local OpenCode service up but no PDFXI pairing). Independent reopen printed **PDFIUM OK pages=3** (page 0 = 720.0 x 405.0 pt). Gates: `cargo fmt --all --check` exit 0; `cargo test -p pdfxi-testkit` **155 passed, 0 failed** across 10 binaries; `cargo xtask docs` exit 0 (`DOCS OK`); both scenario instruments rustfmt-clean.
- **Integrator gates (run here):** `cargo xtask board` regenerated `orchestration/BOARD.md` and confirms T-0260 `verified`; `cargo xtask features verify` reports `FEATURES OK: 145 rows, 33 verified` (three non-test `tests` citations skipped). This slice promotes no matrix row; `docs/features.toml` is not in the commit.
- **Matrix:** the T-0260 fragment carries empty `feature_rows` and `promoted_rows`; every feature it exercises already has its own row and evidence from its owning task, so no row status changed.
- **Evidence:** `docs/evidence/acceptance/T-0260.md` (full record), `docs/evidence/acceptance/T-0260-scenario.rs`, `docs/evidence/acceptance/T-0260-pdfium-reopen.rs`, `docs/evidence/acceptance/T-0260-scenario.ps1`; fragment `orchestration/feature-updates/T-0260.toml`. Task JSON `orchestration/tasks/T-0260.json` carries status `verified`.
- **Scope discipline:** `git status` before staging showed the in-flight T-0261 docs paths (`docs/book/**`, `docs/evidence/acceptance/T-0261.md`), the T-0271 app paths (`crates/pdfxi-app/**`, `docs/evidence/ui/T-0271.md`, `orchestration/tasks/T-0271.json`), `orchestration/blockers/T-0261-claim-gate.md`, `target/**` and `fuzz/**`. Only the eight approved paths were staged; all other modified/untracked paths were excluded and left untouched.
- **Next:** T-0261 close-out, then T-0262 final package/install/captures/handoff.

### T-0261 checkpoint (2026-11-21, docs close-out: tool guides, security and notices)

- **HEAD before:** `d3514fa` (`checkpoint(acceptance): end-to-end scenario, fuzz and budgets [T-0260]`). **HEAD after:** this checkpoint commit (`docs(acceptance): tool guides, security notes and notices close-out [T-0261]`; `git log -1 --oneline`). Linear history on `main`, not pushed, no amend/rebase.
- **Task state:** T-0261 is `verified` (task JSON status set `queued` -> `verified` before regenerating the board). T-0260 is `verified`, T-0260A and T-0260B stay `verified`, T-0267 stays `in_progress`, T-0262 stays `queued`. The regenerated board shows T-0261 `verified`.
- **Claim gate:** the formal claim `cargo xtask claim T-0261 --lane docs` was refused by the T-0260 dependency gate (T-0260 was `queued` when attempted). The exact command, error and decision are recorded in `orchestration/blockers/T-0261-claim-gate.md`; the docs work was done on task-named paths only and no formal claim was ever registered. The task JSON keeps this note alongside its `verified` status.
- **What landed:** eight new per-tool guides under `docs/book/src/tools/` (edit-pdf, certificates-and-signature-requests, bookmarks-and-properties, organize-and-combine, export, convert-to-pdf, protect-redact-sanitize, shared-and-notifications), a Tool guides section in `SUMMARY.md` linking all eight, three short sections in `security.md` (what the assistant sends and when; signature digest validity vs chain/identity without a trust anchor; redaction guarantees and limits including vector paths), and a close-out confirmation in `notices.md` naming `ureq`/`rustls`, the bundled Courier Prime font (SIL OFL 1.1) and the read-only MCP bridge path. Existing pages already cover Open/Save/Print, Comment, Fill & Sign and the assistant, so no duplicate pages were created.
- **Docs gate (cited from the lane, not rerun here):** `cargo xtask docs` printed `DOCS OK` (exit 0); eight new tool pages; a recursive relative-link pass over `docs/book/src` printed `ALL LOCAL LINKS RESOLVE` and all `SUMMARY.md` links resolve. **mdbook is not installed** on this host, so the book was not built to HTML; the limit is recorded in `docs/evidence/acceptance/T-0261.md`.
- **Integrator gates (run here):** `cargo xtask board` regenerated `orchestration/BOARD.md` and confirms T-0261 `verified`; `cargo xtask features verify` reports `FEATURES OK: 145 rows, 33 verified`. No workspace rerun while the T-0271 app lane is mid-edit.
- **Matrix:** the T-0261 fragment carries empty `feature_rows` and `promoted_rows`; no feature-row status changed and `docs/features.toml` is not in the commit.
- **Evidence:** `docs/evidence/acceptance/T-0261.md` (full verification block and verbatim docs-gate output); fragment `orchestration/feature-updates/T-0261.toml`; blocker `orchestration/blockers/T-0261-claim-gate.md`.
- **Scope discipline:** `git status` before staging showed the active T-0271 app paths (`crates/pdfxi-app/src/shell/commands.rs`, `crates/pdfxi-app/src/shell/organize_card.rs`, `crates/pdfxi-app/src/shell/side_panel.rs`, `crates/pdfxi-app/src/ui.rs`), `docs/evidence/ui/T-0271.md`, `orchestration/tasks/T-0271.json` and the T-0261 docs paths. Only the seventeen approved paths were staged; every T-0271 working-tree path was left unstaged and untouched. `crates/pdfxi-app/**` and `docs/evidence/ui/**` were excluded.
- **Next:** T-0262 final package/install/captures/handoff.

### T-0271 checkpoint (2026-11-21, pages add-page, page menu and shipped-copy audit)

- **HEAD before:** `6d958e5` (`docs(acceptance): tool guides, security notes and notices close-out [T-0261]`). **HEAD after:** this checkpoint commit (`checkpoint(acceptance): pages add-page, page menu and shipped-copy audit [T-0271]`; `git log -1 --oneline`). Linear history on `main`, not pushed, no amend/rebase.
- **Task state:** T-0271 is `verified` (task JSON status set `queued` -> `verified` before regenerating the board); its claim is released after this checkpoint. T-0261 stays `verified`, T-0262 stays `queued`. The regenerated board shows T-0271 `verified`.
- **Reviewer verdict:** ACCEPT. No capture is claimed; T-0262 captures the installed build.
- **What landed:** `AppCommand::AddPage` inserts a self-written one-page US-Letter blank PDF (612x792, empty `/Contents`, correct xref) after the active page via the `PagePlan::extract` + `PagePlan::merge` composition and `DocumentSession::edit_full` + `after_session_edit`, marks the tab dirty and persists through save/reopen; the Organize card gains real Insert blank before/after buttons. `AppCommand::PageMenu` opens a Page window whose entries (insert before/after, rotate left/right, delete, extract) each perform a real document action. Shipped copy fixed: `canvas_placeholder` reports `Page N of M`, and the `side_panel.rs` shared-folder doc comment no longer says "until round B". Wiring in `organize_card.rs`, `commands.rs`, `side_panel.rs`, `ui.rs` plus `tests/ui_controls.rs`.
- **Verification (cited from the lane and the orchestrator's independent run, not rerun here):** `cargo fmt` exit 0; `cargo clippy -p pdfxi-app --all-targets --features ui,pdfium -- -D warnings` exit 0; `cargo test -p pdfxi-app --features ui,pdfium` = lib **612 passed / 0 failed / 4 ignored** and **35 ui_controls passed / 0 failed**; the `ui::shell::organize_card` filter reports **17 passed**. The orchestrator independently composed a blank-page insert and reopened the result with PDFium: **4 pages**.
- **Integrator gates (run here):** `cargo xtask board` regenerated `orchestration/BOARD.md` and confirms T-0271 `verified`; `cargo xtask features verify` reports `FEATURES OK: 145 rows, 33 verified`. This slice promotes no matrix row; `docs/features.toml` is not in the commit.
- **Matrix:** the T-0271 fragment carries empty `feature_rows` and `promoted_rows` (`acceptance_items = ["A-13", "A-26"]`); no feature-row status changed.
- **Evidence:** `docs/evidence/ui/T-0271.md`; fragment `orchestration/feature-updates/T-0271.toml`. Task JSON `orchestration/tasks/T-0271.json` carries status `verified`.
- **Scope discipline:** `git status` before staging showed exactly the ten approved T-0271 paths. Only those paths were staged; no `docs/features.toml`, `docs/book/**`, `docs/evidence/acceptance/**` or `fuzz/**` path was staged.
- **Next:** T-0262 final package/install/captures/handoff.

### T-0272 checkpoint (2026-11-21, shipped tool capabilities and Pages bookmark layout)

- **HEAD before:** `015459b` (`checkpoint(acceptance): pages add-page, page menu and shipped-copy audit [T-0271]`). **HEAD after:** this checkpoint commit (`fix(acceptance): enable shipped tool capabilities and fix pages bookmark layout [T-0272]`; `git log -1 --oneline`). Linear history on `main`, not pushed, no amend/rebase.
- **Task state:** T-0272 is `verified` (task JSON status set `queued` -> `verified` before regenerating the board). T-0271 stays `verified`; T-0262 stays `queued`. The regenerated board shows T-0272 `verified`.
- **Reviewer verdict:** ACCEPT. No capture is claimed; T-0262 re-captures the installed build.
- **What landed:** `Capabilities::available()` in `shell/capabilities.rs` now enables Edit, Export and Protect (Print stays out: no control gates on `Capability::Print`, the command bar prints unconditionally), so the Tools panel reaches Edit PDF, Organize Pages, Export PDF, Convert to PDF, Combine Files and Protect PDF alongside the already-visible Comment, Fill & Sign, Place signature, Request signature and AI Assistant rows. The new `available_capabilities_list_every_shipped_tool` test pins the exact ToolRow set. `shell/bookmarks_panel.rs` gives the Pages-rail Bookmarks section separate vertical rows (count line, wrapped button row, rename editor, outline rows) with 4 px spacing inside a bounded `ScrollArea`, removing the 1920x1200 overlap of the count, Rename/Delete and Move up controls; commands and labels are unchanged. Wiring in `ui.rs`.
- **Verification (cited from the lane and the orchestrator's final run, not rerun here):** `cargo fmt --all --check` exit 0; `cargo clippy -p pdfxi-app --all-targets --features ui,pdfium -- -D warnings` exit 0; `cargo test -p pdfxi-app --features ui,pdfium` = lib **613 passed / 0 failed / 4 ignored** and **35 ui_controls passed / 0 failed**. Reviewer verdict: ACCEPT.
- **Integrator gates (run here):** `cargo xtask board` regenerated `orchestration/BOARD.md` and confirms T-0272 `verified`; `cargo xtask features verify` reports `FEATURES OK: 145 rows, 33 verified`. This slice promotes no matrix row; `docs/features.toml` is not in the commit.
- **Matrix:** the T-0272 fragment carries empty `feature_rows` and `promoted_rows` (`acceptance_items = ["A-06", "A-33"]`); no feature-row status changed.
- **Evidence:** `docs/evidence/ui/T-0272.md`; fragment `orchestration/feature-updates/T-0272.toml`. Task JSON `orchestration/tasks/T-0272.json` carries status `verified`.
- **Scope discipline:** the T-0262 paths `docs/evidence/release/T-0262.md`, `docs/evidence/ui/final/**` and `target/**` were left unstaged and untouched. Only the eight approved paths were staged.
- **Next:** T-0262 final package/install/captures/handoff.

### T-0273 checkpoint (2026-11-21, `--open-help` launch deep link)

- **HEAD before:** `c1a6ee3` (`docs(release): state the exact Help verification for A-03 [T-0262]`). **HEAD after:** this checkpoint commit (`feat(app): open the help window from the --open-help launch flag [T-0273]`; `git log -1 --oneline`). Linear history on `main`, not pushed, no amend/rebase.
- **Task state:** T-0273 is `verified` (task JSON status set `queued` -> `verified` before regenerating the board); its claim is released after this checkpoint with `cargo xtask release T-0273`. T-0272 stays `verified`; T-0262 stays `verified`. The regenerated board shows T-0273 `verified`.
- **Reviewer verdict:** ACCEPT. No capture is taken by this slice; the installed-build captures are the T-0262 close-out.
- **What landed:** `LaunchOptions` gains `pub open_help: bool`, set only by the bare switches `--open-help` and `--help-window` and included in `is_empty()`/`Default`; exact-form parsing leaves `--help`, `--open-help=1`, `--help-window=yes` and `--open_help` untouched while every pre-existing flag still parses next to the new one. `PdfxiApp::apply_launch_help(bool)` sets `help_open` at startup immediately after `apply_launch_tool`, opening the same Help window as `AppCommand::OpenHelp` without touching persisted shell preferences. Parser and startup tests cover both switches and the plain-start case.
- **Verification (cited from the lane and the orchestrator's final run, not rerun here):** `cargo fmt --all --check` exit 0; `cargo clippy -p pdfxi-app --all-targets --features ui,pdfium -- -D warnings` exit 0; `cargo test -p pdfxi-app --features ui,pdfium` = **615 lib passed / 4 ignored / 0 failed** and **35 ui_controls passed / 0 failed**; `cargo xtask verify` reports `VERIFY OK` with the no-dead-controls harness green; `cargo xtask features verify` reports `FEATURES OK: 145 rows, 54 verified`.
- **Integrator gates (run here):** `cargo xtask board` regenerated `orchestration/BOARD.md` and confirms T-0273 `verified`.
- **Matrix:** the fragment carries empty `feature_rows` and `promoted_rows` (`acceptance_items = ["A-03"]`); no feature-row status changed and `docs/features.toml` is not in the commit.
- **Evidence:** `docs/evidence/ui/T-0273.md`; fragment `orchestration/feature-updates/T-0273.toml`; task JSON `orchestration/tasks/T-0273.json` carries status `verified`.
- **Scope discipline:** `git status` before staging showed exactly the T-0273 code, evidence, fragment, task JSON, board and handoff paths alongside the separate T-0262 docs paths. Only the seven approved paths were staged; `docs/design/FEATURE_ACCEPTANCE.md`, `docs/evidence/release/T-0262.md`, `docs/evidence/ui/final/**` and `orchestration/blockers/**` were left unstaged and untouched.
- **Next:** T-0262 installer, Office-open and print close-out with the final captures.

### T-0262 checkpoint (2026-11-21, installer, Office-open and print close-out)

- **HEAD before:** `4bcf5cd` (`feat(app): open the help window from the --open-help launch flag [T-0273]`). **HEAD after:** this checkpoint commit (`docs(release): resolve installer, Office-open and print close-out with captures [T-0262]`; `git log -1 --oneline`). Linear history on `main`, not pushed, no amend/rebase.
- **Task state:** T-0262 stays `verified` (already set in its task JSON); T-0273 is `verified` and its claim was released with `cargo xtask release T-0273` after the previous checkpoint. `orchestration/claims/` is empty at this checkpoint; no release command was run here. The regenerated board still shows T-0262 `verified`.
- **Reviewer verdict:** ACCEPT (orchestrator's installed-build check of the acceptance matrix and captures).
- **What landed:** the Inno Setup blocker is resolved - the "Unable to execute file in the temporary directory: Error 5" abort was the host `%TEMP%` refusing to execute the helper Inno extracts; pointing `TEMP`/`TMP` at `target\tmp\setup-temp` gives a clean install, uninstall and reinstall cycle (all exit 0, installed hash equals staging, desktop shortcut targets the installed binary, `docs\README.md` present), and the Smoke installer test is 28/28. Office-open (A-27) is verified by opening the exported `.docx` in Microsoft Word and capturing the edited marker and page break. Printing (O-02) is spooler-verified: the Brother MFC-L2750DW queue accepted the one-page `PDFXI document` job and it left the queue; only the physical-sheet inspection remains a human-only step. Help (A-03) now has real installed-build captures through T-0273's `--open-help` deep link, showing the guide sections and the "Open user guide" button. The acceptance matrix updates A-03, A-27, A-33 and O-02 evidence; the close-out handoff records resolved versus still-open items.
- **Verification (cited from the orchestrator's recorded runs, not rerun here):** `cargo xtask verify` = `VERIFY OK` with the no-dead-controls harness green (`ui_controls` 35 passed); `cargo deny check` = `advisories ok, bans ok, licenses ok, sources ok` exit 0; `cargo xtask goal-verify --all` = `FEATURES OK: 145 rows, 54 verified` then the expected 89 unfinished rows outside the acceptance surface (exit 1); `cargo xtask installer-test` = 28/28. No gate was weakened or skipped.
- **Integrator gates (run here):** `cargo xtask board` regenerated `orchestration/BOARD.md` (no status change - T-0262 was already `verified`); `cargo xtask features verify` reports `FEATURES OK: 145 rows, 54 verified`.
- **Matrix:** `docs/design/FEATURE_ACCEPTANCE.md` stays 40/40 A-/O- rows at `pass`; this slice changes evidence paths only, and `docs/features.toml` is not in the commit.
- **Evidence:** `docs/evidence/release/T-0262.md` (installer hashes, install/uninstall/reinstall, gates, Word-open and print logs), `orchestration/blockers/T-0262-inno-installer.md` (resolved), `orchestration/handoff/2026-11-21-acceptance-handoff.md`, and the captures `docs/evidence/ui/final/light-windows-help.png`, `dark-macos-help.png`, `word-opens-docx.png`.
- **Scope discipline:** only the nine approved paths were staged. The concurrently modified `docs/evidence/acceptance/T-0260.md` and `orchestration/blockers/T-0215-word-com.md` are outside this checkpoint's list and were left unstaged and untouched; no `crates/**`, `docs/features.toml`, `docs/book/**` or `target/**` path was staged.
- **Next:** none in this campaign - the feature-acceptance campaign is closed out; `cargo xtask goal-verify --all` remains intentionally red on the 89 rows outside its surface (ADR 0009).
