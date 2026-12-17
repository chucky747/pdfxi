# T-0559 — backend audit: document content and data preservation

Date: 2026-12-16. Card `mxqgwoii-2-pnamz3`. Solo review (no subagents);
source inspection with targeted test suites. Findings were logged as their own
bug cards during the review and are linked below rather than duplicated here.

## Ranked findings

1. **BUG-133 (high, fixed T-0553)** — `DocumentSession::save_as` to the open
   file or an alias skipped the external-change identity check and could
   overwrite another program's edits. Now compares source/destination
   (canonicalized) and delegates same-file saves to `save()`; recovery to a
   different path is preserved. Regression tests in `pdfxi-document/tests/session.rs`.
2. **BUG-134 (critical, fixed T-0553)** — resolving a save conflict raised by
   closing a background tab acted on the foreground tab and could save the
   foreground revision over the wrong file. Conflict now carries the tab id,
   rejects a destination open in another tab, writes only the requested tab
   and closes only it. Regression tests in `pdfxi-app` shell session.
3. **BUG-132 (high, fixed T-0553)** — repeated/overlapping page lists in
   `pages rotate/crop/resize` expanded to every page; explicit page targets now
   stay index-based and core deduplicates. Regression in `pdfxi-cli/tests/cli.rs`.
4. **BUG-141 (medium, fixed T-0558)** — after a document change the Edit PDF
   card kept the previous document's OCR completion status; found in the live
   installed viewer, fixed in `EditToolState::reset_document`.

No new data-preservation defect was confirmed in this pass beyond these.

## Coverage

- Inspected `pdfxi-core` document parse/save and page-plan path, `pdfxi-text`
  extraction/search helpers, `pdfxi-document` session revision/save/save_as/
  save_forced and identity handling, and `pdfxi-edit` revision commit.
- Suites run on the current tree (`suites.log`, all exit 0):
  - `cargo test -p pdfxi-core --lib` — 448 passed.
  - `cargo test -p pdfxi-text --lib` — 69 passed.
  - `cargo test -p pdfxi-document` — 3 + 8 passed, 1 ignored
    (`session_signs_saves_reopens_and_detects_tampering`, which requires the
    local test PFX).
  - `cargo test -p pdfxi-edit --lib` — 388 passed.
- Live installed checks of same-file Save As conflict and background-tab
  conflict are under `docs/evidence/T-0557/`.

## Limits

- Revision history is bounded by design; extremely deep histories drop oldest
  revisions (covered by unit tests). No gigantic multi-GB/hostile corpus fuzzing
  was repeated here; fuzz smoke is part of the full gate. Only the Windows build
  was exercised live. Independent review is unavailable under the owner's
  no-subagent instruction.
