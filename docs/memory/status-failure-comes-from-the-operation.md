---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"status-failure-comes-from-the-operation","title":"A status message is a failure only when the operation says so","tags":["ui","status","errors"],"kind":"lesson","updated":"2026-12-23","verified":"2026-12-23","sources":["docs/evidence/T-0615/review.md"],"claims":[{"id":"status-failure-comes-from-the-operation","type":"tested-lesson","status":"active","evidence":["docs/evidence/T-0615/review.md"]}]}
---

The status line once searched its text for words, so "Document unlocked" and "Saved
invalid.pdf" were red. Text can hold any file name; never derive severity from it.

Show a failure with `PdfxiApp::fail`, a result with `report`, and a refusal whose text is
already shown with `failed_if`. A plain `self.status = ..` is always neutral. A new failure
that forgets `fail` stays neutral and no test finds it, so look for it in review.
