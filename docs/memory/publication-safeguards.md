---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"publication-safeguards","title":"Publish guard: dry-run, manifest, resume, no retry","tags":["release","publication","github","safeguards","rollback","scripts","decision"],"kind":"decision","updated":"2026-12-25","verified":"2026-12-25","sources":["scripts/publish.ps1","scripts/tests/test-publish.ps1","docs/releases/publication.md","docs/releases/windows.md","orchestration/blockers/T-0571.md","orchestration/blockers/T-0572.md","docs/decisions/0020-windows-x64-release-scope-and-plat-002-waiver.md","docs/GOAL.md"],"origin":"observed-result","review":{"basis":"observed-result","reference":"T-0572 final: ADR 0020, published 0.1.16 checks, Reviewer ACCEPT after cleanup; 47/122 PASS","reviewedAt":"2026-12-20"},"claims":[{"id":"single-documented-publication-guard","type":"decision","status":"active","evidence":["scripts/publish.ps1","docs/releases/publication.md","docs/releases/windows.md","docs/evidence/T-0573/review.md"]},{"id":"publish-dry-run-default-no-writes","type":"decision","status":"active","evidence":["scripts/publish.ps1","scripts/tests/test-publish.ps1"]},{"id":"qualification-binds-manifest-sha256","type":"decision","status":"active","evidence":["docs/decisions/0020-windows-x64-release-scope-and-plat-002-waiver.md","docs/releases/publication.md","scripts/publish.ps1"]},{"id":"draft-three-explicit-assets-idempotent","type":"decision","status":"active","evidence":["scripts/publish.ps1","scripts/tests/test-publish.ps1"]},{"id":"uncertain-write-inspect-never-retry","type":"decision","status":"active","evidence":["scripts/publish.ps1","docs/releases/publication.md"]},{"id":"published-release-immutable-new-patch","type":"decision","status":"active","evidence":["docs/releases/publication.md"]},{"id":"publication-least-privilege-no-token-logs","type":"decision","status":"active","evidence":["scripts/publish.ps1","docs/releases/publication.md"]},{"id":"approved-commit-must-be-on-origin-main","type":"decision","status":"active","evidence":["scripts/publish.ps1","docs/releases/publication.md","docs/evidence/T-0573/review.md"]},{"id":"final-release-gates-not-relabelled","type":"observation","status":"active","evidence":["docs/decisions/0020-windows-x64-release-scope-and-plat-002-waiver.md","docs/evidence/T-0571/review.md","docs/evidence/T-0573/review.md","orchestration/blockers/T-0571.md","orchestration/blockers/T-0572.md"]},{"id":"qualification-binds-signing-status","type":"decision","status":"active","evidence":["scripts/publish.ps1","scripts/tests/test-publish.ps1","docs/releases/publication.md"]},{"id":"adr-backed-waiver-and-installer-only-scope","type":"decision","status":"active","evidence":["docs/decisions/0020-windows-x64-release-scope-and-plat-002-waiver.md","docs/GOAL.md","scripts/publish.ps1"]}]}
---

`scripts/publish.ps1` is the single documented GitHub publication guard,
separate from packaging, with explicit `DryRun` (default), `Draft` and
`Publish` modes. `docs/releases/windows.md` marks the legacy
`scripts/release.ps1 -Publish` path superseded. Before any write the guard
requires a clean `main` at the exact approved commit (already on `origin/main`),
the expected origin, frozen candidate, approved installer SHA-256, reviewed
versioned notes, pinned materials/lockfile/PDFium-licence inventory, a
qualification record binding `manifestSha256` and the installer's actual
Authenticode `signing` status, matching local and peeled annotated tag,
`cargo xtask verify`, `cargo xtask goal-verify --all` and GitHub
`.permissions.push`. Owner decision 2026-12-19 (ADR 0020) bounds the Windows
release to x64 with the MOM PC VM as the only external test resource; `PLAT-002`
stays deferred (P3) and is waived through its ADR citation, every unwaived row
and gate staying enforced.

- **Dry-run makes no GitHub writes.** Reports whether a draft is missing,
  partial or exact; refuses an already-published version; never
  creates/uploads/downloads/PATCHes.
- **Qualification binds manifest and signing.** Beyond `commit`, `installer`,
  `skips=0`, `review=ACCEPT` and `windows/fuzz/ci/legal/reproducible` PASS,
  `manifestSha256` must equal the frozen candidate manifest and `signing` the
  installer's real status; 0.1.16 and 0.1.18 are published `NotSigned` with the
  SmartScreen warning disclosed (a local self-signed certificate is not public
  trust). Since 2026-12-19 no `fuzzHours>=24` is required and no test run may
  exceed one hour; `fuzz=PASS` still needs the deterministic suite and a bounded
  libFuzzer smoke run, with original logs inspected before approval.
- **Draft recovery is explicit and idempotent.** `Draft` creates one private
  draft (`--draft --verify-tag`), uploads only the three named assets
  individually, skips uploaded assets with matching `sha256:` digests and
  clobbers only mismatched known assets while still a draft. Unexpected assets,
  wrong notes/tag or non-draft metadata fail closed.
- **Uncertain writes are never retried automatically.** Partial upload or a
  lost PATCH returns "inspect before retrying"; `Draft` resumes missing uploads
  and a published release is refused. `Publish` requires an existing exact
  draft, downloads and verifies all three assets, rechecks source/tag/draft ID,
  PATCHes only that ID, then verifies public URL, state and assets.
- **Published releases are immutable.** Defects get a new patch version;
  rollback installs a verified release and uninstall keeps documents/settings.
  Never overwrite assets, move or force-push a tag, or upload an archive.
- **Least privilege and secret hygiene.** `gh` holds the credentials in the
  keyring; the script prints no token and checks only `.permissions.push` (not
  admin). Tests inject a fake token and verify it is absent from output/calls.
- **Final gates are not relabelled.** Each release requires a clean final
  commit with `goal-verify --all` passing, local CI and bounded fuzz evidence,
  a fresh A/B candidate, host qualification on the exact frozen installer,
  explicit owner approval bound to the exact
  commit/installer/manifest/signing status, independent Reviewer ACCEPT and
  publication/download verification. The guard published Windows 0.1.18 on
  2026-12-25: DryRun, Draft and Publish exited 0 after owner approval, and
  anonymous downloads matched all three approved digests.

Synthetic tests `scripts/tests/test-publish.ps1` (47 PASS) and
`test-release.ps1` (122 PASS) use fake `gh`/`git`/`cargo`, a temporary candidate
with real PDFium/licence files, and cover zero-write dry-run, permission or
network failure, wrong commit/tag/origin/branch/main, dirty tree, failed
verification, hash/manifest/signing mismatches, notes, licence/archive
exclusion, upload/resume, corrupt download, unexpected asset, metadata failure,
publish-once, lost PATCH and duplicate refusal. Synthetic tests are not live
proof.

Revalidated on 2026-12-25 after the Windows 0.1.18 publication against
`scripts/publish.ps1`, `docs/releases/publication.md` and the publish logs.
