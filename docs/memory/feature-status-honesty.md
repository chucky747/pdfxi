---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"feature-status-honesty","title":"Feature rows verified by real callers (ADR 0009)","tags":["migrated-memory","adr","features","verification","honesty"],"kind":"decision","updated":"2026-12-25","verified":"2026-12-25","sources":["docs/decisions/0009-feature-status-honesty.md","docs/GOAL.md","docs/features.toml","docs/evidence/release/T-0262.md","xtask/src/main.rs","docs/decisions/0020-windows-x64-release-scope-and-plat-002-waiver.md"],"origin":"unknown","review":{"basis":"unknown","reference":"Accepted ADR 0009 (2026-11-20) and the T-0262 promotion record; migrated from veyra-core memories/projects/opencode-work DECISIONS.md and LESSONS.md","reviewedAt":"2026-12-17"},"claims":[{"id":"seven-tracking-statuses","type":"decision","status":"active","evidence":["xtask/src/main.rs","docs/decisions/0009-feature-status-honesty.md"]},{"id":"promote-only-with-existing-evidence","type":"decision","status":"active","evidence":["docs/evidence/release/T-0262.md","docs/features.toml"]},{"id":"rename-test-update-citation","type":"tested-lesson","status":"active","evidence":["xtask/src/main.rs","docs/features.toml"]},{"id":"goal-verify-parity-or-recorded-waiver","type":"decision","status":"active","evidence":["docs/GOAL.md","xtask/src/main.rs","docs/decisions/0020-windows-x64-release-scope-and-plat-002-waiver.md"]},{"id":"deferred-p3-row-needs-existing-adr","type":"decision","status":"active","evidence":["xtask/src/main.rs","docs/features.toml"]}]}
---

ADR 0009 (accepted 2026-11-20) fixes what a row in `docs/features.toml` may
claim. `xtask` accepts seven tracking statuses (`ALLOWED_STATUS` in
`xtask/src/main.rs`): `planned`, `in-progress`, `verified`, `library`, `model`,
`replaced` and `deferred`. `verified` needs a GUI or CLI caller and a test on
real PDF bytes. `library` and `model` are honest not-done statuses, even when
the code is complete. `replaced` records a documented replacement, and
`deferred` is an accepted tracking status like the others.

Only `verified` and `replaced` meet parity (`meets_parity`, AC-04). Since the
owner decision of 2026-12-19 (ADR 0020), `cargo xtask goal-verify --all` and
milestone gates also accept a `deferred` P3 row only when its notes cite an
existing ADR under `docs/decisions/` recording the owner waiver; `PLAT-002` is
the active case. Every unwaived `deferred` row, a deferred row citing a missing
ADR, and every P0/P1/P2 deferred row still fail. Record a red result honestly;
never suppress it, weaken another gate, relabel a row or promote a row to turn
a check green. A "GOAL VERIFIED" report from before ADR 0009 does not count as
proof.

AC-04 (`docs/GOAL.md`) requires every row to be `verified` or `replaced`,
except an ADR-backed P3 `deferred` row. In `xtask/src/main.rs`, the waiver
filter runs before the remaining deferred-priority and note checks; an unwaived
deferred row or a P0/P1/P2 deferred row still fails. The unit test
`deferred_parity_requires_a_p3_row_citing_an_existing_adr` covers the rule.

Promotion rule (T-0262, `docs/evidence/release/T-0262.md`): a row moves to
`verified` only when its tests, docs and evidence already exist and a GUI/CLI
caller exercises it on real bytes. Evidence is never back-filled to justify a
promotion; VIEW-009, VIEW-011 and PLAT-002 were deliberately left unpromoted.
PLAT-002 stays `deferred` under ADR 0020; it is waived as a release gate, never
promoted to `verified` or `replaced`.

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

Revalidated on 2026-12-19 against `docs/GOAL.md`, `docs/features.toml`, `xtask/src/main.rs` and ADR 0020; the ADR-backed P3 waiver is now part of the full and milestone gates.

Revalidated on 2026-12-25 against ADR 0009, ADR 0020, `docs/GOAL.md` AC-04 (0.1.18 wording), `docs/features.toml` (146 rows, 142 verified) and `xtask/src/main.rs`: the seven statuses, the ADR-backed P3 waiver and the test-citation rule are unchanged.
