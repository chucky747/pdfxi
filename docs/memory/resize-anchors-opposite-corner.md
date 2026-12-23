---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"resize-anchors-opposite-corner","title":"A resize handle keeps the opposite corner; preview and edit share one function","tags":["editing","images"],"kind":"lesson","updated":"2026-12-23","verified":"2026-12-23","sources":["docs/evidence/T-0604/review.md"],"claims":[{"id":"resize-anchors-opposite-corner","type":"tested-lesson","status":"active","evidence":["docs/evidence/T-0604/review.md"]}]}
---

- Scaling an object works from its lower-left corner. A handle on any other corner
  needs a move after the scale, so the opposite corner stays (BUG-169).
- The preview and the saved edit must call one function for the new rectangle. When
  they had their own arithmetic, both were wrong in different ways.
- An image used more than once shares one object, so replacing it in place changes
  every use. The viewer refuses that case (BUG-170).
