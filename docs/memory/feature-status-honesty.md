---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"feature-status-honesty","title":"Feature rows are verified only when a GUI or CLI caller works on real PDFs (ADR 0009)","tags":["migrated-memory","adr","features","verification","honesty"],"kind":"decision","updated":"2026-12-13","verified":"2026-12-13","sources":["docs/decisions/0009-feature-status-honesty.md","docs/features.toml","docs/evidence/release/T-0262.md","xtask/src/main.rs"],"origin":"unknown","review":{"basis":"unknown","reference":"Accepted ADR 0009 (2026-11-20) and the T-0262 promotion record; migrated from veyra-core memories/projects/opencode-work DECISIONS.md and LESSONS.md","reviewedAt":"2026-12-13"},"claims":[{"id":"four-statuses","type":"decision","status":"active","evidence":["docs/decisions/0009-feature-status-honesty.md"]},{"id":"goal-verify-red-until-done","type":"decision","status":"active","evidence":["docs/decisions/0009-feature-status-honesty.md","xtask/src/main.rs"]},{"id":"promote-only-with-existing-evidence","type":"decision","status":"active","evidence":["docs/evidence/release/T-0262.md","docs/features.toml"]},{"id":"rename-test-update-citation","type":"tested-lesson","status":"active","evidence":["xtask/src/main.rs","docs/features.toml"]}]}
---

ADR 0009 (accepted 2026-11-20) fixes what a row in `docs/features.toml` may
claim. The statuses are `verified`, `library`, `model` and `replaced`.
`verified` needs a GUI or CLI caller and a test on real PDF bytes. `library`
and `model` are honest not-done statuses, even when the code is complete.

`cargo xtask goal-verify --all` fails until every row is `verified` or
`replaced`. That red result is intended. Record its output; never suppress it,
weaken acceptance criterion AC-04, or promote a row to turn a gate green. A
"GOAL VERIFIED" report from before ADR 0009 does not count as proof.

Promotion rule (T-0262, `docs/evidence/release/T-0262.md`): a row moves to
`verified` only when its tests, docs and evidence already exist and a GUI/CLI
caller exercises it on real bytes. Evidence is never back-filled to justify a
promotion; VIEW-009, VIEW-011 and PLAT-002 were deliberately left unpromoted.

Why: before ADR 0009, 137 of 140 rows were marked `verified`, but a sampled
review estimated only about 15% were usable by an end user.

Tested lesson: `cargo xtask features verify` resolves every test citation in
`docs/features.toml` against the `#[test]` names under `crates/`. Renaming a
test without updating its citation in the same change breaks the gate. Keep the
test arrays free of command strings and other non-test entries.

Migrated on 2026-12-13 from the old memory store (`memories/projects/opencode-work/`
DECISIONS.md, LESSONS.md, PROJECT.md); facts re-checked against the ADR at
commit `32f7bc5`. Counts there (54/145 verified at 2026-11-21) are dated
history, not current state.
