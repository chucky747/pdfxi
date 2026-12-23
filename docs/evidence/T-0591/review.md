# BUG-180 - Remove protection keeps earlier copies

Remove protection used one fixed name, `<stem>-unprotected.pdf`, and wrote
over whatever was there. If that copy was already open, the viewer only
focused the old tab, so it could report success while showing old content.

It now opens a save dialog with an unused, numbered suggestion and writes
through T-0586's exclusive-creation writer. Success requires a newly opened
active tab holding exactly the bytes written. The owner-password requirement
and the erasing of typed passwords are unchanged.

`repeated_removal_preserves_the_earlier_copy_and_shows_the_new_one` covers an
open copy with unsaved edits, a closed existing file, an unwritable location,
cancelling, and a repeated removal. It checks the source, both copies on disk
and the bytes on screen. `focused.log` records all 52 Protect tests passing.

## Visual review - 2026-12-23

Standard: `docs/design/DESIGN.md` sections 3-6. With `PDFXI_REMOVAL_SHOTS` set, the env-gated picture test draws the real viewer offscreen on synthetic files; Pillow crops the frames, unscaled, into [640 wide](states-640.png) and [1200 wide](states-1200.png), light above dark. `focused.log` records the run.

Left: saved. Right: an existing name was chosen.

- Typography and alignment PASS: fields, notes, result and error share one left edge.
- States and recovery PASS: success names the numbered copy and offers Open decrypted copy; the error asks for a new name.
- Colour and contrast PASS: dark red on light, pale red on dark, always with text.
- Wrapping and bounds PASS, after a fix: the first capture had the scrollbar over the fields and the bottom frame cut off. The body now keeps a scrollbar gutter and a larger bottom inset.

Stated limit: the native save dialog is not driven; the tests start from the
path it returns. Folder names are replaced in the pictures only.
