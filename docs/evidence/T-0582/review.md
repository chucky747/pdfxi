# T-0582 - Design audit D-04: interaction states, hit targets and motion

Card: `mxwjfr9c-17-xpwcof` (**Design audit D-04: Interaction states, hit
targets and motion**), subtask of epic `mxwjes9q-c-v559og` (redesign D-01
through D-05). Lane: integrator. Date: 2026-12-21. Target contract:
`docs/design/DESIGN.md` sections 6 (state matrix and components), 9 (motion),
10 (desktop interaction), 11 (accessibility) and 12 (anti-patterns), plus
finding D-04 in `docs/design/DESIGN_AUDIT.md`, implemented with `taste-skill`,
`stitch-skill`, `soft-skill` and `redesign-skill` under the DESIGN.md
calibration (a desktop document tool; web-only skill rules do not apply, see
DESIGN.md section 2).

The mockup gate is satisfied: the owner accepted the displayed redesign mockup
on 2026-12-21 (T-0578). D-01 typography, D-02 palette/materiality and D-03
layout/viewport contracts were preserved, not redesigned.

## What changed

### Motion tokens (`crates/pdfxi-app/src/design.rs`)

- New `design::motion` module with the DESIGN.md 9.1 tokens exactly:
  `m-instant` 0, `m-fast` 90 ms, `m-base` 140 ms, `m-slow` 200 ms,
  `m-overlay` 240 ms; `MAX` is 240 ms and the test asserts every token is at or
  below it. `Token::seconds()`/`label()` and `duration_for(token, reduced)` are
  pure; `set_reduced`/`reduced`/`duration` read the in-app preference from the
  frame; `animate`/`animate_value` call egui's own
  `animate_bool_with_time_and_easing` (`cubic_out`) / `animate_value_with_time`
  with the token duration; `animate_in` seeds a newly keyed element at zero so a
  new tab or message fades in instead of popping at its end state; `mix`
  interpolates colours for paint-only transitions.
- `design::apply` sets `style.animation_time` from the base token, so egui's own
  Area/window/popup fades and tooltip fades use the contract duration.

### Reduced motion

- `ShellPreferences` (`shell/preferences.rs`) gains `reduce_motion: bool`
  (default false), persisted in `shell.toml` next to the tools-panel flag. An
  older file without the key loads with motion on.
- The Settings gear popover gains a full-row **Reduce motion** checkbox and the
  preference is published to every widget at the start of `PdfxiApp::frame_ui`
  (`design::motion::set_reduced`), which also keeps `style.animation_time` on the
  mapped token.
- When on: every duration is `m-instant`, drawers appear and disappear
  instantly, the busy indicator is a static `Working…` label, and the scrim is
  immediate. Nothing is lost functionally.
- The operating system's animation preference is **not exposed** by egui or
  eframe on this stack, so the in-app preference is the honoured path; the limit
  is documented in `docs/book/src/gui.md`.

### Interaction states

- `shell/widgets.rs`: hover and press on the shared icon button, compact tool
  button, labelled tool button and text button are m-fast colour transitions on
  the fixed rect (no move, no relayout); the choices are `surface_hover` for
  hover and `accent_soft` for press. The text button animates its widget fill
  through the previous frame's response for the same auto id.
- `shell/rail.rs` and `shell/title_bar.rs`: rail items and inactive title tabs
  use the same m-fast hover/press wash; selected rail items, tabs, thumbnails
  and rows keep the one `SelectionStyle` (BUG-076 preserved).
- The shared focus ring is now painted **inside** the control's allocated rect
  (2 pt in the text colour, 1 pt offset) per DESIGN.md 6.13, and only on
  keyboard/programmatic focus. On the accent-filled Main/Danger focus visual it
  uses the on-accent label token: the text token is only 2.37:1 on the light
  pressed accent fill, below the mandatory 3.7 floor. DESIGN.md 3.6/6.13 record
  that refinement.
- New `shell_choice_row` (radio or checkbox): the whole label row is allocated
  and sensed, with the selected state and label reported to AccessKit. The
  Settings theme/window-control rows and the Reduce motion row use it.
- New `shell_busy`: a 1.2 s opacity pulse bound to the running state, or the
  static `Working…` label under reduced motion. Used by the Diagnose send and
  the assistant connection check (replacing egui spinners).

### Hit targets

- Choice rows are 32 pt high and span the available width; icon buttons clamp
  to 24 pt; the rail is 56x56; controls are 32 pt and rows 28 pt. Tests now pin
  the 24 pt minimum for icon buttons, painted text buttons and choice rows.

### Wheel isolation (`shell/document_view.rs`)

- The canvas used to read `input.smooth_scroll_delta` every frame, so a wheel
  anywhere in the window scrolled the document. Scroll and Ctrl+wheel zoom now
  apply only while the pointer is over the canvas rect and no egui Area (card,
  popup, menu) is under it. A wheel over the rail, pages panel or tools panel
  belongs to that surface.

### Drawer motion and tab switch (`ui.rs`, `document_view.rs`)

- Drawers animate their reveal over m-slow: a 12 pt slide in from their own edge
  plus a fade. Opening and closing both animate; the closing frames keep the
  drawer drawn but covered by a pointer-blocking layer so a half-visible control
  cannot run. Reduced motion jumps to the end state.
- A tab activation crossfades the page content over m-base, keyed by tab id.

### Status line and error banner

- The status line slides 8 pt and fades over m-slow on each new message.
- The error banner now uses the DESIGN.md 6.10 danger surface: `accent_soft`
  fill, `danger` summary text and a 2 pt danger left rule, with its existing
  recovery actions unchanged.

### Tooltips and shortcut copy

- The command bar's icon-only and overflow tooltips use the 10.5 pt caption role
  (egui keeps its default 500 ms delay, `panel` fill and e2 popup shadow).
- The stale `Ctrl+O` hint is `Ctrl+N` on the Home empty state and in the Help
  keyboard list; `docs/book/src/gui.md` now documents Ctrl+N as the canonical
  binding (Ctrl+O remains accepted as a legacy alias in the key handler). The
  Home test and a new Help test pin the copy.

## Observed defects, before and after

| # | Observed on 0.1.16 (T-0572) | Before in code | After | Proof |
| --- | --- | --- | --- | --- |
| 1 | Save button centre clicks ignored (Enter saved) | Not reproducible at HEAD: the shared `shell_button` allocates its full rect with `Sense::click`; the only shell paint over a button was the focus ring, painted outside the rect | Whole-rect contract pinned; focus ring moved inside; the Save prompt and the shared button are clicked at centre and near both edges with real pointer frames | `dialogs::tests::the_save_button_answers_a_click_across_its_whole_rect` (centre, left, right), `widgets::tests::a_shell_button_answers_clicks_across_its_whole_rect` (both themes, three points) |
| 2 | Light theme radio only hit on its circle | `ui.radio(...)` senses only its circle and text; the rest of the 200 pt settings row was dead | Full-width `shell_choice_row`, 32 pt high, whole row sensed, AccessKit name "Light" | `title_bar::tests::the_whole_light_radio_row_is_clickable` (real click 4 pt from the row's right edge selects Light), `widgets::tests::the_choice_row_is_a_full_width_named_target` |
| 3 | Wheel over the rail also scrolled the document | Canvas read the raw smooth scroll delta every frame, wherever the pointer was | Canvas gates wheel scroll and Ctrl+wheel zoom on pointer-over-canvas (and no Area under it) | `ui::widget_tests::wheel_over_rail_or_panels_never_scrolls_the_document` (rail, pages panel, tools panel leave the document offset unchanged; the canvas still scrolls) |
| 4 | Home/Help said Ctrl+O while the shell binds Ctrl+N | `Ctrl+O` string in `empty_state.rs` and `help.rs` | `Ctrl+N` everywhere; gui.md updated | `empty_state::tests::empty_home_guidance_fits_the_minimum_window` (queries Ctrl+N), `help::tests::shortcut_copy_names_the_real_open_binding` |

## Motion token mapping

| DESIGN.md 9.1 | Code | Applied to |
| --- | --- | --- |
| m-instant 0 | `motion::INSTANT`, duration under reduced motion | every transition when Reduce motion is on |
| m-fast 90 ms | `motion::FAST` | hover/press/focus colour on icon, tool, compact, rail, tab, choice and text buttons |
| m-base 140 ms | `motion::BASE` | egui's `style.animation_time` (dialog/tooltip/Area fades), tab-switch crossfade |
| m-slow 200 ms | `motion::SLOW` | drawer slide+fade, status-line slide+fade |
| m-overlay 240 ms | `motion::OVERLAY` | modal scrim fade in and out |

All interpolation goes through egui's animation manager on paint properties
(colour, opacity, an offset inside the fixed overlay band). No animation
triggers a relayout; the longest is 240 ms.

## State matrix mapping (DESIGN.md 6.1)

| State | Treatment |
| --- | --- |
| Idle | variant tokens; no accent unless primary or selected |
| Hover | animated wash to `surface_hover` (accent hover for Main), m-fast |
| Pressed | animated `accent_soft` wash with accent edge for neutral controls; Main/Danger step to their pressed accent fill; no movement |
| Focus-visible | 2 pt text ring inside the rect on keyboard/programmatic focus only (on-accent on accent fills) |
| Disabled | shared `disabled_fill`/`disabled_border`/`disabled_text`, reported disabled to AccessKit |
| Selected/active | shared `SelectionStyle` (accent_soft fill, accent outline, text label) |
| Loading | state-bound 1.2 s busy pulse or static `Working…` under reduced motion; print keeps its determinate progress bar |
| Error | inline danger text; the banner is now the danger surface |
| Empty | composed Home state and existing panel empty sentences |

## Tests and checks

Run in this repository with `CARGO_TARGET_DIR=target/integration`.

| Check | Command | Result |
| --- | --- | --- |
| Full library suite | `cargo test -p pdfxi-app --features ui,pdfium --lib` | **1482 passed, 0 failed, 6 ignored** (44.56 s; log `target/integration/T0582-dev-tests5.log`). The D-03 baseline was 1463 passed + 6 ignored; this task adds 19 test attributes. |
| Clippy | `cargo clippy -p pdfxi-app --all-targets --features ui,pdfium -- -D warnings` | exit 0 (`target/integration/T0582-clippy.log`) |
| Format | `cargo fmt --all -- --check` | exit 0 (final gate) |

New tests:

- `design::tests::motion_tokens_match_the_design_contract` - exact token
  values, order, labels and the 240 ms cap.
- `design::tests::reduced_motion_collapses_every_duration` - every token maps
  to 0 when reduced.
- `design::tests::motion_animation_respects_reduced_motion` - the published
  preference is read back, reduced animations return their target and a fresh
  fade starts mid-animation.
- `design::tests::motion_colour_mix_spans_the_endpoints` - colour blend and
  clamping.
- `widgets::tests::busy_pulse_has_a_one_point_two_second_period` - range,
  1.2 s period and smooth sine shape.
- `widgets::tests::reduced_motion_makes_the_busy_indicator_static` - the
  static label and the instant token under reduced motion.
- `widgets::tests::the_choice_row_is_a_full_width_named_target` - full-width,
  >=24 pt, named radio and checkbox rows.
- `widgets::tests::small_icon_buttons_never_shrink_below_the_24_point_target`.
- `widgets::tests::every_painted_shell_button_meets_the_hit_target`.
- `widgets::tests::a_shell_button_answers_clicks_across_its_whole_rect` - real
  pointer frames at the centre and near both edges, both themes.
- `dialogs::tests::the_save_button_answers_a_click_across_its_whole_rect` -
  the unsaved-changes prompt's Save at centre/left/right with real pointer
  frames, saving and closing each time.
- `title_bar::tests::the_whole_light_radio_row_is_clickable` - the row spans the
  popover and a click at its far right selects Light.
- `title_bar::tests::the_reduce_motion_checkbox_is_a_full_row_and_persists` -
  full-row click, in-memory preference and `shell.toml` round trip.
- `preferences::tests::reduce_motion_round_trips_and_defaults_off` - legacy file
  defaults and persistence.
- `help::tests::shortcut_copy_names_the_real_open_binding` - Ctrl+N present,
  Ctrl+O copy gone.
- `error_banner::tests::the_banner_uses_the_danger_surface_and_text` - banner
  fill and danger contrast in both themes.
- `ui::widget_tests::wheel_over_rail_or_panels_never_scrolls_the_document` -
  regression for the wheel leak.
- `ui::tests::drawer_entrance_animates_and_reduced_motion_is_instant` - the
  m-slow reveal animates in and out, and reduced motion is the end state.
- `shell::shots::interaction_review_pictures` - the evidence picture suite (no
  assertions; skipped without `PDFXI_SHOTS`).

Updated tests (contract changed, with justification):

- `main_button_hover_ring_is_visible_in_a_real_frame` became
  `main_button_hover_changes_the_fill_without_a_focus_ring`, and the primary
  ring tests now assert the inside ring on focus only. Justification: DESIGN.md
  6.13 restricts the ring to focus-visible and 3.7 requires it inside the
  control; the hover cue is the fill change.
- Ring pixel probes now sample inside the rect instead of 3 pt outside, for the
  same reason.

## Visual review (vision, synthetic fixtures only)

Real-frame offscreen captures of the shipped shell (software rasterizer via
`shell::shots`, no owner data; fixture
`fixtures/realworld/microsoft-excel-2019-sample.pdf` and an empty Home state)
were rendered at 150% DPI into `docs/evidence/T-0582/screenshots/` (32 PNGs):

| Logical size (pt) | Physical | Class | Frames |
| --- | --- | --- | --- |
| 1280x800 | 1920x1200 | Standard | home-empty, settings, unsaved, file-changed, error-banner, pages, tools (light and dark) |
| 800x512 | 1200x768 | Minimum (8.2 reference) | the same seven screens (light and dark) |
| 560x480 | (sheet) | - | states-hover and states-pressed (light and dark) |

Inspected with vision in this session: `light-settings-800x512`,
`dark-settings-1280x800`, `light-unsaved-800x512`, `light-file-changed-800x512`,
`light-home-empty-800x512`, `dark-tools-800x512`, `light-error-banner-800x512`,
`light-states-hover`, `dark-states-pressed`. They show: the Ctrl+N Home hint;
the full-width Settings rows with the selected radio dot, the Reduce motion
checkbox and the danger-free popover; the Save prompt with its inside focus
ring on Save; the file-changed dialog; the tools drawer at its end state; the
error banner on the danger surface with its left rule; the state sheet with
selected/idle/checked/unchecked rows, idle/active icon and tool buttons, a
hovered, focused and disabled button, and the busy pulse.

### DESIGN.md / D-04 checklist

| Item | Verdict |
| --- | --- |
| 6.1 hit targets >=24x24 pt pointer (32 touch-capable) | PASS - icon clamp test, painted-button test, choice-row test; rail 56x56, controls 32, rows 28 |
| 6.1 whole label row for checkbox/radio | PASS - `shell_choice_row`; Settings rows and the Light row click test |
| 6.1 hover/pressed/focus-visible/disabled/selected ladder | PASS - animated m-fast hover/press, inside focus ring, shared disabled/selection tokens; state sheet inspected |
| 6.2 buttons, icon-only 28/32 with tooltip and accessible name | PASS - compact button is 32x32 with its label as AccessKit name and a caption tooltip; animated states |
| 6.7 inputs: label rows, invalid danger text | PASS for the observed surface - choice rows full target; the banner and field errors use danger text |
| 6.10/6.11 error state | PASS - banner on `accent_soft` with danger text/rule and recovery actions; busy indicator state-bound |
| 6.12 wheel over a panel scrolls that panel | PASS - document gate and regression test |
| 6.13 focus ring 2 pt text, 1 pt offset, inside, focus-visible only | PASS - inside ring; only `has_focus`; on-accent on accent fills; tests updated |
| 9.1 tokens exactly 0/90/140/200/240 | PASS - `motion_tokens_match_the_design_contract` |
| 9.1/9.3 nothing over 240 ms | PASS - cap test; every call uses a token |
| 9.1 animate paint properties with egui, never relayout | PASS - `animate_bool_with_time`/`animate_value_with_time`; rects fixed |
| 9.2 hover/press/focus m-fast | PASS - shared controls |
| 9.2 tab switch m-base crossfade | PASS - canvas crossfade keyed by tab id (`animate_in` tested) |
| 9.2 drawer slide+fade m-slow, opens and closes | PASS - 12 pt slide + fade, exit non-interactive; `drawer_entrance_animates_and_reduced_motion_is_instant` |
| 9.2 dialog fade m-base, scrim m-overlay | PASS - `style.animation_time` = m-base for egui Area fades; scrim fades over m-overlay |
| 9.2 toast/status slide 8 pt + fade m-slow | PASS - status line |
| 9.2 busy 1.2 s pulse only while running | PASS - `busy_pulse` period test; only drawn in the running branch |
| 9.2 shimmer/pulse the only loops | PASS - no new loops; the pulse is state-bound |
| 9.3 banned motion absent | PASS - no bounce/spring/parallax/perpetual decorative loop; the longest transition is 240 ms |
| 9.4 reduced motion honoured, in-app preference | PASS in app - preference persisted and applied; OS preference STATED LIMIT (not exposed by egui/eframe here) |
| 9.4 reduced motion: instant, static busy, drawer instant, functional parity | PASS - tests for token mapping, busy text and drawer instant |
| 10 shortcuts match bindings | PASS - Ctrl+N copy; Ctrl+O stays a legacy alias |
| 10 tooltips 500 ms, 10.5 pt, e2 panel | PASS for the command bar - default 500 ms delay, caption role, e2 popup shadow; other tooltips keep egui's body size (limit) |
| 11 accessible names, disabled in tree, no colour-only status | PASS - choice rows and buttons report names/enabled; existing a11y tests green |
| 12 anti-patterns | PASS - no emoji, no second accent, no glow, no custom cursor, no >240 ms animation, no layout animation |
| D-01 typography preserved | PASS - no type role changed; caption used for tooltips |
| D-02 palette/materiality preserved | PASS - tokens unchanged; the banner uses existing danger/accent_soft |
| D-03 layout/viewport preserved | PASS - full suite green, including drawer/docking/command-bar tests |

### The four design skills, adapted to egui desktop

| Skill | Requirement | Verdict |
| --- | --- | --- |
| taste-skill | Full interaction cycles (loading, empty, error, tactile feedback), no emoji, one accent, density over marketing air | PASS - states and feedback implemented on the existing tokens; DESIGN.md calibration keeps the desktop density |
| stitch-skill | Component behaviours encode interaction states and motion philosophy | PASS - DESIGN.md 6/9 is the semantic contract and `design::motion`/state helpers are its code |
| soft-skill | Micro-interactions, spatial rhythm, nested surfaces; motion with mass, adapted from web overrides | PASS - m-fast washes, m-slow drawer, existing bezel/elevation kept; no scale that moves neighbours |
| redesign-skill | Work with the existing stack, fix priority order, do not break functionality | PASS - egui kept, no migration, full suite green; hover/active states first, then loading/empty/error, then polish |

## Memory

`repo_memory.py check .` after the code changes reported four `source-changed`
findings on three notes: `egui-test-harness-lessons` (widgets.rs,
widget_tests.rs), `pdfxi-design-system` (DESIGN.md) and
`rail-short-window-scroll` (rail.rs). Each note was re-read against the current
sources and revalidated through the reviewed helper (`propose --draft`, then
`apply --reviewed`); no claim text was weakened and no note or `MEMORY.md` was
hand-edited. Fresh check: exit 0, `count=25`, `source_changed=0`,
`unrecorded=0`, `unresolved_claims=0`, `incomplete=0`
(`target/integration/T0582-memory-check.log`).

## Stated limits and follow-ups

- The captures are offscreen software-rasterizer frames, not an interactive
  live GPU session; sub-pixel shaping and shadow feathering may differ on a
  live display. The host is fixed at 150% DPI, so a 100% capture is a stated
  host limit (the layout harness also draws at 1.0/1.5/2.0 pixels-per-point).
- The captures are end states. Motion is proven by the animation tests, not by
  a mid-transition screenshot; the offscreen frame loop advances 0.5 s per
  frame, so it settles animations between frames.
- The OS animation preference is not exposed by egui/eframe on this stack; the
  in-app Reduce motion preference is the honoured path. This is recorded in
  `docs/book/src/gui.md`.
- The two busy sites (Diagnose send, assistant connection) have no determinate
  fraction, so reduced motion shows the static `Working…` label without a bar;
  a fake bar was not invented. The print job keeps its real determinate bar.
- The Save centre-click anomaly could not be reproduced at HEAD; the whole-rect
  contract is now regression-tested at the prompt and on the shared button. If
  the original cause was in the 0.1.16 installed build only, this task pins the
  behaviour rather than claiming a reproduced root cause.
- Ctrl+O remains accepted as a legacy alias in the key handler; only the shown
  copy moved to the canonical Ctrl+N.
- Tooltips outside the command bar still use egui's default body size; the
  10.5 pt caption is applied on the icon-only toolbar path the contract names.
- `crates/pdfxi-app/src/shell/edit_tool.rs` (T-0558) and
  `crates/pdfxi-app/src/shell/session.rs` (T-0565) are claimed by other lanes and
  were not edited.
- Insertion-state motion for the remaining egui-native widgets (menus, combo
  boxes) relies on egui's own `animation_time` (m-base) rather than a per-widget
  token.

## Status

Implementation, tests and visual evidence are complete in this session.
**Independent Review is pending**: this record does not claim Reviewer
acceptance, and the card stays in Review until the Reviewer returns ACCEPT.
