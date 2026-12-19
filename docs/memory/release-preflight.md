---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"release-preflight","title":"Anonymous release listing never proves availability; promote only an approved verified draft","tags":["release","github","preflight","draft","promotion","scripts","decision"],"kind":"decision","updated":"2026-12-18","verified":"2026-12-18","sources":["scripts/release.ps1","scripts/tests/test-release.ps1","docs/releases/windows.md","docs/evidence/T-0570/review.md"],"origin":"observed-result","review":{"basis":"observed-result","reference":"T-0569: additionally verified on clean b26b42d with authenticated GitHub preflight, two fresh preparations/manifest cf2e0ed4, frozen candidate c90211b3, 123 PASS tests; independent Reviewer ACCEPT; publication still blocked by missing notes, PLAT-002, fuzz/CI","reviewedAt":"2026-12-18"},"claims":[{"id":"drafts-invisible-to-anonymous-listing","type":"observation","status":"active","evidence":["scripts/release.ps1","docs/releases/windows.md"]},{"id":"preflight-read-only-provisional","type":"decision","status":"active","evidence":["scripts/release.ps1","docs/releases/windows.md"]},{"id":"promotion-requires-explicit-approval","type":"decision","status":"active","evidence":["docs/releases/windows.md","scripts/release.ps1"]},{"id":"qualification-record-is-summary-not-proof","type":"observation","status":"active","evidence":["scripts/release.ps1","docs/releases/windows.md"]},{"id":"promotion-patches-only-verified-draft","type":"observation","status":"active","evidence":["scripts/release.ps1"]},{"id":"unknown-publication-status-inspect-before-retry","type":"decision","status":"active","evidence":["scripts/release.ps1","docs/releases/windows.md"]},{"id":"release-tests-fake-github","type":"observation","status":"active","evidence":["scripts/tests/test-release.ps1"]}]}
---

The release scripts separate checking, building and publishing. `scripts/release.ps1`
is a read-only preflight by default, `-Prepare` builds locally, and only `-Publish`
can write to GitHub. The preflight checks the clean `main` checkout, origin, tools,
tags and GitHub releases; it never builds, tags or publishes.

Anonymous access never proves availability. Without an authenticated `gh.exe` the
script reads only the public GitHub release list, and drafts (including the one that
may later be promoted) are invisible there. An empty or non-matching public list
therefore says nothing about whether a draft exists or a version is free; the script
prints `Drafts=unknown`. An API failure is an error, not an empty list. A local build
is still possible with anonymous access, but its version is provisional. Authenticate
GitHub CLI to see drafts.

Promotion is a separate, explicitly approved step, not part of building:

- It requires an authenticated GitHub CLI, a matching annotated tag on local and
  remote `main`, reviewed `docs/releases/<version>.md` notes, and an existing draft
  with exactly the three named assets.
- It requires explicit approval for the exact commit, installer SHA-256 and signing
  status.
- The qualification JSON is a summary, not independent proof: it must bind `commit`
  and `installer` to those inputs and record integer `skips` (0), `fuzzHours` (at
  least 24), `review` ACCEPT and `windows`, `fuzz`, `ci`, `legal`, `reproducible`
  each PASS. Check the original evidence before authorizing.

The publish path re-verifies the payload, notes, tag, draft state and downloaded
bytes, and PATCHes only the exact draft ID it verified; it never creates a release or
a tag. If the PATCH result is uncertain (timeout or failure), publication status is
unknown: inspect GitHub first, and never retry a published version or change a
published tag. The lost-response test exercises exactly this: one simulated PATCH
whose response is lost, then a retry that writes nothing because the release is
already published.

`scripts/tests/test-release.ps1` drives an unmodified copy of `release.ps1` in a
synthetic repository layout with simulated Git and build gates and a compiled fake
`gh.exe` that logs every call and rejects unexpected operations. PowerShell comparisons
can coerce numbers to booleans and stringify malformed IDs. Read-DraftState
checks one JSON object, actual boolean flags, a positive integer ID and an
array of assets with scalar names and canonical SHA-256 digests before value
comparisons. The same checks apply before promotion and during public readback.
A rejected public response does not undo the write. GitHub CLI 2.108.0
exports asset state and a nullable digest. Require uploaded state and a real
SHA-256, not a placeholder. Windows PowerShell uses the console code page to
decode native stdout. Read gh JSON as UTF-8 and restore the previous encoding
in finally so non-ASCII notes survive comparison. The 123 PASS lines in
`target/integration/T0569-materials.log` include 36 fake CLI entry cases; they are
synthetic, not live proof.

Publication also re-checks the release materials against the repository.
`Read-ReleaseNotes` requires `docs/releases/<version>.md` whose first line is exactly
`# PDFXI <version> release notes` and whose body is not empty; `docs/releases/0.1.16.md`
is absent, so publication is blocked. `Assert-ReleaseMaterials` compares the staged
LICENSE, NOTICE, README.md, docs/THIRD_PARTY.md and deny.toml with the repository
files, checks the pinned Cargo.lock digest and the ordered crate list (one
`name@version` per lockfile entry, 572 at this revision), and checks the PDFium pin:
tag `chromium/8165`, DLL name and SHA-256, the `pdfium-licenses\` folder and the digest
of its sorted `name:hash` inventory (19 files). A read-only audit of the frozen payload
B (`target/integration/T0570-b26b42d-B`, recorded in `docs/evidence/T-0569/review.md`)
matched its 30 staged hashes, five repository notices, the 572 crate entries, the
pinned DLL and all 19 license files; `cargo deny --offline check licenses` exited 0
with only an unused-allowance warning. No GitHub write or live release proof was
involved.
T-0569 was independently accepted on clean commit `b26b42d` (evidence commit
`4ea8de5`): authenticated preflight, two fresh preparations with identical
manifest `cf2e0ed4...`, frozen `NotSigned` candidate `c90211b3...`, and 123
PASS release tests; `docs/evidence/T-0570/review.md` records its host test.
Publication remains blocked by missing `docs/releases/0.1.16.md`, deferred
PLAT-002 (`cargo xtask goal-verify --all` fails), absent 24-hour fuzz/CI
qualification and absent explicit approval.
