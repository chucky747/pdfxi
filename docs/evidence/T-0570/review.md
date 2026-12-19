# T-0570 — Prove and qualify the production Windows installer

**Host testing authorized 2026-12-18.** Owner instruction: "Remove windows
sandbox as a requirement. Test here. Do it now." Windows Sandbox and a
disposable guest are no longer required. The exact frozen production EXE is
tested on this Windows 11 x64 host while the owner's existing installation,
settings, shortcuts, registry and documents are backed up and restored.
A clean non-administrator guest without developer tools is unavailable and is
recorded as a stated limit, not as a pass. The earlier guest-preparation notes
below are historical; optional `-GuestCheck` remains available but is not a
requirement.

From the repository root in Windows PowerShell 5.1:

```powershell
$pins = @{
    InstallerHash='ad6ec739276f180422321296ace7b1c29fcdf9536a9157496ddb43332701ddeb'
    ManifestHash='f2b97c2c5babcd2dfe67e2faa48a21dc97ba6b949a9fa7ed3d2bbe2f4d868ab6'
}
.\scripts\installer-lab.ps1 @pins -Candidate target/integration/T0569-d96820f-B -PrepareDirectory target/integration/T0570-guest-input
```

Use a fresh destination each time. Transfer only the resulting four files
to the guest, read-only. Confirm the VM is disposable independently. Run
`.\installer-lab.ps1 @pins -Candidate . -GuestCheck` inside that directory
using the same independently recorded pins. Only the explicit Launch phase
starts the installed viewer. No phase runs setup or changes Windows features.
Its limited checks cannot establish a clean image by themselves.

Observed exit 0 and `Setup not executed.` in `target/integration/T0570-prepare.log`.
Transferred inputs: verifier, manifest, 12,649,056-byte setup and checksum.
The guest prerequisite check on the development host stopped with
`Use a non-administrator account` as required.

The first `powershell -NoProfile -File scripts/tests/test-installer-lab.ps1`
failed because the verifier did not exist. After implementation it exited
0 with the following assertions (`target/integration/T0570-fixture.log`):

```text
PASS refused sidecar
PASS exact guest allowlist
PASS refused fresh
PASS refused installer digest
PASS refused manifest digest
```

Remaining: Windows 11 x64 standard-user guest, interactive and silent setup,
cancellation, shortcut and DLL checks, PDF edit/save/reopen, same-version
reinstall, previous-version upgrade, settings and document preservation,
uninstall and reinstall. Record screenshots and zero skips under plan item 3.

## 2026-12-17 — Read-only lifecycle verification

On `d96820f` plus the T-0570 harness, the first lifecycle test failed at
`Get-PreservationHash` before implementation. After implementation:

```text
powershell -NoProfile -File scripts/tests/test-installer-lab.ps1
exit 0; 28 PASS lines (target/integration/T0570-lifecycle.log)
PASS synthetic install and upgrade
PASS refused shortcut target
PASS refused payload
PASS refused installed manifest
PASS refused invalid payload path
PASS refused residual payload
PASS synthetic uninstall preserved documents and settings
```

All files were synthetic. The tests created actual Windows shortcut files
only in a temporary directory. Arrays stood in for registry reads. They
rejected missing, duplicate and wrong application registrations, stale
versions, an incorrect uninstall command, wrong shortcut targets, duplicate
shortcuts, changed DLL contents, missing manifest, unsafe paths, absent
baseline and changes to each preserved file. Uninstall checks rejected
remaining registration, shortcuts, metadata, payload and a lost document.
No production setup, app, registry entry or personal file was used.

Refreshed `target/integration/T0570-guest-input` via a fresh staging folder
(`target/integration/T0570-lifecycle-input.log`). The verifier changed; the
other three files matched the prior transfer byte for byte. Removed the
superseded 12,684,878-byte copy. The frozen installer remains unchanged.

### Procedure inside an authorized host or optional guest

Start with `-GuestCheck` and the two independently recorded pins above.
Use the default install directory and select the desktop shortcut. After
an authorized setup run, from the transferred directory:

```powershell
.\installer-lab.ps1 @pins -Candidate . -Phase Installed
```

This compares every installed file listed in the pinned manifest, including
the CLI, viewer and PDFium. It checks the manifest itself, the per-user
uninstall key and command, the desktop shortcut and both Start Menu links.

For upgrade testing, first verify the earlier build using its own evidence.
Close the viewer after saving a synthetic edit. Keep distinct `original.pdf`
and `edited.pdf` in the guest's Documents `PDFXI-Lab` folder, a synthetic
`keep.pdf` in the application directory and the actual guest's
`%APPDATA%\PDFXI\settings.toml`. Capture the baseline **before** upgrading.

```powershell
.\installer-lab.ps1 @pins -Candidate . -Phase Baseline
# Record the printed PreservedHash outside the installation directory.
# After the upgrade, before launching the viewer:
.\installer-lab.ps1 @pins -Candidate . -Phase Upgraded -PreservedHash $beforeUpgrade
# Capture a new baseline after intentional edits and before uninstall.
.\installer-lab.ps1 @pins -Candidate . -Phase Baseline
# After uninstall finishes:
.\installer-lab.ps1 @pins -Candidate . -Phase Uninstalled -PreservedHash $beforeUninstall
```

Preservation means the four file contents are unchanged. The application
folder may remain because `keep.pdf` is deliberately left in it. Verify an
empty-directory uninstall separately. The script does not perform actions
or establish the earlier version, loaded DLL path, GUI behavior or VM
isolation. Those require separate observations in the guest.

### 2026-12-17 — Verify the shortcut-launched viewer

Only on an authorized host or optional guest, after installation,
close existing viewers. The authorized tester runs:

```powershell
.\installer-lab.ps1 @pins -Candidate . -Phase Launch -AuthorizedHost
# Open a synthetic PDF and leave it displayed. Supply the printed PID:startTicks below.
.\installer-lab.ps1 @pins -Candidate . -Phase Running -AuthorizedHost -LaunchReceipt $receipt
```

Launch validates the installation before opening the desktop shortcut.
Running rechecks it and requires the same process and start time, the same
Windows session, an open window, the installed executable, both version
fields and exactly one PDFium module from the installation directory.
Record both outputs and screenshots. A receipt alone is not proof.

On `d96820f` plus harness changes, the first run failed at `Start-LabShortcut`.
`powershell -NoProfile -File scripts/tests/test-installer-lab.ps1` then exited
0 with 44 PASS lines (`target/integration/T0570-viewer.log`), including:

```text
PASS shortcut launch and matching viewer, versions and PDFium
PASS refused already running
PASS refused executable
PASS refused viewer version
PASS refused PDFium
```

The tests used temporary shortcuts and simulated launch and process records.
The transferred script matched the source hash; the original setup and manifest
pins passed. Running refused this host (`Use a non-administrator account`).
Neither setup nor the viewer was launched. Live evidence remains outstanding.

## 2026-12-18 — Owner-authorized host test of frozen candidate

Owner instruction: "Remove windows sandbox as a requirement. Test here. Do it
now." Tested the exact frozen setup `target/integration/T0569-d96820f-B/pdfxi-setup-0.1.16-windows-x86_64.exe`
(SHA-256 `ad6ec739276f180422321296ace7b1c29fcdf9536a9157496ddb43332701ddeb`,
manifest `f2b97c2c5babcd2dfe67e2faa48a21dc97ba6b949a9fa7ed3d2bbe2f4d868ab6`)
on this Windows 11 x64 host. No rebuild occurred. Clean non-administrator
guest conditions remain a stated limit.

### Backup and restoration

Before any host install, backed up the owner's existing installation,
`%APPDATA%\PDFXI`, desktop/Start Menu shortcuts and exported HKCU uninstall
key to a temporary folder. Verified backup: 42 files, 38,415,480 bytes, with
a recorded SHA-256 manifest (`target/integration/T0570-owner-backup.sha256`).
After host tests, restored the owner installation, roaming data, shortcuts and
registry exactly. Hash check: `RESTORE VERIFIED files=41 hashes matched
actual=41`; exported registry key compared byte-identical to the original
export (`REG EXPORT EXACT MATCH: true`). Removed the temporary backup and
legacy hold (38,416,813 bytes); removed the synthetic
`Documents\PDFXI-Lab` folder. Existing restored manifest is `pdfxi-portable`
0.1.16, owner shortcut targets `...\Programs\PDFXI\pdfxi-ui.exe`, three menu
items, owner uninstall key present, no viewer processes. The existing
`PDFXI CLI.lnk` in the Start Menu was pre-existing; it was set aside during
the test and restored.

### Hands-on agent test (real mouse and keyboard, screenshots)

The human-tester agent ran on 2560×1440 at 150% scaling and reported
15 PASS, 0 FAIL, 0 SKIP. Retained screenshots are in
`docs/evidence/T-0570/screenshots/`: the installer Welcome, Destination,
Additional Tasks, Cancel confirmation, Ready, Progress and Finish (checked and
unticked) captures, plus viewer Home/redacted, Original, Selection,
After-edit, After-save, Reopened-edited and Reopened-original.
Three raw captures (`host-interactive-browse-dialog.png`,
`host-viewer-explorer-shortcut.png`, `host-viewer-saveas-dialog.png`) were
deleted because they exposed the owner's real desktop/recent names or Save As
profile; path text in four installer captures and the Recent list in the
viewer Home capture were redacted before retention. No owner document names
or profile names remain in `docs/evidence/T-0570/screenshots/`.

- Interactive setup: Welcome and Destination showed PDFXI 0.1.16 and default
  destination `%LOCALAPPDATA%\Programs\PDFXI`; Cancel showed "Exit Setup?"
  confirmation and setup exited without installing. Second run accepted
  defaults, checked "Create a desktop shortcut", left "Open with" unchecked,
  showed Ready/Installing/Completing and exited. No existing-installation
  warning appeared on reinstall; Additional Tasks desktop shortcut default
  was unchecked on this reinstall and was checked by the tester. No setup
  errors appeared.
- Viewer: double-clicked desktop `PDFXI.lnk` in Explorer (harness blocked the
  Windows key, so literal desktop icon surface not shown). Home screen opened
  without error; opened `Documents\PDFXI-Lab\original.pdf`; real drag selected
  14 characters and Highlight applied (Comments badge 2→3); Ctrl+Shift+S saved
  `edited.pdf` (2,528 bytes, SHA-256
  `D3636B8A01DBE337B60A29D2EB00BEDF5A66F575882C8519BE69475CA4C3A00C`);
  reopened `edited.pdf` with the highlight retained (badge 3) and reopened
  `original.pdf` unchanged (SHA-256
  `622BE80417755211F3564C855CE891DE5662B90A58480C9687C5315F61ACEC5D`).
  Version was confirmed by setup text and script; main UI showed no version
  label. No errors.
- Runtime check while viewer open:
  `Viewer=C:\Users\<owner>\AppData\Local\Programs\PDFXI\pdfxi-ui.exe version=0.1.16 PDFium=C:\Users\<owner>\AppData\Local\Programs\PDFXI\pdfium.dll receipt=38212:639332274756761838`
  followed by `Verified Running file, shortcut and registration state for
  ad6ec...` (exit 0; script was run with `-AuthorizedHost`).

### Silent lifecycle checks on host

All commands used the same frozen EXE and pinned manifest.

- First silent setup: exit 0, log `target/integration/T0570-host-silent.log`;
  installed state verification initially flagged a pre-existing legacy
  `PDFXI CLI.lnk` shortcut. After setting that legacy shortcut aside, installed
  state passed: `Verified Installed file, shortcut and registration state for
  ad6ec739276f180422321296ace7b1c29fcdf9536a9157496ddb43332701ddeb`
  (`target/integration/T0570-host-installed.log`).
- Baseline preservation hash calculated from `original.pdf`, `edited.pdf`,
  `keep.pdf` and `settings.toml`:
  `3C254B3023E2667FEF4903A8AF29A1B3191F4932D0839C5275964DE34A04C6EA`
  (`target/integration/T0570-host-baseline.log`).
- Same-version silent reinstall: exit 0 (`target/integration/T0570-host-reinstall.log`);
  `Verified Upgraded file, shortcut and registration state for ad6ec...`
  passed with the same preservation hash, same original/edited/settings hashes
  and exactly one uninstall entry.
- First uninstall after that reinstall (launched without `/LOG`; preceding
  reinstall log `T0570-host-reinstall.log`): registry and Start Menu shortcuts
  were removed, but the app directory including the synthetic `keep.pdf`
  sentinel disappeared, so the preservation check failed. This first-run
  anomaly is recorded, not waived.
- Second reinstall (`T0570-host-reinstall2.log`) then uninstall
  (`T0570-host-uninstall2.log`): exit 0; synthetic `keep.pdf` remained
  byte-identical; registry, menu and payload removed. Inno logged
  `Failed to delete the file; it may be in use (32)` for `Desktop\PDFXI.lnk`
  on this run; a later manual removal succeeded. Further clean
  install→uninstall (`T0570-host-clean-install.log`,
  `T0570-host-clean-uninstall.log`) exited 0 and removed the application
  directory, desktop shortcut, Start Menu folder and HKCU uninstall key with
  no user files present. A focused install→add `keep.pdf`→reinstall→uninstall
  run (`T0570-host-keep-before-reinstall-*.log`) exited 0 and preserved the
  sentinel hash; desktop shortcut absent, registry absent.
- Synthetic lab (`original.pdf`, `edited.pdf`) and owner settings were intact
  through tested reinstall/uninstall flows. Owner backup restored and verified
  after tests as above.

### Visual review of captured host screenshots (2026-12-18)

Reviewed the retained screenshots with vision. The standard is the plan item 3
visual checklist for welcome, destination, additional tasks, cancel/exit,
progress, finish, viewer home/open, selection/edit/save, and the remaining
layout/DPI/theme states.

| Item | Result | Observation |
| --- | --- | --- |
| Welcome | PASS | Clear heading/body hierarchy, legible dark text on white, left illustration, aligned Next/Cancel. |
| Destination | PASS | Clear instruction, path field with selected text, Browse button, disk-space note; owner username redacted. |
| Additional tasks | PASS | Grouped checkboxes with readable labels; desktop shortcut default unchecked on this reinstall (`checkedonce`), Open with unchecked by design; checked by tester. |
| Cancel confirmation | PASS | Centered modal, clear question and Yes/No buttons, background still identifiable; path prefix redacted. |
| Ready to install | PASS | Summary box aligned, destination and task labels visible; destination path redacted. |
| Progress | PASS | Clear "Installing..." label, shortcut step, green progress bar and Cancel; path redacted. |
| Finish (checked/unticked) | PASS | Heading, completion text, Launch PDFXI checkbox in both states and Finish primary visible. |
| Error state | PASS | Second capture (`host2-setup-error.png`): invalid destination `C:\invalid<PDFXI` shows clear warning icon, message "Folder names cannot include any of the following characters: / : * ? \" < > |" and OK; setup cancelled, nothing installed. |
| Uninstall UI | PASS | Second capture (`host2-uninstall-confirm.png`, `host2-uninstall-finish.png`): clear Yes/No confirmation with No default; success dialog "PDFXI was successfully removed from your computer." Uninstall progress window was not shown because removal completed instantly; recorded as not captured, not passed as a visual state. |
| Viewer Home/empty | PASS | Second capture (`host2-viewer-home-empty.png`) with clean synthetic profile: centered "Open a PDF to begin", Open a PDF button, Ctrl+O hint, left rail and Tools panel; no owner recent entries. Earlier redacted Home capture retained only as historical. |
| Viewer open document | PASS | Thumbnail/sidebar/toolbar readable, page/background contrast clear, yellow highlight and status "Opened original.pdf" visible. |
| Selection and edit | PASS | Selected text visibly highlighted, status "Selected 14 characters"; after edit tab star, Comments badge 2→3, Undo enabled and "Highlighted 1 page(s)". |
| Save and reopen | PASS | Tab/status show saved `edited.pdf`; reopened edited and original are visually distinct and retain expected highlight state. |
| Typography/spacing/contrast | PASS (captured states) | Installer uses native light Inno style; viewer dark and light palettes both have clear readable text, controls and disabled states at 150% scaling. |
| Narrow layout | FAIL | Second capture (`host2-viewer-narrow.png`) at 1200×768 shows icon-only toolbar and More menu and usable page area, but the left rail clips the bottom `Comments` label and hides `AI Assistant`; `rail_ui` has no ScrollArea and MIN_WINDOW allows this size. Needs source fix and recapture before qualification. |
| Normal 100% DPI | STATED LIMIT | Host is fixed at 150% scaling; normal 100% DPI capture not available without changing owner display settings. Recorded as observation limit, not passed. |
| Viewer light theme | PASS | Second capture (`host2-viewer-light-open.png`): sun/moon button switched to light palette with white surfaces, dark text, visible red accents and readable controls/disabled states. |
| Keyboard/focus path | PASS | Second capture (`host2-viewer-keyboard-focus.png`): clear rounded focus ring on Highlight; Tab order traverses title bar → toolbar → sidebar → panels and wraps without trap. Minor observation: several unnamed canvas elements accept focus. |

Conclusion: the capture set now covers welcome, destination, additional
tasks, cancel, ready, progress, finish, setup validation error, interactive
uninstall confirmation/success, viewer home empty, open, dark and light
themes, keyboard focus and a narrow window. The frozen candidate still has one
visual failure: the left navigation rail clips at 1200×768, hiding bottom
entries. T-0570 must not be sent to Review until this defect is fixed,
recaptured and the candidate re-qualified; normal 100% DPI remains a stated
host limit.

### Mixed-state uninstall anomaly investigated (2026-12-18)

The owner's pre-existing installation had manifest package `pdfxi-portable`
and was installed by an earlier build before T-0569's uninstall fix
(`84b5daf` used `Type: filesandordirs; Name: "{app}"`; `d96820f` uses
`Type: dirifempty; Name: "{app}"`). The first candidate setup and reinstall
logs show Inno reused the legacy uninstall log:
`Will append to existing uninstall log: ...\unins000.dat`
(`target/integration/T0570-host-silent.log`, `T0570-host-reinstall.log`).
That first uninstall therefore followed the legacy recursive directory
removal and deleted the synthetic `keep.pdf` sentinel. After that removal,
the next install created a fresh log (`Creating new uninstall log:
...\unins000.dat`, `T0570-host-reinstall2.log`), and every subsequent clean
or reinstall uninstall preserved `keep.pdf` byte-identically, removed only
installed files, and left documents/settings intact
(`T0570-host-uninstall2.log`, `T0570-host-clean-uninstall.log`,
`T0570-host-keep-before-reinstall-*.log`). No current-source recursive delete
defect was found; the current `dirifempty` rule is correct. Added an explicit
regression assertion in `scripts/tests/test-installer-lab.ps1` pinning that
rule. If upgrades from pre-fix builds are ever supported, replacing legacy
uninstall data should be considered; GitHub currently has no published
release. The one Windows file-in-use (32) failure deleting the desktop link
was transient host Explorer locking; later cleanup and clean uninstalls
removed it.

### Second visual capture run and restored owner state (2026-12-18)

The human-tester agent ran a second real-input pass on the same frozen
candidate with a clean synthetic profile. Reported totals: PASS 8, FAIL 0,
SKIP 1 (uninstall progress window did not appear because the uninstaller
completed instantly). Captures retained as `host2-viewer-home-empty.png`,
`host2-viewer-open.png`, `host2-viewer-light-open.png`,
`host2-viewer-narrow.png`, `host2-viewer-keyboard-focus.png`,
`host2-setup-error.png`, `host2-uninstall-confirm.png` and
`host2-uninstall-finish.png`. Raw scratch capturing extra owner-adjacent
windows was deleted (23 files, 2,053,162 bytes); retained second-run captures
use only the synthetic profile/file and contain no owner recent entries.
Vision review found the narrow-height rail clipping that the hands-on report
did not flag; it is scored FAIL above.

Before this run the owner's 42-file backup was verified; afterward the
installation, roaming config, shortcuts and HKCU uninstall key were restored
(`RESTORE2 VERIFIED files=41 hashes matched registry exact`). Removed the
second temporary backup, moved old roaming folder, legacy hold and synthetic
lab (38,427,713 bytes). Owner manifest is `pdfxi-portable` 0.1.16, desktop
target restored, three Start Menu items, four roaming files, uninstall key
present, no candidate processes.

### Remaining (before the fixed-candidate host run)

The owner-directed host test is recorded; T-0570 is not yet qualified because
the old frozen candidate's narrow 1200×768 layout clipped bottom left-rail
entries. The source fix and regression test now pass, but a new frozen
candidate must be built from the committed fix, host-tested/recaptured and
rescored before qualification. Normal 100% DPI remains a stated host limit,
T-0569 is not accepted, and full release qualification still requires clean
24-hour fuzz evidence, required CI and an explicit publication decision. No
GitHub writes or publication occurred.

### Narrow-height rail fix in source and regression test (2026-12-18)

The narrow `host2-viewer-narrow.png` failure was fixed in
`crates/pdfxi-app/src/shell/rail.rs` (claimed in T-0570): the rail column now
lives in a vertical `egui::ScrollArea` (`id_salt("shell_rail_scroll")`) so
items scroll instead of clipping at short heights, and a newly focused rail
item calls `scroll_to_me(Some(Align::Center))`. The regression test
`rail_scrolls_to_the_bottom_entries_at_short_and_minimum_heights` draws the
full shell at 800x512 and 800x400 logical points with all eight rail entries
enabled (including Shared and AI Assistant). It proves the rail content
overflows, Home starts fully visible, AI Assistant starts clipped, wheel
scrolling reaches fully visible Comments and AI Assistant (inside the viewport
horizontally and vertically), and keyboard focus reveals AI Assistant after
scrolling back to the top. `rail_item_paints_a_focus_ring_inside_the_real_56_point_width`
and `rail_item_ring_pictures` still pass.

Evidence run: `cargo fmt --all -- --check` exit 0; `cargo test -p pdfxi-app
--lib --features ui shell::rail::tests` exit 0, 3 passed
(`target/integration/T0570-rail-tests.log`); `cargo xtask verify` exit 0,
`VERIFY OK` (`target/integration/T0570-rail-verify.log`). A fresh frozen
candidate must still be built from the committed fix, installed on the
authorized host and visually recaptured; the previous `d96820f-B` screenshots
remain historical evidence only.

## 2026-12-18 — Fixed candidate b26b42d-B host qualification

T-0569 verified its preparation and negative tests first. Commit `b26b42d`
contains the rail fix and the current release scripts. Two fresh
installer-only preparations from that clean commit exited 0 with identical
30-payload manifests
`cf2e0ed41d2307f9984df4f2e733020b05b439bb020da2c7fcf93ddc40896def`;
preparation A (`32df2889…`) was removed and preparation B is frozen at
`target/integration/T0570-b26b42d-B`. The exact installer tested here is
`pdfxi-setup-0.1.16-windows-x86_64.exe`, 12,645,770 bytes, SHA-256
`c90211b38ff80695112ca2d396df1d7aa54bd8c865e7377d4223b9e7f7a45782`,
sidecar match, `NotSigned` (setup, CLI and viewer). Logs:
`target/integration/T0570-b26b42d-preflight-auth.log`,
`T0570-b26b42d-A.log`, `T0570-b26b42d-B.log`.

### Backup and restoration

Before testing, backed up the owner installation, roaming configuration,
desktop and Start Menu shortcuts and exported the HKCU uninstall key to
`target/integration/T0570-owner-backup3` (42 files, 38,415,480 bytes; SHA-256
manifest `T0570-owner-backup3.sha256`). All captured viewer data came from a
clean synthetic profile with `%APPDATA%\PDFXI` held aside and synthetic
`MyDocuments\PDFXI-Lab\original.pdf` created from
`fixtures/authoring/authoring-annotations.pdf` (1,268 bytes, SHA-256
`622BE80417755211F3564C855CE891DE5662B90A58480C9687C5315F61ACEC5D`).

After the tests, restored the owner files and registry from backup3 and
verified every file against the backup manifest and the exported uninstall key
byte-for-byte against the original export. `target/integration/T0570-host3-restore.log`:

```text
RESTORE3 VERIFIED checked=41 mismatches=0
registryExact=True backupHash=1AE5B577A1EE5C2D2CDD6B21049E51DD8B8CC3F279ED318DBBE456BA8183F0F9 restoredHash=1AE5B577A1EE5C2D2CDD6B21049E51DD8B8CC3F279ED318DBBE456BA8183F0F9
manifestPackage=pdfxi-portable version=0.1.16
desktopTarget=C:\Users\<owner>\AppData\Local\Programs\PDFXI\pdfxi-ui.exe
appFiles=33 roamingFiles=4 menuFiles=3
registryDisplay=PDFXI 0.1.16 registryVersion=0.1.16 installLocation=C:\Users\<owner>\AppData\Local\Programs\PDFXI\
processes=0
```

The synthetic `PDFXI-Lab` documents, held owner copy, temporary legacy
shortcut hold, raw screenshot folder and backup directory were removed after
verification. (The owner path in the restore log was replaced with `<owner>`
above for this committed evidence; the log in `target/integration` contains
the host path.)

### Human-tester real-input run on exact candidate B

The `human-tester` agent used real mouse and keyboard on the fixed candidate
(host Windows 11 x64, 3840x2160 primary at 150% scaling plus 1920x1080
secondary) and reported **PASS 23 / FAIL 0 / SKIP 0**. The EXE was checked as
SHA-256 `c90211b3…5782` before use; no rebuild occurred. The workstation locked
twice mid-run and foreground-stealing windows interrupted some steps, all
retried successfully.

- Interactive setup: Welcome; Cancel confirmation (old install untouched);
  relaunch, default Destination, desktop shortcut checked, Ready, Installing
  progress and Finish; no setup errors. Setup ran to completion and created
  `PDFXI.lnk`.
- Viewer via desktop shortcut: Home empty with no owner recent entries; opened
  synthetic `original.pdf`; dragged text selection and applied Highlight
  (Comments badge 2→3, modified tab); saved `edited.pdf` (2,528 bytes, SHA-256
  `00A2C0FCE5A9DA9D97BF8F491E6B1D3EC282A633541B721C6F3B0D897DF39671`);
  reopened `edited.pdf` with highlight retained and reopened `original.pdf`
  unchanged (badge 2).
- Light theme: switched with the sun/moon control; readable light surfaces and
  controls.
- Keyboard focus: visible rounded focus ring on the Assistant entry; a UIA
  Tab log traversed shell controls and wrapped without trap.
- Narrow layout retest at exactly 1200×768 physical (800×512 logical):
  `host3-viewer-narrow-top.png` shows the rail at top with a visible slim
  vertical scrollbar thumb; after wheel scrolling
  `host3-viewer-narrow-scrolled.png` shows the fully readable `Comments`
  label and `AI Assistant` entry, thumb moved to the bottom, wheel clamped at
  the end, and keyboard focus reached all seven rail entries with the last
  item's bottom at 738 px inside the 768 px window.
- Setup validation error: invalid destination `C:\invalid<PDFXI` showed the
  clear folder-name character error; dismissed without changing the installed
  app.
- Interactive uninstall: confirmation dialog (No default) and success finish
  dialog captured; install folder, desktop shortcut, uninstall registry key
  and processes were removed, while synthetic documents/profile remained.
  Uninstall progress did not appear long enough to capture (completion under
  one second); recorded as an observation limit, not as a captured state.
  `unins000.exe` launched from Explorer raised a UAC prompt; the same Start
  Menu uninstall shortcut was driven from the elevated agent shell with real
  input. Per-user install logs confirm `Administrative install mode: No` and
  `Install mode root key: HKEY_CURRENT_USER`.

Retained synthetic screenshots are in `docs/evidence/T-0570/screenshots/`
with prefix `host3-` (20 files: installer welcome, destination, additional
tasks, cancel, ready, progress, finish, setup error, uninstall confirm/finish,
viewer home-empty, open, after-edit, after-save, reopened-edited,
reopened-original, light, keyboard-focus, narrow-top, narrow-scrolled). Raw
screenshots were window-cropped; installer destination/ready/progress path
fields were blacked out to remove owner path text; no owner desktop, recent
entries or profile paths remain. Raw scratch captures were removed.

### Visual review of host3 captures (2026-12-18)

| Item | Result | Observation |
| --- | --- | --- |
| Welcome | PASS | Clear heading, body, illustration, Next/Cancel aligned. |
| Destination | PASS | Default destination field, Browse button, disk-space note; owner path redacted. |
| Additional tasks | PASS | Desktop shortcut checked, Open with unchecked by design, labels readable. |
| Cancel confirmation | PASS | Centered Exit Setup modal, clear question, Yes/No, background intact. |
| Ready to install | PASS | Summary box aligned, destination/task labels, Install/Cancel visible; path redacted. |
| Progress | PASS | Installing label, shortcut step, green progress bar, Cancel; path redacted. |
| Finish | PASS | Completion heading/body, Launch PDFXI control visible, Finish button visible. |
| Setup validation error | PASS | Warning icon and clear invalid-character message over Destination. |
| Uninstall confirm/finish | PASS | Clear confirmation with default focus on No; success message with OK. Uninstall progress instant, stated observation limit. |
| Viewer Home/empty | PASS | Clean synthetic profile, centered Open a PDF, Ctrl+O hint, rails/tools legible; no owner recent entries. |
| Viewer open/edit/save/reopen | PASS | Annotated page readable, selection highlight and badge increment, saved edited.pdf, reopened edited retains highlight, original unchanged. |
| Light theme | PASS | White surfaces, dark text, red accents and buttons readable. |
| Keyboard focus | PASS | Rounded focus ring on Assistant entry; Tab traversal logged without trap. |
| Narrow layout | PASS | At 1200×768: scrollbar cue visible at top; after wheel/focus scroll, Comments and AI Assistant fully readable and reachable, no clipping; source regression test covers 800×512/800×400. |
| Typography/spacing/contrast | PASS (captured states) | Installer native styling aligned; viewer dark/light controls legible at 150% scaling. |
| Normal 100% DPI | STATED LIMIT | Host fixed at 150% scaling; 100% DPI capture unavailable without changing owner display settings. |
| Uninstall progress window | STATED LIMIT | Removed in under one second; could not be captured. |

### Silent lifecycle and Running checks on exact candidate B

All commands used the frozen B EXE and pinned manifest. Logs are in
`target/integration/` with prefix `T0570-host3-`.

- `T0570-host3-silent.log`: silent setup with `/VERYSILENT
  /SUPPRESSMSGBOXES /NORESTART /TASKS=desktopicon`, exit 0. `-Phase Installed`
  exited 0 (`Verified Installed file, shortcut and registration state for
  c90211b3…`, `T0570-host3-installed.log`), checking every installed manifest
  file including CLI, viewer and PDFium, registration and three shortcuts.
- `-Phase Launch -AuthorizedHost` exited 0 with
  `LaunchReceipt=27260:639332352205596980` (`T0570-host3-launch.log`). With the
  installed viewer opened on synthetic `original.pdf` via Ctrl+O, `-Phase
  Running -AuthorizedHost` exited 0 (`T0570-host3-running.log`):
  `Viewer=C:\Users\<owner>\AppData\Local\Programs\PDFXI\pdfxi-ui.exe version=0.1.16 PDFium=C:\Users\<owner>\AppData\Local\Programs\PDFXI\pdfium.dll receipt=27260:639332352205596980`.
  This proves version 0.1.16, desktop shortcut launch, same process identity
  and exactly one loaded PDFium from the install directory. (A first launch on
  Home without an open document has no loaded PDFium, so Running correctly
  rejects it until a PDF is open as documented.)
- Added synthetic `keep.pdf` and captured Baseline `PreservedHash=3C830FD3D578E33629FC98C7F522915B043129379726FC80D1C81CD938F33D18`
  (`T0570-host3-baseline.log`). Silent same-version reinstall
  (`T0570-host3-reinstall.log`) exit 0; `-Phase Upgraded` exited 0 with the
  same preservation hash and no duplicate registration/shortcuts
  (`T0570-host3-upgraded.log`). Silent uninstall (`T0570-host3-uninstall.log`)
  exit 0; `-Phase Uninstalled` exited 0 with `keep.pdf` and synthetic
  documents/settings intact and no payload, shortcut or registry residue
  (`T0570-host3-uninstalled.log`). Inno reported `Failed to delete directory
  (145)` only because the intentionally retained `keep.pdf` makes `{app}`
  non-empty, which is the safe `dirifempty` behavior.
- No viewer processes remained; no owner documents, settings or installation
  remain exchanged after restore.

### Remaining after fixed-candidate host test

T-0570's plan item 3 host evidence now covers exact frozen candidate B with
zero skips, source-level regression tests, real-input capture, visual review
and byte-identical owner restoration. Normal 100% DPI, instant uninstall
progress capture and clean non-administrator guest conditions remain stated
limits. T-0569 is independently accepted (Done). T-0570 is ready for
independent review; T-0571/T-0572 remain open. Full release qualification
still lacks clean 24-hour fuzz evidence, required CI, `docs/releases/0.1.16.md`,
passing `cargo xtask goal-verify --all` (PLAT-002 deferred), a trusted signing
decision and explicit publication approval. No GitHub writes or publication
occurred.
