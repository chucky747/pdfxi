# T-0557 — fresh package, install, desktop shortcut and real-input check

Date: 2026-12-16. Card `mxqkzqmf-5h-qcnzz6`; tasks T-0553, T-0554 and T-0556.

Ran by the agent with real mouse and keyboard through the computer-use script
(no subagents). Screen 2560x1440; PDFXI window 1920x1200 at 144 DPI, 100 %
zoom. Build: freshly built 0.1.16 from the current working tree (HEAD
`0f3519a` plus T-0553/T-0554/T-0556 edits).

## Package, install and shortcut

- `scripts/package.ps1 -OutputDir target/package-t0555` exit 0 (`package.log`).
  - portable zip `pdfxi-portable-0.1.16-windows-x86_64.zip` sha256
    `6a8fab6bede87c0d5a19c96aff5e9fb8e14a204e7c274ce49b6013709f474f1f`
    (matches its `.sha256` sidecar).
  - installer `pdfxi-setup-0.1.16-windows-x86_64.exe` sha256
    `f7e67d22f689822e1a08af10bc8e2f09b9dff7feae4819b69621a5fbbe331a56`.
- Extracted the zip and ran `install.ps1 -TargetDir
  %LOCALAPPDATA%\Programs\PDFXI -DesktopShortcut` exit 0 (`install.log`).
- Installed `pdfxi-ui.exe` sha256
  `9a768932c1a60bdf853ff5c9e5f2027122863638a300ad1a54f86689b58b52c2`
  equals `target/integration/release/pdfxi-ui.exe`; ProductVersion/FileVersion
  0.1.16. Installed `pdfxi.exe` sha256
  `540067a4e051d57c8eec92562f8a56c5eae6ccd96a96a761b4e0c1383cf73e0e`.
- Desktop shortcut `%USERPROFILE%\Desktop\PDFXI.lnk` target
  `%LOCALAPPDATA%\Programs\PDFXI\pdfxi-ui.exe`, empty arguments
  and icon location `,0`.

## Live checks (installed viewer and installed CLI)

| Check | Result | Observed |
|---|---|---|
| BUG-137 OCR completion frame | PASS | On a copy of `fixtures/e2e/scanned-two-lines.pdf`, Edit PDF → Recognize text → Add searchable text. At 0.37 s card shows `OCR page 1: Recognizing...` and footer the same (`ocr-00372.png`). At 0.85 s card shows `6 words on page 1: searchable text added` and the footer shows the exact same message (`ocr-00850.png`, `ocr-final.png`); both agree, not card-only. |
| BUG-133 Save As to the open file | PASS | Opened a copy of `microsoft-excel-2019-sample.pdf` as `alpha.pdf`, rotated view, appended `% external edit for BUG-133` to the file on disk (hash `bb335a…` → `64efc4b5f9fc5b59414bf963defac3bc135fd840a264848f16866f929c7a6651`), then Ctrl+Shift+S, same path, confirmed replace. The app showed `The file changed on disk since it was opened. Save As to keep your changes.` (`conflict-dialog.png`) and left the tab dirty; disk hash and marker were unchanged afterwards (`64efc4b5…`, len 92395). |
| BUG-134 background-tab close conflict | PASS | Opened `first.pdf` and rotated page 1 right in Organize Pages (real page edit; dirty `first.pdf *`, `b134b-first-dirty.png`), opened `second.pdf` and rotated its page 1 right twice (dirty `second.pdf *`, 180°). Appended `% external edit first BUG-134` to `first.pdf` (sha `81602a23…`). Hovered the background `first.pdf` tab and clicked its close × → `Unsaved changes` prompt said `"first.pdf" has unsaved changes.` (display name without `*`, `b134b-prompt-zoom.png`) → Save → modal `File changed on disk` naming `...\first.pdf` (`b134b-conflict.png`) → Save As... → picked `recovered.pdf`. Result: `first.pdf` still sha `81602a23…` (external edit preserved), `second.pdf` still original fixture sha `bb335a4c…` (foreground never overwritten), `recovered.pdf` created (93632 bytes, sha `73bb2a1e…`). Only `second.pdf *` tab remains, dirty (`b134b-after-recovery.png`). Reopening `recovered.pdf` shows page 1 at the first tab's single 90° rotation, not the foreground's 180° (`b134b-recovered-view.png`). |
| BUG-132 repeated page selection (installed CLI) | PASS | Installed `pdfxi.exe pages rotate|crop|resize slides.pdf --pages 1-2,2 ...` all exit 0; `/Rotate 90`, `/CropBox [ 10 20 700 560 ]`, `/MediaBox [ 0 0 400 300 ]` each appear exactly 2 times in the output (source 0), not on the third page (`cli-live.log`). |

Notes:

- The toolbar Rotate left/right buttons only rotate the view; they do not mark
  a document dirty. The BUG-134 live run therefore used Organize Pages →
  Rotate right, which commits a real page edit (the first setup attempt was
  discarded because the tab was still clean).
- A cosmetic observation from the same run (candidate follow-up): after OCR on
  one tab and opening a second file, the Edit PDF card still showed the old
  tab's `6 words on page 1: searchable text added` status while the new tab was
  active.

## Limits

This proves the installed Windows build and package on this host. macOS and
Linux host testing is tracked by T-0555; independent acceptance remains with
the reviewer gate.

Follow-up: BUG-141 was found in this live run and fixed in T-0558. The final
tree was rebuilt and reinstalled into `target/package-final`; its hashes and
live check are in `docs/evidence/T-0558/review.md`. Captured command output for
the final installed binaries and shortcut is in `final-install-hashes.txt`
(`pdfxi-ui.exe` sha256 `df507341…` equals manifest and release build;
`pdfxi.exe` sha256 `540067a4…`; shortcut target `%LOCALAPPDATA%\Programs\PDFXI\pdfxi-ui.exe`,
empty arguments, icon `,0`). The earlier pre-BUG-141 `target/package-t0555`
artifacts were removed during cleanup; its `package.log` retains the portable
zip sha256 `6a8fab6b…` and installer sha256 `f7e67d22…`. Shell observations
from the BUG-133/BUG-134 live checks (transcribed from the session output into
the evidence file after review) are in `live-observations.txt`; `install.log`
is the UTF-16 PowerShell transcript.

Known limits of this check:
- The final rebuilt binary was live-checked for BUG-141 only. The BUG-132,
  BUG-133, BUG-134 and BUG-137 live runs above used the earlier build whose
  only later source change was BUG-141 (plus toolchain/test-gate changes); their
  regression tests run on the final tree in `cargo xtask verify`.
- Real mouse and keyboard input was performed by the working agent through the
  computer-use script, not the global `human-tester` subagent, because the
  owner's no-subagent instruction was in force during the run (and subagent use
  was later limited to Reviewer/Docs/Memories/Explore). `review.md` is the
  real-input record; no separate `real-input.md` exists.
