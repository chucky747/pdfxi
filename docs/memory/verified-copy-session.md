---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"verified-copy-session","title":"Report verified copy only for matching new bytes","tags":["outputs","privacy"],"kind":"lesson","updated":"2026-12-25","verified":"2026-12-25","sources":["docs/evidence/T-0589/review.md"],"claims":[{"id":"verified-copy-session","type":"tested-lesson","status":"active","evidence":["docs/evidence/T-0589/review.md"]}]}
---

BUG-155: opening an occupied output path focuses the old tab without reloading
it. Redact and Sanitize must preserve existing outputs and unsaved edits.
Require a newly opened active tab with exactly the verified bytes before
showing a successful verification.

Revalidated on 2026-12-25 against `docs/evidence/T-0589/review.md`: the rule is unchanged.
