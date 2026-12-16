# T-0562 — desktop UI visual and keyboard/control audit

Date: 2026-12-16. Card `mxqgworw-8-ryve3y`. Solo review (no subagents).

## Ranked findings

1. **BUG-134 (critical, fixed T-0553)** — the unsaved-changes prompt included
   the internal dirty marker inside the quoted filename and a background-tab
   close conflict acted on the wrong tab. Live installed retest: prompt says
   `"first.pdf" has unsaved changes.` (`docs/evidence/T-0557/b134b-prompt-zoom.png`);
   the conflict dialog names the background file and recovery preserves the
   foreground file (`b134b-conflict.png`, `b134b-after-recovery.png`).
2. **BUG-137 (high, fixed T-0554)** — OCR completion card/footer mismatch seen
   in earlier evidence; live installed turn shows both change together
   (`ocr-00372.png` → `ocr-00850.png`).
3. **BUG-141 (medium, fixed T-0558)** — stale OCR status from the previous
   document stayed in the Edit PDF card after opening another file (seen in
   `alpha-rotated.png`); cleared on document change.
4. No dead or unreachable control was confirmed in the inspected frames; layout
   tests remain the gate.

## Coverage

- Inspected current installed 0.1.16 frames with vision through real mouse and
  keyboard input (2560x1440 screen, 1920x1200 window, 144 DPI, 100% zoom):
  welcome/open, Edit PDF panel, Recognize text options, progress and completion,
  native Open/Save dialogs, unsaved-changes prompt, file-changed dialog, tab
  strip hover/close, Organize Pages selection and rotation, recovered document.
  All pictures and steps are in `docs/evidence/T-0557/`.
- Traced modal keyboard priority in `shell/keyboard.rs` (save conflict vs
  unsaved prompt, Escape/Tab/Enter), title-bar tab close hit target and hover
  reveal, and dialog state restoration (`save_conflict_ui` keeps the conflict
  until a choice). Earlier scoped app suites on this tree: `pdfxi-app --lib`
  1430 passed / 6 ignored and `ui_controls` 54 passed (T-0553 `checks.log`);
  after BUG-141: fmt and clippy clean, OCR tests 42 passed, 1 ignored (T-0558).
- Cross-platform viewer checks are tracked under T-0555.

## Limits

- Only Windows 11 at 100% scaling was observed live; dark/light themes, high
  contrast, narrow windows and screen-reader output rely on existing widget
  tests, not a fresh vision pass. No physical printer/scanner live test.
  Independent review is unavailable under the no-subagent instruction.
