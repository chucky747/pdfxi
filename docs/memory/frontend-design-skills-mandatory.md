---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"frontend-design-skills-mandatory","title":"Frontend design: four skills, mockup accepted first","tags":["design","frontend","skills","rules","mockup","acceptance"],"kind":"decision","updated":"2026-12-25","verified":"2026-12-25","sources":["RULES.md","docs/design/DESIGN_AUDIT.md"],"origin":"user-instruction","review":{"basis":"user-instruction","reference":"User request 2026-12-20: new card, audit current design with taste-skill, stitch-skill, soft-skill and redesign-skill, scaffold findings as subtasks, display a mockup for acceptance before implementing, and add the skills to RULES.md so they must be used when designing front end; revalidated after correcting T-0572 anomaly attribution in docs/design/DESIGN_AUDIT.md","reviewedAt":"2026-12-20"},"claims":[{"id":"frontend-design-skills-mandatory","type":"decision","status":"active","evidence":["RULES.md","docs/design/DESIGN_AUDIT.md"]},{"id":"mockup-acceptance-before-implementation","type":"decision","status":"active","evidence":["RULES.md","docs/design/DESIGN_AUDIT.md"]}]}
---

On 2026-12-20 the owner required every front-end/UI design change in this
project to use the four project skills `taste-skill`, `stitch-skill`,
`soft-skill` and `redesign-skill`, and added that rule as section 13 of
`RULES.md`. Web-only parts of the skills are adapted to the existing stack
(PDFXI's viewer is egui/eframe); the project does not migrate frameworks just
to satisfy a skill.

The owner also required a displayed mockup accepted by the owner before any
redesign implementation. The audit and findings live in
`docs/design/DESIGN_AUDIT.md`; they were done as subtasks of epic card
`mxwjes9q-c-v559og`, which is Done: the owner accepted the displayed redesign
mockup on 2026-12-21 and D-01 to D-06 were completed after that gate.

Revalidated on 2026-12-20 after correcting the audit evidence attribution: the pre-existing hit-target, wheel-scroll and narrow-clipping anomalies are recorded from the T-0572 host-qualification observations on the T-0570-qualified 0.1.16 baseline, while the T-0570 real-input pass itself recorded 23 PASS / 0 FAIL.

Revalidated on 2026-12-25 against RULES.md section 13, `docs/design/DESIGN_AUDIT.md` and `docs/evidence/T-0578/review.md`: the four mandatory skills and the mockup gate are unchanged, and the design epic `mxwjes9q-c-v559og` is Done.
