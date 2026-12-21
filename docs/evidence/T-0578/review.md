# T-0578 - Redesign mockups for owner acceptance

Date: 2026-12-20
Task: T-0578 (lane integrator, P1)
Kanban card: `mxwjfkr0-p-pb26ej` - Mockup gate: display redesign mockup for owner acceptance
Epic: `mxwjes9q-c-v559og` - PDFXI design audit and frontend refinement
Depends on: T-0577 (target `docs/design/DESIGN.md` authored and UI review reconciled)

Status: **work complete, owner acceptance pending.** This is the mockup gate. No
D-01 through D-05 implementation has started, and none may start until the owner
accepts the displayed mockup.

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

- The command bar is icon-only (labels hidden by the narrow layout), each
  control keeping its accessible name and tooltip via `title`/`aria-label`.
- The bottom bar overflows into **More** (page controls and the zoom pair stay
  outside it), matching the documented overflow order.
- The document page is fit to the available canvas: it is **not clipped or
  overlapped** by the Tools panel (the defect observed on the 0.1.16 baseline in
  T-0572). The canvas keeps 680 pt of width between the panels, far above the
  320 pt minimum.
- Both panels remain docked at 1200x768 because the canvas stays above the
  minimum; the Tools header carries the collapse affordance for the overlay
  drawer path in DESIGN.md 8.1 when the canvas would fall below it.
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
| `screenshots/light-open.png` | `viewer-light-open.html` | 1440x900 | 155,377 |
| `screenshots/dark-open.png` | `viewer-dark-open.html` | 1440x900 | 157,159 |
| `screenshots/light-home.png` | `viewer-light-home.html` | 1440x900 | 65,697 |
| `screenshots/dark-home.png` | `viewer-dark-home.html` | 1440x900 | 65,775 |
| `screenshots/narrow-light.png` | `viewer-narrow-light-open.html` | 1200x768 | 129,428 |
| `screenshots/narrow-dark.png` | `viewer-narrow-dark-open.html` | 1200x768 | 130,597 |
| `screenshots/index.png` | `index.html` | 1440x2120 | 375,640 |

Every PNG was checked after capture: it exists, has the exact expected
dimensions, is non-blank (hundreds of distinct sampled colours, not a flat
fill) and was inspected with vision. All temporary browser profiles and
scratch files were deleted afterwards; only the committed PNGs and font
assets remain.

The mockup HTML is plain ASCII: separator dots are written as the
`&middot;` entity, so a file round-trip through a non-UTF-8 tool cannot
double-encode them. `index.html` was re-rendered after an earlier round-trip
had produced `Â·`; the regenerated `index.png` shows a single separator dot
(verified in a 2x crop) and the source contains no non-ASCII characters.

## Synthetic data

The open document is invented for the mockup: a fictional "Cedar Basin Sediment
Survey - 2024 Field Report", with invented stations, grain sizes, loads and
dates, and a schematic bed-elevation chart. Tab names, bookmark titles and the
"1.37 GB of 10.0 GB" library figure are placeholders. No owner document,
session, account, name or personal data is used, and no real PDF is opened.

## Owner acceptance gate

**Pending owner acceptance.** The orchestrator displays the mockup on the main
card and the owner accepts or rejects it. Until then:

- D-01 (typography), D-02 (palette), D-03 (layout/narrow), D-04 (states/motion)
  and D-05 (components/icons) remain blocked in Todo.
- This evidence does not claim owner acceptance and has not been through
  independent Review.

## Checks

Run in this repository. The final runs are made on the clean final commit and
their full output is kept in the logs named here.

| Check | Command | Log | Result |
| --- | --- | --- | --- |
| Docs links | `cargo xtask docs` | `target/integration/T0578-final-docs.log` | `DOCS OK` (mdbook not installed; book build skipped as in the existing environment) |
| Goal contract | `cargo xtask goal-verify --all` | `target/integration/T0578-final-goal-verify.log` | See log (runs on the clean final commit) |
| Memory | `python <opencode config>/plugins/project-memory/scripts/repo_memory.py check .` | `target/integration/T0578-final-memory-check.log` | `findings: []`, exit 0 |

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
- Owner acceptance and independent Review are outside this task's evidence.
