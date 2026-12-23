# BUG-213, second round - Printed comments are safe for a terminal

The first round (T-0603) was sent back: author and comment type were printed as the
document has them, so a document could send control codes to the terminal.

## What changed

- Every word from the document goes through one filter: type, author, date, state and
  text. It also removes the marks that reverse the reading direction.
- The test now reads the JSON output and checks page, depth, author and text.
- When writing the `--out` file fails, the partial file is removed. Before, it blocked
  the next attempt.
- `sync-plan` (BUG-212, a remark of the same review): `Report.pdf` on one side and
  `report.pdf` on the other are `resolve` for both. They were an upload and a
  download, and following both would lose one file on Windows.
- `cli.md`: twenty list items were glued to the paragraph before them; each starts its
  own line again. `docs/CLI.md` points to the full command table.

## Tests

`focused.log` shows the filter test failing with the old behaviour and passing with
the fix. It uses escape, bell, line-break, C1 and direction marks in every field of a
comment and a reply. The `sync-plan` test runs the real program with a case-only pair.
In the old-behaviour run cargo stopped after the first failing test program, so the
`sync-plan` test did not run there.

## Stated limits

- An unreadable PDF stops `sync-plan` with a message instead of a partial plan. The
  guide says so.
- The JSON output keeps the exact text; JSON escapes control characters itself.
