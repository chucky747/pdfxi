---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"helpers-through-hidden-command","title":"Start helpers via hidden_command; no shell links","tags":["windows","process","mail"],"kind":"lesson","updated":"2026-12-25","verified":"2026-12-23","sources":["docs/evidence/T-0609/review.md"],"claims":[{"id":"helpers-through-hidden-command","type":"tested-lesson","status":"active","evidence":["docs/evidence/T-0609/review.md"]}]}
---

The viewer has no console of its own, so every console program it starts can flash a
window, even with its output redirected. Start background programs through
`hidden_process::hidden_command`; a source test fails on any other launch and has to be
changed on purpose for a window the user asked for.

Links go to Windows' own link handler as one argument, never through `cmd /C start`, and
only after the address is checked and every part is percent-encoded.

A helper's output is read with a limit while it is still running, not after it ends.
Status, notices and copy actions name files that were written, not the name the user
typed.
