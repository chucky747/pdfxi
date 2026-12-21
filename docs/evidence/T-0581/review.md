# T-0581 - Design audit D-03: layout rhythm and narrow-window resilience

Card: `mxwjfr83-14-pcej5r` (**Design audit D-03: Layout rhythm and narrow-window
resilience**), subtask of epic `mxwjes9q-c-v559og` (redesign D-01 through D-05).
Lane: integrator. Date: 2026-12-21. Target contract: `docs/design/DESIGN.md`
sections 5.1, 5.2 and 8, plus finding D-03 in `docs/design/DESIGN_AUDIT.md`,
implemented with `taste-skill`, `stitch-skill`, `soft-skill` and
`redesign-skill` under the DESIGN.md calibration (desktop document tool;
web-only skill rules do not apply, see DESIGN.md section 2).

The mockup gate is satisfied: the owner accepted the displayed redesign mockup
on 2026-12-21 (T-0578). D-01 typography and D-02 palette/material tokens are
already implemented and were preserved, not redesigned.

## What changed

### Tokens (`crates/pdfxi-app/src/design.rs`)

- `metrics` is now the DESIGN.md 5.2 table exactly: title bar 46, command
  toolbar 56, icon rail 72 (`RAIL_ITEM` 56x56 with 8 pt side padding), pages and
  tools panels 224, status bar 44, status line 24, control 32, compact control
  28, tool row 28, tab 30, icon glyph box 16, minimum canvas 320 and minimum
  window 800x400 (`MIN_WINDOW_WIDTH`/`MIN_WINDOW_HEIGHT`, now read by
  `ui::MIN_WINDOW`). `FIND_BAR` is derived: one 32 pt control plus 8 pt above and
  below.
- `space` carries the DESIGN.md 5.1 standard uses as named tokens beside the
  4/8 scale: `PANEL_PADDING` 12, `SECTION_GAP` 16, `CARD_PADDING` 16,
  `DIALOG_PADDING` 20, `CONTROL_PADDING_X/Y` 8x4, `ROW_INSET` 8, `ICON_LABEL` 8,
  `LABEL_FIELD` 4 and `FIELD_ERROR` 4 (the field-to-error stack).
- New `viewport` module: `ViewportClass` (Compact <800, Minimum 800-991, Narrow
  992-1279, Standard 1280-1599, Wide >=1600), `PanelPlacement`
  (Hidden/Docked/Drawer), `PanelPresentation` and `panel_presentation()`
  (Compact/Minimum: every open panel is a drawer; Narrow: at most one docked,
  pages first; Standard/Wide: every open panel docks). `drawer_width_for()`
  keeps a drawer at its nominal width and only shrinks it when the window is
  narrower than the panel.

### Shell layout (`crates/pdfxi-app/src/ui.rs`)

- `shell_ui` computes the viewport class from the window width and draws the
  side panels according to `panel_presentation` instead of always docking both.
  Docked panels keep their existing egui `SidePanel`s; drawers are `egui::Area`
  overlays (`drawer_ui`) over the canvas, with the e3 warm shadow, `r-3` corner,
  hairline border, a pointer-blocking background and the same panel body as the
  docked layout. Drawers stop above the status/bottom bars so the window
  controls stay reachable; the rail entry or Tools button that opened a drawer
  closes it again.
- The pages drawer skips the library-storage footer (a docked-panel footer) and
  relaxes the page-list minimum so the bookmark dock keeps a full row at the
  minimum window; `side_panel_ui`/`side_panel_drawer_ui` share one body.
- Panel frames use the 12 pt panel padding (was 14/12/12/10), the command bar
  and status bars use 12 pt, and the rail uses 8 pt side padding with a 12 pt
  vertical rhythm.
- Test-only `ShellLayoutMetrics` (recorded in egui temp data) exposes the
  drawn class, placements, rail and canvas rects for the layout tests.

### Spacing applied across the shell

- `rail.rs`: 72 pt rail, 56x56 items, 32 pt brand tile, 8 pt icon inset, 12/4 pt
  rhythm, 8 pt label/badge insets.
- `widgets.rs`: labelled tool buttons and panel tool rows share one height-
  parameterised painter (`shell_tool_button` 32, new `shell_tool_row` 28); text
  boxes use 8x4 inner padding; the divider is an 8x24 hit strip.
- `title_bar.rs`: 30 pt tabs centred in the existing strip, 4 pt tab gap, 8/12/
  16 pt row rhythm, 24 pt brand tile.
- `bottom_bar.rs`, `tools_panel.rs`, `side_panel.rs`: off-scale 5/6/9/10/22/40
  literals replaced with scale tokens (menu margin 40, menu item rhythm, panel
  gaps, storage-strip top/bottom inset); tool rows are 28 pt.

### Narrow-window before/after

Before: both side panels always docked. At the DESIGN.md 8.2 reference
1200x768 physical (800x512 logical at 150%) the chrome consumed
78 + 206 + 206 = 490 of 800 points, leaving a 310-point canvas - below the
320-point contract - and the T-0572 human-tester observed the Tools panel
clipping the document.

After: at Minimum (800-991) no panel docks; pages and tools are overlay drawers
and the canvas is 728 points at 800 (rail 72 + canvas), far above 320. The
document is never clipped by a panel; a drawer floats over it and is dismissed
by its own control. At Narrow one panel docks (pages first) and the second is a
drawer; at Standard/Wide both dock as before. The 800x400 physical (533x267
logical) degradation keeps the panel content at its nominal drawer width with
no overlap or negative rectangles.

### DESIGN.md reconciliation

Section 8.1 now records that the 1200x768 mockup is a 100% CSS-pixel canvas
(Narrow), while the 8.2 reference of 1200x768 is a physical window at 150%
(800x512 points, Minimum), where both panels are drawers. The owner-accepted
mockup draws both panels docked; that is a visual illustration and does not
match the implemented Narrow rule (one docked panel, the second a drawer - the
1024 captures show pages docked and tools as a drawer). The Narrow row names
the docking order, the Compact row records the below-520-point drawer-overlap
limit, and the 8.2 1200x768 row says pages and tools become drawers. The 8.1
canvas rule is unchanged.

## Review round fixes (Before/After)

Reviewer verdict: CHANGES REQUESTED (card comment `mxxos8rm-1i-1k5y0n`). Every
blocking finding was fixed in a follow-up commit, and the non-blocking
suggestions were addressed except where stated below.

| Finding | Before | After | Proof |
| --- | --- | --- | --- |
| 1. Compact command bar overlap | At 533x267 all 17 icon controls were painted into a ~509 pt bar (32/24 pt each), so the right Tools/Find/zoom run overlapped the Export/Assistant icons. | The bar measures the icon row; when it overflows, the page and feature runs move into one **More toolbar actions** overflow menu (horizontal `Icon::Ellipsis`), while the primary and right runs stay. No second row, every moved control keeps its label, a tooltip (its explicit hint, else the full label) and its dispatch. | `command_bar_controls_never_overlap_at_any_viewport_class` (533/800/1024/1280: every painted button rect inside the window, pairwise clear, one toolbar row); `compact_overflow_keeps_every_action_reachable` (all 11 moved labels exist in the menu; Fit and Actual dispatch their commands; hovering Edit shows its label as a tooltip); all six Compact captures re-inspected. |
| 2. Pages rail entry must dismiss its drawer | Clicking the already-active Pages rail entry did nothing, so the pages drawer could not be closed from the rail. | At drawer widths a second click on the active entry toggles its drawer closed and a third reopens it; selecting another entry reopens it, and docked panels ignore the flag. The Tools button already toggles its drawer. | `the_pages_rail_entry_toggles_its_drawer_at_minimum` (open/closed/open at 800x512; docked panel stays drawn at 1024 and 1280). |
| 3. Tools drawer paints below its edge | The tools `ScrollArea` viewport was 64 pt tall inside a 49 pt room because egui floors a scroll area at `min_scrolled_size` (64), so the Comment row painted over the bottom bar. | The scroll area is capped at the remaining panel height and its floor is zero; the drawer content Ui is clipped to the drawer rect. | `drawers_stay_inside_the_body_and_clip_their_content` (the tools viewport is inside the drawer at 533x267); the 533x267 captures show only the Edit PDF row and a scrollbar inside the drawer - the Comment row is not painted at all, rather than painted below the edge. |
| 4. DESIGN.md 8.1 contradiction | The note said the owner-accepted both-docked mockup "illustrates Narrow", while the Narrow row docks one panel and drawers the second. | The note now says the 1200x768 mockup is a CSS-pixel illustration and does not match the implemented Narrow rule (one docked panel, second drawer; 1024 captures show pages docked and tools as a drawer); 8.2 rows stay consistent. | `docs/design/DESIGN.md` 8.1/8.2; `pdfxi-design-system` memory revalidated. |

Non-blocking:

- **800x512 Page 1 label clipped.** The drawer's page-list minimum now adapts:
  it is `(room - 72).clamp(64, 96)` in a drawer, so at 800x512 one complete
  thumbnail and its label are visible while the dock keeps its row, and at
  800x400 the dock still gets its one-row minimum. `light-pages-800x512.png`
  shows the full `Page 1` label. The bookmark dock remains scrollable; its last
  row can still sit under the drawer edge inside its own scrollbar, which is
  accepted scroll overflow, not painted overlap.
- **Overclaims removed.** `gui.md` no longer claims Compact never overlaps: it
  states that drawers clip to their edge and that below ~520 pt the two
  nominal-width drawers can overlap. This review now cites the actual layout
  tests instead of declaring "no region escapes the window" from a subset.
- **Field-to-error token.** `space::FIELD_ERROR` (S4, the same stack as
  label-to-field) is added and asserted in
  `spacing_standard_uses_match_the_design_contract`, so the 5.1 standard use is
  a named token rather than a literal.
- **Drawer geometry below 533.** Below 520 pt the two 224-pt drawers can
  overlap each other; this is recorded as a Compact degradation limit in
  DESIGN.md 8.1. The product minimum is 800x400 pt, so it is not a shipped
  layout.

## Layout and metric mapping to DESIGN.md

| DESIGN.md | Implementation | Value |
| --- | --- | --- |
| 5.1 spacing scale | `design::space` (`S2..S40`, `SCALE`) | 2/4/8/12/16/20/24/32/40 |
| 5.1 standard uses | `PANEL_PADDING` ... `LABEL_FIELD`, `FIELD_ERROR` | 12/16/16/20/8x4/8/8/4/4 |
| 5.2 title bar | `metrics::TITLE_BAR` | 46 |
| 5.2 command toolbar | `metrics::TOOL_BAR` | 56, one row |
| 5.2 icon rail | `metrics::RAIL`, `metrics::RAIL_ITEM` | 72, 56x56 |
| 5.2 side/tools panel | `metrics::PAGES`, `metrics::TOOLS` | 224 |
| 5.2 status bar / line | `metrics::STATUS_BAR`, `STATUS_LINE` | 44, 24 |
| 5.2 control / compact / tool row | `metrics::CONTROL`, `COMPACT`, `TOOL_ROW` | 32, 28, 28 |
| 5.2 tab / glyph | `metrics::TAB`, `metrics::GLYPH` | 30, 16 |
| 5.2 minimum canvas / window | `metrics::MIN_CANVAS`, `MIN_WINDOW_*` | 320, 800x400 |
| 8.1 viewport classes | `viewport::ViewportClass` | thresholds 800/992/1280/1600 |
| 8.1 panel behaviour | `viewport::panel_presentation` | drawer/docked per class |
| 8.1 canvas floor | `shell_layout` collapse order kept | pages, then tools |

## Tests and checks

Run in this repository with `CARGO_TARGET_DIR=target/integration`.

| Check | Command | Result |
| --- | --- | --- |
| Full library suite | `cargo test -p pdfxi-app --features ui,pdfium --lib` | **1463 passed, 0 failed, 6 ignored** |
| Design tokens | `cargo test -p pdfxi-app --features ui,pdfium --lib -- design::tests` | **38 passed, 0 failed** |
| Clippy | `cargo clippy -p pdfxi-app --all-targets --features ui,pdfium -- -D warnings` | exit 0 |
| Format | `cargo fmt --all -- --check` | exit 0 |

New tests:

- `design::tests::chrome_metrics_match_the_design_contract` - every 5.2 value,
  including `RAIL == RAIL_ITEM + 2*S8` and the derived find bar.
- `design::tests::spacing_standard_uses_match_the_design_contract` - the 5.1
  standard uses (including `FIELD_ERROR`) are on the scale.
- `design::tests::viewport_classes_cover_the_design_thresholds` - class
  boundaries, NaN/negative degradation, the 8.2 reference widths and the
  presentation rules.
- `design::tests::panel_presentation_never_squeezes_the_canvas` - sweeps
  0..=2000 points at every panel combination: no dock where the class forbids
  it, at most one docked at Narrow, canvas >= 320 for every shipped width.
- `design::tests::drawer_width_keeps_the_canvas_minimum` - the drawer keeps its
  nominal width and stays inside the window.
- `ui::tests::shell_layout_is_resilient_across_widths_and_dpis` - draws the real
  frame at 1.0/1.5/2.0 pixels-per-point and 533x267, 800x512, 1024x768,
  1280x800, 1600x900: class matches the width, rail is 72, every recorded
  region (rail, canvas, body and each present drawer) is non-negative and
  inside the drawn viewport, drawers stay in the body, a Drawer placement
  always records its drawer rect, the canvas never overlaps the rail and is
  never below 320, and the placements follow the class.
- `ui::tests::drawers_stay_inside_the_body_and_clip_their_content` - at
  533x267 both drawers stay in the body and the tools scroll viewport (the
  `min_scrolled_size` root cause of the row painted over the bottom bar) is
  inside its drawer.
- `ui::tests::the_pages_rail_entry_toggles_its_drawer_at_minimum` - the rail
  entry closes and reopens its drawer at 800x512 and leaves the docked panel
  alone at 1024/1280.
- `command_bar::tests::minimum_class_forces_the_icon_only_bar` - Minimum stays
  icon-only even with a sparse capability set, while the same controls keep
  labels at Standard.
- `command_bar::tests::command_bar_controls_never_overlap_at_any_viewport_class`
  - every painted button rect at 533/800/1024/1280 is inside the window,
  pairwise clear and in the single toolbar row.
- `command_bar::tests::compact_overflow_keeps_every_action_reachable` - the
  Compact overflow menu renders all 11 moved labels; Fit and Actual dispatch
  `FitPage` and a 100% zoom; hovering Edit shows its label as a tooltip.

Updated tests (contract changed, with justification, never to hide a failure):

- `rail::tests::rail_scrolls_to_the_bottom_entries_at_short_and_minimum_heights`
  - the rail item is now 56x56 (DESIGN.md 5.2); the focus-reveal check uses a
  fresh harness because residual smooth wheel delta cancels egui's scroll
  target.
- `tools_panel::tests::a_short_window_without_a_card_keeps_at_least_three_rows`
  - three tool rows are 3*(28+8)-8, the DESIGN.md 6.5 row height.
- `export_card` and `side_panel` storage/dock tests - the panels are drawers at
  Minimum now, so the storage-strip checks run in the docked presentation
  (1280x800) and the one-shot reveal check asserts that no later frame moves
  the card (the wheel's own move is covered by the tools-panel scroll tests).
- `bottom_bar` More-menu tests - at the real minimum the bar is no longer
  squeezed by docked panels, so the deep overflow (zoom, full screen, Present)
  is exercised on the degenerate 260-point bar.

## Visual review (vision, synthetic fixtures only)

Real-frame offscreen captures of the shipped shell (software rasterizer via
`shell::shots`, no owner data; fixture
`fixtures/realworld/microsoft-excel-2019-sample.pdf` and an empty Home state)
were rendered at 150% DPI and saved as PNGs under `screenshots/`:

| Logical size (pt) | Physical pixels | Class | States |
| --- | --- | --- | --- |
| 1280x800 | 1920x1200 | Standard | home, pages, tools |
| 1024x768 | 1536x1152 | Narrow sample | home, pages, tools |
| 800x512 | 1200x768 | Minimum (8.2 reference) | home, pages, tools |
| 533x267 | 800x400 | Compact degradation | home, pages, tools |

All 24 captures (each state in light and dark) are distinct frames, re-rendered
after the review fixes. Ten were inspected with vision in this round: all six
Compact captures - `light-home-533x267`, `light-pages-533x267`,
`light-tools-533x267`, `dark-home-533x267`, `dark-pages-533x267`,
`dark-tools-533x267` - plus `light-pages-800x512`, `dark-pages-800x512` (both
show the complete Page 1 row from the adaptive drawer page-list minimum),
`light-tools-800x512` and `light-tools-1024x768`. The remaining frames repeat
the same chrome at another size or theme; they were inspected in the previous
round and nothing in this round targets them beyond the drawer clip that the
drawer test covers.

### DESIGN.md / D-03 checklist

| Item | Verdict |
| --- | --- |
| 5.1 spacing scale and standard uses | PASS - tokens defined and tested; shell frames use 12 pt panel padding and scale gaps |
| 5.2 chrome metrics | PASS - `chrome_metrics_match_the_design_contract`; rail 72 with 56x56 items in the captures |
| 5.3 radii preserved from D-02 | PASS - `radii` untouched, drawer uses r-3, tabs r-2 |
| 5.4 elevation | PASS - chrome flat hairlines; drawers are the only new floating surface and carry the e3 warm shadow |
| 5.5 surface hierarchy | PASS - canvas recessed, panels above it, drawer floats over the canvas |
| 6.4 rail scroll preserved | PASS - T-0570 test green; scrollbar visible in the 800x512/533x267 captures |
| 6.5 tool rows 28 pt | PASS - `shell_tool_row`; tools-panel tests green |
| 8.1 Minimum: rail + canvas, both panels drawers | PASS - captures show pages left and tools right as overlays; canvas 728 at 800 |
| 8.1 Minimum: icon-only toolbar with accessible names | PASS - `minimum_class_forces_the_icon_only_bar`; compact bar keeps every label in AccessKit |
| 8.1 Minimum: pages rail entry toggles its drawer | PASS - `the_pages_rail_entry_toggles_its_drawer_at_minimum` (800x512 closes and reopens; 1024/1280 docked) |
| 8.1 Minimum: bottom bar overflows into More | PASS - More visible in the 800x512 and 533x267 captures; bottom-bar tests green |
| 8.1 Narrow: one docked panel, second drawer | PASS - `light-pages-1024x768` docks pages; `light-tools-1024x768` shows tools as a drawer |
| 8.1 Standard/Wide: full chrome | PASS - `light-pages-1280x800` / `dark-pages-1280x800` |
| 8.1 canvas >= 320, document never clipped by a panel | PASS - layout sweep test; at 800 the old 310-point canvas is now 728 |
| 8.1 Compact: command bar overflows instead of overlapping | PASS - `command_bar_controls_never_overlap_at_any_viewport_class` and `compact_overflow_keeps_every_action_reachable`; all six Compact captures show the ellipsis overflow with no control overlap |
| 8.1 Compact degradation: no panic, negative rects | PASS - 533x267 at 1.0/1.5/2.0 in the layout test; captures show no control overlap |
| 8.1 Compact drawer-content clip | PASS - `drawers_stay_inside_the_body_and_clip_their_content`; the tools row no longer paints over the bottom bar |
| 8.2 1920x1200 at 150% | PASS - 1280x800 logical capture |
| 8.2 1200x768 at 150% | PASS - 800x512 logical capture (Minimum class) |
| 8.2 800x400 at 150% | PASS as a degradation check - 533x267 logical capture; the command bar overflows into its menu and no control overlaps |
| 8.2 100% DPI reference points | STATED LIMIT - the host is fixed at 150%; the layout is point-based and tested at 1.0/1.5/2.0 pixels-per-point in the harness |
| 8.3 DPI rules | PASS - all sizes in points; harness draws at 1.0/1.5/2.0 |
| 12 anti-patterns (overlap, border noise, one-off values) | PASS for the command bar (tested at four widths), drawers (clipped to their rect) and one-off margins (repeated 14/12/10 values collapsed to one 12 pt padding). Below 520 pt the two nominal drawers can overlap each other; documented as a Compact degradation limit in DESIGN.md 8.1 |
| Accessibility, keyboard, no-dead-controls preserved | PASS - full lib suite green; every moved Compact control keeps its accessible name and dispatch, and the drawer close is the existing rail/Tools toggle |
| D-01 typography preserved | PASS - no type role changed |
| D-02 palette/material tokens preserved | PASS - `design::tests` 38 green |

### The four design skills, adapted to egui desktop

| Skill | Requirement | Verdict |
| --- | --- | --- |
| taste-skill | Perfect mathematical spacing, no awkward gaps, desktop density | PASS - one 4/8 scale, one 12 pt panel padding, drawers aligned to the rail and bars |
| stitch-skill | Responsive strategy defined and encoded | PASS - classes in DESIGN.md 8.1 and `viewport`, with an explicit mockup/8.2 reconciliation |
| soft-skill | Spatial rhythm and nested architecture, no generic borders | PASS - panel padding on scale, drawer as a raised surface with one hairline; macro-whitespace overridden by DENSITY 6 |
| redesign-skill | Work with the existing stack, do not break functionality, small verifiable steps | PASS - egui kept, no migration, full suite green, one layout concern per commit |

## Memory

`repo_memory.py check .` after the first round reported three `source-changed`
notes (`rail-short-window-scroll` for `rail.rs`, `egui-test-harness-lessons`
for `widgets.rs`/`keyboard.rs`, `pdfxi-design-system` for `DESIGN.md`). Each
note was re-read against the current sources and revalidated through the
reviewed helper (`propose --origin observed-result --review-reference ...`,
then `apply --reviewed`):

- `rail-short-window-scroll`: the note body now records the 72-point rail and
  the fresh-harness focus check; the T-0570 scroll fix and viewport test are
  unchanged and green.
- `egui-test-harness-lessons`: kittest, ScrollArea and drag claims re-read;
  unchanged. `widgets.rs` changed for spacing tokens and the 28 pt tool row;
  `keyboard.rs` only in a More-menu test probe.
- `pdfxi-design-system`: the 8.1/8.2 wording refinement is recorded; DESIGN.md
  remains the source of truth.

The review follow-up changed `DESIGN.md` and `rail.rs` again, so
`pdfxi-design-system` and `rail-short-window-scroll` were re-read and
revalidated a second time through the same reviewed path (reference: T-0581
D-03 follow-up). After rustfmt touched `rail.rs` once more,
`rail-short-window-scroll` was revalidated a third time on the final formatted
source. `egui-test-harness-lessons` did not change in that round.

Fresh check: exit 0, `count=25`, `findings=[]`, `source_changed=0`,
`unrecorded=0`, `unresolved_claims=0`, `incomplete=0`.

## Stated limits and follow-ups

- The captures are offscreen software-rasterizer frames, not an interactive
  live GPU session; sub-pixel shaping and shadow feathering may differ on a
  live display. 100% DPI is a stated host limit (DESIGN.md 8.2) - the reviewed
  frames are 150% and the harness also draws at 100% and 200%.
- At Compact sizes (below the 800x400 pt product minimum) the Home empty state
  is taller than the window and is not scrolled into view by the capture; the
  toolbar Open control still reaches the action. This is degradation only.
- Below ~520 pt the two nominal-width drawers can overlap each other; recorded
  in DESIGN.md 8.1. The product minimum is 800 pt, so no shipped size hits it.
- In the 800x512 pages drawer the bookmark dock scrolls and its last row can
  sit under the drawer edge inside its own scrollbar - accepted scroll
  overflow, not painted overlap.
- Drawer slide/fade motion (DESIGN.md 9.2) is D-04's motion scope; drawers are
  drawn at their end state here.
- The stale `Ctrl+O` hint on Home (DESIGN.md 10) is a pre-existing D-04 defect,
  documented in `gui.md`; it is not a layout change and was not touched.
- `crates/pdfxi-app/src/shell/edit_tool.rs` (T-0558) and
  `crates/pdfxi-app/src/shell/session.rs` (T-0565) are claimed by other lanes;
  no fix was needed there, and nothing in them was edited.

## Status

**Independent Reviewer ACCEPT on 2026-12-21** (session
`ses_d65e2ab4cffeI72hBrcTfO87t3`) with no blocking findings. All four blocking
review findings (Compact command-bar overlap, pages rail entry dismissing its
drawer, tools drawer painting below its edge, DESIGN.md 8.1 contradiction) and
the evidence-accuracy items were fixed and resolved across commits `a4a8d40`,
`d584a99` and `42292f8`. Final results stand: 1463 library tests passed, 0
failed, 6 ignored; Clippy and rustfmt clean; `cargo xtask goal-verify --all`
verified on the reviewed commit (`42292f8`). The card is marked verified in
`orchestration/tasks/T-0581.json`.
