# BUG-205 — Print only selected pages

The worker formerly recreated an inclusive range from the first and last
parsed indices. It now consumes the validated plan and presents only those
pages to the Windows dialog. The dialog starts on the full job range, without
the contradictory Current flag. Measurement and rasterization use the same
index map. Jobs above the dialog's 16-bit page limit are refused, not clamped.

`native_confirmation_cannot_restore_omitted_pages` uses the real plan and
dialog resolver with a numbered test renderer. It checks `1-3,5` and `1,5`
through both All and Pages, the current-page mapping, bounds and cancellation.
No native dialog, physical printer or customer document is used.

`focused.log` records the application test. `verify.log` records the same
test alongside the Windows backend tests in `cargo xtask verify` (exit 0).
The print plan sorts and deduplicates indices before the worker uses them;
the last position of either job maps to original page 5, not page 4 or 2.

The first review found that copies were applied twice: the plan already repeats
each page per copy, and the dialog repeats the job again. The dialog now gets
each page once, and `copies_are_left_to_the_native_dialog` checks two copies,
a partial dialog range and Current.

## Visual review — 2026-12-23

`visual.log` includes `native_job_size_rejects_overflow_before_printing`:
65,535 is accepted and 65,536 is refused. With `PDFXI_PRINT_SHOTS` set,
the test renders the actual viewer offscreen, seeding the field and the
guard's error separately on a small fixture, not submitting either job.
[640 × 760](states-640.png) and [1200 × 760](states-1200.png) are unscaled
crops with light above dark. Against `docs/design/DESIGN.md` sections 3–6:

- Typography and alignment PASS: the title is distinct and the range, copies
  and option labels share a left edge.
- States and contrast PASS: the selected Pages dot and focused range are
  legible. Dark red on light and pale red on dark both state the exact limit.
- Spacing, wrapping and recovery PASS: the entire expression and error fit;
  Print and Cancel stay below a separate rule at both widths.
