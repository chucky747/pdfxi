---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"redaction-proof-by-place","title":"Redaction proven by marked place; no zero width","tags":["redaction","security","testing"],"kind":"lesson","updated":"2026-12-25","verified":"2026-12-25","sources":["docs/evidence/T-0618/fixes.md"],"claims":[{"id":"redaction-proof-by-place","type":"tested-lesson","status":"active","evidence":["docs/evidence/T-0618/fixes.md"]}]}
---

BUG-225: Redact reported "clean" and removed nothing. "The words were not
found" is not proof: a selection longer than one line never matches the file
letter for letter. Ask the PDF engine for characters inside the marked area of
the saved bytes, and write no file if one is left.

A PDF may use Helvetica, Times or Courier without listing widths. Measure such
text with the real font widths; a missing width must never become zero.

A finished selection is not a drag. Only a press that began on the page may
move it, or a button on a card changes what will be redacted. Test such actions
by pressing the real button while the card lies over the page.

Revalidated on 2026-12-25 against `docs/evidence/T-0618/fixes.md` and the Windows 0.1.18 T-0619 evidence: the letter-by-letter comparison came on top of the same marked-place proof.
