# T-0583 - Design audit D-05: component and icon language

Card: `mxwjfrdo-1d-5sryxs` (**Design audit D-05: Component and icon
language**), subtask of epic `mxwjes9q-c-v559og` (redesign D-01 through D-05).
Lane: integrator. Date: 2026-12-21. Base commit:
`0e60c380223a6af7d757088f8542cdf956727126`. Target contract:
`docs/design/DESIGN.md` sections 5.3/5.4/5.5, 6 (all components and the state
matrix), 7 (icon language), 10-12, plus finding D-05 in
`docs/design/DESIGN_AUDIT.md`, implemented with `taste-skill`, `stitch-skill`,
`soft-skill` and `redesign-skill` under the DESIGN.md calibration (a desktop
document tool; web-only skill rules do not apply, DESIGN.md section 2).

The mockup gate is satisfied: the owner accepted the displayed redesign mockup
on 2026-12-21 (T-0578). D-01 typography, D-02 palette/materiality, D-03
layout/viewport and D-04 states/motion/focus rings/hit targets were preserved,
not redesigned.

This record is written by the implementer. It does **not** claim Reviewer
acceptance; the independent Reviewer decides that.

## What changed

### Shared component language (`crates/pdfxi-app/src/design.rs`)

- New `design::components` module: one place for every DESIGN.md section 6
  metric and helper.
  - Tokens: control 32 / compact 28, glyph 16, `r-2` control radius, 2 pt focus
    ring at a 1 pt offset, tab 30 with a 2 pt rule and a 16 pt close glyph, rail
    gap 4, row 28 with an 8 pt inset and Body/MonoData roles, pill full radius
    with a 10.5 pt label and 4x8 padding, input 32 / `r-2` / 8x4 padding, card
    `r-4` with 16 pt padding, dialog 20 pt padding and a 560 pt max width, menu
    `r-3` with a 4 pt vertical pad and 28 pt items inset 8, tooltip 500 ms at the
    Caption role, icon strokes 1.7 / 1.4 / 2.0-2.2 on a 0.5 pt grid with a 1 pt
    safe margin.
  - Helpers: `tab_corner` (top-only `r-2`), `focus_ring_rect`/`focus_ring_radius`
    (concentric, inward), `paint_focus_ring` (the one 2 pt ring), `tooltip_text`,
    `pill_size`/`paint_pill` (neutral/accent/danger, mono counts),
    `paint_badge` (the compact in-item count badge) and `edge_fade` (a
    two-triangle mesh for an overflowing strip).
- `design::apply` now installs the component-level style: one 16 pt icon box
  with an 8 pt icon gap, 4 pt menu spacing, a 120 pt combo floor and the pinned
  500 ms tooltip delay; the existing `r-2` widget, `r-3` menu, `r-4` window,
  warm e2/e3 shadows, field fill, muted hint and danger error colour are kept.

### Icon language (`design::icon`, DESIGN.md 7)

- `Icon::ALL` lists all 59 glyphs so the contract can be tested exhaustively.
- Stroke widths are tokens (`components::ICON_STROKE` 1.7,
  `ICON_DETAIL` 1.4, `ICON_CHECK` 2.2 / `ICON_CHECK_MIN` 2.0), not literals.
- Points snap to the 0.5 pt icon grid at any drawn size.
- Closed polylines (folder, star, sparkle, protect, send) paint with round
  joins: epaint only tessellates miter joins, which spiked at acute star
  points, so a vertex disc plus the segments gives the contract join.
- Geometry normalised after the new tests measured it: the star/sparkle outer
  radius (miter spike removed, box fit), the sun ray span (was 10.6 pt from the
  centre, now inside the safe margin), the comment bubble (tail pulled the
  optical centre down 1.8 pt), the arrows (1.1 pt off-centre), the tools glyph
  (1.4 pt high) and the lock (1.3 pt low). `Minimize` was geometrically identical
  to `Minus` after grid snapping, so it is now a shorter, lighter dash - two
  commands never share one glyph.

### Components

- **Buttons (6.2).** `shell_compact_button` joins `shell_button` on the exact
  same paint path at 28 pt (the requested height is also the scope's interact
  height, so egui's 32 pt floor no longer overrides it). `shell_button_sized`
  keeps the grid form. Every variant keeps the state tokens, the shared focus
  ring and the accessible name.
- **Tabs (6.3).** The active tab now paints the 2 pt accent rule, tabs use the
  top-only `r-2` corner, a modified document paints a dot after the label
  (never an asterisk), the close x is the 16 pt glyph inside its 24 pt target,
  and an overflowing strip fades at the edge that hides more tabs. The dirty
  flag comes from the real `DocumentTab::is_dirty`.
- **Rail (6.4).** The Comments count is a full-radius pill with mono numerals
  instead of a fixed circle; the 56x56 item, shared selection style, micro
  label, scroll area and focus ring are unchanged (T-0570 preserved).
- **Rows, pills, inputs, cards, menus (6.5-6.9).** `shell_menu_item` is the one
  28 pt menu row (8 pt inset, shared hover/keyboard highlight, selection style,
  disabled tokens, focus ring). `shell_checkbox` is the inline form of the
  existing full-row choice paint: 16 pt `r-1` box, accent checked fill, whole
  label hit target, shared ring. Pills/badges paint through the component
  helpers. Default `ui.button`/`ui.checkbox` controls were replaced on the
  Help window, the error banner actions, Bookmarks, Comments, Notifications,
  the Assistant composer, the app log and the title-bar settings/identity
  popovers; the Redact and Protect cards now use the shared checkbox.
- **Banners and status (6.10).** The error banner keeps the D-04 danger surface
  and now paints its four actions through the shared sized button; the status
  line keeps its 24 pt row, muted info and danger failures.
- **Focus ring (6.13).** All new and converted controls use the shared inside
  ring; the previously default egui buttons on the converted surfaces now get
  it too.
- **Radii (5.3).** One-off values replaced with tokens: thumbnail tiles
  `3.0 -> r-2` at both list and grid sites (the carried D-02 finding), the
  storage bar `4.0 -> r-1`, Home recent row `6.0 -> r-2`, find/selection
  overlays `2.0 -> r-1`, comment markers `3.0 -> r-1`, signature block
  `6.0 -> r-2`, signature pad and signed chip `4.0 -> r-1`. A scan of the owned
  shell files leaves only 0.0 radii on scrims, dividers and handles.
- **Tooltips (10).** Every shell `on_hover_text` now goes through
  `shell_tooltip`, which applies the 10.5 pt Caption role; the frame fill
  (`panel`) and e2 shadow come from `design::apply`, and the delay is pinned at
  500 ms. The command bar already used the same role.

## Component mapping (DESIGN.md section 6)

| Contract | Implementation | Test / evidence |
| --- | --- | --- |
| 5.3 radii / concentric | `radii`, `components::CONTROL_RADIUS`, `paint_thumbnail_tile` | `radii_follow_the_concentric_rule`, `thumbnail_tiles_use_the_r2_component_radius` |
| 5.4 elevation e2/e3 | `elevation`, `design::apply`, card sheet | `elevation_levels_carry_the_warm_tinted_shadow`, `apply_installs_the_materiality_tokens` |
| 5.5 surface hierarchy | `Palette`, panel/canvas tokens unchanged | palette tests + captures |
| 6.1 state ladder | `ButtonStyle`, hover/press/focus/disabled on every shared control | existing button tests, state sheet captures |
| 6.2 buttons | `shell_button`, `shell_compact_button`, `shell_button_sized`, `primary_button` | `the_shared_component_heights_match_the_contract`, `button_styles_keep_text_readable_in_every_state`, `disabled_buttons_have_a_second_cue_beyond_the_label` |
| 6.3 tabs | `title_tab`: rule, top corner, dot, 16 pt close, edge fade | `the_active_tab_has_an_accent_rule_and_a_modified_dot`, `title_tab_paints_a_focus_ring`, `a_focused_tab_close_x_is_painted_and_ringed`, `light/dark-tabs-modified-1280x800.png` |
| 6.4 rail | `rail_item` 56x56, micro label, selection, pill badge | `rail_scrolls_to_the_bottom_entries_at_short_and_minimum_heights`, `rail_item_paints_a_focus_ring_inside_the_real_56_point_width`, captures |
| 6.5 rows/lists | `shell_tool_row`, `shell_menu_item` | `the_shared_component_heights_match_the_contract`, tools captures |
| 6.6 pills/badges | `components::paint_pill` / `paint_badge` | `pill_and_badge_follow_the_component_geometry` |
| 6.7 inputs | global field/edge/hint tokens, `shell_checkbox`, `shell_choice_row`, `text_box` | `control_edges_are_visible_in_both_themes`, `the_whole_light_radio_row_is_clickable`, component sheet B |
| 6.8 cards/dialogs | e3 window style, `card_scroll`, bounded page cards | `every_card_opens_inside_the_page`, card sheet, dialog captures |
| 6.9 menus/popovers | `shell_menu_item`, `menu_corner_radius`, e2 popup shadow | `the_shared_component_heights_match_the_contract`, settings popover capture |
| 6.10 banners/status | banner danger surface, shared action buttons, status line | `the_banner_uses_the_danger_surface_and_text`, status-line tests, error-banner captures |
| 6.11 loading/empty/error | existing busy/skeleton/empty states preserved | busy tests, Home and empty-panel captures |
| 6.12 scrollbars | one floating scroll style in `design::apply` | existing scroll tests |
| 6.13 focus ring | `components::paint_focus_ring` + inside-ring tests | ring tests in widgets, title bar, rail, Home |
| 7 icons | `Icon::ALL`, stroke tokens, grid snap, round joins | `every_icon_fits_the_glyph_box_with_a_safe_margin`, `every_icon_is_optically_centred`, `every_icon_primitive_snaps_to_the_half_point_grid`, `every_stroked_path_gets_round_caps_and_joins`, `icon_geometry_is_unique_per_glyph`, `icon_strokes_use_the_three_weights_and_the_passed_colour`, `the_icon_list_covers_every_variant_once` |
| 10 tooltips | `shell_tooltip` / `components::tooltip_text` | `component_tokens_match_the_design_contract`, `apply_installs_the_materiality_tokens` |

## Icon audit

- **One paint path.** Inside `icon` the real painter is shadowed by `Pen`, so
  the glyph body cannot bypass the contract: every primitive is snapped, every
  polyline gets round caps/joins, and every emitted primitive is recorded in
  tests.
- **Uniqueness.** Tessellated geometry (positions x4, alpha) is fingerprinted
  for all 59 glyphs; a copy-pasted body fails even under a new enum name. The
  command-bar chrome uniqueness test is kept.
- **Box and safe margin.** Every glyph paints inside the 16 pt box on screen
  (the anti-aliasing feather may touch the edge). The emitted geometry -
  centre lines plus half the stroke, circle centres/radii and rectangle
  centres/extents - stays inside the 1 pt safe margin
  (`every_icon_fits_the_glyph_box_with_a_safe_margin`).
- **Optical centring.** Every painted bound's centre is within 1 pt of the box
  centre in both axes.
- **Grid.** Every emitted point, centre, extent and radius is a multiple of the
  0.5 pt lattice relative to the box centre
  (`every_icon_primitive_snaps_to_the_half_point_grid`).
- **Round caps and joins.** Every stroked polyline is painted segment by
  segment with a filled disc of half the stroke width at every vertex and
  endpoint; the test pairs each recorded path with its join discs and checks
  the radius (`every_stroked_path_gets_round_caps_and_joins`).
- **Stroke.** Every pen-emitted stroke width is 1.7, 1.4 or inside 2.0-2.2;
  `Check` and `Form` carry a check-weight stroke.
- **Colour roles.** Each glyph is rendered with `text_muted`, `text`, `accent`
  and `disabled_text`; every vertex is either fully transparent black (the
  anti-aliasing feather) or exactly the passed role colour at full alpha, so an
  icon can never introduce another colour or a translucent tint.
- **Complete list.** `Icon::ALL` is checked against an exhaustive match with no
  wildcard: a new variant stops compiling until it has a position, and the
  position range fails until it is in `ALL`.

## Review round 2 (CHANGES REQUESTED)

Reviewer verdict: CHANGES REQUESTED (card comment `mxy2f01c-2q-pxoiux`). Every
blocking finding and the non-blocking items were fixed in follow-up commits on
top of `59d5ee5` (no amend, rebase or push).

| # | Finding | Fix | Proof |
| --- | --- | --- | --- |
| 1 | DESIGN.md 7 grid/round-join contract not met (only `p()` snapped; only 5 closed polylines round-joined) | `Pen` now shadows the painter inside `icon`: every emitted point/centre/extent/radius is snapped to the 0.5 pt lattice, every open and closed polyline is painted segment by segment with a half-stroke disc at every vertex and endpoint (epaint 0.33 has no join style), and filled paths keep their fill. Remaining unsnapped geometry (Refresh, Help, Moon, Rotate, Gear) is snapped at emission, and normalised where the new tests measured a box violation (Sun, Star/Sparkle, Rotate, Gear) | `every_icon_primitive_snaps_to_the_half_point_grid`, `every_stroked_path_gets_round_caps_and_joins`, strengthened colour/width/box tests; review and gui.md wording corrected |
| 2 | Component sheet B banner misrepresented the shipped banner | Sheet B now mirrors the shipped structure: full-width `accent_soft` surface, 2 pt danger left rule, danger message, four 32 pt shared actions right-aligned (Diagnose, Details, Copy, Dismiss); the card uses the shared `card_frame` | regenerated `light/dark-components-b-1280x800/800x512`, inspected with vision |
| 3 | `dark-tab-focus-1280x800.png` was a light frame | The tab-focus capture now calls `set_theme_for_picture(theme)`; the T-0583 file was regenerated and the pre-existing mislabeled `docs/evidence/T-0582/screenshots/dark-tab-focus-1280x800.png` was corrected from the same dark capture (no checkout was made: git checkout is forbidden in this workspace) | both dark images inspected: dark shell, focused tab with visible inside ring |
| 4 | Stale gate hash in review.md | The final gate log hash is recorded in the final checks table after the last commit | `target/integration/T0583-fix-goal-verify.log` sha256 |
| 5 | Pill test tautology, 11 pt mono count, unused tokens, missing apply assertions, icon-test gaps, missing checkbox/edge-fade/tab assertions, disabled-hover body text | The pill test asserts role colours, `r-full` radius, label role and the exact 10.5 pt font; the accent count is 10.5 pt mono; `BadgeKind::Danger` is defined in DESIGN.md 6.6 (sheet demo only) with a 4.5:1 check; `INPUT_*`, `RAIL_GAP`, `ROW_LABEL`, `CARD_*` (via `card_frame`) and `DIALOG_MAX_WIDTH` (via `dialog_width`) are wired into paint paths, while `DIALOG_PADDING` and `ROW_SHORTCUT` are honestly contract-only (egui owns window padding; no current row carries a shortcut); `widgets::tooltip_text` and `widgets::paint_focus_ring` now delegate to the component helpers; the apply test asserts combo width, menu spacing/margin and icon inner width; the icon recorder checks every emitted width and full-alpha colour; an exhaustive match guards `Icon::ALL`; new tests cover the inline checkbox row/`r-1` paint and the edge fade; the tab test asserts the 2 pt rule rows and a round dot; every `on_disabled_hover_text` explanation uses the 10.5 pt caption role | full suite below |

## Tests and checks

Run in this repository with `CARGO_TARGET_DIR=target/integration`.

| Check | Command | Result |
| --- | --- | --- |
| Full library suite | `cargo test -p pdfxi-app --features ui,pdfium --lib` | **1508 passed, 0 failed, 6 ignored** (48.42 s; log `target/integration/T0583-fix-tests.log`). Baseline at HEAD was 1492 + 6 ignored; this task adds 16 tests across both rounds. |
| Clippy | `cargo clippy -p pdfxi-app --all-targets --features ui,pdfium -- -D warnings` | exit 0, no warnings |
| Format | `cargo fmt --all -- --check` | exit 0 after `cargo fmt --all` |

The shell tool reports a non-zero wrapper status for cargo because PowerShell
5.1 turns cargo's stderr progress into a NativeCommandError; the cargo process
itself exits 0 (`LASTEXITCODE=0` checked) and the test result line above is the
authority.

The two picture-sheet functions paint variants for review and have no action to
dispatch, so they are named with a reason in the no-dead-controls scanner's
`FUNCTION_ALLOWLIST` (`crates/pdfxi-app/tests/ui_controls.rs`);
`repository_shell_has_no_dead_controls` passes.

New tests (16):

- `design::tests::component_tokens_match_the_design_contract`
- `design::tests::pill_and_badge_follow_the_component_geometry`
- `design::tests::every_icon_fits_the_glyph_box_with_a_safe_margin`
- `design::tests::every_icon_is_optically_centred`
- `design::tests::every_icon_primitive_snaps_to_the_half_point_grid`
- `design::tests::every_stroked_path_gets_round_caps_and_joins`
- `design::tests::icon_geometry_is_unique_per_glyph`
- `design::tests::icon_strokes_use_the_three_weights_and_the_passed_colour`
- `design::tests::the_icon_list_covers_every_variant_once`
- `design::tests::edge_fade_is_a_transparent_to_opaque_gradient`
- `ui::shell::widgets::tests::the_shared_component_heights_match_the_contract`
- `ui::shell::widgets::tests::the_inline_checkbox_is_a_whole_row_target`
- `ui::shell::widgets::tests::the_inline_checkbox_paints_the_r1_box`
- `ui::shell::title_bar::tests::the_active_tab_has_an_accent_rule_and_a_modified_dot`
- `ui::shell::side_panel::tests::thumbnail_tiles_use_the_r2_component_radius`
- `ui::shell::shots::component_review_pictures` (picture suite, no assertions;
  skipped without `PDFXI_SHOTS`)

Updated tests (contract refined, with justification):

- `design::tests::control_edges_are_visible_in_both_themes`: the checkbox
  corner assertion now pins the checkbox's own `r-1` token against the 16 pt
  box instead of the global widget radius. Justification: buttons and inputs
  need `r-2` while checkboxes need `r-1`, so one global widget radius cannot
  represent both; the checkbox is painted by the shared choice/checkbox helper.

## Visual review (vision, synthetic fixtures only)

Real-frame offscreen captures of the shipped shell (software rasterizer via
`shell::shots`, no owner data; fixture
`fixtures/realworld/microsoft-excel-2019-sample.pdf`, a synthetic empty Home
state and the design fixture set) were converted to PNG in
`docs/evidence/T-0583/screenshots/` (46 PNGs):

| Group | Sizes | Frames |
| --- | --- | --- |
| Component sheets A/B | 1280x800 and 800x512, light and dark | buttons (all variants, standard/compact/icon/disabled), tool rows, pills/badges, menu rows, status line, inputs (field/hint/invalid/search/combo/checkbox/radio), card, error banner |
| Modified tabs | 1280x800, light and dark | active tab with 2 pt rule, modified dot, close x; inactive tab |
| Real shell surfaces | 1280x800 and 800x512, light and dark | Home empty, Settings popover, unsaved prompt, file-changed dialog, error banner, Pages panel, Tools panel |
| State sheet | 560x480 | hover, settled pressed, reduced motion (from the D-04 suite) |

Inspected with vision in this session (round 1 and the regenerated round 2
set): `light-components-a-1280x800`, `light-components-b-1280x800`,
`light-components-a-800x512`, `light-components-b-800x512`,
`dark-components-a-800x512`, `dark-components-b-800x512`,
`light-tabs-modified-1280x800`, `dark-tabs-modified-1280x800`,
`light-tab-focus-1280x800`, `dark-tab-focus-1280x800` (and the corrected
`docs/evidence/T-0582/screenshots/dark-tab-focus-1280x800.png`),
`light-settings-800x512`, `light-tools-800x512`, `light-pages-800x512`,
`light-error-banner-800x512`. They show: one button paint across variants and
sizes, the pressed/selection accent wash, the 16 pt glyph box in tool rows, the
pill and compact badge forms, 28 pt menu rows with one highlight, the muted
status line and the danger failure line, the
field/hint/invalid/search/combo/checkbox/radio inputs, the `r-4` card with its
warm e3 shadow and bottom-right actions, the danger banner with its left rule
and four right-aligned shared actions, the active tab rule with the modified
dot and close x, the dark focused tab with its inside ring, the 56x56 rail
items with micro labels and the count pill, and the `r-2` thumbnail tile in the
Pages panel.

### DESIGN.md / D-05 checklist

| Item | Verdict |
| --- | --- |
| 5.3 radii concentric, no one-off radii | PASS - thumbnail/storage/recent/marker/signature literals moved to `radii`; only 0.0 on scrims, dividers and handles |
| 5.4 elevation e2 for popovers/menus/tooltips, e3 for cards/dialogs | PASS - `apply` keeps the warm e2/e3 shadows; card sheet shows e3 |
| 5.5 surface hierarchy | PASS - no surface token changed |
| 6.1 state matrix (idle/hover/pressed/focus/disabled/selected/loading/error/empty) | PASS - shared state tokens on every converted control; loading/empty/error states kept |
| 6.1 hit targets >= 24 pt | PASS - D-04 tests kept; compact 28, control 32, rail 56, close 24 |
| 6.2 Primary/Secondary/Ghost/Danger/Disabled, 32/28, 16 pt glyph, tooltip + name, pressed feedback | PASS - shared paint path; `More`, banner, card, help and row actions converted; remaining egui-native buttons inherit the token style but not the helper (limit) |
| 6.3 tab 30, top `r-2`, Title role, active rule, close 16 on active, modified dot, overflow fade/truncation | PASS - rule/dot/close/fade captured; truncation preserved |
| 6.4 rail 72, 56x56, 16 glyph over Micro, selection, scroll cue, pill badge | PASS - T-0570 scroll test kept; pill badge captured |
| 6.5 row 28, 8 inset, 16 glyph, body 12, mono shortcut muted, dividers | PASS for rows; the optional shortcut slot is a token only (no current row carries one - limit) |
| 6.6 pill `r-full`, 10.5, 4x8, neutral/accent/danger, mono counts | PASS for standalone pills; the in-item count badge is the compact 16 pt form (DESIGN.md 6.4 clarified) |
| 6.7 inputs field/edge/radius/height/padding, hint never content colour, label/helper/error stack, focus ring, 16 pt checkbox `r-1`, radio full row, invalid danger | PASS - global tokens plus the shared checkbox/choice row; label-above/helper/error stack exists on the card fields |
| 6.8 card `r-4`, 1 pt border, e3, 16 padding, title 16, body 12, actions bottom-right 8 gaps; dialog 20 padding, max 560, body scroll, actions visible, Escape | PASS for the shared card sheet and existing bounded dialogs; per-window padding still varies where a card has its own layout (limit) |
| 6.9 menu `panel`, `r-3`, e2, 1 pt border, 4 pad, 28 item, 8 inset, 12 label, mono shortcut right, shared hover, disabled, submenu one level, Escape/click-outside/action | PASS for the shell menu row and the More/zoom/layout menus; shortcut slot unused (limit) |
| 6.10 error banner, info/success, status line 24 muted/danger | PASS - captures and status tests |
| 6.11 loading/empty/error | PASS - D-04 busy/skeleton states kept; Home and panel empty states captured |
| 6.12 scrollbars one style, wheel isolation | PASS - D-04 wheel gate kept |
| 6.13 ring 2 pt text, 1 pt offset, `r-2`, inside, focus-visible only, on-accent on accent fills | PASS - shared helper; converted buttons get it |
| 7 icon set, uniqueness, 16 box, strokes, round caps/joins, 0.5 grid, 1 pt margin, optical centre, colour roles | PASS - the seven icon contract tests above |
| 10 tooltips 500 ms, 10.5 pt, panel, e2 shadow; keyboard path | PASS for shell tooltips; delay and role pinned |
| 11 accessibility: names, disabled in tree, no colour-only status, focus order | PASS - existing a11y tests green; converted widgets keep names and enabled state |
| 12 anti-patterns | PASS - no emoji, icon font, second accent, glow, custom cursor, one-off radii or >240 ms motion |
| D-01 typography preserved | PASS - type roles unchanged |
| D-02 palette/materiality preserved | PASS - palette untouched; shadows/radii tokens only |
| D-03 layout/viewport preserved | PASS - full suite green including layout/drawer tests |
| D-04 states/motion/focus/hit targets preserved | PASS - full suite green |

### The four design skills, adapted to egui desktop

| Skill | Requirement | Verdict |
| --- | --- | --- |
| taste-skill | One accent, no emoji, density, full interaction cycles, no generic default controls | PASS - variant matrix and states on the shared path; the remaining default widgets are listed as limits |
| stitch-skill | Semantic token system with component behaviours, not just values | PASS - `design::components` is the semantic layer and DESIGN.md 6 is the contract |
| soft-skill | Micro-interactions, spatial rhythm, nested surfaces, one lighting direction | PASS - m-fast state washes kept, e2/e3 warm shadows, concentric radii |
| redesign-skill | Audit first, fix in place, no framework migration, keep functionality | PASS - carried findings fixed, egui kept, full suite green |

## Memory

`repo_memory.py check .` after the code changes reported two `source-changed`
warnings: `egui-test-harness-lessons` (`widgets.rs`) and
`rail-short-window-scroll` (`rail.rs`). Both notes were re-read against the
current sources - their claims (kittest single-frame click, Ctrl+C copy,
ScrollArea sizing, posted drags; the T-0570 rail scroll fix and viewport test)
are unchanged - and were revalidated through the reviewed helper (`propose
--draft` for both, `--origin observed-result`, then `apply --reviewed`, batch
`c7f87002a1d6b74b`). The DESIGN.md 6.4 badge clarification later changed a
source of `pdfxi-design-system`; that note was re-read and revalidated the same
way (`propose`, then `apply --reviewed`). The no-dead-controls allowlist entry
for the two picture sheets changed a source of `no-dead-controls-gate`, which
was also re-read (the two-entry command allowlist and the literal-pattern
lesson are unchanged) and revalidated through the helper. No note, `MEMORY.md`
or `provenance.json` was hand-edited. Fresh check: `count=25`,
`source_changed=0`, `unrecorded=0`, `unresolved_claims=0`, `incomplete=0`
(`target/integration/T0583-final-memory-check.log`).

## Final clean-commit checks

After committing only the owned paths, these ran on the clean worktree at
`632fa55c0e555f06dc96fedd82d80245705af3d7` (round 2):

| Check | Command | Result |
| --- | --- | --- |
| Goal verification | `cargo xtask goal-verify --all` | `GOAL VERIFIED: 632fa55c0e555f06dc96fedd82d80245705af3d7`; `VERIFY OK`; `FEATURES OK: 146 rows, 142 verified (58 gui, 84 cli)`; log sha256 `710640d1e6b6a200251e1d727ad1bebdfbbfbdc3c3c7bad9bb3b30f260ccaccd` (`target/integration/T0583-fix-goal-verify.log`) |
| Documentation check | `cargo xtask docs` | `DOCS OK`; mdBook is not installed on this host, so the book build was skipped with a warning (`target/integration/T0583-fix-docs.log`) |
| Repository memory | `repo_memory.py check .` | exit 0, `count=25`, `source_changed=0`, `unrecorded=0`, `unresolved_claims=0`, `incomplete=0` (`target/integration/T0583-fix-memory-check.log`) |

## Stated limits and follow-ups

- The captures are offscreen software-rasterizer frames, not an interactive
  live GPU session; sub-pixel shaping and shadow feathering may differ on a
  live display. The host is fixed at 150% DPI, so a 100% capture is a stated
  host limit (the test harness itself draws at 1.0, 1.5 and 2.0).
- The captures are end states; motion is proven by the D-04 animation tests.
- The OS animation preference remains unexposed on this stack (D-04 limit).
- The compact in-item count badge is 16 pt with mono numerals instead of the
  10.5 pt 4x8 pill; DESIGN.md 6.4 now records that the accepted mockup's form
  applies inside a 56 pt item and 6.6 is for standalone pills.
- Menu and row shortcut slots are part of the token contract
  (`ROW_SHORTCUT`, mono right-aligned) but no current shell row or menu item
  carries a shortcut, so none was invented. `DIALOG_PADDING` is likewise
  contract-only: egui windows own their frame margin, and every card's inner
  padding is part of its own layout.
- Menus opened by egui's own `ComboBox` and `Popup::menu` (zoom, layout, split,
  app-log level) inherit the shared popup fill, shadow, radius and widget
  tokens, but their item height is egui's own; only the shell-painted menu rows
  use the 28 pt `shell_menu_item`.
- All shell `on_hover_text`/`on_disabled_hover_text` call sites now use the
  caption role. Tooltips egui itself creates inside a widget (for example a
  text edit's internal affordances) are outside that list.
- egui-native widgets that were not converted keep the global token style
  (radius, fill, edge, hint, danger, focus visual) but not the shell button
  helper: some actions in `dialogs.rs`, `diagnose.rs`, `organize_card.rs`,
  `command_bar.rs` overflow, `assistant_chat.rs` presets, `app_log_window.rs`
  and the comment thread Reply/Resolve buttons. `shell_small_button` keeps
  egui's default visuals with the shared focus ring. Converting every one of
  them is a larger surface than this card's evidence can prove, and the
  claimed files below are excluded.
- `crates/pdfxi-app/src/shell/edit_tool.rs` (T-0558) and
  `crates/pdfxi-app/src/shell/session.rs` (T-0565) were not edited; their
  remaining default widgets are outside this claim.
- The dialog 0.98 -> 1.0 settle scale remains unimplemented (carried D-04
  limit).
- The `E-signed` chip green in `signing.rs` is document-content ink on the
  page, not shell chrome (D-02 scope note); only its radius moved to a token.
- Per-window card padding still varies with each card's own layout; the
  shared card tokens are defined and used by the component sheet and the
  bounded-dialog helpers, not retrofitted into every window.
- The corrected `docs/evidence/T-0582/screenshots/dark-tab-focus-1280x800.png`
  is a dark-theme capture from the current tree (T-0583), because this
  workspace forbids `git checkout` of the old commit. It proves the D-04 claim
  (dark theme, inside focus ring) but its pixels include the later D-05 tab
  rule and dot.

## Status

**Independent Reviewer ACCEPT on 2026-12-21** (session
`ses_d6487051effeIg5nwCjGq9uCqU`) with no blocking findings. Every blocking and
non-blocking review finding is resolved across commits `421b1b4`, `4f88dc3`,
`6d575bb`, `59d5ee5`, `632fa55` and `5316511`; the final library suite is
1508 passed / 0 failed / 6 ignored. The card is marked verified in
`orchestration/tasks/T-0583.json`.

The one non-blocking observation the Reviewer left is recorded and stays: the
constant-range assertion in `component_tokens_match_the_design_contract`
(`ICON_CHECK_MIN..=ICON_CHECK` contains `ICON_CHECK`) is vacuous on its own; it
is superseded by the real stroke tests, `icon_strokes_use_the_three_weights_and_the_passed_colour`
and `every_stroked_path_gets_round_caps_and_joins`, which check every emitted
width and join radius from the pen.
