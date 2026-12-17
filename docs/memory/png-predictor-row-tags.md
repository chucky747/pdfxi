---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"png-predictor-row-tags","title":"PNG predictors 10-15 carry a per-row filter byte; decode it (BUG-110)","tags":["migrated-memory","pdf-parsing","core","flate","xref"],"kind":"tested-lesson","updated":"2026-12-13","verified":"2026-12-13","sources":["docs/evidence/bugs/T-0548.md","docs/evidence/bugs/T-0549.md","crates/pdfxi-core/tests/png_predictor.rs"],"origin":"tested-lesson","review":{"basis":"tested-lesson","reference":"T-0548 fix (commit 179f893) verified on the installed 0.1.16 build in T-0549 (commit 32f7bc5); migrated from veyra-core memories/inbox/2026-12-13-bug110-111-rdsp.md","reviewedAt":"2026-12-13"},"claims":[{"id":"decode-tagged-rows","type":"tested-lesson","status":"active","evidence":["docs/evidence/bugs/T-0548.md","crates/pdfxi-core/tests/png_predictor.rs"]},{"id":"parser-failure-looks-like-feature-failure","type":"observation","status":"active","evidence":["docs/evidence/bugs/T-0548.md","docs/evidence/bugs/T-0549.md"]}]}
---

Flate streams with `/Predictor` 10-15 (PNG predictors) start every row with a
filter-type byte. `pdfxi-core` treated them as having no per-row tag. A real
government form's incremental `/XRef` streams (Predictor 12, Columns 4 or 5,
every row tagged 0x02) then failed as "truncated predictor row", which aborted
loading the whole core document.

Fix (T-0548, commit `179f893`): decode spec-tagged rows. Keep the legacy
untagged layout only when the tagged shape does not fit arithmetically (never
for predictor 15), and reject a bad tag in a shape that does fit. Tests:
`crates/pdfxi-core/tests/png_predictor.rs`.

Lesson for triage: one parser failure surfaced as two unrelated-looking feature
bugs. Find reported "No matches" because there was no core page frame
(BUG-110), and OCR then exposed a separate encoding defect (BUG-113, see
`powershell-encoding-and-exit-codes`). When several features fail on one file,
check whether the core document opened at all (`pdfxi info`) before debugging
each feature. Verified on the installed 0.1.16 build in T-0549
(`docs/evidence/bugs/T-0549.md`).

Migrated on 2026-12-13 from the old memory store (inbox note
`2026-12-13-bug110-111-rdsp.md`, `2026-12-12-T-0548-png-predictor-*.md`).
