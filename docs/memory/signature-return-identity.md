---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"signature-return-identity","title":"Match a returned signature by sent bytes and signer, else ask","tags":["signing"],"kind":"lesson","updated":"2026-12-23","verified":"2026-12-23","sources":["docs/evidence/T-0593/review.md"],"claims":[{"id":"signature-return-identity","type":"tested-lesson","status":"active","evidence":["docs/evidence/T-0593/review.md"]}]}
---

BUG-160: paths and substrings of signer names marked unrelated requests signed.
PDF signatures are appended, so a returned copy starts with the exact bytes that
were sent. Match that prefix hash plus the whole signer address; when unclear,
leave the request pending and let the user mark it.
