---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"release-preflight","title":"Anonymous list proves nothing; publish verified draft","tags":["release","github","preflight","draft","promotion","scripts","decision"],"kind":"decision","updated":"2026-12-25","verified":"2026-12-25","sources":["scripts/release.ps1","scripts/tests/test-release.ps1","scripts/publish.ps1","scripts/tests/test-publish.ps1","docs/releases/windows.md","docs/releases/publication.md","docs/decisions/0021-macos-and-linux-releases.md","docs/decisions/0020-windows-x64-release-scope-and-plat-002-waiver.md"],"origin":"observed-result","review":{"basis":"observed-result","reference":"T-0572 final: ADR 0020, published 0.1.16 checks, Reviewer ACCEPT after cleanup; 47/122 PASS","reviewedAt":"2026-12-20"},"claims":[{"id":"drafts-invisible-to-anonymous-listing","type":"observation","status":"active","evidence":["scripts/release.ps1","docs/releases/windows.md"]},{"id":"preflight-read-only-provisional","type":"decision","status":"active","evidence":["scripts/release.ps1","docs/releases/windows.md","docs/releases/publication.md"]},{"id":"legacy-release-publish-superseded","type":"decision","status":"active","evidence":["docs/releases/windows.md","docs/releases/publication.md","scripts/publish.ps1","docs/evidence/T-0573/review.md"]},{"id":"promotion-requires-explicit-approval","type":"decision","status":"active","evidence":["docs/releases/publication.md","scripts/publish.ps1","docs/releases/windows.md"]},{"id":"qualification-record-is-summary-not-proof","type":"observation","status":"active","evidence":["scripts/publish.ps1","scripts/release.ps1","docs/releases/publication.md"]},{"id":"promotion-patches-only-verified-draft","type":"observation","status":"active","evidence":["scripts/publish.ps1","scripts/tests/test-publish.ps1"]},{"id":"unknown-publication-status-inspect-before-retry","type":"decision","status":"active","evidence":["scripts/publish.ps1","docs/releases/publication.md"]},{"id":"release-tests-fake-github","type":"observation","status":"active","evidence":["scripts/tests/test-release.ps1","scripts/tests/test-publish.ps1","docs/evidence/T-0573/review.md"]},{"id":"final-release-gates-not-relabelled","type":"observation","status":"active","evidence":["docs/releases/publication.md","orchestration/blockers/T-0572.md","docs/evidence/T-0573/review.md"]},{"id":"distribution-scope-notsigned-no-archive","type":"decision","status":"active","evidence":["docs/decisions/0020-windows-x64-release-scope-and-plat-002-waiver.md","docs/releases/0.1.16.md","docs/GOAL.md"]}]}
---

The release scripts separate checking, building and publication.
`scripts/release.ps1` is a read-only preflight by default and `-Prepare` builds
locally in a fresh directory. Its legacy `-Publish` option is superseded and
must not be used for public release. The single supported GitHub publication
guard is `scripts/publish.ps1`, documented in `docs/releases/publication.md`,
with explicit `DryRun` (default), `Draft` and `Publish` modes. Preflight checks
the clean `main` checkout, origin, tools, tags and GitHub releases; it never
builds, tags or publishes.

Anonymous access never proves availability. Without authenticated `gh.exe`,
preflight sees only public releases; drafts are invisible and it prints
`Drafts=unknown`. An empty or non-matching public list proves nothing about a
draft or version availability; an API failure is an error, not an empty list.
Local builds remain possible but provisional; authenticate GitHub CLI to see
drafts.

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
  `commit`, `installer`, `manifestSha256` and `signing` (equal to the installer's
  actual Authenticode status; `NotSigned` for 0.1.16 and 0.1.18) to those inputs and record
  integer `skips` (0), `review` ACCEPT and `windows`, `fuzz`, `ci`, `legal`,
  `reproducible` each PASS. The owner directed on 2026-12-19 that the 24-hour
  fuzz duration is removed and no test run may exceed one hour; the record no
  longer has a `fuzzHours` requirement, but fuzz PASS evidence from the
  deterministic smoke suite and a bounded libFuzzer smoke run is still
  required. Check the original evidence before authorizing.
- Owner decision 2026-12-19 (ADR 0020) bounds the Windows release procedure to
  Windows x64 with the Windows 11 x64 host and MOM PC VM as the only test
  resources; ADR 0021 adds the macOS and Linux packages. `PLAT-002` stays
  deferred (P3) and is waived as a release gate through its ADR citation;
  `goal-verify --all` accepts only such an existing-ADR P3 waiver. Approved
  distribution is installer-only with no archive produced, staged or uploaded.

`scripts/publish.ps1` re-verifies payload, notes, tag, draft and downloaded
bytes and PATCHes only the exact draft ID; it never creates a release/tag,
uploads an archive or moves a published tag. `DryRun` writes nothing; `Draft`
resumes one private draft with the three explicit assets idempotently;
`Publish` promotes an exact verified draft only with approval. Uncertain writes
report unknown status: inspect GitHub, never auto-retry, and never retry a
published version.

`scripts/tests/test-release.ps1` drives `release.ps1` in a synthetic layout
with simulated Git/build gates and a fake `gh.exe`: 122 PASS
(`T0572-owner2-release-tests.log`). `scripts/tests/test-publish.ps1` exercises
`publish.ps1` with fake `gh`/`git`/`cargo` and a temporary candidate: 47 PASS
(`T0572-owner2-publish-tests.log`), covering dry-run zero writes;
permission/network; wrong commit/tag/origin/branch/remote main; dirty tree;
failed verification; hash/manifest/signing-status mismatches; notes; licence
inventory/archive exclusion; partial upload/resume; corrupt download;
unexpected draft asset; metadata failures; publish-once; lost PATCH and
duplicate-publication refusal. Synthetic tests are not live proof. Release
reads require one JSON object, typed flags/ID/assets with uploaded state and
real `sha256:` digest, UTF-8 decoded; GitHub CLI 2.108.0 exports nullable
digest.

Publication re-checks repository materials: notes must start exactly
`# PDFXI <version> release notes` with a non-empty body; LICENSE, NOTICE,
README.md, docs/THIRD_PARTY.md and deny.toml must match; Cargo.lock digest/572
crate list and the PDFium `chromium/8165` DLL/SHA-256 plus sorted 19-file
licence inventory are pinned. Historical `b26b42d` payload audit is in
`docs/evidence/T-0569/review.md`; later README edits make it historical.

T-0569 was accepted on clean `b26b42d` with identical manifest `cf2e0ed4...`,
frozen `NotSigned` `c90211b3...` and 123 release tests. On 2026-12-19 the owner
decision (ADR 0020) settled PLAT-002 through its existing ADR citation,
`NotSigned` disclosure and installer-only/no-archive scope; the `6b3f942`
candidate is historical. The guard then published Windows 0.1.16 and 0.1.18:
0.1.18 (tag on `9196a00`) ran DryRun, Draft and Publish with exit 0 after the
owner approved and anonymous downloads matched the approved digests.

Revalidated 2026-12-20 after final independent Reviewer ACCEPT (47/122 PASS).

Revalidated on 2026-12-25 after the Windows 0.1.18 publication against `scripts/publish.ps1`, `docs/releases/publication.md` and `docs/releases/windows.md`.
