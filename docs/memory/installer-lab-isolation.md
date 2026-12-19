---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"installer-lab-isolation","title":"Installer lab: pinned transfer, optional guest check, authorized host lifecycle checks","tags":["installer","testing","host-testing","guest-vm","release","preservation"],"kind":"mixed","updated":"2026-12-18","verified":"2026-12-18","sources":["scripts/installer-lab.ps1","scripts/tests/test-installer-lab.ps1","installer/pdfxi.iss","docs/evidence/T-0570/review.md"],"origin":"observed-result","review":{"basis":"observed-result","reference":"T-0570: fixed candidate b26b42d-B (c90211b3) host-tested PASS 23/0/0, narrow rail retest passed, silent lifecycle/Installed/Launch/Running/Baseline/Upgraded/Uninstalled passed, owner backup3 restored 41 hashes + exact registry; see docs/evidence/T-0570/review.md","reviewedAt":"2026-12-18"},"claims":[{"id":"never-runs-setup","type":"decision","status":"active","evidence":["scripts/installer-lab.ps1"]},{"id":"pinned-installer-and-manifest","type":"decision","status":"active","evidence":["scripts/installer-lab.ps1"]},{"id":"exact-guest-transfer","type":"decision","status":"active","evidence":["scripts/installer-lab.ps1","scripts/tests/test-installer-lab.ps1"]},{"id":"guest-check-prerequisites-only","type":"observation","status":"active","evidence":["scripts/installer-lab.ps1"]},{"id":"isolation-needs-independent-confirmation","type":"decision","status":"active","evidence":["scripts/installer-lab.ps1"]},{"id":"preservation-baseline-required","type":"decision","status":"active","evidence":["scripts/installer-lab.ps1"]},{"id":"read-only-lifecycle-assertions","type":"observation","status":"active","evidence":["scripts/installer-lab.ps1"]},{"id":"launch-requires-authorized-host","type":"decision","status":"active","evidence":["scripts/installer-lab.ps1"]},{"id":"running-verifies-identity-versions-pdfium","type":"observation","status":"active","evidence":["scripts/installer-lab.ps1"]},{"id":"test-documents-override","type":"observation","status":"active","evidence":["scripts/installer-lab.ps1"]},{"id":"authorized-host-testing","type":"decision","status":"active","evidence":["docs/evidence/T-0570/review.md"],"review":{"basis":"user-instruction","reference":"Owner instruction 2026-12-18: \"Remove windows sandbox as a requirement. Test here. Do it now.\"","reviewedAt":"2026-12-18"}},{"id":"synthetic-tests-never-run-setup","type":"tested-lesson","status":"active","evidence":["scripts/tests/test-installer-lab.ps1"]},{"id":"uninstall-directory-rule-pinned","type":"tested-lesson","status":"active","evidence":["scripts/tests/test-installer-lab.ps1","installer/pdfxi.iss"]},{"id":"legacy-uninstall-log-reuse","type":"observation","status":"active","evidence":["docs/evidence/T-0570/review.md","installer/pdfxi.iss"]}]}
---

- `scripts/installer-lab.ps1` checks a frozen installer against independently
  recorded hashes and never executes setup. Inspect, `-PrepareDirectory`,
  `-GuestCheck` and every `-Phase` except `Launch` end with `Setup not
  executed.`; `Launch` starts the installed viewer. Installer and
  `manifest.json` are pinned by 64-hex SHA-256, the `.sha256` sidecar must name
  the installer, and the package must be `pdfxi-setup` for `windows/x86_64`
  with a `major.minor.patch` version.
- `-GuestCheck` is optional and the only non-administrator mode: on a
  Windows 11 x64 client it refuses preinstalled `rustc`, `cargo`, `iscc`,
  `pdfium.dll` or `pdfxi-ui.exe` and known install, registry and tool paths,
  then prints that VM isolation still needs independent confirmation. It tests
  prerequisites, not isolation or installed behavior. Host `-Phase` checks
  require Windows 11 x64 but not a non-administrator account.
- Owner instruction 2026-12-18 removed Windows Sandbox and a disposable guest
  as requirements: host testing on the owner's Windows 11 x64 machine is
  authorized with a verified backup and byte-identical restore of the owner's
  installation, settings, shortcuts and registry. A clean non-administrator
  guest without developer tools is a stated limit, not a pass.
- `-PrepareDirectory` requires a fresh directory and transfers only the
  installer, its sidecar, `manifest.json` and the verifier; the destination is
  re-hashed (`GUEST INPUTS ONLY`) and a private candidate file is not copied.
- `-Phase Baseline` prints one `PreservedHash` over
  `Documents\original.pdf`, `Documents\edited.pdf`, `App\keep.pdf` and the
  settings file in fixed order; original and edited must differ.
  `-TestDocuments <folder>` replaces the default `Documents\PDFXI-Lab`.
  `Upgraded` and `Uninstalled` require the baseline and fail when any preserved
  file changes; `Installed` does not compare preservation.
- Lifecycle assertions are read-only: exactly one uninstall registration with
  the fixed key, `PDFXI` display name, version and uninstaller; exactly three
  shortcuts (desktop viewer, Start-menu viewer and uninstaller) with expected
  targets and no arguments; pinned `manifest.json`; every payload entry present
  and matching its SHA-256; after uninstall no registration, shortcut, `unins*`
  or payload residue.
- `-Phase Launch -AuthorizedHost` refuses without the switch or while a
  `pdfxi-ui` process runs, asserts the Installed state, starts the desktop
  `PDFXI.lnk`, requires the child to be the installed
  `%LOCALAPPDATA%\Programs\PDFXI\pdfxi-ui.exe`, and prints
  `LaunchReceipt=<pid>:<start-ticks>`. `-Phase Running -AuthorizedHost
  -LaunchReceipt <receipt>` matches it to the one viewer in the session: PID and
  start ticks, session, not exited, a window, installed path, file and product
  version equal to the manifest, and exactly one loaded `pdfium.dll` from the
  app folder. Both phases require `-AuthorizedHost`, need no guest and run no
  setup.
- `scripts/tests/test-installer-lab.ps1` is separate from host verification:
  synthetic fixtures in a GUID-named temp root (cleaned in `finally`), the lab
  script dot-sourced, real `.lnk` files in temp, only the shortcut launch
  operation injected; it never runs setup, starts a viewer or touches the
  registry, real desktop or an installed program. It proves refusals for wrong
  sidecar, reused prepare directory, missing preservation baseline,
  registration, version, uninstaller, shortcut, payload, manifest and path
  faults, digest mismatches, and viewer receipt identity, session, window,
  path, versions and PDFium. Its first assertion, `PASS safe uninstall
  directory rule`, requires `installer/pdfxi.iss` to keep `Type: dirifempty;
  Name: "{app}"` and rejects `files`/`filesandordirs`. Recorded run: 45 PASS
  (`target/integration/T0570-review-synthetic.log`).
- Host evidence in `docs/evidence/T-0570/review.md`: fixed candidate
  `b26b42d-B` (`c90211b3...`, manifest `cf2e0ed4...`) was tested on the
  Windows 11 x64 host: human-tester PASS 23 / FAIL 0 / SKIP 0 with 20 host3
  screenshots (narrow 1200x768 scroll retest, themes, edit/save/reopen,
  setup error, uninstall UI); silent Installed, Launch/Running, Baseline,
  reinstall/Upgraded and uninstall/Uninstalled passed; owner backup3 restored
  41 file hashes and exact registry export. Earlier `d96820f-B` 15/0/0 run and
  narrow-rail defect are historical; fix in `b26b42d`. Raw/owner scratch was
  removed.
- The first mixed-state uninstall deleted the synthetic `keep.pdf` sentinel
  because Inno appended to the legacy uninstall log of the owner's pre-fix
  installation (`Will append to existing uninstall log`), so it followed the
  legacy recursive `filesandordirs` removal. After a fresh log, every reinstall
  and clean uninstall preserved `keep.pdf` byte-identically, removed only
  installed files, and left documents and settings intact. Current
  `installer/pdfxi.iss` uses `dirifempty`; no current-source recursive-delete
  defect was found.
- Revalidated 2026-12-18 after the owner removed the Windows Sandbox
  requirement: renamed `launch-requires-disposable-guest` to
  `launch-requires-authorized-host`, added `authorized-host-testing` and
  `test-documents-override`, corrected `-GuestCheck` as the only
  non-administrator mode, and dropped stale `installed-proof-missing`.
