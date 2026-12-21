# T-0578 - Redesign mockups for owner acceptance

Date: 2026-12-20 (updated 2026-12-21)
Task: T-0578 (lane integrator, P1)
Kanban card: `mxwjfkr0-p-pb26ej` - Mockup gate: display redesign mockup for owner acceptance
Epic: `mxwjes9q-c-v559og` - PDFXI design audit and frontend refinement
Depends on: T-0577 (target `docs/design/DESIGN.md` authored and UI review reconciled)

Status: **independent Reviewer ACCEPT on 2026-12-21.** The owner accepted the
displayed mockup on 2026-12-21, and the Reviewer re-reviewed the fixes commit
`3099151` (dark pressed contrast, narrow accessible names, chart marker,
gallery grid, this checklist evidence) and returned ACCEPT. D-01 through D-05
may start under their own cards; this card is Done.

## What was built

A self-contained, static HTML/CSS mockup set of the native PDFXI viewer shell at
the target design in `docs/design/DESIGN.md` (egui/eframe shell per ADR 0003;
this mockup changes no Rust code). It uses the four project design skills:
`taste-skill`, `stitch-skill`, `soft-skill` and `redesign-skill`, adapted to a
desktop document tool rather than a marketing page.

The calibration is DESIGN.md's: **VARIANCE 4 / MOTION 3 / DENSITY 6**. Web-only
skill rules (centred-hero ban, `100dvh`, Tailwind/GSAP/Framer, perpetual motion)
are not carried into a native desktop shell; the skills' typography, palette,
materiality, spacing, state, component and anti-pattern principles are.

## Files

All paths are relative to the repository root. Everything is plain HTML/CSS with
relative links; there is no build tooling and no JavaScript.

| File | State |
| --- | --- |
| `docs/design/mockups/index.html` | Gallery that previews every state with scaled iframes and links, plus light/dark component-state specimens |
| `docs/design/mockups/viewer-light-open.html` | Open document, light theme, 1440x900 |
| `docs/design/mockups/viewer-dark-open.html` | Open document, dark theme, 1440x900 |
| `docs/design/mockups/viewer-light-home.html` | Home empty state, light theme, 1440x900 |
| `docs/design/mockups/viewer-dark-home.html` | Home empty state, dark theme, 1440x900 |
| `docs/design/mockups/viewer-narrow-light-open.html` | Narrow open document, light theme, 1200x768 |
| `docs/design/mockups/viewer-narrow-dark-open.html` | Narrow open document, dark theme, 1200x768 |
| `docs/design/mockups/assets/tokens.css` | Shared tokens, components and self-hosted `@font-face` rules |
| `docs/design/mockups/assets/fonts/geist-latin.woff2` | Geist latin subset (400/500/600), SIL OFL 1.1 |
| `docs/design/mockups/assets/fonts/jetbrains-mono-latin.woff2` | JetBrains Mono latin subset (400/500), SIL OFL 1.1 |
| `docs/design/mockups/assets/fonts/OFL-Geist.txt`, `OFL-JetBrainsMono.txt` | License texts from the official Google Fonts repository |
| `docs/design/mockups/assets/fonts/README.md` | Font provenance, subsets and refresh instructions |
| `docs/design/mockups/screenshots/light-open.png` | 1440x900 screenshot of the light open state |
| `docs/design/mockups/screenshots/dark-open.png` | 1440x900 screenshot of the dark open state |
| `docs/design/mockups/screenshots/light-home.png` | 1440x900 screenshot of the light Home state |
| `docs/design/mockups/screenshots/dark-home.png` | 1440x900 screenshot of the dark Home state |
| `docs/design/mockups/screenshots/narrow-light.png` | 1200x768 screenshot of the narrow light open state |
| `docs/design/mockups/screenshots/narrow-dark.png` | 1200x768 screenshot of the narrow dark open state |
| `docs/design/mockups/screenshots/index.png` | 1440x2120 screenshot of the gallery |

Viewing links (from this file): [`index.html` gallery](../../design/mockups/index.html),
the six viewer files beside it, and the committed
[`screenshots/`](../../design/mockups/screenshots/light-open.png) for the owner
to see the states without opening a browser.

The gallery iframes are scaled with CSS transforms only, so every preview works
under `file://` with no external JavaScript. Each preview also has an
"Open full size" link.

## The target aesthetic (four skills applied)

- **One system.** Warm neutral family in both modes, one crimson accent, Geist
  for UI and JetBrains Mono for every number (page counts, zoom, table values,
  storage). No Inter, no serif in chrome, no second accent.
- **Hierarchy first.** Type roles from DESIGN.md 4.2: Display (Home title),
  Heading, Title, Body, Label, Caption, Micro, Mono data. Weight and colour
  carry hierarchy before size.
- **Materiality without noise.** Hairline `e0` chrome, `e1` controls raised by
  fill and edge only, warm-tinted shadows only on the paper page and the Home
  mark. The nested/double-bezel treatment is used where it reads as hardware:
  thumbnail shells around paper pages, the gallery preview shells, the search
  field and the selected-page treatment. No glassmorphism, glow or gradient.
- **Rhythm.** 4/8 spacing scale; 12 pt panel padding; 16 pt section gaps;
  desktop density (32 pt controls, 28 pt rows, 56x56 rail items) rather than
  marketing air.
- **Tactile states.** Hover wash, pressed accent, 2 pt focus ring with 1 pt
  offset, selected (accent-soft fill + accent outline + text label), disabled
  tokens, active tab rule, active rail item.
- **Crisp canvas.** The document is a paper object with its own `PaperPalette`,
  independent of shell tokens, sitting in the recessed canvas.

## State mapping to DESIGN.md and the audit

| Mockup state | DESIGN.md | Audit finding addressed |
| --- | --- | --- |
| Light open document | 3.2 palette, 4 typography, 5 metrics/radii/elevation, 6 components, 8.4 composition | D-01 type roles, D-02 warm palette/one accent/tinted shadow, D-05 shared component language |
| Dark open document | 3.3 palette, 3.5 paper palette, 3.7 contrast pairs | D-02 (retires the cool blue-grey title bar and second accent) |
| Light Home | 6.11 Home empty state (mark, Display "Open a PDF", one primary Open, drop hint, keyboard hint - nothing invented) | D-04 (shortcut copy), D-02 |
| Dark Home | 3.3, 6.11, 9.4 | D-02, D-04 |
| Narrow open 1200x768 | 8.1 viewport classes, 8.2 1200x768 check row, 5.2 metrics | D-03 narrow resilience, D-04 states |
| Narrow gallery/state specimens | 6.1 state matrix | D-04, D-05 |

### Narrow window (1200x768)

- The command bar is icon-only. All 15 tool buttons now carry both `title` and
  `aria-label` matching their action (Open, Print, Rotate left, Rotate right,
  Fit, 1:1 Actual, Edit, Comment, Highlight, Sign request, Organize, Export,
  Assistant, Find, Tools); the zoom pair and every title-bar control already had
  accessible names.
- The bottom bar overflows into **More** (page controls and the zoom pair stay
  outside it), matching the documented overflow order.
- The document page is fit to the available canvas: it is **not clipped or
  overlapped** by the Tools panel (the defect observed on the 0.1.16 baseline in
  T-0572). The canvas keeps 680 pt of width between the panels, far above the
  320 pt minimum.
- Both panels remain docked at 1200x768 because the canvas stays above the
  minimum; the Tools header carries the collapse affordance for the overlay
  drawer path in DESIGN.md 8.1 when the canvas would fall below it. DESIGN.md
  8.1's narrow row describes one docked panel plus a drawer, so this
  interpretation is **recorded for D-03 to reconcile** against the narrow table
  when the implementation subtask runs.
- The page number field shows the keyboard focus ring; the Pages panel scrolls
  with the floating scrollbar style.

### Corrections carried into the copy

- Home shows **Ctrl+N**, the binding the shell actually uses, not the stale
  Ctrl+O hint (DESIGN.md 10, `docs/book/src/gui.md`).
- Only shipped surfaces appear: Home, Files, Recent, Starred, Pages, Comments,
  AI Assistant; the Tools list (Edit PDF, Comment, Place signature, Request
  signature, Organize Pages, Export PDF, Convert to PDF, Combine Files,
  Protect PDF, Redact, AI Assistant, Document properties); tab bar, command
  toolbar, rail, Pages panel with Bookmarks and library storage, canvas, bottom
  page/zoom/layout bar and status line. No removed v16 demo content (no cloud
  storage cards, no decorative avatars or avatar notifications, no AI marketing
  cards).

## Vision review checklist

Every state was rendered and read at its target viewport (plus 2x crops for
detail). The rows below say what was seen against each standard.

### DESIGN.md walk

| Standard | What was seen | Result |
| --- | --- | --- |
| 3.1 one warm neutral family per mode | Light shell is paper-warm (`#f3f0ec`, `#fbfaf8`, `#ede9e3`); dark shell is warm charcoal (`#161310`, `#1e1a16`, `#100e0c`). No cool blue-grey anywhere. | PASS |
| 3.1 one accent, saturation under 80% | Only the crimson (`#c2402f` light, `#d4604f` dark) on brand marks, the Home primary, selected rail/thumbnail/bookmark outlines, the active tab rule and the storage meter. No second accent. | PASS |
| 3.1 no pure black, no white text on black | Darkest surface is `#100e0c`; `#ffffff` appears only as document paper. | PASS |
| 3.1 tinted shadows | Page and floating shadows are `rgba(46,35,26,...)` in light and `rgba(10,6,3,...)` in dark. | PASS |
| 3.5 independent paper palette | Page ink, muted, rule, highlight and accent come from the paper tokens, not shell tokens; dark paper `#1c1b18` is distinct from the panel. | PASS |
| 3.6 state tokens | Selection fill/outline/label on rail, thumbnail and bookmark; on-accent label; disabled fill/border/text on the Home toolbar and bottom bar; focus ring on the narrow page field. | PASS |
| 4.1 Geist + JetBrains Mono, never Inter | Both families load from local WOFF2 (`FONTCHECK PASS`); no Inter in any file; fallback stacks declared. | PASS |
| 4.2 type roles | Display only on the Home title; Title on tabs and panel headers; Body in panels; Label on buttons; Caption for metadata; Micro on rail labels and overlines; Mono for all data numerals. | PASS |
| 4.2 mono numerals | `3 of 12`, `100%`, `3 / 12`, `1.37 GB of 10.0 GB`, table loads and dates all render in JetBrains Mono with tabular figures. | PASS |
| 4.2 body at or above 11 pt | UI body is 12; document body is 11; 9.5 is used only where the contract assigns Micro (rail labels, overlines). | PASS |
| 4.2 truncation with full-text tooltip | Tab labels ellipsize and now carry the full name in `title`; toolbar labels never wrap. | PASS |
| 5.1 4/8 spacing scale | Panel padding 12, section gaps 16, row inset 8, control padding 8x4; off-scale values found during this review were corrected. | PASS |
| 5.2 chrome metrics | Title 46, toolbar 56, rail 72 with 56x56 items, panels 224, bottom bar 44, status line 24, control 32, compact 28, tab 30, glyph 16. | PASS |
| 5.3 concentric radii | Only `r-1` (page, thumbnail paper), `r-2` (buttons, fields, tabs, rows), `r-3` (brand tile, preview frame), `r-4` (Home mark, preview shell), `r-full` (badges). No one-off radii. | PASS |
| 5.4 elevation | Chrome and panels are flat hairlines; controls are e1 fill + edge; only the document page and the Home mark carry shadows. | PASS |
| 5.5 surface hierarchy | Light: canvas `#ede9e3` under the white page, panels a quiet sheet above it. Dark: canvas darkest, page above it, panels above the page. | PASS |
| 6.2 buttons and states | Primary, secondary, ghost, danger (gallery) and disabled variants; hover and pressed specimens; dark pressed contrast corrected (see below). | PASS |
| 6.3 tabs | 30 tall, top radius, active panel fill with a 2 pt accent underline, muted inactive label, close glyph on the active tab, hover wash. | PASS |
| 6.4 rail | 72 wide, 56x56 items, 16 glyph over a 9.5 label, shared selection style, badge pill, vertical scroll. | PASS |
| 6.5 tool rows | 28 tall with 8 inset, 16 glyph, 12 label, hover and selected states, dividers between groups. | PASS |
| 6.7 inputs | Search field 32 tall with field fill, control border, `r-2` and a muted hint; focus ring shown on the narrow page field. | PASS |
| 6.12 scrollbars | Thin warm thumb on a transparent track in the Pages panel and the canvas. | PASS |
| 6.13 focus ring | 2 pt `text` ring with 1 pt offset on the narrow page field. | PASS |
| 7 icon language | One 16 pt box, 1.7 primary / 1.4 secondary strokes, round caps and joins; Request signature has its own document-and-arrow glyph rather than sharing the signature glyph. | PASS |
| 8.1 standard viewport | At 1440x900 the full chrome and labelled command bar fit with no clipping; the page scrolls vertically in the canvas. | PASS |
| 8.1 narrow viewport | At 1200x768 the command bar is icon-only, the bottom bar overflows into More, and the document is neither clipped nor overlapped. | PASS |
| 8.2 DPI checks | The 150% DPI behaviour cannot be observed from a static CSS mockup; it belongs to the D-03 implementation check. | STATED LIMIT |
| 9 motion | Transitions are 90/140/200/240 ms on the standard curve; no perpetual loop or layout animation. A static mockup shows end states only. | PASS (static) |
| 11 accessibility | Every icon-only button has an accessible name (audited: 0 unnamed in both narrow pages); tables and the figure carry semantics; contrast follows the token floors. | PASS |
| 12 anti-patterns | No emoji, Inter, serif, pure black, glow, gradient text, purple/blue, second accent, mixed neutral families, custom cursor, overlapping content, 3-card row, filler copy, generic names, fake round numbers, spinner-only loading, one-off radii or web-only cargo cult (`height: 100%`, no `h-screen`/`100dvh`). | PASS |

### Four skills walk

| Skill | Checklist item | What was seen | Result |
| --- | --- | --- | --- |
| taste-skill | Anti-emoji, no Inter, one accent, no neon/glow, no 3-column card row | Clean throughout; the gallery is a 2-column preview grid, panels are divider-separated, not carded. | PASS |
| taste-skill | Full interaction cycles (hover, pressed, focus, disabled, empty, loading, error) | Hover, pressed, focus, disabled and the composed Home empty state are shown; loading and error specimens are not in the set (see stated limits). | STATED LIMIT |
| taste-skill | Baseline VARIANCE 8 / MOTION 6 / DENSITY 4 | Consciously recalibrated by DESIGN.md 2 to 4 / 3 / 6 for a desktop document tool: fixed spatial memory, state-only motion, dense chrome. | PASS (adapted) |
| stitch-skill | Atmosphere, palette roles, typography, components, layout, responsive, motion, anti-patterns | All encoded in DESIGN.md and applied here; the dark mode is the same neutral family lit differently, not a second palette. | PASS (adapted) |
| stitch-skill | No centred hero when variance exceeds 4 | The centred Home empty state is allowed because VARIANCE is 4, not above it (DESIGN.md 2). | PASS |
| soft-skill | No banned fonts, icons, borders, shadows or motion | Geist only; custom thin vector icons; warm hairlines; tinted shadows; standard custom curve. | PASS |
| soft-skill | Double-bezel major containers, nested CTA, heavy section air, scroll entry animation | Double-bezel where it reads as hardware (preview shells, thumbnail shells, Home mark highlight); marketing scale, button-in-button and scroll reveals are not appropriate at DENSITY 6 / MOTION 3 and are overridden by DESIGN.md 2. | PASS (adapted) |
| redesign-skill | Typography, colour, layout, states, content, components, icons, code quality | Distinctive type with 400-600 weights and tabular numerals; one warm family; 2-column gallery; real states; invented realistic document; no generic card look; custom icons; semantic `header`/`nav`/`main`/`aside` and no design inline styles. | PASS |
| redesign-skill | Loading and error states provided | The Home empty state is provided; loading and error specimens are not in the set (see stated limits). | STATED LIMIT |

## Contrast

WCAG relative-luminance ratios for the button label on every primary fill
(DESIGN.md 3.7 requires 4.5:1 for a button label on every state, including
disabled):

| Mode | State | Fill | Label | Ratio | Result |
| --- | --- | --- | --- | --- | --- |
| Light | Primary | `#c2402f` | `#ffffff` | 5.162:1 | PASS |
| Light | Hover | `#b03a2b` | `#ffffff` | 6.024:1 | PASS |
| Light | Pressed | `#9c3325` | `#ffffff` | 7.207:1 | PASS |
| Dark | Primary | `#d4604f` | `#161310` | 4.922:1 | PASS |
| Dark | Hover | `#df7263` | `#161310` | 5.926:1 | PASS |
| Dark | Pressed (was `#c25343`) | `#cd5a4b` | `#161310` | **4.547:1** | PASS (was 4.065:1, FAIL) |

The dark pressed shade was the one failing state; `--active-accent` in
`.theme-dark` is now `#cd5a4b`. All other primary states already passed.

## Fonts and self-containment

The mockups are fully self-contained. Geist (400/500/600) and JetBrains Mono
(400/500) are vendored as latin-subset WOFF2 files under
`docs/design/mockups/assets/fonts/`, with their SIL OFL 1.1 texts from the
official Google Fonts repository. `assets/tokens.css` declares them through
relative `@font-face` URLs, and every external Google Fonts `<link>` was
removed from all seven HTML files, so no CSP or network error can occur and
the fallback stack is only a safety net.

Font rendering was verified in headless Chrome with a scratch probe page that
loads `assets/tokens.css`, forces each face with `document.fonts.load`, and
reports `document.fonts.check` for every weight. The rendered result was
`FONTCHECK PASS - geist400=true geist500=true geist600=true mono400=true
mono500=true`. The WOFF2 files were also checked for the `wOF2` signature and
non-zero size.

## Screenshots

Final PNG captures are committed under `docs/design/mockups/screenshots/` so
the owner can see every state in the board or chat without opening a browser.
They were rendered with the installed headless Chrome (Chromium) at
`--force-device-scale-factor=1`, a throwaway profile under the repository's
scratch directory (never a user profile), and the exact window size:

```text
chrome --headless=new --disable-gpu --no-first-run --force-device-scale-factor=1 \
  --user-data-dir=<scratch profile> --window-size=W,H --screenshot=<name>.png <file url>
```

| Screenshot | Source | Viewport | Bytes |
| --- | --- | --- | --- |
| `screenshots/light-open.png` | `viewer-light-open.html` | 1440x900 | 155,283 |
| `screenshots/dark-open.png` | `viewer-dark-open.html` | 1440x900 | 157,059 |
| `screenshots/light-home.png` | `viewer-light-home.html` | 1440x900 | 65,697 |
| `screenshots/dark-home.png` | `viewer-dark-home.html` | 1440x900 | 65,775 |
| `screenshots/narrow-light.png` | `viewer-narrow-light-open.html` | 1200x768 | 129,340 |
| `screenshots/narrow-dark.png` | `viewer-narrow-dark-open.html` | 1200x768 | 130,514 |
| `screenshots/index.png` | `index.html` | 1440x2120 | 375,221 |

Every PNG was checked after capture: it exists, has the exact expected
dimensions, is non-blank (hundreds of distinct sampled colours, not a flat
fill) and was inspected with vision. All screenshots were re-rendered after
this round's HTML/CSS changes. The two Home screenshots are byte-identical to
the previous round because nothing visible changed there; `index.png` changed
only through the dark pressed specimen (the gallery grid fix removes an
invisible layout overhang at 1440, not visible pixels). All temporary browser
profiles and scratch files were deleted afterwards; only the committed PNGs
and font assets remain.

The mockup HTML is plain ASCII: separator dots are written as the
`&middot;` entity, so a file round-trip through a non-UTF-8 tool cannot
double-encode them. `index.html` was re-rendered after an earlier round-trip
had double-encoded them (U+00C2 U+00B7); the regenerated `index.png` shows a
single separator dot (verified in a 2x crop) and the source contains no
non-ASCII characters.

## Synthetic data

The open document is invented for the mockup: a fictional "Cedar Basin Sediment
Survey - 2024 Field Report", with invented stations, grain sizes, loads and
dates, and a schematic bed-elevation chart. Tab names, bookmark titles and the
"1.37 GB of 10.0 GB" library figure are placeholders. No owner document,
session, account, name or personal data is used, and no real PDF is opened.

## Owner acceptance and review

The owner accepted the displayed mockup on **2026-12-21**, so the hard gate is
satisfied: D-01 (typography), D-02 (palette), D-03 (layout/narrow), D-04
(states/motion) and D-05 (components/icons) may start under their own cards.

Acceptance is not independent Review. The Reviewer returned CHANGES REQUESTED
on the first pass; the findings fixed in this follow-up are listed below, and
the Reviewer's ACCEPT remains the gate for moving this card to Done.

### Follow-up fixes (this commit)

1. Dark primary pressed fill `#c25343` -> `#cd5a4b`, raising the on-accent
   label contrast from 4.065:1 (FAIL) to 4.547:1 (PASS). Light pressed stays
   at 7.207:1.
2. `title` + `aria-label` added to all 15 icon-only toolbar controls in both
   narrow pages; an audit now finds 0 unnamed icon-only buttons (46 buttons
   per page, the rest carry visible text or an existing name).
3. Chart marker moved from `(362, 40)` to `(362, 60)`: the plotted cubic
   segment ends at the joint `(362, 60)`, so the open circle now sits on the
   curve (verified in a 2x crop). The four pages that carry the chart were
   re-rendered; the Home pages have no document chart.
4. Gallery preview grid `repeat(2, 616px)` -> `repeat(2, minmax(0, 580px))`
   (and the 1264 px media query to 580), matching the 580 px preview shell and
   removing the overhang past the 1280 px container.
5. Tab labels gained the full document name as a `title`; gallery specimen
   inline styles moved into classes.
6. This PASS/FAIL checklist, the contrast table, the refreshed screenshot
   metrics and the D-03 narrow-panel reconciliation note were added.

## Checks

Run in this repository. Exit statuses are 0 unless stated.

| Check | Command | Log | Result |
| --- | --- | --- | --- |
| Docs links | `cargo xtask docs` | `target/integration/T0578-T0579-closure-docs.log` | `DOCS OK` (mdbook not installed; book build skipped as in the existing environment), exit 0 |
| Goal contract | `cargo xtask goal-verify --all` | `target/integration/T0578-T0579-closure-goal-verify.log` | `GOAL VERIFIED` on the closure HEAD after T-0578 and T-0579 were marked verified; the log holds the fresh run and its exact SHA |
| Memory | `python <opencode config>/plugins/project-memory/scripts/repo_memory.py check .` | `target/integration/T0578-T0579-closure-memory-check.log` | `count=25`, `findings: []`, `source_changed=0`, exit 0 |

Visual review: every state was rendered in headless Chrome at its target
viewport and inspected with vision against DESIGN.md (layout, contrast,
overlap/clipping, type roles, states), then corrected. The final captures are
committed under `screenshots/`; their temporary browser profiles were deleted.
All captures use synthetic data only.

## Stated limits

- The mockups are static HTML at 100% CSS px; the 150% DPI behaviour in
  DESIGN.md 8.2 is an implementation check for D-03, not something a static
  mockup can prove.
- Fonts are self-hosted latin subsets, so text outside latin-1 (if it were ever
  added) would fall back; the fallback stack is declared for that case.
- Loading and error state specimens are not part of this mockup set: the gate
  covers the six required acceptance states, and the loading shimmer, busy
  indicator and inline error banner are specified for implementation by
  DESIGN.md 6.1, 6.10 and 6.11. Adding them was optional and was not done to
  keep the set focused.
- Owner acceptance and independent Review are both recorded above (Reviewer
  ACCEPT 2026-12-21).
