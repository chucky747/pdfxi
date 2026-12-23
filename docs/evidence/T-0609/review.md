# Outputs, mail links and helpers tell the truth

Cards: BUG-157, BUG-161, BUG-173, BUG-176, BUG-204, BUG-211.

## What changed

- BUG-157: after a numbered page export the status line, the notification, the card and
  **Copy path** name `doc-page-1.png` and how many more files there are. Before, all of
  them named `doc.png`, which is never written. A one-file export is unchanged.
- BUG-161: a signature request accepts one plain address, alone or as `Ada
  <ada@example.com>`. Lists, extra mail fields and broken addresses are refused with a
  message before any program starts. The two parts of the address, the subject and the
  body are percent-encoded. Windows opens the link with its own link handler
  (`rundll32 url.dll,FileProtocolHandler`), not through `cmd`. A link longer than 2,048
  characters is refused with a message.
- BUG-173: the OCR helper's result is read up to 8 MB plus one byte and its error text up
  to 4 KB. A helper that is still writing past 8 MB is stopped at once instead of after
  the 120-second limit. A result that cannot be read is now its own error.
- BUG-176: deleting a page through the Page menu keeps the other selected pages selected
  under their new numbers. A page number that no longer exists never counts as selected.
- BUG-204: a viewer that is still open is not a crash. When only markers of running (or
  possibly running) viewers exist, the log is not used to guess.
- BUG-211: background programs start through `hidden_command`, which sets
  `CREATE_NO_WINDOW` on Windows: OCR, the running-process check and the mail link.

## Tests

`focused.log` shows the tests failing with the old behaviour put back and passing with
the fixes. `the_mail_link_is_opened_without_a_command_processor` checks the program and
its arguments without starting it. `a_hidden_child_has_no_console_window` starts a real
PowerShell child, which reports that it has no console window. It would also pass in a
test run without any console, so `background_programs_are_started_without_a_console_window`
reads the shipped sources as well and fails on any new direct launch.

## Stated limits

- No mail program was started and no mail was sent. The handler is checked up to the
  exact command line. The 2,048-character limit follows Windows' documented link length;
  it was not measured here.
- An installed viewer was not watched for a window flash. The flag, the child's own
  report and the source check stand in for it.
- Showing a file in File Explorer still starts Explorer directly; it is a window the
  user asked for.

## Visual review - 2026-12-23

[states-640.png](states-640.png) and [states-1200.png](states-1200.png): light above
dark; a finished two-page PNG export, and a refused request to two addresses.
Standard: `docs/design/DESIGN.md` sections 3 to 6.

- Meaning PASS: the card names `doc-page-1.png` and "1 more file"; the refusal says what
  to type and stands directly under **Send request**.
- Text PASS: both messages wrap inside their panel. The long folder name in the picture
  comes from the test and breaks at its hyphens.
- Reach PASS: **Copy path** and **Signature request help** stay below the text and are
  reached by scrolling.
- Colour PASS: the refusal uses the error colour and is readable in light and dark.
- Limit: the status line cuts a long path at its end, so "and 1 more file" can be out of
  sight there. The card and the notification show it.
