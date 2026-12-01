# T-0415 installed verification - five 0.1.11 fixes

- Date: 2026-12-01
- Lane: qa
- Task: T-0419 (`orchestration/tasks/T-0419.json`)
- Covers: BUG-010, BUG-011, BUG-012, BUG-013, BUG-014
- Installed build: PDFXI 0.1.11 (`%LOCALAPPDATA%\Programs\PDFXI`)
- Result: **38 PASS, 0 FAIL, 3 SKIP**, script exit code 0
- Tracker: **not flipped**. `docs/bugs/TRACKER.md` keeps BUG-010..BUG-014 at
  `fixed`; release acceptance stays with T-0415.

## Build under test

| Item | Value |
| --- | --- |
| Viewer | `%LOCALAPPDATA%\Programs\PDFXI\pdfxi-ui.exe` (0.1.11) |
| Viewer SHA-256 | `4b6ebfca32a5ef7eefbee004113cb17e75e3dd63ceb347ba6c49e37a7ad05d15` |
| CLI | `%LOCALAPPDATA%\Programs\PDFXI\pdfxi.exe` (`pdfxi 0.1.11`) |
| CLI SHA-256 | `5e5d1ab78d42714947ddef5e54e61665a6d3a74a64666989bc1b01193bec5407` |
| pdfium | `pdfium.dll`, SHA-256 `31d249b8535dd5f351ae7f4b714dc4bb1d76b6069b321a309bc99271dd65f566` |
| Desktop shortcut | `Desktop\PDFXI.lnk` -> the viewer above |

The signature and install records are in the T-0415 build evidence
(`signatures.txt`, `install.txt`, `shortcut.txt`); this file only records what
the installed UI was driven to do.

## Fixture

Copied from the author lane's T-0230 output:

```text
source:      target/lanes/author/t0230-out/annotated.pdf   95893 bytes
destination: docs/evidence/release/T-0415/fixtures/annotated.pdf   95893 bytes
SHA-256:     8544F96F3C1B19ED20618172E38C4A100C245CB0DB40380F9EF32676E9C38353
```

Contents, from the installed CLI before the run:

```text
note-1  Text  "Please review <this> & that."  by Alice  rect: 72 700 96 724
pdfxi-highlight-47  Highlight  "Key result"  by Bob  rect: 72 600 300 630
pdfxi-reply-45  Text  "Looking now."  by Carol  rect: 72 700 96 724
annotations: 3
```

The same SHA-256 is asserted at the start and the end of the script, so a save
by the viewer would fail the run.

## Command

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\installed-0.1.11-check.ps1
```

Defaults: installed viewer/CLI from `%LOCALAPPDATA%\Programs\PDFXI`, fixtures from
`docs/evidence/release/T-0415/fixtures`, output and captures to
`docs/evidence/release/T-0415`. Override with `-Exe`, `-Cli`, `-FixtureDir`,
`-OutDir`.

The script drives the viewer entirely through UI Automation
(`InvokePattern`/`Toggle`/`SelectionItem`, `Tree`, `Wait-TreePattern`) and
`PrintWindow` captures, like `scripts/ui-smoke.ps1`. It sends no keyboard events,
moves no pointer and edits no application code. `WM_CLOSE` closes the viewer.

## Console output (final run)

```text
  fixture <repo>\docs\evidence\release\T-0415\fixtures\annotated.pdf SHA-256 8544F96F3C1B19ED20618172E38C4A100C245CB0DB40380F9EF32676E9C38353
PASS fixture annotated.pdf SHA-256 matches the recorded hash
PASS fixture lists the note, highlight and reply through the CLI
  STARTED pid=52900 hwnd=12192234 responding=True title='PDFXI'
  SHOT <repo>\docs\evidence\release\T-0415\bug-011-note-preview.png 1600x1000 printwindow=True colors=278 dominant=#FF1E1E1E share=0.436
PASS captured the open document for the readable note label (bug-011-note-preview.png)
SKIP BUG-011 note select, drag and Delete: pointer_input_unavailable (covered by comments.rs widget tests hit_test_selects_the_topmost_note_at_its_rect, dragging_a_note_persists_the_new_position_after_reopen, delete_removes_only_the_selected_note, overlay_labels_stay_short_for_short_and_long_notes)
PASS command bar has a 'Request signature' button at (991,565)
PASS no command-bar button is named exactly Sign
  INVOKE 'Request signature' hits=2 idx=0 via=Invoke enabled=True
PASS Request signature opens the Sign card
PASS Sign card shows the Recipient email field label
PASS Sign card shows the Subject field label
PASS Sign card shows the Message field label
PASS Sign card explains the PKCS#12 identity
  RESIZE window 1600x1690 to fit the Sign card
  SHOT <repo>\docs\evidence\release\T-0415\bug-013-request-signature.png 1600x1690 printwindow=True colors=293 dominant=#FF1E1E1E share=0.708
PASS captured the Request signature card (bug-013-request-signature.png)
PASS Sign card has a Close button and a Sign button
PASS Sign card Close is below the Sign button, not in its row (close top=2015 >= sign bottom=1470)
  INVOKE Close (Sign card) via=Invoke
PASS Sign card closes from its Close button
PASS bug-011/013 viewer closed on WM_CLOSE
  STARTED pid=41004 hwnd=19074940 responding=True title='PDFXI'
PASS Help lists all six task topics
SKIP BUG-014 F1 opens Help: keyboard_input_unavailable (covered by ui.rs widget test f1_opens_the_help_window)
PASS Help closes from its window close button
  INVOKE 'Request signature' hits=2 idx=0 via=Invoke enabled=True
  INVOKE 'Signature request help' hits=1 idx=0 via=Invoke enabled=True
PASS the Request signature help opens the request task topic
  INVOKE Close (Sign card) via=Invoke
  INVOKE collapse Task: request a signature via=Invoke
PASS reopened Help shows all six task topics
  SHOT <repo>\docs\evidence\release\T-0415\bug-014-help-topics.png 1600x1000 printwindow=True colors=343 dominant=#FF1E1E1E share=0.648
PASS captured the Help window with its task topics (bug-014-help-topics.png)
PASS tools panel lists Place signature
  INVOKE 'Place signature' hits=1 idx=0 via=Invoke enabled=True
PASS Place signature card has a Signature placement help control
  INVOKE 'Signature placement help' hits=1 idx=0 via=Invoke enabled=True
PASS dialog Help opens the placement task text
  SHOT <repo>\docs\evidence\release\T-0415\bug-014-dialog-help.png 1600x1000 printwindow=True colors=351 dominant=#FF1E1E1E share=0.645
PASS captured Help opened from the Place signature card (bug-014-dialog-help.png)
PASS Place signature shows Place typed signature
  SHOT <repo>\docs\evidence\release\T-0415\bug-012-place-signature.png 1600x1000 printwindow=True colors=270 dominant=#FF1E1E1E share=0.536
PASS captured the Place signature card (bug-012-place-signature.png)
PASS Place signature shows Place drawn signature in Draw mode
PASS Place signature shows Place image signature in Image mode
SKIP BUG-012 hover preview and click placement: pointer_input_unavailable (covered by signature_place.rs widget tests signature_preview_rect_clamps_at_all_four_edges, typed_and_drawn_click_placement_uses_the_pointer_rect_not_the_default, typed_click_placement_can_be_hit_tested_dragged_and_reopened)
PASS bug-014/012 viewer closed on WM_CLOSE
  STARTED pid=40856 hwnd=11866200 responding=True title='PDFXI'
  SHOT <repo>\docs\evidence\release\T-0415\bug-010-before.png 1600x1000 printwindow=True colors=278 dominant=#FF1E1E1E share=0.436
PASS captured the document before Edit text (bug-010-before.png)
PASS Edit PDF card offers Edit text
  INVOKE 'Edit text' hits=1 idx=0 via=Invoke enabled=True
  status: Edit PDF: click the text to edit
PASS entering Edit text sets an instruction status, not an OCR job: 'Edit PDF: click the text to edit'
PASS no OCR job status appears after entering Edit text
  window title: 'PDFXI'
PASS the window and tab show no unsaved-change marker
  SHOT <repo>\docs\evidence\release\T-0415\bug-010-after.png 1600x1000 printwindow=True colors=287 dominant=#FF1E1E1E share=0.464
PASS captured the document after Edit text (bug-010-after.png)
PASS bug-010 viewer closed on WM_CLOSE
PASS the annotation set is unchanged: entering Edit text did not save the document
PASS the fixture bytes are unchanged after the viewer sessions
INSTALLED 0.1.11 CHECK PASSED: passes=38 failures=0 skips=3
log: <repo>\docs\evidence\release\T-0415\installed-0.1.11-check.log
EXITCODE=0
```

The full log, including the two `annotate list` dumps and the window list per
session, is `docs/evidence/release/T-0415/installed-0.1.11-check.log`.

## PASS / FAIL / SKIP by bug

| Bug | Check | Result |
| --- | --- | --- |
| BUG-013 | Command bar exposes exactly `Request signature`; no button is named `Sign` | PASS |
| BUG-013 | The card shows `Recipient email`, `Subject`, `Message`, `Close` and a `PKCS#12` explanation | PASS (5) |
| BUG-013 | `Close` sits below the card's `Sign` button (close top 2015 >= sign bottom 1470), not in its row | PASS |
| BUG-013 | `Close` closes the card | PASS |
| BUG-014 | Title-bar `Help` lists `Task: edit text`, `Task: comment on a page`, `Task: place a signature`, `Task: request a signature`, `Task: fill a form`, `Task: redact` | PASS |
| BUG-014 | The reopened Help capture shows all six topics at once | PASS |
| BUG-014 | `Place signature` -> `Signature placement help` shows the placement task text (`...ghost rectangle shows where the signature will land...`) | PASS |
| BUG-014 | `F1` opens Help | SKIP `keyboard_input_unavailable`; covered by `ui.rs` widget test `f1_opens_the_help_window` |
| BUG-011 | Capture of the open document with the readable note label beside the icon | PASS (capture) |
| BUG-011 | Note select, drag and Delete | SKIP `pointer_input_unavailable`; covered by `comments.rs` widget tests (named in the SKIP line) |
| BUG-012 | `Place signature` shows `Place typed signature`, `Place drawn signature` (Draw mode) and `Place image signature` (Image mode) | PASS (3) |
| BUG-012 | Hover preview and click placement | SKIP `pointer_input_unavailable`; covered by `signature_place.rs` widget tests (named in the SKIP line) |
| BUG-010 | Entering `Edit text` sets `Edit PDF: click the text to edit`, not an OCR job | PASS |
| BUG-010 | No `OCR page N:` status appears | PASS |
| BUG-010 | No unsaved-change marker on the window or tab | PASS |
| BUG-010 | `pdfxi annotate list` is byte-identical before and after; fixture SHA-256 unchanged | PASS |

Notes on how two assertions were made robust:

- The Sign card is about 1007 UI points tall. At this host's scale it is taller
  than the 1000 px window, so the script grows the window to 1600x1690 for the
  capture (`RESIZE window 1600x1690`). `PrintWindow` records the whole card,
  including the bottom `Close`; the UIA rects are the authority for the row
  check.
- The Help window opens with the task list just below its scroll viewport, and
  this host cannot send a wheel event. The script uses the app's own
  `Request signature help` deep link to scroll the list into view, closes and
  reopens the title-bar Help (the scroll position and the collapsible header are
  kept by egui), collapses the one expanded header through UI Automation, and
  then captures all six topics. Every step is a UI Automation invoke on a named
  control; nothing is injected at the OS level.

## Screenshots

All captures are window captures (`PrintWindow`) written next to this file:

| File | Size | Content |
| --- | --- | --- |
| `bug-011-note-preview.png` | 1600x1000 | Open `annotated.pdf`; the yellow note icon with the readable label beside it and the two highlight bars. The fixture's reply shares the note rect, so the two labels overlap; both are rendered as readable text. |
| `bug-013-request-signature.png` | 1600x1690 | The Sign / Request signature card: field labels, PKCS#12 explanation, `Signature request help`, `Tracked requests` and the bottom `Close`. |
| `bug-014-help-topics.png` | 1600x1000 | The title-bar Help window listing all six task topics and `Open user guide`. |
| `bug-014-dialog-help.png` | 1600x1000 | Help opened from `Signature placement help`, with the full placement task text. |
| `bug-012-place-signature.png` | 1600x1000 | The `Place signature` card in its default typed mode: `Type`/`Draw`/`Image` and `Place typed signature`. The card shows one mode at a time; the Draw and Image placement buttons are asserted after selecting those modes through UI Automation, and the PASS lines record them. |
| `bug-010-before.png` | 1600x1000 | The document before `Edit text` (page text, note label and highlights). |
| `bug-010-after.png` | 1600x1000 | The document after `Edit text`: same text and highlights, status `Edit PDF: click the text to edit`, no unsaved marker. |

## Limitations - what this host cannot execute

This host denies foreground activation (accepted ADR 0015), so pointer and
keyboard interaction is not executable here. The following are **not** claimed
as passing:

1. **BUG-011 pointer interactions** - selecting a note, dragging it, and
   deleting it with Delete require pointer/focus input. They remain covered by
   the `comments.rs` widget tests
   `hit_test_selects_the_topmost_note_at_its_rect`,
   `dragging_a_note_persists_the_new_position_after_reopen`,
   `delete_removes_only_the_selected_note` and
   `overlay_labels_stay_short_for_short_and_long_notes`.
2. **BUG-012 hover preview and click placement** - the ghost rectangle following
   the pointer and the click-to-place path require pointer input. They remain
   covered by the `signature_place.rs` widget tests
   `signature_preview_rect_clamps_at_all_four_edges`,
   `typed_and_drawn_click_placement_uses_the_pointer_rect_not_the_default` and
   `typed_click_placement_can_be_hit_tested_dragged_and_reopened`.
3. **F1** - opening Help with the F1 key requires keyboard input. It remains
   covered by the `ui.rs` widget test `f1_opens_the_help_window`.

These three SKIP lines are printed with their reason (`pointer_input_unavailable`
or `keyboard_input_unavailable`) and never as PASS. All installed static
checks - labels, entry points, topic list, dialog deep link, status text,
dirty marker, annotation set and file hash - pass on the installed 0.1.11 build.

## Claim note

`cargo xtask claim T-0419 --lane qa` cannot run: `orchestration/claims/T-0415.json`
starts with a UTF-8 BOM and `xtask/src/main.rs:1272` parses it with
`serde_json::from_str`, which fails with `expected value at line 1 column 1`.
T-0415 also owns `docs/evidence/release/T-0415/`, which overlaps this task's
owns list. Both are recorded in `orchestration/blockers/T-0419.md`; this task
wrote only new file names into that folder and did not modify any integrator
artifact. T-0419 was released with `cargo xtask release T-0419`.