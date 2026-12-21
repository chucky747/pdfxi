# Product shell evidence

> **Historical, reconciled 2026-12-20 (T-0577).** The v16 captures in this
> folder show the demo-style v16 mock-up shell that T-0203 replaced with the
> honest shell. They are kept as history only and are **not** evidence of the
> shipped UI.

## Current design source of truth

The current target design contract is
[`docs/design/DESIGN.md`](../../design/DESIGN.md). The review process and its
evidence baseline are recorded in
[`docs/design/UI_REVIEW.md`](../../design/UI_REVIEW.md); the audit behind the
design is [`docs/design/DESIGN_AUDIT.md`](../../design/DESIGN_AUDIT.md).

Current UI evidence is the 0.1.16 host qualification and release verification,
not the v16 images:

- [`docs/evidence/T-0570/review.md`](../T-0570/review.md) and its
  `screenshots/` folder: the accepted 0.1.16 host qualification (real-input
  pass 23 PASS / 0 FAIL), with viewer captures in both themes and the
  1200x768 narrow window.
- [`docs/evidence/T-0572/review.md`](../T-0572/review.md): the published
  0.1.16 release verification, which also observed pre-existing UI anomalies
  tracked by the design audit (D-03/D-04).

Normal 100% DPI remains a stated host limit (the host is fixed at 150%
scaling).

## Historical v16 captures (not current evidence)

- `acceptance-b.png` - the recovered v16 acceptance target (image 2), light
  and dark.
- `light-v16.png` - v16 light theme, 1920x1200 physical.
- `dark-v16.png` - v16 dark theme, same viewport.

These images show removed content (demo documents, the proposal page, cloud
storage, avatar, notifications, tool/export cards, split panes and the other
v16 surfaces). They must not be used to judge the current shell.

## Capture

The current capture method for a shell change is
`scripts/capture-ui.ps1` against a release build; the exact command and the
vision-review loop are kept in
[`docs/design/UI_REVIEW.md`](../../design/UI_REVIEW.md) so there is one copy.
