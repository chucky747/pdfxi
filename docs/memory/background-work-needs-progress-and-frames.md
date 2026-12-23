---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"background-work-needs-progress-and-frames","title":"Background reading must ask for frames, add only new pages and never look finished early","tags":["find","egui","performance","viewer"],"kind":"lesson","updated":"2026-12-23","verified":"2026-12-23","sources":["docs/evidence/T-0608/review.md"],"claims":[{"id":"background-work-needs-progress-and-frames","type":"tested-lesson","status":"active","evidence":["docs/evidence/T-0608/review.md"]}]}
---

Text is read a few pages for each frame. Three rules follow.

- egui draws only on input, so ask for another frame while pages are left; otherwise the
  work stops when the user stops moving the mouse (BUG-208).
- A result is final only after the last page. Until then the text says that the search is
  running. Unreadable pages are named, not hidden.
- Add new pages with `FindState::append_pages`. Installing the whole set again after every
  step makes a long document quadratic (BUG-209).

A test for this must open the document after the harness was built: building it already
draws until nothing asks for a frame. Look at a narrow window too; the message was right
but outside the window at 640.
