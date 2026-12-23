# BUG-202 - Sharing never erases another reviewer's comments

Share used to replace `<stem>.xfdf` with whatever the local document held. A
reviewer with no comments could erase everyone else's and see a success message.

Before replacing, the viewer now compares the comments in the file with those in
the document. It refuses when the file has comments the document lacks, or
different versions of them that this tab has not imported or shared. The panel
explains this and offers Import, or **Replace review file** for exactly the
version that was shown. This is decided from the comments themselves, so undoing
an import, closing without saving or restarting cannot turn into silent loss.

An exclusive lock file covers the check and the replacement. Windows deletes it
when the viewer finishes or is killed.

Tests in `shared_review.rs`, each with two real viewers on one folder:
`sharing_never_erases_comments_this_document_lacks` (the reported loss, import,
editing an own comment, losing one after import),
`replacing_is_explicit_and_only_for_the_version_shown` (an intervening write and a
damaged file) and `a_share_in_progress_elsewhere_blocks_this_one`.
`focused.log` records the run.

Stated limits: older PDFXI versions ignore the lock. A reply gets a new
identifier on import, so it can still be reported as missing; importing an
updated file is BUG-207. Import errors are still not shown (BUG-144).

## Visual review - 2026-12-23

Standard: `docs/design/DESIGN.md` sections 3-6. With `PDFXI_REVIEW_SHOTS` set, the
env-gated test draws the real viewer offscreen on made-up comments; Pillow crops
the Shared panel, unscaled, into [640 wide](states-640.png) and
[1200 wide](states-1200.png), light above dark. Left: share refused. Right: after
importing and sharing.

- Typography and alignment PASS: heading, file line, buttons and message share one left edge.
- Spacing and wrapping PASS, after a fix: Import was squeezed to one letter per line and pushed the rest off the panel. The buttons now stack.
- States and recovery PASS: the message says what is wrong and what to do; Replace is a danger button and disappears once resolved.
- Colour and contrast PASS: dark red on light, pale red on dark, always with text.
