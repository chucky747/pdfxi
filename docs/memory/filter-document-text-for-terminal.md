---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"filter-document-text-for-terminal","title":"Every word from a document is filtered before it is printed to a terminal","tags":["cli","security"],"kind":"lesson","updated":"2026-12-23","verified":"2026-12-23","sources":["docs/evidence/T-0607/review.md"],"claims":[{"id":"filter-document-text-for-terminal","type":"tested-lesson","status":"active","evidence":["docs/evidence/T-0607/review.md"]}]}
---

- Author, type, date and state come from the PDF just like the text. All of them can
  hold escape codes. `comment_list.rs` sends each through `one_line` (BUG-213).
- A claim such as "control characters are not sent" needs a test with hostile input in
  every field, not only in the obvious one.
