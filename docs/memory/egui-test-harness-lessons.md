---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"egui-test-harness-lessons","title":"egui, kittest and winit testing pitfalls in pdfxi-app","tags":["migrated-memory","egui","kittest","testing","ui","app"],"kind":"tested-lesson","updated":"2026-12-21","verified":"2026-12-21","sources":["docs/evidence/ui/T-0443.md","crates/pdfxi-app/src/ui/widget_tests.rs","crates/pdfxi-app/src/shell/keyboard.rs","crates/pdfxi-app/src/shell/widgets.rs","docs/evidence/review/2026-11-23-finish.md","docs/testing/e2e.md"],"origin":"tested-lesson","review":{"basis":"tested-lesson","reference":"T-0584 D-01 typography follow-up revalidation: widgets.rs changed for the shared inline-emphasis helper (egui strong only changes colour, so strong_in selects the SemiBold family); the kittest single-frame click, Ctrl+C event, ScrollArea sizing and posted-drag claims were re-read against the current sources and are unchanged (card mxxiioii-y-5nnpxj)","reviewedAt":"2026-12-21"},"claims":[{"id":"kittest-click-single-frame","type":"tested-lesson","status":"active","evidence":["docs/evidence/ui/T-0443.md","crates/pdfxi-app/src/ui/widget_tests.rs"]},{"id":"ctrl-c-is-event-copy","type":"tested-lesson","status":"active","evidence":["crates/pdfxi-app/src/shell/keyboard.rs","docs/evidence/review/2026-11-23-finish.md"]},{"id":"scrollarea-sizing","type":"tested-lesson","status":"active","evidence":["crates/pdfxi-app/src/shell/widgets.rs"]},{"id":"posted-drag-frames","type":"tested-lesson","status":"active","evidence":["docs/evidence/release/T-0394.md"]},{"id":"journey-name-accesskit-label","type":"tested-lesson","status":"active","evidence":["docs/testing/e2e.md"]}]}
---

Recurring pitfalls found by red/green fixes in `crates/pdfxi-app`:

- **kittest `.click()` presses and releases in one frame**, so code that reads
  `input.pointer.primary_pressed()` never sees the press. Drive canvas presses
  with the multi-frame `click_at` helper (`src/ui/widget_tests.rs`;
  `docs/evidence/ui/T-0443.md`).
- **Ctrl+C reaches egui as `Event::Copy`, not `Key::C`.** egui-winit maps the
  chord and drops the key, which is why text copy was dead in 0.1.2 (B1 in the
  2026-11-23 finish review). Copy handling lives in `src/shell/keyboard.rs`.
- **ScrollArea sizing.** Inside an auto-sized egui `Window` a ScrollArea only
  gets the window's previous content height, so bound the window explicitly or
  it grows a few points per frame (T-0420). Inside a popup it shrinks and hides
  items unless `min_scrolled_height` is set; hidden items still report rects,
  so print the rects before blaming placement (T-0481).
- **Posted-message drags** need button down and up in separate frames, with the
  test window under the real cursor. Otherwise winit's `WM_MOUSELEAVE` makes
  egui drop the release (0.1.8 inline-edit work, `docs/evidence/release/T-0394.md`).
- **e2e journey names** must match the AccessKit-visible label, not the
  `AppCommand` label (T-0425).
- Test layouts at several widths and in short windows, not one size, and
  compare hint text without case (T-0481).

Migrated on 2026-12-13 from the old memory store (inbox notes `T-0443-app-canvas-gate.md`,
`2026-11-23-pdfxi-finish-review-fixes-b1c8ad3a.md`, `2026-12-01-t0420-sign-help-bounds.md`,
`2026-12-03-pdfxi-t0481-design-dd6a26da.md`, `2026-11-28-pdfxi-inline-0.1.8.md`,
`2026-12-01-t0425-signing-card-journey.md`).
