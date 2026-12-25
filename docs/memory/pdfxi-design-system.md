---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"pdfxi-design-system","title":"DESIGN.md is design truth; v16 review is historical","tags":["design","ui","pdfxi-app","egui","design-system","ui-review"],"kind":"decision","updated":"2026-12-25","verified":"2026-12-25","sources":["docs/design/DESIGN.md","docs/design/UI_REVIEW.md","docs/design/DESIGN_AUDIT.md"],"origin":"observed-result","review":{"basis":"observed-result","reference":"T-0583 D-05 round 2 revalidation: DESIGN.md 6.4 says the in-item count badge uses the accepted mockup's compact 16 pt/4 pt-padding form while 6.6's 10.5 pt pill is for standalone pills, and 6.6 now defines the danger pill (accent_soft fill, danger label/edge, blocking count only, sheet demo); the source-of-truth decision and the palette/typography claims are unchanged (card mxwjfrdo-1d-5sryxs)","reviewedAt":"2026-12-21"},"claims":[{"id":"pdfxi-design-system-source-of-truth","type":"decision","status":"active","evidence":["docs/design/DESIGN.md","docs/design/DESIGN_AUDIT.md"]},{"id":"ui-review-v16-historical","type":"decision","status":"active","evidence":["docs/design/UI_REVIEW.md"]}]}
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
intent: the design contract itself changed no UI code; implementation D-01 to
D-05 followed after the owner accepted the displayed mockup on 2026-12-21, and
the design epic is Done.

`docs/design/UI_REVIEW.md` was reconciled in the same task: its stale v16
acceptance target and checklist were removed because they described the
demo-style v16 shell that T-0203 replaced with the honest shell (git history
retains the old review). It now points to `DESIGN.md` as the current source of
truth and records the current visual review process and evidence baseline
(T-0570 host-qualified captures in both themes and narrow width, and the
T-0572 pre-existing anomalies that D-03/D-04 track).

`docs/design/DESIGN_AUDIT.md` holds the evidence-backed findings D-01 to D-06
that produced the contract; they were implemented as subtasks of the Done design
epic. A note that cites the target palette must check
`crates/pdfxi-app/src/design.rs` before claiming a token is implemented.

On 2026-12-21 (T-0581, D-03) section 8.1 was refined rather than replaced: the 1200x768 mockup is a 100% CSS-pixel canvas (Narrow), while the 8.2 reference of 1200x768 is a physical window at 150% = 800x512 points (Minimum), where both side panels are overlay drawers rather than docked columns. The source-of-truth role of DESIGN.md is unchanged.

Revalidated on 2026-12-25 against `docs/design/DESIGN.md`, `UI_REVIEW.md` and `DESIGN_AUDIT.md`: the calibration (VARIANCE 4 / MOTION 3 / DENSITY 6), fonts, tokens and the T-0581 800x512 point clarification stand; the only later DESIGN.md edit adds that the failed operation says so and status text is never word-searched.
