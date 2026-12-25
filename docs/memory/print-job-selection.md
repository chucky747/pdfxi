---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"print-job-selection","title":"Carry selected pages into native print job","tags":["printing","privacy"],"kind":"lesson","updated":"2026-12-25","verified":"2026-12-23","sources":["docs/evidence/T-0588/review.md"],"claims":[{"id":"print-job-selection","type":"tested-lesson","status":"active","evidence":["docs/evidence/T-0588/review.md"]}]}
---

BUG-205: the endpoints of a disjoint page list cannot represent its gaps.
The native dialog must see only the validated job. Map geometry and raster
requests through the same page list so All never restores an omitted page.
