# Prepare a Windows x64 installer

Run these commands in Windows PowerShell 5.1 at the PDFXI repository root.
Use a clean `main` checkout with the expected HTTPS origin, Git, Windows GNU
Rust, MinGW, Inno Setup 6 and at least 50 GiB free. See [setup](../../SETUP.md)
for the toolchain and `scripts/fetch-pdfium.ps1` for the pinned PDFium build.
Use `ISCC_PATH` if the Inno compiler is not in a standard location.

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/release.ps1
```

This checks the working tree, tools, PDFium, local and remote tags, and
GitHub releases. It does not build, tag or publish. Install and authenticate
GitHub CLI with access to this repository to check drafts. Without `gh.exe`,
only public releases are visible. A local build is still possible, but the
version is provisional. An API failure is not an empty release list.

After checking the displayed commit, pin that full SHA for the build:

```powershell
$sha = git rev-parse HEAD
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/release.ps1 -Prepare -Commit $sha -OutputDir "target/integration/setup-$sha"
```

Use a new path for each run. The builder refuses existing directories and
requires Inno Setup. It builds with Cargo.lock, stages the viewer, CLI,
PDFium, help and notices, then creates only the setup EXE, its `.sha256`
file and `manifest.json` alongside private staging files. No portable archive
is created. Never upload the staging directory. Preserve the final commit
and SHA-256 from `PREPARED` with the installer test results.

`PDFXI_SIGN_THUMBPRINT` requests signing from the current user's certificate
store; signing or verification failure stops preparation. Without it, expect
`NotSigned`. **For 0.1.16 the published release is `NotSigned`**: no
publicly trusted certificate is available, and a locally trusted self-signed
build is not public trust. Windows SmartScreen may warn; the release notes
state the actual status. Never disable Windows protection to run a build.

Owner decision 2026-12-19
([ADR 0020](../decisions/0020-windows-x64-release-scope-and-plat-002-waiver.md)):
Windows x86_64 GNU is the only supported release target; external test
resources are the Windows 11 x64 host and the MOM PC VM. `PLAT-002`
(macOS/Linux desktop builds) stays `deferred` (P3) and is waived as a release
gate; `cargo xtask goal-verify --all` accepts it through the ADR citation.
Distribution is installer-only: no portable archive is produced, staged or
uploaded.

Compare `manifest.json` hashes between two unsigned runs. The installer
itself can differ because Inno embeds build times. Signed binaries may
also contain per-run timestamps. Test and distribute the same exact EXE.
The uninstaller uses its installation log and only removes an empty program
folder; additional documents should survive. Check this on disposable Windows
before publication. Preparation alone is not release approval.

## Publish a qualified release

Packaging and publication are separate. The only supported promotion guard is
`scripts/publish.ps1`, documented in
[Publication safeguards, recovery and rollback](publication.md). It defaults to
read-only `-Mode DryRun`, creates or resumes one private draft with exactly the
three named assets in `-Mode Draft`, and promotes an exact verified draft in
`-Mode Publish` only with explicit approval for the exact commit, installer
digest, manifest digest and signing status.

The legacy `scripts/release.ps1 -Publish` option is superseded and must not be
used for public release. It does not require the manifest-bound qualification
record, full clean-source verification, or the guarded three-asset draft
verification in `scripts/publish.ps1`. Use `scripts/publish.ps1 -Mode DryRun`
first, then `-Mode Draft`, then `-Mode Publish` only after every gate and
explicit approval. The approved commit must already be on `origin/main` before
the tag and publication checks can pass.

The GitHub CLI contract was checked against GitHub CLI 2.108.0 for Windows.
`gh release view --json` must expose `databaseId` (numeric, not the opaque
`id`), `tagName`, `isDraft`, `isPrerelease`, `body`, `assets` and `url`. Only
assets in the `uploaded` state with a non-null `sha256:` digest qualify. A
missing or mistyped field stops the command rather than assuming success.

Never upload an archive, move or force-push a published tag, or overwrite a
published release asset. Draft recovery, uncertain PATCH handling and rollback
with a new patch version are documented in
[Publication safeguards, recovery and rollback](publication.md).
