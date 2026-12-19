---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"release-preflight","title":"Anonymous release listing never proves availability; publish only an approved verified draft","tags":["release","github","preflight","draft","promotion","scripts","decision"],"kind":"decision","updated":"2026-12-19","verified":"2026-12-19","sources":["scripts/release.ps1","scripts/tests/test-release.ps1","scripts/publish.ps1","scripts/tests/test-publish.ps1","docs/releases/windows.md","docs/releases/publication.md","orchestration/blockers/T-0572.md"],"origin":"observed-result","review":{"basis":"observed-result","reference":"T-0572: owner direction removed the 24-hour fuzz duration; release guard, docs and tests re-read against current sources; release tests 122 PASS and publish tests 44 PASS","reviewedAt":"2026-12-19"},"claims":[{"id":"drafts-invisible-to-anonymous-listing","type":"observation","status":"active","evidence":["scripts/release.ps1","docs/releases/windows.md"]},{"id":"preflight-read-only-provisional","type":"decision","status":"active","evidence":["scripts/release.ps1","docs/releases/windows.md","docs/releases/publication.md"]},{"id":"legacy-release-publish-superseded","type":"decision","status":"active","evidence":["docs/releases/windows.md","docs/releases/publication.md","scripts/publish.ps1","docs/evidence/T-0573/review.md"]},{"id":"promotion-requires-explicit-approval","type":"decision","status":"active","evidence":["docs/releases/publication.md","scripts/publish.ps1","docs/releases/windows.md"]},{"id":"qualification-record-is-summary-not-proof","type":"observation","status":"active","evidence":["scripts/publish.ps1","scripts/release.ps1","docs/releases/publication.md"]},{"id":"promotion-patches-only-verified-draft","type":"observation","status":"active","evidence":["scripts/publish.ps1","scripts/tests/test-publish.ps1"]},{"id":"unknown-publication-status-inspect-before-retry","type":"decision","status":"active","evidence":["scripts/publish.ps1","docs/releases/publication.md"]},{"id":"release-tests-fake-github","type":"observation","status":"active","evidence":["scripts/tests/test-release.ps1","scripts/tests/test-publish.ps1","docs/evidence/T-0573/review.md"]},{"id":"final-release-gates-not-relabelled","type":"observation","status":"active","evidence":["docs/releases/publication.md","orchestration/blockers/T-0572.md","docs/evidence/T-0573/review.md"]}]}
---

The release scripts separate checking, building and publication.
`scripts/release.ps1` is a read-only preflight by default and `-Prepare` builds
locally in a fresh directory. Its legacy `-Publish` option is superseded and
must not be used for public release. The single supported GitHub publication
guard is `scripts/publish.ps1`, documented in `docs/releases/publication.md`,
with explicit `DryRun` (default), `Draft` and `Publish` modes. Preflight checks
the clean `main` checkout, origin, tools, tags and GitHub releases; it never
builds, tags or publishes.

Anonymous access never proves availability. Without an authenticated `gh.exe`
the preflight reads only the public GitHub release list, and drafts (including
the one that may later be promoted) are invisible there. An empty or
non-matching public list therefore says nothing about whether a draft exists or
a version is free; the script prints `Drafts=unknown`. An API failure is an
error, not an empty list. A local build is still possible with anonymous
access, but its version is provisional. Authenticate GitHub CLI to see drafts.

Promotion is a separate, explicitly approved step, not part of building:

- `scripts/publish.ps1` requires an authenticated GitHub CLI (push access only;
  credentials stay in the keyring and no token is logged), a clean `main` at
  the exact approved commit, the expected origin, the approved commit already
  on `origin/main`, a matching annotated version tag on local and remote refs,
  reviewed `docs/releases/<version>.md`, frozen payload/material checks and an
  existing draft with exactly the three named assets.
- It requires explicit approval for the exact commit, installer SHA-256,
  manifest SHA-256 and signing status. The approved commit must be on
  `origin/main` before tag and publication checks pass.
- The qualification JSON is a summary, not independent proof: it must bind
  `commit`, `installer` and `manifestSha256` to those inputs and record integer
  `skips` (0), `review` ACCEPT and `windows`, `fuzz`, `ci`, `legal`,
  `reproducible` each PASS. The owner directed on 2026-12-19 that the 24-hour
  fuzz duration is removed and no test run may exceed one hour; the record no
  longer has a `fuzzHours` requirement, but fuzz PASS evidence from the
  deterministic smoke suite and a bounded libFuzzer smoke run is still
  required. Check the original evidence before authorizing.

`scripts/publish.ps1` re-verifies payload, notes, tag, draft state and
downloaded bytes, and PATCHes only the exact draft ID it verified; it never
creates a release or tag, uploads an archive, or moves a published tag.
`DryRun` makes no writes; `Draft` creates/resumes one private draft with the
three explicit assets idempotently; `Publish` promotes an exact verified draft
only with approval. If a PATCH or upload result is uncertain, publication
status is unknown: inspect GitHub first, and never retry a published version or
change a published tag. Uncertain writes are never retried automatically.

`scripts/tests/test-release.ps1` drives an unmodified copy of `release.ps1` in a
synthetic layout with simulated Git and build gates and a compiled fake
`gh.exe` that logs every call: 122 PASS
(`target/integration/T0572-release-tests.log`).
`scripts/tests/test-publish.ps1` exercises `publish.ps1` with fake
`gh`/`git`/`cargo` and a temporary candidate: 44 PASS
(`target/integration/T0572-publish-tests.log`), covering dry-run zero writes;
permission/network; wrong commit/tag/origin/branch/remote main; dirty tree;
skipped/failed verification; hash/manifest mismatches; missing/wrong notes;
licence inventory/archive exclusion; partial upload/resume; corrupt download;
unexpected draft asset; wrong notes/prerelease/already-published metadata;
publish-once; lost/failed PATCH and duplicate-publication refusal. These are
synthetic tests, not live proof. Release reads require one JSON object,
boolean flags, a positive integer ID and assets with scalar names/canonical
SHA-256 digests; GitHub CLI 2.108.0 exports asset state and nullable digest;
require uploaded state and real SHA-256. Read gh JSON as UTF-8.

Publication also re-checks repository materials. `Read-ReleaseNotes` requires
`docs/releases/<version>.md` whose first line is exactly
`# PDFXI <version> release notes` and whose body is non-empty;
`docs/releases/0.1.16.md` now exists. Material checks compare staged LICENSE,
NOTICE, README.md, docs/THIRD_PARTY.md and deny.toml with the repository, verify
the pinned Cargo.lock digest and ordered crate list (one `name@version` per
entry, 572 at this revision), and check the PDFium pin (`chromium/8165`, DLL
name/SHA-256, `pdfium-licenses\` and sorted 19-file `name:hash` inventory). A
read-only audit of historical frozen payload B
(`target/integration/T0570-b26b42d-B`, recorded in
`docs/evidence/T-0569/review.md`) matched those materials. T-0571 and T-0572
changed README.md, so that candidate is historical for commit `b26b42d`; a
fresh final commit/candidate and host qualification are required.

T-0569 was accepted on clean commit `b26b42d` (evidence commit `4ea8de5`):
authenticated preflight, two fresh preparations with identical manifest
`cf2e0ed4...`, frozen `NotSigned` candidate `c90211b3...`, and 123 PASS release
tests. Final release remains blocked by deferred PLAT-002 (`cargo xtask
goal-verify --all` fails), final clean-commit CI and bounded fuzz evidence, a
fresh candidate after README edits, approval bound to the exact final
commit/digests/signing status (the 2026-12-19 approval is not a gate waiver),
public signing trust and the AC-10/no-archive distinction;
`orchestration/blockers/T-0572.md` records them without relabelling.
