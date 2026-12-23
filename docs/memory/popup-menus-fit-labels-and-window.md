---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"popup-menus-fit-labels-and-window","title":"Popup menus take the width of their longest label and scroll inside the window","tags":["ui","egui","testing"],"kind":"lesson","updated":"2026-12-23","verified":"2026-12-23","sources":["docs/evidence/T-0613/review.md"],"claims":[{"id":"popup-menus-fit-labels-and-window","type":"tested-lesson","status":"active","evidence":["docs/evidence/T-0613/review.md"]}]}
---

In an egui popup `available_width` is most of the window, and in a combo box only the box.
Rows that fill it are far too wide or cut their labels. Use `shell_menu_body` or
`fit_menu_width` in `widgets.rs`, which measure the labels first.

A popup that may only open one way needs `align_alternatives(&[])` and a height taken from
the space on that side. Give the scrollbar its own width with `floating_allocated_width`.

Tests: load `design::apply`, or text is measured in egui's own font. At a scale above 1,
kittest's `node.rect()` is in pixels while events take points, so `click()` misses.
