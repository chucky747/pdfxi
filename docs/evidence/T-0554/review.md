# BUG-137 — text recognition completion frame, 2026-12-16

In `docs/evidence/bugs/T-0549/ocr-clean-2.png`, the Edit PDF panel reports
completion but the footer still says "Recognizing". The shell painted the
footer before the card consumed the worker result. The completed job then
stopped requesting updates. The next unrelated redraw could hide the bug.

The full frame now checks once for a result before drawing the shell. A
modal question still suspends the update. The regression uses a synthetic
scan and a ready recognition result. It reads the accessibility labels on
the very next frame, without waiting for a second redraw. Before: one
completion label instead of two (`red.log`, exit 101). See `checks.log`
for the current run. No live Windows OCR or installed viewer was used.
