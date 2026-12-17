---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"feature-status-honesty","title":"Feature rows are verified only when a GUI or CLI caller works on real PDFs (ADR 0009)","tags":["migrated-memory","adr","features","verification","honesty"],"kind":"decision","updated":"2026-12-17","verified":"2026-12-17","sources":["docs/decisions/0009-feature-status-honesty.md","docs/GOAL.md","docs/features.toml","docs/evidence/release/T-0262.md","xtask/src/main.rs"],"origin":"unknown","review":{"basis":"unknown","reference":"Accepted ADR 0009 (2026-11-20) and the T-0262 promotion record; migrated from veyra-core memories/projects/opencode-work DECISIONS.md and LESSONS.md","reviewedAt":"2026-12-17"},"claims":[{"id":"seven-tracking-statuses","type":"decision","status":"active","evidence":["xtask/src/main.rs","docs/decisions/0009-feature-status-honesty.md"]},{"id":"goal-verify-red-until-done","type":"decision","status":"active","evidence":["docs/GOAL.md","docs/decisions/0009-feature-status-honesty.md","xtask/src/main.rs"]},{"id":"promote-only-with-existing-evidence","type":"decision","status":"active","evidence":["docs/evidence/release/T-0262.md","docs/features.toml"]},{"id":"rename-test-update-citation","type":"tested-lesson","status":"active","evidence":["xtask/src/main.rs","docs/features.toml"]}]}
---

ADR 0009 (accepted 2026-11-20) fixes what a row in `docs/features.toml` may
claim. `xtask` accepts seven tracking statuses (`ALLOWED_STATUS` in
`xtask/src/main.rs`): `planned`, `in-progress`, `verified`, `library`, `model`,
`replaced` and `deferred`. `verified` needs a GUI or CLI caller and a test on
real PDF bytes. `library` and `model` are honest not-done statuses, even when
the code is complete. `replaced` records a documented replacement, and
`deferred` is an accepted tracking status like the others.

Only `verified` and `replaced` meet parity (`meets_parity`, AC-04), and
`cargo xtask goal-verify --all` fails until every row does; `meets_parity`
excludes every `deferred` row. That red result is intended. Record its output;
never suppress it, weaken acceptance criterion AC-04, or promote a row to turn
a gate green. A "GOAL VERIFIED" report from before ADR 0009 does not count as
proof.

AC-04 (`docs/GOAL.md`) requires every row, including P3, to be `verified` or
`replaced`. The additional ADR requirement for P0/P1/P2 deferrals creates no
exception to parity. In `xtask/src/main.rs`, the parity failure returns before
the later deferred-priority and note checks can run. A deferred P3 row therefore
still fails `goal-verify --all`.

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
commit `32f7bc5` and against `xtask/src/main.rs` and `docs/GOAL.md` on
2026-12-17. Counts there (54/145 verified at 2026-11-21) are dated history, not
current state.
