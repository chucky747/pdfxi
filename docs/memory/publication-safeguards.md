---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"publication-safeguards","title":"Publication guard: dry-run default, manifest-bound qualification, idempotent draft recovery, no retry after publish","tags":["release","publication","github","safeguards","rollback","scripts","decision"],"kind":"decision","updated":"2026-12-19","verified":"2026-12-19","sources":["scripts/publish.ps1","scripts/tests/test-publish.ps1","docs/releases/publication.md","docs/releases/windows.md","docs/evidence/T-0573/review.md","orchestration/blockers/T-0571.md","orchestration/blockers/T-0572.md"],"origin":"observed-result","review":{"basis":"observed-result","reference":"T-0572: owner direction removed the 24-hour fuzz duration; release guard, docs and tests re-read against current sources; publish tests 44 PASS and release tests 122 PASS","reviewedAt":"2026-12-19"},"claims":[{"id":"single-documented-publication-guard","type":"decision","status":"active","evidence":["scripts/publish.ps1","docs/releases/publication.md","docs/releases/windows.md","docs/evidence/T-0573/review.md"]},{"id":"publish-dry-run-default-no-writes","type":"decision","status":"active","evidence":["scripts/publish.ps1","scripts/tests/test-publish.ps1"]},{"id":"qualification-binds-manifest-sha256","type":"decision","status":"active","evidence":["scripts/publish.ps1","docs/releases/publication.md"]},{"id":"draft-three-explicit-assets-idempotent","type":"decision","status":"active","evidence":["scripts/publish.ps1","scripts/tests/test-publish.ps1"]},{"id":"uncertain-write-inspect-never-retry","type":"decision","status":"active","evidence":["scripts/publish.ps1","docs/releases/publication.md"]},{"id":"published-release-immutable-new-patch","type":"decision","status":"active","evidence":["docs/releases/publication.md"]},{"id":"publication-least-privilege-no-token-logs","type":"decision","status":"active","evidence":["scripts/publish.ps1","docs/releases/publication.md"]},{"id":"approved-commit-must-be-on-origin-main","type":"decision","status":"active","evidence":["scripts/publish.ps1","docs/releases/publication.md","docs/evidence/T-0573/review.md"]},{"id":"final-release-gates-not-relabelled","type":"observation","status":"active","evidence":["orchestration/blockers/T-0571.md","orchestration/blockers/T-0572.md","docs/evidence/T-0571/review.md","docs/evidence/T-0573/review.md"]}]}
---

`scripts/publish.ps1` is the single documented GitHub publication guard,
separate from packaging, and supports explicit `DryRun` (default), `Draft` and
`Publish` modes. `docs/releases/windows.md` explicitly marks the legacy
`scripts/release.ps1 -Publish` promotion path superseded. The guard requires a
clean `main` at the exact commit, the expected origin, the approved commit
already on `origin/main`, frozen candidate operations, approved installer
SHA-256, reviewed versioned notes, pinned materials/lockfile/PDFium-licence
inventory, a qualification record binding `manifestSha256`, matching local and
peeled annotated tag commit, `cargo xtask verify`, `cargo xtask goal-verify
--all` and GitHub `.permissions.push` before any write.

- **Dry-run makes no GitHub writes.** It reports whether a draft is missing,
  partial or exact, refuses an already-published version, and never
  creates/uploads/downloads/PATCHes.
- **Qualification binds the manifest.** In addition to `commit`, `installer`,
  `skips=0`, `review=ACCEPT` and the `windows/fuzz/ci/legal/reproducible` PASS
  fields, `publish.ps1` requires `manifestSha256` equal to the frozen candidate
  manifest. On 2026-12-19 the owner directed removal of the 24-hour fuzz
  duration and set a one-hour ceiling per test run; the guard no longer
  requires `fuzzHours>=24`, but still requires `fuzz=PASS`. The fuzz evidence is
  the deterministic smoke suite plus a bounded libFuzzer smoke run under one
  hour total; the original fuzz/CI/Windows logs are inspected before approval.
- **Draft recovery is explicit and idempotent.** `Draft` creates one private
  draft with `--draft --verify-tag`, uploads only the three named assets
  individually (no module/glob), skips already uploaded assets with matching
  `sha256:` digests and clobbers only mismatched known assets while still a
  draft. Unexpected assets, wrong notes/tag or non-draft/prerelease metadata
  fail closed.
- **Uncertain writes are never retried automatically.** Partial upload or lost
  PATCH returns an "inspect before retrying" error; rerunning `Draft` resumes
  missing uploads, while a published release is refused (`Release already
  published`) and never mutated. `Publish` requires an existing exact draft,
  downloads all three assets and verifies local hashes, rechecks source/tag and
  draft ID, PATCHes only that ID, then verifies public URL/state/assets.
- **Published releases are immutable.** Defects get a new patch version;
  rollback is install previous/fixed release after digest verification and
  uninstall preserves user documents/settings. Never overwrite assets, move
  or force-push a published tag, or upload an archive.
- **Least privilege and secret hygiene.** `gh` owns credentials in the keyring;
  the script reads/prints no token, calls no token command and checks only
  `.permissions.push` (not admin). Tests inject a fake secret token and verify
  it is absent from output/calls.
- **Final gates are not relabelled.** `docs/releases/0.1.16.md` exists, but
  final release still requires PLAT-002/`goal-verify --all`, clean final-commit
  CI and bounded fuzz evidence, a fresh candidate and host qualification after
  README/docs edits, explicit owner approval bound to the exact commit/digests/
  signing status, and resolution of public signing trust and AC-10/no-archive
  scope; `orchestration/blockers/T-0572.md` records the current open
  dependencies. The owner approval recorded 2026-12-19 is not a waiver of any
  gate.

Synthetic proof: `scripts/tests/test-publish.ps1` exit 0, 44 PASS in
`target/integration/T0572-publish-tests.log` (fake `gh`/`git`/`cargo` and a
temporary candidate with real PDFium/licence files), covering dry-run zero
writes, insufficient permission/network, wrong commit/tag/origin/branch/remote
main, dirty tree, skipped/failed verification, hash/manifest mismatches,
missing/wrong notes, licence inventory and archive exclusion, partial upload
and idempotent resume, corrupt download, unexpected draft asset, wrong notes,
prerelease and already-published metadata, publish-once, lost/failed PATCH and
duplicate-publication refusal. `scripts/tests/test-release.ps1` remains 122
PASS (`target/integration/T0572-release-tests.log`). No real GitHub write,
tag, draft, release or archive occurred.
