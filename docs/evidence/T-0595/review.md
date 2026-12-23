# BUG-187 and BUG-188 - Side drawers

Below 992 points the side panels are drawers over the page. From 992 to 1279 one
of them docks, and from 1280 both do. Two faults:

- BUG-187: when the window grew enough to dock a panel, the fading drawer and the
  docked panel were both drawn. They share one body, so every widget id appeared
  twice and debug builds panicked. A docked panel now ends its drawer in that
  frame.
- BUG-188: a drawer's controls still answered accessibility actions behind a
  question and while the drawer slid away, so a screen reader could change the
  document. The controls are now disabled in both cases.

Tests, both at normal 60 Hz frames:

- `a_panel_is_never_docked_and_a_drawer_in_the_same_frame` crosses both edges in
  both directions, with and without Reduce motion, and changes the rail without a
  resize. A click aimed at a drawer that docks in that frame is dropped.
- `accesskit_cannot_use_a_side_panel_behind_a_question_or_while_it_closes` sends
  Add page and Toggle page layout to a drawer (800) and a docked panel (1280).

`focused.log` shows each test fail with its fix taken out, then all pass. The
original panic is there: `changed layer_id during the frame`.

Stated limits: the drawer no longer fades when its panel docks; it is replaced at
once. The checks use the app's own frame code and its accessibility tree, not a
screen reader on a real window.

## Visual review - 2026-12-23

[states-640.png](states-640.png) and [states-1200.png](states-1200.png): light
above dark; the panel open, then behind the password question. Standard:
`docs/design/DESIGN.md` sections 3 to 6.

- One panel PASS: a single Pages panel at 1200 (docked) and at 640 (drawer).
- Unchanged look PASS: the open panel has the same type, spacing, edges and
  colours as before; the change is about input only.
- Disabled state PASS: behind the question the drawer is dimmed the same way as
  the docked panel, toolbar and rail around it.
- Focus of attention PASS: the question is the only full-contrast part.
- Overlap PASS: at 640 the drawer stops above the bottom bar.
- Password window FAIL, not from this change: its scrollbar covers the edge of
  Show. Recorded as BUG-219.
