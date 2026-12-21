# PDFXI viewer design audit

Date: 2026-12-20.
Main card: `mxwjes9q-c-v559og` (T-0576).
Standard: the project frontend design skills `taste-skill`, `stitch-skill`,
`soft-skill`, and `redesign-skill`.

## Scope and method

The audit covers the current native PDFXI viewer shell (`pdfxi-app`, egui/eframe
per ADR 0003), not a framework migration. The web-oriented parts of the skills
(Tailwind, React, GSAP, browser-only viewport rules) are adapted to the existing
desktop Rust stack; the applicable principles (typography, palette, materiality,
spacing, interaction states, motion, component/icon language, anti-patterns,
and one design source of truth) are applied directly.

Evidence inspected:

- Product screenshots from the accepted 0.1.16 host qualification:
  `docs/evidence/T-0570/screenshots/host3-viewer-light-open.png` (light, open
  document), `host3-viewer-open.png` (dark, open document),
  `host3-viewer-home-empty.png` (dark Home), and
  `host3-viewer-narrow-top.png` (narrow 1200x768).
- `docs/evidence/T-0570/review.md` (real-input pass: 23 PASS / 0 FAIL; visual
  baseline).
- `docs/evidence/T-0572/review.md` (records the four pre-existing UI anomalies
  observed on the T-0570-qualified 0.1.16 baseline during the T-0572
  host-qualification human-tester pass; no UI source changed).
- `crates/pdfxi-app/src/design.rs`: palettes, `TitlePalette`, `PaperPalette`,
  `SelectionStyle`, typography install, widget styling, metrics, and
  `shell_layout`.
- `docs/design/UI_REVIEW.md` (historical v16 target/checklist),
  `docs/design/FEATURE_ACCEPTANCE.md`, and `docs/book/src/gui.md`.

## Strengths to preserve

- Strict contrast tests in both themes for shell surfaces, muted text, control
  edges, paper ink, button states, selection and disabled controls.
- One shared selection style across rail, side panel and title-bar tabs; clear
  disabled fill/border/text tokens.
- Pure black is avoided; the accent is reserved for actions/selection rather
  than decorative gradients; no purple/blue "AI" aesthetic.
- Custom vector icon set with a uniform glyph box and no icon-font dependency.
- Real empty Home state, inline error banner, keyboard/focus work, responsive
  command bar and bottom-bar overflow, and the T-0570 rail scroll fix.
- The native egui stack and existing accessibility/test contracts remain the
  implementation target.

## Findings

### D-01 — Typography system is not defined (High)

**Skills:** `taste-skill`, `stitch-skill`, `soft-skill`, `redesign-skill`.

**Evidence:** `design.rs::apply` sets only `TextStyle::Heading` to the default
proportional face at 16 pt and leaves the rest to egui defaults. Shell files
use ad-hoc proportional sizes (9, 9.5, 10, 10.5, 11, 11.5, 13, 16 pt) with no
font family, weight, tracking, leading, or numeric style tokens. The default
face is the generic egui font; no distinctive sans + mono pairing or tabular
numerals are defined.

**Direction:** Define a desktop type scale and font roles (display/heading,
body, labels/buttons, mono/tabular numerals), with a distinctive sans and
monospaced data/numeric face. Use weight and colour for hierarchy rather than
larger-only scaling, and verify legibility at 100% and 150% DPI in both themes.

**Subtask:** `mxwjfky6-v-jh7yke` — Design audit D-01.

### D-02 — Palette and surface materiality drift (High)

**Skills:** `taste-skill`, `stitch-skill`, `soft-skill`, `redesign-skill`.

**Evidence:** Light accent `#e4002b` and dark body accent `#ff4b4b` are fully
saturated; the dark title palette uses cool blue-grey surfaces (`#14161a`,
`#252930`, `#30353e`) and a different accent `#f2554a` than the neutral body
dark palette (`#121212`, `#1e1e1e`, `#ff4b4b`). Shadows are generic black-alpha
values (`from_black_alpha(24/120/20/90)`), while surfaces are mostly flat with
a single 6 pt radius and 1 pt borders. The double-bezel/nested-surface and
tinted-shadow ideas from `soft-skill` and the single-accent/consistent-neutral
rules from `taste-skill`/`redesign-skill` are not encoded.

**Direction:** Define one palette role set for title, body and paper in each
theme: one consistent neutral hue family, one accent token with systematic
hover/pressed derivation and controlled saturation, tinted shadows, and a
coherent radius/elevation hierarchy (including a restrained native-desktop
nested-surface treatment). Keep all existing contrast tests and paper contrast
independent.

**Subtask:** `mxwjfr6q-y-bphx0d` — Design audit D-02.

### D-03 — Layout rhythm and narrow-window resilience (High)

**Skills:** `taste-skill`, `stitch-skill`, `soft-skill`, `redesign-skill`.

**Evidence:** Chrome uses fixed constants (title 46, toolbar 56, rail 78,
panels 206, status 44 + 26) with near-identical 1 pt borders and padding across
most surfaces, so hierarchy between chrome, panels and canvas is flat. The
T-0570 real-input pass itself recorded 23 PASS / 0 FAIL (`docs/evidence/T-0570/review.md:425-431`),
while the T-0572 host-qualification human-tester observed pre-existing
narrow-width document clipping by the Tools panel on the T-0570-qualified
0.1.16 baseline (`docs/evidence/T-0572/review.md:122-125`). The 1200x768
capture shows dense chrome and cramped controls. The layout collapses pages
then tools at `MIN_CANVAS`, but does not yet resolve the observed narrow
content clipping.

**Direction:** Establish a 4/8-based spacing/rhythm token scale for panel
padding, section gaps, touch/click insets and optical alignment; strengthen
hierarchy between chrome, canvas and floating cards; reduce equal-weight border
noise. Preserve desktop density (no marketing-page whitespace) and verify
800x400, 1200x768 and 1920x1200 at 150% DPI in light and dark without clipping
or overlap.

**Subtask:** `mxwjfr83-14-pcej5r` — Design audit D-03.

### D-04 — Interaction states, hit targets and motion (High)

**Skills:** `taste-skill`, `soft-skill`, `redesign-skill`.

**Evidence:** T-0572 host-qualification human-tester observations on the
T-0570-qualified 0.1.16 baseline (`docs/evidence/T-0572/review.md:122-125`):
Save button centre clicks were ignored (Enter worked), the Light theme radio
hit only its small circle, and wheel scrolling over the rail also scrolled the
document. `gui.md` documents that Home/Help show stale `Ctrl+O` while the shell
binds `Ctrl+N`. The styles
define hover/active fills but there is no documented motion/easing or press
feedback token set, and no consistent state checklist across loading/empty/
error interactions.

**Direction:** Define and apply explicit hit-target rules and fix the three
observed input defects; add consistent focus-visible, hover, pressed and
disabled states with short eased desktop-appropriate transitions and reduced
motion respect; audit loading/empty/error states; correct stale shortcut copy.
Add regression tests where the immediate-mode harness allows, and capture
before/after evidence.

**Subtask:** `mxwjfr9c-17-xpwcof` — Design audit D-04.

### D-05 — Component and icon language is not unified (Medium)

**Skills:** `taste-skill`, `soft-skill`, `redesign-skill`, `stitch-skill`.

**Evidence:** The base widget corner radius is 6 pt but the shell overrides
radii at 8/9 pt in places; generic bordered controls, pills, rows, dialogs
and cards are styled through several paths. Custom vector icons are consistent
in glyph box but stroke/optical alignment is not centralised as a component
contract. Buttons and pills do not share one variant/state matrix across all
surfaces.

**Direction:** Define a component variant/state matrix (primary, secondary,
ghost, danger, disabled; tab, rail item, tool row, pill/badge, input, card,
dialog, menu) with shared radius, padding, stroke, icon and focus rules;
remove one-off overrides and standardise icon weight/alignment/optical
centering. Keep the custom vector icons and existing widget semantics.

**Subtask:** `mxwjfrdo-1d-5sryxs` — Design audit D-05.

### D-06 — Design source of truth is incomplete/stale (High for process)

**Skills:** `stitch-skill`, `soft-skill`.

**Evidence:** `docs/design/UI_REVIEW.md` is headed as historical v16 but still
contains the removed v16 acceptance target/checklist; no current `DESIGN.md`
(or equivalent single source of truth) declares atmosphere/variance/motion/
density, palette roles, typography, component behaviors, layout rules and
anti-patterns for the current native shell.

**Direction:** Author `docs/design/DESIGN.md` with calibrated desktop values
(desktop shell density rather than web landing-page defaults), reconcile or
clearly archive the stale `UI_REVIEW.md` content, and make `DESIGN.md` the
source for the mockup and implementation subtasks.

**Subtask:** `mxwjfkpn-m-5dwi0f` — Design audit D-06.

## Mockup acceptance gate

Subtask `mxwjfkr0-p-pb26eb` — **Mockup gate: display redesign mockup for owner
acceptance** — must produce a high-fidelity static mockup of the viewer shell
(light and dark, Home/empty and open-document, narrow 1200x768) from `DESIGN.md`
and this audit, and display it for owner acceptance.

**Hard gate:** none of D-01 through D-05 may start implementation until the
owner accepts the displayed mockup. All five subtasks are in Todo with that
blocking instruction in their descriptions.

## Rules update

Subtask `mxwjfkob-g-g1z6yr` — add the mandatory frontend design skills and
mockup gate to `RULES.md`; evidence is in `docs/evidence/T-0576/review.md`.
