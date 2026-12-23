# BUG-155 — Verify the opened copy

Redact and Sanitize now choose unused sibling names and use exclusive
creation. Opening must return a new active tab whose bytes equal the intended
output. A failed operation clears the previous verification summary.

`cargo test --offline --locked -p pdfxi-app --features ui,pdfium --lib redact_card::`
passed six tests in its first run, including `repeated_verified_copies_preserve_dirty_tabs_and_match_disk`.
The test removes Amber and Indigo separately, sanitizes twice and checks the
original bytes, first copy on disk, unsaved title edits and newly opened bytes.
The first build attempt failed at link time while the test binary was in use;
the subsequent run after the binary was released exited 0.

`unconfirmed_copy_cannot_receive_a_verification_message` isolates three reopen
failures: a missing output, a file that opens as a new tab but holds other
bytes, and focusing a tab that was already open even though its bytes match.
`a_failure_clears_the_earlier_verification` succeeds first, then fails, for both
Redact and Sanitize, and checks that no earlier success text remains.
Both were rewritten or added after the first review. `focused.log` records all
nine tests passing.

## Visual review - 2026-12-23

Standard: `docs/design/DESIGN.md` sections 3-6. With `PDFXI_COPY_SHOTS` set, the env-gated picture test draws the real viewer offscreen on synthetic files; Pillow crops the frames, unscaled, into [640 wide](states-640.png) and [1200 wide](states-1200.png), light above dark. `visual.log` records the run.

Left to right: redacted, sanitized, occupied name. `before.png` shows the earlier longer wording.

- Typography and alignment PASS: section title, caption and result lines share one left edge.
- States and recovery PASS: success names the numbered copy; the occupied state follows a success in the same window, yet shows only the error and says to try again.
- Colour and contrast PASS: dark red on light, pale red on dark, always with text.
- Wrapping and bounds PASS: the result and error fit above the pinned buttons and clear of the scrollbar.

Folder names are replaced with a synthetic one in the pictures only.
