---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"lane-build-and-claims","title":"Lanes: env.ps1, claims, scoped gates, integrator git","tags":["migrated-memory","workflow","lanes","claims","build","git"],"kind":"decision","updated":"2026-12-25","verified":"2026-12-25","sources":["RULES.md","scripts/env.ps1","xtask/src/main.rs","AGENTS.md"],"origin":"unknown","review":{"basis":"unknown","reference":"T-0576: RULES.md section 13 added mandatory frontend design skills and mockup acceptance rule; existing note revalidated against current RULES.md","reviewedAt":"2026-12-20"},"claims":[{"id":"env-ps1-same-shell-call","type":"tested-lesson","status":"active","evidence":["scripts/env.ps1"]},{"id":"claim-before-edit","type":"decision","status":"active","evidence":["RULES.md","xtask/src/main.rs"]},{"id":"git-integrator-only","type":"decision","status":"active","evidence":["RULES.md","AGENTS.md"]},{"id":"scoped-gates-shared-crates","type":"tested-lesson","status":"active","evidence":["RULES.md"]},{"id":"no-shell-workaround-for-edit-denial","type":"tested-lesson","status":"active","evidence":["docs/evidence/ui/T-0431.md","docs/evidence/app/T-0472.md"]},{"id":"release-no-claim-is-normal","type":"observation","status":"active","evidence":["xtask/src/main.rs"]}]}
---

PDFXI runs many lanes in one canonical workspace. No worktrees, checkouts,
branches, resets or stashes (`RULES.md` section 3).

**Build environment.** Dot-source `. .\scripts\env.ps1 -Lane <lane>` in the
same shell call as cargo; a separate call does not keep `PATH` or
`CARGO_TARGET_DIR`. It sets `CARGO_TARGET_DIR=target\lanes\<lane>` (the
orchestrator and integrator use `target\integration`), adds cargo, WinLibs and
MinGit to `PATH`, sets `PDFIUM_PATH`, and selects the Windows GNU toolchain when
none is already chosen. Release builds load `pdfium.dll` only
from the executable's folder, so copy the pinned DLL beside any lane release
exe before screenshots.

**Claims.** `cargo xtask claim <task> --lane <lane>` is atomic and required
before edits; an overlapping claim means stop. `cargo xtask release <task>`
releases it. `NO CLAIM` from `release` usually means the integrator released it
concurrently; that is normal. Lanes report feature changes only through
`orchestration/feature-updates/<task>.toml`. Lanes never edit
`docs/features.toml`, `orchestration/**`, `.opencode/**`, root manifests,
`Cargo.lock` or shared docs. Git is integrator-only.

**Tested lessons from shared-workspace work:**

- Shared crates go red while another lane edits them. Use scoped gates
  (`-p <crate>`, `--no-deps`, crate-local fmt), retry at quiescence, and blame
  the owning lane rather than editing outside your claim. Waiting a few minutes
  for a dependency lane to compile again is cheaper than any workaround.
- A second writer can take the same task and replace code or evidence
  mid-task. Re-read the claim, the task record and your files before final
  verification.
- Integrator HEAD guard: another session may commit the same staged tree
  between your check and your commit. Check `git show --name-only HEAD` first;
  never amend, reset or re-commit to "fix" it.
- When the edit tool denies a path your claim owns, stop and report it. Do not
  write it through PowerShell; that workaround was used in T-0431 and T-0472
  and then forbidden.
- Re-read the implementation before writing evidence; prose drifts from code
  (T-0231 evidence described `session.edit` while the code used `edit_full`).

Migrated on 2026-12-13 from the old memory store (PROJECT.md "Lane build
conventions" and "Claims, fragments and git", LESSONS.md, and inbox notes
T-0412, T-0431, T-0462, 2026-12-03-pdfxi-t0472).

Revalidated on 2026-12-19 against `RULES.md` sections 3, 4 and 11, `scripts/env.ps1` and `xtask/src/main.rs`; ADR 0020 adds an ADR-backed P3 waiver path to goal verification without changing lane claims, build directories or fragment ownership.

Revalidated on 2026-12-25 against RULES.md sections 3, 4 and 11, `scripts/env.ps1` and `xtask/src/main.rs`: the lane commands, claim rules and integrator-only git rule are unchanged.
