# BUG-192, second round

The independent review asked for the "Actual size" row of the Zoom menu in the test. The
menu itself was right.

- `every_bar_menu_is_as_wide_as_its_labels` now checks "Actual size" too, also at 200%, and
  its width limits are close to the real widths (90, 155, 105 and 145 points instead of 120,
  190, 130 and 190).
- [round-2.log](round-2.log): the test fails when the menu is measured without "Actual size"
  and passes with the real menu.
- `docs/design/DESIGN.md` 6.12 now names the exception for menus and dialogs that scroll.
