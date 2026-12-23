---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"ocr-displayed-frame","title":"Place OCR words in the displayed page frame, then map back","tags":["ocr","geometry"],"kind":"lesson","updated":"2026-12-23","verified":"2026-12-23","sources":["docs/evidence/T-0597/review.md"],"claims":[{"id":"ocr-displayed-frame","type":"tested-lesson","status":"active","evidence":["docs/evidence/T-0597/review.md"]}]}
---

BUG-166: PDFium renders the CropBox turned by /Rotate, so pixels from a render
must be scaled to that size and mapped back, never to the MediaBox. Text on a
turned page needs a turned text matrix, and any code that reads or edits it must
follow the same quarter turn.
