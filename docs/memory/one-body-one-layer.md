---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"one-body-one-layer","title":"A docked panel must end its drawer in the same frame, and layers need disabled controls","tags":["egui","drawer","accessibility","modal"],"kind":"lesson","updated":"2026-12-23","verified":"2026-12-23","sources":["docs/evidence/T-0595/review.md"],"claims":[{"id":"one-body-one-layer","type":"tested-lesson","status":"active","evidence":["docs/evidence/T-0595/review.md"]}]}
---

- A docked side panel and its drawer draw one shared body. Drawing both in a
  frame repeats every widget id, and egui panics in debug builds. `drawer_reveal`
  returns 0 as soon as the panel is docked (BUG-187).
- A layer that blocks the pointer does not block accessibility actions. Disable
  the controls themselves behind a question and during an exit animation
  (BUG-188).
- Test at 60 Hz steps with motion on; larger steps skip the frame that fails.
