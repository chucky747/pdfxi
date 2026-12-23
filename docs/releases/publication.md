# Publication safeguards, recovery and rollback

This is the release manager's runbook for publishing PDFXI. Packaging is
separate from publication: a prepared installer is provisional until every
qualification gate passes and the owner explicitly approves the exact commit,
installer SHA-256 and signing status. Never publish automatically from `main`,
create a release implied by a tag push, overwrite a published asset, or move a
published tag.

## Approved distribution scope

PDFXI 0.1.18 is a **Windows x64** release. By owner decision 2026-12-19
([ADR 0020](../decisions/0020-windows-x64-release-scope-and-plat-002-waiver.md)),
Windows x86_64 GNU is the target of this procedure ([Linux and macOS](unix.md) have
their own) and external test resources are
limited to the Windows 11 x64 host and the MOM PC VM. The GitHub release
contains exactly three named assets from the frozen preparation directory:

```text
pdfxi-setup-0.1.18-windows-x86_64.exe
pdfxi-setup-0.1.18-windows-x86_64.exe.sha256
manifest.json
```

No portable archive (`*.zip`) and no other operating-system asset is produced,
staged or uploaded by the approved release process. The installer is per user
(`PrivilegesRequired=lowest`, HKCU uninstall entry). **The 0.1.18 release is
published `NotSigned`**: no publicly trusted code-signing certificate is
available, and a locally self-signed development certificate is not public
trust. Release notes and the approval record state `NotSigned` and disclose the
expected Windows SmartScreen warning. If `PDFXI_SIGN_THUMBPRINT` is supplied,
the guard instead requires a `Valid` signature with that exact thumbprint.

## Credentials and least privilege

- Authenticate the GitHub CLI in the current user's keyring (`gh auth login`);
  `scripts/publish.ps1` never reads, prints or passes a token. Do not put a
  token in a URL, argument, script log or chat.
- The authenticated account needs repository content write (`push`) for the
  target repository. Publisher administration or organization admin is not
  required; the script checks only `.permissions.push`.
- Make the GitHub CLI directory available on the shell PATH before running
  release scripts (`gh --version` should resolve). Use `gh auth status` to
  inspect the account without printing the token.
- CI and local scripts must not log environment secrets. Release logs contain
  command outputs, hashes and counts only.

## Prerequisites

Run from the repository root in Windows PowerShell 5.1. Confirm:

1. Clean `main` at the intended commit, origin
   `https://github.com/chucky747/pdfxi(.git)`, and the approved commit
   already pushed to `origin/main` (push only where authorized). The
   publication guard refuses if remote `main` differs from the approved commit.
2. Windows GNU Rust/Cargo stable, MinGW, Inno Setup 6 (`ISCC.exe` or
   `ISCC_PATH`), pinned PDFium `chromium/8165` and at least 50 GiB free.
3. `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/package.ps1 -ReleaseCheck`.
4. `docs/releases/<version>.md` exists with first line exactly
   `# PDFXI <version> release notes` and a non-empty body. The version matches
   `Cargo.toml`'s `[workspace.package] version`.
5. `LICENSE`, `NOTICE`, `README.md`, `docs/THIRD_PARTY.md`, `deny.toml`,
   `Cargo.lock` and the `pdfium-licenses\` inventory are current. The release
   material check pins the lock digest, every locked crate, the PDFium DLL and
   the sorted license inventory; a mismatch fails closed.
6. `gh --version` works and `gh auth status` shows the intended account.

## Preparation and freezing the candidate

Run the read-only preflight first:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/release.ps1
```

Require `dirty=False`, `GitHub=authenticated`, `collision=False` and the
expected commit. The preflight creates nothing. Then build two fresh
installer-only preparations from that exact commit:

```powershell
$sha = git rev-parse HEAD
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/release.ps1 -Prepare -Commit $sha -OutputDir "target/integration/release-$sha-A"
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/release.ps1 -Prepare -Commit $sha -OutputDir "target/integration/release-$sha-B"
```

Both runs must verify 30 payload hashes, emit `PREPARED`, and produce the same
`manifest.json` SHA-256. Inno wrapper EXEs may differ in timestamp/metadata; do
not substitute one for the other. Keep the B EXE, sidecar and sanitized
manifest, record their SHA-256 values, and check the signature status. The
directory must contain only `staging/`, the setup EXE, its sidecar and
`manifest.json`; any `*.zip` or unexpected root file is rejected. Never upload
the private `staging/` directory.

## Qualification before tagging or publication

Before any tag or draft is created, the final clean commit must have:

- `cargo xtask verify` exit 0 (formatting, clippy with warnings denied,
  workspace/UI/PDFium tests, documentation and feature verification).
- `cargo xtask goal-verify --all` exit 0 on the clean worktree. AC-04 accepts a
  `deferred` P3 row only when its notes cite an existing ADR in
  `docs/decisions/` recording an owner waiver. Owner decision 2026-12-19
  ([ADR 0020](../decisions/0020-windows-x64-release-scope-and-plat-002-waiver.md))
  waives the unsupported macOS/Linux desktop-build requirement (`PLAT-002`,
  which stays `deferred`) around the Windows x64 target and MOM PC VM test
  boundary. Do not relabel a row, weaken another gate or bypass an ADR-backed
  check.
- Fuzz evidence from the deterministic fuzz smoke suite and a bounded libFuzzer
  smoke run of the relevant parsers/filters/forms/crypto (under one hour total),
  plus required CI runs on the final commit, recorded with commands, durations,
  counts and logs. The owner removed the former 24-hour campaign requirement on
  2026-12-19; no test run may exceed one hour. A qualification JSON field is a
  summary, not proof: inspect the original logs before approving.
- Legal/license inventory check and accepted Windows installer qualification
  on the exact frozen EXE (`docs/evidence/T-0570/review.md` for the
  host runbook), including independent Reviewer acceptance. Qualification runs
  on the Windows 11 x64 host; the MOM PC VM is the only external test host and
  no additional host or clean non-administrator guest is required.
- A reviewed qualification JSON record binding the exact inputs:

```json
{
  "commit": "<40-hex commit>",
  "installer": "<64-hex setup EXE SHA-256>",
  "manifestSha256": "<64-hex manifest SHA-256>",
  "signing": "NotSigned",
  "windows": "PASS",
  "fuzz": "PASS",
  "ci": "PASS",
  "legal": "PASS",
  "reproducible": "PASS",
  "skips": 0,
  "review": "ACCEPT"
}
```

`scripts/publish.ps1` requires `manifestSha256` and `signing` in addition to
the commit, installer, verification, fuzz, CI, legal, reproducibility and
review fields, and verifies `signing` equals the installer's actual Authenticode
status (`NotSigned` for 0.1.18 without a trusted certificate). Missing, mistyped
or skipped fuzz records are rejected before any GitHub write. The published
notes, license inventory and reproducibility result must match the frozen
candidate; a failed check stops publication rather than being relabelled.

Only after those gates pass **and** the approved commit is already on
`origin/main`, create the annotated version tag on that commit and push the
exact tag to `origin` (never force-push or move a tag). Verify the remote
branch first:

```powershell
git ls-remote origin refs/heads/main
# Must print the approved commit followed by refs/heads/main.
git tag -a v0.1.18 -m "PDFXI 0.1.18" <approved-commit>
git push origin v0.1.18
```

Record the local and peeled remote tag SHA; they must equal both the approved
commit and `origin/main`. Do not create a tag to unblock a script; the
publication guard requires matching remote `main`, local tag and peeled remote
tag values.

## Dry-run, draft preparation and explicit publication

`scripts/publish.ps1` is the release guard for the final draft workflow. It
accepts one explicit mode and the frozen candidate inputs:

```powershell
$candidate = "target/integration/release-$sha-B"
$qualification = "path/to/reviewed-qualification.json"
$digest = (Get-Content -Raw "$candidate/pdfxi-setup-0.1.18-windows-x86_64.exe.sha256").Split(' ')[0]

# Read-only: verifies source, payload, notes, materials, tag, qualification, auth and draft; writes nothing.
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/publish.ps1 -Mode DryRun -Commit $sha -OutputDir $candidate -Qualification $qualification -ApprovedSha256 $digest

# Create a private draft or resume an incomplete one. Still not published.
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/publish.ps1 -Mode Draft -Commit $sha -OutputDir $candidate -Qualification $qualification -ApprovedSha256 $digest

# Promote the exact verified draft only after explicit owner approval.
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/publish.ps1 -Mode Publish -Commit $sha -OutputDir $candidate -Qualification $qualification -ApprovedSha256 $digest
```

`-Mode DryRun` makes no GitHub writes: no draft creation, asset upload,
download, PATCH, tag or file edit. It fails if the release is already public.
`-Mode Draft` creates at most one private draft (`gh release create --draft
--verify-tag`, no upload globs), uploads the three named assets individually
and reads back that all three are `uploaded` with exact `sha256:` digests. It
never promotes. `-Mode Publish` requires a pre-existing draft with exactly
those three uploaded assets, downloads all three to a temporary directory and
matches local hashes, rechecks the peeled tag, clean HEAD and draft identity,
then PATCHes only that draft ID to `draft=false` and verifies the public tag,
asset hashes and release URL.

Approval is explicit and target-specific: record the approved commit, installer
digest, manifest digest, signing status, qualification evidence and owner
approval before running `-Mode Publish`. A qualification summary without
original evidence is never approval.

## Draft recovery and rollback

- **Failed create or partial upload:** the script never retries a write
  automatically. It reports `Draft creation status unknown` or
  `Draft upload status unknown for <name>; inspect before retrying`. Inspect
  the private draft on GitHub first. Rerunning `-Mode Draft` is idempotent:
  assets already `uploaded` with the expected digest are skipped, missing or
  mismatched known assets are re-uploaded only while the release is still a
  draft (with `--clobber`), and any unknown asset or non-draft state fails
  closed. Rerun until `DRAFT VERIFIED`.
- **Unexpected asset, wrong notes or wrong tag:** stop. Never upload a glob or
  extra file and never patch metadata to hide a mismatch. If a draft is wrong
  and unpublished, delete only that private draft and the unpublished tag with
  explicit cleanup approval, then recreate from the frozen candidate; record
  the reason and hashes. Do not move a tag that has been used as evidence.
- **Lost/uncertain PATCH response (`Publication status unknown`):** inspect
  GitHub before any retry. If the release is still a draft, rerun
  `-Mode Publish` with the same approval after checking source/tag/digests. If
  it is already public, do not retry, overwrite or delete it; inspect the
  public release URL and assets instead. Duplicate publication is refused by
  design.
- **Defect discovered after publication:** never overwrite assets, delete or
  move the published tag, or reuse the version. Record the defect and publish
  a new patch version through the full process. Users recover by uninstalling
  the affected build and installing the prior or fixed release after
  verifying its published SHA-256; viewer settings in `%APPDATA%\PDFXI` and
  user documents are left in place by uninstall. Add an advisory note to the
  affected release page if the owner approves it.
- **Local rollback:** restore the previous verified installer from its release
  URL/digest; uninstall the current per-user build first if replacing it, or
  install a new patch. The uninstaller preserves user documents and settings;
  do not manually delete `%APPDATA%\PDFXI` unless the owner asks to reset
  settings.

## Final verification after publication

Use the release URL and public (not authenticated-only) download:

1. Confirm the release is public, not draft, not prerelease, and its tag peels
   to the approved commit.
2. Compare the three asset digests with the frozen candidate and download all
   three again; the sidecar must name the installer, the manifest must match
   its staging copy, and no extra asset or archive may be present.
3. Run the downloaded setup EXE on this authorized Windows 11 x64 host (owner
   test boundary: Windows x64 host and MOM PC VM only; no additional clean
   host/guest required), complete the shortcut launch, PDF
   open/edit/Save As/reopen and uninstall checks, and make the release page
   screenshots/evidence auditable.
4. Record release URL, tag SHA, asset digests, commands, exit codes and logs on
   the release card and close only after independent Reviewer acceptance.

## Current gates for 0.1.16

Owner decision 2026-12-19 ([ADR 0020](../decisions/0020-windows-x64-release-scope-and-plat-002-waiver.md))
resolved the former policy gates: AC-04/`PLAT-002` is waived as a release gate
while remaining honestly `deferred` (P3) with ADR-backed note, the release is
published `NotSigned` with disclosure, and the approved distribution is
installer-only with no archive produced, staged or uploaded. `docs/releases/0.1.16.md`
exists and state any remaining final-candidate qualification, exact
commit/installer/manifest/signing binding or unresolved dependency in
`orchestration/blockers/T-0572.md`. Record any unresolved gate there and never
clear, weaken or rename it to make publication pass.
