# T-0571 — Release safeguards, runbook and recovery

Implemented the separate publication guard in `scripts/publish.ps1` and its
synthetic GitHub test suite in `scripts/tests/test-publish.ps1`. The real
repository has no tag, draft, release or remote write created by this work.

## What changed

- `scripts/publish.ps1` supports explicit `-Mode DryRun` (default),
  `-Mode Draft` and `-Mode Publish`; it requires a clean `main`, expected
  origin, exact `-Commit`, frozen candidate directory, explicit installer
  digest and reviewed qualification JSON.
- Before any write it validates the versioned `docs/releases/<version>.md`
  notes, root/staging manifest equality, every staged payload hash, required
  viewer/CLI/PDFium/license files, repository notices, lockfile digest and
  ordered crate inventory, pinned PDFium `chromium/8165` DLL and sorted
  19-file license inventory, signature status, an annotated version tag
  pointing at both local and remote `main`, both `cargo xtask verify` and
  `cargo xtask goal-verify --all`, the qualification record (including
  `manifestSha256` binding), and GitHub `.permissions.push` only.
- `-Mode DryRun` makes no writes and prints whether a draft is missing or would
  be created/resumed; it refuses an already-published version.
- `-Mode Draft` creates at most one private draft (`gh release create` with
  `--draft --verify-tag` and no upload globs), uploads only the three explicit
  files individually, skips already-`uploaded` assets with exact `sha256:`
  digests, clobbers only mismatched assets while the release is still a draft,
  and fails closed on unknown assets or metadata changes. Partial uploads can
  be resumed idempotently; failed writes are never retried automatically.
- `-Mode Publish` requires an existing exact draft, downloads all three assets
  into a temporary directory and verifies local hashes, rechecks source and
  tag state and draft identity, PATCHes only that draft ID to `draft=false`,
  and verifies the public release URL, non-draft/non-prerelease state and exact
  three assets. A failed/lost PATCH reports `Publication status unknown` and
  never retries; a subsequent invocation refuses the published release.
- No token/environment credential is read, printed, passed as an argument or
  asked for; authentication stays in `gh`'s keyring. The script requires only
  `push`, not repository administration.
- `docs/releases/publication.md`: prerequisites, approval and signing scope,
  least-privilege credentials, preparation/reproducibility, qualification
  fields, tag creation only after gates, dry-run/draft/publish commands,
  draft recovery, lost-response handling and post-publication rollback (new
  patch, never overwrite/move tags or assets).
- `docs/releases/0.1.16.md`: versioned notes with exact required heading;
  installer-only scope, short-window rail fix, viewer/CLI description,
  installer/uninstall behavior and honest signature limits.
- `README.md` and `docs/book/src/install.md`: release links, download hash
  verification, installer-only GitHub scope (no uploaded archive), uninstall
  preservation and signing status corrected for unsigned/self-signed builds.
- `scripts/tests/test-publish.ps1` builds synthetic candidate/manifest/materials
  with real pinned PDFium + license files and a compiled fake `gh.exe`/`git.exe`/
  `cargo.exe`; every test uses synthetic files, temporary state and fake
  responses. It invokes the production script in a disposable fixture and
  checks both exit codes and call logs.

## Test results

```text
powershell -NoProfile -File scripts/tests/test-publish.ps1
exit 0, 37 PASS (target/integration/T0571-publish-tests.log)
```

Key covered scenarios:

- qualification record accepted; every missing/altered field, `skips=1`,
  `fuzzHours=23`, failed CI and manifest-binding mismatch rejected;
- dry-run makes zero writes; insufficient push permission and GitHub network
  failure make zero writes; wrong commit and wrong tag commit fail closed;
- skipped/failed `cargo xtask verify` and `cargo xtask goal-verify --all`
  prevent writes; mismatched approved hash, manifest qualification, versioned
  notes (missing/wrong heading), PDFium license inventory and unexpected
  archive/output entry prevented;
- partial upload stops after the first asset without publication, then resumes
  by uploading exactly the two missing assets with no recreate/PATCH;
- wrong draft digest and corrupt downloaded bytes fail before PATCH;
- exact draft publishes once after three verified downloads and verifies the
  public URL; lost PATCH reports unknown status with one write total, a retry
  refuses `Release already published` with zero writes, and a hard PATCH
  failure leaves state unchanged;
- fake `GH_TOKEN` value never appears in output/calls and no `gh auth token`
  or admin permission is used.

Existing release safeguards remain green:

```text
powershell -NoProfile -File scripts/tests/test-release.ps1
exit 0, 123 PASS (target/integration/T0571-release-tests.log)
```

`docs/releases/0.1.16.md` passes the exact `Read-ReleaseNotes` heading/body
rule in the production script fixture. Real repository materials/notes checks
for a final candidate are required after the T-0571 documentation changes.

Real repository clean-commit dry run (`18161ae`): `powershell -NoProfile -File
scripts/release.ps1` exited 0 with authenticated GitHub access, no collision,
`dirty=False` and `DRY RUN: local preparation eligible; no changes`
(`target/integration/T0571-preflight.log`). Remote refs remained unchanged
(main `3a608c4…`; tags `v0.1.2`, `v0.1.1`, `v0.1.0`; no `v0.1.16` tag/draft or
release created). `Read-ReleaseNotes` accepted `docs/releases/0.1.16.md`
(heading `# PDFXI 0.1.16 release notes`, 3,410 characters).

Current qualification gates (unresolved, not waived):

- `cargo xtask goal-verify --all` still fails on deferred `PLAT-002` in this
  workspace (`target/integration/T0571-goal-verify.log`, exit 1); no release
  tag may be created until it passes on the final clean commit.
- Clean 24-hour fuzz evidence and required CI qualification on the final commit
  are not present. Qualification JSON values are summaries, not proof.
- The T-0571 documentation changes alter `README.md`, which is copied into the
  frozen candidate staging. Therefore the previously qualified candidate
  `b26b42d-B` (`c90211b3…`) is historical evidence for commit `b26b42d`, not a
  valid final candidate for this commit. A fresh commit, fresh two-run
  preparation, host re-qualification on the exact new EXE and independent
  review are required before any publication.
- No explicit owner approval for a release target/digest/signing status has
  been given; no tag, draft, release or archive was created. See
  `orchestration/blockers/T-0571.md`.

No library code changed; the publication guard is Windows PowerShell 5.1
(+ reused Windows GNU Rust, Inno Setup, PDFium cache) and `cargo xtask verify`
is the final project check.

## Independent review

Independent Reviewer checked commits `18161ae` and `bd232fa` (evidence logs,
49 synthetic test checks, fail-closed behavior, runbook, notes, scope, blockers)
and returned **ACCEPT**. Non-blocking follow-ups recorded for T-0572: reconcile
the older `release.ps1 -Publish` section in `docs/releases/windows.md`, state
that the approved commit must already be on `origin/main` before tag/Assert-Tag,
optional dirty-tree/branch/unknown-asset test additions, and the pre-existing
`pdfxi-app` dead-code warning in the final verify log. Card `mxs56ryn-6-qecmuk`
moved to Done after independent acceptance.
