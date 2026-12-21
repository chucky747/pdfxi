# Product shell UI review

> **Historical record, reconciled 2026-12-20 (T-0577).** The current design
> source of truth is [`DESIGN.md`](DESIGN.md): it declares the target
> atmosphere, calibrated desktop variance/motion/density, palette roles,
> typography, component matrix, responsive/DPI rules, motion, icon language
> and anti-patterns for the native PDFXI viewer. This file no longer defines
> an acceptance target or checklist. The v16 acceptance target and checklist
> were removed because they described a shell that no longer exists; only the
> short historical summary below remains.

## Current design source of truth

- [`DESIGN.md`](DESIGN.md) - the target design contract. Every redesign,
  mockup and implementation subtask reads it first.
- [`DESIGN_AUDIT.md`](DESIGN_AUDIT.md) - the evidence-backed audit (D-01 to
  D-06) that produced the contract.
- [`../book/src/gui.md`](../book/src/gui.md) - what the shipped shell
  actually does today.
- The project frontend skills `taste-skill`, `stitch-skill`, `soft-skill` and
  `redesign-skill` are mandatory for any UI work (`RULES.md` section 13).

## Historical v16 shell (removed)

The v16 shell reviewed here was a demo-style mock-up. It was replaced by the
honest shell in T-0203: the viewer now starts on an empty Home screen, and
the demo documents, proposal page, comment thread, cloud storage, avatar,
notifications, AI assistant, tools/export cards, left rail, print dialog,
split/tile panes, and layers/bookmarks/attachments/links panes shown in the
v16 captures were removed from the product. The v16 acceptance target
(`docs/evidence/ui/acceptance-b.png`) and the `light-v16.png` /
`dark-v16.png` captures show removed content and are **not** evidence of the
shipped UI. The full v16 target text, checklist and findings log remain in
git history before this reconciliation; nothing here overrides the current
process below.

Historical v16 sign-off (superseded): 2026-11-20, UI author + visual review,
shell light/dark, accepted at v16.

## Current visual review process

Every shell change follows this loop:

1. Read `DESIGN.md` and name the standard it must meet before building.
2. Build the release viewer:
   `cargo build --release -p pdfxi-app --bin pdfxi-ui --features ui,pdfium`.
3. Capture **both themes** with `scripts/capture-ui.ps1` (light and dark) and
   the narrow window (1200x768 physical, both themes where practical).
4. Inspect the captures **with vision** against `DESIGN.md` and the audit
   findings - not code inspection alone. Walk the relevant component matrix
   and the anti-pattern list item by item; "looks fine" is not a review.
5. Record a findings row (build, capture, issue, action), fix, recapture, and
   repeat until every item passes or is recorded as a stated limit.
6. For any redesign work, the mockup gate applies first: a displayed mockup
   must be accepted by the owner before implementation starts.
7. Run `cargo fmt --all --check`, workspace clippy with `-D warnings`, the app
   tests, and `cargo xtask goal-verify --all` on the clean checkpoint.

A change that compiles but clips a primary action, breaks dark-mode paper
contrast, loses a region, or contradicts `DESIGN.md` is rejected. The
screenshots are the visual gate, and the reviewer reads them too.

## Current evidence baseline

- **T-0570** (`docs/evidence/T-0570/review.md`, screenshots under
  `docs/evidence/T-0570/screenshots/`): the accepted 0.1.16 host
  qualification. The real-input pass recorded 23 PASS / 0 FAIL. The visual
  baseline captures are `host3-viewer-home-empty.png` (dark Home),
  `host3-viewer-open.png` (dark, open document),
  `host3-viewer-light-open.png` (light, open document),
  `host3-viewer-narrow-top.png` / `host3-viewer-narrow-scrolled.png`
  (1200x768 narrow rail), and `host3-viewer-keyboard-focus.png`. Normal 100%
  DPI is a stated host limit (the host is fixed at 150% scaling).
- **T-0572** (`docs/evidence/T-0572/review.md`): the published 0.1.16 release
  verification. Its host-qualification pass observed four pre-existing UI
  anomalies on the same baseline (no UI source changed): Save button centre
  clicks ignored (Enter worked), rail wheel also scrolled the document, the
  Tools panel clipped document text at narrow width, and the Light theme
  radio only hit on its circle. The design audit tracks the wheel scroll,
  narrow clipping and radio hit target under D-03/D-04, and the Save centre
  click under D-04; they are defects to fix, not accepted behaviour.

New captures that will be committed use synthetic data only - never the
owner's real sessions, logs, mail or documents.
