# T-0558 — BUG-141 Edit PDF OCR status after a document change

Date: 2026-12-16. Card `mxqq7yll-13-ap6ma1` / BUG-141.

## Cause

The installed 0.1.16 viewer was checked live (T-0557): after OCR finished on
`scan.pdf` (`6 words on page 1: searchable text added`), opening `alpha.pdf`
left the same completion line in the Edit PDF card for the new, un-recognised
document (`docs/evidence/T-0557/alpha-rotated.png`). `EditToolState::reset_document`
cleared selection, drag, error and drafts on a document change but left
`ocr_status` untouched, so a completion or failure line from the old file
described the new one.

## Fix

`crates/pdfxi-app/src/shell/edit_tool.rs`: `reset_document` now clears
`ocr_status` on a document change (the tool mode, Recognize options and any
running job handling stay as before). Added regression test
`a_document_change_clears_the_previous_ocr_status`, which opens a second
document and requires the old status to be gone while the panel and tool mode
remain active.

## Evidence

- Pre-fix red: `cargo test -p pdfxi-app --features ui,pdfium --lib a_document_change_clears_the_previous_ocr_status`
  exit 101, test failed at the status assertion (`red.log`).
- Post-fix: same test exit 0 (1 passed); `--lib ocr` exit 0 (42 passed, 1
  ignored); `cargo fmt --all --check` exit 0 (`checks.log`).
- `cargo clippy -p pdfxi-app --features ui,pdfium --all-targets -- -D warnings`
  exit 0 (`clippy.log`).

## Final rebuild and live check

- Rebuilt the final tree: `scripts/package.ps1 -OutputDir target/package-final`
  exit 0 (`package-final.log`). Portable zip sha256
  `2546cca20352466cf1b5bc3612bc2fdbf3c8a8717c35de324f40a65dc875a5bb` (matches
  sidecar); installer sha256
  `5fb44e115b1749140934a02508ced5349045d757d6d25f04c20e588696405198`.
- Installed the portable zip with `install.ps1 -TargetDir
  %LOCALAPPDATA%\Programs\PDFXI -DesktopShortcut` exit 0 (`install-final.log`);
  installed `pdfxi-ui.exe` sha256
  `df5073417c3b702c865f2bae9a06553a724585bbfb1066c9085968ac9b6b0c86` equals
  `target/integration/release/pdfxi-ui.exe`; CLI sha256
  `540067a4e051d57c8eec92562f8a56c5eae6ccd96a96a761b4e0c1383cf73e0e`; desktop
  shortcut still targets the installed viewer.
- Live with real mouse/keyboard on the installed build (same host and window):
  opened `scan.pdf`, Edit PDF → Recognize text → Add searchable text until both
  card and footer showed `6 words on page 1: searchable text added`
  (`ocr-done.png`), then Ctrl+O opened `alpha.pdf`. The new active tab shows the
  Recognize options with no old OCR result line in the card (`alpha-after-ocr.png`);
  footer shows `Opened alpha.pdf`. The stale status is gone.

Independent reviewer is unavailable under the owner's no-subagent instruction;
self-review only.
