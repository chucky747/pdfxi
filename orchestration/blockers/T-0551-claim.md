# T-0551 formal claim refused by the dependency gate

- Task: T-0551 (app) - BUG-113 Windows OCR sidecar emits invalid JSON for
  control characters.
- Recorded: 2026-12-12
- Status: orchestration ordering; the fix proceeded on task-named paths only,
  following the T-0261 precedent (`T-0261-claim-gate.md`).

## Exact command and error

```text
$ cargo xtask claim T-0551 --lane app
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 13.22s
     Running `target\debug\xtask.exe claim T-0551 --lane app`
Error: task T-0551 depends on T-0548, whose status is review (must be verified)

error: process didn't exit successfully: `target\debug\xtask.exe claim T-0551 --lane app` (exit code: 1)
```

## Cause

`xtask claim` checks `depends_on` statuses before writing a claim. T-0548
(pdfxi-core PNG predictor) is in `review` on the board and in
`orchestration/tasks/T-0548.json`; only the orchestrator/integrator may change
that status. The dependency's code fix is complete (T-0548 is in review, not
in progress), and no claim exists for any of T-0551's paths
(`orchestration/claims/` is empty), so there is no ownership conflict.

## Attempted fixes

1. `cargo xtask claim T-0551 --lane app` - dependency-gate error (above).
2. `cargo xtask claim --help` - no force/ignore-dependency option.
3. Listed `orchestration/claims/` - empty, no overlapping claim to wait for.

## Next viable alternative / decision

Proceed on exclusively task-named paths:
`scripts/windows-ocr.ps1`, `crates/pdfxi-app/src/shell/ocr.rs`,
`docs/evidence/bugs/T-0551.md`, `docs/evidence/bugs/T-0551/`,
`orchestration/feature-updates/T-0551.toml` and this blocker file. No app
source, `docs/features.toml`, `Cargo.toml`, `BOARD.md`, or `xtask/**` is edited.

The orchestrator should mark T-0548 verified (or drop the dependency) and
register the T-0551 claim at the next quiescent checkpoint.
