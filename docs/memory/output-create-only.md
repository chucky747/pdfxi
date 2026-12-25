---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"output-create-only","title":"Convert suggestions do not authorize overwrites","tags":["outputs","safety"],"kind":"lesson","updated":"2026-12-25","verified":"2026-12-25","sources":["docs/evidence/T-0586/review.md"],"claims":[{"id":"output-create-only","type":"tested-lesson","status":"active","evidence":["docs/evidence/T-0586/review.md"]}]}
---

BUG-154: deriving a PDF name from an HTML source and writing it normally
could destroy a sibling. Suggest a free name, exclude open documents and
use exclusive file creation when writing. A prior existence check cannot
protect a name taken while conversion is running.

Revalidated on 2026-12-25 against `docs/evidence/T-0586/review.md`: exclusive file creation and the refusal to replace existing outputs are unchanged.
