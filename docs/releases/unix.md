# Publishing the Linux and macOS files

`scripts/publish.ps1` handles only the Windows installer. This page is the procedure for a
release that has only Linux and macOS files ([ADR 0021](../decisions/0021-macos-and-linux-releases.md)).
The rules in [publication.md](publication.md) also apply here: publish nothing without the
owner's approval, never change a published file, and never move a published tag.

## Files

A release has exactly these six files, all built from one commit with `scripts/package-unix.sh`:

```text
pdfxi_<version>_amd64.deb
pdfxi_<version>_amd64.deb.sha256
PDFXI-<version>-macos-x86_64.dmg
PDFXI-<version>-macos-x86_64.dmg.sha256
PDFXI-<version>-macos-arm64.dmg
PDFXI-<version>-macos-arm64.dmg.sha256
```

## Before publishing

1. Every file was built from the same commit, and that commit is on `origin/main`. If a
   later commit changes anything that goes into a package, build and test all of them again.
2. The automated tests passed on Linux Mint and in the macOS VM from that commit.
3. The Linux and the Intel macOS file were installed and used with mouse and keyboard. On
   macOS this includes the first start of a downloaded (quarantined) copy with **Open
   Anyway**, the Command key, printing and the file picker.
4. The release notes say what was not tested and that no file has a trusted signature.
5. `cargo xtask verify` and, on a clean tree, `cargo xtask goal-verify --all` exit 0.
6. The Reviewer accepted the evidence, and the owner approved the exact commit, the three
   SHA-256 values and the signing status. Record the approval on the card.

## Publish

Put the six files in an empty folder. `$sha` is the commit they were built from.

```powershell
$v = "0.1.17"; $sha = "<40-hex commit>"; $dir = "artifacts/temp/release"
git merge-base --is-ancestor $sha origin/main   # exit code must be 0
git tag -a "v$v" -m "PDFXI $v" $sha
git push origin "v$v"
gh release create "v$v" --draft --verify-tag --latest=false `
  --title "PDFXI $v for macOS and Linux" --notes-file "docs/releases/$v.md"
Get-ChildItem $dir -File | ForEach-Object { gh release upload "v$v" $_.FullName }
gh release view "v$v" --json isDraft,assets
```

The draft must list exactly six files, and each `digest` must equal the local SHA-256. Then:

```powershell
gh release edit "v$v" --draft=false --latest=false
```

`--latest=false` keeps the newest Windows release as the main download.

If a command fails, look at the draft on GitHub before running it again. A draft can be
corrected. A published release cannot: a fault gets a new version.

## After publishing

Download all six files again without signing in, compare them with the approved SHA-256
values, check that the newest Windows release is still marked Latest, and record the
address, the tag commit and the results on the card.
