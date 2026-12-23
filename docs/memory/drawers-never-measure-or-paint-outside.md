---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"drawers-never-measure-or-paint-outside","title":"A drawer never takes its size from its content, and a nested panel needs the outer clip","tags":["ui","egui","testing"],"kind":"lesson","updated":"2026-12-23","verified":"2026-12-23","sources":["docs/evidence/T-0616/review.md"],"claims":[{"id":"drawers-never-measure-or-paint-outside","type":"tested-lesson","status":"active","evidence":["docs/evidence/T-0616/review.md"]}]}
---

In egui an area grows with its content and is then moved up to fit the window, so a tall
drawer covered the toolbars and took their clicks. Draw the content in a child that is not
measured, turn `constrain` off and scroll what does not fit.

`TopBottomPanel::show_inside` clips to its own rectangle only. Intersect it with the clip
around it, or it paints outside a scrolling parent. A layer test does not see this; check the
painted shapes and look at pictures.

An entrance that must run again needs the shown value as its key (`motion::animate_in`), not
an id that is seeded once.
