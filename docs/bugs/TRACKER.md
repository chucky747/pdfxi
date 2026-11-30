# PDFXI Bug Tracker

Last updated: 2026-11-29 (installed 0.1.10 verification complete; TASK-005
Round B verified with three consecutive green smoke runs
`e2e-smoke-20261129-215332`, `e2e-smoke-20261129-220323`,
`e2e-smoke-20261129-220450`; all 15 capabilities mapped)
Next ID: BUG-010

This file is the durable record of user-reported defects and defect-driven
tasks. It is required for acceptance: a bug is not accepted until its entry here
is updated with evidence and a verified status.

## Rules

- Every new bug is recorded here before work starts, using the next `BUG-NNN`
  ID. Do not keep defects only in chat, a plan file, or a commit message.
- Non-defect work that comes out of a report (for example a test framework)
  uses `TASK-NNN` and the same fields.
- Every new user request is recorded here before work starts, using the next
  `BUG-NNN` or `TASK-NNN`. This includes design/UX changes, skill/tooling
  requests and follow-up constraints; do not keep them only in chat.
- Status values: `pending`, `in_progress`, `blocked`, `fixed`, `verified`,
  `duplicate`, `wontfix`.
- `verified` means the fix was exercised on the installed build, the automated
  tests pass, and the evidence is linked here. `fixed` means the change landed
  but installed-build verification is still outstanding.
- Update this file in the same change that fixes the issue. A stale entry is a
  failed acceptance.
- Keep reproduction steps and acceptance criteria concrete enough that another
  agent can verify the result without reading the original chat.

## Open items

None. All recorded defects and tasks are `verified`.

## Recently fixed

| ID | Pri | Status | Area | Summary |
|---|---|---|---|---|
| TASK-005 | P1 | verified | qa / app | Human-like end-to-end feature test framework (three consecutive installed smoke runs green) |
| BUG-001 | P1 | verified | app/ui, Home/Recent | Recent documents render as oversized vertical tile boxes |
| BUG-003 | P1 | verified | app/ui, Edit PDF | `Edit text` requires a separate `Recognize text` step |
| BUG-004 | P1 | verified | app/ui, Edit PDF | Scanned page selects as one whole-page image; no line selection |
| BUG-006 | P2 | verified | app/ui, top toolbar | No zoom in/out buttons near Find |
| BUG-009 | P1 | verified | app/ui, top command bar | Top toolbar overlaps and clips at 1600x1000 on a 1.5x DPI display |
| TASK-006 | P1 | verified | app/ui, Home/Recent | Apply taste-skill design to Recent list; remove boxed card containers |
| BUG-007 | P1 | verified | app/ui, canvas zoom | Ctrl+mouse wheel did not zoom the on-screen document |
| BUG-008 | P1 | verified | app/ui, Edit PDF text | Added text wrapped at the old block width and the box could not be widened |
| TASK-002 | P1 | verified | skills / security | Security-audit then install the `taste-skill` skills |
| TASK-007 | P1 | verified | tooling/skills | Ensure main agent and subagents can access project/global skills |

All entries above are `verified` on the installed 0.1.10 build: the installed
smoke run `e2e-smoke-20261129-212244` (4 PASS, 1 SKIP, exit 0) and the eight
1600x1000 captures under `docs/evidence/release/T-0403/` are linked in each
detail section below. TASK-005 is now `verified`: three consecutive Round B
smoke runs (`e2e-smoke-20261129-215332`, `e2e-smoke-20261129-220323`,
`e2e-smoke-20261129-220450`) are each 14 PASS / 2 environmental SKIP / 0 FAIL
with exit 0, all 15 `Capability` variants are mapped by reachable journeys, and
the e2e gate is wired into `cargo xtask ci` without OS input injection. Evidence:
`docs/evidence/qa/T-0401.md`.

## BUG-001 — Recent documents render as oversized vertical tile boxes

- Reported: 2026-11-29
- Priority: P1
- Status: verified
- Area: app/ui, Home/Recent view
- Observed: On launch, Home > Recent ("20 recent documents") shows each recent
  document in a very large tile or box laid out vertically. The layout consumes
  most of the window, only six of the 20 documents are visible, and the list is
  not scannable.
- Expected: The Recent list uses the taste-skill design, with no boxed card
  containers. Each entry shows the document name plus useful metadata (path
  and/or last-opened date), rows are compact and readable, all 20 documents are
  reachable, and the four theme/control captures are reviewed.
- Repro: Launch pdfxi-ui 0.1.9 -> Home -> Recent on a profile with about 20
  recent documents.
- Acceptance: The Recent view renders compactly with transparent full-width
  rows, hover-only highlight and no boxed card containers/borders/filled tiles;
  every document is visible or reachable by scrolling; the four theme/control
  captures are reviewed; and a widget/UI test asserts the layout. Verified on
  the installed build.
- Evidence: `docs/evidence/ui/T-0397.md` with
  `docs/evidence/ui/t0397-light-windows.png`, `t0397-light-macos.png`,
  `t0397-dark-windows.png`, `t0397-dark-macos.png` and `t0397-bottom.png`.
  Built-viewer e2e run `e2e-smoke-20261129-192425`: `home-recent-compact` PASS
  (`target/e2e/e2e-smoke-20261129-192425/report.json`, 20 titles and 20
  last-opened metadata hits). Installed 0.1.10 check: run
  `e2e-smoke-20261129-212244` (`home-recent-compact` PASS, 20 titles and 20
  last-opened metadata hits;
  `target/e2e/installed-0.1.10/e2e-smoke-20261129-212244/report.json`) and
  `docs/evidence/release/T-0403/t0403-bug001-{light,dark}-{windows,macos}.png`
  — four 1600x1000 captures reviewed: compact transparent rows, no boxed cards,
  only the neutral `t0397-fixtures` folder name and dates, no absolute paths or
  real user names.

## TASK-002 — Security-audit then install the taste-skill skills

- Reported: 2026-11-29
- Priority: P1
- Status: verified
- Area: skills / security
- Source: <https://github.com/Leonxlnx/taste-skill>
- Scope: Fetch and read the repository without executing anything. Audit every
  skill file (`SKILL.md` and all supporting scripts and assets) for prompt
  injection, hidden or encoded instructions, data exfiltration, destructive
  commands, credential access, network callbacks, and supply-chain risk. Record
  findings and hashes. Only after a clean audit, install the skills into the
  OpenCode skills directory and verify they load.
- Expected: A per-file safety verdict (safe, suspicious, or malicious), no
  execution of untrusted code during review, and installed skills that are
  inspectable and removable.
- Acceptance: Audit evidence is pasted in this entry (file list, hashes,
  findings). No prompt-injection or malicious behavior is found, or every issue
  is remediated. The source commit is pinned, and the installed skills are
  confirmed discoverable.
- Note: After install, the taste skill must be discoverable by the main agent
  and subagents; `verified` includes fresh-session discovery. The taste skill is
  the design authority for TASK-006; the `opencode-visual-design-concepts` skill
  does not apply.
- Scope note: For TASK-002, `verified` means installed skills are discoverable;
  it does not mean a viewer build was installed.
- Evidence: `docs/evidence/security/T-0398.md` records the ACCEPT audit
  (1,632 installed files, pinned commit
  `952435f63acece7d2fcb4b4d3c1786c1c43603e0`), the post-reload `GET /api/skill`
  listing with `design-taste-frontend`, and the fresh `general` subagent session
  `ses_dd65053b5ffexAn54R4bv3zZDr` that loaded the skill from
  `~/.config/opencode/skills/design-taste-frontend`.

## BUG-003 — Edit text requires a separate Recognize text step

- Reported: 2026-11-29
- Priority: P1
- Status: verified
- Area: app/ui, Edit PDF tool (OCR workflow)
- Observed: On a scanned or image-only page, choosing "Edit text" does nothing
  useful until the user also clicks "Recognize text". The Edit PDF panel reports
  "No object selected" and presents Edit text and Recognize text as separate
  actions, so the user must discover the hidden two-step sequence before any
  text can be edited.
- Expected: Choosing Edit text on a page with no editable text layer
  automatically runs OCR for the relevant page, with progress and a way to
  cancel, then opens the inline text editor on the recognized text. Pages that
  already contain real text must not run OCR. The manual "Recognize text"
  action can remain as an explicit re-OCR path.
- Repro: Open a scanned or image-only PDF -> Edit PDF -> Edit text -> observe
  that no editable text appears until Recognize text is clicked manually.
- Acceptance: One Edit text click on a scanned page triggers OCR and lands in
  the inline editor with no separate step. Text-based pages still edit
  immediately. Progress, cancel, failure, and timeout paths are handled. Tests
  cover both page kinds, and the result is verified on the installed build.
- Notes: Follow-up to T-0391 (Recognize text with searchable/editable OCR).
- Evidence: `docs/evidence/ui/T-0399.md` with
  `docs/evidence/ui/t0399-progress.png` and `docs/evidence/ui/t0399-cancel.png`.
  Built-viewer e2e run `e2e-smoke-20261129-194442`: `bug-003-auto-ocr` PASS,
  step 7 (inline editor after automatic OCR) in 1255 ms
  (`target/e2e/t0399-postfix/e2e-smoke-20261129-194442/report.json`). Installed
  0.1.10 check: run `e2e-smoke-20261129-212244` — `bug-003-auto-ocr` PASS, all
  nine steps PASS, step 7 (inline editor after automatic OCR) in 353 ms; the
  installed screenshot is
  `target/e2e/installed-0.1.10/e2e-smoke-20261129-212244/bug-003-auto-ocr/screenshots/step-08-shot.png`
  (`target/e2e/installed-0.1.10/e2e-smoke-20261129-212244/report.json`).

## BUG-004 — Scanned page selects as one whole-page image

- Reported: 2026-11-29
- Priority: P1
- Status: verified
- Area: app/ui, Edit PDF selection and OCR text layer
- Observed: On the scanned McCarney PDF, Edit PDF reports
  "Image on page 1: x 0.0, y 0.0, 792.7 x 608.4". Any click selects the entire
  page as a single image object. No line, word, or run can be selected, so text
  editing is impossible. OCR has not run and there is no text layer to
  hit-test.
- Expected: When editing text on an image-only page, OCR runs automatically and
  the page gains a text layer. Clicking a line then selects that line (or
  word/run) for editing instead of the whole page. The page image stays
  selectable as an image outside text-edit mode, while text-edit mode prefers
  recognized text runs.
- Repro: Open a scanned PDF -> Edit PDF -> click a line -> observe the whole
  page image selected and no text selection.
- Acceptance: After OCR, line-level clicks select recognized text. The
  whole-page image no longer swallows text selection in text-edit mode. Tests
  cover hit-testing on an image-only page before and after OCR. Verified on the
  installed build.
- Notes: Overlaps BUG-003 (automatic OCR); this item covers the
  selection/hit-testing half. Related to T-0391. The manual installed click is
  limited by `orchestration/blockers/T-0401.md`: pointer input cannot be
  synthesized on this host, so the click half remains covered by the named
  deterministic widget tests and reports SKIP (`pointer_input_unavailable`) in
  the e2e journey.
- Evidence: `docs/evidence/ui/T-0400.md` and the T-0399 nearest-line/auto-OCR
  section of `docs/evidence/ui/T-0399.md`, with
  `docs/evidence/ui/t0400-before-edit-text-click.png`,
  `t0400-after-edit-text-click.png`, `t0400-normal-click-image-after-ocr.png`
  and `t0400-inline-editor-on-line.png`. Installed 0.1.10 check: run
  `e2e-smoke-20261129-212244` — `bug-004-line-selection` reports
  `SKIP (pointer_input_unavailable)`, as expected. On the installed build the
  auto-OCR path selected the nearest recognized line: with **Edit text** invoked
  and nothing selected on the image-only page, OCR ran automatically and the
  editor opened on the nearest line, visible in the installed screenshot
  `target/e2e/installed-0.1.10/e2e-smoke-20261129-212244/bug-003-auto-ocr/screenshots/step-08-shot.png`
  (the editor card and the canvas outline report that line). A synthesized
  manual canvas click is impossible on this host — window activation is denied
  and pointer messages never become egui interactions
  (`orchestration/blockers/T-0401.md`) — so the direct manual-click half remains
  covered by the deterministic widget tests in `docs/evidence/ui/T-0400.md`,
  not by an installed click. Report:
  `target/e2e/installed-0.1.10/e2e-smoke-20261129-212244/report.json`.

## TASK-005 — Human-like end-to-end feature test framework

- Reported: 2026-11-29
- Priority: P1
- Status: verified
- Area: qa / app; release gate
- Goal: Catch UI and workflow regressions like BUG-001, BUG-003, and BUG-004
  automatically by driving the real installed build through scripted user
  journeys, rather than relying only on unit and widget tests.
- Existing base to extend: `scripts/ui-smoke.ps1`,
  `crates/pdfxi-app/tests/ui_controls.rs`, `egui_kittest` widget tests, UI
  Automation plus posted-window-message probes, `scripts/test-installer.ps1`,
  and `cargo xtask ci`.
- Scope:
  1. Journey runner: fixture, launch arguments, isolated profile, ordered steps
     (UIA invoke, click coordinates, type, shortcuts, wheel/drag), and
     assertions (UIA tree, clipboard, saved-file text/bytes, render
     screenshot/pixel diffs, OCR text, no crash or hang, bounded wall-clock).
  2. Deterministic setup: fixed window size and DPI, seeded recent list, pinned
     fixtures, clean profile per run, and no OS-level input injection.
  3. Human-journey suites mapped to shipped capabilities and the A-/O-
     acceptance rows: open recent, selection/copy, edit text on text and
     scanned pages, OCR, comments, forms, sign, redact, protect, export,
     print-to-PDF, save/save-as, undo/redo, tabs, and theme/control variants.
  4. Evidence and triage: per-run JSON/HTML report, before/after screenshots,
     logs, and timings. Every failure produces a triage entry that can become a
     `BUG-NNN`.
  5. Gates: `cargo xtask e2e --suite smoke` inside `cargo xtask ci` (target
     under 15 minutes) and `--suite full` nightly. Hardware-dependent steps are
     tagged and skippable.
- Acceptance:
  - Runs against the packaged or installed build on a clean profile and leaves
    artifacts.
  - Reproduces the current logged bugs (at least BUG-001, BUG-003, and
    BUG-004) as failing journeys before the fixes, and passes them after.
  - Three consecutive smoke runs are green with no flakes. Failures include
    screenshots and the exact failing step.
  - A coverage report lists every shipped capability with the journey(s) that
    exercise it, and `docs/testing` is updated.
  - Wired into the local gate without weakening existing gates, with portable
    paths and no secrets.
- Evidence (Round B, installed 0.1.10): three consecutive smoke runs, each
  `14 PASS / 0 FAIL / 2 SKIP` (skips: `bug-004-line-selection`
  `pointer_input_unavailable`, `shared-panel` `shared_folder_unavailable`) and
  exit 0:
  - `e2e-smoke-20261129-215332` —
    `target/e2e/roundb-1/e2e-smoke-20261129-215332/report.json`, SHA-256
    `4844805366BB32CF768BAA7F4599DF512FD8B8124F6A014DBA80513733AA93CF`.
  - `e2e-smoke-20261129-220323` —
    `target/e2e/roundb-2/e2e-smoke-20261129-220323/report.json`, SHA-256
    `45105BBE269CD7B674FF18520DFE7D0D40BD97395AA4DBFB3A3AF3262F158357`.
  - `e2e-smoke-20261129-220450` —
    `target/e2e/roundb-3/e2e-smoke-20261129-220450/report.json`, SHA-256
    `EE0F1A8B71E837F08FDB2348A817ED674B656CCFA42076631FFDA66075514C56`.
  - Coverage gate: `cargo xtask e2e --coverage` → `E2E COVERAGE OK: 15
    capabilities mapped by 16 journey(s)`; `cargo xtask e2e --list` →
    `E2E LIST OK: 19 journeys`. Full report: `docs/evidence/qa/T-0401.md`.

## BUG-006 — No zoom in/out buttons near Find in the top toolbar

- Reported: 2026-11-29
- Priority: P2
- Status: verified
- Area: app/ui, top command bar
- Observed: The top bar has Find at the far right but no visible Zoom out or
  Zoom in buttons beside it. Zoom controls exist only in the bottom status bar,
  so they are easy to miss and are not where the user expects them.
- Expected: A minus and a plus button sit immediately next to Find in the top
  toolbar, styled and spaced like the existing toolbar buttons (same height,
  icon weight, hover and pressed states, and tooltips "Zoom out" and "Zoom
  in"). They drive the same zoom commands, respect the minimum and maximum
  clamp (disabled at the limits), work in all four theme and control
  combinations, and do not crowd or shift Find. Keep the bottom-bar zoom
  controls or make them consistent, with no duplicate or conflicting labels.
- Repro: Open a document in pdfxi-ui 0.1.9 -> look at the top-right toolbar
  around Find -> no zoom buttons.
- Acceptance: Minus and plus buttons are visible next to Find, match the
  existing UI structure and style, zoom the canvas by one step per click,
  expose accessible names and disabled states, are covered by a widget test,
  and are verified on the installed build in all four theme and control
  combinations.
- Evidence: `docs/evidence/ui/T-0402.md` with
  `docs/evidence/ui/t0402-light-windows.png`, `t0402-light-macos.png`,
  `t0402-dark-windows.png` and `t0402-dark-macos.png`. Installed 0.1.10 check:
  run `e2e-smoke-20261129-212244` — `top-zoom-buttons` PASS, one Zoom in click
  reported `Zoom in: 125%`
  (`target/e2e/installed-0.1.10/e2e-smoke-20261129-212244/report.json`) — plus
  `docs/evidence/release/T-0403/t0403-bug006-{light,dark}-{windows,macos}.png`,
  four 1600x1000 captures with `fixtures/minimal.pdf` open. All four were
  reviewed: the right group reads minus, plus, Find, Tools left to right with no
  overlap or clipping and Tools fully visible, and the status line is the
  neutral `Opened fixtures/minimal.pdf`.

## TASK-006 — Apply taste-skill design to the Recent documents list

- Reported: 2026-11-29
- Priority: P1
- Status: verified
- Area: app/ui, Home/Recent
- Observed: The user rejected the oversized, boxed recent tiles. Each recent
  document renders as a large card/box in a vertical stack, which consumes most
  of the window, hides most of the 20 entries, and is not scannable.
- Expected: Apply the taste-skill design to the Recent list: transparent
  full-width rows with a hover-only highlight, no card containers, borders or
  filled tiles; 13px/strong titles and 11px muted path/date metadata; dividers
  of 0.5px at most. All 20 entries must be reachable, with four theme/control
  captures reviewed.
- Scope: Redesign the Home > Recent rows in `app/ui`; remove the boxed card
  containers and apply the typography, spacing, divider and hover treatment
  above.
- Design authority: the installed `design-taste-frontend` taste skill. The
  `opencode-visual-design-concepts` skill does not apply to this desktop UI.
- Acceptance: Recent rows are transparent and full-width with hover-only
  highlight and no card containers/borders/filled tiles; titles are 13px/strong
  and metadata 11px/muted; dividers are 0.5px at most; all 20 documents are
  reachable; four theme/control captures are reviewed; a widget/UI test asserts
  the layout, and the result is verified on the installed build.
- Notes: Related to T-0397 and BUG-001; this is the design-acceptance companion
  to BUG-001, not a second defect.
- Evidence: `docs/evidence/ui/T-0397.md` with
  `docs/evidence/ui/t0397-light-windows.png`, `t0397-light-macos.png`,
  `t0397-dark-windows.png`, `t0397-dark-macos.png` and `t0397-bottom.png`; the
  four theme/control captures plus the bottom-of-list capture were reviewed.
  Installed 0.1.10 check: run `e2e-smoke-20261129-212244`
  (`home-recent-compact` PASS, 20 titles and 20 last-opened metadata hits;
  `target/e2e/installed-0.1.10/e2e-smoke-20261129-212244/report.json`) and the
  four `docs/evidence/release/T-0403/t0403-bug001-{light,dark}-{windows,macos}.png`
  captures, each reviewed: transparent full-width rows, hover-only highlight,
  no cards/borders/filled tiles, 13px/strong titles and 11px muted metadata,
  and neutral `t0397-fixtures` path text only.

## TASK-007 — Ensure main agent and subagents can access project/global skills

- Reported: 2026-11-29
- Priority: P1
- Status: verified
- Area: tooling/skills
- Scope: Add an explicit `skill: allow` permission at project level; rely on
  OpenCode discovery from `~/.config/opencode/skills` and `.opencode/skills`;
  verify a fresh subagent can load the installed taste skill.
- Acceptance: The main agent and a fresh subagent can load
  `design-taste-frontend`; the five pre-existing skills are unchanged; no
  secrets are added or exposed.
- Notes: Supports TASK-006 (the taste skill is its design authority) and
  TASK-002 (installed-skill discovery).
- Evidence: `docs/evidence/security/T-0398.md` records the post-reload
  `GET /api/skill` listing with `design-taste-frontend` and the main-agent
  catalog of eight skills, plus the fresh `general` subagent session
  `ses_dd65053b5ffexAn54R4bv3zZDr` that loaded the skill (body begins
  `# tasteskill 2.5`, eight IDs visible); the five pre-existing global skills
  are unchanged.

## BUG-009 — Top toolbar overlaps and clips at 1600x1000 on a 1.5x DPI display

- Reported: 2026-11-29
- Priority: P1
- Status: verified
- Area: app/ui, top command bar
- Observed: In the BUG-001 evidence captures (`t0397-light-windows.png`,
  `t0397-dark-windows.png`) the window is 1600x1000 at 1.5x DPI, which is
  1066 UI points wide. The left group (Open, Print, page rotation, Fit, Actual,
  Edit, Comment, Highlight, Sign, Organize, Export, AI Assistant) and the
  right group (zoom, Find, Tools) both claim their full width in one row, so
  `AI Assistant` paints underneath `Tools` and `Tools` is clipped at the right
  edge. At 1920x1200 the same bar fits, so the defect only shows on common
  laptop-size or scaled displays.
- Expected: The command bar never overlaps or clips at any supported width.
  When the full labels do not fit, it switches to a quieter compact form
  (icon buttons with the same accessible names and tooltips) instead of
  drawing on top of itself. Find, the zoom pair and Tools stay grouped and
  readable, and every action stays reachable in one click.
- Repro: Launch pdfxi-ui at 1600x1000 with 1.5x DPI scaling -> observe the
  top command bar on Home (no document) and with a document open.
- Acceptance: At 1600x1000/1.5x and 1920x1200 no two command-bar controls
  overlap, nothing is clipped, every control keeps its accessible name and
  tooltip, the zoom/find/tools group stays adjacent, and a widget test asserts
  the non-overlap at both widths. Verified on the installed build with the four
  theme/control captures retaken.
- Notes: Found during the T-0397 vision review and confirms the T-0402
  "do not crowd or shift Find" clause. T-0402's 1920 capture did not expose it.
- Evidence: `docs/evidence/ui/T-0404.md` with
  `docs/evidence/ui/t0404-light-windows.png`, `t0404-light-macos.png`,
  `t0404-dark-windows.png` and `t0404-dark-macos.png`; the regression was seen
  in `t0397-light-windows.png` and `t0397-dark-windows.png`. Built-viewer e2e
  run `e2e-smoke-20261129-193049` (`home-recent-compact` PASS) exercised the
  fixed bar at 1600x1000 / 1.5x DPI. Installed 0.1.10 check: run
  `e2e-smoke-20261129-212244` (`home-recent-compact` and `top-zoom-buttons`
  PASS; `target/e2e/installed-0.1.10/e2e-smoke-20261129-212244/report.json`),
  with all eight 1600x1000 captures under `docs/evidence/release/T-0403/`
  (`t0403-bug001-*.png` on Home and `t0403-bug006-*.png` with a document open)
  reviewed: every control is icon-only at 1066 UI points, no two controls
  overlap, nothing is clipped, and Tools is fully visible at the right edge in
  all four theme/control combinations.

## BUG-007 — Ctrl+mouse wheel does not zoom the document

- Reported: 2026-11-29 (recorded retroactively when the tracker was introduced)
- Priority: P1
- Status: verified
- Area: app/ui, document canvas zoom
- Observed: Holding Ctrl and turning the mouse wheel over the canvas did nothing.
  Plain wheel scrolling, the bottom-bar zoom picker and the Ctrl+= / Ctrl+- keys
  worked, so the document could be zoomed only through those controls.
- Expected: Ctrl+wheel zooms the on-screen document in and out around the
  pointer, a plain wheel still scrolls, the zoom is clamped and reported.
- Root cause: egui reports Ctrl+wheel and trackpad pinch as a zoom delta and
  keeps them out of the scroll delta; the canvas only read the scroll delta.
- Fix: T-0395 consumes `input.zoom_delta()` before building the layout, applies
  `Zoom::custom(layout.scale() * factor)`, keeps the canvas point under the
  pointer fixed, clamps to 10%-800%, reports `Zoom: N%`, and requests a repaint
  while egui smooths the delta. Released in 0.1.9.
- Tests: `ui::widget_tests::ctrl_wheel_zooms_the_canvas_and_plain_wheel_still_scrolls`,
  `ui::tests::zoom_keeps_the_canvas_point_under_the_pointer`,
  `ui::tests::zoom_out_uses_the_new_centring_padding`,
  `ui::tests::canvas_pad_only_centres_content_that_fits`.
- Evidence: `docs/evidence/app/T-0395.md`,
  `docs/evidence/release/T-0396.md`; screenshots in
  `docs/evidence/release/T-0396/`.
- Installed check: 0.1.9 plain wheel scrolled to later content at 100%; the
  bottom-bar Zoom in control took the page to 150%. The exact Ctrl+wheel chord
  cannot be synthesized on the installed build because winit reads the physical
  keyboard for modifiers; the event routing is covered by the widget test.

## BUG-008 — Added text wraps at the old block width and the box cannot be widened

- Reported: 2026-11-28 (recorded retroactively when the tracker was introduced)
- Priority: P1
- Status: verified
- Area: app/ui, Edit PDF in-place text editing
- Observed: After adding words in **Edit text**, the extra words wrapped onto
  the next line inside the automatically sized box. Dragging the corner handles
  did not widen the box; it scaled the glyphs while keeping the old wrap width.
- Expected: Adding words keeps them inline in the original font, and dragging a
  text block corner changes the wrap width so the same words can be held on one
  line without changing the font size.
- Root cause: `replace_run_text` reflowed at the old block width, and
  `resize_text_block` scaled `Tm`/`Tf` about the block origin.
- Fix: T-0393 added `pdfxi-edit::replace_text_block_inline`, which rebuilds the
  block to the page's right edge; text-block resize now changes the wrap width
  and reflows at the same font size (images still scale). Released in 0.1.8.
- Tests: `content_edit::tests::inline_replacement_extends_the_line_instead_of_wrapping`,
  `content_edit::tests::resize_text_block_reflows_at_the_new_width`,
  `ui::shell::edit_tool::tests::editing_text_extends_the_line_instead_of_wrapping`,
  `ui::shell::edit_tool::tests::resizing_a_text_block_reflows_the_reopened_text`,
  `tests::resized_text_reflows_and_image_renders_at_new_bounds`.
- Evidence: `docs/evidence/app/T-0393.md`,
  `docs/evidence/release/T-0394.md`; screenshots in
  `docs/evidence/release/T-0394/`.
- Installed check: 0.1.8 kept an appended `z` on one line (477.7 x 21.0 to
  490.3 x 21.0); a narrower drag reflowed to 251.4 x 71.2 on three lines, and
  widening restored 490.3 x 21.0 with the same font size.
