---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"frontend-design-skills-mandatory","title":"Frontend design must use taste-skill, stitch-skill, soft-skill and redesign-skill; mockup acceptance before implementation","tags":["design","frontend","skills","rules","mockup","acceptance"],"kind":"decision","updated":"2026-12-20","verified":"2026-12-20","sources":["RULES.md","docs/design/DESIGN_AUDIT.md"],"origin":"user-instruction","review":{"basis":"user-instruction","reference":"User request 2026-12-20: new card, audit current design with taste-skill, stitch-skill, soft-skill and redesign-skill, scaffold findings as subtasks, display a mockup for acceptance before implementing, and add the skills to RULES.md so they must be used when designing front end; revalidated after correcting T-0572 anomaly attribution in docs/design/DESIGN_AUDIT.md","reviewedAt":"2026-12-20"},"claims":[{"id":"frontend-design-skills-mandatory","type":"decision","status":"active","evidence":["RULES.md","docs/design/DESIGN_AUDIT.md"]},{"id":"mockup-acceptance-before-implementation","type":"decision","status":"active","evidence":["RULES.md","docs/design/DESIGN_AUDIT.md"]}]}
---

On 2026-12-20 the owner required every front-end/UI design change in this
project to use the four project skills `taste-skill`, `stitch-skill`,
`soft-skill` and `redesign-skill`, and added that rule as section 13 of
`RULES.md`. Web-only parts of the skills are adapted to the existing stack
(PDFXI's viewer is egui/eframe); the project does not migrate frameworks just
to satisfy a skill.

The owner also required a displayed mockup accepted by the owner before any
redesign implementation. The current audit and findings live in
`docs/design/DESIGN_AUDIT.md`; findings are scaffolded as Todo subtasks under
epic card `mxwjes9q-c-v559og`, with the mockup gate and blocking instructions in
each implementation subtask.

Revalidated on 2026-12-20 after correcting the audit evidence attribution: the pre-existing hit-target, wheel-scroll and narrow-clipping anomalies are recorded from the T-0572 host-qualification observations on the T-0570-qualified 0.1.16 baseline, while the T-0570 real-input pass itself recorded 23 PASS / 0 FAIL.
