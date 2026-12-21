---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"real-input-human-checks","title":"Human checks use real input through the human-tester agent (ADR 0016)","tags":["migrated-memory","testing","computer-use","human-tester","owner-decision","adr"],"kind":"decision","updated":"2026-12-20","verified":"2026-12-20","sources":["docs/decisions/0016-real-input-for-human-checks.md","docs/decisions/0015-bug-004-pointer-waiver.md","RULES.md","docs/evidence/qa/TASK-038.md","docs/testing/e2e.md"],"origin":"user-instruction","review":{"basis":"user-instruction","reference":"T-0576: RULES.md section 13 added mandatory frontend design skills and mockup acceptance rule; existing note revalidated against current RULES.md","reviewedAt":"2026-12-20"},"claims":[{"id":"human-checks-by-human-tester","type":"decision","status":"active","evidence":["docs/decisions/0016-real-input-for-human-checks.md","RULES.md"],"review":{"basis":"user-instruction","reference":"ADR 0016 (2026-12-02)","reviewedAt":"2026-12-17"}},{"id":"ci-never-uses-real-pointer","type":"decision","status":"active","evidence":["docs/decisions/0016-real-input-for-human-checks.md","docs/testing/e2e.md"],"review":{"basis":"user-instruction","reference":"ADR 0016 (2026-12-02)","reviewedAt":"2026-12-17"}},{"id":"host-accepts-real-input","type":"observation","status":"active","evidence":["docs/evidence/qa/TASK-038.md","docs/decisions/0016-real-input-for-human-checks.md"]},{"id":"mouse-approval-shared","type":"tested-lesson","status":"active","evidence":["docs/decisions/0016-real-input-for-human-checks.md"]}]}
---

ADR 0016, accepted by the owner on 2026-12-02 at their request, is the rule for
hands-on testing:

- Every human, hands-on or installed-build check is run by the `human-tester`
  agent, which loads the `computer-use` skill first and uses real mouse and
  keyboard input. Results say an agent ran it, unless a person did
  (`RULES.md` section 5).
- Real input is allowed only there and in `scripts/e2e.ps1` journeys run with
  `-PointerInput` / `--pointer-input`, which is off by default.
- `cargo xtask ci` never uses real pointer input; pointer journeys report
  `SKIP (pointer_input_unavailable)`. A refused pointer step is a SKIP, never a
  pass.

History: ADR 0015 (2026-11-29) waived the BUG-004 pointer criteria because
probes concluded no pointer input could reach the app on this host. A
2026-11-25 session preference likewise said never to drive the desktop. The
2026-12-02 TASK-038 run (`docs/evidence/qa/TASK-038.md`) drove the installed
viewer with SendInput while it was in the foreground, so that premise was
wrong. ADR 0016 supersedes ADR 0015 and the earlier preference.

Tested operating lessons from later runs (inbox `2026-12-04-pdfxi-final-checks`):
the computer-use mouse approval file is shared by every session, so a
`/mouse off` refusal test must re-read the approval just before the step that
should be refused. Send `/mouse` from the caller's session, never into the
tester's session. Read the tester session's own messages rather than trusting
its summary.

Migrated on 2026-12-13 from the old memory store (inbox notes
`2026-11-25-pdfxi-ui-testing-preference.md` (superseded),
`2026-11-30-pdfxi-campaign-closeout.md`, `2026-12-03-pdfxi-0114-human-tester.md`,
`2026-12-04-pdfxi-final-checks-dd6a26da.md`).

Revalidated on 2026-12-19 against `RULES.md` sections 5 and 8, ADR 0016 and the e2e tests guide; the real-input rule is unchanged.
