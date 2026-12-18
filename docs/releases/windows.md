# Prepare a Windows x64 installer

Run these commands in Windows PowerShell 5.1 at the PDFXI repository root.
Use a clean `main` checkout with the expected HTTPS origin, Git, Windows GNU
Rust, MinGW, Inno Setup 6 and at least 50 GiB free. See [setup](../../SETUP.md)
for the toolchain and `scripts/fetch-pdfium.ps1` for the pinned PDFium build.
Use `ISCC_PATH` if the Inno compiler is not in a standard location.

```powershell
powershell -NoProfile -File scripts/release.ps1
```

This checks the working tree, tools, PDFium, local and remote tags, and
GitHub releases. It does not build, tag or publish. Install and authenticate
GitHub CLI with access to this repository to check drafts. Without `gh.exe`,
only public releases are visible. A local build is still possible, but the
version is provisional. An API failure is not an empty release list.

After checking the displayed commit, pin that full SHA for the build:

```powershell
$sha = git rev-parse HEAD
powershell -NoProfile -File scripts/release.ps1 -Prepare -Commit $sha -OutputDir "target/integration/setup-$sha"
```

Use a new path for each run. The builder refuses existing directories and
requires Inno Setup. It builds with Cargo.lock, stages the viewer, CLI,
PDFium, help and notices, then creates only the setup EXE, its `.sha256`
file and `manifest.json` alongside private staging files. No portable archive
is created. Never upload the staging directory. Preserve the final commit
and SHA-256 from `PREPARED` with the installer test results.

`PDFXI_SIGN_THUMBPRINT` requests signing from the current user's certificate
store; signing or verification failure stops preparation. Without it, expect
`NotSigned`. A locally trusted self-signed build is not publicly trusted.
Windows may warn. Never disable Windows protection to run a build.

Compare `manifest.json` hashes between two unsigned runs. The installer
itself can differ because Inno embeds build times. Signed binaries may
also contain per-run timestamps. Test and distribute the same exact EXE.
The uninstaller uses its installation log and only removes an empty program
folder; additional documents should survive. Check this on disposable Windows
before publication. Preparation alone is not release approval.

## Promote a qualified draft

This is separate from building. Never use it to create a tag or upload an
untested build. It requires an authenticated GitHub CLI, a matching annotated
tag on local and remote `main`, reviewed `docs/releases/<version>.md`, and an
existing private draft with exactly the three named assets. Do not run it
without explicit approval for that commit, digest and signing status.

```powershell
powershell -NoProfile -File scripts/release.ps1 -Publish -Commit $sha -OutputDir $candidate -Qualification $reviewedRecord -ApprovedSha256 $approvedDigest
```

`$candidate` is the preserved preparation directory. `$approvedDigest` is
the lowercase 64-character SHA-256 of the approved setup file. The reviewed
JSON record must bind `commit` and `installer` to those exact inputs and
record integer `skips` (zero), `fuzzHours` (at least 24), `review` (ACCEPT)
and `windows`, `fuzz`, `ci`, `legal`, `reproducible` (each PASS). It is a
summary, not independent proof. Check original evidence before authorizing.
Do not supply this record while a release requirement is unresolved.

The command reruns full verification and checks the draft's notes, hashes
and downloaded bytes before promoting that draft. On a timeout, inspect
GitHub first. Never retry a published version or change a published tag.

Each release read must return one JSON object. Draft and prerelease flags
must be booleans, the release ID a positive integer, and assets an array
with the exact names and `sha256:` digests (64 lowercase hexadecimal digits).
Missing or mistyped fields cannot stand in for these values. A failed
readback after promotion does not undo publication. Inspect the release
before taking any further action.

The CLI contract was checked against GitHub CLI 2.108.0 for Windows.
`gh release view --json` must expose `databaseId` (numeric, not the opaque
`id`), `tagName`, `isDraft`, `isPrerelease`, `body`, `assets` and `url`.
Only assets in the `uploaded` state with a non-null digest qualify. If a
client omits these fields, stop rather than assuming an upload succeeded.
The script reads the CLI's UTF-8 JSON even on older Windows console encodings.

Before publication or promotion, both commands re-verify the repository
notices, lockfile crate inventory, PDFium pin, license files and a
versioned `docs/releases/<version>.md` whose heading matches the version.
A missing or inconsistent material stops the command without downloading
or writing anything.
