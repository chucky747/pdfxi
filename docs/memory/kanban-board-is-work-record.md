---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"kanban-board-is-work-record","title":"The Kanban board is the live work, bug and acceptance record; TRACKER.md is history","tags":["migrated-memory","kanban","workflow","owner-decision","bugs"],"kind":"decision","updated":"2026-12-20","verified":"2026-12-20","sources":["RULES.md","KANBAN-WORKFLOW.md","docs/bugs/TRACKER.md"],"origin":"user-instruction","review":{"basis":"user-instruction","reference":"T-0576: RULES.md section 13 added mandatory frontend design skills and mockup acceptance rule; existing note revalidated against current RULES.md","reviewedAt":"2026-12-20"},"claims":[{"id":"board-replaces-tracker","type":"decision","status":"active","evidence":["RULES.md","KANBAN-WORKFLOW.md"],"review":{"basis":"user-instruction","reference":"Owner decision 2026-12-03; RULES.md section 1 item 6","reviewedAt":"2026-12-17"}},{"id":"reviewer-accept-moves-to-done","type":"decision","status":"active","evidence":["KANBAN-WORKFLOW.md","RULES.md"],"review":{"basis":"user-instruction","reference":"Owner decision 2026-12-03","reviewedAt":"2026-12-17"}},{"id":"subtasks-carry-parent-id","type":"observation","status":"active","evidence":["KANBAN-WORKFLOW.md"]}]}
---

On 2026-12-03 the owner moved PDFXI's live work off `docs/bugs/TRACKER.md` and
onto the Kanban board. `RULES.md` section 1 item 6 now names "The Kanban board
and `KANBAN-WORKFLOW.md`" as the live work, bug and acceptance record and says
`docs/bugs/TRACKER.md` "is history only". The 2026-11-29 rule that made
TRACKER.md the live record is superseded; keep the file as history and do not
log new bugs there.

How the board is used (`KANBAN-WORKFLOW.md`, `RULES.md` section 2):

- Cards move Todo, In Progress, Review, Done. Only the global `Reviewer`
  subagent's `ACCEPT` moves a card to Done; the Reviewer is read-only, so the
  orchestrator records its answer on the card and moves it.
- Related work goes in as subtasks under one main card, with `parentID` set on
  every subtask. The agent Kanban tools support `parentID`; an early session
  note claimed they did not, and that was wrong.

Migrated on 2026-12-13 from the old memory store (inbox note
`2026-12-03-pdfxi-kanban-dd6a26da.md` and `2026-11-29-pdfxi-bug-tracker-dd6ce8b8.md`);
the rule text was re-read in `RULES.md` at commit `32f7bc5` and again on
2026-12-17.

Revalidated on 2026-12-19 against `RULES.md`, `KANBAN-WORKFLOW.md` and `docs/bugs/TRACKER.md`; the board remains the live work and acceptance record.
