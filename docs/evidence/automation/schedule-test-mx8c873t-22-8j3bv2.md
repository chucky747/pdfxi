# Schedule test task — card `mx8c873t-22-8j3bv2`

Date: 2026-12-03 (local) / 2026-12-04T02:xxZ (UTC)
Board card: `mx8c873t-22-8j3bv2` — "add a schedule test task"
Workspace HEAD: `9bdf07d`

## What was asked and how it was read

The card was created with no description, comments or subtasks. "Add a schedule
test task" was read as: create a task on a real schedule that runs a check, and
prove the scheduler actually fires it. The deliverable is therefore an OpenCode
automation (a scheduled task), not a source change to PDFXI.

The card description now carries the definition of done. It was written by the
executor at `2026-12-04T02:17:57Z`, six seconds before the first delivery
comment, so the evidence below maps to it explicitly.

## Definition of done, item by item

| Definition of done | Evidence |
|---|---|
| A scheduled task (automation) exists that runs a project check | `aut_23ed18fbb0012fuBlygnUrMOU7`, trigger `every 1 minute`, action runs `run-schedule-test.ps1`, which runs `cargo xtask features verify` |
| The scheduler fired it more than once, one run per slot, with the check passing | proof log runs at `02:21:52Z`, `02:22:52Z` and `02:23:52Z` — three consecutive slots, all `check=cargo-xtask-features-verify exit=0` |
| Proof log and the automation's run record are captured in this file | proof log and `automation.list` JSON below |
| `cargo xtask features verify` is green on the final tree | `FEATURES OK: 146 rows, 142 verified (58 gui, 84 cli)` |

## What was added

1. Automation `aut_23ed18fbb0012fuBlygnUrMOU7`
   - name: `schedule test - card mx8c873t-22-8j3bv2 (v3)`
   - trigger: `every 1 minute`, timezone `America/Toronto`
   - action: shell —
     `powershell -NoProfile -ExecutionPolicy Bypass -File <repo>\target\automation\run-schedule-test.ps1`
   - final state: **paused**, `runCount: 9`, `lastOutcome: fired`, last run
     `exit 0`. It was resumed for the consecutive-run proof and paused again.
2. Worker script `target/automation/run-schedule-test.ps1` (build output, not
   tracked). It resolves the repository root from its own location, runs
   `cargo xtask features verify`, and appends one proof line per run to
   `target/automation/schedule-test-proof.txt`.
3. Proof log `target/automation/schedule-test-proof.txt`.
4. Memory inbox note `~/.config/opencode/memories/inbox/2026-12-04-mx8c873t-schedule-test.md`.

## Evidence

### Proof log written by the scheduled runs

```text
2026-12-04T02:11:51.6208809Z fired automation=schedule-test cwd=D:\Documents\opencode-work head=9bdf07d
2026-12-04T02:12:51.5885786Z fired automation=schedule-test cwd=D:\Documents\opencode-work head=9bdf07d
2026-12-04T02:16:56.9920243Z fired automation=schedule-test check=cargo-xtask-features-verify exit=0 result=FEATURES OK: 146 rows, 142 verified (58 gui, 84 cli) head=9bdf07d
2026-12-04T02:21:52.1933705Z fired automation=schedule-test check=cargo-xtask-features-verify exit=0 result=FEATURES OK: 146 rows, 142 verified (58 gui, 84 cli) head=9bdf07d
2026-12-04T02:22:52.2183701Z fired automation=schedule-test check=cargo-xtask-features-verify exit=0 result=FEATURES OK: 146 rows, 142 verified (58 gui, 84 cli) head=9bdf07d
2026-12-04T02:23:52.1658423Z fired automation=schedule-test check=cargo-xtask-features-verify exit=0 result=FEATURES OK: 146 rows, 142 verified (58 gui, 84 cli) head=9bdf07d
```

How to read the log:

- The first two lines use the `cwd=` format. They come from the first two runs
  of v3, taken before the worker script was extended to run the check. They
  prove recurrence (59.97 s apart, one slot) but record no check result.
- The last four lines record both the check and its exit code. The runs at
  `02:21:52Z`, `02:22:52Z` and `02:23:52Z` are three consecutive one-minute
  slots, each with `exit=0`, so recurrence and the passing check are proven on
  the same consecutive runs. Those three are the acceptance evidence.
- Runs that failed on v1/v2 and on the first v3 draft left no lines because they
  aborted before `Add-Content`; their failure output is described below. The
  deleted v1/v2 automations are not in `automation.list`, so that history is
  visible only in this record, not in the live list.

### Final `automation.list` record

```json
{
  "id": "aut_23ed18fbb0012fuBlygnUrMOU7",
  "name": "schedule test - card mx8c873t-22-8j3bv2 (v3)",
  "trigger": { "type": "every", "every": "1 minute" },
  "tz": "America/Toronto",
  "status": "paused",
  "runCount": 9,
  "lastRunAt": "2026-12-03T21:23:50.941-05:00",
  "lastOutcome": "fired",
  "lastOutput": "Exit code: 0\n2026-12-04T02:23:52.1658423Z fired automation=schedule-test check=cargo-xtask-features-verify exit=0 result=FEATURES OK: 146 rows, 142 verified (58 gui, 84 cli) head=9bdf07d\n"
}
```

`runCount: 9` breaks down as 6 runs that wrote a proof line (2 before the check
was added, 4 after) plus 3 runs that aborted before `Add-Content` while the
worker script was being fixed.

### Project check on the final files

```text
$ cargo xtask features verify
warning: 3 `tests` entr(ies) are not test citations and were skipped:
  PLAT-001: scripts/package.ps1 -SkipBuild (package + manifest + secret scan)
FEATURES OK: 146 rows, 142 verified (58 gui, 84 cli)
  PLAT-001: scripts/install.ps1 -DesktopShortcut (installed GUI + CLI smoke)
  PLAT-002: cargo check --workspace --all-targets
```

## Command-quoting pitfalls found

- v1 used `powershell -NoProfile -Command "... $head ..."`. The outer shell
  expanded `$head` to an empty string, so the job exited 1 with a parser error.
  Deleted.
- v2 escaped `$` but the runner stripped the inner double quotes, corrupting the
  format string; the job exited 1 again. Deleted.
- The first v3 draft set `$ErrorActionPreference = 'Stop'`, so cargo's progress
  output on stderr aborted the script. Fixed by capturing cargo output with
  `Continue` and matching the `FEATURES OK` line.
- The stable pattern is: keep the automation command quote-free and put the
  logic in a `.ps1` file that locates the repo from `$PSScriptRoot`.

## Limitations

- The automation is paused, not deleted, so the board can show the tested
  object. It has an expiry of `2026-12-03T21:25:50-05:00`; a paused automation
  does not run again.
- The worker and proof log live under `target/automation/` (build output), so a
  `cargo clean` would remove them. This document is the durable record.
- The check proves the repository's feature matrix gate, not the whole
  workspace test suite; the card asked for a scheduled test task, not a full CI
  replacement.
- No PDFXI source files were changed by this card.
