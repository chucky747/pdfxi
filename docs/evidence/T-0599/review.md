# BUG-217 - Protect keeps PDFs that are open in other tabs

Protect only checked the document in front. A PDF open in another tab could be
replaced on disk while that tab still showed the old pages and unsaved edits.

Protect now refuses any destination that is open in a tab, also through a hard
link, a Windows case variant, or when the tab's file was moved away. The save
dialog suggests a free name, so replacing is never the default. A closed file is
replaced only when the user picked it and confirmed in that dialog. A file that
appears after the dialog closed was never confirmed, so it is kept.

`protect_keeps_files_open_in_other_tabs_and_unconfirmed_files` edits a document in
one tab without saving, then tries to protect another one over it by name and by
hard link, with and without the replace choice. It checks the disk bytes, the
unsaved edit, the typed password, a moved file, and a closed file before and after
the explicit choice. The earlier Protect tests still pass (`focused.log`).

Stated limit: the native Windows dialog itself was not driven. Its own overwrite
question is the explicit choice.

## Visual review - 2026-12-23

Standard: `docs/design/DESIGN.md` sections 3-6. With `PDFXI_PROTECT_SHOTS` set, the
env-gated test draws the real viewer offscreen at both widths; Pillow crops the
middle 640 points, unscaled, into [640 wide](states-640.png) and
[1200 wide](states-1200.png), light above dark. Left: the file is open in another
tab. Right: the file exists and was not confirmed.

- Error state PASS: the reason and what to do are visible in the status bar without scrolling.
- Wrapping and bounds PASS: both sentences fit on one line at 640 points.
- Colour and contrast PASS: dark red on light, pale red on dark, always with words.
- Recovery PASS: the card stays open with the password still typed, ready for another name.

The card repeats the error below its scrolled content, as it did before.
