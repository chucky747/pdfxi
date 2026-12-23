---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"shared-review-replacement","title":"Compare comments before replacing a shared review file","tags":["review","outputs"],"kind":"lesson","updated":"2026-12-23","verified":"2026-12-23","sources":["docs/evidence/T-0594/review.md"],"claims":[{"id":"shared-review-replacement","type":"tested-lesson","status":"active","evidence":["docs/evidence/T-0594/review.md"]}]}
---

BUG-202: the review file belongs to every reviewer. Decide from the comments in
it, not from a remembered import: undo, close and restart would make that stale.
An explicit replacement covers only the version the user was shown, under a lock.
