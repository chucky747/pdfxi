# Dead-control check, damaged fonts, password window and typed choices

Cards: BUG-147, BUG-148, BUG-219, BUG-222.

## What changed

- BUG-147: the dead-control check now knows every shared control helper. Ten in
  `widgets.rs` were missing. A new test fails when a helper there that returns a response
  is not in the check. The helpers themselves have named exemptions, because their callers
  act on the press. The longer check found one more helper, `list_row`; both its callers act.
- BUG-148: a bundled font is first read by `ab_glyph`, the parser egui uses, and must have a
  usable unit size. A damaged font is refused and egui's own font is used. `ab_glyph` was
  already part of the build through egui; it is now also a direct dependency. The comment
  no longer says that a missing file is handled at start: it stops the build.
- BUG-219: the password window shows its scrollbar only when the question does not fit, and
  then the bar has its own space beside the controls.
- BUG-222: a click on any other form control first saves the text typed in an open choice
  list, in one undo step, and closes the list. Escape still drops the text. Text boxes, tick
  boxes, radio buttons and choice fields now share one function for this.

## Tests

[focused.log](focused.log) has the commands and output: every test fails with the old
behaviour put back and passes with the fix.

- `every_shared_control_helper_is_in_the_scan`, `scanner_flags_every_dead_shared_helper`
  (a dropped response is found, the same control with an action is accepted).
- `a_damaged_bundled_font_falls_back_in_a_complete_frame`: each of the five fonts, damaged
  in two ways, drawn in complete frames.
- `the_password_scrollbar_is_only_there_when_needed_and_covers_nothing`: 640x760, 1200x760,
  640x480 and 800x340, with and without the wrong-password text.
- `a_click_on_another_control_saves_the_typed_choice_first`: real typing, then a click on
  another choice, a text box and a tick box, each with and without Escape.

## Visual review - 2026-12-23

[states-640.png](states-640.png) and [states-1200.png](states-1200.png) (760 high, light
above dark, second column with a wrong password) and [states-short.png](states-short.png)
(340 high). Standard: `docs/design/DESIGN.md` sections 3 to 6.

- Scrollbar PASS: none at 760 high; in the short window it stands beside **Show**.
- Alignment PASS: without a bar, **Show** ends where **Open** ends.
- Text and colour PASS: all labels are whole and readable in light and dark.
- BUG-222 has no new look: the list and the fields are drawn as before.

## Stated limits

- At 640x480 the password window fits without scrolling, so a shorter window was used to
  show the bar.
- The check finds helpers in `widgets.rs` by itself. A helper in another file is found when
  it builds a known control, as `list_row` was.
- Radio buttons use the same function as tick boxes but are not in the BUG-222 test.
