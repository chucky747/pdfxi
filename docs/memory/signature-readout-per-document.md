---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"signature-readout-per-document","title":"A signature result belongs to one document revision and to the field with its byte range","tags":["signing","tabs","viewer"],"kind":"lesson","updated":"2026-12-23","verified":"2026-12-23","sources":["docs/evidence/T-0610/review.md"],"claims":[{"id":"signature-readout-per-document","type":"tested-lesson","status":"active","evidence":["docs/evidence/T-0610/review.md"]}]}
---

A signature result is stored for each open tab together with the session revision it was
made for. It is shown only while that revision is current. Do not keep one result for the
whole window: opening or editing another file then clears or moves it (BUG-184).

The signed page is the page of the signature field whose `/V` `/ByteRange` equals the
checked range. Never assume page 1 and never reuse the page field of the Sign card, which
belongs to the next signature (BUG-156).
