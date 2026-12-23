# macOS and Linux releases, and the test failures on GitHub

Cards: TASK-146 (`my021oq1-mp-jy2xbf`, macOS), TASK-147 (`my023x3v-ms-hhsb7z`, Linux),
TASK-148 (`my03gxdg-n6-vayizw`, GitHub failures). Decision:
[ADR 0021](../../decisions/0021-macos-and-linux-releases.md).

## What changed in the app

- Print on macOS and Linux sends the chosen pages to the default printer with `lp`. The
  document goes through a pipe, so no copy stays on the disk.
- Text recognition says that it works only on Windows, instead of failing to start
  PowerShell.
- The Command key works for shortcuts on macOS. Linux has its window buttons on the right.
- The command-line tool finds PDFium when it is started through a link, and Help finds
  the user guide inside the macOS app.

## Linux (Mint 22.2, x86_64)

The machine was a temporary virtual machine started from the Mint 22.2 installer image,
whose SHA-256
(`759c9b5a2ad26eb9844b24f7da1696c705ff5fe07924a749f385f435176c2306`) was checked first. The package was installed with `apt`, then used on the
real Mint desktop with mouse and keyboard events. An agent did this, not a person.

| Check | Result |
|---|---|
| `apt install ./pdfxi_0.1.17_amd64.deb`, missing libraries | installed, 0 missing |
| `pdfxi --version`, `info`, `create text`, `text` | correct output |
| Open a two-page PDF | both pages drawn |
| Print with "Pages: 2" to a PDF printer | one page, lines 50 to 90: page 2 only |
| Add a bookmark, save, close, open again | the bookmark is there |
| Open file picker, open the user guide | both open |
| Start the menu entry with a PDF (`gtk-launch pdfxi`) | PDFXI starts with that file; the entry is in Office |
| Close the window | process ends, log says "App stopped", no crash notice next time |

[linux/viewer.png](linux/viewer.png) shows the document after saving, Help, the user guide
and the reopened file. The saved bookmark was also found in the file itself. [linux/tests.log](linux/tests.log) has the test results on Mint.
A 3D export test that had been limited to Windows was turned on afterwards; it also passes on Mint.

## macOS (package not built yet)

A trial build of commit `e281eaf` in the macOS 14.8.9 VM on MOM PC compiled for both
`x86_64-apple-darwin` and `aarch64-apple-darwin` (exit 0 each). The package test is added
here when it is done.

The pinned PDFium libraries set the oldest macOS version. Read from the library files:

| Archive | Value |
|---|---|
| `pdfium-mac-x64.tgz` | LC_BUILD_VERSION minos 13.0 |
| `pdfium-mac-arm64.tgz` | LC_BUILD_VERSION minos 13.0 |

**Final file:** `pdfxi_0.1.17_amd64.deb`, 14,386,474 bytes, SHA-256
`38e10b2adf7ade3e55d86345480e18dd9f9e18cf50b658e10e8a2cf52b740020`, built from public commit
`3f775ac` (the fixes for BUG-224, BUG-225 and BUG-226). It was installed with `apt`, has 0 missing
libraries, and reports `pdfxi 0.1.17`. All automated tests on it: `cargo test --workspace` and the
viewer suite, **5,945 passed, 0 failed, 15 ignored**. With this file:
Redact removed exactly line 3 of a sample, and exactly lines 5 to 7 in a second run, checked by
comparing the extracted text before and after (BUG-225); Ctrl+S saved 10 of 10 times under heavy
load, against 0 of 10 before the fix (BUG-226); the Find button's field received the typed word and
highlighted it (BUG-224); Print sent all pages, and "Pages: 2" sent only page 2 (one page, starting
at line 50); Convert made `note.pdf` from Markdown; Combine made a 3-page file; Protect saved
`sample-protected.pdf`, AES-256, which opens with its password and not without it; a certificate
signature was checked by `pdfsig`; Split each page, extract, star, shared folder and the menu entry
worked. A print with copies 3 and landscape arrived as one portrait file: the CUPS-PDF printer does
not carry those two settings into its output, and only the unit test proves the command gets them.
The earlier `fa7606f` package below is superseded.

Not tested: a real paper printer, Wayland, other Linux systems, and dropping a file
onto the window (drag and drop).

## GitHub failures

Run 51325866403 failed on 12 viewer tests that need a generated certificate file, and on
tests with Windows paths. `ci.yml` now generates the file, and fetches PDFium on Linux.
Tests of Windows-only behaviour run only on Windows.
The next run (51337792856, commit `fa7606f`) passed every test on all three systems, but its
last step failed: generating the certificates changes tracked files, and the milestone check
needs an unchanged checkout. The job now puts the
committed `.pem` files back after generating; the tests need only the `.pfx` files. The GitHub Mac job was removed by
owner decision; macOS is tested in the VM on MOM PC.

## Full check

[verify.log](verify.log): `cargo xtask verify` on Windows.
