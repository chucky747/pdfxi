---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"form-values-need-whole-selection","title":"Form values carry the whole selection, and form controls use the page display frame","tags":["forms","accessibility"],"kind":"lesson","updated":"2026-12-23","verified":"2026-12-23","sources":["docs/evidence/T-0605/review.md"],"claims":[{"id":"form-values-need-whole-selection","type":"tested-lesson","status":"active","evidence":["docs/evidence/T-0605/review.md"]}]}
---

- A choice field can hold several options. Reading only the first one loses data on
  save, reset and import. Use `set_choices`; it refuses several options for a field
  that takes one before anything is written (BUG-171).
- Place controls with `page_display_frame`, as comments do. The MediaBox is wrong on
  cropped and turned pages (BUG-181).
- Compare typed text with the field's value, never with the last frame. Enter can
  arrive on a later frame than the text (BUG-182).
- A popup opened from a panel must be in a higher layer than the panel, or the panel
  can cover it (BUG-220). Look at pictures at 640 and 1200; tests that call the
  command directly did not see it.
