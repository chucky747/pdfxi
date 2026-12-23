---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"viewer-test-scratch","title":"Viewer unit tests take files from test_scratch so nothing is left behind","tags":["testing","cleanup","pdfxi-app"],"kind":"lesson","updated":"2026-12-23","verified":"2026-12-23","sources":["docs/evidence/T-0601/review.md"],"claims":[{"id":"viewer-test-scratch","type":"tested-lesson","status":"active","evidence":["docs/evidence/T-0601/review.md"]}]}
---

- Use `crate::test_scratch::folder` or `file` in pdfxi-app unit tests. The folder
  is removed when the test thread ends, also after a failure.
- Do not write to a shared `target/tmp/<name>` with a process ID in the file name.
  One full run used to leave 816 files (BUG-215, BUG-216).
