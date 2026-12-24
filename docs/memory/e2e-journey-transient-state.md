---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"e2e-journey-transient-state","title":"An e2e wait for a transient state fails once OCR is fast; accept the finished state too","tags":["e2e","tests","ocr"],"kind":"lesson","updated":"2026-12-24","verified":"2026-12-24","sources":["scripts/e2e/journeys/bug-003-auto-ocr.json","scripts/e2e.ps1","docs/evidence/T-0619/review.md"],"claims":[{"id":"e2e-journey-transient-state","type":"tested-lesson","status":"active","evidence":["scripts/e2e/journeys/bug-003-auto-ocr.json"]}]}
---

The smoke journey `bug-003-auto-ocr` waited a fixed 1.2 s after invoking Edit text and then
required the transient "Recognizing ... Cancel" label. Once Windows OCR ran fast enough to
finish inside that delay, the wait timed out on every run while the failure picture showed
"page made editable" and the inline editor open. The progress label and the Cancel control are
covered by the edit tool unit tests.

A journey that waits for a transient state should also accept the finished state, or begin
polling before the fixed settle delay, so that a faster product does not fail the test.
