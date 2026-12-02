# T-0415 installed verification - final run (T-0441 two-size measurement)

- Date: 2026-12-01
- Lane: qa (script measurement); release acceptance stays with T-0415
- Task: T-0441 (two-size Close/Sign measurement on the T-0440 rebuild)
- Covers: BUG-010, BUG-011, BUG-012, BUG-013, BUG-014, BUG-015, BUG-016,
  BUG-026, BUG-027 and the T-0438 footer assertion on the installed build
- Installed build: PDFXI 0.1.11, T-0440 rebuild (unchanged by this task)
- Result: **65 PASS, 0 FAIL, 4 SKIP**, script exit code 0
- Tracker: promoted in T-0442 after this run — `docs/bugs/TRACKER.md` records
  BUG-010, BUG-013..BUG-027, BUG-030, TASK-028, TASK-029 and TASK-031 as
  `verified`, and BUG-011/BUG-012 as `fixed` with the pointer SKIP scope note.

The T-0440 run reported `FAIL Sign card Close shares the Sign row (close
top=1008 < sign bottom=1060)`. T-0441 proves that line was a **measurement
artifact**, not a product defect, and replaces the measurement without weakening
either assertion. The final run above is the complete check: no FAIL remains, the
strict frame check at 1600x1000 pixels is unchanged and still has no tolerance,
and the row assertion is kept and now passes where it is meaningful.

## Two-size rationale

The two sizes answer two different questions, and both are measured on every run.

1. **1600x1000 PIXELS** - the bounded-layout proof. This host runs at 150%
   scaling, so that window is a **1067x667-point** client. The checks measured at
   this size are unchanged and stay strict: the painted card frame is inside the
   viewer *client* rect with **no tolerance** (margins 44/44 px), the body clip
   ends above the pinned footer, and all 14 controls are laid out in the card
   tree. This is the size that catches a frame or clip that spills out of the
   window, which is what BUG-026 was.
2. **1600x1000 POINTS** (2400x1500 pixels at 150%) - the row assertion. At 667
   points tall the `Sign` button opens **below the fold** (T-0438 harness: Sign
   top 609.9 pt, body clip bottom 574 pt, footer separator 582 pt, Close top
   596 pt). egui hands AccessKit the button's **layout** rect even while it is
   scrolled out of the body clip, so a UIA rect read at the small size measures
   the opening scroll position, not the card's row layout. At a true
   1600x1000-point client the card is laid out as designed and `Sign` is fully
   visible above the footer, so `Close top >= Sign bottom` is a real
   assertion there. The frame is **re-asserted** at that size before the row
   comparison, so the larger layout is held to the same no-tolerance rule and
   cannot be used to hide a frame that leaves the client.

The logical-size layout has to be a **first open**. `egui::Window` remembers
the size it was first shown at and `max_height` only caps a window that grows,
so resizing an already-open card keeps the smaller card: measured on the
installed build, the card is 690x912 px (460x608 pt) at the 1067x667 client and
still 690x912 px after resizing the viewer to 2400x1500 and reopening the card.
A fresh viewer started at 2400x1500 (the same `SetWindowPos` a resize uses)
opens the card at 690x1412 px (460x941 pt), which is the layout the T-0438
widget harness proves. The script therefore closes the card, starts the
logical-size viewer, and opens the card there for the first time; it waits for
the client to report 2400x1500 px and for the card geometry to settle across two
samples before asserting.

Installed measurements from this run:

| Size | Card frame | Client | Margins | Close top - Sign bottom |
| --- | --- | --- | --- | --- |
| 1600x1000 px (1067x667 pt) | `(645,234)-(1335,1146)` 690x912 px | `(190,190)-(1790,1190)` | 44 / 44 px | not asserted (Sign below the fold) |
| 2400x1500 px (1600x1000 pt) | `(1159,348)-(1849,1760)` 690x1412 px | `(304,304)-(2704,1804)` | 44 / 44 px | **+448 px (+298.7 pt)** |

The +298.7-point clearance agrees with the T-0438 widget harness (+292.1 pt at
1600x1000 points) within the difference between the installed theme metrics and
the harness screen.

## What T-0441 changed

Only `scripts/installed-0.1.11-check.ps1` (no product code, no assertion
removed, no tolerance added):

- `Start-CheckUi` takes `-Width`/`-Height` (default 1600x1000) so one extra
  viewer can be started at the logical size.
- New helpers: `Wait-ViewerClientSize` (polls the client to the requested pixel
  size), `Get-SignCardGeometry` (re-reads the card, Close and Sign UIA
  elements after a relayout), `Wait-SignCardGeometry` (two identical samples =
  settled layout) and `Open-SignCard` (command-bar open plus first-field
  wait).
- The row assertion moved from the 1067x667-point client to the
  1600x1000-point client, after closing the small-size card and starting the
  logical-size viewer. The frame is re-asserted there with the same
  no-tolerance rule. The logical-size capture is new
  (`bug-013-request-signature-logical.png`).
- Script SHA-256: `C7DE08E247F6892242ACC49467035B2212BC0493F5AC3DA23CD354BCC46B163D`
  (was `A6E644C24DAF75EDD234F1F0DC27CA0608E647590071225FBF77B74BFA677A63`).

## Build under test

From `docs/evidence/release/T-0415/hashes.txt` (T-0440 rebuild, unchanged):

| Item | Value |
| --- | --- |
| Viewer | `%LOCALAPPDATA%\Programs\PDFXI\pdfxi-ui.exe` (0.1.11, 13344160 bytes) |
| Viewer SHA-256 | `4cf3fadfb3b6afe5c0f05d16f5d9f192bcef9d3b7fef5294ceddf200cab22357` |
| CLI | `%LOCALAPPDATA%\Programs\PDFXI\pdfxi.exe` (`pdfxi 0.1.11`, 11217312 bytes) |
| CLI SHA-256 | `187a1a350c0c3a964dc512f255ebb263c4b5b5d81f581c003788d29070bff581` |
| pdfium | `pdfium.dll`, SHA-256 `31d249b8535dd5f351ae7f4b714dc4bb1d76b6069b321a309bc99271dd65f566` |
| Setup | `pdfxi-setup-0.1.11-windows-x86_64.exe`, SHA-256 `3303e40730ae952dbc03aeb8aeb978c4f59f8570cc790e36417c4c45d2445e45` |
| Portable | `pdfxi-portable-0.1.11-windows-x86_64.zip`, SHA-256 `aac088830e2fd6dc3aad439360912510eb39df0edd206bde06cfdb9b5ac9a06e` |
| Desktop shortcut | `Desktop\PDFXI.lnk` -> `%LOCALAPPDATA%\Programs\PDFXI\pdfxi-ui.exe` (no arguments, workdir `%LOCALAPPDATA%\Programs\PDFXI`) |

## Fixtures and their hashes

| Fixture | Bytes | SHA-256 |
| --- | --- | --- |
| `docs/evidence/release/T-0415/fixtures/annotated.pdf` | 95893 | `8544F96F3C1B19ED20618172E38C4A100C245CB0DB40380F9EF32676E9C38353` |
| `fixtures/e2e/bug010/vector-highlight.pdf` | 1002 | `325670A6FA0AC0B2018AA545E391E95CFA7EA36BBEB4D721B72EB7F01EE4F2FB` |
| `fixtures/e2e/bug010/form-xobject-text.pdf` | 876 | `869AABB2373FEFF76BE9DFA525057AC64AE97642924C4649C61E08C1FBAA7081` |

The `annotated.pdf` SHA-256 is asserted at the start and the end of the run; it
matches after all viewer sessions, so no session saved the file.

## Command

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\installed-0.1.11-check.ps1 -OutDir docs/evidence/release/T-0415
```

Run with `TEMP`/`TMP` under `target\tmp`. The script drives the viewer
through UI Automation only (`InvokePattern`/`Toggle`, `Tree`,
`Wait-TreePattern`, `PrintWindow`), moves no pointer, sends no keyboard input
and edits no application code. Its log is
`docs/evidence/release/T-0415/installed-0.1.11-check.log`.

## Full assertion table (final run)

| Result | Assertion |
| --- | --- |
| PASS | fixture annotated.pdf SHA-256 matches the recorded hash |
| PASS | fixture lists the note, highlight and reply through the CLI |
| PASS | captured the open document for the readable note label (bug-011-note-preview.png) |
| SKIP | BUG-011 note select, drag and Delete: pointer_input_unavailable (covered by comments.rs widget tests hit_test_selects_the_topmost_note_at_its_rect, dragging_a_note_persists_the_new_position_after_reopen, delete_removes_only_the_selected_note, overlay_labels_stay_short_for_short_and_long_notes) |
| PASS | command bar has a 'Request signature' button at (763,277) |
| PASS | no command-bar button is named exactly Sign |
| PASS | Request signature opens the Sign card |
| PASS | Sign card shows the Recipient email field label |
| PASS | Sign card shows the Subject field label |
| PASS | Sign card shows the Message field label |
| PASS | Sign card explains the PKCS#12 identity |
| PASS | Sign card has a Close button and a Sign button |
| PASS | Sign card window frame is inside the viewer client rect with no tolerance (card=(645,234)-(1335,1146) client=(190,190)-(1790,1190); margins top=44 px bottom=44 px) |
| PASS | Sign card top instruction and bottom Close are inside the viewer client with margin (content y=331..1123; margins top=141 px bottom=67 px) |
| PASS | Sign card body is bounded and all 14 controls are laid out in the card tree |
| SKIP | BUG-015 Sign card body scroll execution: scroll_pattern_unavailable (egui ScrollArea exposes no UIA ScrollPattern; reachability covered by widget test sign_card_scroll_reaches_every_field_and_button) |
| PASS | captured the Request signature card at 1600x1000 (no resize) (bug-013-request-signature.png) |
| PASS | Sign card window frame is inside the viewer client rect with no tolerance at logical 1600x1000 (2400x1500 px) (card=(1159,348)-(1849,1760) client=(304,304)-(2704,1804); margins top=44 px bottom=44 px) |
| PASS | Sign card Close is below the Sign button, not in its row at logical 1600x1000 (close top=1698 >= sign bottom=1250; clearance 448 px) |
| PASS | captured the Request signature card at logical 1600x1000 (2400x1500 px at 150%) (bug-013-request-signature-logical.png) |
| PASS | Sign card closes from its Close button |
| PASS | bug-011/013 viewer closed on WM_CLOSE |
| PASS | Help lists all six task topics |
| PASS | Help task topics are inside the visible window on open at 1600x1000 (six topics y=880..1179 inside help window y=595..1344 and viewer y=418..1418) |
| PASS | captured the Help window with its task topics on open (no scrolling or resizing) (bug-014-help-topics.png) |
| SKIP | BUG-014 F1 opens Help: keyboard_input_unavailable (covered by ui.rs widget test f1_opens_the_help_window) |
| PASS | Help closes from its window close button |
| PASS | the Request signature help opens the request task topic |
| PASS | tools panel lists Place signature |
| PASS | Place signature card has a Signature placement help control |
| PASS | dialog Help opens the placement task text |
| PASS | captured Help opened from the Place signature card (bug-014-dialog-help.png) |
| PASS | Place signature shows Place typed signature |
| PASS | captured the Place signature card (bug-012-place-signature.png) |
| PASS | Place signature shows Place drawn signature in Draw mode |
| PASS | Place signature shows Place image signature in Image mode |
| SKIP | BUG-012 hover preview and click placement: pointer_input_unavailable (covered by signature_place.rs widget tests signature_preview_rect_clamps_at_all_four_edges, typed_and_drawn_click_placement_uses_the_pointer_rect_not_the_default, typed_click_placement_can_be_hit_tested_dragged_and_reopened) |
| PASS | bug-014/012 viewer closed on WM_CLOSE |
| PASS | captured the document before Edit text (bug-010-before.png) |
| PASS | Edit PDF card offers Edit text |
| PASS | entering Edit text sets an instruction status, not an OCR job: 'Edit PDF: click the text to edit' |
| PASS | no OCR job status appears after entering Edit text |
| PASS | the window and tab show no unsaved-change marker |
| PASS | captured the document after Edit text (bug-010-after.png) |
| PASS | bug-010 viewer closed on WM_CLOSE |
| PASS | captured vector-highlight.pdf before Edit text (card dismissed) (bug-010-vector-highlight-before.png) |
| PASS | the vector-highlight fixture paints a visible yellow highlight before Edit text (9231 sampled pixels) |
| PASS | vector-highlight : Edit PDF card offers Edit text |
| PASS | vector-highlight : the vector-highlight page reports content OCR would replace 'This page has text or vector content that OCR would replace. Expand Recognize text and choose Make page editable (this replaces the page content).' |
| PASS | vector-highlight : no OCR job started after Edit text |
| PASS | vector-highlight : the window and tab show no unsaved-change marker |
| PASS | vector-highlight : the Edit PDF card closes from Done |
| PASS | captured vector-highlight.pdf after Edit text (card dismissed) (bug-010-vector-highlight-after.png) |
| PASS | vector-highlight : the yellow highlight is still visible after Edit text (9231 sampled pixels, before 9231) |
| PASS | vector-highlight : the fixture bytes are unchanged after entering Edit text |
| PASS | bug-010-vector viewer closed on WM_CLOSE |
| PASS | captured form-xobject-text.pdf before Edit text (card dismissed) (bug-010-form-xobject-before.png) |
| PASS | the form-xobject fixture paints a visible yellow highlight before Edit text (9199 sampled pixels) |
| PASS | form-xobject : Edit PDF card offers Edit text |
| PASS | form-xobject : the Form XObject page is a text page, so no OCR runs 'Edit PDF: click the text to edit' |
| PASS | form-xobject : no OCR job started after Edit text |
| PASS | form-xobject : the window and tab show no unsaved-change marker |
| PASS | form-xobject : the Edit PDF card closes from Done |
| PASS | captured form-xobject-text.pdf after Edit text (card dismissed) (bug-010-form-xobject-after.png) |
| PASS | form-xobject : the yellow highlight is still visible after Edit text (9199 sampled pixels, before 9199) |
| PASS | form-xobject : the fixture bytes are unchanged after entering Edit text |
| PASS | bug-010-form viewer closed on WM_CLOSE |
| PASS | the annotation set is unchanged: entering Edit text did not save the document |
| PASS | the fixture bytes are unchanged after the viewer sessions |

Totals: 65 PASS, 0 FAIL, 4 SKIP.

## Key lines (pasted)

```text
PASS Sign card window frame is inside the viewer client rect with no tolerance (card=(645,234)-(1335,1146) client=(190,190)-(1790,1190); margins top=44 px bottom=44 px)
PASS Sign card window frame is inside the viewer client rect with no tolerance at logical 1600x1000 (2400x1500 px) (card=(1159,348)-(1849,1760) client=(304,304)-(2704,1804); margins top=44 px bottom=44 px)
PASS Sign card Close is below the Sign button, not in its row at logical 1600x1000 (close top=1698 >= sign bottom=1250; clearance 448 px)
PASS vector-highlight : the vector-highlight page reports content OCR would replace 'This page has text or vector content that OCR would replace. Expand Recognize text and choose Make page editable (this replaces the page content).'
PASS vector-highlight : the yellow highlight is still visible after Edit text (9231 sampled pixels, before 9231)
PASS form-xobject : the Form XObject page is a text page, so no OCR runs 'Edit PDF: click the text to edit'
PASS form-xobject : the yellow highlight is still visible after Edit text (9199 sampled pixels, before 9199)
PASS Sign card closes from its Close button
INSTALLED 0.1.11 CHECK PASSED: passes=65 failures=0 skips=4
```

## Screenshots

| Capture | Size | Bytes | SHA-256 |
| --- | --- | --- | --- |
| `bug-010-after.png` | 1600x1000 | 143673 | `21FB18B369F6E3922DE2A144E849BBCDFDD0006911DA060987B2EBFAAF8EBF39` |
| `bug-010-before.png` | 1600x1000 | 136588 | `429DF3C638276BFDCBD827E4697B619BF2D7C4140E92A1761E03761264834E36` |
| `bug-010-form-xobject-after.png` | 1600x1000 | 122201 | `8981BCE0D72FE7ADA144E0B711002B1EE2336084C07A9C760AEC2FDD754FCEC6` |
| `bug-010-form-xobject-before.png` | 1600x1000 | 123691 | `3C3F950940EC998BB4FDFABBB40F18E6627F8E65DBA6B27B41D7500998587AD9` |
| `bug-010-vector-highlight-after.png` | 1600x1000 | 116025 | `CD9570B702347497B6816C423E5104DD64D5D0EC667B7A78D9B02A186D08AABE` |
| `bug-010-vector-highlight-before.png` | 1600x1000 | 117621 | `C1B83B039DD4DD92D0DD0CF7EB5E9B96EDDF2A4E43C98AB2F7C5B8EC149F347F` |
| `bug-011-note-preview.png` | 1600x1000 | 136588 | `429DF3C638276BFDCBD827E4697B619BF2D7C4140E92A1761E03761264834E36` |
| `bug-012-place-signature.png` | 1600x1000 | 146978 | `A948D29D6CE62A57F163A2B49505A68F2BE307A5C03BC3DDCE5899BE5E5AEBFB` |
| `bug-013-request-signature.png` | 1600x1000 | 179464 | `91615A39B5A8A82EC8CC2EE02A25A12B49C148FC6F0610754D9CEF6EEA6CD2BE` |
| `bug-013-request-signature-logical.png` | 2400x1500 | 255957 | `5E8D33791EEA462437679578D9410C9766443FB89C771DCD6C203BC1CB5C007B` |
| `bug-014-dialog-help.png` | 1600x1000 | 217304 | `A943DAB41D08E9C1E4798B3C85690CB4B1135FB39171B7B176DF292867C647A1` |
| `bug-014-help-topics.png` | 1600x1000 | 188459 | `47BA586A61B239BF7512433EDA392236B5B3AB2566BB64ED44F178A275A66FC7` |

Every capture except `bug-013-request-signature-logical.png` was taken with the
viewer at 1600x1000 pixels, not resized. The logical capture was taken in the
separate 2400x1500-pixel viewer (1600x1000 points at 150%) that measures the
Close/Sign row, before that card and viewer were closed. Both viewers were
closed with `WM_CLOSE`; no viewer process was left running, and no
`scripts/ui-stdout.txt` / `scripts/ui-stderr.txt` was left behind.

## History of this file

The T-0440 rebuild (2026-12-01 22:26) produced **62 PASS, 1 FAIL, 4 SKIP** with

```text
FAIL Sign card Close shares the Sign row (close top=1008 < sign bottom=1060)
```

That assertion was evaluated at the 1067x667-point client described above, where
`Sign` is scrolled out of the body clip and its layout rect crosses the pinned
footer. T-0441 keeps the assertion, moves it to the logical 1600x1000-point
client (frame re-asserted there, no tolerance), and the final run passes with
+448 px clearance. No product code changed for this; T-0438's footer/body fix
already satisfies the row assertion at the size the card is designed for.

## Limitations (host and scope)

- Pointer, keyboard and scroll input cannot be injected on this host (ADR 0015),
  so BUG-011 select/drag/Delete, BUG-012 hover/click placement, BUG-014 F1 and
  the BUG-015 scroll execution are reported as SKIP with the widget test that
  covers them, never as PASS.
- The 1600x1000-pixel checks are measured in physical pixels; at 150% scaling the
  client is 1067x667 points. That client is where the bounded-layout proof lives,
  not where the row layout is judged.
- The 2400x1500-pixel window is taller than this host's 1440-pixel screen, so the
  logical-size viewer is partly offscreen; `PrintWindow` still renders the full
  window and UIA still reports its rects, and the measurement is of layout, not
  of a user-visible desktop arrangement.
- The installed-check log records only what UI Automation exposes; egui reports
  layout rects for scrolled-out controls, not clipped paint rects.