# T-0573 — Reconcile publication docs and strengthen release guard tests

Closed the non-blocking Reviewer follow-ups from T-0571 (independent ACCEPT on
`18161ae` + `bd232fa`). No GitHub write, tag, draft, release, archive or product
code change was made; publication remains blocked on the owner/gate
dependencies recorded on T-0572 and in `orchestration/blockers/T-0571.md`.

## What changed

- `docs/releases/windows.md`: removed the older
  `scripts/release.ps1 -Publish` promotion command and qualification schema
  from the preparation guide. It now marks `-Publish` as superseded and directs
  publication to the single documented guard `scripts/publish.ps1` (`DryRun`,
  `Draft`, `Publish`) with its runbook in `docs/releases/publication.md`,
  approved commit already on `origin/main`, the `gh` 2.108.0 JSON field
  contract, and no-archive/no-move-tag rules.
- `docs/releases/publication.md`: prerequisites and tag steps now explicitly
  require the approved commit to already be pushed to `origin/main` (only when
  authorized), show `git ls-remote origin refs/heads/main` verification, and
  explain that the guard refuses if remote `main` differs from the approved
  commit. The qualification paragraph no longer refers readers to the legacy
  `release.ps1` fields.
- `scripts/tests/test-publish.ps1`: added fake-CLI negative cases for dirty
  working tree, wrong origin URL, wrong current branch, remote `main` mismatch,
  unexpected draft asset, wrong draft notes, prerelease draft metadata, and an
  already-published release in `DryRun` mode. Each asserts non-zero exit,
  expected rejection text and zero GitHub write calls.

## Tests

```text
powershell -NoProfile -File scripts/tests/test-publish.ps1
exit 0, 45 PASS (target/integration/T0573-publish-tests.log)
```

Previously added T-0571 cases remain included (wrong commit/tag, permissions,
network, skipped/failed verification, hashes, notes, license inventory,
archive scope, partial upload/resume, corrupt download, lost/failed PATCH,
duplicate publication and token-log hygiene).

```text
. ./scripts/env.ps1 -Lane integrator
cargo xtask verify
exit 0, VERIFY OK (target/integration/T0573-verify.log)
```

## Reviewer follow-ups covered

1. `docs/releases/windows.md` no longer documents the older promotion path and
   explicitly supersedes `release.ps1 -Publish` in favour of `publish.ps1`.
2. `docs/releases/publication.md` states the approved commit must already be on
   `origin/main` before tag/publication checks pass.
3. The optional dirty-tree/wrong-origin/branch/remote-main and
   unexpected-draft-asset/non-draft metadata test cases are added; 45 PASS.
4. Pre-existing `pdfxi-app` test-only warning in `cargo xtask verify` remains
   recorded under T-0571; no Rust was changed here.

## Required regression check and independent review

The card description also requested the existing release suite on the final
files:

```text
powershell -NoProfile -File scripts/tests/test-release.ps1
exit 0, 123 PASS (target/integration/T0573-release-tests.log)
```

`scripts/release.ps1` and `scripts/tests/test-release.ps1` were unchanged.

Independent Reviewer checked commit `674ac77ca26df70911d5dfda76ea3a1a313f01a1`
and returned **ACCEPT** with no blocking defects: legacy `-Publish` path
superseded in docs, `origin/main` requirement documented, all eight new
fake-CLI negative cases and cited logs verified, no real GitHub writes/tags,
and no secrets/user paths. Non-blocking follow-up: refresh the reviewed memory
notes `release-preflight` and `publication-safeguards` whose source hashes moved
with this work (handled separately after card acceptance). Card
`mxtpjxqz-4d-zdcfg6` moved to Done after independent acceptance.
