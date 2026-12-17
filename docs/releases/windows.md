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
