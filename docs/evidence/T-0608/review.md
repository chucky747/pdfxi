# Print range can be changed and Find says when it is still searching

Cards: BUG-206, BUG-208, BUG-209.

## What changed

- BUG-206: **All**, **Current** and **Pages** in the Print window are one choice, so
  every one of them can be left for every other one. The typed page list is kept while
  another choice is active.
- BUG-208: while pages are still unread, Find shows "Searching..." or, for example,
  "1 of 24, searching...". "No matches" appears only after the last page. The viewer reads
  the remaining pages without mouse or keyboard input. Pages whose text cannot be read are
  counted, for example "No matches, 2 unreadable pages". The status line follows when it
  repeats the result.
- BUG-208, narrow windows: the result and **Close** were outside a 640-wide window. Below
  900 points the search box is shorter, the options are called **Case** and **Word**, and
  Previous, Next and Close are icons. Tooltips and screen readers keep the full names.
- BUG-209: pages that arrive later are added to the search. Only the new pages are
  searched; before, all known pages were searched again after every two pages.

## Tests

`focused.log` shows the tests failing with the old behaviour put back and passing with the
fixes. The Find bar's width test also has a run with only the old bar put back.

- `every_print_range_can_be_left_for_every_other`: all six changes, by pointer and by
  keyboard, checked on the page list of the job that would be sent.
- `find_says_searching_until_every_page_was_read`: a 200-page file with the word only on
  the last page, and a word that is not in the file. The window is drawn only while the
  viewer itself asks for another frame.
- `reading_a_long_document_visits_every_page_once`: counts page visits for 200 pages: at
  most 200 without a query and 408 with one.
- `the_find_bar_fits_every_window_width`: 533 to 1,200 points; every control is in the
  window, the result is not cut, and **Match case** and **Close** work.

## Stated limits

- Nothing was sent to a printer. The test checks the job's page list.
- The unreadable-page picture and wording use an injected count; no file with such pages
  was available.
- A very long result, for example with a match limit and unreadable pages together, can
  end in "..." in a narrow window. Its tooltip has the full text.
- In a 533x267 window, below the supported size, the Pages drawer lies over the bars. That
  was so before and is BUG-223; the width test closes the drawer there.

## Visual review - 2026-12-23

[states-640.png](states-640.png) and [states-1200.png](states-1200.png): light above
dark; searching without a match yet, searching with matches, unreadable pages, and the
Print window. Standard: `docs/design/DESIGN.md` sections 3 to 6.

- Meaning PASS: no picture shows a final result while pages are unread.
- Reach PASS: the result and Close are in the window at both widths.
- Text PASS: no label is cut; Case and Word are understandable next to Find.
- Alignment PASS: the bar is one centred row; the icons are as tall as the buttons.
- Colour PASS: text, box and icons are readable in light and dark.
- Print PASS: exactly one of All, Current and Pages is marked.
