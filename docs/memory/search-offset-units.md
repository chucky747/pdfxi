---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"search-offset-units","title":"SearchMatch offsets are bytes, IndexMatch offsets are characters","tags":["search","unicode"],"kind":"lesson","updated":"2026-12-23","verified":"2026-12-23","sources":["docs/evidence/T-0598/review.md"],"claims":[{"id":"search-offset-units","type":"tested-lesson","status":"active","evidence":["docs/evidence/T-0598/review.md"]}]}
---

BUG-162: pdfxi_text::search returns SearchMatch with byte offsets on character
boundaries; SearchIndex::find returns IndexMatch with character offsets. Adding a
fixed number to a byte offset can land inside a character, and a checked slice
then yields nothing. Slice at the match first and count context in characters.
