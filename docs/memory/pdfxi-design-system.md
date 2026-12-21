---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"pdfxi-design-system","title":"docs/design/DESIGN.md is the current target design source of truth; the v16 UI review is historical","tags":["design","ui","pdfxi-app","egui","design-system","ui-review"],"kind":"decision","updated":"2026-12-20","verified":"2026-12-20","sources":["docs/design/DESIGN.md","docs/design/UI_REVIEW.md","docs/design/DESIGN_AUDIT.md"],"origin":"observed-result","review":{"basis":"observed-result","reference":"T-0577 D-06: authored DESIGN.md from the four project design skills with desktop calibration and reconciled UI_REVIEW.md","reviewedAt":"2026-12-20"},"claims":[{"id":"pdfxi-design-system-source-of-truth","type":"decision","status":"active","evidence":["docs/design/DESIGN.md","docs/design/DESIGN_AUDIT.md"]},{"id":"ui-review-v16-historical","type":"decision","status":"active","evidence":["docs/design/UI_REVIEW.md"]}]}
---

`docs/design/DESIGN.md` (T-0577, 2026-12-20) is the current target design
source of truth for the native PDFXI viewer (`pdfxi-app`, egui/eframe per
ADR 0003). It was authored with the four mandatory project design skills and
calibrates their web baseline VARIANCE 8 / MOTION 6 / DENSITY 4 to a desktop
document tool: VARIANCE 4 (spatial memory), MOTION 3 (motion only explains
state), DENSITY 6 (efficient desktop). It defines atmosphere, palette roles for
light/dark/title/paper with hex values and contrast floors, typography
(Geist + JetBrains Mono, no Inter), spacing/radius/elevation tokens, a
component state matrix, responsive and 150% DPI rules, motion, icon language,
anti-patterns and the strengths to preserve. The values are target design
intent: no UI code is changed by the design contract, and implementation
subtasks D-01 to D-05 do that only after the mockup gate.

`docs/design/UI_REVIEW.md` was reconciled in the same task: its stale v16
acceptance target and checklist were removed because they described the
demo-style v16 shell that T-0203 replaced with the honest shell (git history
retains the old review). It now points to `DESIGN.md` as the current source of
truth and records the current visual review process and evidence baseline
(T-0570 host-qualified captures in both themes and narrow width, and the
T-0572 pre-existing anomalies that D-03/D-04 track).

`docs/design/DESIGN_AUDIT.md` holds the evidence-backed findings D-01 to D-06
that produced the contract. A note that cites the target palette must not
claim it is implemented yet.
