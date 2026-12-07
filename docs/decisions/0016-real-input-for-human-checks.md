# ADR 0016 - Real input for human checks and opt-in pointer journeys

- Status: accepted (2026-12-02)
- Date: 2026-12-02
- Accepted by: the owner, at their request, after the 2026-12-02 hands-on run.
- Supersedes: `docs/decisions/0015-bug-004-pointer-waiver.md`.
- Related: `docs/bugs/TRACKER.md` TASK-005, BUG-004, TASK-038;
  `orchestration/blockers/T-0401.md` (resolved);
  `docs/evidence/qa/TASK-038.md`; `docs/testing/e2e.md`.

## Context

ADR 0015 waived the BUG-004 pointer criteria because its probes concluded that
no pointer input could reach the app on this host: posted messages were ignored,
`mouse_event` did nothing, and foreground activation was denied. The waiver was
recorded as an environmental limit, not a product defect.

That premise was wrong. On 2026-12-02 a hands-on run with SendInput mouse and
keyboard input drove the installed 0.1.11 viewer with `foreground=True`; notes,
signatures, toolbar clicks, drags, Find and Help all responded
(`docs/evidence/qa/TASK-038.md`). The owner asked for that run to count as the
human check and asked for real computer use to become the normal human check.
The 2026-11-29 failure was therefore a property of that probe session, not of
the host, the app, or the winit window.

## Decision

1. **Human checks use real input.** A human check, hands-on test, or installed
   GUI acceptance run is performed by the `human-tester` agent using the
   `computer-use` skill. It looks at the window, moves a real mouse, clicks,
   drags, scrolls, types and checks what happened. The agent states who ran the
   check and that no person operated the mouse, unless a person did.
2. **Real input is allowed only in two places.**
   - the `human-tester` agent while running a human check; and
   - `scripts/e2e.ps1` journeys run with `-PointerInput` / `--pointer-input`.
     The switch is off by default, and real calls exist only inside the marked
     opt-in block that the static check allows. `SendInput` and `Real-*` calls
     elsewhere in the runner, its selftest or `scripts/e2e/**` remain forbidden.
3. **CI never uses real input.** `cargo xtask ci` builds and runs the smoke
   suite without `--pointer-input`; CI stays keyboard/UIA-only and reports
   pointer journeys as `SKIP (pointer_input_unavailable)`.
4. **A refused pointer action is a SKIP.** With `-PointerInput`, a pointer step
   acts only when the viewer process this run started is foreground and the
   target point belongs to its window. Any refusal stops the journey with
   `SKIP (pointer_focus_unavailable)`, sends no input, and is never reported as
   a PASS or a product FAIL.
5. **Process isolation is mandatory.** Only the process the runner started may
   be targeted. Window lookups are pinned to its PID, so another viewer from the
   same executable that the owner has open is never focused, clicked or closed.

## Safety rules

- **Own window only.** Never send input to a window from an unknown PID or to a
  window the run did not start. If the target cannot be proven to be the run's
  own process, skip.
- **Foreground and point check first.** Re-check `GetForegroundWindow` and
  `WindowFromPoint`/`Test-PointIsUi` immediately before any real action. Do not
  force activation more than once; if it does not take, skip.
- **Throwaway copies of files.** Open, edit, OCR, redact and save only copies
  under the run directory or a temp profile. Never modify committed fixtures,
  the owner's documents, or an installed build in place.
- **Stop when the person moves the mouse.** If the cursor, foreground window or
  document state changes outside the harness, stop the run and report what was
  observed. Do not fight a person for the desktop.
- **No passwords and no CAPTCHAs.** Never type, read aloud, log or store a
  password, passkey, 2FA code, or CAPTCHA answer. If a flow needs one, stop and
  hand the window to the person.
- **One session at a time.** Do not run real-input journeys concurrently with a
  person or another agent using the same viewer.

## Evidence rules

Every real-input check records, in the task or bug evidence file:

- who ran it: the human-tester agent with real input, or a named person; never
  imply a person operated the mouse when an agent did;
- the build identity: executable path kind (installed, lane build, preserved
  ZIP), SHA-256, and FileVersion or commit;
- screenshots of the before/after state for each visual claim, under
  `docs/evidence/` or the run's `target/e2e/<run-id>/screenshots/`;
- saved-file checks where the claim is about a file (open the saved bytes and
  assert text, page count, signature validity or hash), not only what the
  screen showed;
- an explicit `PASS`, `FAIL` or `SKIP` per item, with the exact command for a
  journey; a refusal is `SKIP` with its reason, never a softened `PASS`;
- the exact commands that reproduce the run, with placeholders instead of user
  paths.

## Consequences

- ADR 0015 is superseded and its waiver no longer applies. TASK-005's
  BUG-004 pointer criteria are dischargeable on this host.
- `orchestration/blockers/T-0401.md` is resolved; its probe history is kept so
  the earlier conclusion and this correction remain auditable.
- Posted pointer messages remain the default for headless UIA journeys. Real
  input is an explicit, guarded opt-in, not a silent default.
- No product source, feature matrix, or CI gate is weakened. The change is to
  the test tooling and the acceptance procedure.

## Validation

- Viewer-free selftest: `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/e2e-selftest.ps1
  -ViewerFree` proves that a refusal produces `SKIP pointer_focus_unavailable`
  and that the PID match rejects another window.
- Journeys: the orchestrator runs the preserved 0.1.9 build (expected FAIL at
  the line-selection step) and the current build (expected PASS) with
  `--pointer-input`; see `docs/evidence/qa/T-0465.md`.
