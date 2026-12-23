# BUG-158 — Numbered image exports

The picker names a stem, not the page files. The viewer checks each actual
destination, then exclusively creates the entire set before writing the
rendered buffers. On a reservation or write failure it attempts to remove
only names it created. This is not crash-atomic. Single-file exports are
unchanged.

`numbered_exports_preserve_occupied_pages_and_rollback_write_failures`
uses a two-page PDF and PNG conversion, with a sentinel at page one and
then page two. A duplicate reservation tests rollback before the first write.
An injected error after writing page two tests rollback of both files.
`page_images_are_written_beside_the_chosen_path` checks successful publication.

## Visual review - 2026-12-23

Standard: `docs/design/DESIGN.md` sections 3-6. With `PDFXI_NUMBERED_SHOTS` set, the env-gated picture test draws the real viewer offscreen on synthetic files; Pillow crops the frames, unscaled, into [640 wide](states-640.png) and [1200 wide](states-1200.png), light above dark. `visual.log` records the run.

The state shown is a refused numbered export. `before.png` shows the earlier, longer message.

- Typography and alignment PASS: label, picker, button and error share one left edge.
- States and recovery PASS: the message says a page file exists and to choose a new name; Export stays enabled.
- Colour and contrast PASS: dark red on light, pale red on dark, always with text.
- Wrapping and bounds PASS: two full lines, clear of the scrollbar, inside the panel at both widths.
