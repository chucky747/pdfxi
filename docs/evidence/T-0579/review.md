# T-0579 — Design audit D-01: typography system and font scale

Card: `mxwjfky6-v-jh7yke` (**Design audit D-01: Typography system and font
scale**), subtask of epic `mxwjes9q-c-v559og` (redesign D-01 through D-05).
Lane: integrator. Date: 2026-12-21.
Target contract: `docs/design/DESIGN.md` section 4 (Typography) and
`docs/design/DESIGN_AUDIT.md` finding D-01, implemented with `taste-skill`,
`stitch-skill`, `soft-skill` and `redesign-skill` under the DESIGN.md
calibration (desktop tool; web-only skill rules do not apply).

The mockup gate is satisfied: the owner accepted the displayed redesign mockup
on 2026-12-21 (T-0578), so D-01 implementation was allowed to start.

## What changed

### Typography module (`crates/pdfxi-app/src/design.rs`)

- Added `design::typography` (public, documented; `#![deny(missing_docs)]` and
  `#![forbid(unsafe_code)]` stay in force) which:
  - embeds five static TrueType faces with portable relative
    `include_bytes!("../assets/fonts/...")` paths — no installed font, absolute
    path, environment variable or user directory;
  - registers Geist Regular/Medium/SemiBold as the UI sans and JetBrains Mono
    Regular/Medium as the data face through `egui::FontDefinitions`, keeping
    egui's default Proportional/Monospace faces as glyph fallbacks after the
    bundled face;
  - adds named weight families (`Geist Medium`, `Geist SemiBold`,
    `JetBrains Mono Medium`) because egui selects a face by family, not by
    weight; each named family also carries the default fallback list and always
    exists even if a face fails the runtime header check, so layout can never
    reference an unbound family;
  - degrades silently to the default families when an embedded face is corrupt
    or unreadable (header check, `looks_like_font`); no error text in the UI;
  - defines `TypeWeight`, the ten-row `TypeRole` scale (`Display`, `Heading`,
    `Title`, `Body`, `BodyStrong`, `Label`, `Caption`, `Micro`, `MonoData`,
    `MonoCode`) with each role's size, line height, weight, family, tracking,
    `font_id`, `font_id_sized`, `font_id_in`, `font_id_sized_in`, `rich_in`,
    `fallback_font_id` and `text_style` helpers.
- `design::apply` installs the fonts on the context. Because egui binds a new
  font set at the start of the next pass, the installing pass maps the style to
  the default families (same sizes, no named family), records "not settled",
  and `PdfxiApp::shell_ui` reapplies once the fonts are active. Role lookups go
  through the live `Style` (`font_id_in`) so a pass before activation falls
  back cleanly instead of panicking on a missing family.
- `design::apply` maps the built-in egui text styles to the roles, so every
  untouched widget inherits Geist at the DESIGN.md scale: `Small` = Caption,
  `Body` = Body, `Monospace` = MonoData, `Button` = Label, `Heading` = Heading.
  Each role also has a named `TextStyle::Name("pdfxi.*")` entry.
- Palette, layout math, radii, icons and widget states are unchanged. The one
  layout-adjacent adjustment is the title-bar tab minimum widths (see below)
  because the tab label now uses the target Title role (13 pt SemiBold).

### Type scale and token mapping (DESIGN.md 4.2)

| Role | Family / weight | Size / line (pt) | Tracking | Shell use in this change |
| --- | --- | --- | --- | --- |
| Display | Geist SemiBold 600 | 24 / 30 | -0.01 em | Home empty-state title "Open a PDF to begin" |
| Heading | Geist SemiBold 600 | 16 / 22 | -0.01 em | `ui.heading` card/dialog titles; Home "Recent" heading |
| Title | Geist SemiBold 600 | 13 / 18 | neutral | Title-bar tabs and brand "PDFXI"; panel headers (Pages, Files, Recent, Starred, Shared, Home, Tools, Comments, AI Assistant, Export); recent-row titles; signature-block title scaled with the document |
| Body | Geist Regular 400 | 12 / 17 | neutral | Default `Body` style (plain labels); panel descriptions, Home drop hint, form values, diagnosis lines, assistant body copy, on-page form widgets (scaled) |
| BodyStrong | Geist SemiBold 600 | 12 / 17 | neutral | Settings menu section labels; the role remains available for strong inline/selected copy |
| Label | Geist Medium 500 | 11.5 / 16 | neutral | Default `Button` style and toolbar `shell_tool_button` label; status line; Forms panel field names and "Form data exchange"/"Pair with a code"/"Model"; avatar initials (10 pt); image-signature ghost (scaled) |
| Caption | Geist Regular 400 | 10.5 / 14 | neutral | Default `Small` style; storage and helper/status hints; error-banner button measurement; signing helpers; secondary metadata |
| Micro | Geist Medium 500 | 9.5 / 12 | neutral | Rail item labels; assistant notices; signature "E-signed" chip scaled with the page |
| MonoData | JetBrains Mono Regular 400 | 11 / 15 | neutral | Default `Monospace` style; page box, "of N", zoom label, page counts, thumbnail labels, comment page labels/author dates, storage/model/byte counts, unread badge digits |
| MonoCode | JetBrains Mono Regular 400 | 11 / 16 | neutral | Shared-folder and export paths, model endpoint/name lines, "Ctrl+O" hint |

Leading is applied where the role is built through rich text
(`RichText::line_height(Some(role.line_height()))`); egui's plain
`painter.text` calls keep the active galley leading, so a few painted labels
(tab labels, rail labels, thumbnails) use the font's natural leading — a
documented approximation of the target line values. Tracking (-0.01 em for
Display/Heading) is applied by `rich_in`/`rich`; the simple `painter.text`
paths have no tracking argument in egui 0.33, and the shell has no uppercase
overline today, so the +0.06 em overline variant is not yet exercised (a later
component task can add it through the `TypeRole` tracking helper).

### Shell surfaces updated

Replaced ad-hoc `FontId::proportional(...)` and one-off `.size(...)` calls with
`TypeRole` lookups in the owned files:

- `shell/title_bar.rs` — tab font (Title), brand (Title), tab width measurement
  and paint; Settings popup labels (BodyStrong, MonoCode for folder path),
  avatar initials (Label at 10 pt). Tab minimum widths raised from 104/176 to
  110/188 pt so BUG-057's five-background/twelve-active wide-character
  guarantees still hold at the Title role (13 pt SemiBold).
- `shell/rail.rs` — item label (Micro) and badge digits (MonoData at 9 pt).
- `shell/widgets.rs` — toolbar label font (Label), unread badge digits
  (MonoData), bookmark-dock button override (Caption, matching BUG-076/BUG-123
  geometry).
- `shell/bottom_bar.rs` — status line (Label), page box and "of N" (MonoData),
  zoom label (MonoData), page-layout and split selected text (Label).
- `shell/side_panel.rs` — panel titles (Title), Home heading, storage line
  (Caption), folder/review path lines (MonoCode at 10 pt), thumbnail page
  labels (MonoData at 9.5 pt), bookmark-button test probe (Caption).
- `shell/empty_state.rs` — Home title (Display), Recent heading (Heading),
  drop hint (Body), Ctrl+O hint (MonoData), recent-row title/date/meta helpers
  (Title / MonoData / Caption), elision test uses the role fallback.
- `shell/error_banner.rs` — button font resolved through the role style.
- `shell/bookmarks_panel.rs` — compact bookmark grid button style (Caption).
- `shell/comments.rs` — panel title (Title), page labels/metadata (MonoData),
  page-annotation label (Label).
- `shell/signing.rs` — certificate/request helper copy (Caption), signature
  block title/detail/chip fonts (Title/Caption/Micro, scaled with page zoom).
- `shell/signature_place.rs` — typed and image signature ghost text
  (Title/Label, scaled with page zoom).
- `shell/forms.rs` — panel hints and captions, form field names/values/kinds,
  exchange labels, status and flatten report (Label/Body/Caption/MonoData);
  on-page form widgets and committed values now use the Body family
  (`font_id_sized_in`, keeping the per-page zoom scale).
- `shell/assistant_chat.rs` / `shell/assistant_connect.rs` — panel title
  (Title), status/model/connection fields (Caption/MonoData/MonoCode), notices
  (Micro), action labels (Label).
- `shell/diagnose.rs`, `shell/notifications.rs` — notice line (Caption),
  notification time (MonoData at 10 pt).
- `shell/convert_card.rs`, `shell/organize_card.rs`, `shell/redact_card.rs`,
  `shell/export_card.rs` — card titles/labels/helper text (Title/Caption/
  Label/MonoCode), card headings inherit Heading via `ui.heading`.
- `ui.rs` — `shell_ui` reapplies the style once the installed font set is
  active (`design::typography::is_settled`).

Out of scope / stated boundary: `crates/pdfxi-app/src/shell/edit_tool.rs`
still has two `.size(10.0)` calls (lines 998 and 1032). That file is exclusively
claimed by in-progress task T-0558 (`orchestration/claims/T-0558.json`), so it
was not edited here; it should adopt `TypeRole` when T-0558 releases the file.
`error_banner.rs` and `diagnose.rs` keep `.monospace()` on log/code text, which
now resolves through `TextStyle::Monospace` to the MonoData role (JetBrains
Mono). No palette, layout or component changes were made beyond the tab minimum
widths above.

### Documentation

- `NOTICE` — bundled-fonts section now lists Geist Regular/Medium/SemiBold and
  JetBrains Mono Regular/Medium, their upstream projects, copyright holders,
  SIL Open Font License 1.1 and the shipped licence paths.
- `crates/pdfxi-app/assets/fonts/README.md` — files, upstream sources, licence
  files and SHA-256 hashes.
- `docs/book/src/gui.md` — new Typography section naming Geist/JetBrains Mono,
  the DESIGN.md 4.2 roles, the 11 pt body floor, DPI point scaling, embedded
  licensing and fallback behaviour.

## Font provenance, licences and hashes

Downloaded from the official upstream repositories (no Google Fonts WOFF2 was
used; egui loads static TTF/OTF only):

| File | Upstream source | License | SHA-256 |
| --- | --- | --- | --- |
| `Geist-Regular.ttf` | `https://github.com/vercel/geist-font`, `fonts/Geist/ttf/Geist-Regular.ttf` | SIL OFL 1.1 (`OFL-Geist.txt`, Copyright 2026 The Geist Project Authors) | `85a1c6b18a6b0a06dfe9fd4f6d6a5d4979f74ec861eaef4bc7868b5492b8a117` |
| `Geist-Medium.ttf` | `https://github.com/vercel/geist-font`, `fonts/Geist/ttf/Geist-Medium.ttf` | SIL OFL 1.1 | `3a3b36f0d0b981f4857f7f00eeef4a5ee123605575d362ab31ee7c19e3d11f2f` |
| `Geist-SemiBold.ttf` | `https://github.com/vercel/geist-font`, `fonts/Geist/ttf/Geist-SemiBold.ttf` | SIL OFL 1.1 | `b9f52322d6d20a7ff1e7fe1310ff12ec851aebb83d24f8b4f1d4149298f489b2` |
| `JetBrainsMono-Regular.ttf` | `https://github.com/JetBrains/JetBrainsMono`, `fonts/ttf/JetBrainsMono-Regular.ttf` | SIL OFL 1.1 (`OFL-JetBrainsMono.txt`, Copyright 2020 The JetBrains Mono Project Authors) | `e6fd0d7e91550b3ed2b735d4312474362c4716edc4fc0577a0f61ed782d5aed1` |
| `JetBrainsMono-Medium.ttf` | `https://github.com/JetBrains/JetBrainsMono`, `fonts/ttf/JetBrainsMono-Medium.ttf` | SIL OFL 1.1 | `d16e6dc99672734698d629705f617c79f6eb6040f5113efe3a145204dc988109` |
| `OFL-Geist.txt` | `https://github.com/vercel/geist-font`, `OFL.txt` | licence text | `021caa749f89fecd7c2e40a50499de29e84d2bc19251659b47d499c2fbfffc17` |
| `OFL-JetBrainsMono.txt` | `https://github.com/JetBrains/JetBrainsMono`, `OFL.txt` | licence text | `a76abf002c49097d146e86740a3105a5d00450b1592e820a1109a8c5680cd697` |

## Tests and checks

New tests in `design::tests`:

- `fonts_register_geist_and_jetbrains_mono_with_fallbacks` — Geist first in
  Proportional and JetBrains Mono first in Monospace, default glyph fallbacks
  kept, every named weight family present, every embedded face valid and
  non-trivial.
- `type_scale_matches_the_design_contract` — exactly the ten DESIGN.md rows
  with their sizes, line heights and weights; Display/Heading tracking;
  Body 12 pt clears the 11 pt floor.
- `roles_resolve_to_the_expected_families` — body/caption proportional, label
  Geist Medium, display/heading/title/body-strong Geist SemiBold, mono roles
  JetBrains Mono/Monospace.
- `text_styles_map_to_the_type_roles` — after settling, Small/Body/Monospace/
  Button/Heading and every role entry match the roles; every role fallback uses
  only default families.
- `type_scale_follows_dpi_and_keeps_the_body_floor` — point sizes scale at
  1.0/1.5/2.0 pixels per point and body stays at/above 11 pt.
- `late_apply_falls_back_for_the_installing_pass_then_settles` — first `apply`
  on an already-running context keeps default families and default sizes for
  the installing pass, then settles on the next pass (the shell reapply
  trigger).
- All pre-existing contrast, button, selection, layout and widget tests stay
  unchanged and green.

Pre-commit verification:

- `cargo test -p pdfxi-app --features ui,pdfium --lib` —
  **1440 passed, 0 failed, 6 ignored** (exit 0).
- `cargo test -p pdfxi-app --features ui,pdfium --lib -- design::tests` —
  **22 passed, 0 failed** (exit 0).
- `cargo clippy -p pdfxi-app --all-targets --features ui,pdfium -- -D warnings`
  — exit 0.
- Capture run: `cargo test -p pdfxi-app --features ui,pdfium --lib --
  ui::shell::shots::review_pictures` with `PDFXI_SHOTS` pointed at a scratch
  folder and `PDFXI_SHOTS_ONLY=home,document,chrome-1280,chrome-400,chrome-800,chrome-2x`
  — **1 passed**, exit 0.
- `cargo test -p pdfxi-app --features ui` (without `pdfium`) was also run:
  the shared design/layout tests passed; the three failures observed there
  (`escape_with_the_annotation_popup_open_keeps_the_protect_card`,
  `escape_with_a_real_form_editor_keeps_the_protect_card`,
  `the_minimum_widths_keep_twelve_active_and_five_background_characters`) were
  re-run under the repository's canonical `ui,pdfium` feature pair: the first
  two depend on PDFium-provided page layout and pass with it; the third was a
  real metric regression (tab Title font wider) fixed by raising the tab
  minimum widths, after which the title-bar suite passes with `ui,pdfium`.

## Visual review (vision, synthetic fixtures only)

Offscreen real-frame captures of the shipped shell (software rasterizer via
`shell::shots`, no owner data, fixture `fixtures/realworld/microsoft-excel-2019-sample.pdf`
and an empty Home state) were saved under `docs/evidence/T-0579/screenshots/`:

| Capture | Physical pixels | Configuration |
| --- | --- | --- |
| `light-home.png` / `dark-home.png` | 1920x1200 | 1280x800 pt at 150% DPI, empty Home |
| `light-document.png` / `dark-document.png` | 1920x1200 | 1280x800 pt at 150% DPI, open document |
| `light-chrome-1280.png` / `dark-chrome-1280.png` | 1920x1200 | 1280x800 pt at 150% DPI, chrome with unread badge |
| `light-chrome-400.png` / `dark-chrome-400.png` | 1200x600 | 800x400 pt minimum window at 150% DPI |
| `light-chrome-800.png` / `dark-chrome-800.png` | 1200x900 | 800x600 pt narrow at 150% DPI |
| `light-chrome-2x.png` / `dark-chrome-2x.png` | 2560x1600 | 1280x800 pt at 200% DPI |

Each capture was opened and inspected with vision. Observed:

- Geist is visibly the UI face (distinct single-storey `g`, tabular/compact
  grotesque forms in "Pages (2)", "Bookmarks", button labels and the tab
  title); JetBrains Mono is visibly the data face (`1`, `of 2`, `100%`,
  `0.0 MB of 10.0 GB`, unread digits).
- Home: Display title "Open a PDF to begin" dominates, the Open button is
  Label weight, the drop hint is regular Body and `Ctrl+O` is mono; hierarchy
  reads correctly in both themes.
- Open document (light and dark, 150% and 200%): title-bar tabs use SemiBold
  Title and stay legible without clipping; panel headers use Title; bookmark
  buttons use Caption; the bottom bar page box, "of 2" and zoom are mono and
  align cleanly with the page count in the status line.
- Minimum/narrow windows (800x400 and 800x600 at 150%): rail labels (Micro),
  thumbnail labels (MonoData), bookmark actions, More button and status text
  remain legible with no overlapping typography; the existing right-edge
  document clipping at 800x400 is a pre-existing responsive/canvas layout
  issue tracked by D-03, not introduced by typography.
- Dark and light both keep the existing WCAG contrast tests green; no palette
  or state changes were made.

Limits: captures are offscreen rasterizer frames, not an interactive live
session on this host's display; no real-input journey was rerun for this
typography-only change (the T-0570 host captures and T-0572 anomalies remain
the live baseline). 100% DPI is a stated host limit from DESIGN.md 8.2; the
offscreen suite additionally exercises 2.0 px/pt. Sub-pixel shaping differs
slightly between the software rasterizer and a GPU-backed display, so a
Reviewer may recapture on a live window.

## Memory

### Initial D-01 run: 2 `source-changed` warnings

`repo_memory.py check .` after the typography commit reported the existing 25
notes with **2 `source-changed` warnings**:

- `egui-test-harness-lessons` (`crates/pdfxi-app/src/shell/widgets.rs`
  changed) — its claims are about ScrollArea sizing and kittest click frames,
  unaffected by the typography helpers.
- `rail-short-window-scroll` (`crates/pdfxi-app/src/shell/rail.rs` changed) —
  its ScrollArea fix and viewport test are unchanged; only the rail
  label/badge fonts changed, and `rail_scrolls_to_the_bottom_entries_at_short_and_minimum_heights`
  still passes.

### Follow-up refresh (2026-12-21)

T-0567 turned out to have no active claim file (only a stale in-progress task
record), so the two notes were revalidated inside T-0579 scope:

- `orchestration/tasks/T-0579.json` `owns` was extended with
  `docs/memory/egui-test-harness-lessons.md`,
  `docs/memory/rail-short-window-scroll.md` and
  `docs/memory/provenance.json`, and the task was re-claimed with
  `cargo xtask claim T-0579 --lane integrator`.
- Both notes and the current `widgets.rs` / `rail.rs` were re-read: the
  ScrollArea sizing claim, the kittest click-frame claim, the rail scroll-area
  fix and the viewport-based rail test remain accurate. Only their source
  hashes had drifted.
- Both notes were refreshed through the reviewed helper (never by hand):
  `propose . --draft ... --origin observed-result --review-reference
  "T-0579 D-01 typography revalidation: widgets.rs and rail.rs re-read,
  claims unchanged, source hashes refreshed (card mxwjfky6-v-jh7yke)"`,
  then `apply . --proposal ... --reviewed` (batch `6a6a5023d650f97e`).
  The frontmatter `updated`/`verified`/review fields moved to 2026-12-21; the
  note bodies and claims are unchanged. `docs/memory/provenance.json` was
  regenerated by the helper; `MEMORY.md` bytes were rewritten identically (no
  diff).

Fresh check after the refresh: **exit 0**, `findings=[]`, `source_changed=0`,
`count=25`, `unrecorded=0`, `unresolved_claims=0`, `incomplete=0`
(`target/integration/T0579-final-memory-check.log`, copied to
`target/integration/T0578-final-memory-check.log`).

## Final clean-commit checks

After committing only the owned paths, the following were run on the clean
final commit; their logs live under `target/integration/` (gitignored build
evidence), and each log is also copied under the T-0578 name that the mockup
card cites:

- `cargo xtask goal-verify --all` — `target/integration/T0579-final-goal-verify.log`
  and `target/integration/T0578-final-goal-verify.log`
- `cargo xtask docs` — `target/integration/T0579-final-docs.log` and
  `target/integration/T0578-final-docs.log`
- `python ~/.config/opencode/plugins/project-memory/scripts/repo_memory.py check .` — `target/integration/T0579-final-memory-check.log`
  and `target/integration/T0578-final-memory-check.log`

The exact exit statuses and test counts of those final runs are reported in
the task delivery; any failure is fixed in source and re-run on a follow-up
commit rather than waived.

## Status

**Independent Reviewer ACCEPT on 2026-12-21** — the Reviewer returned ACCEPT
with non-blocking suggestions only (no blocking defects). The suggestions are
recorded on the card as follow-ups and were deliberately not applied here: no
code change was made for this acceptance. The card is Done and this task is
marked verified.

## Follow-up (T-0584, 2026-12-21)

The non-blocking D-01 typography findings from this review are fixed in T-0584
(card `mxxiioii-y-5nnpxj`): the storage/bookmarks/Home/app-log counts paint in
mono data roles, inline emphasis now maps to the SemiBold family through
`TypeRole::strong_in` instead of egui's colour-only `strong`, and new
corrupt-font and real-DPI tests cover the fallback and the 11 pt floor. The
explicit PASS/FAIL typography checklist against DESIGN.md section 4 lives in
[`docs/evidence/T-0584/review.md`](../T-0584/review.md).
