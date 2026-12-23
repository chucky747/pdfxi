# BUG-175 - Extract and Split keep earlier page files

Extract and Split choose their own file names, and used to write straight over
any file with that name, even one open in another tab with unsaved edits.

Both now only create new files. A single extract takes the next free number. A
split checks the whole set first and gives every page the same number, so one
run is never mixed with an earlier one. All names are reserved before the first
page is written; if a page fails, only the files that split created are removed.
Pages are still built one at a time, so memory use does not grow with the split.

`extract_and_split_never_replace_earlier_page_files` extracts a page, edits the
copy without saving, extracts again, splits beside a partly taken set, and tries
Extract selected on an existing file and on an open tab. It checks every earlier
file and the unsaved edit. The reservation and rollback code is shared with
BUG-158 and covered by its own failure tests in `export_card::parts`.
`focused.log` records the run.

No feature row covers these viewer actions (EDIT-005 and EDIT-007 describe the
command-line tools), so the matrix is unchanged.

Stated limit: names stop at 100 copies; the card then says what to do.

## Visual review - 2026-12-23

Standard: `docs/design/DESIGN.md` sections 3-6. With `PDFXI_SPLIT_SHOTS` set, the
env-gated test draws the real viewer offscreen; Pillow crops the card, unscaled,
into [640 wide](states-640.png) and [1200 wide](states-1200.png), light above
dark. Left: a split beside an earlier page 2. Right: no free number left.

- Typography and alignment PASS: heading, buttons, result and error share one left edge.
- States and recovery PASS: the result shows the numbered name; the error says what to do.
- Wrapping and bounds PASS: the error wraps once and stays clear of the scrollbar.
- Colour and contrast PASS: dark red on light, pale red on dark, always with text.
