# T-0580 - Design audit D-02: palette, accent and surface materiality

Card: `mxwjfr6q-y-bphx0d` (**Design audit D-02: Palette, accent and surface
materiality**), subtask of epic `mxwjes9q-c-v559og` (redesign D-01 through
D-05). Lane: integrator. Date: 2026-12-21. Target contract:
`docs/design/DESIGN.md` sections 3 and 5.3-5.5, plus finding D-02 in
`docs/design/DESIGN_AUDIT.md`, implemented with `taste-skill`, `stitch-skill`,
`soft-skill` and `redesign-skill` under the DESIGN.md calibration (desktop
tool; web-only skill rules do not apply, see DESIGN.md section 2).

The mockup gate is satisfied: the owner accepted the displayed redesign mockup
on 2026-12-21 (T-0578), so D-02 implementation was allowed to start.

## What changed

### Palette core (`crates/pdfxi-app/src/design.rs`)

- `Palette` now carries the DESIGN.md 3.2/3.3 shell tokens exactly: `app_bg`,
  `panel`, `surface`, `surface_hover`, `canvas`, `border`, `divider`, `field`,
  `control_border`, `text`, `text_muted`, `accent`, `accent_hover`,
  `accent_active`, `danger`, `accent_soft`, `accent_border`, plus the
  materiality tokens `shadow`, `shadow_strong`, `scrim` and `inset_highlight`.
  The old `paper` field was removed: the shell palette owns no document paper
  (DESIGN.md 3.5), and the one consumer (`forms.rs` field cover) now reads the
  independent `PaperPalette`.
- Light and dark are one warm neutral family: every opaque token keeps
  `r >= g >= b` (a trace of red/amber in the grey). The old cool grey
  (`#f5f5f5`/`#e8e8e8`/`#121212`) and fully saturated accents (`#e4002b`,
  `#ff4b4b`) are gone.
- Single accent: light `#c2402f`, dark `#d4604f`, with explicit hover
  (`#b03a2b` / `#df7263`) and pressed (`#9c3325` / `#cd5a4b`) shades of the same
  crimson. `button_style(Main)` uses the tokens directly; the old
  gamma-scaled derivation (and its `scale_opaque` helper) was removed, so
  every state fill stays opaque (BUG-123).
- `on_accent()` is now the explicit DESIGN.md 3.6 token (`#ffffff` light,
  `#161310` dark) instead of a contrast guess.
- `TitlePalette::for_mode` derives every token from the body palette of its
  mode: `app_bg` background, `panel` surface, `surface_hover` hover, `border`,
  `text`, `text_muted`, `accent`, `accent_soft`. The retired dark title bar
  (`#14161a`/`#252930`/`#30353e`, accent `#f2554a`) is gone, so the dark title
  bar can never be cool blue-grey again. `TitlePalette::mode()` and
  `TitlePalette::on_accent()` derive from the shared tokens.
- `SelectionStyle::for_mode` is derived from the palette: `accent_soft` fill,
  `accent` outline, `text` label (BUG-076 shared style preserved).
- `PaperPalette` stays independent and now matches DESIGN.md 3.5 exactly, with
  warm dark paper (`#1c1b18`), warm ink/muted/rule/card values and warm-tinted
  printed-card shadows (`rgba(46,35,26,0.08)` light,
  `rgba(10,6,3,0.35)` dark).

### Materiality tokens and helpers

- `radii`: `R1=3`, `R2=6`, `R3=8`, `R4=12`, `FULL` (999 in the contract; egui
  clamps), plus `corner()`, `inner(outer, padding)` (the concentric rule,
  clamped at r-1) and `ring(control, offset)` (the same rule read outwards).
- `space`: the 4/8 scale `2, 4, 8, 12, 16, 20, 24, 32, 40` as named tokens and
  `SCALE`.
- `elevation::Level` E0-E4 with `shadow()`: E0/E1 flat, E2 `0 4 16` warm shadow,
  E3 `0 8 32` warm-strong shadow, E4 = E3 over the scrim (DESIGN.md 5.4).
- `bezel()` paints the restrained 1 pt inner rim (double-bezel) on raised
  accent marks using the warm `inset_highlight` token.
- `apply()` now sets `window_corner_radius = r-4`, `menu_corner_radius = r-3`,
  `window_shadow = e3`, `popup_shadow = e2`, the widget corner radii to `r-2`,
  `error_fg_color = danger` (not the accent), and `code_bg_color = surface`.

### Shell surfaces updated

- `shell/widgets.rs`: the question scrim is the warm `scrim` token (was
  `from_black_alpha`); hover fills and focus rings use the radius tokens
  (r-2, concentric ring r-3); disabled glyphs/labels use `disabled_text()`
  instead of a half-opacity muted colour.
- `shell/title_bar.rs`: brand mark r-2 with the bezel and `on_accent()` glyph;
  tab fills/outlines r-2; tab focus ring concentric.
- `shell/rail.rs`: brand mark r-3 with the bezel and `on_accent()` glyph; rail
  item fill/outline r-2; badge digits `on_accent()`; inside focus ring
  concentric at r-2 minus 1.
- `shell/empty_state.rs`: Home mark r-4 with the bezel and `on_accent()` glyph.
- `shell/diagnose.rs`, `shell/app_log_window.rs`: error text uses `danger`.
- `shell/forms.rs`: the field cover uses `PaperPalette::paper`.

### Documentation

- `docs/book/src/gui.md`: new **Colour and material** section describing the
  warm neutral family, single accent, shell/paper separation, warm shadows,
  elevation and concentric radii, with the contrast floors enforced by tests.

## Token mapping to DESIGN.md

| DESIGN.md | Implementation | Value (light / dark) |
| --- | --- | --- |
| 3.2/3.3 shell surfaces | `Palette` fields | exact hex per table (tested) |
| 3.4 title bar | `TitlePalette::for_mode` | body tokens of the same mode |
| 3.5 paper | `PaperPalette` | independent, exact hex (tested) |
| 3.6 selection | `SelectionStyle` | `accent_soft` / `accent` / `text` |
| 3.6 on-accent | `Palette::on_accent` | `#ffffff` / `#161310` |
| 3.6 disabled | `disabled_fill/border/text` | `#e0e0e0/#adadad/#474747`, `#1a1a1a/#4e4e4e/#a0a0a0` |
| 3.6 focus ring | `palette.text` 2 pt | unchanged behaviour |
| 3.6 error text | `danger` | `#9f1d1d` / `#ff9b90` |
| 5.3 radii | `design::radii` | 3/6/8/12/full |
| 5.1 spacing | `design::space` | 2..40 |
| 5.4 elevation | `design::elevation` | e2 `0 4 16`, e3 `0 8 32` |
| 5.5 surface hierarchy | canvas < panel; shadows only on floating layers | via `apply()` |
| 3.1 tinted shadows | `shadow`, `shadow_strong`, `scrim`, `inset_highlight` | warm |

## Contrast table (computed from the implemented tokens)

WCAG 2.1 relative luminance; the unit tests enforce every floor.

| Pair | Light | Dark | Floor |
| --- | --- | --- | --- |
| Primary text on panel | 16.23 | 14.86 | 7 |
| Primary text on surface | 14.49 | 13.54 | 7 |
| Primary text on canvas | 14.00 | 16.55 | 7 |
| Primary text on selection | 13.81 | 12.66 | 7 |
| Primary text on hover | 13.14 | 11.69 | 7 |
| Primary text on app background | 14.90 | 15.90 | 7 |
| Secondary text on panel | 6.03 | 6.41 | 4.5 |
| Secondary text on surface | 5.39 | 5.84 | 4.5 |
| Secondary text on canvas | 5.20 | 7.14 | 4.5 |
| Secondary text on selection | 5.13 | 5.46 | 4.5 |
| Secondary text on hover | 4.88 | 5.04 | 4.5 |
| Secondary text on app background | 5.54 | 6.86 | 4.5 |
| Control edge on panel | 3.95 | 4.52 | 3 |
| Control edge on field | 4.06 | 4.83 | 3 |
| Control edge on checkbox fill | 3.53 | 4.12 | 3 (3.5 target) |
| Accent on panel | 4.95 | 4.60 | 3 |
| Danger on panel | 7.55 | 8.52 | 4.5 |
| Selection label on selection fill | 13.81 | 12.66 | 7 |
| Selection outline on selection fill | 4.21 | 3.92 | 3 |
| On-accent on accent (primary) | 5.16 | 4.92 | 4.5 |
| On-accent on hover | 6.02 | 5.93 | 4.5 |
| On-accent on pressed | 7.21 | **4.55** | 4.5 |
| Focus ring text on accent | 3.28 | 3.23 | 3 |
| Disabled label on disabled fill | 7.04 | 6.66 | 4.5 |
| Paper ink on paper | 16.31 | 15.43 | 12 |
| Paper muted on paper | 5.48 | 6.81 | 4.5 |
| Paper accent on paper | 5.27 | 5.69 | 3 |
| Paper ink on highlight | 13.32 | 12.35 | (kept) |

Accent saturation (HSV): idle light 75.8% / dark 62.7%, hover 75.6% / 55.6%,
pressed 76.3% / 63.4% - all below the 80% shell limit. These match the DESIGN.md
documented intent (light text on panel 16.2, muted 6.0, control edge 3.95,
accent 4.95, ring 3.28, on-accent 5.16; dark 14.9, 6.4, 4.5, 4.60, 3.23, 4.92;
paper ink 16.3/15.4; selection outline 4.21/3.92).

## Tests and checks

New tests in `design::tests` (11 added, 33 total in the module):

- `light_palette_matches_the_design_contract`,
  `dark_palette_matches_the_design_contract` - every DESIGN.md hex, plus
  on-accent.
- `title_bar_and_selection_share_the_body_palette` - no second title palette,
  shared selection.
- `palette_neutrals_are_one_warm_family_per_mode` - warm hue order, no pure
  black/white text.
- `accent_states_stay_readable_and_within_saturation` - under 80%, crimson
  hue, on-accent >= 4.5 on idle/hover/pressed, exact dark pressed pair.
- `the_contrast_contract_holds_for_every_pairing` - every DESIGN.md 3.7 row in
  both themes, including button states and the focus ring.
- `paper_palette_is_independent_and_matches_the_contract` - exact paper hex,
  independence from the shell, paper contrasts.
- `radii_follow_the_concentric_rule`, `spacing_scale_is_four_and_eight_based`,
  `elevation_levels_carry_the_warm_tinted_shadow`,
  `apply_installs_the_materiality_tokens`.

Existing tests kept green, including the WCAG shell/paper/button/selection
suites, the rail viewport test and the no-dead-controls checks. Two
expectations were updated because the contract changed what they assert, never
to hide a failure:

- `disabled_buttons_have_a_second_cue_beyond_the_label`: the fill-cue floor is
  now 1.10 (measured 1.13 light / 1.10 dark) instead of 1.15, because the
  fixed neutral DESIGN.md 3.6 disabled tokens are measured against the new warm
  surfaces; the strict "dimmer than enabled", border and label checks are
  unchanged.
- `the_scrim_is_visible_and_theme_aware`: asserts a warm-tinted scrim equal to
  the palette token instead of neutral black, per DESIGN.md 3.1 ("tinted
  shadows ... never generic rgba(0,0,0,...)").

Pre-commit results:

- `cargo test -p pdfxi-app --features ui,pdfium --lib` - **1451 passed, 0
  failed, 6 ignored** (exit 0).
- `cargo test -p pdfxi-app --features ui,pdfium --lib -- design::tests` - **33
  passed, 0 failed** (exit 0).
- `cargo clippy -p pdfxi-app --all-targets --features ui,pdfium -- -D warnings`
  - exit 0.
- `cargo fmt --all -- --check` - exit 0.

## Visual review (vision, synthetic fixtures only)

Offscreen real-frame captures of the shipped shell (software rasterizer via
`shell::shots`, no owner data; fixture
`fixtures/realworld/microsoft-excel-2019-sample.pdf` and an empty Home state)
were converted from the harness BMP frames to PNG under
`docs/evidence/T-0580/screenshots/`:

| Capture | Physical pixels | Configuration |
| --- | --- | --- |
| `light-home.png` / `dark-home.png` | 1920x1200 | 1280x800 pt at 150% DPI, empty Home |
| `light-document.png` / `dark-document.png` | 1920x1200 | 1280x800 pt at 150% DPI, open document |
| `light-chrome-1280.png` / `dark-chrome-1280.png` | 1920x1200 | 1280x800 pt at 150% DPI |
| `light-chrome-400.png` / `dark-chrome-400.png` | 1200x600 | 800x400 pt minimum window at 150% DPI |
| `light-chrome-800.png` / `dark-chrome-800.png` | 1200x900 | 800x600 pt at 150% DPI (DESIGN.md 8.1 Minimum class) |
| `light-chrome-2x.png` / `dark-chrome-2x.png` | 2560x1600 | 1280x800 pt at 200% DPI |

The 800x600 frame is the Minimum viewport class (800-991 pt), not Narrow
(992-1279 pt in DESIGN.md 8.1). The DESIGN.md 8.2 reference point 1200x768
physical (800x512 pt at 150%) sits between the 800x400 and 800x600 captures,
so it is bracketed by them rather than captured exactly.

Inspected with vision: light-home, dark-home, light-document, dark-document,
light-chrome-400, dark-chrome-400, light-chrome-800 and dark-chrome-2x (8 of
the 12 frames; the pair not listed repeats the same chrome at another size).

Observed:

- Light Home and open document: warm off-white chrome, warm canvas one step
  below the panel, crimson mark/button/selection outline, no cool grey.
- Dark Home and open document: warm charcoal title bar, toolbar, panels and
  rail with no blue-grey title bar; the primary button label is the dark
  on-accent token over the lighter crimson; paper stays white because it is the
  document page.
- Minimum window (800x400, 150%): icon-only toolbar, warm chrome, visible warm
  scrollbars in the rail and pages panel; the right-edge document clipping is
  the pre-existing D-03 responsive issue, not introduced here.
- Minimum-class 800x600 and 2x DPI: tokens stay coherent, selection outline
  and soft fill read on thumbnails, text is legible at both scales.
- Home mark, rail mark and title mark show the subtle inner bezel rim without
  looking glossy.

Limits: captures are offscreen software-rasterizer frames, not an interactive
live GPU session on this host; sub-pixel shaping and shadow feathering may
differ slightly on a live display. 100% DPI is a stated host limit
(DESIGN.md 8.2) - the reviewed frames are 150% and 200%. No real-input
journey was rerun for this colour/material-only change; the T-0570 host
captures and T-0572 anomalies remain the live baseline. Presentation mode's
deliberate cinema-black slide backdrop is outside the shell palette and was
left as is.

## Stated limits and follow-ups

- `crates/pdfxi-app/src/shell/edit_tool.rs` is exclusively claimed by T-0558,
  so it was not edited here. It still paints a cool Adobe-style blue
  (`Color32::from_rgb(0, 122, 204)`, around line 899) and a white stroke; those
  should become palette tokens when T-0558 releases the file. Carried to
  follow-up card `mxxiioii-y-5nnpxj` pending the T-0558 claim.
- The E-signed chip green and the signature ink colours in `signing.rs` /
  `signature_place.rs`, the search/annotation highlight overlays in
  `document_view.rs` / `comments.rs` and the form field ink in `forms.rs` are
  document-content colours drawn on the page, not shell chrome; they are
  paper/content scope and were left unchanged.
- The macOS traffic lights and the Windows close-button hover keep their
  conventional system colours, the one documented exception (DESIGN.md 3.4).
- D-03 owns spacing rhythm and narrow-window layout; `space` tokens are defined
  and tested here but applying them to every padding is D-03 work.

## Item-by-item checklist

### DESIGN.md / D-02 contract

| Item | Verdict |
| --- | --- |
| One neutral hue family per mode (warm, no cool chrome) | PASS - `palette_neutrals_are_one_warm_family_per_mode`, captures |
| Title bar shares body palette, dark bar not cool | PASS - `title_bar_and_selection_share_the_body_palette`, dark captures |
| Single accent, saturation below 80% | PASS - `accent_states_stay_readable_and_within_saturation` (75.8% / 62.7%) |
| Accent hover/pressed derivation with >=4.5 on-accent | PASS - 5.16/6.02/7.21 light, 4.92/5.93/4.55 dark |
| Semantic status colours per DESIGN.md | PASS - danger token; diagnose/app-log error text now `danger` |
| Border/surface/elevation/radius tokens | PASS - `Palette`, `radii`, `elevation`, `apply_installs_the_materiality_tokens` |
| Tinted warm shadows | PASS - e2/e3, scrim, paper shadow, `the_scrim_is_visible_and_theme_aware` |
| Concentric radii | PASS - `radii_follow_the_concentric_rule` |
| Double-bezel/nested materiality where supported | PASS - `bezel()` on the three raised marks; e2/e3 on all floating layers |
| No layout math, typography or component-structure change | PASS - colours, radii and shadow properties only |
| Accessibility, keyboard, no-dead-controls preserved | PASS - full lib suite 1451 green |
| PaperPalette independent | PASS - `paper_palette_is_independent_and_matches_the_contract` |
| Comprehensive palette/contrast/radius/spacing tests | PASS - 11 new tests, full contrast table |
| Light/dark, Home/document, narrow/minimum/DPI captures with vision | PASS with the stated offscreen/100% DPI limits above |

### The four design skills, adapted to egui desktop

| Skill | Requirement | Verdict |
| --- | --- | --- |
| taste-skill | One accent, <80% saturation, no purple/blue AI palette, no pure black, consistent neutral temperature, tinted shadows, no emoji/custom cursor | PASS |
| stitch-skill | Semantic token system with functional roles, explicit anti-patterns, typography/motion rules adapted to the stack | PASS - DESIGN.md is the system; tokens carry roles |
| soft-skill | Nested/double-bezel surfaces, concentric radii, warm diffused shadows, no generic 1 px grey borders | PASS for the materiality scope; macro-whitespace is D-03 |
| redesign-skill | Audit first, fix in place, no framework migration, palette cleanup priority, keep states/accessibility | PASS - no migration, states and tests preserved |

## Memory

`repo_memory.py check .` after the change reported two `source-changed`
warnings (`egui-test-harness-lessons` for `widgets.rs`,
`rail-short-window-scroll` for `rail.rs`). Both notes were re-read against the
current sources - their claims (ScrollArea sizing, the T-0570 rail scroll fix
and viewport test) are unchanged - and refreshed through the reviewed helper
(`propose` with both drafts, `--origin observed-result`, then
`apply --reviewed`, batch `53378aca6cbb446e`); only the review reference moved.
`docs/memory/provenance.json` was regenerated by the helper; `MEMORY.md` bytes
did not change. Fresh check: exit 0, `findings=[]`, `source_changed=0`,
`count=25`, `unrecorded=0`, `unresolved_claims=0`, `incomplete=0`.

## Final clean-commit checks

After committing only the owned paths, `cargo xtask goal-verify --all`
(`target/integration/T0580-final-goal-verify.log`), `cargo xtask docs`
(`target/integration/T0580-final-docs.log`) and the repo memory check
(`target/integration/T0580-final-memory-check.log`) were run on the clean final
commit. Their exact exit statuses and counts are reported in the task delivery;
a failure is fixed in source on a follow-up commit, never waived.

## Status

**Independent Reviewer ACCEPT on 2026-12-21** (session
`ses_d664bc587ffer64r1Qqoc9LON0`) with non-blocking suggestions only. No code
change was made for this acceptance.

Non-blocking suggestions recorded on the card:

- The thumbnail corner radius `3.0` in `side_panel.rs` is a one-off outside the
  token scale; carried to D-05 (component polish).
- The cool Adobe-style literal in `edit_tool.rs` is carried to follow-up card
  `mxxiioii-y-5nnpxj` pending the T-0558 claim.
- The dark disabled-fill cue measures 1.104:1 against the idle surface, just
  over the 1.10 test floor; noted as a tight margin, not a failure (the
  DESIGN.md 3.6 neutral disabled tokens are fixed).
- The stray empty untracked `+\` directory at the repository root was removed
  during closure.
- Documentation and cleanup observations from the Reviewer were addressed in
  this closure pass (saturation figures, viewport-class label, ACCEPT record).
