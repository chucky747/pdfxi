# Menus fit their labels and the window

Cards: BUG-191, BUG-192, BUG-194, BUG-195, BUG-196, BUG-197, BUG-198.

## What changed

- BUG-191: **More** in the bottom bar is as wide as its longest label (138 points instead
  of 582 at 800x512) and still scrolls when the window is short.
- BUG-192: the rows of Zoom, Page layout and Split view are as wide as the longest label
  or the box, whichever is wider, so the whole label can be clicked. A label that still
  would not fit ends in "..." and keeps its full accessible name.
- BUG-194: the tab tests load the viewer's own fonts. That showed that the smallest tab
  widths were too small for the promise of 12 and 5 characters, so they grew from 188 to
  206 points (active) and from 110 to 124 points (others).
- BUG-195: the Settings test measures the popup itself. The popup did not change.
- BUG-196, BUG-198: **More toolbar actions** uses the shared menu rows (28 points high,
  8 points inset), stays in the window and scrolls to its last action. A row that gets the
  keyboard focus scrolls into view.
- BUG-197: the test counts the zoom buttons of the bottom bar only, and presses both the
  bottom and the toolbar ones. The buttons did not change.

## Tests

[focused.log](focused.log) shows every test failing with the old behaviour put back, or with
the fault a test should catch put in on purpose (BUG-195: Settings made 300 wide; BUG-197:
Zoom in removed from the bottom bar only), and passing with the fix.

- `every_bar_menu_is_as_wide_as_its_labels`: all four menus at 100% and 150%, with
  scrolling, More at 800x400 and 800x512.
- `the_overflow_menu_scrolls_to_its_last_action_in_the_smallest_window`: the last action by
  mouse and by keyboard in the full window at 533x267.
- `overflow_page_actions_are_disabled_without_a_document`
- `the_minimum_widths_keep_twelve_active_and_five_background_characters`: four scales.
- `painted_labels_stay_readable_with_twelve_and_thirty_tabs`: two scales.
- `settings_popover_stays_bounded_and_scrolls_at_the_minimum`
- `every_more_item_works_in_the_narrowest_window`
- `a_scrolled_out_tabs_close_button_cannot_be_clicked` depended on the old tab width. It now
  looks for a window width where a hidden tab ends on the screen.

## Visual review - 2026-12-23

Light left, dark right. Standard: `docs/design/DESIGN.md` sections 3 to 6, mainly 6.9.

- [more-800.png](more-800.png) PASS: the menu is as wide as "Two Page Continuous"; the
  chosen rows have the shared selection style; nothing is cut.
- [layout-1600.png](layout-1600.png) PASS: the rows reach both edges of the menu. The first
  picture showed a gap on the right when the box was wider than the labels; fixed and
  now in the test.
- [actions-533.png](actions-533.png) PASS: the menu ends at the window edge and scrolls. The
  first picture showed the scrollbar touching "Rotate counter-clockwise"; the bar now has
  its own space, also in the test.
- Text and colour PASS: 12 point labels, readable in both themes.

## Stated limits

- 533x267 is smaller than the supported window (800x400). There the tab strip shows only
  part of a tab, as it did before.
- With wider smallest tabs, the tab strip starts to scroll one or two tabs earlier.
