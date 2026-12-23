# T-0577 — Author target DESIGN.md and reconcile UI review

Date: 2026-12-20
Card: `mxwjfkpn-m-5dwi0f` (Design audit D-06), epic `mxwjes9q-c-v559og`
Status: **ACCEPTed by the independent Reviewer on 2026-12-21 (UTC)** for final
commit `20b965b1fd1422c3ad826f29e4ce9a1697474821`; the acceptance is recorded on
card `mxwjfkpn-m-5dwi0f`. No further claims are made here.

## What changed

| Path | Change |
| --- | --- |
| `docs/design/DESIGN.md` | New. The current target design source of truth for the native PDFXI viewer. Corrected after the first independent review (see below). |
| `docs/design/UI_REVIEW.md` | Reconciled. Stale v16 acceptance target/checklist removed; points to `DESIGN.md`; current review process and evidence baseline recorded. |
| `docs/evidence/ui/README.md` | Reconciled. v16 captures marked historical; points to `DESIGN.md` and the T-0570/T-0572 evidence. |
| `docs/memory/pdfxi-design-system.md` | New reviewed memory note (via `repo_memory.py`), revalidated after the `DESIGN.md` corrections. |
| `docs/memory/provenance.json` | Updated by the reviewed helper (note and source hashes). |
| `MEMORY.md` | Index row added by the reviewed helper. |
| `orchestration/tasks/T-0577.json` | New task record (lane integrator, P1, in-progress); `owns` extended with `docs/evidence/ui/README.md` and the claim refreshed with `cargo xtask claim T-0577 --lane integrator`. |

No UI code was changed: `crates/pdfxi-app` is untouched. The design contract
describes target intent; implementation belongs to D-01 to D-05 after the
mockup gate.

## Skill calibration

The four mandatory project skills were loaded and applied:
`taste-skill`, `stitch-skill` (including its `DESIGN.md` template), `soft-skill`
and `redesign-skill`. Their web baseline is VARIANCE 8 / MOTION 6 / DENSITY 4;
for a professional desktop PDF tool `DESIGN.md` consciously recalibrates:

| Dial | Baseline | Target | Why |
| --- | --- | --- | --- |
| VARIANCE | 8 | **4** | Spatial memory for a tool used for hours; asymmetry stays in composition hierarchy, not moving controls. |
| MOTION | 6 | **3** | Reading is the task; motion only explains state change, short eased transitions, no perpetual decoration. |
| DENSITY | 4 | **6** | Chrome surrounds the page; 6 keeps 32 pt controls and 28 pt rows readable at 150% DPI without marketing air or cockpit cramp. |

Web-only rules (Tailwind, React, `100dvh`, GSAP/Framer) are not migrated;
egui equivalents are stated instead. The centered-Home question is explicitly
resolved: the "no centered hero" rule is a high-variance web rule, so the
centered Home empty state is allowed at VARIANCE 4.

## Key DESIGN.md decisions

- **One neutral hue family per mode, warm**: light `#f3f0ec`/`#fbfaf8`/`#ede9e3`,
  dark `#161310`/`#1e1a16`/`#100e0c`; the cool blue-grey dark title palette is
  retired and the title bar shares the shell tokens. No pure black.
- **One accent, below 80% saturation**: crimson `#c2402f` light (HSL 61.0%,
  HSV 75.8%) / `#d4604f` dark (HSL 60.7%, HSV 62.7%). `accent_soft` fills
  selection; the selection outline is the accent; the selection label is body
  text, never red.
- **Paper stays independent**: the `PaperPalette` role table keeps document ink
  and highlights separate from shell chrome in both themes; the shell palette
  owns no document paper.
- **Typography**: Geist UI + JetBrains Mono for numeric data (no Inter), a
  10-role scale from 9.5 pt micro to 24 pt display, 11 pt body floor, tabular
  numerals, bundling and fallback plan documented.
- **Tokens**: 4/8 spacing scale; radii 3/6/8/12/full with concentric nesting;
  five elevation levels (only e2/e3 floating layers cast warm-tinted shadows);
  chrome metrics table (46 title, 56 toolbar, 72 rail, 224 panels, 44+24 status,
  32 control, 28 row, 320 minimum canvas, 800x400 minimum window).
- **Component matrix**: shared state ladder (idle, hover, pressed, focus-visible,
  disabled, selected, loading, error, empty) plus rules for buttons, tabs, rail,
  tool rows, pills/badges, inputs, cards/dialogs, menus, banners, scrollbars and
  the focus ring.
- **Responsive/DPI**: viewport classes from Compact to Wide; canvas never below
  320 pt; 1920x1200, 1200x768 and 800x400 at 150% DPI are specified (800x400
  physical is 533x267 logical, below the shipped 800x400-point minimum, so it is
  a degradation check, not a supported layout).
- **Motion**: `m-fast` 90 ms, `m-base` 140 ms, `m-slow` 200 ms, `m-overlay`
  240 ms, one standard curve, state-bound loops only, reduced-motion respect
  (OS + in-app preference).
- **Icons**: keep the custom vector set; 16 pt box, 1.7/1.4 pt strokes, one
  glyph per command, no icon font or emoji.
- **Anti-patterns**: 20 adapted bans, including dead controls, stale shortcut
  hints, spinner-only loading, card overuse, one-off tokens, perpetual
  animation, hard-coded DPI sizes and web cargo cult.
- **Preserved strengths**: the WCAG contrast tests, shared `SelectionStyle`,
  custom icons, no-dead-controls rule, independent paper palette, disabled
  second cue, opaque button fills, rail scroll fix, and the egui/eframe stack
  (ADR 0003).

## Reviewer round 2 (CHANGES REQUESTED) and fixes

The first independent review returned CHANGES REQUESTED for internal
contradictions in `DESIGN.md` (process, scope, reconciliation, memory and
checks otherwise passed). Every blocking finding and the suggestions were
fixed:

1. **Dark focus ring.** Dark accent `#e4786a` gave `text` `#f2ede7` only
   2.51:1 on the accent fill, below the doc's 3:1 floor. The dark accent is now
   `#d4604f`: ring text on accent **3.23:1** (light stays **3.28:1**), accent on
   panel **4.60:1**, selection outline on fill **3.92:1**. The on-accent label
   is now an explicit token (`#ffffff` light, `#161310` dark; **5.16:1** /
   **4.92:1**).
2. **Saturation rule.** The <80% rule is now scoped to shell accent tokens
   (light HSL 61.0%/HSV 75.8%, dark HSL 60.7%/HSV 62.7%). Semantic danger and
   document-paper content are documented exceptions (dark paper accent
   `#ff5c5c` HSL 100%, light danger `#9f1d1d` HSV 81.8%, cover values HSV
   80.4-80.9%), and anti-pattern 6 matches that scope.
3. **Typography.** Tab labels use the Title role (13/18, 600); rail labels use
   Micro (9.5/12, 500; tracking only on overlines); Label (11.5) is scoped to
   buttons, field labels and status text; tool rows use Body 12.
4. **Numeric contradictions.** Card padding is 16 pt everywhere (dialog 20);
   pill padding is 4x8 (both on the scale); e1 controls are raised by fill and
   edge while shadows belong only to e2/e3 floating layers; the shell palette
   no longer lists a `paper` token (page surround is `canvas`, document paper
   is `PaperPalette`, dark `#1c1b18`); "lightest chrome surface `#fffdfb`"
   distinguishes chrome from `#ffffff` document paper; the canvas claim now
   says it sits below `panel`/`app_bg` while hairlines and hover washes may
   measure darker as strokes/overlays; the loading shimmer (1400 ms) and busy
   pulse (1.2 s) are declared the only loops, both state-bound.
   Suggested fixes: explicit on-accent token, rail item `56 wide x 50 tall` →
   `56x56` recorded as a height change, disabled greys documented as the one
   intentional neutral exception, and `docs/evidence/ui/README.md` rewritten
   (owns extended, claim refreshed) to stop calling the v16 captures final
   evidence and to point at `DESIGN.md` and T-0570/T-0572.

## UI_REVIEW reconciliation

`docs/design/UI_REVIEW.md` previously still carried the removed v16 acceptance
target and checklist even though it was headed as historical. It now:

- names `docs/design/DESIGN.md` as the current design source of truth (with the
  audit and the book's GUI page as companions);
- summarises the v16 shell as removed in T-0203 and states that the v16 images
  are not evidence of the shipped UI (git history retains the full old review);
- records the current visual review process (skills standard, both-theme
  captures, vision review, mockup gate, checks);
- records the current evidence baseline: T-0570 host-qualified captures in both
  themes and narrow width (23 PASS / 0 FAIL real-input pass), the T-0572
  pre-existing anomalies (Save centre click, rail wheel scroll, narrow Tools
  clipping, Light radio hit target), and the 100% DPI stated host limit.

`docs/evidence/ui/README.md` follows the same line: v16 captures are
historical, and the current design/evidence pointers are `DESIGN.md`,
`UI_REVIEW.md` and the T-0570/T-0572 records. No new UI claims are made.

## Memory note

- Note: `docs/memory/pdfxi-design-system.md`, id `pdfxi-design-system`, title
  "docs/design/DESIGN.md is the current target design source of truth; the v16
  UI review is historical".
- Written through the reviewed helper (`propose --origin observed-result`,
  then `apply --reviewed`), never by hand; re-proposed and re-applied after the
  `DESIGN.md` corrections so the source hashes match the final files.
- Applied note SHA-256:
  `372d8519460490f30ace352f2fd62cfec8d64fc38240dc9d892e5e3cec83e9ed`.
- `repo_memory.py check .`: `count=25`, `findings=[]`, `source_changed=0`,
  `unrecorded=0` (log `target/integration/T0577-final-memory-check.log`).

## Checks

Run on the clean final follow-up commit after this record is committed; the
logs hold the exact output and are named here as the evidence paths:

| Check | Command | Log |
| --- | --- | --- |
| Memory integrity | `python <repo_memory.py> check .` | `target/integration/T0577-final-memory-check.log` |
| Documentation | `cargo xtask docs` | `target/integration/T0577-final-docs.log` |
| Goal gate | `cargo xtask goal-verify --all` | `target/integration/T0577-final-goal-verify.log` |

Pre-commit `cargo xtask docs` after the corrections: `DOCS OK` (mdbook is not
installed, so the book build is skipped with its warning). The exact exit
statuses of the final runs are confirmed in the session report after the
commit; a failing check is fixed in source and rerun rather than waived.

Closure rerun on the ACCEPT commit: the same three checks were rerun and
logged as `target/integration/T0577-closure-goal-verify.log`,
`target/integration/T0577-closure-docs.log` and
`target/integration/T0577-closure-memory-check.log`; those logs hold the exact
outputs.

## Notes and limits

- `DESIGN.md` palette values are target tokens, not the current `design.rs`
  values; the existing contrast unit tests remain the enforcement and are to
  be extended by the implementation subtasks, never weakened.
- No screenshots were produced by this subtask: it changes design documents
  only. The mockup gate (`mxwjfkr0-p-pb26ej`) is the next visual step.
- Scratch (the memory draft under `artifacts/temp/T0577/` and applied
  proposals) is removed after each memory apply; only this evidence record and
  the committed docs are kept.
