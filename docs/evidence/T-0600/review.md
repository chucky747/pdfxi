# BUG-207, BUG-144, BUG-210 and BUG-186 - Shared review

## What was wrong

- BUG-207: importing an updated review file failed on the first comment the
  document already had, so only the first import ever worked. New comments were
  numbered per document, so two reviewers used the same identifiers.
- BUG-144: a failed share or import was dropped, or an old success message stayed.
- BUG-210: the whole review file was read and merged while the window waited,
  without a size limit.
- BUG-186: feature row REVIEW-006 claimed that the viewer merges a "review
  registry". It exchanges comments in an XFDF file.

## What changed

- Import merges. Comments are paired by page, author, type and identifier. New
  ones are added once, parents before replies. A comment only the other reviewer
  changed is updated. One that both changed keeps the user's text and is counted;
  **Use shared versions** takes the other text. Kinds that cannot be recreated
  are counted. New comments get a random identifier.
- Share and import run on a worker with an 8 MB and 20,000-comment limit. A
  result is applied only to the exact document state it was made from.
- Every failure is shown in the panel and the status line, without paths, and a
  later attempt clears it.
- REVIEW-006 now claims only what the viewer does. The registry functions stay a
  library feature without a caller, and the row says so. The participant list is
  REVIEW-007 (`pdfxi review status`).

## Tests

- `xfdf_sync::tests` (6): repeated merges, replies before their parent, a change
  on one side and on both, one identifier used by two reviewers, unknown kinds,
  deleted comments and the comment limit.
- `two_viewers_keep_importing_each_others_updates`: two viewers and one real
  folder, three rounds, ending in a conflict and its resolution.
- `failed_shares_and_imports_are_shown_in_the_panel`: presses the real buttons
  with a damaged file, a file that is not a review, a file over 8 MB and a write
  that cannot succeed.
- `a_running_import_is_pinned_and_does_not_block_the_frame`: an edit or a closed
  tab during an import.

`focused.log` records the runs.

## Stated limits

- The last merged version is remembered per tab, not on disk. After reopening a
  document, every comment that differs counts as changed on both sides.
- A comment deleted here returns when a file that still has it is imported.
- Two viewers in one test process stand in for two computers. No network folder
  was used.

## Visual review - 2026-12-23

[states-640.png](states-640.png) and [states-1200.png](states-1200.png): light
above dark; not shared, changed on both sides, failed, shared. Standard:
`docs/design/DESIGN.md` sections 3 to 6.

- Alignment PASS: heading, buttons, message and follow-up button share one edge.
- Hierarchy PASS: the message sits under the buttons it is about, and the one
  follow-up button is directly below it.
- Colour PASS: messages use the error colour and always say what happened in
  words; only Replace review file, which discards work, uses the danger style.
- Wrapping PASS: messages wrap inside the panel at both widths, none is cut.
- Status line PASS: it names the file, not its path. The first pictures showed a
  raw `\\?\` path and "No new review comments" beside a conflict; both were fixed.
- Themes PASS: light and dark show the same states with readable contrast.
