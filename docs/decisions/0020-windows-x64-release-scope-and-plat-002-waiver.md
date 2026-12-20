# ADR 0020 — Windows x64 release scope, MOM PC VM test boundary, signing and no-archive scope

- Status: accepted
- Date: 2026-12-19
- Task: T-0572 (card `mxs56uk4-8-ghhwh9`), epic T-0568
  (`mxs56jto-0-5f0nzy`)
- Supersedes: none

## Context

PDFXI 0.1.16 is the first release intended for GitHub publication. Its
supported build and release target is Windows x86_64 GNU (`pdfxi-setup-0.1.16-windows-x86_64.exe`),
produced by the per-user Inno Setup installer. The owner approved publication
of the 0.1.16 Windows x64 installer-only target on 2026-12-19.

Three open policy questions blocked the release guard (`scripts/publish.ps1`
and its `cargo xtask goal-verify --all` check):

1. `PLAT-002` ("macOS and Linux desktop builds", P3) is `deferred` in
   `docs/features.toml`. Linux and macOS have only developer source-check
   probes on the MOM PC host/VM (`docs/evidence/T-0555/macos-vm.md`): no GTK/X11
   desktop build, no PDFium runtime or desktop viewer on macOS, no installer or
   signing check. `goal-verify --all` therefore exited 1 on `PLAT-002` and
   publication was refused.
2. No publicly trusted code-signing certificate is available. The prepared
   installer is `NotSigned`; a locally self-signed development certificate is
   not public trust.
3. `AC-10` historically named a portable archive and installer, while the
   owner's current distribution scope is installer-only with no archive export
   or upload.

On 2026-12-19 the owner selected option 2: explicitly change/waive the AC-04
`PLAT-002` requirement (and the guard's matching check), and decide the signing
and AC-10/no-archive scope. The owner bounded the test resources with:

> "We have the VM to test on MOM pc and that;s it. Build requirements around
> that."

## Decision

1. **Only Windows x64 is a supported release target.** External test-host and
   qualification capacity is limited to the Windows 11 x64 development host and
   the MOM PC VM. Release requirements must not demand additional hosts, hosted
   CI, Windows Sandbox, or a clean non-administrator guest. Linux and macOS
   remain developer source-check probes only; no macOS or Linux desktop build,
   installer or user support is claimed.
2. **AC-04 / `PLAT-002` owner waiver.** `PLAT-002` stays `deferred` (P3) and is
   explicitly waived as a 0.1.16 release gate; it is not relabelled `verified`
   or `replaced`. `cargo xtask goal-verify --all` (and milestone gates) accept a
   `deferred` P3 row only when its row notes cite an existing ADR in
   `docs/decisions/` that records the owner waiver. `PLAT-002` cites this ADR.
   P0/P1/P2 deferred rows and every other AC-04 requirement remain enforced;
   any later deferred row needs its own ADR before the gate accepts it.
3. **Signing disclosure.** The 0.1.16 installer is published as `NotSigned`
   because no public-trust code-signing certificate is available. No locally
   self-signed certificate is presented as public trust. Release notes,
   publication documentation and the approval record state the actual signing
   status and the expected Windows SmartScreen warning. `scripts/publish.ps1`
   continues to require `NotSigned` when `PDFXI_SIGN_THUMBPRINT` is unset, or a
   `Valid` signature with the matching thumbprint when it is set, and the
   qualification record must bind the same signing status.
4. **AC-10 installer-only scope.** The approved 0.1.16 distribution is
   installer-only: the setup EXE, its `.sha256` sidecar and the sanitized
   `manifest.json`. No portable archive or ZIP is produced, staged or uploaded
   by the release process. The developer `scripts/package.ps1` local zip is a
   development artifact, never a release asset.

## Consequences

- `cargo xtask goal-verify --all` can pass on the final clean Windows x64
  commit while `PLAT-002` remains honestly `deferred`; `docs/GOAL.md`,
  `docs/FEATURES.md`, `docs/PLATFORMS.md` and `docs/releases/*.md` record the
  same scope.
- Windows installer qualification, bounded fuzz smoke, local CI, clean-commit
  binding, explicit owner approval, exact installer/manifest/signing
  qualification, immutable tag, guarded draft/publish and independent Reviewer
  acceptance still apply in full. This ADR waives only the unsupported
  macOS/Linux desktop-build release requirement and settles the signing and
  archive scope; it does not waive any other gate.
- Any future change to the supported platforms or public-trust signing requires
  a new owner decision and a fresh release commit/candidate.
