---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"fuzz-bench-host-limits","title":"Fuzz needs MSVC; bench flag is --report; save budgets are I/O-bound","tags":["migrated-memory","fuzz","benchmarks","toolchain","host"],"kind":"tested-lesson","updated":"2026-12-13","verified":"2026-12-13","sources":["orchestration/blockers/T-0260A-fuzz-toolchain.md","orchestration/blockers/T-0260B-budget.md","docs/evidence/acceptance/T-0260B.md","xtask/src/bench.rs"],"origin":"tested-lesson","review":{"basis":"tested-lesson","reference":"T-0260A and T-0260B blockers and evidence; migrated from veyra-core memories/projects/opencode-work PROJECT.md and LESSONS.md","reviewedAt":"2026-12-13"},"claims":[{"id":"fuzz-entry-crate","type":"tested-lesson","status":"active","evidence":["orchestration/blockers/T-0260A-fuzz-toolchain.md"]},{"id":"bench-report-flag","type":"tested-lesson","status":"active","evidence":["xtask/src/bench.rs"]},{"id":"save-budget-io-bound","type":"tested-lesson","status":"active","evidence":["docs/evidence/acceptance/T-0260B.md","orchestration/blockers/T-0260B-budget.md"]}]}
---

- **Fuzzing.** `libfuzzer-sys` needs MSVC. `cargo check` on `fuzz/` fails under
  MinGW g++ and WinLibs clang, ASAN is unsupported on `x86_64-pc-windows-gnu`,
  and the MSVC Build Tools installer needs elevation that only the owner can
  give (`orchestration/blockers/T-0260A-fuzz-toolchain.md`). Keep the bounded
  logic in the `libfuzzer-sys`-free `fuzz/entry` crate with its deterministic
  runner, and keep the `fuzz_target!` wrappers thin so the runner still builds
  here.
- **Benchmarks.** The command is `cargo xtask bench --report`; `bench report`
  fails in clap. Check a subcommand's own `--help` before recording a gate as
  broken.
- **Save budgets.** `pdfxi-document` saves with `sync_all` plus an atomic
  rename, so save time is dominated by filesystem durability, not file size; a
  51 KB PDF can save slower than a 119 KB one. Derived per-size floors are
  therefore misleading. Measure the real corpus and record the breach; never
  lower the budget or swap the fixture (`docs/evidence/acceptance/T-0260B.md`).

Migrated on 2026-12-13 from the old memory store (PROJECT.md "Campaign gates
and build rules", LESSONS.md).
