# The viewer says when its own files were not saved

Cards: BUG-174, BUG-177, BUG-178, BUG-200, BUG-201.

## What changed

- BUG-174, BUG-200: Reduce motion, the display name and the shared folder still change when
  their file cannot be written, but the status line now says "Could not save ... until
  PDFXI closes" in the error colour. Before, the success text replaced the failure. The
  same goes for the choice of an Assistant model.
- BUG-178: a star or the removal of a recent file only counts when `library.toml` was
  written. Otherwise nothing changes and the status line gives the reason.
- BUG-177: the page you reached is stored when a document or the window closes, never while
  reading. Home then shows it, for example `p4`. Opening the file again keeps it.
- BUG-201: opening Notifications no longer drops events that are not in the file yet. They
  stay, with the reason, until PDFXI closes. The next event, opening the list and
  **Mark all read** try again. A write first reads the file and keeps what another viewer
  added, and then replaces the file in one step.

## Tests

[focused.log](focused.log) has the commands and the output: every test fails with the old
behaviour put back and passes with the fix.

- `reduced_motion_says_when_it_was_not_saved`
- `settings_changes_say_when_they_were_not_saved`: all three settings, with an unusable and
  a good path, and read back.
- `stars_and_removals_need_a_saved_library`: blocked, unblocked and read back.
- `the_reached_page_is_kept_when_a_document_or_the_window_closes`: all four ways to close.
- `an_unsaved_notification_stays_until_it_is_saved`: failed write, open twice, retry, restart.
- `two_viewers_keep_each_others_notifications`

## Visual review - 2026-12-23

[states-640.png](states-640.png) and [states-1200.png](states-1200.png): light above dark;
Home after closing on page 4, a display name that could not be saved, and an unsaved
notification. Standard: `docs/design/DESIGN.md` sections 3 to 6.

- Meaning PASS: Home shows `p4`; the status line starts with what failed and what still
  works; the event and its reason are both in the Notifications window.
- Colour PASS: both messages use the error colour and are readable in light and dark.
- Layout PASS: the reason wraps inside the window and pushes nothing out of it.
- Text: at 640 wide the end of the status line, the technical reason, is cut with "...".

## Stated limits

- When two viewers write notifications at the same moment, the later write can still win.
  Writes one after the other keep both.
- A page that could not be stored on close is not reported: it is only a hint.
- The Recent list beside the page has no page marker; only Home has one, as before.
