---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"control-helpers-are-registered-and-share-one-path","title":"Register every control helper with the dead-control check, and give form clicks one shared path","tags":["ui","testing","forms","fonts"],"kind":"lesson","updated":"2026-12-23","verified":"2026-12-23","sources":["docs/evidence/T-0614/review.md"],"claims":[{"id":"control-helpers-are-registered-and-share-one-path","type":"tested-lesson","status":"active","evidence":["docs/evidence/T-0614/review.md"]}]}
---

`tests/ui_controls.rs` finds controls by name, so a helper it does not know hides a dead
button. `every_shared_control_helper_is_in_the_scan` fails until a new helper in
`widgets.rs` is in `CONTROL_PATTERNS` or has a reason in `NOT_A_CONTROL`. Add helpers from
other files by hand.

Form controls each set the active field themselves, so a fix in `focus_form_widget` missed
three of four. Use `activate_form_widget` for every click; it saves an open typed choice.

egui panics on a font it cannot read. Ask `ab_glyph` first; a correct table list is not proof.
