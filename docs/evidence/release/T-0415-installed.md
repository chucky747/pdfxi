# T-0415 installed verification - five 0.1.11 fixes, bounded-layout re-run

- Date: 2026-12-01
- Lane: qa
- Task: T-0423 (re-runs the T-0419 installed check; T-0415 owns release acceptance)
- Covers: BUG-010, BUG-011, BUG-012, BUG-013, BUG-014, and the BUG-015/BUG-016
  bounded layouts fixed by T-0420
- Installed build: PDFXI 0.1.11, part B rebuild (includes T-0420)
- Result: **41 PASS, 0 FAIL, 4 SKIP**, script exit code 0
- Tracker: **not flipped**. `docs/bugs/TRACKER.md` keeps BUG-010..BUG-016 at
  `fixed`; release acceptance stays with T-0415.

## What changed in this re-run

1. The `RESIZE window 1600x1690 to fit the Sign card` step is gone. At
   1600x1000 the script now asserts the Sign card's bounded layout in place:
   the card's window frame is inside the viewer within the egui title-bar
   tolerance, its top instruction and bottom `Close` are inside the viewer with
   margin, and every one of the 14 body controls is laid out. `bug-013-request-signature.png`
   is captured at 1600x1000 with no resize.
2. Help is asserted on first open: all six task topics must be inside the Help
   window and the viewer. `bug-014-help-topics.png` is captured on that first
   open; the previous collapse/reopen workaround is removed.
3. All prior checks are kept: the BUG-010 before/after captures and OCR/status
   checks, the unchanged annotation set and fixture hash, the request fields and
   PKCS#12 text, the Place signature modes, the dialog-help check, and the
   pointer/keyboard SKIPs.

## Build under test

From `docs/evidence/release/T-0415/hashes.txt` (part B rebuild, 2026-12-01):

| Item | Value |
| --- | --- |
| Viewer | `%LOCALAPPDATA%\Programs\PDFXI\pdfxi-ui.exe` (0.1.11) |
| Viewer SHA-256 | `04959072cf3dab6a33edee984db8bb0be7321eeda82118ff141b8ff62bdc4d93` |
| CLI | `%LOCALAPPDATA%\Programs\PDFXI\pdfxi.exe` (`pdfxi 0.1.11`) |
| CLI SHA-256 | `c2d3e711349f60dbcef15f71f534c98f59a39b74d21e1e23368049f118d6071f` |
| pdfium | `pdfium.dll`, SHA-256 `31d249b8535dd5f351ae7f4b714dc4bb1d76b6069b321a309bc99271dd65f566` |
| Setup | `pdfxi-setup-0.1.11-windows-x86_64.exe`, SHA-256 `2784cc753391139233aa5c15de043e5dd4b20161a3c4eed9655b7f0bc37d6ffe` |
| Portable | `pdfxi-portable-0.1.11-windows-x86_64.zip`, SHA-256 `1a86eec250b2d98a17257ffd66d3c89ec15ed2db6a614e8ed3d6ed04b011a1da` |
| Desktop shortcut | `Desktop\PDFXI.lnk` -> the viewer above |

The installed viewer/CLI match the signed staging binaries in
`target\integration\release` byte for byte (`hashes.txt`).

## Fixture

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
  STARTED pid=54844 hwnd=3673596 responding=True title='PDFXI'
  SHOT <repo>\docs\evidence\release\T-0415\bug-011-note-preview.png 1600x1000 printwindow=True colors=278 dominant=#FF1E1E1E share=0.436
PASS captured the open document for the readable note label (bug-011-note-preview.png)
SKIP BUG-011 note select, drag and Delete: pointer_input_unavailable (covered by comments.rs widget tests hit_test_selects_the_topmost_note_at_its_rect, dragging_a_note_persists_the_new_position_after_reopen, delete_removes_only_the_selected_note, overlay_labels_stay_short_for_short_and_long_notes)
PASS command bar has a 'Request signature' button at (839,413)
PASS no command-bar button is named exactly Sign
  INVOKE 'Request signature' hits=2 idx=0 via=Invoke enabled=True
PASS Request signature opens the Sign card
PASS Sign card shows the Recipient email field label
PASS Sign card shows the Subject field label
PASS Sign card shows the Message field label
PASS Sign card explains the PKCS#12 identity
PASS Sign card has a Close button and a Sign button
  Sign card frame: card=(721,323)-(1411,1329) viewer=(266,326)-(1866,1326)
PASS Sign card window frame is inside the viewer within the 8 px title-bar frame tolerance (top overflow=3 px, bottom overflow=3 px)
PASS Sign card top instruction and bottom Close are inside the viewer with margin (content y=420..1306; margins top=94 px bottom=20 px)
PASS Sign card body is bounded and all 14 controls are laid out in the card tree
SKIP BUG-015 Sign card body scroll execution: scroll_pattern_unavailable (egui ScrollArea exposes no UIA ScrollPattern; reachability covered by widget test sign_card_scroll_reaches_every_field_and_button)
  SHOT <repo>\docs\evidence\release\T-0415\bug-013-request-signature.png 1600x1000 printwindow=True colors=293 dominant=#FF1E1E1E share=0.681
PASS captured the Request signature card at 1600x1000 (no resize) (bug-013-request-signature.png)
PASS Sign card Close is below the Sign button, not in its row (close top=1267 >= sign bottom=1225)
  INVOKE Close (Sign card) via=Invoke
PASS Sign card closes from its Close button
PASS bug-011/013 viewer closed on WM_CLOSE
  STARTED pid=26288 hwnd=14421546 responding=True title='PDFXI'
PASS Help lists all six task topics
PASS Help task topics are inside the visible window on open at 1600x1000 (six topics y=902..1201 inside help window y=617..1366 and viewer y=440..1440)
  SHOT <repo>\docs\evidence\release\T-0415\bug-014-help-topics.png 1600x1000 printwindow=True colors=353 dominant=#FF1E1E1E share=0.655
PASS captured the Help window with its task topics on open (no scrolling or resizing) (bug-014-help-topics.png)
SKIP BUG-014 F1 opens Help: keyboard_input_unavailable (covered by ui.rs widget test f1_opens_the_help_window)
PASS Help closes from its window close button
  INVOKE 'Request signature' hits=2 idx=0 via=Invoke enabled=True
  INVOKE 'Signature request help' hits=1 idx=0 via=Invoke enabled=True
PASS the Request signature help opens the request task topic
  INVOKE Close (Sign card) via=Invoke
PASS tools panel lists Place signature
  INVOKE 'Place signature' hits=1 idx=0 via=Invoke enabled=True
PASS Place signature card has a Signature placement help control
  INVOKE 'Signature placement help' hits=1 idx=0 via=Invoke enabled=True
PASS dialog Help opens the placement task text
  SHOT <repo>\docs\evidence\release\T-0415\bug-014-dialog-help.png 1600x1000 printwindow=True colors=347 dominant=#FF1E1E1E share=0.643
PASS captured Help opened from the Place signature card (bug-014-dialog-help.png)
PASS Place signature shows Place typed signature
  SHOT <repo>\docs\evidence\release\T-0415\bug-012-place-signature.png 1600x1000 printwindow=True colors=270 dominant=#FF1E1E1E share=0.536
PASS captured the Place signature card (bug-012-place-signature.png)
PASS Place signature shows Place drawn signature in Draw mode
PASS Place signature shows Place image signature in Image mode
SKIP BUG-012 hover preview and click placement: pointer_input_unavailable (covered by signature_place.rs widget tests signature_preview_rect_clamps_at_all_four_edges, typed_and_drawn_click_placement_uses_the_pointer_rect_not_the_default, typed_click_placement_can_be_hit_tested_dragged_and_reopened)
PASS bug-014/012 viewer closed on WM_CLOSE
  STARTED pid=42644 hwnd=12585374 responding=True title='PDFXI'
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
INSTALLED 0.1.11 CHECK PASSED: passes=41 failures=0 skips=4
log: <repo>\docs\evidence\release\T-0415\installed-0.1.11-check.log
EXITCODE=0
```

The full log, including the two `annotate list` dumps and the window list per
session, is `docs/evidence/release/T-0415/installed-0.1.11-check.log`.

## Bounded-layout assertion lines

Sign card (BUG-015, at 1600x1000, no resize):

```text
PASS Sign card window frame is inside the viewer within the 8 px title-bar frame tolerance (top overflow=3 px, bottom overflow=3 px)
PASS Sign card top instruction and bottom Close are inside the viewer with margin (content y=420..1306; margins top=94 px bottom=20 px)
PASS Sign card body is bounded and all 14 controls are laid out in the card tree
SKIP BUG-015 Sign card body scroll execution: scroll_pattern_unavailable (egui ScrollArea exposes no UIA ScrollPattern; reachability covered by widget test sign_card_scroll_reaches_every_field_and_button)
```

Help topics (BUG-016, at 1600x1000, first open, no collapse or reopen):

```text
PASS Help task topics are inside the visible window on open at 1600x1000 (six topics y=902..1201 inside help window y=617..1366 and viewer y=440..1440)
```

Measured geometry, for the record:

- The Sign UIA window element includes the egui title bar and resize frame. It
  measures 1006 px in the 1000 px client, so the frame is 3 px above and 3 px
  below the client rect; the painted content does not clip. The script allows an
  8 px title-bar tolerance for the frame and asserts the content (heading through
  the pinned `Close`) with a real margin (94 px top, 20 px bottom).
- egui's `ScrollArea` exposes no UIA `ScrollPattern` on this host
  (`scroll-capable elements=0` in a direct tree scan). The script therefore
  asserts the bounded body and that all 14 controls are laid out, and records the
  scroll *execution* as covered by the widget test
  `sign_card_scroll_reaches_every_field_and_button` rather than claiming it.

## PASS / FAIL / SKIP by bug

| Bug | Check | Result |
| --- | --- | --- |
| BUG-013 | Command bar exposes exactly `Request signature`; no button is named `Sign` | PASS |
| BUG-013 | The card shows `Recipient email`, `Subject`, `Message`, `Close` and a `PKCS#12` explanation | PASS (5) |
| BUG-015 | The card frame is inside the viewer within the title-bar tolerance; content fits with margin at 1600x1000 | PASS (3) |
| BUG-015 | The body is bounded and all 14 controls are laid out; scroll execution covered by the widget test | PASS + SKIP |
| BUG-013 | `Close` sits below the card's `Sign` button (close top 1267 >= sign bottom 1225), not in its row | PASS |
| BUG-013 | `Close` closes the card | PASS |
| BUG-016 | Title-bar `Help` lists all six task topics | PASS |
| BUG-016 | All six topics are inside the Help window and viewer on first open at 1600x1000 | PASS |
| BUG-014 | `Request signature` -> `Signature request help` shows the request task topic | PASS |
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

## Screenshots

All captures are window captures (`PrintWindow`) at **1600x1000**, written next
to this file. Every capture is new for this run (2026-12-01 18:19-18:20).

| File | Bytes | Content |
| --- | --- | --- |
| `bug-011-note-preview.png` | 136131 | Open `annotated.pdf`; the yellow note icon with the readable label beside it and the two highlight bars. |
| `bug-013-request-signature.png` | 176146 | The Sign / Request signature card at 1600x1000 with no resize: heading, identity and request fields, and the pinned `Close` row below the Sign button. |
| `bug-014-help-topics.png` | 188459 | The title-bar Help window on first open: `Getting started`, `Task topics` with all six topics, and `Keyboard shortcuts`. No scrolling or reopening. |
| `bug-014-dialog-help.png` | 216348 | Help opened from `Signature placement help`, with the full placement task text. |
| `bug-012-place-signature.png` | 141362 | The `Place signature` card in its default typed mode: `Type`/`Draw`/`Image` and `Place typed signature`. |
| `bug-010-before.png` | 136131 | The document before `Edit text` (page text, note label and highlights). |
| `bug-010-after.png` | 141891 | The document after `Edit text`: same text and highlights, status `Edit PDF: click the text to edit`, no unsaved marker. |

The previous `bug-013-request-signature.png` was 1600x1690 from the resize
workaround; it is replaced by the 1600x1000 capture above.

## Limitations - what this host cannot execute

This host denies foreground activation (accepted ADR 0015), so pointer and
keyboard interaction is not executable here. The following are **not** claimed
as passing:

1. **BUG-011 pointer interactions** - selecting a note, dragging it, and deleting
   it with Delete require pointer/focus input. They remain covered by the
   `comments.rs` widget tests `hit_test_selects_the_topmost_note_at_its_rect`,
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
4. **Sign-card body scroll execution** - egui's `ScrollArea` is not exposed as a
   UIA `ScrollPattern` here, so the scroll *execution* is not driven through UIA.
   It remains covered by `sign_card_scroll_reaches_every_field_and_button`, which
   scrolls the body until all 14 controls have been visible and asserts the
   pinned `Close` stays visible.
5. **Sign-card frame vs painted content** - the UIA window element includes the
   egui title bar/resize frame and measures 1006 px in the 1000 px client (3 px
   over at the top and bottom). The painted content - top instruction through the
   bottom `Close` - is inside with a 94 px / 20 px margin. The script asserts the
   content margin and allows an 8 px title-bar tolerance for the frame.

These SKIP lines are printed with their reason (`pointer_input_unavailable`,
`keyboard_input_unavailable`, `scroll_pattern_unavailable`) and never as PASS.
All installed static checks - labels, entry points, bounded layout, topic list,
dialog deep link, status text, dirty marker, annotation set and file hash - pass
on the installed 0.1.11 part B build.

## Claim note

`cargo xtask claim T-0423 --lane qa` was refused:
`claim conflict: T-0423 owns docs/evidence/release/T-0415/ which overlaps
docs/evidence/release/T-0415/ owned by integrator (T-0415)`. Per instruction the
refusal is recorded in `orchestration/tasks/T-0423.json` and this run proceeded,
writing only the T-0423 evidence artifacts in that folder (the log, the seven
screenshots and this file) and the T-0423 script. No integrator-owned tracked
file (`docs/bugs/TRACKER.md`, `docs/features.toml`, `orchestration/BOARD.md`, the
feature fragments) was edited and the tracker was not flipped.