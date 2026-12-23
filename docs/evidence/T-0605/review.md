# Fill & Sign: fields show, keep and accept the right values

Cards: BUG-167, BUG-168, BUG-171, BUG-172, BUG-181, BUG-182, BUG-183, BUG-220.

## What changed

- BUG-167: the panel counts the fields that have a control on the page in view. A
  field with several controls on that page counts once.
- BUG-168: a read-only choice is reported as disabled with its value and offers no
  edit action. Read-only checkboxes and radio buttons had the same fault.
- BUG-171: a list that takes several options keeps all of them when it is ticked,
  reset, imported, saved and reopened. The option list shows checkboxes and stays
  open. The page draws the list with the selected lines marked; a control too low
  for two lines names the options. A field that takes one option refuses several
  before anything is written. FDF import also cleared a field when the file wrote
  its one option as plain text; that is fixed.
- BUG-172: Reset uses the same rule as typing. An emptied password has no
  appearance left, so printing, export and flatten work again.
- BUG-181: controls use the same page mapping as comments, so they lie on the
  printed field when the page is cropped or turned.
- BUG-182: Enter compares the typed text with the field's value, not with the last
  frame. Escape, and a press elsewhere in the list window, do not commit it.
- BUG-183: the options scroll, and Clear stays below them. The list opens at the
  selected option. Up, Down, Home and End move; Enter or Space picks.
- BUG-220, found on the way: the Fill & Sign panel could cover the option list, cut
  off its own buttons on forms with more than a few fields, and squeeze the Import
  buttons. The list is now on top, the panel scrolls and the labels stay on one line.

## Tests

`crates/pdfxi-app/src/shell/forms/integration_tests/field_tests.rs` has one test or
more per card. They use generated PDF files, pointer and key events sent to the test
window, PDFium pictures of the saved page, and reopened files. The crop test covers
four page turns at three zoom levels. Two tests in `crates/pdfxi-forms/tests` cover
the library.

`focused.log` shows the behaviour tests failing with the old behaviour put back and
passing with the fixes, then all form tests.

## Stated limits

- The list shows the value stored for an option, as before. A form that has a
  separate display name for it still shows the stored value.
- Text typed into a control on a turned page is upright on the screen, not turned
  with the page.
- Screen reader behaviour was checked in the accessibility tree, not with a running
  screen reader.

## Visual review - 2026-12-23

[states-640.png](states-640.png) and [states-1200.png](states-1200.png): light above
dark; several options, 200 options, editable choice, cropped page, 40 fields.
Standard: `docs/design/DESIGN.md` sections 3 to 6.

- Layers PASS: the option list is above the panel at both widths. The first pictures
  showed it hidden behind the panel; that became BUG-220.
- Controls PASS: checkboxes for several options, radio marks for one, with the
  shared focus ring on the option that has focus.
- Reach PASS: Clear is visible under 200 options, and the panel ends inside the page.
- Text PASS: Import and Export labels stay on one line and the two rows line up.
- Themes PASS: marks, text and borders are readable in light and dark.
- Page PASS: on the cropped page the control outline lies on the printed text.
