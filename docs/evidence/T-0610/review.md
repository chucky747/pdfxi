# The signature result stays with its page and its document

Cards: BUG-156, BUG-184.

## What changed

- BUG-156: when a signed PDF is opened, the signed page is looked up in the file: it is
  the page of the signature field whose stored byte range is the one that was checked.
  The badge, the first scroll and the signature text use that page. Before, all of them
  used page 1. When no field matches, no badge is drawn and the card still shows the
  result.
- BUG-184: every open document keeps its own result. Opening, editing or closing another
  document no longer clears it. A result is dropped when its own document changes or
  closes. The page and text of the next signature are now separate from the page and text
  of the checked one.

## Tests

`focused.log` shows both new tests failing with the old behaviour put back (always page 1,
one result for all tabs) and passing with the fix.

- `a_reopened_signature_is_shown_on_its_own_page`: signs page 2 of a two-page file with
  the test certificate, opens it, closes it, opens it again and draws the window.
- `each_tab_keeps_its_own_signature_readout`: two signed files and one unsigned file,
  every tab switch, an edit of a tab in the background and a closed tab.

## Stated limits

- The viewer checks one signature for each file, as before. With several signatures the
  badge belongs to the one that was checked.
- Undoing an edit does not check the signature again; reopening the file does.
- When several files are opened in one go, only the last one is scrolled to its signature.
  The others show the badge on the right page without the scroll.

## Visual review - 2026-12-23

[states-640.png](states-640.png) and [states-1200.png](states-1200.png): light above
dark; the signed file opened, an unsigned file in a second tab, and back to the first tab.
Standard: `docs/design/DESIGN.md` sections 3 to 6.

- Meaning PASS: page 2 is in view and carries **E-signed** with "Approved by Pat"; the
  unsigned file shows nothing; the badge is back after the return.
- Page number PASS: the page box says 2 and page 2 is marked in the Pages list.
- Text PASS: the badge text stays in its box; the long certificate name ends in "...".
- Colour PASS: the badge is readable in light and dark.
- Limit: at 640 wide and 100% the page is wider than the window, so the right end of the
  badge is reached by scrolling sideways. The badge follows the page, as the page text
  does.
