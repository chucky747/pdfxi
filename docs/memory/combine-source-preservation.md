---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"combine-source-preservation","title":"Combine must preserve a source named combined.pdf","tags":["outputs","safety"],"kind":"lesson","updated":"2026-12-23","verified":"2026-12-23","sources":["docs/evidence/T-0587/review.md"],"claims":[{"id":"combine-source-preservation","type":"tested-lesson","status":"active","evidence":["docs/evidence/T-0587/review.md"]}]}
---

BUG-179: an input can have the default output name. Protect every source,
not just the visible tab. Use a new destination and exclusive creation;
check the page count and unchanged input bytes with two distinct fixtures.
