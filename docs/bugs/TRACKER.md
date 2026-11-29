# PDFXI Bug Tracker

Last updated: 2026-11-29
Next ID: BUG-009

This file is the durable record of user-reported defects and defect-driven
tasks. It is required for acceptance: a bug is not accepted until its entry here
is updated with evidence and a verified status.

## Rules

- Every new bug is recorded here before work starts, using the next `BUG-NNN`
  ID. Do not keep defects only in chat, a plan file, or a commit message.
- Non-defect work that comes out of a report (for example a test framework)
  uses `TASK-NNN` and the same fields.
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

| ID | Pri | Status | Area | Summary |
|---|---|---|---|---|
| BUG-001 | P1 | pending | app/ui, Home/Recent | Recent documents render as oversized vertical tile boxes |
| TASK-002 | P1 | pending | skills / security | Security-audit then install the `taste-skill` skills |
| BUG-003 | P1 | pending | app/ui, Edit PDF | `Edit text` requires a separate `Recognize text` step |
| BUG-004 | P1 | pending | app/ui, Edit PDF | Scanned page selects as one whole-page image; no line selection |
| TASK-005 | P1 | pending | qa / app | Human-like end-to-end feature test framework |
| BUG-006 | P2 | pending | app/ui, top toolbar | No zoom in/out buttons near Find |

## Recently fixed

| ID | Pri | Status | Area | Summary |
|---|---|---|---|---|
| BUG-007 | P1 | verified | app/ui, canvas zoom | Ctrl+mouse wheel did not zoom the on-screen document |
| BUG-008 | P1 | verified | app/ui, Edit PDF text | Added text wrapped at the old block width and the box could not be widened |

## BUG-001 — Recent documents render as oversized vertical tile boxes

- Reported: 2026-11-29
- Priority: P1
- Status: pending
- Area: app/ui, Home/Recent view
- Observed: On launch, Home > Recent ("20 recent documents") shows each recent
  document in a very large tile or box laid out vertically. The layout consumes
  most of the window, only six of the 20 documents are visible, and the list is
  not scannable.
- Expected: Recent documents use a compact, responsive list or grid. Each entry
  shows the document name plus useful metadata (path and/or last-opened date),
  rows/cards are readable, all 20 documents are reachable, and the layout holds
  in all four theme and control combinations.
- Repro: Launch pdfxi-ui 0.1.9 -> Home -> Recent on a profile with about 20
  recent documents.
- Acceptance: The Recent view renders compactly, every document is visible or
  reachable by scrolling, and a widget/UI test asserts the layout. Verified on
  the installed build.
- Evidence: Screenshot supplied in the 2026-11-29 session; not yet committed.

## TASK-002 — Security-audit then install the taste-skill skills

- Reported: 2026-11-29
- Priority: P1
- Status: pending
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

## BUG-003 — Edit text requires a separate Recognize text step

- Reported: 2026-11-29
- Priority: P1
- Status: pending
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
- Evidence: Screenshot supplied in the 2026-11-29 session; not yet committed.

## BUG-004 — Scanned page selects as one whole-page image

- Reported: 2026-11-29
- Priority: P1
- Status: pending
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
  selection/hit-testing half. Related to T-0391.
- Evidence: Screenshot supplied in the 2026-11-29 session; not yet committed.

## TASK-005 — Human-like end-to-end feature test framework

- Reported: 2026-11-29
- Priority: P1
- Status: pending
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

## BUG-006 — No zoom in/out buttons near Find in the top toolbar

- Reported: 2026-11-29
- Priority: P2
- Status: pending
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
- Evidence: Screenshot supplied in the 2026-11-29 session; not yet committed.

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
