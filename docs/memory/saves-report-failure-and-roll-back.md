---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"saves-report-failure-and-roll-back","title":"A setting that was not saved says so; a star or removal that was not saved does not happen","tags":["settings","library","notifications"],"kind":"lesson","updated":"2026-12-23","verified":"2026-12-23","sources":["docs/evidence/T-0611/review.md"],"claims":[{"id":"saves-report-failure-and-roll-back","type":"tested-lesson","status":"active","evidence":["docs/evidence/T-0611/review.md"]}]}
---

A caller that sets its success text after a save hides the failure. Pass the success text to
`persist_settings` or `persist_shell_preferences`; they choose the sentence.

- Settings apply now and say "until PDFXI closes" when the file could not be written.
- `Library` changes roll back and return the error.
- Notifications stay in memory with an error, merge with the file and retry. Never reload
  the file while `has_unsaved` is true.

To test a file that cannot be written on every system, make its folder a file, or put a
folder where the temporary file goes.
