---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"whole-word-one-rule","title":"Whole-word search has one rule, shared by search and SearchIndex","tags":["search","pdfxi-text"],"kind":"lesson","updated":"2026-12-23","verified":"2026-12-23","sources":["docs/evidence/T-0602/review.md"],"claims":[{"id":"whole-word-one-rule","type":"tested-lesson","status":"active","evidence":["docs/evidence/T-0602/review.md"]}]}
---

- `pdfxi_text::search` and `SearchIndex` both use `boundaries::is_word_char`:
  letters, digits and underscore, in any script. `search` used to accept the
  option and ignore it (BUG-218).
- An option that a function accepts needs a test that fails when it is ignored.
