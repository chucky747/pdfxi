---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"windows-x64-release-scope-and-plat-002-waiver","title":"Windows x64 is the only release target; PLAT-002 waived under ADR 0020 with MOM PC VM test boundary, NotSigned and no-archive scope","tags":["owner-decision","release","platforms","plat-002","signing","archive","adr-0020"],"kind":"decision","updated":"2026-12-20","verified":"2026-12-20","sources":["docs/decisions/0020-windows-x64-release-scope-and-plat-002-waiver.md","docs/GOAL.md","docs/features.toml","docs/PLATFORMS.md","xtask/src/main.rs","scripts/publish.ps1","docs/releases/publication.md","docs/releases/0.1.16.md"],"origin":"user-instruction","review":{"basis":"user-instruction","reference":"Owner direction 2026-12-19: selected option 2 to explicitly change/waive the AC-04 PLAT-002 requirement (and the guard's matching check) and decide the signing and AC-10/no-archive scope; \"We have the VM to test on MOM pc and that;s it. Build requirements around that.\"; revalidated 2026-12-20 after publication runbook correction","reviewedAt":"2026-12-19"},"claims":[{"id":"windows-x64-only-release-target","type":"decision","status":"active","evidence":["docs/decisions/0020-windows-x64-release-scope-and-plat-002-waiver.md","docs/GOAL.md"],"review":{"basis":"user-instruction","reference":"Owner direction 2026-12-19 option 2","reviewedAt":"2026-12-19"}},{"id":"mom-pc-vm-only-external-test-host","type":"decision","status":"active","evidence":["docs/decisions/0020-windows-x64-release-scope-and-plat-002-waiver.md","docs/PLATFORMS.md"],"review":{"basis":"user-instruction","reference":"Owner direction 2026-12-19 MOM PC VM boundary","reviewedAt":"2026-12-19"}},{"id":"plat-002-owner-waiver-through-existing-adr","type":"decision","status":"active","evidence":["docs/decisions/0020-windows-x64-release-scope-and-plat-002-waiver.md","docs/features.toml","xtask/src/main.rs"],"review":{"basis":"user-instruction","reference":"Owner direction 2026-12-19 option 2","reviewedAt":"2026-12-19"}},{"id":"release-published-notsigned-with-disclosure","type":"decision","status":"active","evidence":["docs/decisions/0020-windows-x64-release-scope-and-plat-002-waiver.md","docs/releases/0.1.16.md","scripts/publish.ps1"],"review":{"basis":"user-instruction","reference":"Owner direction 2026-12-19 signing scope","reviewedAt":"2026-12-19"}},{"id":"installer-only-no-archive-release","type":"decision","status":"active","evidence":["docs/decisions/0020-windows-x64-release-scope-and-plat-002-waiver.md","docs/GOAL.md","scripts/publish.ps1"],"review":{"basis":"user-instruction","reference":"Owner direction 2026-12-19 AC-10/no-archive scope","reviewedAt":"2026-12-19"}}]}
---

On 2026-12-19 the owner selected option 2 for the PDFXI 0.1.16 release:
explicitly change/waive the AC-04 `PLAT-002` requirement and the publication
guard's matching check, and settle the signing and AC-10/no-archive scope. The
owner bounded the test resources: "We have the VM to test on MOM pc and that;s
it. Build requirements around that." The decision is recorded in
`docs/decisions/0020-windows-x64-release-scope-and-plat-002-waiver.md`.

- **Windows x64 only.** Windows x86_64 GNU is the only supported build and
  release target. External test resources are the Windows 11 x64 host and the
  MOM PC VM; requirements must not demand additional hosts, hosted CI, Windows
  Sandbox or a clean non-administrator guest. Linux/macOS stay developer
  source-check probes with no desktop build or user support claimed.
- **ADR-backed P3 waiver.** `PLAT-002` stays `deferred` (P3), never relabelled
  `verified` or `replaced`. `cargo xtask goal-verify --all` and milestone gates
  accept a `deferred` P3 row only when its notes cite an existing ADR under
  `docs/decisions/`; P0/P1/P2 and unwaived deferred rows still fail. The `xtask`
  unit test `deferred_parity_requires_a_p3_row_citing_an_existing_adr` covers
  the valid, missing, nonexistent-ADR and wrong-priority/status cases.
- **Signing.** The 0.1.16 release is published `NotSigned` because no
  public-trust code-signing certificate is available; a locally self-signed
  certificate is not public trust. Release notes disclose `NotSigned` and the
  expected Windows SmartScreen warning. `scripts/publish.ps1` requires the
  qualification `signing` field to equal the installer's actual Authenticode
  status, plus the existing `NotSigned`/matching-thumbprint check.
- **No archive.** Approved distribution is installer-only: the setup EXE, its
  `.sha256` sidecar and sanitized `manifest.json`. No portable archive or ZIP
  is produced, staged or uploaded; AC-10 now states that scope. The developer
  local zip from `scripts/package.ps1` is never a release asset.

This waiver settles only the unsupported macOS/Linux release requirement and
the signing/archive scope. Exact clean-commit binding, local CI, bounded fuzz
smoke, Windows installer qualification, explicit owner approval, Reviewer
acceptance, immutable tag and guarded publication still apply.

Revalidated on 2026-12-20 against the post-publication runbook correction; ADR 0020 scope unchanged.
