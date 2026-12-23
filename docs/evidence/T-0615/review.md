# The operation decides the colour of its message

Card: BUG-193.

## What changed

- The status line no longer searches its text for words such as "locked" or "invalid". The
  word list is gone.
- `PdfxiApp::fail` shows why an operation failed and records that text; `report` takes a
  result; `failed_if` marks a message that is already shown as a refusal. The line is in the
  error colour only while it shows that recorded text, so the next message is neutral again.
- All failure messages were changed to these functions, and each remaining neutral message
  was read once more. That found one missed failure (the app log could not be cleared).
- Now also red: "Not shared: the review file has comments you do not have", "The star was not
  changed" and other failures the word list did not know.
- Follow-up from the BUG-222 review: when saving a typed choice fails, it is not tried again
  with an empty text.

## Tests

[focused.log](focused.log) has the commands and output.

- `only_a_failed_operation_has_the_error_colour`: a real protected PDF (question, wrong
  password, "Document unlocked"), real saves and opens with five file names such as
  `invalid.pdf`, and a file that is not a PDF. Fails with the old word list.
- `the_status_line_paints_info_muted_and_failure_danger` and
  `the_rendered_status_text_uses_the_classified_colour`: the painted colour. The first fails
  with the old word list.
- `a_refused_command_has_the_error_colour`: title, undo, redo and save on a read-only
  document, and closing without a tab. It fails when refusals are not reported.

## Visual review - 2026-12-23

[states-640.png](states-640.png) and [states-1200.png](states-1200.png): left after saving
`invalid.pdf`, right after a refused undo; light above dark. Standard: `docs/design/DESIGN.md`
sections 3 to 6 and 6.10.

- Success PASS: "Saved invalid.pdf" has the muted text colour.
- Failure PASS: the refusal has the error colour and is readable in light and dark.
- Layout PASS: one line of 24 points at the same place, nothing cut.

## Stated limits

- `shell/session.rs` is reserved by the older task T-0565, so it was not edited. Its refusals
  and the wrong password are marked by the commands that call it. Code that calls those
  functions directly, without a command, must do the same.
- Guidance such as "Open a document to search" stays neutral, as before.
- A new failure must call `fail`; nothing finds a forgotten one automatically.
