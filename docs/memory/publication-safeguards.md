---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"publication-safeguards","title":"Publication guard: dry-run default, manifest-bound qualification, idempotent draft recovery, no retry after publish","tags":["release","publication","github","safeguards","rollback","scripts","decision"],"kind":"decision","updated":"2026-12-18","verified":"2026-12-18","sources":["scripts/publish.ps1","scripts/tests/test-publish.ps1","docs/releases/publication.md","docs/evidence/T-0571/review.md","orchestration/blockers/T-0571.md"],"origin":"observed-result","review":{"basis":"observed-result","reference":"T-0571: publication guard implemented and tested with fake GitHub CLI (37 PASS), including dry-run no writes, permission/network/tag/qualification/hash/notes/license/scope failures, partial-upload resume, lost PATCH retry refusal and duplicate publication; final release gates recorded blocked","reviewedAt":"2026-12-18"},"claims":[{"id":"publish-dry-run-default-no-writes","type":"decision","status":"active","evidence":["scripts/publish.ps1","scripts/tests/test-publish.ps1"]},{"id":"qualification-binds-manifest-sha256","type":"decision","status":"active","evidence":["scripts/publish.ps1","docs/releases/publication.md"]},{"id":"draft-three-explicit-assets-idempotent","type":"decision","status":"active","evidence":["scripts/publish.ps1","scripts/tests/test-publish.ps1"]},{"id":"uncertain-write-inspect-never-retry","type":"decision","status":"active","evidence":["scripts/publish.ps1","docs/releases/publication.md"]},{"id":"published-release-immutable-new-patch","type":"decision","status":"active","evidence":["docs/releases/publication.md"]},{"id":"publication-least-privilege-no-token-logs","type":"decision","status":"active","evidence":["scripts/publish.ps1","docs/releases/publication.md"]},{"id":"final-release-gates-not-relabelled","type":"observation","status":"active","evidence":["orchestration/blockers/T-0571.md","docs/evidence/T-0571/review.md"]}]}
---

`scripts/publish.ps1` guards GitHub publication separately from packaging and
supports explicit `DryRun` (default), `Draft` and `Publish` modes. It requires a
clean `main` at the exact commit, the frozen candidate directory, the approved
installer SHA-256, reviewed versioned notes, pinned materials/lockfile/PDFium
license inventory, a qualification record, matching local/remote annotated tag
commit, `cargo xtask verify`, `cargo xtask goal-verify --all` and GitHub push
permission before any write.

- **Dry-run makes no GitHub writes.** It reports whether a draft is missing,
  partial or exact and never creates/uploads/downloads/PATCHes.
- **Qualification binds the manifest.** In addition to `commit`, `installer`,
  `skips=0`, `fuzzHours>=24`, `review=ACCEPT` and the `windows/fuzz/ci/legal/
  reproducible` PASS fields, `publish.ps1` requires `manifestSha256` equal to
  the frozen candidate manifest. A summary JSON is not independent proof; the
  original 24-hour fuzz/CI/Windows evidence is inspected before approval.
- **Draft recovery is explicit and idempotent.** `Draft` creates one private
  draft with `--draft --verify-tag`, uploads only the three named assets
  individually (no module/glob), skips already uploaded assets with matching
  `sha256:` digests and clobbers only mismatched known assets while still a
  draft. Unknown assets, wrong notes/tag or non-draft state fail closed.
- **Uncertain writes are never retried automatically.** Partial upload or lost
  PATCH returns an "inspect before retrying" error; rerunning `Draft` resumes
  missing uploads, while a published release is refused (`Release already
  published`) and never mutated. `Publish` requires an existing exact draft,
  downloads all three assets and verifies local hashes, rechecks source/tag and
  draft ID, PATCHes only that ID, then verifies public URL/state/assets.
- **Published releases are immutable.** Defects get a new patch version;
  rollback is install previous/fixed release after digest verification and
  uninstall preserves user documents/settings. Never overwrite assets or move
  a published tag.
- **Least privilege and secret hygiene.** `gh` owns credentials in the keyring;
  the script reads/prints no token, calls no token command and checks only
  `.permissions.push` (not admin). Tests inject a fake secret token and verify
  it is absent from output/calls.
- **Final gates are not relabelled.** `docs/releases/0.1.16.md` now exists, but
  final release still requires PLAT-002/goal-verify, clean 24-hour fuzz and
  required CI on the final commit, a fresh candidate/qualification after
  README changes and explicit owner approval; `orchestration/blockers/T-0571.md`
  records the open dependencies.

Synthetic proof: `scripts/tests/test-publish.ps1` exit 0, 37 PASS in
`target/integration/T0571-publish-tests.log` (fake gh/git/cargo and temporary
candidate with real PDFium/license files); `test-release.ps1` 123 PASS; no real
GitHub write or archive occurred.
