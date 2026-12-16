# PDFXI solo review — 2026-12-16

Epic `mxqgwg1r-0-7w2qf1`. This is a source review and regression run, not
an acceptance of the installed product. No subagents or manual input.

| Card | Reproduction and expected behavior |
|---|---|
| BUG-132 | `pages rotate --pages 1-2,2` rotated three pages instead of two (`red-cli.log`, exit 101). Crop, resize and rotate now send indices to the core for deduplication. The regression checks changed page markers and reads all three slide texts back. |
| BUG-133 | Save As to the input replaced an external edit (`red-document.log`, exit 101). The original and canonical aliases must report a conflict, preserve unsaved edits and permit recovery elsewhere. |
| BUG-134 | Closing a background tab and recovering it saved the foreground revision (`red-app.log`, exit 101). Preserve the dialog's tab through dispatch, reject a different open destination, and finish only the requested close. The test compares both files for recovery and overwrite. |
| BUG-135 | README named 0.1.10, install named 0.1.9, and the feature summary counted 147 statuses over 146 rows. Count the canonical matrix and compare the 0.1.16 package names and checksums. The recorded build uses a local certificate; no new release built here. |
| BUG-136 | Full verification accepted a deferred row while milestone verification required verified or replaced. Both now follow AC-04. PLAT-002 remains deferred; a failed full check naming it is expected, not evidence of full parity. |

## Visual and source coverage

Inspected existing `docs/evidence/bugs/T-0549/save-prompt.png` and
`ocr-clean-2.png`. The close prompt included the dirty marker inside the
quoted filename; it now uses the tab display name. The OCR card showed a
result while the footer still said recognizing. The success branch writes
both statuses; one frame does not prove a persistent fault. Recheck the
transition on a live build. Traced modal keyboard priority, close requests,
the native picker dispatch, session identity, undo/redo and page operations.

`checks.log` records commands and exits. The three `red-*.log` files are
pre-fix test runs, not final checks. The installed viewer and existing
packages predate these edits. No live picker, physical printer, fresh
installation, platform certification or exhaustive feature audit is claimed.
