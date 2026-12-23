---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"protect-destination-guard","title":"Check every open tab before replacing a PDF","tags":["protect","files"],"kind":"lesson","updated":"2026-12-23","verified":"2026-12-23","sources":["docs/evidence/T-0599/review.md"],"claims":[{"id":"protect-destination-guard","type":"tested-lesson","status":"active","evidence":["docs/evidence/T-0599/review.md"]}]}
---

BUG-217: checking only the active document let Protect replace a PDF that another
tab still showed with unsaved edits. Any path that may replace a file must compare
it with every open tab, including hard links and files that were moved away.
Protect may replace a closed file, but only after the save dialog's own
confirmation; the other tools that make a new PDF never replace one.
