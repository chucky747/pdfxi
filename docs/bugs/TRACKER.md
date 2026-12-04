# PDFXI Bug Tracker

> **History only since 2026-12-03.** Live work is on the Kanban board. Follow
> `KANBAN-WORKFLOW.md`. Do not add new items here.

Last updated: Thu 2026-12-03 - BUG-050, BUG-057 and BUG-058 are `fixed` on
0.1.14 (`docs/evidence/app/T-0472.md`); the installed re-check is pending.
TASK-005 is `verified`; its real-mouse runs are recorded in T-0465.

Prior update: Wed 2026-12-02 — the final regression wave is committed. The Opus
confirmation review of the 0.1.11 install returned **REVISE**; its four shipped
findings are fixed by T-0443..T-0446, the tracking correction is T-0447, and the
remaining minors are closed by T-0448. The post-commit confirmation pass then
found the last regressions, now closed by T-0453 and T-0454. BUG-032..BUG-035 and
TASK-036/TASK-037 are `fixed`, not `verified`: the code, red/green tests and lane
evidence are in place (`docs/evidence/ui/T-0443.md`..`T-0454.md`), and the final
installed 0.1.11 re-check is pending under T-0457 after the T-0456 rebuild. The installed run is unchanged: **65 PASS / 0 FAIL / 4 SKIP**,
exit 0 (`docs/evidence/release/T-0415-installed.md`). The confirmation had found
four shipped behaviours the run does not cover and had found that the tracker
promoted pointer behaviours the run never exercised, so BUG-018..BUG-024 were
corrected to `fixed` with scope notes (TASK-036). Build under test (T-0440
rebuild, `docs/evidence/release/T-0415/hashes.txt`): viewer SHA-256
`4cf3fadfb3b6afe5c0f05d16f5d9f192bcef9d3b7fef5294ceddf200cab22357`, CLI
`187a1a350c0c3a964dc512f255ebb263c4b5b5d81f581c003788d29070bff581`, setup
`3303e40730ae952dbc03aeb8aeb978c4f59f8570cc790e36417c4c45d2445e45`, portable
`aac088830e2fd6dc3aad439360912510eb39df0edd206bde06cfdb9b5ac9a06e`, pdfium
`31d249b8535dd5f351ae7f4b714dc4bb1d76b6069b321a309bc99271dd65f566`.

Statuses after this correction: BUG-010, BUG-013..BUG-017, BUG-025, BUG-026,
BUG-027, BUG-030, TASK-028, TASK-029 and TASK-031 are `verified`. BUG-018..
BUG-024 are `fixed`, not `verified`, with the scope note below: the installed run
passed their static, label and readability checks, but no pointer interaction
(select, drag, hover placement, `Delete`) is exercised on this host
(`pointer_input_unavailable`; the run's only pointer SKIP rows are BUG-011 and
BUG-012), and their coverage is the named deterministic widget tests — this is
not an installed pointer pass. BUG-022 is narrower still: it only
locks files signed by the new build, so a `pdfxi-signature-N` note written by an
older build stays movable. BUG-011 and BUG-012 keep the same `fixed` scope note.
BUG-032..BUG-035 are `fixed` with evidence in `docs/evidence/ui/T-0443.md`..
`T-0446.md`; TASK-036 is `fixed` by the T-0447 tracker correction and TASK-037 by
T-0446/T-0448. The T-0453/T-0454 regression wave then tightened them: T-0453
removed the unnamed canvas control and routed text selection and redaction through
the shared CropBox/rotation frame, and T-0454 fixed the reply-row routing, the
rotation-correct drag preview, unique note names after reopen and the Request
signature refocus. All six keep the installed re-check pending under T-0457.
TASK-005 is `verified`: the real-mouse runs are recorded in T-0465; the 0.1.10
entries BUG-001..BUG-016 are unchanged.

The four SKIPs are the host's pointer and keyboard limits, each carried by a
named widget test: BUG-011 note select/drag/Delete, BUG-015 card body scroll,
BUG-012 hover preview/click placement, and BUG-014 `F1`.

Two findings were recorded after that run and are closed here:

- **BUG-030** (P1, verified, fix T-0438): on the first installed 0.1.11 the
  pinned Sign-card `Close` footer overlapped the scroll-body `Sign` button by
  3 px at 150% scaling (`close top=1110 < sign bottom=1185`, BUG-026-style
  frame checks still passing). Fixed by measuring the footer from the style,
  ending the body clip above it and adding a 12 pt bottom inset. Evidence:
  `docs/evidence/ui/T-0438.md`; the installed PASS line
  `Close is below the Sign button ... clearance 448 px` in
  `docs/evidence/release/T-0415-installed.md`.
- **TASK-031** (P2, verified, fix T-0441): the installed check's Close/Sign row
  assertion measured a scrolled-out button at the host's 1067x667-point client
  (egui reports the layout rect of a clipped button to UI Automation) and now
  measures at logical 1600x1000 after a first open at that size, because
  `egui::Window` remembers its first-open size. Evidence:
  `orchestration/tasks/T-0441.json`, `docs/evidence/release/T-0415-installed.md`.

Prior update (Tue 2026-12-01) — the Opus 5.5 review of the installed 0.1.11
build returned REVISE with 24 findings, recorded before work started as
BUG-017..BUG-027, TASK-028 and TASK-029 under T-0430..T-0437. Two were
blockers (BUG-017 the top-bar `Request signature` control dispatched
`AppCommand::Sign`; BUG-018 canvas input ignored egui layer occlusion) and the
rest were major: reply threading, annotation keying and click-vs-drag
(BUG-019..BUG-023), the rotation/MediaBox mapping (BUG-024), the inline-image
OCR gate (BUG-025), the 150% card-fit check (BUG-026), the installed BUG-010
fixture (BUG-027), stale tracker/features state (TASK-028) and the remaining
minor corrections (TASK-029).

Prior update (Tue 2026-12-01) — the two 0.1.11 layout defects are `fixed`. BUG-015
(the Request signature card was about 1007 UI points tall and clipped the
1600x1000 window) and BUG-016 (the Help task topics opened below the visible
area) are fixed by T-0420: the card body scrolls with a pinned Close row and the
Help topics open first with Privacy collapsed, both asserted by kittest layout
tests. Evidence: `docs/evidence/ui/T-0420.md`. The installed re-check on the
rebuilt 0.1.11 binary has since passed (T-0415/T-0441, above), so BUG-015 and
BUG-016 are `verified`. BUG-010..BUG-014 are `verified` as well, except the
pointer-interaction halves of BUG-011/BUG-012, which stay `fixed` with the
scope note above.
Prior update: Mon 2026-11-30 (TASK-008 and T-0406/T-0407 closed; TASK-005
blocked under accepted ADR 0015). Clean 0.1.10 release checkpoint at `10463d2`:
`cargo xtask ci` `status: PASS` and clean `cargo xtask goal-verify --all`
`GOAL VERIFIED`, with the clipboard smoke group 33 PASS / 0 FAIL / 0 SKIP;
TASK-005 blocked pending an interactive pointer-capable host; three green smoke
runs `e2e-smoke-20261129-215332`, `e2e-smoke-20261129-220323`,
`e2e-smoke-20261129-220450`; all 15 capabilities mapped. The post-`df55e31`
`goal-verify --all` gate is recorded in TASK-008 below. BUG-010 to BUG-014
recorded from the 2026-11-30 user report and now in progress under
T-0410..T-0414. BUG-014 reworded to
extend the shipped Help window and guide (title-bar Help exists; no `F1`, no
per-dialog Help control, no task topics) and BUG-012 noted as having no report
screenshot.
Last IDs used here: BUG-078 and TASK-079. New IDs go on the Kanban board.

This file was the durable record of user-reported defects until 2026-12-03. It
is no longer needed for acceptance.

## Old rules (history only, do not follow)

- Every new bug is recorded here before work starts, using the next `BUG-NNN`
  ID. Do not keep defects only in chat, a plan file, or a commit message.
- Non-defect work that comes out of a report (for example a test framework)
  uses `TASK-NNN` and the same fields.
- Every new user request is recorded here before work starts, using the next
  `BUG-NNN` or `TASK-NNN`. This includes design/UX changes, skill/tooling
  requests and follow-up constraints; do not keep them only in chat.
- Status values: `pending`, `in_progress`, `blocked`, `fixed`, `verified`,
  `duplicate`, `wontfix`.
- `verified` means the fix was exercised on the installed build, the automated
  tests pass, and the evidence is linked here. `fixed` means the change landed
  but installed-build verification is still outstanding.
- Update this file in the same change that fixes the issue. A stale entry is a
  failed acceptance.
- Keep reproduction steps and acceptance criteria concrete enough that another
  agent can verify the result without reading the original chat.

## Open items

| ID | Pri | Status | Area | Summary |
|---|---|---|---|---|
| BUG-064 | P2 | pending | app/ui | Every text box: Too thin, nearly the same gray as its card, no visible edge |
| BUG-065 | P2 | pending | app/ui | Password prompt: Thin, unlabelled box that stops short of the card edge |
| BUG-066 | P2 | pending | app/ui | Protect PDF: The owner password hint is cut off |
| BUG-067 | P2 | pending | app/ui | Sign / Request signature: Boxes have four different widths |
| BUG-068 | P2 | pending | app/ui | Find bar: Buttons run into the bar's bottom edge; text, checkboxes and buttons sit at different heights |
| BUG-069 | P2 | pending | app/ui | Bottom bar: "Single pane" is cut off at 1600 wide |
| BUG-070 | P2 | pending | app/ui | Form fields on the page: The old value shows behind the typed value as ghost text |
| BUG-071 | P2 | pending | app/ui | Fill & Sign and other cards: Fill & Sign covers the side rail and bottom bar |
| BUG-072 | P2 | pending | app/ui | Buttons and checkboxes: No main button stands out |
| BUG-073 | P3 | pending | app/ui | Export panel: The drop-down reaches the window edge |
| BUG-074 | P3 | pending | app/ui | Toolbar and icons: Labels vanish at 1920 wide although there is room |
| BUG-075 | P3 | pending | app/ui | Home: Each recent file shows its date twice |
| BUG-076 | P3 | pending | app/ui | Side panel and title bar: The page name is red like an error, with a blue selection |
| BUG-077 | P2 | pending | app/ui | Error banner: Raw code and full paths fill the banner (owner's screenshot) |
| BUG-078 | P3 | pending | qa / tooling | Test tooling: e2e from a build folder without pdfium.dll fails on screen, late |
| TASK-079 | P2 | pending | app / cli | App log viewer, read-only MCP access, and Diagnose with AI |
| BUG-063 | P3 | pending | qa / tooling | The UI smoke test loses a copied picture or file from the clipboard |
| BUG-061 | P3 | pending | app/ui | Switching tabs closes open boxes and loses what was typed in them |

## Recently fixed

| ID | Pri | Status | Area | Summary |
|---|---|---|---|---|
| BUG-062 | P3 | fixed | qa / tooling | The UI smoke test crashes at cleanup when the clipboard holds no text |
| TASK-048 | P1 | verified | qa / tooling | Computer-use skill and human-tester agent; all human checks go through it |
| BUG-060 | P2 | verified | qa / tooling | The screen-reader check can test and close the wrong PDFXI window |
| BUG-059 | P3 | verified | app/ui, signatures | The Place signature card stays open after its file is closed (fix T-0477; checked by hand on 0.1.15, T-0479) |
| BUG-058 | P3 | verified | app/ui, signatures | An image signature is stretched to fill the signature box (fix T-0472; passed by hand on 0.1.14, T-0474) |
| BUG-057 | P3 | verified | app/ui, title bar | With 12 or more tabs no tab name is readable, even the active one (fix T-0472; passed by hand on 0.1.14, T-0474) |
| BUG-050 | P3 | fixed | app / build | The ui-only build (no pdfium) has 22 lint errors and 10 failing tests (fix T-0472; installed re-check pending) |
| TASK-005 | P1 | verified | qa / app | Human-like e2e framework: Round B evidence retained; ADR 0016 supersedes ADR 0015 and the real-mouse runs recorded in T-0465 |
| BUG-045 | P3 | verified | app/ui, comments | Add comment box does not take the keyboard (reopened by T-0467; fix T-0469; installed re-check pending) |
| BUG-051 | P2 | verified | app/ui, title bar | The close button on a background tab cannot be clicked (fix T-0469; installed re-check pending) |
| BUG-052 | P1 | verified | app/ui, comments | A note just added with Add comment cannot be dragged by its icon (fix T-0469; cause was an open-but-undrawn comment window; installed re-check pending) |
| BUG-053 | P3 | verified | app/ui, signatures | Place button can put the signature out of view (fix T-0469; installed re-check pending) |
| BUG-054 | P3 | verified | app/ui, find | Editing with Find open jumps to the first result (fix T-0469; installed re-check pending) |
| BUG-055 | P3 | verified | app/ui | Selected-characters status stays after switching files (fix T-0469; installed re-check pending) |
| BUG-056 | P3 | verified | app/ui, comments | Note labels overlap each other on rotated pages (fix T-0469; installed re-check pending) |
| BUG-039 | P1 | verified | app/ui, comments | A comment window left open follows you into the next file you open (fix T-0462; installed re-check pending) |
| BUG-040 | P1 | verified | app/ui, signatures | Ticking Resolved on a signature changes the signed file (fix T-0462; installed re-check pending) |
| BUG-041 | P2 | verified | app/ui, signatures | Image signature refuses a PNG with transparency (fix T-0463; installed re-check pending) |
| BUG-042 | P2 | verified | app/ui, signatures | Typed signature is sideways on a rotated page (fix T-0463; installed re-check pending) |
| BUG-043 | P2 | verified | app/ui, find | Search highlight stays after Find is closed and shows in other files (fix T-0462; installed re-check pending) |
| BUG-044 | P3 | verified | app/ui, signatures | Signature preview text is almost invisible (fix T-0463; installed re-check pending) |
| BUG-046 | P3 | verified | app/ui, signatures | Signed block looks broken (fix T-0462; installed re-check pending) |
| BUG-047 | P3 | verified | app/ui, title bar | Many open tabs run over the window buttons (fix T-0464; installed re-check pending) |
| BUG-049 | P3 | fixed | app / build | The app does not compile with the ui feature but without pdfium (fix T-0462; installed re-check pending) |
| TASK-038 | P1 | verified | qa / release | Run the pointer and keyboard checklist on the installed 0.1.11 with real input; the owner accepts the agent run as the human check |
| BUG-032 | P0 | verified | app/ui, canvas input | Canvas input is not gated to the visible canvas: presses over the bottom bar, command bar and thumbnails land on a hidden page (fix T-0443; T-0453 removed the gate's unnamed canvas node; installed re-check pending T-0457) |
| BUG-033 | P1 | verified | app/ui, comments | Comments panel and thread popup still act by `/NM`, so missing or duplicate names delete or edit the wrong thread (fix T-0444; T-0454 scopes reply-row actions to the reply; installed re-check pending T-0457) |
| BUG-034 | P1 | verified | app/ui, page mapping | Mapping uses the MediaBox origin while the canvas page size is PDFium's CropBox, and the drag preview uses the raw delta (fix T-0445; T-0453 text-selection frame and T-0454 preview/unique names; installed re-check pending T-0457) |
| BUG-035 | P1 | verified | app/ui, signature request | `Request signature` opens with the request form below the fold and no visible scrollbar (fix T-0446; T-0454 refocuses an already-open card; installed re-check pending T-0457) |
| TASK-036 | P1 | fixed | process, tracker | BUG-017..027 were promoted to `verified` before reviewer sign-off, and pointer behaviours were verified inconsistently (T-0447 correction; reviewer verdict pending) |
| TASK-037 | P1 | fixed | app/ui, review corrections | Confirmation minors 6-14: drag preview under tolerance, Continuous-view Delete, null `/Annots`, labels over body text, Form-XObject wording, post-decode size limit, old signature notes unlocked, reply press blocking selection, stale SKIP test names (T-0446/T-0448; T-0454 reply routing; installed re-check pending T-0457) |
| TASK-008 | P1 | verified | qa / release | Release CI gate green on the clean 0.1.10 tree; TASK-005 pointer criteria deferred under accepted ADR 0015 |
| BUG-001 | P1 | verified | app/ui, Home/Recent | Recent documents render as oversized vertical tile boxes |
| BUG-003 | P1 | verified | app/ui, Edit PDF | `Edit text` requires a separate `Recognize text` step |
| BUG-004 | P1 | verified | app/ui, Edit PDF | Scanned page selects as one whole-page image; no line selection |
| BUG-006 | P2 | verified | app/ui, top toolbar | No zoom in/out buttons near Find |
| BUG-009 | P1 | verified | app/ui, top command bar | Top toolbar overlaps and clips at 1600x1000 on a 1.5x DPI display |
| TASK-006 | P1 | verified | app/ui, Home/Recent | Apply taste-skill design to Recent list; remove boxed card containers |
| BUG-007 | P1 | verified | app/ui, canvas zoom | Ctrl+mouse wheel did not zoom the on-screen document |
| BUG-008 | P1 | verified | app/ui, Edit PDF text | Added text wrapped at the old block width and the box could not be widened |
| TASK-002 | P1 | verified | skills / security | Security-audit then install the `taste-skill` skills |
| TASK-007 | P1 | verified | tooling/skills | Ensure main agent and subagents can access project/global skills |
| BUG-010 | P1 | verified | app/ui, Edit PDF text | Entering `Edit text` changes fonts and removes existing text highlights |
| BUG-011 | P1 | verified | app/ui, comments | Comment tool has no insertion cue, unreadable box, no move, no select/delete — installed static/overlay checks PASS, pointer interactions SKIP (scope note below) |
| BUG-012 | P2 | verified | app/ui, signatures | `Place signature` has no insertion cue and the placed signature cannot be moved — installed static checks PASS, hover/click placement SKIP (scope note below) |
| BUG-013 | P2 | verified | app/ui, signature request | Top-bar `Sign` duplicates and mislabels Tools `Request signature`; dialog Close placement and cryptic fields |
| BUG-014 | P2 | verified | app/ui, help | Help window exists but has no `F1`, no per-dialog Help control and no task topics |
| BUG-015 | P1 | verified | app/ui, signature request | `Request signature` card is about 1007 UI points tall and clips the window at 1600x1000 |
| BUG-016 | P1 | verified | app/ui, help | Help task topics open below the visible area at 1600x1000 |
| BUG-017 | P0 | verified | app/ui, signing | Top-bar `Request signature` dispatches `AppCommand::Sign`, so a click can certificate-sign instead of requesting a signature |
| BUG-018 | P0 | verified | app/ui, canvas input | Canvas raw pointer handling ignores egui layer occlusion, so clicks inside open cards place and drag page content — installed static PASS, pointer interactions SKIP (scope note below) |
| BUG-019 | P1 | verified | app/ui, comments | Replies are independent notes: labels overlap, and hit-test, drag and Delete act on the reply instead of the thread — installed static PASS, pointer interactions SKIP (scope note below) |
| BUG-020 | P1 | verified | app/ui, annotations | Annotations are keyed by `/NM`, so missing or duplicate names select, move and delete the wrong annotations — installed static PASS, pointer interactions SKIP (scope note below) |
| BUG-021 | P1 | verified | app/ui, annotations | A click on a note writes a move revision because the drag threshold is 0.5 PDF pt — installed static PASS, pointer interactions SKIP (scope note below) |
| BUG-022 | P1 | verified | app/ui, annotations | Locked, ReadOnly and Hidden/NoView annotations can be moved or deleted; the signing appearance note is unlocked — installed static PASS, pointer interactions SKIP, and only newly signed files are locked (scope note below) |
| BUG-023 | P1 | verified | app/ui, canvas input | A press on a comment also starts text selection and reaches a form widget underneath — installed static PASS, pointer interactions SKIP (scope note below) |
| BUG-024 | P1 | verified | app/ui, page mapping | Comment and signature mapping assumes an unrotated page with the MediaBox at the origin — installed static PASS, pointer interactions SKIP (scope note below) |
| BUG-025 | P1 | verified | core, auto-OCR gate | The auto-OCR content gate fails open on inline images, so later paint and `sh` operators can be hidden |
| BUG-026 | P1 | verified | qa / release | The 150% card-fit check subtracts no title bar, tests 1600x1000 points and keeps an 8 px tolerance; the installed scroll check is a SKIP |
| BUG-027 | P1 | verified | qa / release | The installed BUG-010 check cannot tell 0.1.11 from 0.1.10: its fixture has page text, so OCR never ran, and the card covers the highlights |
| BUG-030 | P1 | verified | app/ui, signature request | The installed Sign-card `Close` footer overlapped the scroll-body `Sign` button by 3 px at 150% scaling |
| TASK-028 | P1 | verified | process, tracker / features | Feature fragments are unapplied, the header and BUG-015/016 evidence are stale, and the before-state captures are overwritten |
| TASK-029 | P1 | verified | process, review corrections | Opus minor corrections 13-24: malformed-annotation gaps, preview/ghost input defects, help-state and labelling, tokenizer and threading cost, weak tests, evidence fidelity |
| TASK-031 | P2 | verified | qa / release | The installed Close/Sign row assertion measured a scrolled-out button at the 1067x667-point client instead of a first open at logical 1600x1000 |

The viewer entries in the Recently fixed table — BUG-001, BUG-003, BUG-004,
BUG-006, BUG-009 and TASK-006 — are `verified` on the installed 0.1.10 build:
the installed smoke run `e2e-smoke-20261129-212244` (4 PASS, 1 SKIP, exit 0)
and the eight 1600x1000 captures under `docs/evidence/release/T-0403/` are
linked in each detail section below. The single qualification is BUG-004's
manual-pointer half: that is not an installed click on this host, but the
installed auto-OCR nearest-line path (`bug-003-auto-ocr` step 08) plus the six
deterministic hit-test tests in `docs/evidence/ui/T-0400.md` carry it under
accepted ADR 0015. The other entries are `verified` by other means, with no
installed-viewer claim: TASK-002 and TASK-007 by skill discovery and their own
scope notes (see their detail sections below), and TASK-008 by the clean release
CI and goal-verify gates (section 14 of `docs/evidence/release/T-0403.md`), not
by a viewer install. TASK-005 is **not** in that table: its
Round B evidence (three consecutive green smoke runs
`e2e-smoke-20261129-215332`, `e2e-smoke-20261129-220323`,
`e2e-smoke-20261129-220450`, each 14 PASS / 2 environmental SKIP / 0 FAIL with
exit 0; 15 `Capability` variants mapped; e2e gate wired into `cargo xtask ci`
without OS input injection) still stands. ADR 0016 (accepted 2026-12-02)
supersedes ADR 0015, so TASK-005 is `in_progress` until its two real-mouse runs
are recorded; it is not `verified`. Evidence: `docs/evidence/qa/T-0401.md`,
`docs/evidence/qa/T-0465.md`, `docs/decisions/0015-bug-004-pointer-waiver.md`,
`docs/decisions/0016-real-input-for-human-checks.md`.

The 0.1.11 entries — BUG-010, BUG-013..BUG-017, BUG-025, BUG-026, BUG-027,
BUG-030, TASK-028, TASK-029 and TASK-031 — are `verified` on the T-0440 rebuilt
install by the final run in `docs/evidence/release/T-0415-installed.md`
(65 PASS / 0 FAIL / 4 SKIP, exit 0), with the per-entry fixes in
`docs/evidence/ui/T-0410.md`, `T-0413.md`, `T-0414.md`, `T-0420.md`,
`T-0430.md`, `T-0431.md`, `T-0432.md`, `T-0433.md`, `T-0434.md` and
`T-0438.md`.

BUG-011, BUG-012 and BUG-018..BUG-024 stay `fixed`, not `verified`. The
installed run passed their readable-label, preview-capture and static checks,
but no pointer behaviour is exercised on this host (`pointer_input_unavailable`;
the only pointer SKIP rows are BUG-011 and BUG-012) — BUG-011
select/drag/`Delete`, BUG-012 hover preview and click placement, BUG-018 a press
inside a card, BUG-019 reply hit/drag/`Delete`, BUG-020 missing- and
duplicate-`/NM` select/move, BUG-021 click versus drag, BUG-022 locked,
read-only and hidden move/delete, BUG-023 a comment press reaching text
selection and form widgets, BUG-024 rotated and offset-`MediaBox` placement —
because this host cannot inject pointer input (accepted ADR 0015). Those
interactions are carried by named deterministic widget tests (`comments.rs`
`hit_test_selects_the_topmost_note_at_its_rect`,
`dragging_a_note_persists_the_new_position_after_reopen`,
`delete_removes_only_the_selected_note`,
`overlay_labels_stay_short_for_short_and_long_notes`; `signature_place.rs`
`signature_preview_rect_clamps_at_all_four_edges`,
`typed_and_drawn_click_placement_uses_the_pointer_rect_not_the_default`,
`typed_click_placement_can_be_hit_tested_dragged_and_reopened`; `T-0430.md`
`a_click_inside_the_help_window_does_not_place_a_signature_behind_it`,
`a_click_inside_the_help_window_does_not_start_a_comment_behind_it`; `T-0431.md`
`thread_root_owns_the_hit_test_label_drag_and_delete`,
`nm_less_annotations_select_move_and_delete_independently`,
`a_duplicated_nm_moves_the_clicked_object_not_the_first_match`,
`a_one_point_screen_wiggle_selects_without_moving`,
`hidden_and_no_view_annotations_are_neither_labeled_nor_hit_tested`,
`locked_and_read_only_annotations_refuse_drag_and_delete_with_a_status`,
`a_signed_document_locks_its_appearance_against_drag_and_delete`,
`a_comment_press_does_not_start_text_selection_under_it`,
`a_comment_press_over_a_form_field_does_not_toggle_the_widget`; `T-0432.md`
`page_mapping_round_trips_with_an_offset_media_box`,
`note_ghost_and_saved_note_rect_match_on_a_offset_media_box`,
`a_canvas_click_places_the_typed_signature_under_the_rotated_offset_pointer`,
`signature_preview_clamps_at_the_offset_media_edges`). That is
deterministic-test coverage, not an installed pointer pass. BUG-022 is narrower
still: the lock is applied when a note is created, so only files signed by this
build are locked and a `pdfxi-signature-N` note written by an older build stays
movable (TASK-037). TASK-036 records the premature promotion this paragraph
corrects.

## BUG-001 — Recent documents render as oversized vertical tile boxes

- Reported: 2026-11-29
- Priority: P1
- Status: verified
- Area: app/ui, Home/Recent view
- Observed: On launch, Home > Recent ("20 recent documents") shows each recent
  document in a very large tile or box laid out vertically. The layout consumes
  most of the window, only six of the 20 documents are visible, and the list is
  not scannable.
- Expected: The Recent list uses the taste-skill design, with no boxed card
  containers. Each entry shows the document name plus useful metadata (path
  and/or last-opened date), rows are compact and readable, all 20 documents are
  reachable, and the four theme/control captures are reviewed.
- Repro: Launch pdfxi-ui 0.1.9 -> Home -> Recent on a profile with about 20
  recent documents.
- Acceptance: The Recent view renders compactly with transparent full-width
  rows, hover-only highlight and no boxed card containers/borders/filled tiles;
  every document is visible or reachable by scrolling; the four theme/control
  captures are reviewed; and a widget/UI test asserts the layout. Verified on
  the installed build.
- Evidence: `docs/evidence/ui/T-0397.md` with
  `docs/evidence/ui/t0397-light-windows.png`, `t0397-light-macos.png`,
  `t0397-dark-windows.png`, `t0397-dark-macos.png` and `t0397-bottom.png`.
  Built-viewer e2e run `e2e-smoke-20261129-192425`: `home-recent-compact` PASS
  (`target/e2e/e2e-smoke-20261129-192425/report.json`, 20 titles and 20
  last-opened metadata hits). Installed 0.1.10 check: run
  `e2e-smoke-20261129-212244` (`home-recent-compact` PASS, 20 titles and 20
  last-opened metadata hits;
  `target/e2e/installed-0.1.10/e2e-smoke-20261129-212244/report.json`) and
  `docs/evidence/release/T-0403/t0403-bug001-{light,dark}-{windows,macos}.png`
  — four 1600x1000 captures reviewed: compact transparent rows, no boxed cards,
  only the neutral `t0397-fixtures` folder name and dates, no absolute paths or
  real user names.

## TASK-002 — Security-audit then install the taste-skill skills

- Reported: 2026-11-29
- Priority: P1
- Status: verified
- Area: skills / security
- Source: <https://github.com/Leonxlnx/taste-skill>
- Scope: Fetch and read the repository without executing anything. Audit every
  skill file (`SKILL.md` and all supporting scripts and assets) for prompt
  injection, hidden or encoded instructions, data exfiltration, destructive
  commands, credential access, network callbacks, and supply-chain risk. Record
  findings and hashes. Only after a clean audit, install the skills into the
  OpenCode skills directory and verify they load.
- Expected: A per-file safety verdict (safe, suspicious, or malicious), no
  execution of untrusted code during review, and installed skills that are
  inspectable and removable.
- Acceptance: Audit evidence is pasted in this entry (file list, hashes,
  findings). No prompt-injection or malicious behavior is found, or every issue
  is remediated. The source commit is pinned, and the installed skills are
  confirmed discoverable.
- Note: After install, the taste skill must be discoverable by the main agent
  and subagents; `verified` includes fresh-session discovery. The taste skill is
  the design authority for TASK-006; the `opencode-visual-design-concepts` skill
  does not apply.
- Scope note: For TASK-002, `verified` means installed skills are discoverable;
  it does not mean a viewer build was installed.
- Evidence: `docs/evidence/security/T-0398.md` records the ACCEPT audit
  (1,632 installed files, pinned commit
  `952435f63acece7d2fcb4b4d3c1786c1c43603e0`), the post-reload `GET /api/skill`
  listing with `design-taste-frontend`, and the fresh `general` subagent session
  `ses_dd65053b5ffexAn54R4bv3zZDr` that loaded the skill from
  `~/.config/opencode/skills/design-taste-frontend`.

## BUG-003 — Edit text requires a separate Recognize text step

- Reported: 2026-11-29
- Priority: P1
- Status: verified
- Area: app/ui, Edit PDF tool (OCR workflow)
- Observed: On a scanned or image-only page, choosing "Edit text" does nothing
  useful until the user also clicks "Recognize text". The Edit PDF panel reports
  "No object selected" and presents Edit text and Recognize text as separate
  actions, so the user must discover the hidden two-step sequence before any
  text can be edited.
- Expected: Choosing Edit text on a page with no editable text layer
  automatically runs OCR for the relevant page, with progress and a way to
  cancel, then opens the inline text editor on the recognized text. Pages that
  already contain real text must not run OCR. The manual "Recognize text"
  action can remain as an explicit re-OCR path.
- Repro: Open a scanned or image-only PDF -> Edit PDF -> Edit text -> observe
  that no editable text appears until Recognize text is clicked manually.
- Acceptance: One Edit text click on a scanned page triggers OCR and lands in
  the inline editor with no separate step. Text-based pages still edit
  immediately. Progress, cancel, failure, and timeout paths are handled. Tests
  cover both page kinds, and the result is verified on the installed build.
- Notes: Follow-up to T-0391 (Recognize text with searchable/editable OCR).
- Evidence: `docs/evidence/ui/T-0399.md` with
  `docs/evidence/ui/t0399-progress.png` and `docs/evidence/ui/t0399-cancel.png`.
  Built-viewer e2e run `e2e-smoke-20261129-194442`: `bug-003-auto-ocr` PASS,
  step 7 (inline editor after automatic OCR) in 1255 ms
  (`target/e2e/t0399-postfix/e2e-smoke-20261129-194442/report.json`). Installed
  0.1.10 check: run `e2e-smoke-20261129-212244` — `bug-003-auto-ocr` PASS, all
  nine steps PASS, step 7 (inline editor after automatic OCR) in 353 ms; the
  installed screenshot is
  `target/e2e/installed-0.1.10/e2e-smoke-20261129-212244/bug-003-auto-ocr/screenshots/step-08-shot.png`
  (`target/e2e/installed-0.1.10/e2e-smoke-20261129-212244/report.json`).

## BUG-004 — Scanned page selects as one whole-page image

- Reported: 2026-11-29
- Priority: P1
- Status: verified
- Area: app/ui, Edit PDF selection and OCR text layer
- Scope note (ADR 0015): `verified` covers the installed auto-OCR nearest-line
  selection and the six deterministic hit-test tests (including the normal
  click on the image). It does **not** claim an installed manual pointer click,
  which this host cannot synthesize; see
  `docs/decisions/0015-bug-004-pointer-waiver.md` (accepted 2026-11-29).
- Observed: On the scanned McCarney PDF, Edit PDF reports
  "Image on page 1: x 0.0, y 0.0, 792.7 x 608.4". Any click selects the entire
  page as a single image object. No line, word, or run can be selected, so text
  editing is impossible. OCR has not run and there is no text layer to
  hit-test.
- Expected: When editing text on an image-only page, OCR runs automatically and
  the page gains a text layer. Clicking a line then selects that line (or
  word/run) for editing instead of the whole page. The page image stays
  selectable as an image outside text-edit mode, while text-edit mode prefers
  recognized text runs.
- Repro: Open a scanned PDF -> Edit PDF -> click a line -> observe the whole
  page image selected and no text selection.
- Acceptance: After OCR, line-level clicks select recognized text. The
  whole-page image no longer swallows text selection in text-edit mode. Tests
  cover hit-testing on an image-only page before and after OCR. Verified on the
  installed build.
- Notes: Overlaps BUG-003 (automatic OCR); this item covers the
  selection/hit-testing half. Related to T-0391. The manual installed click is
  limited by `orchestration/blockers/T-0401.md`: pointer input cannot be
  synthesized on this host, so the click half remains covered by the named
  deterministic widget tests and reports SKIP (`pointer_input_unavailable`) in
  the e2e journey.
- Evidence: `docs/evidence/ui/T-0400.md` and the T-0399 nearest-line/auto-OCR
  section of `docs/evidence/ui/T-0399.md`, with
  `docs/evidence/ui/t0400-before-edit-text-click.png`,
  `t0400-after-edit-text-click.png`, `t0400-normal-click-image-after-ocr.png`
  and `t0400-inline-editor-on-line.png`. Installed 0.1.10 check: run
  `e2e-smoke-20261129-212244` — `bug-004-line-selection` reports
  `SKIP (pointer_input_unavailable)`, as expected. On the installed build the
  auto-OCR path selected the nearest recognized line: with **Edit text** invoked
  and nothing selected on the image-only page, OCR ran automatically and the
  editor opened on the nearest line, visible in the installed screenshot
  `target/e2e/installed-0.1.10/e2e-smoke-20261129-212244/bug-003-auto-ocr/screenshots/step-08-shot.png`
  (the editor card and the canvas outline report that line). A synthesized
  manual canvas click is impossible on this host — window activation is denied
  and pointer messages never become egui interactions
  (`orchestration/blockers/T-0401.md`) — so the direct manual-click half remains
  covered by the deterministic widget tests in `docs/evidence/ui/T-0400.md`,
  not by an installed click. Report:
  `target/e2e/installed-0.1.10/e2e-smoke-20261129-212244/report.json`.

## TASK-008 — Release CI gate and the TASK-005 BUG-004 acceptance gap

- Reported: 2026-11-29
- Priority: P1
- Status: verified
- Area: qa / release, acceptance integrity
- Source: orchestrator review of the committed 0.1.10 campaign against the
  plan's TASK-005 acceptance.
- Observed:
  1. The plan's release checkpoint command `cargo xtask ci` was never run after
     the 0.1.10 install; the recorded gates were `verify`, `docs`,
     `features`, `deny`, `goal-verify` and the e2e suite, but not `ci`.
  2. TASK-005 acceptance requires BUG-004 to be reproduced as a failing journey
     on 0.1.9. The recorded A2 baseline is `SKIP (pointer_input_unavailable)`,
     not a failure, because this host cannot synthesize pointer input and the
     installed 0.1.9 binary cannot be modified or rebuilt without a forbidden
     second checkout.
  3. The installed BUG-004 check covers the auto-OCR nearest-line path (Edit
     text with nothing selected, editor and line outline captured) but not the
     manual "a normal click still selects the whole-page image" path; that half
     is covered only by deterministic widget tests.
- Expected: Run `cargo xtask ci` on the clean 0.1.10 tree and record its exact
  output. Either produce the missing BUG-004 pre-fix journey and installed
  normal-click proof with a non-OS-input canvas path (or an interactive
  desktop), or remove TASK-005 from `verified` and record an explicit,
  reviewed acceptance waiver.
- Acceptance: The `ci` run and report are recorded; the reviewer accepts the
  waiver (or the missing evidence exists); TASK-005 and the tracker statuses
  match the actual evidence; the waiver states exactly which criteria are
  deferred and which host would satisfy them.
- First CI run (status: FAIL): `cargo xtask ci` on the clean committed 0.1.10
  tree failed only at `installer-test` -> `scripts/ui-smoke.ps1`:
  `FAIL clipboard did not receive the selection (length 33)` (the 33-character
  sentinel), `UI SMOKE FAILED: passes=32 failures=1`,
  `INSTALLER TEST FAILED: 1 assertion(s)`, `LOCAL CI FAILED`. Full log:
  `target/ci/ci-run-first-fail.log` (SHA-256
  `F5C909AC2E5C4DC7D316F721A30041B84CEC9BC77118DA51EBF15B95BABF2FB8`);
  report copy `target/ci/ci-report-first-fail.md`. `Real-Drag` had exited the
  focus session and `REALCHORD ABORTED` was hidden by `Out-Null`; host keyboard
  focus limit, not a product regression.
- Fix (T-0405, no app source or matrix edit): one `Enter-Real` session across
  the raw `RvW` drag and the copied chord, strict selected-text assertion,
  captured chord status, `Exit-Real` in `finally`, and a generic
  `Write-SmokeSkip` helper/counter for a genuine `keyboard_focus_unavailable`
  host. On this host the chord succeeded, so no skip was used:
  `REALCHORD 0x11+0x43 foreground=True`, `PASS Ctrl+C copied 230 selected
  characters to the clipboard`, `UI SMOKE PASS: passes=33 failures=0 skips=0`,
  `INSTALLER TEST PASS` (`target/ci/installer-test.log` and
  `target/ci/installer-test-round2.log`). The forced-abort selftest exited 2
  with `UI SMOKE SKIPPED: passes=0 failures=0 skips=1` under
  `target/tmp/ui-smoke-selftest/`, proving the explicit skip never reads as a
  PASS.
- Final CI run (status: PASS, dirty tree): `cargo xtask ci` exited 0 with
  `LOCAL CI OK: <repo>\target\ci\ci-report.md` (literal path in the log); the
  recorded dirty report is retained at `target/ci/ci-report-dirty.md` and reads
  `- status: PASS`. That copy was saved after the clean run overwrote
  `target/ci/ci-report.md`, which now belongs to the clean run. Full log
  `target/ci/ci-run.log` (SHA-256
  `D383751929FD4A45F36F44EC2EEE886DF7A3FEC30DB57A9607FBC424BDCD21D1`). This is
  a dirty-tree PASS at HEAD `50a07b0` (the ui-smoke fix was uncommitted),
  retained as history and superseded by the clean checkpoint below. The `ci`
  signature step skipped only because `PDFXI_SIGN_THUMBPRINT` was unset in that
  shell; the separate `scripts/verify-signatures.ps1` run with the thumbprint
  set reports both installed binaries signed and `Valid`
  (`target/ci/verify-signatures.log`).
- Clean release checkpoint (status: PASS): on the clean committed tree at HEAD
  `10463d2df391dac4c47bffc27c3b22de8ba7cdb6` the release owner ran:

  ```powershell
  cargo xtask ci
  cargo xtask goal-verify --all
  ```

  `cargo xtask ci` finished with `- status: PASS` in `target/ci/ci-report.md`;
  `cargo xtask goal-verify --all` ran on the clean tree without
  `--allow-dirty`. Key lines (verbatim):

  ```text
  VERIFY OK
  DOCS OK
  BENCH OK (report_mode=false)
  PASS Ctrl+C copied 230 selected characters to the clipboard (UIA Selected 230; B1SELECTIONPROBE -> selection line 1)
  UI SMOKE PASS: passes=33 failures=0 skips=0
  PASS installed-build UI smoke passed (skips=0)
  INSTALLER TEST PASS
  E2E OK (suite=smoke, list=false, coverage=false, pointer_input=false)
  SCREEN READER SMOKE PASS: 14 checks
  LOCAL CI OK: <repo>\target\ci\ci-report.md
  FEATURES OK: 146 rows, 142 verified (58 gui, 84 cli)
  GOAL VERIFIED: 10463d2df391dac4c47bffc27c3b22de8ba7cdb6 unix=1796013826
  ```

  Logs: `target/ci/ci-run-clean.log` (SHA-256
  `F397F3AF8678CA6C625CC5115B828DE8095B2CCF487B383CC294319A8653C91C`) and
  `target/ci/goal-verify-clean.log` (SHA-256
  `A98E151934CD5986F6EA87494DC8191BF03FAE42F209E9C6295216240570D488`). The
  separate Authenticode check remains in `target/ci/verify-signatures.log`
  (`PASS signed and valid` for the installed viewer and CLI; `SIGNATURE CHECK
  PASS: thumbprint=95A135FA8A63BFCDBE7AB9E874BA5D743A4783C3`). TASK-005 stays
  `blocked` under accepted ADR 0015. The wrapper printed `Exit code: 1` for
  both runs, a PowerShell `2>&1 | Tee-Object` artifact where native stderr
  makes `$?` False while `$LASTEXITCODE` is 0 (control probe `LASTEXIT=0
  SUCCESS=False`), not a gate failure.
  Post-`df55e31` gate: after the docs-only commit
  `df55e315a1010c0e6f01bd7a164dbb6aa8427031`, `cargo xtask goal-verify --all`
  printed `GOAL VERIFIED: df55e315a1010c0e6f01bd7a164dbb6aa8427031
  unix=1796014405` with explicit console `EXIT=0`. The log line itself carries
  the SHA; `EXIT=0` was console output, not a line in the log. Log
  `target/ci/goal-verify-final.log` (SHA-256
  `EDB94810B1F9347DC1F448F3EF0ECB17D9C6A4777B3D3FC15FB3DFD5842EE72F`).
- Reviewer verdict reference: the independent reviewer returned **REVISE** on
  ADR 0015 — the waiver accepted on its merits, subject to corrections. All
  corrections are applied in this revision: current-status honesty (`blocked`,
  not `verified`), dirty-tree gate wording, the two exact discharge commands,
  the hidden `Out-Null` chord output, the pointer/touch API wording, the
  signature-skip reason, and the smoke skip/exit semantics. Rendered review
  confirmation: the reviewer's follow-up read of the rendered ADR found every
  listed correction present, with no remaining blocking finding; ADR 0015 is
  **accepted (2026-11-29)**. TASK-008 is `verified` on the clean release
  checkpoint above; TASK-005 stays `blocked` under the accepted waiver.
- Notes: No OS-level input injection is permitted. The host probes and the
  UIA/posted-message failure are recorded in
  `orchestration/blockers/T-0401.md`.
- Evidence: `target/ci/ci-run-first-fail.log`, `target/ci/installer-test.log`,
  `target/ci/installer-test-round2.log`, `target/ci/verify-signatures.log`,
  `target/ci/ci-run.log`, `target/ci/ci-report-dirty.md` (dirty PASS saved
  after the clean run overwrote `ci-report.md`),
  `target/ci/ci-run-clean.log`, `target/ci/goal-verify-clean.log`,
  `target/ci/goal-verify-final.log`,
  `docs/decisions/0015-bug-004-pointer-waiver.md` (status, review verdict and
  Consequences blocks), `docs/evidence/release/T-0403.md` sections 13-14.

## TASK-005 — Human-like end-to-end feature test framework

- Reported: 2026-11-29
- Priority: P1
- Status: verified
- Real-mouse run 2026-12-03 (agent, owner approved): BUG-004 journey FAILS on 0.1.9 (`e2e-smoke-20261203-010649`, step 15, whole-page image selected) and PASSES on 0.1.13 (`e2e-smoke-20261203-010705`, text line 1 opened). Two earlier runs the same night failed on both builds because the script clicked blank paper; the click now targets the visible words and the pass rule is unchanged. The click position assumes a 1600x1000 window at 150%.
- Area: qa / app; release gate
- ADR 0016 (accepted 2026-12-02) supersedes ADR 0015: real mouse and keyboard
  input does reach the installed viewer, so the BUG-004 pointer criteria are no
  longer waived. Both real-mouse runs are recorded in T-0465
  (`docs/evidence/qa/T-0465.md`), which closes TASK-005.

  ```powershell
  cargo xtask e2e --journey bug-004-line-selection --pointer-input --exe "<path to a preserved 0.1.9 pdfxi-ui.exe>"
  cargo xtask e2e --journey bug-004-line-selection --pointer-input --exe "%LOCALAPPDATA%\Programs\PDFXI\pdfxi-ui.exe"
  ```

  The first must show the sanity/line-selection failure; the second must PASS.
  Scope: installed auto-OCR line selection and deterministic hit-test tests
  remain verified; see `docs/decisions/0015-bug-004-pointer-waiver.md` and
  `docs/decisions/0016-real-input-for-human-checks.md`.
- Goal: Catch UI and workflow regressions like BUG-001, BUG-003, and BUG-004
  automatically by driving the real installed build through scripted user
  journeys, rather than relying only on unit and widget tests.
- Existing base to extend: `scripts/ui-smoke.ps1`,
  `crates/pdfxi-app/tests/ui_controls.rs`, `egui_kittest` widget tests, UI
  Automation plus posted-window-message probes, `scripts/test-installer.ps1`,
  and `cargo xtask ci`.
- Scope:
  1. Journey runner: fixture, launch arguments, isolated profile, ordered steps
     (UIA invoke, click coordinates, type, shortcuts, wheel/drag), and
     assertions (UIA tree, clipboard, saved-file text/bytes, render
     screenshot/pixel diffs, OCR text, no crash or hang, bounded wall-clock).
  2. Deterministic setup: fixed window size and DPI, seeded recent list, pinned
     fixtures, clean profile per run, and no OS-level input injection.
  3. Human-journey suites mapped to shipped capabilities and the A-/O-
     acceptance rows: open recent, selection/copy, edit text on text and
     scanned pages, OCR, comments, forms, sign, redact, protect, export,
     print-to-PDF, save/save-as, undo/redo, tabs, and theme/control variants.
  4. Evidence and triage: per-run JSON/HTML report, before/after screenshots,
     logs, and timings. Every failure produces a triage entry that can become a
     `BUG-NNN`.
  5. Gates: `cargo xtask e2e --suite smoke` inside `cargo xtask ci` (target
     under 15 minutes) and `--suite full` nightly. Hardware-dependent steps are
     tagged and skippable.
- Acceptance:
  - Runs against the packaged or installed build on a clean profile and leaves
    artifacts.
  - Reproduces the current logged bugs (at least BUG-001, BUG-003, and
    BUG-004) as failing journeys before the fixes, and passes them after.
  - Three consecutive smoke runs are green with no flakes. Failures include
    screenshots and the exact failing step.
  - A coverage report lists every shipped capability with the journey(s) that
    exercise it, and `docs/testing` is updated.
  - Wired into the local gate without weakening existing gates, with portable
    paths and no secrets.
- Evidence (Round B, installed 0.1.10): three consecutive smoke runs, each
  `14 PASS / 0 FAIL / 2 SKIP` (skips: `bug-004-line-selection`
  `pointer_input_unavailable`, `shared-panel` `shared_folder_unavailable`) and
  exit 0:
  - `e2e-smoke-20261129-215332` —
    `target/e2e/roundb-1/e2e-smoke-20261129-215332/report.json`, SHA-256
    `4844805366BB32CF768BAA7F4599DF512FD8B8124F6A014DBA80513733AA93CF`.
  - `e2e-smoke-20261129-220323` —
    `target/e2e/roundb-2/e2e-smoke-20261129-220323/report.json`, SHA-256
    `45105BBE269CD7B674FF18520DFE7D0D40BD97395AA4DBFB3A3AF3262F158357`.
  - `e2e-smoke-20261129-220450` —
    `target/e2e/roundb-3/e2e-smoke-20261129-220450/report.json`, SHA-256
    `EE0F1A8B71E837F08FDB2348A817ED674B656CCFA42076631FFDA66075514C56`.
  - Coverage gate: `cargo xtask e2e --coverage` → `E2E COVERAGE OK: 15
    capabilities mapped by 16 journey(s)`; `cargo xtask e2e --list` →
    `E2E LIST OK: 19 journeys`. Full report: `docs/evidence/qa/T-0401.md`.

## BUG-006 — No zoom in/out buttons near Find in the top toolbar

- Reported: 2026-11-29
- Priority: P2
- Status: verified
- Area: app/ui, top command bar
- Observed: The top bar has Find at the far right but no visible Zoom out or
  Zoom in buttons beside it. Zoom controls exist only in the bottom status bar,
  so they are easy to miss and are not where the user expects them.
- Expected: A minus and a plus button sit immediately next to Find in the top
  toolbar, styled and spaced like the existing toolbar buttons (same height,
  icon weight, hover and pressed states, and tooltips "Zoom out" and "Zoom
  in"). They drive the same zoom commands, respect the minimum and maximum
  clamp (disabled at the limits), work in all four theme and control
  combinations, and do not crowd or shift Find. Keep the bottom-bar zoom
  controls or make them consistent, with no duplicate or conflicting labels.
- Repro: Open a document in pdfxi-ui 0.1.9 -> look at the top-right toolbar
  around Find -> no zoom buttons.
- Acceptance: Minus and plus buttons are visible next to Find, match the
  existing UI structure and style, zoom the canvas by one step per click,
  expose accessible names and disabled states, are covered by a widget test,
  and are verified on the installed build in all four theme and control
  combinations.
- Evidence: `docs/evidence/ui/T-0402.md` with
  `docs/evidence/ui/t0402-light-windows.png`, `t0402-light-macos.png`,
  `t0402-dark-windows.png` and `t0402-dark-macos.png`. Installed 0.1.10 check:
  run `e2e-smoke-20261129-212244` — `top-zoom-buttons` PASS, one Zoom in click
  reported `Zoom in: 125%`
  (`target/e2e/installed-0.1.10/e2e-smoke-20261129-212244/report.json`) — plus
  `docs/evidence/release/T-0403/t0403-bug006-{light,dark}-{windows,macos}.png`,
  four 1600x1000 captures with `fixtures/minimal.pdf` open. All four were
  reviewed: the right group reads minus, plus, Find, Tools left to right with no
  overlap or clipping and Tools fully visible, and the status line is the
  neutral `Opened fixtures/minimal.pdf`.

## TASK-006 — Apply taste-skill design to the Recent documents list

- Reported: 2026-11-29
- Priority: P1
- Status: verified
- Area: app/ui, Home/Recent
- Observed: The user rejected the oversized, boxed recent tiles. Each recent
  document renders as a large card/box in a vertical stack, which consumes most
  of the window, hides most of the 20 entries, and is not scannable.
- Expected: Apply the taste-skill design to the Recent list: transparent
  full-width rows with a hover-only highlight, no card containers, borders or
  filled tiles; 13px/strong titles and 11px muted path/date metadata; dividers
  of 0.5px at most. All 20 entries must be reachable, with four theme/control
  captures reviewed.
- Scope: Redesign the Home > Recent rows in `app/ui`; remove the boxed card
  containers and apply the typography, spacing, divider and hover treatment
  above.
- Design authority: the installed `design-taste-frontend` taste skill. The
  `opencode-visual-design-concepts` skill does not apply to this desktop UI.
- Acceptance: Recent rows are transparent and full-width with hover-only
  highlight and no card containers/borders/filled tiles; titles are 13px/strong
  and metadata 11px/muted; dividers are 0.5px at most; all 20 documents are
  reachable; four theme/control captures are reviewed; a widget/UI test asserts
  the layout, and the result is verified on the installed build.
- Notes: Related to T-0397 and BUG-001; this is the design-acceptance companion
  to BUG-001, not a second defect.
- Evidence: `docs/evidence/ui/T-0397.md` with
  `docs/evidence/ui/t0397-light-windows.png`, `t0397-light-macos.png`,
  `t0397-dark-windows.png`, `t0397-dark-macos.png` and `t0397-bottom.png`; the
  four theme/control captures plus the bottom-of-list capture were reviewed.
  Installed 0.1.10 check: run `e2e-smoke-20261129-212244`
  (`home-recent-compact` PASS, 20 titles and 20 last-opened metadata hits;
  `target/e2e/installed-0.1.10/e2e-smoke-20261129-212244/report.json`) and the
  four `docs/evidence/release/T-0403/t0403-bug001-{light,dark}-{windows,macos}.png`
  captures, each reviewed: transparent full-width rows, hover-only highlight,
  no cards/borders/filled tiles, 13px/strong titles and 11px muted metadata,
  and neutral `t0397-fixtures` path text only.

## TASK-007 — Ensure main agent and subagents can access project/global skills

- Reported: 2026-11-29
- Priority: P1
- Status: verified
- Area: tooling/skills
- Scope: Add an explicit `skill: allow` permission at project level; rely on
  OpenCode discovery from `~/.config/opencode/skills` and `.opencode/skills`;
  verify a fresh subagent can load the installed taste skill.
- Acceptance: The main agent and a fresh subagent can load
  `design-taste-frontend`; the five pre-existing skills are unchanged; no
  secrets are added or exposed.
- Notes: Supports TASK-006 (the taste skill is its design authority) and
  TASK-002 (installed-skill discovery).
- Evidence: `docs/evidence/security/T-0398.md` records the post-reload
  `GET /api/skill` listing with `design-taste-frontend` and the main-agent
  catalog of eight skills, plus the fresh `general` subagent session
  `ses_dd65053b5ffexAn54R4bv3zZDr` that loaded the skill (body begins
  `# tasteskill 2.5`, eight IDs visible); the five pre-existing global skills
  are unchanged.

## BUG-009 — Top toolbar overlaps and clips at 1600x1000 on a 1.5x DPI display

- Reported: 2026-11-29
- Priority: P1
- Status: verified
- Area: app/ui, top command bar
- Observed: In the BUG-001 evidence captures (`t0397-light-windows.png`,
  `t0397-dark-windows.png`) the window is 1600x1000 at 1.5x DPI, which is
  1066 UI points wide. The left group (Open, Print, page rotation, Fit, Actual,
  Edit, Comment, Highlight, Sign, Organize, Export, AI Assistant) and the
  right group (zoom, Find, Tools) both claim their full width in one row, so
  `AI Assistant` paints underneath `Tools` and `Tools` is clipped at the right
  edge. At 1920x1200 the same bar fits, so the defect only shows on common
  laptop-size or scaled displays.
- Expected: The command bar never overlaps or clips at any supported width.
  When the full labels do not fit, it switches to a quieter compact form
  (icon buttons with the same accessible names and tooltips) instead of
  drawing on top of itself. Find, the zoom pair and Tools stay grouped and
  readable, and every action stays reachable in one click.
- Repro: Launch pdfxi-ui at 1600x1000 with 1.5x DPI scaling -> observe the
  top command bar on Home (no document) and with a document open.
- Acceptance: At 1600x1000/1.5x and 1920x1200 no two command-bar controls
  overlap, nothing is clipped, every control keeps its accessible name and
  tooltip, the zoom/find/tools group stays adjacent, and a widget test asserts
  the non-overlap at both widths. Verified on the installed build with the four
  theme/control captures retaken.
- Notes: Found during the T-0397 vision review and confirms the T-0402
  "do not crowd or shift Find" clause. T-0402's 1920 capture did not expose it.
- Evidence: `docs/evidence/ui/T-0404.md` with
  `docs/evidence/ui/t0404-light-windows.png`, `t0404-light-macos.png`,
  `t0404-dark-windows.png` and `t0404-dark-macos.png`; the regression was seen
  in `t0397-light-windows.png` and `t0397-dark-windows.png`. Built-viewer e2e
  run `e2e-smoke-20261129-193049` (`home-recent-compact` PASS) exercised the
  fixed bar at 1600x1000 / 1.5x DPI. Installed 0.1.10 check: run
  `e2e-smoke-20261129-212244` (`home-recent-compact` and `top-zoom-buttons`
  PASS; `target/e2e/installed-0.1.10/e2e-smoke-20261129-212244/report.json`),
  with all eight 1600x1000 captures under `docs/evidence/release/T-0403/`
  (`t0403-bug001-*.png` on Home and `t0403-bug006-*.png` with a document open)
  reviewed: every control is icon-only at 1066 UI points, no two controls
  overlap, nothing is clipped, and Tools is fully visible at the right edge in
  all four theme/control combinations.

## BUG-007 — Ctrl+mouse wheel does not zoom the document

- Reported: 2026-11-29 (recorded retroactively when the tracker was introduced)
- Priority: P1
- Status: verified
- Area: app/ui, document canvas zoom
- Observed: Holding Ctrl and turning the mouse wheel over the canvas did nothing.
  Plain wheel scrolling, the bottom-bar zoom picker and the Ctrl+= / Ctrl+- keys
  worked, so the document could be zoomed only through those controls.
- Expected: Ctrl+wheel zooms the on-screen document in and out around the
  pointer, a plain wheel still scrolls, the zoom is clamped and reported.
- Root cause: egui reports Ctrl+wheel and trackpad pinch as a zoom delta and
  keeps them out of the scroll delta; the canvas only read the scroll delta.
- Fix: T-0395 consumes `input.zoom_delta()` before building the layout, applies
  `Zoom::custom(layout.scale() * factor)`, keeps the canvas point under the
  pointer fixed, clamps to 10%-800%, reports `Zoom: N%`, and requests a repaint
  while egui smooths the delta. Released in 0.1.9.
- Tests: `ui::widget_tests::ctrl_wheel_zooms_the_canvas_and_plain_wheel_still_scrolls`,
  `ui::tests::zoom_keeps_the_canvas_point_under_the_pointer`,
  `ui::tests::zoom_out_uses_the_new_centring_padding`,
  `ui::tests::canvas_pad_only_centres_content_that_fits`.
- Evidence: `docs/evidence/app/T-0395.md`,
  `docs/evidence/release/T-0396.md`; screenshots in
  `docs/evidence/release/T-0396/`.
- Installed check: 0.1.9 plain wheel scrolled to later content at 100%; the
  bottom-bar Zoom in control took the page to 150%. The exact Ctrl+wheel chord
  cannot be synthesized on the installed build because winit reads the physical
  keyboard for modifiers; the event routing is covered by the widget test.

## BUG-008 — Added text wraps at the old block width and the box cannot be widened

- Reported: 2026-11-28 (recorded retroactively when the tracker was introduced)
- Priority: P1
- Status: verified
- Area: app/ui, Edit PDF in-place text editing
- Observed: After adding words in **Edit text**, the extra words wrapped onto
  the next line inside the automatically sized box. Dragging the corner handles
  did not widen the box; it scaled the glyphs while keeping the old wrap width.
- Expected: Adding words keeps them inline in the original font, and dragging a
  text block corner changes the wrap width so the same words can be held on one
  line without changing the font size.
- Root cause: `replace_run_text` reflowed at the old block width, and
  `resize_text_block` scaled `Tm`/`Tf` about the block origin.
- Fix: T-0393 added `pdfxi-edit::replace_text_block_inline`, which rebuilds the
  block to the page's right edge; text-block resize now changes the wrap width
  and reflows at the same font size (images still scale). Released in 0.1.8.
- Tests: `content_edit::tests::inline_replacement_extends_the_line_instead_of_wrapping`,
  `content_edit::tests::resize_text_block_reflows_at_the_new_width`,
  `ui::shell::edit_tool::tests::editing_text_extends_the_line_instead_of_wrapping`,
  `ui::shell::edit_tool::tests::resizing_a_text_block_reflows_the_reopened_text`,
  `tests::resized_text_reflows_and_image_renders_at_new_bounds`.
- Evidence: `docs/evidence/app/T-0393.md`,
  `docs/evidence/release/T-0394.md`; screenshots in
  `docs/evidence/release/T-0394/`.
- Installed check: 0.1.8 kept an appended `z` on one line (477.7 x 21.0 to
  490.3 x 21.0); a narrower drag reflowed to 251.4 x 71.2 on three lines, and
  widening restored 490.3 x 21.0 with the same font size.

## BUG-010 — Entering Edit text changes fonts and removes existing text highlights

- Reported: 2026-11-30
- Priority: P1
- Status: verified
- Fix task: T-0410
- Area: app/ui, Edit PDF text
- Observed: On a real estate-planning PDF that has yellow text highlights (e.g.
  "Net value for discussion purposes only" and a highlighted value cell),
  selecting the `Edit text` tool changes the rendered fonts/letter spacing and
  removes the highlights. The before capture shows the yellow highlights and the
  original typeface; the after capture shows plain, differently set text with no
  highlights.
- Expected: Merely entering the edit mode must not modify the document.
  Entering and leaving `Edit text` is non-destructive: existing
  highlight annotations, fonts, weights, sizes, spacing and colours are preserved
  until the user actually edits the text. Any re-render under the edit layer
  preserves the original font and the annotation overlays.
- Repro: Open the reported PDF, capture the page, select `Edit text`, capture
  again; compare the highlight annotations and glyph metrics.
- Acceptance: A deterministic test loads a fixture with a text highlight
  annotation plus body text, enters and leaves `Edit text`, and asserts the
  annotation set and rendered text metrics are unchanged; the installed 0.1.x
  build shows the same highlighted page before and after entering/leaving the
  mode. A save with no edit must be byte- or render-equivalent for the unedited
  page.
- Evidence: Fix evidence in `docs/evidence/ui/T-0410.md` (deterministic
  font/highlight regression tests, saved-file font check and the lane gate
  output). Original report: user-supplied before capture (highlighted) and after
  capture (no highlight) in the 2026-11-30 report.

## BUG-011 — Comment tool has no insertion cue, an unreadable box, no move and no select/delete

- Reported: 2026-11-30
- Priority: P1
- Status: verified
- Hands-on check: passed on installed 0.1.11 with real input on 2026-12-02, owner accepted the agent run as the human check; supersedes earlier pointer-SKIP scope notes (`docs/evidence/qa/TASK-038.md`).
- Scope: `fixed`, not `verified`. The installed 0.1.11 run
  (`docs/evidence/release/T-0415-installed.md`) passed the readable-note-label
  capture and the static checks, but the note select, drag, hover and `Delete`
  steps are SKIP with `pointer_input_unavailable` on this host. Those
  interactions are covered by the deterministic widget tests named below, not by
  an installed pointer pass (ADR 0015).
- Fix task: T-0411
- Area: app/ui, comments
- Observed: (a) Selecting `Comment` alone does nothing; the user must guess that
  a click on the page is required, and there is no cursor change or
  insertion-point preview. (b) Once inserted, the comment renders as a small
  yellow square with unreadable glyph marks, not a preview of the comment text,
  for short and long comments alike. (c) The comment cannot be dragged or moved
  on the page. (d) It cannot be selected for deletion in any apparent way;
  deletion seems possible only through Undo, which is unsafe when other edits
  happened after the comment.
- Expected: Selecting `Comment` shows a crosshair cursor and a ghost marker at
  the pointer so the insertion point is obvious; the placed comment shows
  readable text (or a legible preview/truncation with tooltip); the comment can
  be dragged to a new position; clicking it selects it with visible handles and
  `Delete` (plus a context-menu `Delete comment`) removes only that comment,
  independent of the undo history.
- Repro: Select `Comment`, observe no cue; click the page; type a short comment
  and a long comment; try to drag and to select/delete them.
- Acceptance: UI tests for cursor/ghost preview, readable short and long comment
  rendering, drag repositioning, click selection and targeted deletion without
  Undo; an installed-build check with both comment lengths and a screenshot of
  the selected state.
- Evidence: Fix evidence in `docs/evidence/ui/T-0411.md` (cursor/ghost preview,
  readable short and long comment rendering, drag, select and targeted delete
  tests plus the lane gate output). Original report: user-supplied screenshot of
  the yellow square comment box in the 2026-11-30 report.

## BUG-012 — Place signature has no insertion cue and cannot be moved after placement

- Reported: 2026-11-30
- Priority: P2
- Status: verified
- Hands-on check: passed on installed 0.1.11 with real input on 2026-12-02, owner accepted the agent run as the human check; supersedes earlier pointer-SKIP scope notes (`docs/evidence/qa/TASK-038.md`).
- Scope: `fixed`, not `verified`. The installed 0.1.11 run
  (`docs/evidence/release/T-0415-installed.md`) passed the Place-signature card
  and static checks, but the hover preview and click placement steps are SKIP
  with `pointer_input_unavailable` on this host. Those interactions are covered
  by the deterministic widget tests named below
  (`signature_preview_rect_clamps_at_all_four_edges`,
  `typed_and_drawn_click_placement_uses_the_pointer_rect_not_the_default`,
  `typed_click_placement_can_be_hit_tested_dragged_and_reopened`), not by an
  installed pointer pass (ADR 0015).
- Fix task: T-0412
- Area: app/ui, signatures
- Observed: Selecting `Place signature` gives no cursor change or preview of
  where the signature will land, and once placed the signature cannot be moved on
  the page.
- Expected: A stamp preview follows the cursor, clamped to the page, so the
  insertion point is explicit; after placement the signature is selectable and
  draggable (and deletable) like other page annotations.
- Repro: Select `Place signature`, move over the page, click to place, then try
  to drag the placed signature.
- Acceptance: UI tests for the pointer preview and post-placement drag;
  installed-build check with a screenshot of the preview and of a moved
  signature.
- Evidence: Fix evidence in `docs/evidence/ui/T-0412.md` (pointer-preview,
  click-placement and post-placement move/delete tests plus the lane gate
  output). Original report: user description in the 2026-11-30 report; it has no
  Place signature screenshot.

## BUG-013 — Top-bar `Sign` mislabels `Request signature`; dialog Close placement and cryptic fields

- Reported: 2026-11-30
- Priority: P2
- Status: verified
- Fix task: T-0413
- Area: app/ui, signature request
- Observed: The top-bar `Sign` button performs the same action as `Request
  signature` in the Tools panel, so the label is wrong and duplicates the Tools
  entry. In the resulting dialog the `Close` button sits in the middle of the
  dialog rather than at a conventional edge. The instructions are cryptic and
  brief, and field labels/acronyms such as `PKCS#12` and `PFX` are unexplained,
  so a first-time user cannot tell what to enter.
- Expected: One consistent name and placement (rename the top-bar action to
  `Request signature`, or make `Sign` a menu containing both `Place signature`
  and `Request signature`); `Close` at the top-right and/or bottom; a
  plain-language one-line purpose plus per-field help via an info affordance (i)
  or a Help link that explains PKCS#12/PFX, when to use each, and gives an
  example.
- Repro: Open the Tools panel and compare its `Request signature` entry with the
  top-bar `Sign` button; open the signature-request dialog and inspect the
  `Close` placement and the field labels.
- Acceptance: No duplicate action under two names; the dialog's Close control is
  at the top-right or bottom; every field has a short explanation reachable from
  the dialog; an installed-build screenshot of the reworked dialog and an
  accessibility check that the info controls are named.
- Notes: The Help link depends on BUG-014.
- Evidence: Fix evidence in `docs/evidence/ui/T-0413.md` (single `Request
  signature` entry point, dialog Close placement, per-field explanations and the
  named info controls plus the lane gate output). Original report: user
  description in the 2026-11-30 report.

## BUG-014 — Help has no `F1`, no per-dialog entry points and no task topics

- Reported: 2026-11-30
- Priority: P2
- Status: verified
- Fix task: T-0414
- Area: app/ui, help
- Observed: The Help window itself exists: the title bar has a Help control
  (`crates/pdfxi-app/src/shell/title_bar.rs:216-221`) that opens the PDFXI help
  window (`crates/pdfxi-app/src/shell/help.rs:24-56`) with Getting started,
  Keyboard shortcuts, Themes and Privacy sections plus `Open user guide`, and
  `docs/user-guide.html` covers Comments and review, Fill & Sign,
  Protect/redact/sanitize, and Signatures and certificates. The gaps are
  reachability and task focus: there is no `F1` shortcut, no Help control inside
  the complex dialogs (Comment, Place signature, Request signature, Edit text),
  and the Help window has no task-oriented topics or deep links for those
  workflows. A user in the Request signature dialog cannot reach the
  PKCS#12/PFX or certificate guidance without closing the dialog and browsing
  the guide.
- Expected: Keep the existing Help window and guide. Add `F1`; add a named
  Help/`?` control in each complex dialog that opens the matching topic or guide
  anchor; and add short task topics (or deep links) for comment placement, place
  signature, request signature, Edit text, forms and redaction.
- Repro: Launch pdfxi-ui and open the title-bar Help control; press `F1` and
  observe that nothing happens; open Comment, Place signature, Request
  signature and Edit text and look for a Help control or `?` that reaches the
  matching topic.
- Acceptance: `F1` opens the existing Help window; each listed dialog has a
  named Help control that reaches its topic or guide anchor; the Help window
  lists the task topics; an installed-build screenshot of one topic reached from
  a dialog.
- Notes: Extends the existing Help surface; this does not introduce a new Help
  subsystem. The BUG-013 Help link should point at the Request signature topic.
- Evidence: Fix evidence in `docs/evidence/ui/T-0414.md` (`F1`, named per-dialog
  Help controls, task topics and deep links plus the lane gate output). Original
  report: user request in the 2026-11-30 report.

## BUG-015 — Request signature card exceeds the window height at 1600x1000

- Reported: 2026-12-01
- Priority: P1
- Status: verified
- Fix task: T-0420
- Area: app/ui, signature request
- Observed: On the installed 0.1.11 build at 1600x1000 the Sign / Request
  signature card is about 1007 UI points tall. The card is a plain
  `egui::Window` with no vertical scroll area, so the top instruction text and
  the bottom `Close`/action row fall outside the window. The installed check had
  to grow the window to 1600x1690 to capture the whole card
  (`docs/evidence/release/T-0415/bug-013-request-signature.png`; the log line is
  `RESIZE window 1600x1690 to fit the Sign card`). A user at a normal window size
  cannot reach the top or the bottom controls.
- Expected: The card is bounded by the available window height and scrolls its
  content, with `Close` always reachable (a pinned bottom row or a visible
  title-bar close); no control is clipped at 1600x1000, 1280x800 or smaller.
- Repro: Open a document, choose `Request signature` (Tools panel or the command
  bar), and observe the clipped top and bottom of the card at 1600x1000.
- Acceptance: At 1600x1000 the card fits or scrolls with `Close` reachable; a
  widget test asserts the card's computed height is clamped to the screen and
  the Close control stays in the accessibility tree; an installed capture at
  1600x1000 shows the whole reachable card.
- Evidence: `docs/evidence/ui/T-0420.md` (bounded scrolling card body, pinned
  Close row, the kittest frame at 1600x1000 and the lane gate output) and the
  installed-check record `docs/evidence/release/T-0415-installed.md` — the PASS
  rows `Sign card window frame is inside the viewer client rect with no
  tolerance (card=(645,234)-(1335,1146) client=(190,190)-(1790,1190); margins
  top=44 px bottom=44 px)`, `Sign card top instruction and bottom Close are
  inside the viewer client with margin (content y=331..1123)` and `captured the
  Request signature card at 1600x1000 (no resize)
  (bug-013-request-signature.png)`. The earlier resize-to-1690 workaround is gone:
  the final run captures the whole reachable card at 1600x1000 with no resize.

## BUG-016 — Help task topics are below the viewport

- Reported: 2026-12-01
- Priority: P1
- Status: verified
- Fix task: T-0420
- Area: app/ui, help
- Observed: The Help window opens with Getting started, Keyboard shortcuts,
  Themes and the long Privacy paragraph above the fold, and the six task topics
  (`Task: edit text` through `Task: redact`) sit below the visible area at
  1600x1000. This host cannot send wheel input, so the installed check had to
  reach them through the `Request signature help` deep link, a close and reopen
  of the title-bar Help (egui keeps the scroll position and the collapsible
  headers) and collapsing an expanded header; the resulting
  `docs/evidence/release/T-0415/bug-014-help-topics.png` shows the six topics
  only in that scrolled state, with the top of the Privacy section clipped. A
  user who opens Help does not see that the task topics exist.
- Expected: Task topics are visible on opening (or the window visibly scrolls
  and is obviously scrollable), Privacy is collapsed or shortened, and every
  topic is reachable without resizing the window or hunting for a scrollbar.
- Repro: Open Help at 1600x1000 and look for `Task: edit text`.
- Acceptance: At 1600x1000 the Help window shows the task topics on open, or
  scrolls with a visible scrollbar; a widget test asserts the task-topic list is
  visible within the bounded window; an installed capture shows the topics
  without first resizing the window.
- Evidence: `docs/evidence/ui/T-0420.md` (task topics moved above the fold,
  Privacy collapsed, screen-derived scroll height, the kittest check at
  1600x1000 and the lane gate output) and the installed-check record
  `docs/evidence/release/T-0415-installed.md` — the PASS rows `Help lists all six
  task topics`, `Help task topics are inside the visible window on open at
  1600x1000 (six topics y=880..1179 inside help window y=595..1344 and viewer
  y=418..1418)` and `captured the Help window with its task topics on open (no
  scrolling or resizing) (bug-014-help-topics.png)`. The earlier deep-link,
  close-and-reopen workaround is gone: the final run shows the topics on open.

## BUG-017 — Top-bar `Request signature` dispatches the certificate-signing command

- Reported: 2026-12-01
- Priority: blocker (P0)
- Status: verified
- Fix task: T-0430
- Fix evidence: `docs/evidence/ui/T-0430.md` (red/green regression tests, geometry or fixture tables and the lane gate output)
- Area: app/ui, signing
- Observed: The top command bar's `Request signature` control dispatches
  `AppCommand::Sign`, the certificate-signing command, so one click can
  certificate-sign the document or open the PFX/passphrase prompt instead of
  opening a signature request. It carries the same label as the Tools panel
  `Request signature` row but performs a different action, so two controls with
  one name do two different things.
- Expected: The top-bar control dispatches `RequestSignature` only. `Sign`
  stays the Sign card's own button, and no other control reaches certificate
  signing.
- Acceptance: A regression test with an identity loaded clicks the top-bar
  control, asserts the dispatched command is `RequestSignature`, that
  `start_signing`/certificate signing is not reached, and that the document
  revision count and dirty flag are unchanged; the test fails without the fix.
- Evidence: Opus 5.5 review item 1 of 24 (2026-12-01) against the installed
  0.1.11 build; installed record `docs/evidence/release/T-0415-installed.md`.

## BUG-018 — Canvas input ignores egui layer occlusion

- Reported: 2026-12-01
- Priority: blocker (P0)
- Status: verified
- Hands-on check: passed on installed 0.1.11 with real input on 2026-12-02, owner accepted the agent run as the human check; supersedes earlier pointer-SKIP scope notes (`docs/evidence/qa/TASK-038.md`).
- Fix task: T-0430
- Fix evidence: `docs/evidence/ui/T-0430.md` (red/green regression tests, geometry or fixture tables and the lane gate output)
- Scope: `fixed`, not `verified`. The installed 0.1.11 run
  (`docs/evidence/release/T-0415-installed.md`) passed the static and
  `layer_id_at` checks, but a press inside a card is a pointer interaction and
  is not exercised on this host; the coverage is the two deterministic kittest
  tests named below (ADR 0015). The `layer_id_at` gate also does not see panels
  or the bottom bar — that residue is BUG-032.
- Area: app/ui, canvas input
- Observed: The canvas processes raw pointer presses, hovers and drags without
  checking whether the canvas layer owns the pointer. A click or drag inside the
  Help window, the Sign card or another card drawn over the page still places
  signatures, selects and drags comments, and shows the crosshair and ghost
  preview behind the card.
- Expected: Every canvas input branch (hover preview, press, drag, selection,
  placement) requires the canvas layer to own the pointer. When an overlay card
  is on top, the card receives the input and the canvas does nothing.
- Acceptance: A kittest with the Help window (and the Sign card) over the page:
  press, release and drag at a page position inside the card create no
  annotation, select nothing and show no crosshair or ghost; the same gesture
  with the card closed still works. The test fails without the fix.
- Evidence: Opus 5.5 review item 2 of 24 (2026-12-01) against the installed
  0.1.11 build; installed record `docs/evidence/release/T-0415-installed.md`.

## BUG-019 — Replies are independent notes instead of one thread

- Reported: 2026-12-01
- Priority: major (P1)
- Status: verified
- Hands-on check: passed on installed 0.1.11 with real input on 2026-12-02, owner accepted the agent run as the human check; supersedes earlier pointer-SKIP scope notes (`docs/evidence/qa/TASK-038.md`).
- Fix task: T-0431
- Fix evidence: `docs/evidence/ui/T-0431.md` (red/green regression tests, geometry or fixture tables and the lane gate output)
- Scope: `fixed`, not `verified`. The installed run passed the one-label-per-
  thread capture and the static checks, but the reply hit, drag and `Delete`
  behaviours are not exercised on this host (`pointer_input_unavailable`), so the
  coverage is
  `ui::shell::comments::integration_tests::thread_root_owns_the_hit_test_label_drag_and_delete`
  and `...::reply_resolve_and_delete_follow_the_badge` plus the library
  `tests/annotations.rs::thread_replies_and_popup_move_with_the_root_and_delete_together`
  (ADR 0015).
- Area: app/ui, comments
- Observed: Replies are rendered and hit-tested as independent notes. Their
  labels overlap at the parent's rect (the installed capture shows the composite
  label where root and reply draw on top of each other), hit-testing at a reply
  returns the reply, dragging a reply moves it out of the thread and leaves the
  root behind, and `Delete` removes only the reply.
- Expected: The thread root is the only handle. A thread draws one label, a
  reply hit-test returns the root, replies move with the root, and `Delete`
  removes the whole thread (or is refused for a reply with a typed error) rather
  than detaching it.
- Acceptance: A root+reply test asserts one label per thread, that a hit-test
  over the reply rect returns the root, that a drag moves root and reply
  together by the same delta, and that delete removes the thread or is refused
  without leaving an orphan reply; the test fails without the fix.
- Evidence: Opus 5.5 review item 3 of 24 (2026-12-01) against the installed
  0.1.11 build, including its installed capture of the composite label;
  installed record `docs/evidence/release/T-0415-installed.md`.

## BUG-020 — Annotations are keyed by `/NM`, which may be missing or duplicated

- Reported: 2026-12-01
- Priority: major (P1)
- Status: verified
- Hands-on check: passed on the installed build by the human-tester agent with real input, 2026-12-02 (`docs/evidence/qa/T-0467.md` on 0.1.12, `docs/evidence/qa/T-0471.md` on 0.1.13).
- Fix task: T-0431
- Fix evidence: `docs/evidence/ui/T-0431.md` (red/green regression tests, geometry or fixture tables and the lane gate output)
- Scope: `fixed`, not `verified`. The installed run passed the static checks
  only; the select, move and delete interactions are not exercised on this host
  (`pointer_input_unavailable`), so the coverage is
  `...::nm_less_annotations_select_move_and_delete_independently`,
  `...::a_duplicated_nm_moves_the_clicked_object_not_the_first_match` and the
  library `tests/annotations.rs` equivalents (ADR 0015).
- Area: app/ui, annotations
- Observed: Annotations are keyed by the `/NM` name string. `/NM` is optional
  and not unique in real files. Every marker without `/NM` collapses into one
  key, so all of them select and move together; move and delete then return
  `AnnotationNotFound`. With duplicate `/NM` values the topmost marker is hit
  but the first one in the list is moved.
- Expected: Key annotations by `AnnotationView::object` (`ObjectId`), which is
  stable per object; `/NM` is used only as display text or for serialization
  compatibility.
- Acceptance: Tests for both cases: two `/NM`-less annotations get distinct keys
  and move/delete independently without `AnnotationNotFound`; two annotations
  with the same `/NM` move/delete the one that was hit. Both fail without the
  fix.
- Evidence: Opus 5.5 review item 4 of 24 (2026-12-01) against the installed
  0.1.11 build; installed record `docs/evidence/release/T-0415-installed.md`.

## BUG-021 — A click on a note writes a move revision

- Reported: 2026-12-01
- Priority: major (P1)
- Status: verified
- Hands-on check: passed on installed 0.1.11 with real input on 2026-12-02, owner accepted the agent run as the human check; supersedes earlier pointer-SKIP scope notes (`docs/evidence/qa/TASK-038.md`).
- Fix task: T-0431
- Fix evidence: `docs/evidence/ui/T-0431.md` (red/green regression tests, geometry or fixture tables and the lane gate output)
- Scope: `fixed`, not `verified`. The click-versus-drag threshold is a pointer
  behaviour and is not exercised on this host (`pointer_input_unavailable`); the
  coverage is
  `...::a_one_point_screen_wiggle_selects_without_moving` (ADR 0015).
- Area: app/ui, annotations, drag
- Observed: The drag threshold is 0.5 PDF pt, about 0.75 px at 150% scale, so
  ordinary pointer jitter during a click exceeds it. A normal click on a note
  therefore appends a move revision and dirties the document, even though the
  user only selected it.
- Expected: Click versus drag is decided in screen space with egui's drag
  tolerance (about 6 pt) or `Response::dragged`, not in page units. A click
  selects only, writes no revision and leaves the document clean; a drag that
  passes the tolerance moves once.
- Acceptance: A test presses and releases with sub-tolerance travel and asserts
  the revision count and dirty flag are unchanged, then travels beyond the
  tolerance and asserts exactly one move revision; it fails without the fix.
- Evidence: Opus 5.5 review item 5 of 24 (2026-12-01) against the installed
  0.1.11 build; installed record `docs/evidence/release/T-0415-installed.md`.

## BUG-022 — Locked, ReadOnly and hidden annotations can be moved or deleted

- Reported: 2026-12-01
- Priority: major (P1)
- Status: verified
- Hands-on check: passed on the installed build by the human-tester agent with real input, 2026-12-02 (`docs/evidence/qa/T-0467.md` on 0.1.12, `docs/evidence/qa/T-0471.md` on 0.1.13).
- Fix task: T-0431
- Fix evidence: `docs/evidence/ui/T-0431.md` (red/green regression tests, geometry or fixture tables and the lane gate output)
- Scope: `fixed`, not `verified`, and narrower than the entry first claimed.
  The installed run passed the static checks; the locked, read-only, hidden and
  signed-appearance drag/delete behaviours are not exercised on this host
  (`pointer_input_unavailable`), so the coverage is
  `...::locked_and_read_only_annotations_refuse_drag_and_delete_with_a_status`,
  `...::hidden_and_no_view_annotations_are_neither_labeled_nor_hit_tested`,
  `...::a_signed_document_locks_its_appearance_against_drag_and_delete` and the
  library `tests/annotations.rs` equivalents (ADR 0015). The lock is written
  when a note is created, so **only newly signed files are protected**: a
  `pdfxi-signature-N` note written by an older build has no `/F` Locked flag and
  stays movable (TASK-037).
- Area: app/ui, annotations, signatures
- Observed: The `/F` Locked (128) and ReadOnly (64) flags are not consulted, and
  Hidden/NoView annotations are still hit-tested. The certificate-signing
  appearance, a `pdfxi-signature-N` Text note, can be dragged or deleted after
  signing, which breaks the visible signed badge and no longer matches the
  certificate.
- Expected: Hidden and NoView annotations are skipped by hit-testing and
  rendering; move and delete on Locked or ReadOnly annotations are refused with
  a typed error; the signature appearance note is locked so it cannot be moved
  or deleted.
- Acceptance: A negative test on a signed fixture moves and deletes the
  `pdfxi-signature-N` note and a Locked/ReadOnly annotation, asserts the typed
  refusal and an unchanged saved file, and asserts a Hidden/NoView annotation is
  not hit-tested; it fails without the fix.
- Evidence: Opus 5.5 review item 6 of 24 (2026-12-01) against the installed
  0.1.11 build; installed record `docs/evidence/release/T-0415-installed.md`.

## BUG-023 — A press on a comment also starts text selection and reaches a form widget

- Reported: 2026-12-01
- Priority: major (P1)
- Status: verified
- Hands-on check: passed on the installed build by the human-tester agent with real input, 2026-12-02 (`docs/evidence/qa/T-0467.md` on 0.1.12, `docs/evidence/qa/T-0471.md` on 0.1.13).
- Fix task: T-0431
- Fix evidence: `docs/evidence/ui/T-0431.md` (red/green regression tests, geometry or fixture tables and the lane gate output)
- Scope: `fixed`, not `verified`. A comment press is a pointer behaviour and is
  not exercised on this host (`pointer_input_unavailable`); the coverage is
  `...::a_comment_press_does_not_start_text_selection_under_it` and
  `...::a_comment_press_over_a_form_field_does_not_toggle_the_widget`
  (ADR 0015).
- Area: app/ui, canvas input, comments
- Observed: A press on a comment also starts text selection on the text beneath
  it and reaches the form widget under the comment, so a comment placed over a
  form field can focus or toggle that field. `press_held` currently protects
  only the signature card.
- Expected: The comment hit-test owns the press: the comment consumes the
  pointer, text selection does not start, and form widgets are suppressed until
  the button is released.
- Acceptance: A canvas-level kittest with a comment over a text run and a form
  field: press, drag and release on the comment select or move only the comment,
  the text selection range is unchanged, and the widget is neither focused nor
  toggled; it fails without the fix.
- Evidence: Opus 5.5 review item 7 of 24 (2026-12-01) against the installed
  0.1.11 build; installed record `docs/evidence/release/T-0415-installed.md`.

## BUG-024 — Comment and signature mapping assumes an unrotated page at the origin

- Reported: 2026-12-01
- Priority: major (P1)
- Status: verified
- Hands-on check: passed on installed 0.1.11 with real input on 2026-12-02, owner accepted the agent run as the human check; supersedes earlier pointer-SKIP scope notes (`docs/evidence/qa/TASK-038.md`).
- Fix task: T-0432
- Fix evidence: `docs/evidence/ui/T-0432.md` (red/green regression tests, geometry or fixture tables and the lane gate output)
- Scope: `fixed`, not `verified`. The page mapping is exercised by deterministic
  tests only; placement is a pointer behaviour and is not exercised on this host
  (`pointer_input_unavailable`), so the coverage is
  `page_mapping_round_trips_with_an_offset_media_box`,
  `note_ghost_and_saved_note_rect_match_on_a_offset_media_box`,
  `a_canvas_click_places_the_typed_signature_under_the_rotated_offset_pointer`
  and `signature_preview_clamps_at_the_offset_media_edges` (ADR 0015). The fix
  maps the MediaBox origin and `/Rotate`; the CropBox origin and the raw drag
  preview are still wrong and are BUG-034.
- Area: app/ui, page/canvas mapping
- Observed: The annotation mapping uses `height - y_down`, clamps against
  absolute MediaBox coordinates and uses `-rect.x0()`, which assumes an
  unrotated page whose MediaBox starts at the origin. Tests cover only rotation
  0, zoom 1 and a `[0 0 612 792]` page, so a rotated page or an offset MediaBox
  places previews, ghosts and hit rects in the wrong place.
- Expected: One shared inverse of `page_rect_to_canvas` accounts for the media
  origin and `/Rotate`; previews, ghosts, clamps and hit-testing all use that
  inverse so every surface agrees.
- Acceptance: Tests at zoom other than 1, `/Rotate` 90 (and 180/270 if cheap)
  and an offset MediaBox: page-to-canvas round-trips within tolerance, and the
  drag preview, note ghost and clamp match the hit rect; the tests fail without
  the fix.
- Evidence: Opus 5.5 review item 8 of 24 (2026-12-01) against the installed
  0.1.11 build; installed record `docs/evidence/release/T-0415-installed.md`.

## BUG-025 — The auto-OCR content gate fails open on inline images

- Reported: 2026-12-01
- Priority: major (P1)
- Status: verified
- Fix task: T-0433
- Fix evidence: `docs/evidence/ui/T-0433.md` (red/green regression tests, geometry or fixture tables and the lane gate output)
- Area: core, auto-OCR content gate
- Observed: `skip_inline_image` accepts `EI` only when it is preceded by
  whitespace and jumps to the end of the stream when `ID`/`EI` is absent. Data
  ending `~>EI` or `>EI`, or a `BI` without `ID`, therefore hides the operators
  that follow it, including `re f` and `sh`. The gate then reports no
  replaceable content and the auto-OCR step is skipped instead of run.
- Expected: The scan computes the inline-image data length per the specification
  and stops at the true `EI`, or treats an unterminated or ambiguous image as
  `HasReplaceableContent` (fail closed). It never jumps to the end of the stream
  in a way that swallows later operators.
- Acceptance: Negative tests for a page whose inline-image data ends `~>EI` and
  `>EI`, and for `BI` without `ID`, each followed by `re f` or `sh`, still
  report replaceable content; a page whose only paint is `Do` on an /Image
  XObject still reports none, so the BUG-003 scan path is preserved. The tests
  fail without the fix. Superseded clause: "a well-formed inline image alone
  still reports none" was replaced by the conservative rule actually shipped in
  T-0433 — every `BI` operator refuses automatic OCR, because no inline image is
  skipped and one explicit `Make page editable` click is required instead.
- Evidence: Opus 5.5 review item 9 of 24 (2026-12-01) against the installed
  0.1.11 build; installed record `docs/evidence/release/T-0415-installed.md`.

## BUG-026 — The 150% card-fit check measures the wrong space and keeps a tolerance

- Reported: 2026-12-01
- Priority: major (P1)
- Status: verified
- Fix task: T-0434
- Fix evidence: `docs/evidence/ui/T-0434.md` (red/green regression tests, geometry or fixture tables and the lane gate output)
- Area: qa / release, layout checks
- Observed: At 150% scale a 1600x1000 px window is about 1067x667 pt. The card
  cap subtracts 48 pt but not the roughly 48 pt title bar, so the frame measures
  1006 px in a 1000 px client and passes only inside the 8 px tolerance. The
  kittests run at 1600x1000 points rather than the scaled size, and the scroll
  test checks the screen rather than the clip rect. The installed scroll
  execution is a SKIP, so no installed run exercises it.
- Expected: The cap subtracts the window chrome, the test runs at about
  1067x667 pt, the assertion is against the clip rect with no tolerance, and a
  pre-fix red run is recorded next to the green one. The installed scroll check
  executes rather than skipping, or the skip is justified with a named host
  limitation.
- Acceptance: A kittest at about 1067x667 pt asserts the card bottom is within
  the clip rect exactly (tolerance removed) and `Close` is visible; the same
  test fails on the pre-fix cap and the red output is pasted as evidence; the
  installed record shows the scroll step executed or names the blocker.
- Evidence: Opus 5.5 review item 10 of 24 (2026-12-01) against the installed
  0.1.11 build; installed record `docs/evidence/release/T-0415-installed.md`
  (the 1600x1000 rows and the scroll SKIP).

## BUG-027 — The installed BUG-010 check cannot distinguish 0.1.11 from 0.1.10

- Reported: 2026-12-01
- Priority: major (P1)
- Status: verified
- Fix task: T-0434
- Fix evidence: `docs/evidence/ui/T-0434.md` (red/green regression tests, geometry or fixture tables and the lane gate output)
- Area: qa / release, installed verification
- Observed: The installed BUG-010 check uses `annotated.pdf`, which already has
  page text and annotation highlights. The old version's content gate therefore
  never ran OCR, so the check would pass on both 0.1.11 and 0.1.10 and proves
  nothing about the fix. In the capture the Edit card also covers the
  highlights, so the visual comparison is inconclusive.
- Expected: The installed run includes the Form XObject-text fixture and the
  vector-highlight fixture, so the OCR gate is forced and version-specific, and
  the capture is framed so the highlights are not hidden by the card.
- Acceptance: The installed run executes both fixtures; 0.1.10 (or the pre-fix
  build) shows the failing/old behavior and 0.1.11 passes, with both outputs
  recorded; the captures show the highlights unobscured. A test asserts the
  fixtures really exercise the gate.
- Evidence: Opus 5.5 review item 11 of 24 (2026-12-01) against the installed
  0.1.11 build; installed record `docs/evidence/release/T-0415-installed.md`
  (the BUG-010 row and `bug-011-note-preview.png`).

## TASK-028 — Tracker and feature-fragment cleanup for the installed re-check

- Reported: 2026-12-01
- Priority: major (P1), process
- Status: verified
- Fix task: T-0434
- Area: process, tracker / features
- Observed: The lane feature fragments are unapplied, so
  `orchestration/feature-updates/` and `docs/features.toml` disagree. The
  tracker header still says the installed re-check is pending. The BUG-015 and
  BUG-016 evidence cites the resize and deep-link workarounds that T-0420
  removed, and their Observed fields point at captures that have since been
  overwritten, so a reader cannot reproduce the before-state.
- Expected: Apply the fragments, correct the header, update the BUG-015/016
  evidence citations, and either retain the before-state captures or describe
  the before-state explicitly in the entry.
- Acceptance: `cargo xtask features apply --clean` and `cargo xtask features
  verify` pass with no unapplied fragment for a closed task; the header matches
  the tracker it describes; every BUG-015/016 evidence path exists and supports
  the claim, or the removed artifact is described. A reviewer can follow each
  citation.
- Evidence: Opus 5.5 review item 12 of 24 (2026-12-01) against the installed
  0.1.11 build; installed record `docs/evidence/release/T-0415-installed.md`.

## TASK-029 — Remaining Opus minor corrections (13-24)

- Reported: 2026-12-01
- Priority: major (P1), process
- Status: verified
- Fix task: T-0434
- Area: process, review corrections
- Observed: The Opus 5.5 review recorded these minor corrections, grouped as
  reported:
  - Indirect `/QuadPoints`, `/Vertices`, `/L` and `/CL` are silently skipped and
    should be treated as malformed; there is no PDF 2.0 `/Path` or MediaBox
    check and no malformed-input tests for them.
  - The drag preview is unclamped and the note ghost is anchored top-left
    instead of bottom-left, so it jumps at the page edge and on placement.
  - `Delete` acts on a stale or off-screen selection, removing an annotation the
    user can no longer see.
  - Tooltips have no length bound or delay, and off-screen annotations are not
    culled.
  - Always-on labels cover body text at normal zoom.
  - The default Type mode is unarmed, and image-mode annotations cannot be
    dragged; neither is documented.
  - The help topic survives `CloseHelp` and closing the presentation, so the
    next open resumes an unexpected topic.
  - The card is still titled `Sign`, and the labelled-bar threshold is 1300 pt.
  - The refusal status names the hidden `Make page editable` control.
  - The content tokenizer clones XObjects and runs extraction on the UI thread.
  - Tests are weak: `Form Do` is never isolated, helpers assert constants only,
    and the duplicate-topic-id test is duplicated.
  - Evidence capture times are missing and 12 of 41 checks are non-behavior
    passes; T-0411/T-0412 and the status bars contain absolute repository paths.
- Expected: Each correction is fixed or explicitly deferred with a reason: fail
  closed on malformed annotation geometry with tests; clamp previews and anchor
  the ghost consistently; clear or scope `Delete` to a visible selection; bound
  tooltips and cull off-screen annotations; make labels hover- or
  selection-scoped; document and arm the Type mode and image-mode drag; reset
  the help topic; retitle the card and justify the bar threshold; name a visible
  control in refusal status; move tokenization off the UI thread and stop
  cloning XObjects; strengthen the named tests; record capture timestamps and
  replace non-behavior passes with behavioral ones; and remove absolute paths.
- Acceptance: Each listed correction has a test or a documented deferral with a
  reason; no non-behavior check remains counted as a pass; no absolute repository
  path remains in evidence or status text; the full list is closed or carried
  into a named follow-up task.
- Evidence: Opus 5.5 review items 13-24 of 24 (2026-12-01) against the installed
  0.1.11 build; installed record `docs/evidence/release/T-0415-installed.md`.

## BUG-030 — The installed Sign card's pinned footer overlapped the scroll-body Sign button

- Reported: 2026-12-01
- Priority: P1
- Status: verified
- Fix task: T-0438
- Area: app/ui, signature request
- Observed: On the first installed 0.1.11 build at 150% scaling the Sign card's
  pinned `Close` footer overlapped the scroll-body `Sign` button by 3 px. The
  installed check printed `FAIL Sign card Close shares the Sign row (close
  top=1110 < sign bottom=1185)` while the frame, clip and control-count checks
  passed. The card body was sized from a fixed 200-point chrome constant and the
  footer was laid out below the body clip, so the last body control's UI
  Automation rect extended under `Close`.
- Expected: The body clip ends above the pinned footer, the footer height is
  measured from what egui lays out, and the last body control scrolls fully
  clear of it, so `close top >= sign bottom` holds wherever the button is fully
  visible.
- Acceptance: At 1600x1000 and at the 1067x667-point 150% client the body clip
  ends above the footer and a fully visible `Sign` never overlaps `Close`; the
  new widget tests fail on the unmeasured body; the installed check reports the
  row assertion passing.
- Evidence: `docs/evidence/ui/T-0438.md` (measured footer
  `sign_card_footer_height`, body = available − footer − 12 pt inset, recorded
  `footer_rect`, red/green output and the geometry tables) and
  `docs/evidence/release/T-0415-installed.md` (PASS
  `Sign card Close is below the Sign button, not in its row at logical
  1600x1000 (close top=1698 >= sign bottom=1250; clearance 448 px)`).
- Notes: The T-0438 lane fragment labels this defect `BUG-028`, its working
  label; BUG-028 and BUG-029 are the process tasks recorded above as TASK-028
  and TASK-029, so this entry keeps the tracker ID BUG-030.

## TASK-031 — The installed Close/Sign row assertion measured a scrolled-out button

- Reported: 2026-12-01
- Priority: P2
- Status: verified
- Fix task: T-0441
- Area: qa / release, installed verification
- Observed: The installed check's `Close`-vs-`Sign` row assertion read the two
  UI Automation rects at the host's 1600x1000-pixel window, which at 150%
  scaling is a 1067x667-point client. At that height the `Sign` button opens
  below the fold, and egui hands AccessKit the button's layout rect even while
  it is scrolled out of the body clip, so the assertion measured the scroll
  position rather than the card's row layout. Resizing an already-open card does
  not help: `egui::Window` remembers the size it was first shown at and
  `max_height` only caps growth, so the card stayed 690x912 px after a resize to
  2400x1500.
- Expected: The strict 1600x1000-pixel frame and clip checks stay as they are,
  and the row assertion runs at logical 1600x1000 points on a first open at that
  size, with the frame re-asserted there.
- Acceptance: The run exits 0 with no FAIL; the frame is inside the client with
  no tolerance at both sizes; `Close top >= Sign bottom` holds at logical
  1600x1000.
- Evidence: `orchestration/tasks/T-0441.json` and
  `docs/evidence/release/T-0415-installed.md` (two-size rationale, frame margins
  44/44 px at both sizes, `close top=1698 >= sign bottom=1250` = 448 px / 298.7
  points of clearance, script SHA-256
  `C7DE08E247F6892242ACC49467035B2212BC0493F5AC3DA23CD354BCC46B163D`, final run
  65 PASS / 0 FAIL / 4 SKIP).
- Notes: Artifact of the measurement, not a product defect; no assertion was
  weakened and no tolerance was added.

## BUG-032 — Canvas input is not gated to the visible canvas

- Reported: 2026-12-01
- Priority: blocker (P0)
- Status: verified
- Hands-on check: passed on the installed build by the human-tester agent with real input, 2026-12-02 (`docs/evidence/qa/T-0467.md` on 0.1.12, `docs/evidence/qa/T-0471.md` on 0.1.13).
- Fix task: T-0443
- Area: app/ui, canvas input
- Observed: Canvas input is gated only by `layer_id_at`, which reports egui
  areas and windows but not panels or the bottom bar. The toolbars, the side
  panels and the bottom bar are painted on the same background layer as the
  canvas, so a press over the bottom bar, the command bar or the page
  thumbnails passes the gate. With no clip check, the press is mapped through
  the page transform and lands outside the visible viewport on a hidden part of
  the page: with placement armed it places an invisible signature and closes the
  card, the crosshair is painted over the panels, and a hidden note can be
  selected and deleted. T-0430's residual-risk note recorded that these
  positions read as canvas-owned and called it harmless "because canvas input
  only runs inside the canvas content rect"; that assumption is the defect.
- Expected: A canvas `ui.interact`/clip-rect gate rejects every press outside the
  visible canvas rect, whatever panel or bar owns the position, so no press
  reaches placement, hit-testing, drag or `Delete` outside the canvas.
- Repro: On the installed build, choose `Place signature` and click the bottom
  bar, the command bar or a page thumbnail; the card closes with no visible
  stamp. With a note placed outside the scrolled viewport, click a panel at its
  mapped position and the note is selected.
- Acceptance: A canvas-level gate that combines `ui.interact` on the canvas clip
  rect with the layer check; a real-UI test clicking the bottom bar, the command
  bar and a thumbnail places nothing, selects nothing and paints no crosshair,
  and the same page point inside the canvas still places; the test fails without
  the gate.
- Evidence: Opus confirmation review of the installed 0.1.11 build (2026-12-01,
  REVISE) and `docs/evidence/release/T-0415-installed.md`; the failed assumption
  is in `docs/evidence/ui/T-0430.md` (Residual risk, "Panels are not `egui`
  areas"). Fix and red/green tests: `docs/evidence/ui/T-0443.md`. Follow-up
  regression: T-0453 removed the unnamed `Custom` canvas node that the first gate
  added and kept the clip-and-layer containment (`docs/evidence/ui/T-0453.md`).
  Installed 0.1.11 re-check pending under T-0457.

## BUG-033 — Comments panel and thread popup still act by `/NM`

- Reported: 2026-12-01
- Priority: major (P1)
- Status: verified
- Hands-on check: passed on the installed build by the human-tester agent with real input, 2026-12-02 (`docs/evidence/qa/T-0467.md` on 0.1.12, `docs/evidence/qa/T-0471.md` on 0.1.13).
- Fix task: T-0444
- Area: app/ui, comments
- Observed: T-0431 moved the canvas path to `ObjectId`, but the Comments panel
  and the thread popup still dispatch by `/NM`: `Open`, `Resolved`, `Delete`,
  `Reply` and `Edit` send the name string, and `delete_annotation` takes the
  first annotation whose `/NM` matches. `/NM` is optional and not unique, so on a
  thread with a missing name nothing resolves, and with duplicate names the
  panel deletes or edits the first same-named thread instead of the one the
  user clicked.
- Expected: The panel and popup carry `ObjectId` end to end, resolve the thread
  root for reply/edit/delete, and never fall back to a name string.
- Repro: Open a document with two annotations that share `/NM` (and one
  without), open the Comments panel, and delete the second; the first is
  removed.
- Acceptance: Panel and popup actions take `ObjectId`; tests with a `/NM`-less
  annotation and with two duplicate `/NM` annotations assert that
  open/resolved/delete/reply/edit act on the clicked thread only, and that no
  path calls the name-based `delete_annotation`; the tests fail without the
  change.
- Evidence: Opus confirmation review of the installed 0.1.11 build (2026-12-01,
  REVISE) and `docs/evidence/release/T-0415-installed.md`. Fix and red/green
  tests: `docs/evidence/ui/T-0444.md`. Follow-up regression: T-0454 scopes the
  reply-row `Delete`/`Resolved` actions to the reply object instead of the thread
  root (`docs/evidence/ui/T-0454.md`). Installed 0.1.11 re-check pending under
  T-0457.

## BUG-034 — Mapping uses the MediaBox origin while the page size is the CropBox

- Reported: 2026-12-01
- Priority: major (P1)
- Status: verified
- Hands-on check: passed on the installed build by the human-tester agent with real input, 2026-12-02 (`docs/evidence/qa/T-0467.md` on 0.1.12, `docs/evidence/qa/T-0471.md` on 0.1.13).
- Fix task: T-0445
- Area: app/ui, page/canvas mapping
- Observed: T-0432 maps against the MediaBox, but the canvas page size comes
  from PDFium, which reports the CropBox, and the page's own intrinsic `/Rotate`
  swaps width and height. On a cropped page the crop offset is therefore added
  twice or not at all, so comments and signatures land offset from the pointer,
  and the clamps use the wrong rectangle. The drag preview also applies the raw
  pointer delta while the release is clamped, so the preview and the committed
  annotation disagree at the page edge.
- Expected: One origin computed from the CropBox intersected with the MediaBox,
  plus the page's own `/Rotate`, feeds the mapping, the clamps, the preview and
  the committed rect; the preview shows the clamped delta.
- Repro: Open a page whose `/CropBox` is inset from its `/MediaBox`, place a
  signature near a crop edge, and compare the preview with the committed stamp;
  repeat with `/Rotate 90`.
- Acceptance: Tests on a real CropBox inset and on `/Rotate 90` assert the
  canvas rect, the ghost and the committed `/Rect` agree within tolerance at
  zoom 1 and 1.75, and that the drag preview at the page edge equals the clamped
  committed position; the tests fail without the change.
- Evidence: Opus confirmation review of the installed 0.1.11 build (2026-12-01,
  REVISE) and `docs/evidence/release/T-0415-installed.md`; the MediaBox-only
  mapping is `docs/evidence/ui/T-0432.md`. Fix and red/green tests:
  `docs/evidence/ui/T-0445.md`. Follow-up regressions: T-0453 routes text
  selection and redaction through the same CropBox/rotation frame
  (`docs/evidence/ui/T-0453.md`), and T-0454 moves the drag preview's PDF
  rectangle before mapping and gives reopened notes unique `/NM` names
  (`docs/evidence/ui/T-0454.md`). Installed 0.1.11 re-check pending under T-0457.
- Residual (documented, not fixed by T-0445):
  - A page `/UserUnit` other than 1 may scale PDFium's reported points; the
    mapping uses the reported point size and does not multiply by `/UserUnit`.
    No shipped fixture sets it, and this stays a documented limit for the
    installed re-check.
  - `crates/pdfxi-app/src/shell/signing.rs` and
    `crates/pdfxi-app/src/shell/forms.rs` are outside T-0445's `owns`; their
    page-extent display blocks still use the old MediaBox-only extent and need a
    follow-up owner to adopt `page_display_frame`.

## BUG-035 — `Request signature` opens with the form below the fold

- Reported: 2026-12-01
- Priority: major (P1)
- Status: verified
- Hands-on check: passed on installed 0.1.11 with real input on 2026-12-02, owner accepted the agent run as the human check; supersedes earlier pointer-SKIP scope notes (`docs/evidence/qa/TASK-038.md`).
- Fix task: T-0446
- Area: app/ui, signature request
- Observed: On the installed build `Request signature` opens the card with its
  request form below the fold and no visible scrollbar. The status line says
  `Signature request: type the recipient, then Send request`, but the recipient
  field is not on screen, so the instruction names a control the user cannot see
  and the card looks complete while it is not.
- Expected: On open the card scrolls to and focuses `Recipient email`, so the
  field the status names is visible and ready for typing.
- Repro: Open a document, choose `Request signature` at 1067x667 points and look
  for the recipient field.
- Acceptance: On open the recipient field is scrolled into view and focused; a
  widget test at 1067x667 asserts its rect is inside the card body clip and the
  focus is on it; the test fails without the change.
- Evidence: Opus confirmation review of the installed 0.1.11 build (2026-12-01,
  REVISE) and `docs/evidence/release/T-0415-installed.md`. Fix and red/green
  tests: `docs/evidence/ui/T-0446.md`. Follow-up regression: T-0454 re-arms the
  one-shot scroll and focus when `Request signature` is chosen with the card
  already open, so `Recipient email` is focused (`docs/evidence/ui/T-0454.md`).
  Installed 0.1.11 re-check pending under T-0457.

## TASK-036 — Premature `verified` promotion and inconsistent pointer verification

- Reported: 2026-12-01
- Priority: major (P1), process
- Status: fixed
- Fix task: T-0447
- Area: process, tracker
- Observed: BUG-017..BUG-027 were promoted to `verified` before the reviewer
  signed off, and the pointer behaviours were treated inconsistently: BUG-011
  and BUG-012 stayed `fixed` with a `pointer_input_unavailable` scope note for
  exactly the same kind of SKIP step that BUG-018..BUG-024 were called
  `verified` for. `verified` requires an installed-build exercise, passing
  automated tests and a reviewer verdict, so the promotion overstated what the
  run proved.
- Expected: Statuses match the evidence: an entry whose behavioural criterion is
  a SKIP is `fixed` with the widget-test scope note, and a reviewer verdict is
  recorded before any `verified`.
- Acceptance: BUG-018..BUG-024 are `fixed` with scope notes naming the SKIP step
  and the tests that carry it; BUG-017, BUG-025, BUG-026, BUG-027, BUG-030,
  TASK-028, TASK-029 and TASK-031 stay `verified`; the tracker header and the
  summary tables agree with the detail sections; a reviewer can confirm each
  status against `docs/evidence/release/T-0415-installed.md`.
- Evidence: Opus confirmation review of the installed 0.1.11 build (2026-12-01,
  REVISE) and `docs/evidence/release/T-0415-installed.md` (the four SKIP rows).
  Correction: T-0447 and this tracker's `Last updated` header, `Open items`,
  `Recently fixed` and BUG-018..BUG-024 scope notes; the reviewer verdict on the
  corrected statuses is still pending. T-0453 and T-0454 add the deterministic
  regression tests for the pointer behaviours this host cannot exercise
  (`docs/evidence/ui/T-0453.md`, `docs/evidence/ui/T-0454.md`).

## TASK-037 — Confirmation minor corrections 6-14

- Reported: 2026-12-01
- Priority: major (P1)
- Status: fixed
- Fix task: T-0446, T-0448
- Area: app/ui, review corrections
- Observed: The Opus confirmation recorded these minor corrections:

  6. The drag preview moves under the 6-pt click tolerance, so a sub-tolerance
     wiggle visibly shifts the ghost for a gesture that ends as a click.
  7. In Continuous view `Delete` refuses the visible non-current pages, so a
     note on a page that is on screen but not current cannot be deleted.
  8. `delete_annotation_object` leaves null entries in the page `/Annots` array
     instead of removing them, so the array grows with every delete.
  9. Always-on note labels cover body text at normal zoom.
  10. On a page whose text lives in a Form XObject the refusal says "click the
      text to edit" although that text is not editable, and the Help page says
      it is "edited directly".
  11. The 64 MiB OCR/asset limit is checked after the data is decoded, so the
      guard runs too late to bound memory.
  12. `pdfxi-signature-N` notes written by an older build stay unlocked (see
      BUG-022).
  13. A press on a reply to a highlight blocks text selection for the whole
      drag, even when the reply is not the thread root.
  14. Installed SKIP lines cite old test names, so a reader cannot find the test
      that covers the skipped step.

- Expected: Each correction is fixed or explicitly deferred with a reason: gate
  the preview at the tolerance, allow `Delete` on any visible page, compact the
  `/Annots` array on delete, scope labels to hover or selection, make the
  Form-XObject wording and the Help page match what is editable, check the size
  limit before decode, lock or migrate old signature notes, limit the reply
  press block to the root, and point every SKIP line at the current test name.
- Acceptance: Each numbered item has a test or a documented deferral with a
  reason; the installed record's SKIP lines name tests that exist; no item is
  carried only in chat.
- Evidence: Opus confirmation review of the installed 0.1.11 build (2026-12-01,
  REVISE) and `docs/evidence/release/T-0415-installed.md`.
- Fix evidence: items 10-12 in `docs/evidence/ui/T-0446.md`; items 6-9 and 14 in
  `docs/evidence/ui/T-0448.md`. Item 13 (a press on a reply blocks text
  selection for the whole drag) is a documented deferral: the current
  `comment_hit_test_object` path resolves a reply to its thread root, so the
  root drag still holds the press; it needs a follow-up task, and no installed
  regression is claimed. T-0454 fixed the reply-row action routing (item 3) and
  the rotation-correct drag preview (item 2), not the press-block half of item
  13. Installed 0.1.11 re-check pending under T-0457.

## TASK-038 - Hands-on check of installed 0.1.11

- Reported: 2026-12-02
- Priority: P1
- Status: verified
- Area: qa / release
- Expected: Run the pointer and keyboard checklist in the open viewer; the owner counts the agent run as the human check.
- Result: all listed items were run; failures are BUG-039..BUG-047. BUG-020, 022, 023, 032, 033 and 034 stay `fixed` (reasons in the evidence).
- Note: real input works on this host, so ADR 0015 and TASK-005 need a fresh look.
- Evidence: `docs/evidence/qa/TASK-038.md`.

## BUG-039 - A comment window left open follows you into the next file you open

- Reported: 2026-12-02
- Priority: P1
- Status: verified
- Hands-on check: passed on the installed build by the human-tester agent with real input, 2026-12-02 (`docs/evidence/qa/T-0467.md` on 0.1.12, `docs/evidence/qa/T-0471.md` on 0.1.13).
- Area: app/ui, comments
- Source: TASK-038 hands-on check
- Observed and repro: Open a comment from the Comments list, then open another file that has comments. The window stays, shows a comment of the new file, and blocks dragging notes until Escape.
- Expected: Opening a file closes the comment window and clears the selection, like a tab switch.
- Acceptance: a regression test that fails before the fix, plus the same steps passing by hand on the installed build.
- Evidence: `docs/evidence/qa/TASK-038.md`; fix evidence `docs/evidence/app/T-0462.md`.

## BUG-040 - Ticking Resolved on a signature changes the signed file

- Reported: 2026-12-02
- Priority: P1
- Status: verified
- Hands-on check: passed on the installed build by the human-tester agent with real input, 2026-12-02 (`docs/evidence/qa/T-0467.md` on 0.1.12, `docs/evidence/qa/T-0471.md` on 0.1.13).
- Area: app/ui, signatures
- Source: TASK-038 hands-on check
- Observed and repro: In the Comments list of a signed file, tick Resolved on "Digitally signed by". The app says "Comment resolved", marks the file unsaved and drops the E-signed badge. Drag and Delete are refused correctly.
- Expected: Locked rows refuse Resolved, Reply and Edit, or hide those controls. The signature field is not listed as a comment.
- Acceptance: a regression test that fails before the fix, plus the same steps passing by hand on the installed build.
- Evidence: `docs/evidence/qa/TASK-038.md`; fix evidence `docs/evidence/app/T-0462.md`.

## BUG-041 - Image signature refuses a PNG with transparency

- Reported: 2026-12-02
- Priority: P2
- Status: verified
- Hands-on check: passed on the installed build by the human-tester agent with real input, 2026-12-02 (`docs/evidence/qa/T-0467.md` on 0.1.12, `docs/evidence/qa/T-0471.md` on 0.1.13).
- Area: app/ui, signatures
- Source: TASK-038 hands-on check
- Observed and repro: Place signature, Image, choose a 32-bit PNG, click the page. Error: "unsupported PNG image: unsupported scanline filter 255". A 24-bit PNG works.
- Expected: Transparent PNGs place correctly, or the message says what to do.
- Acceptance: a regression test that fails before the fix, plus the same steps passing by hand on the installed build.
- Evidence: `docs/evidence/qa/TASK-038.md`; fix evidence `docs/evidence/app/T-0463.md`.

## BUG-042 - Typed signature is sideways on a rotated page

- Reported: 2026-12-02
- Priority: P2
- Status: verified
- Hands-on check: passed on the installed build by the human-tester agent with real input, 2026-12-02 (`docs/evidence/qa/T-0467.md` on 0.1.12, `docs/evidence/qa/T-0471.md` on 0.1.13).
- Area: app/ui, signatures
- Source: TASK-038 hands-on check
- Observed and repro: On a /Rotate 90 page the placed name reads sideways. The preview text is upright and spills outside its box.
- Expected: The signature reads upright as the page is viewed and the preview matches.
- Acceptance: a regression test that fails before the fix, plus the same steps passing by hand on the installed build.
- Evidence: `docs/evidence/qa/TASK-038.md`; fix evidence `docs/evidence/app/T-0463.md`.

## BUG-043 - Search highlight stays after Find is closed and shows in other files

- Reported: 2026-12-02
- Priority: P2
- Status: verified
- Hands-on check: passed on the installed build by the human-tester agent with real input, 2026-12-02 (`docs/evidence/qa/T-0467.md` on 0.1.12, `docs/evidence/qa/T-0471.md` on 0.1.13).
- Area: app/ui, find
- Source: TASK-038 hands-on check
- Observed and repro: Search a word, press Escape, open another file with that word: both keep the orange highlight. Opening Find again keeps the old word unselected, so typing adds to it ("orchestralantern").
- Expected: Closing Find clears the highlight; results stay with their file; Ctrl+F selects the old word.
- Acceptance: a regression test that fails before the fix, plus the same steps passing by hand on the installed build.
- Evidence: `docs/evidence/qa/TASK-038.md`; fix evidence `docs/evidence/app/T-0462.md`.

## BUG-044 - Signature preview text is almost invisible

- Reported: 2026-12-02
- Priority: P3
- Status: verified
- Hands-on check: passed on the installed build by the human-tester agent with real input, 2026-12-02 (`docs/evidence/qa/T-0467.md` on 0.1.12, `docs/evidence/qa/T-0471.md` on 0.1.13).
- Area: app/ui, signatures
- Source: TASK-038 hands-on check
- Observed and repro: In the dark theme the preview draws pale text or strokes on pale yellow.
- Expected: The preview is easy to read in both themes.
- Acceptance: a regression test that fails before the fix, plus the same steps passing by hand on the installed build.
- Evidence: `docs/evidence/qa/TASK-038.md`; fix evidence `docs/evidence/app/T-0463.md`.

## BUG-045 - Add comment box does not take the keyboard

- Reported: 2026-12-02
- Priority: P3
- Status: verified
- Hands-on check: passed on the installed build by the human-tester agent with real input, 2026-12-02 (`docs/evidence/qa/T-0467.md` on 0.1.12, `docs/evidence/qa/T-0471.md` on 0.1.13).
- Reopened: T-0467 on installed 0.1.12: typing right after the card opens still does nothing.
- Area: app/ui, comments
- Source: TASK-038 hands-on check
- Observed and repro: After clicking the page, typing does nothing until the text box is clicked.
- Expected: The box is focused when it opens.
- Acceptance: a regression test that fails before the fix, plus the same steps passing by hand on the installed build.
- Evidence: `docs/evidence/qa/TASK-038.md`; fix evidence `docs/evidence/app/T-0462.md`, `docs/evidence/app/T-0469.md`.

## BUG-046 - Signed block looks broken

- Reported: 2026-12-02
- Priority: P3
- Status: verified
- Hands-on check: passed on the installed build by the human-tester agent with real input, 2026-12-02 (`docs/evidence/qa/T-0467.md` on 0.1.12, `docs/evidence/qa/T-0471.md` on 0.1.13).
- Area: app/ui, signatures
- Source: TASK-038 hands-on check
- Observed and repro: The E-signed badge shows an empty square, and a note icon and label cover the signature block.
- Expected: A real check mark shows and nothing covers the block.
- Acceptance: a regression test that fails before the fix, plus the same steps passing by hand on the installed build.
- Evidence: `docs/evidence/qa/TASK-038.md`; fix evidence `docs/evidence/app/T-0462.md`.

## BUG-047 - Many open tabs run over the window buttons

- Reported: 2026-12-02
- Priority: P3
- Status: verified
- Hands-on check: passed on the installed build by the human-tester agent with real input, 2026-12-02 (`docs/evidence/qa/T-0467.md` on 0.1.12, `docs/evidence/qa/T-0471.md` on 0.1.13).
- Area: app/ui, title bar
- Source: TASK-038 hands-on check
- Observed and repro: With 11 tabs the last tab draws under the settings, theme and Help icons.
- Expected: Tabs shrink or scroll before the buttons.
- Acceptance: a regression test that fails before the fix, plus the same steps passing by hand on the installed build.
- Evidence: `docs/evidence/qa/TASK-038.md`; fix evidence `docs/evidence/app/T-0464.md`.

## TASK-048 - Computer-use skill and human-tester agent

- Reported: 2026-12-02
- Priority: P1
- Status: verified
- Evidence: `docs/evidence/qa/TASK-048.md`. Decline was answered by the main agent, not clicked by the owner.
- Area: qa / tooling
- Expected: a skill for using the computer like a person, and a vision subagent that must load it. That agent runs every human check.
- Acceptance: other tools are refused before the skill loads and allowed after, shown in the running app; the agent completes a real installed check.
- Plan: `2026-12-02-pdfxi-bug-039-047-human-tester-dd6a26da`.

## BUG-049 - The app does not compile with the ui feature but without pdfium

- Reported: 2026-12-02
- Priority: P3
- Status: fixed
- Area: app / build
- Source: T-0462 review; already present at 80eabe7
- Observed: `cargo check -p pdfxi-app --features ui` fails. ui.rs calls `ensure_presentation_raster`, which exists only with pdfium.
- Expected: the ui-only build compiles.
- Progress: `cargo check` now passes with no warnings. `cargo clippy` with only ui still fails on older code; that part is BUG-050.
- Acceptance: `cargo check` with only the ui feature passes; clippy is tracked in BUG-050. The shipped build uses pdfium and is not affected.
- Evidence: `docs/evidence/app/T-0462.md`.

## BUG-050 - The ui-only build has 22 lint errors and 10 failing tests

- Reported: 2026-12-02
- Priority: P3
- Status: fixed
- Fix task: T-0472
- Area: app / build
- Source: BUG-049 check
- Observed: with only the ui feature, clippy reports 22 errors (18 in ocr.rs, others in print_dialog.rs and signature_place.rs) and 10 tests need pdfium but are not gated (edit_tool 6, export_card 2, organize_card 1, redact_card 1). They were hidden because this build did not compile. The shipped build uses pdfium and passes.
- Expected: unused items and pdfium tests are gated.
- Acceptance: clippy and tests pass with only the ui feature.
- Evidence: `docs/evidence/app/T-0472.md` (fix); earlier check `docs/evidence/app/T-0462.md`.

## BUG-051 - The close button on a background tab cannot be clicked

- Reported: 2026-12-02
- Priority: P2
- Status: verified
- Hands-on check: passed on the installed build by the human-tester agent with real input, 2026-12-02 (`docs/evidence/qa/T-0467.md` on 0.1.12, `docs/evidence/qa/T-0471.md` on 0.1.13).
- Area: app/ui, title bar
- Source: T-0467 hands-on check of installed 0.1.12
- Observed and repro: Hover a background tab and click its x. The tab is activated and nothing closes. Not yet known whether 0.1.11 did this too.
- Expected: The background tab closes and the active tab and its comment window stay.
- Acceptance: a test that fails first, plus the same steps passing by hand on the installed build.
- Evidence: `docs/evidence/qa/T-0467.md`; fix evidence `docs/evidence/app/T-0469.md`.

## BUG-052 - A note just added with Add comment cannot be dragged by its icon

- Reported: 2026-12-02
- Priority: P1
- Status: verified
- Hands-on check: passed on the installed build by the human-tester agent with real input, 2026-12-02 (`docs/evidence/qa/T-0467.md` on 0.1.12, `docs/evidence/qa/T-0471.md` on 0.1.13).
- Cause: an open-but-undrawn comment window. The popup flag could stay true after the selected annotation, page rectangle or layout went away, and every canvas comment press was refused while it was true, so the press started a text selection.
- Area: app/ui, comments
- Source: T-0467 hands-on check of installed 0.1.12
- Observed and repro: Add a comment, then drag its icon. Text is selected instead. Also seen in TASK-038, where it was wrongly put down to BUG-039.
- Expected: A press on the icon always selects and drags the note.
- Acceptance: a test that fails first, plus the same steps passing by hand on the installed build.
- Evidence: `docs/evidence/qa/T-0467.md`; fix evidence `docs/evidence/app/T-0469.md`.

## BUG-053 - Place button can put the signature out of view

- Reported: 2026-12-02
- Priority: P3
- Status: verified
- Hands-on check: passed on the installed build by the human-tester agent with real input, 2026-12-02 (`docs/evidence/qa/T-0467.md` on 0.1.12, `docs/evidence/qa/T-0471.md` on 0.1.13).
- Area: app/ui, signatures
- Source: T-0467 hands-on check of installed 0.1.12
- Observed and repro: On a page taller than the window the stamp goes to the page corner below the visible area.
- Expected: The view scrolls to the placed signature.
- Acceptance: a test that fails first, plus the same steps passing by hand on the installed build.
- Evidence: `docs/evidence/qa/T-0467.md`; fix evidence `docs/evidence/app/T-0469.md`.

## BUG-054 - Editing with Find open jumps to the first result

- Reported: 2026-12-02
- Priority: P3
- Status: verified
- Hands-on check: passed on the installed build by the human-tester agent with real input, 2026-12-02 (`docs/evidence/qa/T-0467.md` on 0.1.12, `docs/evidence/qa/T-0471.md` on 0.1.13).
- Area: app/ui, find
- Source: T-0467 hands-on check of installed 0.1.12
- Observed and repro: On match 2 of 3, make an edit: it becomes 1 of 3.
- Expected: The current match is kept when it still exists.
- Acceptance: a test that fails first, plus the same steps passing by hand on the installed build.
- Evidence: `docs/evidence/qa/T-0467.md`; fix evidence `docs/evidence/app/T-0469.md`.

## BUG-055 - Selected-characters status stays after switching files

- Reported: 2026-12-02
- Priority: P3
- Status: verified
- Hands-on check: passed on the installed build by the human-tester agent with real input, 2026-12-02 (`docs/evidence/qa/T-0467.md` on 0.1.12, `docs/evidence/qa/T-0471.md` on 0.1.13).
- Area: app/ui
- Source: T-0467 hands-on check of installed 0.1.12
- Observed and repro: Select text, switch files: the status still says Selected 54 characters.
- Expected: The status is replaced.
- Acceptance: a test that fails first, plus the same steps passing by hand on the installed build.
- Evidence: `docs/evidence/qa/T-0467.md`; fix evidence `docs/evidence/app/T-0469.md`.

## BUG-056 - Note labels overlap each other on rotated pages

- Reported: 2026-12-02
- Priority: P3
- Status: verified
- Hands-on check: passed on the installed build by the human-tester agent with real input, 2026-12-02 (`docs/evidence/qa/T-0467.md` on 0.1.12, `docs/evidence/qa/T-0471.md` on 0.1.13).
- Area: app/ui, comments
- Source: T-0467 hands-on check of installed 0.1.12
- Observed and repro: Seen in T-0467 with several notes on a rotated page.
- Expected: Labels avoid each other where there is room.
- Acceptance: a test that fails first, plus the same steps passing by hand on the installed build.
- Evidence: `docs/evidence/qa/T-0467.md`; fix evidence `docs/evidence/app/T-0469.md`.

## BUG-057 - With 12 or more tabs no tab name is readable, even the active one

- Reported: 2026-12-02
- Priority: P3
- Status: verified
- Hands-on check: passed on installed 0.1.14 by the human-tester agent with real input, owner approved, 2026-12-03 (`docs/evidence/qa/T-0474.md`).
- Fix task: T-0472
- Area: app/ui, title bar
- Source: T-0471; follow-up to BUG-047
- Observed: at 12 and 30 tabs each label is one letter and an ellipsis. Hover shows the full name.
- Expected: the active tab keeps a readable name and the others show several letters; the strip scrolls sooner.
- Acceptance: a test plus a hands-on check at 12 and 30 tabs.
- Evidence: `docs/evidence/app/T-0472.md` (fix); `docs/evidence/qa/T-0471.md`.

## BUG-058 - An image signature is stretched to fill the signature box

- Reported: 2026-12-03
- Priority: P3
- Status: verified
- Hands-on check: passed on installed 0.1.14 by the human-tester agent with real input, owner approved, 2026-12-03 (`docs/evidence/qa/T-0474.md`).
- Fix task: T-0472
- Area: app/ui, signatures
- Source: T-0471
- Observed: a square 240x240 PNG is drawn about 4.7 times wider than tall; a circle becomes a wide oval.
- Expected: the image keeps its shape and is centred in the box, on every page rotation; the preview shows the real outline.
- Acceptance: a test that fails first, plus a hands-on check.
- Evidence: `docs/evidence/app/T-0472.md` (fix); `docs/evidence/qa/T-0471.md`.

## BUG-059 - The Place signature card stays open after its file is closed

- Reported: 2026-12-03
- Priority: P3
- Status: verified
- Hands-on check: on installed 0.1.15 the card closed on tab switch, open, close active and close last tab, and stayed for a background close (`docs/evidence/qa/T-0479.md`, see its note on scoring).
- Area: app/ui, signatures
- Source: T-0474
- Observed: close the tab while the card is open: the card stays, also over Home, with the last image name. Using it is refused with a message that it belongs to another tab, so nothing is placed in the wrong file.
- Expected: the card closes with its file.
- Fix: every real active-document change (open, activate, close the active tab, force close, close the last tab, replace on open) now closes and fully resets the Place signature card, and the other document-scoped cards with it. A background-tab close, a re-activation of the active tab and `close_other_tabs` deliberately keep it open with its image. Checked by hand on installed 0.1.15 (`docs/evidence/qa/T-0479.md`).
- Evidence: `docs/evidence/app/T-0477.md` (fix, red-then-green tests); `docs/evidence/qa/T-0474.md` (report).

## BUG-060 - The screen-reader check can test and close the wrong PDFXI window

- Reported: 2026-12-03
- Priority: P2
- Status: verified
- Area: qa / tooling
- Source: `cargo xtask ci` on 69dcf5f
- Observed: with PDFXI already open, the check read that empty window (13 failures) and closed it. On a second run all 14 checks passed, but cleanup crashed because NVDA had already exited.
- Fix: the check refuses to start while the viewer is open, and cleanup tolerates an exited process.
- Evidence: `target/ci/ci-0.1.14.log`, `target/ci/ci-0.1.14b.log` (failures); `target/ci/ci-0.1.14c.log` and `%LOCALAPPDATA%\pdfxi-build\logs\ci-32c9fd7b.log` (`SCREEN READER SMOKE PASS: 14 checks`, no cleanup crash).

## BUG-061 - Switching tabs closes open boxes and loses what was typed in them

- Reported: 2026-12-03
- Priority: P3
- Status: pending
- Area: app/ui
- Source: T-0479; a result of the BUG-059 fix
- Observed: switch tabs with Place signature, Request signature, Redact, Organize, Protect, Print or Document properties open: the box closes; typed names, images and passwords are gone.
- Expected: the owner decides: keep closing (safe, current) or remember each box per file.
- Left open because: closing is the safe choice and the alternative is a new feature.
- Evidence: `docs/evidence/qa/T-0479.md`.

## BUG-062 - The UI smoke test crashes at cleanup when the clipboard holds no text

- Reported: 2026-12-03
- Priority: P3
- Status: fixed
- Area: qa / tooling
- Source: `cargo xtask ci` on f2c6a3e
- Observed: the copy check passed, then restoring an empty clipboard text threw.
- Fix: an empty saved text clears the clipboard instead.
- Evidence: the failing run above and the passing rerun recorded in T-0480.

## BUG-063 - The UI smoke test loses a copied picture or file from the clipboard

- Reported: 2026-12-03
- Priority: P3
- Status: pending
- Area: qa / tooling
- Source: BUG-062 review
- Observed: the test saves only clipboard text, so a picture or file the owner had copied is lost.
- Expected: the whole clipboard is restored.
- Left open because: it affects only test runs and needs its own test.

## BUG-064 - Every text box

- Reported: 2026-12-03
- Priority: P2
- Status: pending
- Area: app/ui
- Source: UX review asked for by the owner
- Observed: Too thin, nearly the same gray as its card, no visible edge. Hint text is as bright as typed text, so empty boxes look filled in.
- Expected: One shared style: at least 32 pt tall, visible edge (3:1 contrast), dimmer readable hints, clear focus ring.
- Acceptance: a test where it can be tested, plus before and after pictures checked by eye in both themes.
- Evidence: `docs/evidence/ui/UX-REVIEW-2026-12-03.md`.

## BUG-065 - Password prompt

- Reported: 2026-12-03
- Priority: P2
- Status: pending
- Area: app/ui
- Source: UX review asked for by the owner
- Observed: Thin, unlabelled box that stops short of the card edge. No show/hide. Open and Cancel look the same.
- Expected: Label, full-width box, show/hide button, clear main button, Enter and Escape work, plain wrong-password message.
- Acceptance: a test where it can be tested, plus before and after pictures checked by eye in both themes.
- Evidence: `docs/evidence/ui/UX-REVIEW-2026-12-03.md`.

## BUG-066 - Protect PDF

- Reported: 2026-12-03
- Priority: P2
- Status: pending
- Area: app/ui
- Source: UX review asked for by the owner
- Observed: The owner password hint is cut off. The three boxes start and end at different places.
- Expected: Labels above full-width boxes, all aligned; longer help below the box.
- Acceptance: a test where it can be tested, plus before and after pictures checked by eye in both themes.
- Evidence: `docs/evidence/ui/UX-REVIEW-2026-12-03.md`.

## BUG-067 - Sign / Request signature

- Reported: 2026-12-03
- Priority: P2
- Status: pending
- Area: app/ui
- Source: UX review asked for by the owner
- Observed: Boxes have four different widths. Page label and number do not line up. Labels repeat as hints.
- Expected: Same grid and width for every box.
- Acceptance: a test where it can be tested, plus before and after pictures checked by eye in both themes.
- Evidence: `docs/evidence/ui/UX-REVIEW-2026-12-03.md`.

## BUG-068 - Find bar

- Reported: 2026-12-03
- Priority: P2
- Status: pending
- Area: app/ui
- Source: UX review asked for by the owner
- Observed: Buttons run into the bar's bottom edge; text, checkboxes and buttons sit at different heights.
- Expected: One centred row with room around it.
- Acceptance: a test where it can be tested, plus before and after pictures checked by eye in both themes.
- Evidence: `docs/evidence/ui/UX-REVIEW-2026-12-03.md`.

## BUG-069 - Bottom bar

- Reported: 2026-12-03
- Priority: P2
- Status: pending
- Area: app/ui
- Source: UX review asked for by the owner
- Observed: "Single pane" is cut off at 1600 wide. Page box and drop-downs sit at different heights.
- Expected: Nothing cut off; extra items go in a More menu; one height.
- Acceptance: a test where it can be tested, plus before and after pictures checked by eye in both themes.
- Evidence: `docs/evidence/ui/UX-REVIEW-2026-12-03.md`.

## BUG-070 - Form fields on the page

- Reported: 2026-12-03
- Priority: P2
- Status: pending
- Area: app/ui
- Source: UX review asked for by the owner
- Observed: The old value shows behind the typed value as ghost text.
- Expected: One clean value.
- Acceptance: a test where it can be tested, plus before and after pictures checked by eye in both themes.
- Evidence: `docs/evidence/ui/UX-REVIEW-2026-12-03.md`.

## BUG-071 - Fill & Sign and other cards

- Reported: 2026-12-03
- Priority: P2
- Status: pending
- Area: app/ui
- Source: UX review asked for by the owner
- Observed: Fill & Sign covers the side rail and bottom bar. Dialogs land on top of open cards with nothing dimmed behind.
- Expected: Cards open over the page only; questions dim what is behind them.
- Acceptance: a test where it can be tested, plus before and after pictures checked by eye in both themes.
- Evidence: `docs/evidence/ui/UX-REVIEW-2026-12-03.md`.

## BUG-072 - Buttons and checkboxes

- Reported: 2026-12-03
- Priority: P2
- Status: pending
- Area: app/ui
- Source: UX review asked for by the owner
- Observed: No main button stands out. Unticked checkboxes are nearly invisible. Save, Discard and Cancel look the same.
- Expected: Main, normal and danger styles; visible checkbox edges.
- Acceptance: a test where it can be tested, plus before and after pictures checked by eye in both themes.
- Evidence: `docs/evidence/ui/UX-REVIEW-2026-12-03.md`.

## BUG-073 - Export panel

- Reported: 2026-12-03
- Priority: P3
- Status: pending
- Area: app/ui
- Source: UX review asked for by the owner
- Observed: The drop-down reaches the window edge.
- Expected: Same margins as the rest of the panel.
- Acceptance: a test where it can be tested, plus before and after pictures checked by eye in both themes.
- Evidence: `docs/evidence/ui/UX-REVIEW-2026-12-03.md`.

## BUG-074 - Toolbar and icons

- Reported: 2026-12-03
- Priority: P3
- Status: pending
- Area: app/ui
- Source: UX review asked for by the owner
- Observed: Labels vanish at 1920 wide although there is room. Open, Files and Document properties share an icon; so do both signature tools. AI Assistant icon is larger than the rest.
- Expected: Labels shown when they fit, distinct icons, one size.
- Acceptance: a test where it can be tested, plus before and after pictures checked by eye in both themes.
- Evidence: `docs/evidence/ui/UX-REVIEW-2026-12-03.md`.

## BUG-075 - Home

- Reported: 2026-12-03
- Priority: P3
- Status: pending
- Area: app/ui
- Source: UX review asked for by the owner
- Observed: Each recent file shows its date twice. The Open button is a thin full-width strip. The left panel is empty.
- Expected: One date, a normal button, useful or hidden panel.
- Acceptance: a test where it can be tested, plus before and after pictures checked by eye in both themes.
- Evidence: `docs/evidence/ui/UX-REVIEW-2026-12-03.md`.

## BUG-076 - Side panel and title bar

- Reported: 2026-12-03
- Priority: P3
- Status: pending
- Area: app/ui
- Source: UX review asked for by the owner
- Observed: The page name is red like an error, with a blue selection. Bookmark buttons stack unevenly. The notification count floats away from the bell. The storage bar explains nothing.
- Expected: One selection colour, a tidy toolbar, a badge on the bell, explain or remove the bar.
- Acceptance: a test where it can be tested, plus before and after pictures checked by eye in both themes.
- Evidence: `docs/evidence/ui/UX-REVIEW-2026-12-03.md`.

## BUG-077 - Error banner

- Reported: 2026-12-03
- Priority: P2
- Status: pending
- Area: app/ui
- Source: UX review asked for by the owner
- Observed: Raw code and full paths fill the banner (owner's screenshot).
- Expected: Plain sentence, with Details, Copy and Diagnose with AI.
- Acceptance: a test where it can be tested, plus before and after pictures checked by eye in both themes.
- Evidence: `docs/evidence/ui/UX-REVIEW-2026-12-03.md`.

## BUG-078 - Test tooling

- Reported: 2026-12-03
- Priority: P3
- Status: pending
- Area: qa / tooling
- Source: UX review asked for by the owner
- Observed: e2e from a build folder without pdfium.dll fails on screen, late.
- Expected: Check first and stop with a clear message.
- Acceptance: a test where it can be tested, plus before and after pictures checked by eye in both themes.
- Evidence: `docs/evidence/ui/UX-REVIEW-2026-12-03.md`.

## TASK-079 - App log viewer, read-only MCP access, and Diagnose with AI

- Reported: 2026-12-03
- Priority: P2
- Status: pending
- Area: app / cli
- Expected: errors are logged without private content, readable in the app and by agents, and can be sent to the AI Assistant only after the person presses Send.
- Plan: `2026-12-03-pdfxi-app-logs-mcp-dd6a26da`.
