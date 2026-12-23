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

### Final file

`pdfxi_0.1.17_amd64.deb`, 14,385,686 bytes, SHA-256
`b7beea7585c4ecb70731b65d371831971c33cbf5f852630dba0a2f3d611bb861`, built from public commit
`3fce5ab` (fixes for BUG-224 to BUG-227). Installed with `apt`; 0 missing libraries; the
installed viewer equals the one in the package. Automated tests on Mint from the same commit:
**5,948 passed, 0 failed, 15 ignored** ([linux/tests.log](linux/tests.log)). Every row below was
done on this file with mouse and keyboard events, then all of them were repeated with every step and
output saved in [linux/hands-on.log](linux/hands-on.log) and the 39 screenshots in
[linux/hands-on.png](linux/hands-on.png):

| Case | Result |
|---|---|
| Edit text, Apply, Ctrl+S (BUG-227) | page 1 of the saved file holds only the new text; the text of page 2 is identical ([linux/edit-text.png](linux/edit-text.png)) |
| Redact line 3; then lines 5 to 7 (BUG-225) | exactly those lines are gone from the extracted text |
| Ctrl+S under heavy load, 10 inserted pages (BUG-226) | 10 of 10 saved |
| Find button, type "quick" (BUG-224) | typed in the field, 1 of 90 |
| Print all; print page 2 with 3 copies, landscape | 2 pages; 1 page from line 50. The job in the print system has `copies = 3`, `orientation-requested = landscape` |
| Convert Markdown; Combine two files | text correct; 3 pages |
| Export text | 90 lines |
| Split; Extract page 2; Delete page 2 | two one-page files; one page from line 50; 1 page left |
| Protect | AES-256; refused without the password, opens with it |
| Certificate signature | `pdfsig`: Signature is Valid |
| Highlight; comment | both shown and saved in the file |
| Bookmark, save, reopen | the bookmark is there |
| Close with unsaved changes | Save writes the page, Discard does not, Cancel keeps the window |
| Close the window, start again | the process ends; no crash notice |
| Star, shared folder, start through the menu entry | work |
| Form: change the text field, save | the new value is in the saved file |
| Typed signature placed on the page, save | shown on the page |
| Help panel; user guide | the guide from the package opens in Firefox |
| Dark mode; smallest window | readable; the window stops at 800 x 480 |
| Open a second file | opens in its own tab |

In the log, "note in file: 0" means only that a plain text search does not find the words: the
comment itself is in the file and is drawn after saving. One screenshot shows "closed
unexpectedly" because the script had just killed the viewer on purpose.

The test VM froze once in the first run, while Firefox was starting beside the viewer, and
once before the first build. The cause was not found. The repeated run finished without a freeze.

The file from `3f775ac` was accepted first and then withdrawn, because Edit text could not be
applied on it.

Not tested: a real paper printer, Wayland, other Linux systems, and dropping a file
onto the window (drag and drop).

## macOS (built and checked on Mom PC)

The macOS 14.8.9 Intel VM on Mom PC was used through SSH; the owner of the VM allowed this,
and nothing of the other project on that machine (`/Users/rp/rp-build`) was touched. An agent
did this, not a person.

| File | Size | SHA-256 |
|---|---|---|
| `PDFXI-0.1.17-macos-x86_64.dmg` | 17,455,549 | `b9171a2759bb3caf11d2779879fe833bacfc271aa6b42e334b1be4c3c4772cbb` |
| `PDFXI-0.1.17-macos-arm64.dmg` | 15,789,201 | `7d1b85003d625f6633cfdeb06262b97c035b284760075c562a2b52a79a4ab16e` |

Both were built from commit `3fce5ab` with `scripts/package-unix.sh`, one per target. On the
VM: `hdiutil verify` says VALID; mounted read-only, `codesign --verify --deep --strict` says
valid (the signature is ad hoc, not from Apple) and `lipo -archs` says `x86_64` or `arm64`
for the viewer, the command-line tool and `libpdfium.dylib`; `LSMinimumSystemVersion` is
13.0.

The pinned PDFium libraries set the oldest macOS version. Read from the library files:

| Archive | Value |
|---|---|
| `pdfium-mac-x64.tgz` | LC_BUILD_VERSION minos 13.0 |
| `pdfium-mac-arm64.tgz` | LC_BUILD_VERSION minos 13.0 |

The automated tests on the Intel VM (macOS 14.8.9, commit `3fce5ab`): `cargo test --workspace`
4,060 passed, 0 failed, 9 ignored; the viewer suite 1,888 passed, 0 failed, 6 ignored; the
PFX signing test 2 passed. **5,950 passed, 0 failed, 15 ignored** ([macos/tests.log](macos/tests.log)). An earlier run had 5
failures: four were evidence documents missing from a partly copied source folder (the whole
archive is copied now), and one test expected the window buttons to change to the Mac style,
which is already the default on a Mac. Without the screen (Intel file from
`3fce5ab`): `--version`, `create text`, `info` and `text` give the
right output; the viewer starts, still runs after 20 seconds, leaves no crash report and ends when
asked. That shows only that it starts. Checked with the earlier build from `3f775ac`: all 30 files
of the installed app equal those in the `.dmg`; print jobs sent with the viewer's exact `lp` arguments: 3
copies reach the test printer; landscape and fit to paper reach the macOS print system, which handles
them itself.

### The viewer window (Intel file from `3fce5ab`)

An agent used the installed app through the VM's screen with mouse and keyboard events. The
steps and outputs are in [macos/hands-on.log](macos/hands-on.log), the pictures in
[macos/hands-on.png](macos/hands-on.png). The VM's screen was unlocked with the password the
agents that made this VM had recorded, which the owner asked for; it is not written here.

| Case | Result |
|---|---|
| Downloaded copy: open the `.dmg`, drag to Applications, first start (pictures g1, g2, j1, k1, k3 to k5, kl-app) | macOS blocks it; Privacy & Security > Open Anyway, the account password, then Open starts it |
| Open a two-page PDF; Command+O for a second file; drop a file from Finder | drawn; own tab; "Opened 1 dropped file(s)" |
| Edit text, Command+S | page 1 of the saved file holds only the new text; the 41 lines of page 2 are still there |
| Redact line 3; then lines 5 to 7 | exactly those lines are gone from the extracted text |
| Find with the button and with Command+F | 1 of 90 for each word |
| Print all; print page 2 with 3 copies, landscape | the test printer got 2 pages, then 1 page from line 50. The job in the print system has `copies = 3`, `orientation-requested = landscape` |
| Convert Markdown; Combine two files; Export text | text correct; 3 pages; 90 lines |
| Split; Extract page 2; Delete page 2 | two one-page files; one page from line 50; 1 page left |
| Protect, open the protected file | the wrong password is refused with a message, the right one opens it |
| Certificate signature | `pdfsig` on another machine: Signature is Valid, total document signed |
| Form field; highlight; comment; typed signature; bookmark | saved in the file or shown after saving |
| Close with unsaved changes (Command+W) | Save writes the page, Discard does not, Cancel keeps the tab |
| Command+S ten times while other programs used the processor | 10 of 10 saved |
| Red, yellow and green window buttons; Command+Q; small window | close, minimize and restore, full size; the process ends; panels stay inside the window |
| Star, shared folder, Help, user guide, dark and light | work; the guide opens in Safari |

Seen, not a fault of a case: the Dock shows the blue document icon of the package until the app
runs, then the red icon the viewer sets for its window. The command line says "unexpected token
while parsing" for `pdfxi text` on a password-protected file instead of naming the password.

Not tested: macOS 13, which is only the oldest version the files declare (the VM has 14.8.9);
the arm64 file, which cannot be started on the Intel VM; a real Apple Silicon Mac; a
real paper printer; and double-clicking a PDF in Finder (it does not open in PDFXI).

## Published

[v0.1.17](https://github.com/chucky747/pdfxi/releases/tag/v0.1.17), 2026-12-23T19:24:35Z, tag on
`3fce5abceb2f6d9ced7d932446e8290da3ec3747`. The owner approved the commit, the three SHA-256
values and the missing trusted signature on the same day (comment on TASK-143). The Reviewer
accepted before publishing, and `cargo xtask goal-verify --all` passed on `10ea8de`.

All six files were downloaded again without signing in: each gave HTTP 200 and is identical to
the local file, and the three packages have the approved SHA-256 values. The public text equals
`docs/releases/0.1.17.md`. `v0.1.16` is still marked Latest.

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
