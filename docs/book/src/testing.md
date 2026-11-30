# Testing and performance

- [Testing and performance budgets](../../TESTING.md) — test pyramid, corpus,
  rendering/security/accessibility tests, performance budgets.
- [Corpus policy](../../CORPUS.md) — fixture and corpus sources.

- [End-to-end journeys](../../testing/e2e.md) - JSON journeys against the real
  viewer, capability skips, reports and the current coverage list.
  The static [coverage gate](../../testing/e2e-coverage.md) maps all 15
  `Capability` variants to journeys without a viewer.
  viewer, capability skips, reports and the current coverage list.

`cargo xtask e2e --coverage` checks the mapping and exits non-zero on an
unmapped or unknown variant; it needs no suite or viewer.

`cargo xtask e2e --list` discovers journeys; `cargo xtask e2e --suite smoke`
runs them against the installed viewer (or `--exe <viewer.exe>` for a lane
build). Pointer steps are opt-in with `--pointer-input`; without it a pointer
journey reports `SKIP (pointer_input_unavailable)` instead of failing.
A journey declaring `requires: "shared_folder"` skips as
`SKIP (shared_folder_unavailable)` when its viewer has no `Shared` rail button.
Both skips are reported in `report.json`, `report.md` and `triage.md`.

M1 exit budgets include a 500-page open under 1.5 s and a first page under
300 ms. These are targets to verify, not claims. See the
[viewer](../../features/view.md) page.
