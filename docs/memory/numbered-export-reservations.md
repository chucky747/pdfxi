---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"numbered-export-reservations","title":"Reserve every numbered image export before writing pages","tags":["outputs"],"kind":"lesson","updated":"2026-12-23","verified":"2026-12-23","sources":["docs/evidence/T-0590/review.md"],"claims":[{"id":"numbered-export-reservations","type":"tested-lesson","status":"active","evidence":["docs/evidence/T-0590/review.md"]}]}
---

BUG-158: choosing a base filename does not approve replacing numbered
siblings. Reserve every page exclusively before writing the rendered
buffers and roll back only newly created outputs on failure.
