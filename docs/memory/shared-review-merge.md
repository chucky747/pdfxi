---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"shared-review-merge","title":"Shared review import is a three-way merge with random comment identifiers","tags":["review","xfdf","comments"],"kind":"lesson","updated":"2026-12-23","verified":"2026-12-23","sources":["docs/evidence/T-0600/review.md"],"claims":[{"id":"shared-review-merge","type":"tested-lesson","status":"active","evidence":["docs/evidence/T-0600/review.md"]}]}
---

- `merge_xfdf` pairs comments by page, author, type and identifier, and compares
  both sides with the last merged file. Only a change on both sides is a conflict,
  and the user's text wins until they choose the shared one (BUG-207).
- Comment identifiers come from `unique_annotation_id`. Counters and object
  numbers give different comments one name when reviewers work on copies.
- A worker result is applied only when the document revision is unchanged
  (BUG-210).
