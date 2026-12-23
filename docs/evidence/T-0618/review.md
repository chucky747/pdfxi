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

**File from `3f775ac`, superseded by the fix for BUG-227:** `pdfxi_0.1.17_amd64.deb`, 14,386,474 bytes, SHA-256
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
signature was checked by `pdfsig`; Split each page made two one-page files, Extract made one page
starting at line 50, Delete left one page, and star, shared folder and the menu entry worked.
(Split, extract and shared folder were first listed here from the `fa7606f` run only; they were
repeated on this file afterwards.) A print with copies 3 and landscape reached the print system with
both settings (`ipptool` on the job: `copies = 3`, `orientation-requested = landscape`); the CUPS-PDF
printer does not show them in its output file. **Edit text failed on this file**: see BUG-227 in
[fixes.md](fixes.md).
The earlier `fa7606f` package below is superseded.

Not tested: a real paper printer, Wayland, other Linux systems, and dropping a file
onto the window (drag and drop).

## macOS (built and checked on Mom PC)

The macOS 14.8.9 Intel VM on Mom PC was used through SSH; the owner of the VM allowed this,
and nothing of the other project on that machine (`/Users/rp/rp-build`) was touched. An agent
did this, not a person.

| File | Size | SHA-256 |
|---|---|---|
| `PDFXI-0.1.17-macos-x86_64.dmg` | 17,455,357 | `87e67e315ae896735d76f23603c5fede8b48157da53c036d12a60b21afadde31` |
| `PDFXI-0.1.17-macos-arm64.dmg` | 15,788,054 | `a4bd705adea2df0af59f923562b54cefdf689a842c870c57ced3749de27bd28f` |

Both were built from commit `3f775ac` with `scripts/package-unix.sh`, one per target. On the
VM: `hdiutil verify` says VALID; mounted read-only, `codesign --verify --deep --strict` says
valid (the signature is ad hoc, not from Apple) and `lipo -archs` says `x86_64` or `arm64`
for the viewer, the command-line tool and `libpdfium.dylib`; `LSMinimumSystemVersion` is
13.0.

The pinned PDFium libraries set the oldest macOS version. Read from the library files:

| Archive | Value |
|---|---|
| `pdfium-mac-x64.tgz` | LC_BUILD_VERSION minos 13.0 |
| `pdfium-mac-arm64.tgz` | LC_BUILD_VERSION minos 13.0 |

The automated tests on the Intel VM (macOS 14.8.9, commit `3f775ac`): `cargo test --workspace`
4,060 passed, 0 failed, 9 ignored; the viewer suite 1,885 passed, 0 failed, 6 ignored; the
PFX signing test 2 passed. **5,947 passed, 0 failed, 15 ignored.** An earlier run had 5
failures: four were evidence documents missing from a partly copied source folder (the whole
archive is copied now), and one test expected the window buttons to change to the Mac style,
which is already the default on a Mac. Without the screen (Intel file): all 30 files of
the installed app equal those in the `.dmg`; `--version`, `create text`, `info` and `text` give the
right output; the viewer starts, still runs after 20 seconds, leaves no crash report and ends when
asked. That shows only that it starts. Print jobs sent with the viewer's exact `lp` arguments: 3
copies reach the test printer; landscape and fit to paper reach the macOS print system, which handles
them itself. The viewer's window: PENDING (a 17-case run with
the mouse and keyboard in the VM, including printing to the test printer `pdfxi_test`, the
Command key shortcuts, Redact, signing and the first start of a quarantined copy).

Not tested: the arm64 file cannot be started on the Intel VM; a real Apple Silicon Mac, a
real paper printer, and double-clicking a PDF in Finder (it does not open in PDFXI).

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
