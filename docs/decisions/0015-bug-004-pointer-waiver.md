# ADR 0015 - Waive the BUG-004 pointer-input e2e criteria on the agent host

- Superseded by ADR 0016 (2026-12-02): real mouse and keyboard input did reach
  the installed viewer; the waiver below is retained as history only.
- Status: superseded (accepted 2026-11-29; superseded 2026-12-02)
- Date: 2026-11-29
- Review verdict: the independent reviewer accepted the waiver's merits subject
  to corrections (REVISE). All listed corrections are applied in this revision:
  current-status honesty (`blocked`, not `verified`), dirty-tree gate wording,
  the two exact discharge commands, the hidden `Out-Null` chord output, the
  pointer/touch API wording, the signature-skip reason, and the smoke skip/exit
  semantics. The clean-tree `cargo xtask ci` and clean
  `cargo xtask goal-verify --all` are recorded at commit `10463d2` (see
  "Consequences" and "Evidence"); TASK-008 is `verified`.
- Related: `docs/bugs/TRACKER.md` TASK-005, TASK-008, BUG-004;
  `docs/evidence/qa/T-0401.md`; `orchestration/blockers/T-0401.md`;
  `2026-11-29-pdfxi-bug-tracker-orchestration-dd6a26da.md` (the campaign plan)
  sections 4.5 and 8.
- CI evidence: `target/ci/ci-run-first-fail.log` (first failed `cargo xtask ci`),
  `target/ci/ci-run.log` / `target/ci/ci-report-dirty.md` (dirty-tree PASS at
  HEAD `50a07b0`, retained as history but superseded as the gate; saved after
  the clean run overwrote `ci-report.md`, which now belongs to the clean run),
  and `target/ci/ci-run-clean.log` / `target/ci/goal-verify-clean.log` (clean
  PASS at HEAD `10463d2`).

## Context

TASK-005 acceptance requires the e2e runner to reproduce BUG-004 as a **failing
journey** on the installed 0.1.9 build and to pass it after the fix. BUG-004's
installed check also includes "a normal click still selects the whole-page
image" so that the page image remains movable and deletable after OCR.

The campaign delivered every other TASK-005 criterion: the UIA/posted-message
runner, isolated profiles, the BUG-001 and BUG-003 failing 0.1.9 baselines, the
scanned fixture, the separate BUG-003/BUG-004 journeys, all 15 `Capability`
variants mapped with a `--coverage` gate, and three consecutive green installed
smoke runs (`e2e-smoke-20261129-215332`, `-220323`, `-220450`, each 14 PASS /
2 environmental SKIP / 0 FAIL).

The missing evidence is pointer input. The `bug-004-line-selection` journey
needs a canvas click on the installed 0.1.9 viewer. This agent host cannot
synthesize it:

- posted `WM_MOUSEMOVE`/`WM_LBUTTONDOWN`/`WM_LBUTTONUP` (separate frames, real
  cursor over the target, `ScreenToClient`) do not click the Close button, the
  Files rail, the Edit PDF Done button or the canvas;
- synchronous `SendMessageW` of the same messages does nothing;
- a real `mouse_event` click does nothing unless a foreground desktop lets it
  activate the window, and `SetForegroundWindow`, `SetActiveWindow`,
  `AttachThreadInput` and `SystemParametersInfo(SPI_SETFOREGROUNDLOCKTIMEOUT)`
  are all denied (`foreground=False`, SPI returned False);
- posted messages are delivered (`PostMessage(WM_CLOSE)` exits the viewer), and
  UIA `Invoke` works on every button, so the queue and accessibility tree are
  alive; only pointer interaction is inert;
- Windows/winit API constraints (documented interfaces, **not** measured host
  results): `WM_POINTERDOWN` consumes a live pointer id reported by
  `GetPointerFrameInfoHistory`, and `WM_TOUCH` needs a live touch handle, so
  synthesized messages are not a viable path; OS-level touch/mouse injection is
  forbidden by the plan. The posted `WM_MOUSEMOVE`/down/up, `SendMessageW`,
  `mouse_event` and foreground probes above **were** measured on this host;
- the installed 0.1.9 binary is immutable, and rebuilding the pre-fix source
  would require a second checkout, which RULES forbids.

The current 0.1.10 build therefore proves the installed **auto-OCR
nearest-line** path (Edit text with nothing selected opens the editor on the
recognized line, captured in
`target/e2e/installed-0.1.10/e2e-smoke-20261129-212244/bug-003-auto-ocr/screenshots/step-08-shot.png`).
The manual "normal click still selects the image" half is covered by
`normal_click_still_selects_the_image_after_ocr` and
`image_only_page_still_selects_the_image_before_ocr`, plus the other four
hit-test tests in `docs/evidence/ui/T-0400.md`, but not by an installed click.

## Release CI clipboard gate (TASK-008 / T-0405)

The first `cargo xtask ci` run on the clean committed 0.1.10 tree failed at
`installer-test` -> `scripts/ui-smoke.ps1`, in the drag-selection group:

```text
FAIL clipboard did not receive the selection (length 33)
UI SMOKE FAILED: passes=32 failures=1
INSTALLER TEST FAILED: 1 assertion(s)
LOCAL CI FAILED: <repo>\target\ci\ci-report.md
```

Full log: `target/ci/ci-run-first-fail.log` (SHA-256
`F5C909AC2E5C4DC7D316F721A30041B84CEC9BC77118DA51EBF15B95BABF2FB8`; the
original report copy is `target/ci/ci-report-first-fail.md`). The drag selected
the text; the old group called `Real-Drag`, which exits the focus session, and
then piped `Real-Chord -Vk 0x11,0x43` to `Out-Null`. The 33-character sentinel
and the host's earlier foreground denials imply that the second chord aborted;
its `REALCHORD ABORTED` output was hidden by `| Out-Null` and is **not** recorded
in the log. This round fixes that by capturing and logging the chord status.
It is a host keyboard-focus limit, not a product regression; the same
host-denied activation is the subject of this ADR.

T-0405 changed the group to hold **one** focus session across the drag and
copy: a single `Enter-Real`, a session-preserving `Real-DragSession` helper over
the screenshot page bounds (the point-ownership guard lives in that helper, so
a focus-denied host records `SKIP page drag: pointer_focus_unavailable` and
sends no `MouseButton`), the strict `Selected N characters` assertion while
still in the session, a captured (never `Out-Null`-piped) chord status, and
`Exit-Real` in `finally`. A generic `Write-SmokeSkip` helper and skip counter
were added so a host that still reports `REALCHORD ABORTED` records an explicit
`SKIP ... keyboard_focus_unavailable` instead of a false clipboard failure;
the drag-selection assertion remains strict. `Complete-Smoke` now emits three
distinct summaries: `UI SMOKE PASS` (exit 0), `UI SMOKE SKIPPED: passes=X
failures=0 skips=N` (exit 2) and `UI SMOKE FAILED` (exit 1).
`scripts/test-installer.ps1` prints `SKIP installed-build UI smoke (N skipped)`
for exit 2 and never calls it a PASS; a release PASS requires skips=0. A
viewer-free `-SelfTest` forces `Real-Chord` to abort via
`PDFXI_UI_SMOKE_FORCE_CHORD_ABORT` and proves exit 2 + `SKIPPED`:

```text
REALCHORD ABORTED: forced by PDFXI_UI_SMOKE_FORCE_CHORD_ABORT (selftest)
SKIP clipboard assertion: keyboard_focus_unavailable (selftest forced chord abort)
UI SMOKE SKIPPED: passes=0 failures=0 skips=1
EXIT=2
```

On this host the focus-preserving sequence made Ctrl+C work, so **no skip was
used** in the installed run. The clipboard assertion now requires the first
line marker, the fully covered line 11, a final `selection line 1[0-9]?` and an
exact match with the UIA `Selected (\d+) characters` count. egui stops one
glyph before the fixture's literal last line `selection line 12`, and the UIA
count agrees (230), so the literal line-12 string is not reachable without an
app change; the whole reported selection is checked instead:

```text
REALDRAG (501,228)->(1278,882) foreground=True
REALCHORD 0x11+0x43 foreground=True
CLIPBOARD len=230 lines=12 first='B1SELECTIONPROBE alpha' last='selection line 1'
PASS Ctrl+C copied 230 selected characters to the clipboard (UIA Selected 230; B1SELECTIONPROBE -> selection line 1)
UI SMOKE PASS: passes=33 failures=0 skips=0
PASS installed-build UI smoke passed (skips=0)
ASSERTIONS passed=26 failed=0
INSTALLER TEST PASS
```

Run evidence: the first log above; this round's
`target/ci/installer-test-round2.log` (exit 0, PASS, skips=0),
`target/ci/verify-signatures.log`, `target/tmp/ui-smoke-selftest/`, and the
earlier `target/ci/installer-test.log`. `target/ci/ci-run.log` (SHA-256
`D383751929FD4A45F36F44EC2EEE886DF7A3FEC30DB57A9607FBC424BDCD21D1`) ended with
the literal log line `LOCAL CI OK: <repo>\target\ci\ci-report.md`; the recorded
dirty report is retained at `target/ci/ci-report-dirty.md` and reads
`status: PASS`, **but it was a dirty-tree PASS at HEAD `50a07b0`** (the
ui-smoke fix was uncommitted). `ci-report-dirty.md` was saved after the clean
run overwrote `target/ci/ci-report.md`, which now belongs to the clean run. The
clean-tree rerun is green at `10463d2` (see "Consequences" and "Evidence");
the dirty-tree PASS is retained only as history. The legacy installed smoke group
therefore passes **without a clipboard skip**; the pointer-dependent e2e
criteria below remain waived/deferred, because the e2e runner still cannot
synthesize the canvas click. No gate was weakened and no app source or feature
matrix was edited.

The `ci` signature step printed `SIGNATURE CHECK skipped: PDFXI_SIGN_THUMBPRINT
not set (unsigned build)`; that is the script's generic label for a missing
thumbprint, not a statement about the installed binaries. The installed viewer
and CLI are signed and `Valid`. The exact separate check (log retained at
`target/ci/verify-signatures.log`) was:

```text
$env:PDFXI_SIGN_THUMBPRINT='95A135FA8A63BFCDBE7AB9E874BA5D743A4783C3'
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/verify-signatures.ps1
PASS signed and valid: ...\pdfxi-ui.exe
PASS signed and valid: ...\pdfxi.exe
SIGNATURE CHECK PASS: thumbprint=95A135FA8A63BFCDBE7AB9E874BA5D743A4783C3
```

## Decision

1. The two pointer-dependent TASK-005 criteria are **waived for this host and
   this campaign**: the BUG-004 failing pre-fix journey on 0.1.9, and the
   installed manual "normal click still selects the image" check.
2. TASK-005 is **blocked**, not `verified`, until a pointer-capable interactive
   desktop runs these exact two discharge commands and records both artifacts.
   The waiver is the explicit acceptance note for the blocked interval.

   - preserved 0.1.9 (expect FAIL at the line-selection step):
     `cargo xtask e2e --suite smoke --journey bug-004-line-selection --pointer-input --exe <preserved-0.1.9>\pdfxi-ui.exe`
   - installed 0.1.10 (expect PASS):
     `cargo xtask e2e --suite smoke --journey bug-004-line-selection --pointer-input --exe %LOCALAPPDATA%\Programs\PDFXI\pdfxi-ui.exe`
3. BUG-004 stays `verified` for the delivered scope: the installed auto-OCR
   line selection and the six deterministic hit-test tests, including the
   normal-click image case. Its tracker entry links this ADR so the scope is
   not overstated.
4. All other TASK-005 criteria stand as verified and are unaffected by this
   waiver: runner, isolation, BUG-001/BUG-003 baselines, coverage gate and the
   three green installed smoke runs. The recorded `cargo xtask ci` gate is a
   clean-tree PASS at HEAD `10463d2` (`status: PASS`); the earlier dirty-tree
   PASS at `50a07b0` is retained only as history.
5. No OS-level input injection and no second checkout are introduced or
   permitted to close the gap.
6. The drag-select/Ctrl+C smoke group is **not** waived: the focus-preserving
   sequence passes on this host (33 PASS / 0 FAIL / 0 SKIP). The generic
   `keyboard_focus_unavailable` skip exists only for hosts where the chord
   still reports `ABORTED`, and the new `page drag: pointer_focus_unavailable`
   skip only for a focus/point-denied drag; neither relaxes a successful drag.
   Skips produce `UI SMOKE SKIPPED` and exit 2, and a release PASS requires
   skips=0.

## Consequences

- The plan's sentence "reproduces BUG-001, BUG-003 and BUG-004 as failing
  journeys" is explicitly **not** fully met on this host; it is recorded as a
  waived, reviewed exception rather than a false pass.
- A user or CI host with an interactive desktop can close the waiver by running
  the two commands above; no code change is required.
- The e2e runner keeps `requires: "pointer_input"` and the opt-in
  `--pointer-input` switch, so the journey remains valid and is skipped, not
  failed, on headless hosts.
- The clean `cargo xtask ci` finished with `- status: PASS` / `LOCAL CI OK` on
  the clean tree at HEAD `10463d2` (`target/ci/ci-run-clean.log`, SHA-256
  `F397F3AF8678CA6C625CC5115B828DE8095B2CCF487B383CC294319A8653C91C`), and the
  clean `cargo xtask goal-verify --all` printed `GOAL VERIFIED: 10463d2...`
  (`target/ci/goal-verify-clean.log`, SHA-256
  `A98E151934CD5986F6EA87494DC8191BF03FAE42F209E9C6295216240570D488`). The
  earlier dirty-tree PASS at `50a07b0` is retained as history but is superseded
  as the gate. The waiver changes acceptance status, not the code or the gates.

## Evidence

- `orchestration/blockers/T-0401.md` (probe table and commands).
- `docs/evidence/qa/T-0401.md` (A1/A2 baselines, Round B runs, coverage).
- `docs/evidence/ui/T-0400.md` and `t0400-*.png` (hit-test tests and card).
- `target/e2e/installed-0.1.10/e2e-smoke-20261129-212244/` (installed run).
- `target/ci/ci-run-first-fail.log` (first failed release checkpoint: 33-char
  clipboard sentinel), `target/ci/installer-test.log` and
  `target/ci/installer-test-round2.log` (fix runs),
  `target/ci/verify-signatures.log` (separate Authenticode check: installed
  viewer and CLI signed and Valid), `target/ci/ci-run.log` and
  `target/ci/ci-report-dirty.md` (dirty-tree PASS at HEAD `50a07b0`,
  `status: PASS`, retained as history; saved after the clean run overwrote
  `ci-report.md`, which now belongs to the clean run).
- `target/ci/ci-run-clean.log` (clean `cargo xtask ci` PASS at HEAD `10463d2`,
  `- status: PASS` / `LOCAL CI OK`, SHA-256
  `F397F3AF8678CA6C625CC5115B828DE8095B2CCF487B383CC294319A8653C91C`).
- `target/ci/goal-verify-clean.log` (clean `cargo xtask goal-verify --all`
  without `--allow-dirty`, `GOAL VERIFIED: 10463d2...`, SHA-256
  `A98E151934CD5986F6EA87494DC8191BF03FAE42F209E9C6295216240570D488`).
