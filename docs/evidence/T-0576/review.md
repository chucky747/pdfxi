# T-0576 — Design audit and mandatory frontend design skills

Status: audit, RULES update, subtasks and reviewed memory recorded on
2026-12-20; independent Reviewer ACCEPT recorded after fixing the audit
evidence-attribution finding in commit
`cd9edf1962cc8a55adc31fa774bfc76b0df5e6f9` (T-0572 observations correctly
distinguished from the T-0570 23 PASS / 0 FAIL pass). The main epic remains In
Progress while the design and mockup subtasks are open.

## Main card and subtasks

Main card: `mxwjes9q-c-v559og` — **PDFXI - Design audit and frontend
refinement** (in Progress while open subtasks remain).

Audit standard: project skills `taste-skill`, `stitch-skill`, `soft-skill`,
`redesign-skill` (loaded and applied to the native egui/eframe viewer shell,
adapting web-only rules to the existing stack per ADR 0003).

Audit artifact: `docs/design/DESIGN_AUDIT.md` (scope, evidence, strengths to
preserve, findings D-01 through D-06, and mockup gate).

Subtasks created under the main card:

- `mxwjfkob-g-g1z6yr` — T-0576 Add mandatory frontend design skills to
  RULES.md (this deliverable; independent Review requested).
- `mxwjfkpn-m-5dwi0f` — Design audit D-06: Author target DESIGN.md and
  reconcile UI_REVIEW.md.
- `mxwjfkr0-p-pb26ej` — Mockup gate: display redesign mockup for owner
  acceptance (critical; no implementation starts before owner acceptance).
- `mxwjfky6-v-jh7yke` — Design audit D-01: Typography system and font scale.
- `mxwjfr6q-y-bphx0d` — Design audit D-02: Palette, accent and surface
  materiality.
- `mxwjfr83-14-pcej5r` — Design audit D-03: Layout rhythm and narrow-window
  resilience.
- `mxwjfr9c-17-xpwcof` — Design audit D-04: Interaction states, hit targets and
  motion.
- `mxwjfrdo-1d-5sryxs` — Design audit D-05: Component and icon language.

All seven design/mockup subtasks are in Todo. D-01 through D-05 each carry the
blocking instruction: no implementation until the mockup is displayed and
accepted by the owner. The audit found concrete evidence in the current shell:
default egui proportional typography with ad-hoc 9–16 pt sizes, mixed cool
title/neutral body dark palettes and fully saturated accents, generic
black-alpha shadows, one-radius bordered surfaces, fixed 206 pt panel widths
with observed narrow Tools clipping, pre-existing hit-target/wheel-scroll
defects recorded in the T-0572 host-qualification observations on the
T-0570-qualified baseline, mixed widget radii, and a stale historical
`UI_REVIEW.md` without a current `DESIGN.md`.

## RULES.md update

Added section 13, **Front-end design skills**, at the end of `RULES.md`:
`taste-skill`, `stitch-skill`, `soft-skill` and `redesign-skill` must be used
together for any front-end, UI, or mockup work, adapting web-only rules to the
existing stack, and a mockup must be displayed and accepted by the owner before
any redesign implementation starts.

No PDFXI runtime UI, application code, or feature matrix row changed; the work
is documentation/process/design tracking only.

## Memory and operating records

- Reviewed `repo_memory.py save --origin user-instruction` added
  `docs/memory/frontend-design-skills-mandatory.md` (note sha256
  `14cfe68558a4a8a1dd86bb3eda7b19fb7af4aeda2ba9a9f856325d9b62e14972`),
  updated `MEMORY.md` and refreshed note source hashes in
  `docs/memory/provenance.json`.
- Because `RULES.md` is a tracked source for seven existing notes, those notes
  were revalidated through the reviewed `repo_memory.py propose/apply` path
  (build-cleanup-rules, fail-closed-security-boundary,
  kanban-board-is-work-record, lane-build-and-claims, no-dead-controls-gate,
  packaging-and-code-signing, real-input-human-checks).
- Stale claim T-0564 (completed card `mxqv6lm1-6-6su1zc`) was released before
  claiming T-0576 for RULES.md.
- Temporary memory drafts were removed; no scratch remains.

## Checks

- `repo_memory.py check .` exit 0: count=24, findings=0, source_changed=0,
  unrecorded=0 (`target/integration/T0576-final-memory-check.log`).
- `cargo xtask docs` exit 0: `DOCS OK` (`target/integration/T0576-final-docs.log`).
- `cargo xtask goal-verify --all` exit 0 on the final clean commit
  (`target/integration/T0576-final-goal-verify.log`).
- Final commit and `delivery_check` result are recorded on the card.
