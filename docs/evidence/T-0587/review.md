# BUG-179 — Combine input preservation

The automatic `combined.pdf` output used to replace an identically named
input. Combine now uses T-0586's new-file-only writer and numbered suggestion.
The test `combine_preserves_inputs_and_existing_outputs` starts with an open
input named `combined.pdf`, a second PDF and an unrelated `combined (2).pdf`.
It tries each occupied destination, combines into a third name, reopens the
output, compares the page count to the sum, and checks the original bytes.
This change does not change Extract or Split.

## Visual review - 2026-12-23

Standard: `docs/design/DESIGN.md` sections 3-6. With `PDFXI_COMBINE_SHOTS` set, the env-gated picture test draws the real viewer offscreen on synthetic files; Pillow crops the frames, unscaled, into [640 wide](states-640.png) and [1200 wide](states-1200.png), light above dark. `visual.log` records the run.

Left to right: suggestion, an input chosen as output, an existing file chosen.

- Typography and alignment PASS: heading, caption, file rows, output and error share one left edge.
- States and recovery PASS: the suggestion reads `combined (2).pdf`; each error says what to do and Choose output sits directly above it.
- Colour and contrast PASS: dark red on light, pale red on dark; the text carries the meaning.
- Wrapping and bounds PASS: nothing is clipped and Combine stays visible when the error appears.

Stated limit: the native save dialog is not driven; the tests start from the path it returns.
