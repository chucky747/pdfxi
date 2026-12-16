# T-0560 — backend audit: tools, output and failure reporting

Date: 2026-12-16. Card `mxqgwor3-4-bgd84t`. Solo review (no subagents).

## Ranked findings

1. **BUG-132 (high, fixed T-0553)** — `pdfxi pages rotate/crop/resize --pages
   1-2,2` silently modified all pages because a `RotationTarget::All` style
   target was inferred; explicit lists now remain index targets. Installed CLI
   live check: markers appear exactly twice in each output
   (`docs/evidence/T-0557/cli-live.log`).
2. **BUG-137 (high, fixed T-0554)** — OCR completion painted the Edit PDF card
   before the shell footer consumed the worker result, so the card said done
   while the footer still said recognizing. `frame_ui` now polls OCR once before
   drawing; live installed run shows both switch together (`ocr-00372.png` →
   `ocr-00850.png`).
3. **BUG-141 (medium, fixed T-0558)** — Edit PDF kept the old document's OCR
   status after opening another file; cleared on document change.
4. **BUG-140 (medium, fixed T-0556)** — two Windows PowerShell WIA scanner
   tests ran on Linux and failed; gated `#[cfg(windows)]`; Windows `create_scan_`
   4 passed and `pages_` 21 passed, Linux rerun pending.

No new misleading-output defect was confirmed in this pass beyond these.

## Coverage

- Inspected page-edit target parsing/application (`pdfxi-cli/src/pages.rs`),
  session save error typing (`pdfxi-document`, `pdfxi-app` shell session/dialogs),
  OCR state machine and frame ordering (`pdfxi-app` edit_tool/ocr), CLI failure
  exit paths and tests.
- Suites run on the current tree (`suites.log`, all exit 0):
  - `cargo test -p pdfxi-forms --lib` — 340 passed.
  - `cargo test -p pdfxi-convert --lib` — 422 passed.
  - `cargo test -p pdfxi-render --lib` — 186 passed.
  - `cargo test -p pdfxi-automation --lib` — 220 passed.
- Earlier scoped runs on the same tree: `pdfxi-cli --test cli pages_` 21 passed
  and `create_scan_` 4 passed (T-0556 `docs/evidence/T-0556/checks.log`);
  `pdfxi-app --features ui,pdfium --lib ocr` 42 passed, 1 ignored (T-0558
  `checks.log`).
- Live installed checks for OCR and CLI page selection are in
  `docs/evidence/T-0557/review.md`.

## Limits

- Windows OCR/Windows-only scanner paths cannot be exercised on Linux/macOS;
  those are gated or documented. No physical scanner or printer was attached.
  Conversion/Office checks use fixtures and mocks, not Microsoft Office itself.
  Independent review is unavailable under the no-subagent instruction.
