# PDFXI design system (target)

Status: **current target design source of truth** for the native PDFXI viewer
(`pdfxi-app`, egui/eframe per ADR 0003).
Date: 2026-12-20.
Companions: `docs/design/DESIGN_AUDIT.md` (the audit that produced this
contract), `docs/design/UI_REVIEW.md` (historical v16 review, now reconciled),
`docs/book/src/gui.md` (what the shipped shell does today).

This document is the design contract for the redesign subtasks D-01 through
D-05 and for the mockup gate. It describes **what the viewer should become**,
not only what it is. It does not implement UI code. Where it disagrees with
the current shell, the current shell is the starting point and this document is
the target. The existing implementation lives in
`crates/pdfxi-app/src/design.rs` and `crates/pdfxi-app/src/shell/`.

Read order for an implementation task: this document, then
`DESIGN_AUDIT.md` for the evidence behind a finding, then the owning shell
module.

---

## 1. Atmosphere

A quiet, exacting document instrument: warm paper neutrals under a single
muted crimson signal, dense where the work is dense, and calm everywhere else.
The canvas is the hero; chrome recedes into hairlines and negative space. Type
is small but deliberate, numerals are tabular, icons are drawn on one optical
grid. Nothing moves unless it is telling you something changed.

The viewer should feel like a well-made physical desk tool: a warm neutral
body, a recessed document well, and one red mark that always means "this is
the action" or "this is selected". In dark mode the same desk is lit by one
lamp: warm charcoal, never blue-black.

---

## 2. Calibration (VARIANCE / MOTION / DENSITY)

The design skills ship a web baseline of **VARIANCE 8 / MOTION 6 / DENSITY 4**
(stitch/taste) for expressive marketing pages. PDFXI is a professional desktop
document tool, so each dial is consciously recalibrated rather than copied.

| Dial | Skill baseline | PDFXI target | Calibration |
| --- | --- | --- | --- |
| **VARIANCE** | 8 | **4** | A tool people use for hours needs spatial memory: the rail, panels, toolbar and status bar keep fixed positions across every viewport and session. Expressive asymmetry is spent on composition hierarchy (the canvas dominates; toolbar actions group left/right; Home is a composed empty state), never on moving controls around. 8 would fight muscle memory; 4 keeps enough offset to avoid a flat, symmetric grid. |
| **MOTION** | 6 | **3** | Reading and editing a document is the task; motion must never compete with it or cost frames. Only state feedback (hover, press, focus), short panel/drawer transitions and one busy pulse while a long job runs. No perpetual decorative loops, no scroll choreography, no spring overshoot. 3 = restrained, still alive. |
| **DENSITY** | 4 | **6** | Desktop chrome carries a title bar, toolbar, rail, two panels, a status line and a bottom bar around the page. 4 (marketing air) wastes the window; 8-10 (cockpit) would compress text-heavy panels and hurt legibility at 150% DPI. 6 = efficient desktop: 32 pt controls, 28 pt rows, an 8 pt rhythm, and breathing room reserved for the document itself. |

Rule: when a skill's web-only rule conflicts with these dials, the dial
calibration and the accessibility contract (section 11) win. Examples: the
"no centered hero" rule applies at web VARIANCE 8, so the centered Home empty
state is allowed here at VARIANCE 4; `h-screen`/`100dvh`, Tailwind, GSAP and
Framer Motion rules do not apply to egui and are replaced by the egui motion
rules in section 9.

---

## 3. Colour

### 3.1 Principles

- **One neutral hue family per mode.** Both modes use a warm neutral family
  (a trace of red/amber in the grey) so the shell, the paper and the accent
  belong to one world. Light and dark are the same family at different
  lightness, not two unrelated palettes. No cool blue-grey chrome.
- **One accent.** The PDFXI crimson is the only UI accent: primary actions,
  selection outline, active rules, brand mark. Its saturation stays below 80%
  (HSL/HSV) in every **shell token that carries the accent**: light
  `#c2402f` (HSL 61.0%, HSV 75.8%) and dark `#d4604f` (HSL 60.7%, HSV 62.7%).
  No second accent, no gradient accent. Semantic status colours (`danger`)
  and document-paper content (paper accent, cover art) are not accents: they
  are scoped in 3.5/3.6 and some necessarily exceed 80% saturation (for
  example dark paper accent `#ff5c5c` is HSL 100%, light danger `#9f1d1d` is
  HSV 81.8%, and the cover values are HSV 80.4-80.9%). They are exempt from
  the accent rule by role, not by accident.
- **No pure black, no pure white text on black.** Surfaces are tinted
  off-values; the darkest dark is `#100e0c`, and the lightest chrome surface
  is `#fffdfb`. Document paper and printed cards stay `#ffffff` because paper
  is white by definition (3.5).
- **Tinted shadows.** Shadows carry the warm neutral hue of their background,
  never generic `rgba(0,0,0,…)` at high alpha.
- **No purple/blue "AI" aesthetic, no neon glow.** Ever.

### 3.2 Light shell palette

| Token | Hex | Role |
| --- | --- | --- |
| `app_bg` | `#f3f0ec` | Window background behind panels; title bar body |
| `panel` | `#fbfaf8` | Panels, toolbar, status bar, cards |
| `surface` | `#f0ede8` | Raised/inactive surface: inputs at rest, inactive tabs, chips |
| `surface_hover` | `#e7e2db` | Hover wash for rows, tabs, icon buttons |
| `canvas` | `#ede9e3` | Recessed workspace behind the document page |
| `border` | `#ddd7cf` | Hairline structural borders and dividers |
| `divider` | `#e8e3dc` | Quieter separator between rows and sections |
| `field` | `#fffdfb` | Text-entry and combo fill |
| `control_border` | `#837c74` | Edge of inputs, buttons, checkboxes (≥3:1 on panel/field) |
| `text` | `#201c18` | Primary text |
| `text_muted` | `#665f57` | Secondary text, metadata, passive icons |
| `accent` | `#c2402f` | Primary action fill, selection outline, active rule |
| `danger` | `#9f1d1d` | Destructive action text and errors |
| `accent_soft` | `#f7e4e0` | Selection fill, pressed/accent wash |
| `accent_border` | `#e9bdb3` | Decorative border on soft accent surfaces |
| `shadow` | `rgba(46, 35, 26, 0.16)` | Floating-surface shadow, warm tint |

### 3.3 Dark shell palette

| Token | Hex | Role |
| --- | --- | --- |
| `app_bg` | `#161310` | Window background behind panels |
| `panel` | `#1e1a16` | Panels, toolbar, status bar, cards |
| `surface` | `#27221d` | Raised/inactive surface |
| `surface_hover` | `#332d26` | Hover wash |
| `canvas` | `#100e0c` | Recessed workspace (darkest surface, never a paper value) |
| `border` | `#3b342c` | Hairline borders and dividers |
| `divider` | `#2c2620` | Quieter separator |
| `field` | `#17130f` | Text-entry and combo fill |
| `control_border` | `#8a8178` | Edge of inputs, buttons, checkboxes |
| `text` | `#f2ede7` | Primary text |
| `text_muted` | `#a69c91` | Secondary text, metadata, passive icons |
| `accent` | `#d4604f` | Primary action fill, selection outline, active rule |
| `danger` | `#ff9b90` | Destructive action text and errors |
| `accent_soft` | `#3a221c` | Selection fill, pressed/accent wash |
| `accent_border` | `#5c332a` | Decorative border on soft accent surfaces |
| `shadow` | `rgba(10, 6, 3, 0.55)` | Floating-surface shadow, warm-black tint |

### 3.4 Title bar

The title bar is part of the shell, so it uses the same tokens as the body
palette of its mode: `app_bg` background, `panel` surface for raised controls,
`surface_hover` for hover, `border` for hairlines, `text`/`text_muted` for
labels, `accent`/`accent_soft` for the mark and the active tab. It never
carries a second, unrelated palette (the current dark title bar's cool
blue-grey values `#14161a/#252930/#30353e` are retired).

The macOS-style traffic lights keep their conventional system colours; they
are the one exception because users recognise them by colour.

### 3.5 Paper palette (document content)

The page is paper, not chrome. `PaperPalette` stays a separate token set so
document ink and highlights remain readable in both shell themes.

| Token | Light | Dark | Role |
| --- | --- | --- | --- |
| `paper` | `#ffffff` | `#1c1b18` | Page background |
| `ink` | `#241f1c` | `#f5f2ee` | Primary document ink |
| `muted` | `#6f6862` | `#a8a29b` | Secondary document text |
| `rule` | `#e4ddd6` | `#33302b` | Hairlines inside the page |
| `highlight` | `#fbe3df` | `#4a2024` | Marked-phrase highlight |
| `accent` | `#c8342b` | `#ff5c5c` | Accent on paper |
| `cover_top` | `#c92f27` | `#b8242a` | Cover gradient top |
| `cover_bottom` | `#f08a7c` | `#5e1218` | Cover gradient bottom |
| `card` | `#ffffff` | `#262321` | Card printed on the page |
| `card_border` | `#eadfd7` | `#363028` | Printed card border |
| `shadow` | `rgba(46,35,26,0.08)` | `rgba(10,6,3,0.35)` | Printed card shadow, warm tint |

Paper values are never derived from shell tokens and shell tokens are never
derived from paper values. The shell palette owns no document paper: the
page surround is `canvas`, and the page itself is `PaperPalette` only. The
paper accent and cover values are document content, so the under-80%
saturation rule for the shell accent (3.1) does not apply to them.

### 3.6 State tokens

| State | Light | Dark | Notes |
| --- | --- | --- | --- |
| Selection fill | `accent_soft` `#f7e4e0` | `#3a221c` | Shared by rail, side panel and tabs |
| Selection outline | `accent` `#c2402f` | `#d4604f` | 4.21:1 light / 3.92:1 dark on the fill |
| Selection label | `text` `#201c18` | `text` `#f2ede7` | Never the accent (a selection is not an error) |
| On-accent label | `#ffffff` | `#161310` | Explicit token for text on the accent fill, 5.16:1 light / 4.92:1 dark |
| Disabled fill | `#e0e0e0` | `#1a1a1a` | Second cue beyond the label |
| Disabled border | `#adadad` | `#4e4e4e` | Fainter than an active edge |
| Disabled text | `#474747` | `#a0a0a0` | ≥4.5:1 on the disabled fill |
| Focus ring | `text` at 2 pt | `text` at 2 pt | 3.28:1 light / 3.23:1 dark on the accent fill; far higher on neutral surfaces. On an accent-filled control the ring uses the on-accent label token instead (see 6.13) |
| Error text | `danger` | `danger` | Inline, never a browser-style alert |
| Loading shimmer | `surface` → `surface_hover` | `#27221d` → `#332d26` | Low-amplitude, no glow |

The disabled fill, border and text are deliberately neutral greys, not warm
tinted: an inert control must not read as a dimmed active surface, and their
contrast is verified against the disabled fill. They are the one intentional
exception to the warm-neutral family.

### 3.7 Contrast contract

These floors are mandatory and are enforced by unit tests in `design.rs`
(keep and extend them; never weaken one to make a token pass):

| Pair | Floor |
| --- | --- |
| Primary text on panel / surface / canvas / selection / hover / app background | **7:1** |
| Secondary text on every shell surface above | **4.5:1** |
| Control edge on panel, field and checkbox fill | **3:1** (target 3.5:1 on the checkbox fill for anti-aliasing margin) |
| Accent as a component (outline, rule, fill) on panel | **3:1** |
| Danger text on panel | **4.5:1** |
| Selection label on selection fill | **7:1** |
| Selection outline on selection fill | **3:1** |
| Button label on every button state fill (including disabled) | **4.5:1** |
| Focus ring on the adjacent fill, including the accent fill | **3:1** |
| Paper ink on paper | **12:1** |
| Paper muted on paper | **4.5:1** |
| Paper accent on paper | **3:1** |

Measured from the target tokens (design intent; the unit tests are the
enforcement): light text on panel 16.2:1, muted on panel 6.0:1, control edge
on panel 3.95:1, accent on panel 4.95:1, ring text on accent 3.28:1, on-accent
label 5.16:1; dark text on panel 14.9:1, muted on panel 6.4:1, control edge
on panel 4.5:1, accent on panel 4.60:1, ring text on accent 3.23:1, on-accent
label 4.92:1; paper ink 16.3:1 light and 15.4:1 dark; selection outline on
selection fill 4.21:1 light and 3.92:1 dark.

---

## 4. Typography

### 4.1 Families

| Role | Family | Why |
| --- | --- | --- |
| UI sans | **Geist** (fallback: egui's default proportional face) | A precise grotesque with open counters at small sizes; distinctive without being decorative. Never Inter. |
| Data mono | **JetBrains Mono** (fallback: egui's default monospace face) | Tabular figures for page numbers, zoom, dimensions, counts, file sizes, dates. |

Both are SIL Open Font License and may be bundled. Bundling plan: the target
implementation embeds `Geist-Regular/Medium/SemiBold` and
`JetBrainsMono-Regular/Medium` under the app's assets, registers them through
`egui::FontDefinitions` in `design::apply`, and appends the fallback faces so
missing glyphs still render. If a font file is absent the app must degrade to
the default face with no error text in the UI (portability rule). Font sizes
are in egui points, so they scale with DPI automatically.

### 4.2 Scale and roles

| Role | Family | Size / line (pt) | Weight | Use |
| --- | --- | --- | --- | --- |
| Display | Sans | 24 / 30 | 600 | Home empty-state title only |
| Heading | Sans | 16 / 22 | 600 | Card and dialog titles, Home section titles |
| Title | Sans | 13 / 18 | 600 | Document tab label, panel header, active tool name |
| Body | Sans | 12 / 17 | 400 | Panel content, descriptions, menu items, chat |
| Body strong | Sans | 12 / 17 | 600 | Emphasised inline text, selected row label |
| Label | Sans | 11.5 / 16 | 500 | Buttons, field labels, status text |
| Caption | Sans | 10.5 / 14 | 400 | Helper text, timestamps, secondary metadata |
| Micro | Sans | 9.5 / 12 | 500 (600 for overlines) | Rail item labels and uppercase section overlines; +0.06 em tracking only on overlines |
| Mono data | Mono | 11 / 15 | 400/500 | Page counts, `1 of 12`, zoom `125%`, dimensions, file sizes, hashes |
| Mono code | Mono | 11 / 16 | 400 | App log, paths, code excerpts |

Rules:

- Hierarchy comes from weight and colour first, size second. No more than
  three sizes visible in one panel.
- Body copy never below 11 pt; the 150% DPI check must show every label
  legible without changing OS scaling.
- Numbers in dense contexts always use the mono face with tabular figures.
- No serif anywhere in the viewer chrome or panels.
- Letter-spacing: slightly tight (-0.01 em) for Display and Heading, neutral
  for body, positive only for Micro overlines.
- Truncation: tab labels and file names ellipsise from the middle or end with
  a tooltip holding the full text; never wrap a toolbar label.

---

## 5. Space, layout and elevation

### 5.1 Spacing scale (4/8-based)

`2, 4, 8, 12, 16, 20, 24, 32, 40` pt. Default rhythm is 8; 4 for
text-to-icon alignment and tight stacks; 2 only for optical nudges. Every
padding, gap and inset is one of these values - no ad-hoc 5/6/7/9/10/14. The
scale governs spacing only; control heights, stroke widths and handle sizes
are listed in their own tables.

Standard uses: panel padding 12; section gap 16; card padding 16; dialog
padding 20; control inner padding 8x4; row inset 8; icon-to-label 8;
label-to-field 4; field-to-error 4.

### 5.2 Chrome metrics

| Region | Current | Target | Note |
| --- | --- | --- | --- |
| Title bar | 46 | **46** | Keep; fits tabs and caption buttons |
| Command toolbar | 56 | **56** | Keep; two rows never allowed at minimum height |
| Icon rail | 78 | **72** | Keep the 56 pt item target; trim outer padding |
| Side panel (pages, etc.) | 206 | **224** | Thumbnail grid needs the room; still collapses |
| Tools panel | 206 | **224** | Collapsible drawer at narrow widths |
| Status bar | 44 | **44** | Page controls, zoom, layout pickers |
| Status line | 26 | **24** | Single-line message strip |
| Control height | 32 | **32** | Buttons, inputs, combos |
| Compact control | - | **28** | Dense tool rows, chips |
| Tool row | - | **28** | Icon + label + optional shortcut |
| Rail item | 56 wide x 50 tall | **56x56** | Height 50 → 56 is a change; width stays 56 inside the 72 rail (8 pt side padding) |
| Tab | - | **30** | Title-bar document tabs |
| Icon glyph box | 16 | **16** | One box everywhere |
| Minimum canvas | 320 | **320** | Never smaller |
| Minimum window | 800x400 pt | **800x400 pt** | Product minimum; see section 8 |

Layout never uses magic numbers outside this table; new sizes are added here
first.

### 5.3 Radii (concentric)

| Token | Value | Use |
| --- | --- | --- |
| `r-1` | 3 | Checkboxes, tiny chips, swatches |
| `r-2` | 6 | Buttons, inputs, tabs, tool rows, thumbnails |
| `r-3` | 8 | Cards, popovers, panels, floating pills |
| `r-4` | 12 | Dialogs and large floating cards |
| `r-full` | 999 | Badges and status pills only |

Nested surfaces follow the concentric rule: inner radius = outer radius -
padding, clamped at `r-1`. One-off radii are a defect.

### 5.4 Elevation

| Level | Surface | Treatment |
| --- | --- | --- |
| e0 | Canvas, toolbar, rail, panels, status bar | 1 pt hairline border; no shadow |
| e1 | Raised control (button, input, tab) | `surface` fill + `control_border` edge |
| e2 | Popover, menu, tooltip | `panel` fill + `r-3` + warm shadow `0 4 16` |
| e3 | Floating card / dialog | `panel` fill + `r-4` + warm shadow `0 8 32` + 1 pt border |
| e4 | Modal question | e3 + scrim over everything behind (existing behaviour) |

Elevation is functional, not decorative: inline groups of data use dividers
and negative space, not card boxes. A shadow is only ever warm-tinted, never
pure black.

### 5.5 Surface hierarchy

1. The **canvas** is the recessed well: it sits below `panel` and `app_bg` in
   both themes, so the page reads as the brightest object. Hairlines and
   transient hover washes may measure darker than the canvas; they are strokes
   and overlays, not base surfaces.
2. **Panels and toolbar** are quiet sheets one step above the canvas with
   hairline edges.
3. **Floating layers** (popovers, menus, tooltips, cards, dialogs) are the only
   shadowed objects (e2/e3). e1 controls are raised by fill and edge only, with
   no shadow.
4. The **title bar** shares the window background so the app reads as one
   frame; its tabs are raised controls, not another panel.

---

## 6. Components

### 6.1 Global state matrix

Every interactive component implements the same state ladder. A state that
is not applicable (for example `loading` on a checkbox) is documented as such
rather than left undefined.

| State | Visual contract |
| --- | --- |
| Idle | Its variant tokens; no accent unless it is the primary action or selected |
| Hover | One step darker `surface_hover` (or derived accent hover), 90 ms; border may strengthen to `text_muted`; never a glow |
| Pressed | `accent_soft` fill with `accent` border for neutral controls; accent fill steps one derived shade for primary; label keeps ≥4.5:1; 90 ms |
| Focus-visible | 2 pt `text`-coloured ring with 1 pt offset; visible on keyboard focus only; ≥3:1 on every adjacent fill |
| Disabled | `disabled_fill`/`disabled_border`/`disabled_text`; never the enabled fill; not focusable; accessible state `disabled` |
| Selected / active | Shared selection style: `accent_soft` fill, `accent` outline, `text` label. Never a red label |
| Loading | Skeleton matching the final layout, or a determinate progress bar for a running job; no endless spinner-only state |
| Error | Inline `danger` text + `danger` rule; the error banner carries recovery actions |
| Empty | A composed state: icon or mark, one sentence, one action if there is a real one |

Hit targets: minimum 24x24 pt for pointer, 32x32 pt for touch-capable controls;
the visible control may be smaller only if the invisible hit area reaches the
minimum (documented per component). Controls keep 8 pt separation.

### 6.2 Buttons

| Variant | Fill / text / border | Use |
| --- | --- | --- |
| Primary (`Main`) | `accent` / on-accent label (`#ffffff` light, `#161310` dark; 3.6) / `accent` | One per surface: Open, Save, Apply, Send |
| Secondary (`Normal`) | `surface` / `text` / `control_border` | Most actions |
| Ghost | transparent / `text` / none; hover `surface_hover` | Toolbar icon buttons, row actions |
| Danger | `panel` / `danger` / `accent` outline; pressed fills accent | Delete, Clear, Remove, Reset |
| Disabled | `disabled_*` tokens for every variant | Never a dimmed primary that still looks clickable |

Sizes: standard 32 pt high, compact 28. Icon-only buttons are square 28 or 32
with a 16 pt glyph and a tooltip/accessible name. Pressed feedback is a 1 pt
downward optical shift or a darker fill - no scale that moves neighbouring
layout. Every button has an accessible name; icon-only buttons always have a
tooltip.

### 6.3 Tabs (document tabs)

- Height 30, `r-2` top radius, label uses the Title role (13 pt / 18, weight
  600), close affordance 16 pt glyph on the active tab, always.
- Active: `panel` fill, `text` label, 2 pt `accent` underline or top rule.
- Inactive: `app_bg`-adjacent fill, `text_muted` label; hover `surface_hover`.
- Modified: a small dot after the label; never an asterisk-only cue.
- Overflow: horizontal scroll with edge fades; never squeeze labels below
  truncation.
- The tab strip and the rail/side panel share one selection style.

### 6.4 Rail (left navigation)

- Width 72; items 56x56, stacked with 4 pt gaps; 16 pt glyph over a 9.5 pt
  Micro label.
- Selected: the shared selection fill with an accent outline and `text`
  label; hover: `surface_hover`.
- The rail scrolls vertically when items overflow (the T-0570 fix is
  preserved); the scrollbar cue stays visible on hover and keyboard focus.
- Badges (for example the Comments count) are small pills at the glyph's top
  right, `accent` fill with on-accent text, mono numerals. Inside a 56 pt item
  the badge uses the compact form the accepted mockup draws: 16 pt high, 4 pt
  horizontal padding, mono numerals; the 10.5 pt 4x8 pill of 6.6 is for
  standalone status and count pills with room around them.
- Every rail item maps to a real surface; no placeholder item without a
  stated empty state.

### 6.5 Tool rows and lists

- Row height 28; 8 pt inset; 16 pt glyph; body 12 pt label; optional mono
  shortcut right-aligned in `text_muted`.
- Hover `surface_hover`; selected uses the shared selection style; disabled
  rows are not focusable and use disabled tokens.
- Dividers between groups, not borders around every row.
- Long lists scroll with the floating scrollbar described in 6.12; a row is
  never clipped by a panel edge.

### 6.6 Pills and badges

- Use only for status, counts and short metadata: `r-full`, 10.5 pt label,
  4x8 pt padding (both values on the spacing scale).
- Neutral pill: `surface` fill, `text_muted` label, `border` edge.
- Accent badge: `accent` fill, on-accent text, mono numerals for counts.
- Danger pill: `accent_soft` fill, `danger` label and edge; a blocking count
  only, never decoration. No shipped surface uses one yet - the component sheet
  is its token demonstration.
- Never use a pill as a button unless it is one (then it follows 6.2).

### 6.7 Inputs

Text field, search field, combo box, checkbox, radio, slider.

- Label above the field (11.5 pt, `text_muted`), helper text optional below
  (10.5 pt), error text below in `danger` (10.5 pt); 4 pt in the stack.
- Field: `field` fill, 1 pt `control_border`, `r-2`, 32 pt high, 8x4 inner
  padding, `text` content, `text_muted` hint. The hint never inherits the
  content colour (BUG-064).
- Focus: the 2 pt focus ring, not a recoloured border alone.
- Checkbox: 16x16, `r-1`, `surface` fill, `control_border` edge; checked is
  `accent` fill with a check glyph. The whole label row is clickable
  (the observed "Light radio only hit the circle" defect).
- Radio: 16 pt circle; the whole label row is the hit target.
- Combo box: 32 pt, chevron 16 pt, menu follows 6.9.
- Invalid: `danger` border and error text; never a silent failure.

### 6.8 Cards and dialogs

- Card: `panel` fill, `r-4`, 1 pt `border`, e3 shadow, 16 pt padding,
  title 16 pt, body 12 pt, actions bottom-right with 8 pt gaps. Cards are for
  floating or modal content only.
- Dialog: e3 card centred over the scrim with 20 pt padding; max width
  min(560 pt, page width - 32); body scrolls; actions always visible. Escape
  dismisses unless the question is destructive without a safe default.
- Question dialogs (password, unsaved changes, file changed, print, flatten)
  keep the existing keyboard ownership rules in `gui.md`.
- A card never covers chrome: it opens inside the page area and shrinks to
  fit (existing behaviour to preserve).
- Inline panels of data are not cards: use dividers.

### 6.9 Menus and popovers

- `panel` fill, `r-3`, e2 shadow, 1 pt border, 4 pt vertical padding.
- Item height 28, 8 pt horizontal inset, label 12 pt, optional mono shortcut
  right-aligned muted.
- A menu is as wide as its widest label plus both insets, and at least as wide
  as the box it hangs on. Every row fills that width, so a label never leaves
  its row. When the window is too short the menu scrolls, with the bar beside
  the rows.
- Hover `surface_hover`; keyboard-highlighted uses the same style; disabled
  items use disabled tokens.
- Submenus open to the side with the same style; no more than one nested
  level. Menus close on Escape, click-outside and action.
- A menu never sits above a question scrim (existing behaviour).

### 6.10 Banners and messages

- Error banner: `accent_soft` fill with `danger` text and a `danger` left
  rule, actions right-aligned; dismissible; the app log remains the diagnosis
  bridge.
- Info/success: neutral surface with `text`; no green confetti.
- The status line: one line, 24 pt, `text_muted`; errors there are `danger`.
  The operation that failed says so (`PdfxiApp::fail`); the text is never
  searched for words, because a file can be called `invalid.pdf`.

### 6.11 Loading, empty and error states

- Panel/list loading: skeleton rows at the final row height and inset with a
  low-amplitude shimmer (1400 ms period, only while loading).
- Long job: determinate progress bar + cancel; the busy indicator pulses at
  1.2 s only while running.
- Home empty state: the PDFXI mark (accent), Display title "Open a PDF",
  one primary Open button, a drop hint, and the keyboard hint - and nothing
  else invented. No filler text.
- Other empty states: one glyph, one sentence naming the place, one action
  when one exists (for example "No comments in this document" + Open tools).
- Errors: typed sentence, one recovery action, the Diagnose path through the
  App log; never "Oops!" and never a raw debug dump in the UI.

### 6.12 Scrollbars

Floating, 8 pt wide, 6 pt handle, zero allocated width; dormant 45% opacity,
active 75%, interacted 100%; background opacity 12/28/45%. One style
everywhere. A menu (6.9) or a dialog that has to scroll gives this bar a width
of its own, so it never covers a label or a button. Wheel over a panel scrolls that panel, never the document behind
it (the observed wheel defect).

### 6.13 Focus ring

2 pt stroke in `text`, 1 pt offset, `r-2` following the control's radius.
Painted inside the control's allocated rect so it never clips at panel edges.
Visible only for keyboard/programmatic focus (`:focus-visible` semantics);
mouse press does not paint it. It must be distinguishable on every fill,
including the accent primary button (the ring-contrast unit test is kept).
On an accent-filled control (the Main/Danger button's focused active fill) the
ring uses the on-accent label token: the `text` token measures only 2.37:1 on
the light pressed accent fill, below the 3.7 floor, while on-accent clears it in
both themes.

---

## 7. Icon language

- The custom vector `Icon` set stays (no icon font, no emoji, no external
  icon package). One glyph per command; no two commands share a glyph (the
  existing uniqueness test is kept).
- Glyph box 16 pt everywhere (rail, toolbar, panels). Stroke: 1.7 pt primary
  outline, 1.4 pt secondary detail, round caps and joins. Check marks may use
  2.0-2.2 pt because they are short strokes.
- Drawn centred optically in the box, with a consistent 1 pt safe margin.
  Shapes are built on a 0.5 pt grid and tested at 16 pt in both themes.
- Colour: `text_muted` for passive, `text` for active/selected label
  contexts, `accent` only for the active brand/selection rule, `disabled_text`
  for disabled. Icons never introduce another colour.
- Metaphor: literal and distinct (document, folder, clock, magnifier); avoid
  cliché metaphors when a literal one exists. A new icon is added to the
  `Icon` enum, drawn in `design::icon`, and covered by the uniqueness test.

---

## 8. Layout and responsive rules

All sizes are egui points (logical). Physical pixels = points x
`pixels_per_point`. The product minimum window is **800x400 points**; it is
enforced by the shell, not by this document.

### 8.1 Viewport classes

| Class | Width (pt) | Behaviour |
| --- | --- | --- |
| Compact | < 800 | Not shipped; harness/degenerate sizes only. Must degrade without panics, negative rects or overlap. Panels stay collapsible; an opened drawer keeps its nominal width; below 520 points the two nominal-width drawers can overlap each other, which is degradation only (the product minimum is 800 points). |
| Minimum | 800-991 | Rail 72 + canvas; pages and tools are overlay drawers (left/right) opened from the rail and the toolbar and dismissed by the same control; command bar is icon-only with tooltips; bottom bar overflows into More (existing). Drawers stop above the bottom bar. |
| Narrow | 992-1279 | Rail + canvas + one docked panel; the second panel is an overlay drawer. Pages docks first when it is open, otherwise tools docks. Command bar switches to icon-only when labels do not fit (measured, existing rule). |
| Standard | 1280-1599 | Full chrome: rail, pages, canvas, tools; labelled command bar when measured to fit. |
| Wide | >= 1600 | Full chrome; panels keep nominal width, canvas absorbs the extra width; no stretching of controls. |

The 1200x768 mockup (T-0578) is a CSS-pixel design canvas at 100%, so its width
is 1200 points and it sits in the Narrow class; the 8.2 reference of 1200x768 is
a physical window at 150%, which is 800x512 points and therefore the Minimum
class. The owner-accepted mockup draws both panels docked: that composition is a
visual illustration only and does not match the implemented Narrow rule (one
docked panel, the second an overlay drawer - at 1024 points the captures show
pages docked and tools as a drawer), and at Minimum both panels are drawers.

The canvas never drops below 320 pt: panels collapse in the order pages,
then tools (existing `shell_layout` rule), and beyond that become overlays
rather than clipping the page. Document content is never clipped by a panel.

### 8.2 Required checks at 150% DPI

| Physical window | Logical size | What must be true |
| --- | --- | --- |
| 1920x1200 | 1280x800 | Full chrome in both themes; labelled toolbar where it fits; no clipped primary action; paper and shell text readable; no overlap. |
| 1200x768 | 800x512 | Minimum class (narrow physical window): icon-only toolbar with tooltips; rail scrolls to every item; pages and tools become overlay drawers; document not clipped by the tools panel; status bar overflows into More. |
| 800x400 | 533x267 | Below the shipped minimum. The shell must still draw: everything collapsible, rail icons only, no negative rectangles, no panic, no overlap. A drawer stays between the bars and scrolls. Record as a degradation check, not a supported layout. |

And at 100% DPI: 1920x1200 and 1200x768 as the reference points. The host is
fixed at 150%, so a 100% capture is a stated limit unless the owner changes
display settings.

### 8.3 DPI rules

- All sizes in points; never hard-code a pixel value or assume 1.0 scaling.
- Rasterised page content follows `pixels_per_point` (already true); chrome
  text and icons stay vector.
- Hit targets scale with points, not pixels; the 24 pt pointer minimum holds
  at every DPI.
- A layout that only works at one DPI is a defect: the tests draw the shell at
  1.0, 1.5 and 2.0 `pixels_per_point`.

### 8.4 Layout composition

- Title bar spans full width; toolbar below; rail at the left of the body;
  side panel next to the rail; tools panel at the right edge; status bar at
  the bottom; canvas takes the remainder (existing `shell_layout`).
- Cards open inside the page area, never over chrome (existing rule).
- Horizontal rules separate chrome from canvas; vertical hairlines separate
  docked panels. No double borders where two regions meet (one edge owns the
  line).

---

## 9. Motion

Calibrated MOTION 3: motion exists only to explain a state change.

### 9.1 Tokens

| Token | Duration | Easing | Use |
| --- | --- | --- | --- |
| `m-instant` | 0 ms | - | State changes when reduced motion is on |
| `m-fast` | 90 ms | standard | Hover wash, press, focus ring, checkbox |
| `m-base` | 140 ms | standard | Tab switch crossfade, dialog fade, tooltip fade |
| `m-slow` | 200 ms | enter: ease-out; exit: ease-in | Drawer/panel slide, toast slide |
| `m-overlay` | 240 ms | ease-out | Modal scrim fade + card settle |

Standard curve in egui terms: a fast-out, slow-in curve equivalent to
`cubic-bezier(0.2, 0, 0, 1)`. Implementation uses
`ctx.animate_bool_with_time` / `animate_value_with_time` with these durations,
never a hand-rolled per-frame lerp that persists state across frames, and
never an animation that triggers relayout every frame (animate paint
properties: colour, opacity, offset within a fixed rect).

### 9.2 Motion inventory

- Hover/press/focus: `m-fast`, colour only.
- Tab switch: `m-base` crossfade of page content on every switch; no slide.
- Drawer opening (narrow layouts): `m-slow` slide + fade; closes the same.
- Dialog: `m-base` fade with a 0.98 to 1.0 scale (paint transform only).
- Toast/status message: `m-slow` slide 8 pt + fade.
- Loading shimmer: a 1400 ms opacity loop on skeleton rows, only while a
  loading state is visible.
- Busy indicator: a 1.2 s opacity pulse while a long job runs; stops the
  moment the job ends.
- The shimmer and the busy pulse are the only looping animations, and both
  are bound to an active state; nothing loops when idle.
- Scroll: native; no smoothing, no inertia hijack.

### 9.3 Banned motion

Bounce, overshoot, springs, parallax, scroll-driven reveals, perpetual or
decorative background loops (the state-bound loading shimmer and busy pulse
in 9.2 are the only loops), animated gradients, marquees, typewriter effects,
page-flip theatre, motion on document content or on text being read, and any
animation longer than 240 ms.

### 9.4 Reduced motion

Respect the OS animation preference where it is exposed (Windows "Show
animations in Windows", AccessKit setting) and provide an in-app **Reduce
motion** preference. When on: every duration becomes `m-instant`, the busy
indicator becomes a static "Working…" label with a determinate bar, drawers
appear instantly, and nothing is lost functionally. Motion is never the only
carrier of meaning.

---

## 10. Desktop interaction rules

- Click targets: the whole row/label area is clickable for checkboxes,
  radios and list rows; the visible glyph is never the only hit area.
- Wheel over a panel scrolls that panel; the document scrolls only over the
  canvas.
- Every control has a keyboard path: Tab reaches it, Space/Enter activates
  it, Escape dismisses its layer, and focus is restored to the invoking
  control when a layer closes.
- Tooltips appear after 500 ms, are 10.5 pt on `panel` with e2 shadow, and
  never hold the only copy of a label that is needed to use the control
  (icon-only toolbar buttons have accessible names too).
- A menu closes before its action's dialog opens; two layers never compete
  for the pointer.
- Shortcuts shown in the UI match the actual bindings (the stale Ctrl+O
  hint is a defect to fix, not a style).
- Cursor: the system arrow/hand/text cursors only; no custom cursors.

---

## 11. Accessibility contract

- Contrast floors in 3.7 are enforced by tests, not by review alone.
- Every control has an accessible name (`WidgetInfo`/AccessKit); icon-only
  controls get it from their action, not from the glyph.
- Disabled controls are disabled in the accessibility tree as well as
  visually.
- Focus order follows reading order; no focus traps except modal questions,
  which wrap deliberately (existing keyboard rules).
  Focus is never lost when a panel opens or closes.
- Text is never only in an image; status is never carried by colour alone
  (counts have labels, errors have text, selection has an outline).
- Reduced motion is honoured (9.4); text scales with DPI without clipping.
- The NVDA smoke path remains part of release CI.

---

## 12. Anti-patterns (banned)

Adapted from the four skills to this desktop product. A mockup or implementation
that contains any of these is rejected:

1. Emoji anywhere in UI, code, labels or alt text.
2. Inter; generic serif; an unbundled "designer font" that silently falls back
   without a documented plan.
3. Pure black `#000000` or pure-white text on pure black.
4. Neon or outer glows, gradient text, animated gradients, glassmorphism blur
   for its own sake.
5. The purple/blue "AI" palette or gradient.
6. An accent above 80% saturation (the shell accent rule; semantic danger and
   paper content are scoped exceptions in 3.1), or more than one accent.
7. Mixing warm and cool neutrals in one mode.
8. Custom mouse cursors.
9. Overlapping content; text over images; absolute-positioned layers stacking
   content on content.
10. The generic "3 equal cards" feature row; card boxes around plain data.
11. Filler UI text ("scroll to explore", "swipe", bouncing chevrons) or AI
    copy clichés ("Elevate", "Seamless", "Unleash", "Next-Gen").
12. Generic placeholder names or fake round numbers in captures and demos
    ("John Doe", "Acme", "99.99%").
13. Circular spinner as the only loading state.
14. Dead controls; controls that look enabled but report "not available"
    without a stated reason; stale shortcut hints.
15. A modal for something that can be inline, a popover or a drawer.
16. Equal-weight borders on every surface (border noise).
17. One-off radii, paddings or font sizes outside the token tables.
18. Animating layout properties or running perpetual decorative animation.
19. Hard-coded pixel sizes tuned to one DPI or one window size.
20. Web-only cargo cult in a native app (`h-screen`, `100dvh`, Tailwind
    classes, GSAP/Framer in egui).

---

## 13. Preserved strengths

These already exist and must survive the redesign (the audit listed them; the
implementation subtasks must keep their tests):

- WCAG contrast unit tests in both themes for shell surfaces, muted text,
  control edges, paper ink, button states, selection and disabled controls.
- One shared `SelectionStyle` across rail, side panel and title-bar tabs
  (BUG-076).
- A custom vector icon set with one glyph per command and a unique-glyph test
  (BUG-074).
- The no-dead-controls rule: every enabled control dispatches a proven
  `AppCommand`.
- `PaperPalette` independent of the shell palette: a page is paper, not
  chrome.
- Disabled tokens with a second cue beyond the label (BUG-103) and opaque
  button fills only (BUG-123).
- The real empty Home state, inline error banner with recovery, keyboard
  focus work, the responsive command bar and bottom-bar overflow, and the
  T-0570 rail scroll fix.
- The native egui stack per ADR 0003: no framework migration in any subtask.

---

## 14. Scope of this document

This contract does not:
- change any code, token or test (D-01 through D-05 do that under their own
  cards, after the mockup gate);
- replace `cargo xtask goal-verify --all`;
- replace the feature matrix (`docs/features.toml`);
- authorise a framework migration.

Next steps: the mockup gate subtask displays a high-fidelity static mockup of
the viewer shell (light and dark, Home/empty and open document, narrow
1200x768) built from this document and `DESIGN_AUDIT.md`; the owner accepts it
before any implementation subtask starts. `UI_REVIEW.md` points here as the
current design source of truth, and the historical v16 material is retired.
