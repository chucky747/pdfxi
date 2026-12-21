# T-0577 — Author target DESIGN.md and reconcile UI review

Date: 2026-12-20
Card: `mxwjfkpn-m-5dwi0f` (Design audit D-06), epic `mxwjes9q-c-v559og`
Status: **pending independent Review** (worker evidence; no Reviewer
acceptance is claimed here)

## What changed

| Path | Change |
| --- | --- |
| `docs/design/DESIGN.md` | New. The current target design source of truth for the native PDFXI viewer. |
| `docs/design/UI_REVIEW.md` | Reconciled. Stale v16 acceptance target/checklist removed; points to `DESIGN.md`; current review process and evidence baseline recorded. |
| `docs/memory/pdfxi-design-system.md` | New reviewed memory note (via `repo_memory.py`). |
| `docs/memory/provenance.json` | Updated by the reviewed helper (note and source hashes). |
| `MEMORY.md` | Index row added by the reviewed helper. |
| `orchestration/tasks/T-0577.json` | New task record (lane integrator, P1, in-progress). |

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
- **One accent, below 80% saturation**: crimson `#c2402f` light / `#e4786a`
  dark (HSL 61%/69%, HSV 76%/54%). `accent_soft` fills selection; the selection
  outline is the accent; the selection label is body text, never red.
- **Paper stays independent**: the `PaperPalette` role table keeps document ink
  and highlights separate from shell chrome in both themes.
- **Typography**: Geist UI + JetBrains Mono for numeric data (no Inter), a
  10-role scale from 9.5 pt micro to 24 pt display, 11 pt body floor, tabular
  numerals, bundling and fallback plan documented.
- **Tokens**: 4/8 spacing scale; radii 3/6/8/12/full with concentric nesting;
  five elevation levels (only floating surfaces cast warm-tinted shadows);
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
  240 ms, one standard curve, one allowed busy pulse, reduced-motion respect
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
  clipping, Light radio hit target) tracked by D-03/D-04, and the 100% DPI
  stated host limit.

No contradictory v16 instruction remains in the file.

## Memory note

- Note: `docs/memory/pdfxi-design-system.md`, id `pdfxi-design-system`, title
  "docs/design/DESIGN.md is the current target design source of truth; the v16
  UI review is historical".
- Written through the reviewed helper (`propose --origin observed-result`,
  then `apply --reviewed`), never by hand.
- Applied note SHA-256:
  `372d8519460490f30ace352f2fd62cfec8d64fc38240dc9d892e5e3cec83e9ed`.
- `repo_memory.py check .`: `count=25`, `findings=[]`, `source_changed=0`,
  `unrecorded=0` (log `target/integration/T0577-final-memory-check.log`).

## Checks

Run on the clean final commit after this record is committed; the logs hold
the exact output and are named here as the evidence paths:

| Check | Command | Log |
| --- | --- | --- |
| Memory integrity | `python <repo_memory.py> check .` | `target/integration/T0577-final-memory-check.log` |
| Documentation | `cargo xtask docs` | `target/integration/T0577-final-docs.log` |
| Goal gate | `cargo xtask goal-verify --all` | `target/integration/T0577-final-goal-verify.log` |

A pre-commit `cargo xtask docs` run passed (`DOCS OK`; mdbook is not installed,
so the book build was skipped with its warning). The exact exit statuses of the
final runs are confirmed in the session report after the commit; a failing
check is fixed in source and rerun rather than waived.

## Notes and limits

- `DESIGN.md` palette values are target tokens, not the current `design.rs`
  values; the existing contrast unit tests remain the enforcement and are to
  be extended by the implementation subtasks, never weakened.
- One stale reference remains outside this task's `owns` list:
  `docs/evidence/ui/README.md` still says the review checklist, findings log
  and sign-off are in `docs/design/UI_REVIEW.md`. That file was not edited
  here; the orchestrator (or the T-0203 evidence owner) should repoint it to
  `docs/design/DESIGN.md` in a follow-up.
- No screenshots were produced by this subtask: it changes design documents
  only. The mockup gate (`mxwjfkr0-p-pb26eb`) is the next visual step.
- Scratch (the memory draft under `artifacts/temp/T0577/` and the applied
  proposal) is removed after the memory apply; only this evidence record and
  the committed docs are kept.
