---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"rail-short-window-scroll","title":"Short shell rail needs scroll and viewport test","tags":["shell","rail","layout","egui","scroll","testing","pdfxi-app"],"kind":"tested-lesson","updated":"2026-12-25","verified":"2026-12-25","sources":["crates/pdfxi-app/src/shell/rail.rs","docs/evidence/T-0570/review.md"],"origin":"tested-lesson","review":{"basis":"tested-lesson","reference":"T-0583 D-05 round 2 revalidation: rail.rs changed only the count badge paint (shared full-radius pill) and the rail gap token; the T-0570 rail scroll fix, its viewport test and the wheel/focus behaviour were re-read and are unchanged (card mxwjfrdo-1d-5sryxs)","reviewedAt":"2026-12-21"},"claims":[{"id":"rail-needs-scroll-at-short-window","type":"tested-lesson","status":"active","evidence":["crates/pdfxi-app/src/shell/rail.rs","docs/evidence/T-0570/review.md"]},{"id":"rail-scroll-test-compares-rects-to-recorded-viewport","type":"tested-lesson","status":"active","evidence":["crates/pdfxi-app/src/shell/rail.rs"]}]}
---

`PdfxiApp::rail_ui` draws the left navigation rail inside a fixed 72-point
`SidePanel` (a 56-point item column with 8-point side padding). With no
vertical `ScrollArea`, eight rail entries (Home, Files, Recent, Starred, Shared,
Pages, Comments, AI Assistant) are taller than the available content height at
short windows. The host capture at 1200x768 physical pixels and 150% scaling
(800x512 logical points) clipped the `Comments` label and hid `AI Assistant`.

- **Fix:** wrap the rail column in
  `egui::ScrollArea::vertical().id_salt("shell_rail_scroll").auto_shrink([false, true])`
  and call `response.scroll_to_me(Some(egui::Align::Center))` when a rail item
  gains keyboard focus. The scroll viewport then clips the content properly and
  wheel, drag and keyboard focus all reach the bottom entries.
- **Test pattern:** hidden AccessKit nodes still report their layout rects, so
  a visibility check without a viewport is not enough. `rail_ui` records the
  `ScrollAreaOutput::inner_rect` and `content_size` in egui temp data under
  `#[cfg(test)]`; `rail_scrolls_to_the_bottom_entries_at_short_and_minimum_heights`
  checks overflow and `viewport.contains_rect(rect)` for Comments and AI
  Assistant after wheel scrolling and after focusing AI Assistant (in a fresh
  harness, because residual smooth wheel delta cancels egui's scroll target),
  at 800x512 and the 800x400 `MIN_WINDOW` minimum, with all eight entries
  enabled.
- **Evidence:** `cargo test -p pdfxi-app --lib --features ui shell::rail::tests`
  passed 3 tests; `cargo xtask verify` exited 0. Frozen candidate
  `b26b42d-B` was recaptured on the host: `host3-viewer-narrow-top.png` and
  `host3-viewer-narrow-scrolled.png` show the scroll cue and fully readable,
  reachable Comments and AI Assistant; human-tester PASS 23/0/0. See
  `docs/evidence/T-0570/review.md`.

Revalidated on 2026-12-25 against `crates/pdfxi-app/src/shell/rail.rs`: the `ScrollArea` id, the focus scroll and the three rail tests are unchanged.
