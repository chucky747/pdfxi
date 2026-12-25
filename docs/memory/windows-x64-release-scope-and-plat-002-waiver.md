---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"windows-x64-release-scope-and-plat-002-waiver","title":"Windows x64 main; ADR 0021 adds macOS/Linux","tags":["owner-decision","release","platforms","plat-002","signing","archive","adr-0020","adr-0021","linux","macos"],"kind":"decision","updated":"2026-12-25","verified":"2026-12-25","sources":["docs/decisions/0020-windows-x64-release-scope-and-plat-002-waiver.md","docs/features.toml","docs/PLATFORMS.md","xtask/src/main.rs","scripts/publish.ps1","docs/releases/0.1.16.md","docs/decisions/0021-macos-and-linux-releases.md","scripts/package-unix.sh"],"origin":"user-instruction","review":{"basis":"user-instruction","reference":"Owner request 2026-12-23: \"make a mac release. Use the macos vm already on MOM PC\" and \"do a linux release as well\"","reviewedAt":"2026-12-23"},"claims":[{"id":"windows-x64-only-release-target","type":"decision","status":"superseded","evidence":["docs/decisions/0020-windows-x64-release-scope-and-plat-002-waiver.md"],"review":{"basis":"user-instruction","reference":"Owner direction 2026-12-19 option 2","reviewedAt":"2026-12-19"},"supersededBy":"linux-and-macos-packages-are-released"},{"id":"mom-pc-vm-only-external-test-host","type":"decision","status":"active","evidence":["docs/decisions/0020-windows-x64-release-scope-and-plat-002-waiver.md","docs/PLATFORMS.md"],"review":{"basis":"user-instruction","reference":"Owner direction 2026-12-19 MOM PC VM boundary","reviewedAt":"2026-12-19"}},{"id":"plat-002-owner-waiver-through-existing-adr","type":"decision","status":"active","evidence":["docs/decisions/0020-windows-x64-release-scope-and-plat-002-waiver.md","docs/features.toml","xtask/src/main.rs"],"review":{"basis":"user-instruction","reference":"Owner direction 2026-12-19 option 2","reviewedAt":"2026-12-19"}},{"id":"release-published-notsigned-with-disclosure","type":"decision","status":"active","evidence":["docs/decisions/0020-windows-x64-release-scope-and-plat-002-waiver.md","docs/releases/0.1.16.md","scripts/publish.ps1"],"review":{"basis":"user-instruction","reference":"Owner direction 2026-12-19 signing scope","reviewedAt":"2026-12-19"}},{"id":"installer-only-no-archive-release","type":"decision","status":"active","evidence":["docs/decisions/0020-windows-x64-release-scope-and-plat-002-waiver.md","scripts/publish.ps1"],"review":{"basis":"user-instruction","reference":"Owner direction 2026-12-19 AC-10/no-archive scope","reviewedAt":"2026-12-19"}},{"id":"linux-and-macos-packages-are-released","type":"decision","status":"active","evidence":["docs/decisions/0021-macos-and-linux-releases.md","scripts/package-unix.sh"],"review":{"basis":"user-instruction","reference":"Owner request 2026-12-23: \"make a mac release. Use the macos vm already on MOM PC\" and \"do a linux release as well\"","reviewedAt":"2026-12-23"}},{"id":"macos-is-tested-only-in-the-mom-pc-vm","type":"decision","status":"active","evidence":["docs/decisions/0021-macos-and-linux-releases.md"],"review":{"basis":"user-instruction","reference":"Owner 2026-12-23: \"remove github mac job. use local testing as instructed on mom pc\"","reviewedAt":"2026-12-23"}}]}
---

On 2026-12-19 the owner selected option 2 for the PDFXI 0.1.16 release:
explicitly change/waive the AC-04 `PLAT-002` requirement and the publication
guard's matching check, and settle the signing and AC-10/no-archive scope. The
owner bounded the test resources: "We have the VM to test on MOM pc and that;s
it. Build requirements around that." The decision is recorded in
`docs/decisions/0020-windows-x64-release-scope-and-plat-002-waiver.md`.

- **Windows x64 only (0.1.16; changed on 2026-12-23, see below).** Windows x86_64
  GNU was the only supported build and release target. External test resources are the Windows 11 x64 host and the
  MOM PC VM; requirements must not demand additional hosts, hosted CI, Windows
  Sandbox or a clean non-administrator guest. Linux/macOS stay developer
  source-check probes with no desktop build or user support claimed.
- **ADR-backed P3 waiver.** `PLAT-002` stays `deferred` (P3), never relabelled
  `verified` or `replaced`. `cargo xtask goal-verify --all` and milestone gates
  accept a `deferred` P3 row only when its notes cite an existing ADR under
  `docs/decisions/`; P0/P1/P2 and unwaived deferred rows still fail. The `xtask`
  unit test `deferred_parity_requires_a_p3_row_citing_an_existing_adr` covers
  the valid, missing, nonexistent-ADR and wrong-priority/status cases.
- **Signing.** The 0.1.16 and 0.1.18 Windows releases are published `NotSigned` because no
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

On 2026-12-23 the owner asked for macOS and Linux releases (ADR 0021):

- `scripts/package-unix.sh` builds a `.deb` on Linux Mint and `.dmg` files in the macOS
  VM on MOM PC, with the same pinned PDFium release. macOS is not tested on GitHub.
- That VM is an Intel machine, so the Apple Silicon file cannot be started there.
- The pinned PDFium library needs macOS 13, whatever the Rust deployment target says;
  read the minimum version from the library itself.
- Text recognition in the viewer, reading aloud and the virtual printer stay
  Windows-only. The Windows signing, installer-only and publication rules are unchanged.

Windows 0.1.18 was published `NotSigned` on 2026-12-25 under this procedure after independent Reviewer ACCEPT and explicit owner approval; the tag stays on `9196a00`. Windows 0.1.16 and the macOS and Linux 0.1.17 downloads remain published as before.
