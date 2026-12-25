---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"no-dead-controls-gate","title":"No dead controls: every button has an AppCommand","tags":["migrated-memory","ui","gate","testing","app"],"kind":"decision","updated":"2026-12-25","verified":"2026-12-25","sources":["crates/pdfxi-app/tests/ui_controls.rs","RULES.md"],"origin":"unknown","review":{"basis":"unknown","reference":"T-0583 D-05 revalidation: ui_controls.rs gained two reasoned FUNCTION_ALLOWLIST entries for the test-only component sheets; the two-entry command allowlist and the scanner's literal-pattern lesson were re-read and are unchanged (card mxwjfrdo-1d-5sryxs)","reviewedAt":"2026-12-21"},"claims":[{"id":"enabled-control-routes-appcommand","type":"decision","status":"active","evidence":["crates/pdfxi-app/tests/ui_controls.rs"]},{"id":"allowlist-fixed-at-two","type":"observation","status":"active","evidence":["crates/pdfxi-app/tests/ui_controls.rs"]},{"id":"scanner-matches-literal-patterns","type":"tested-lesson","status":"active","evidence":["crates/pdfxi-app/tests/ui_controls.rs"]}]}
---

Every enabled control's click must route through `AppCommand` dispatch. A
control whose command does not work stays absent or disabled through the
capability registry, and the shipped UI contains no placeholder or demo
material.

The gate is `crates/pdfxi-app/tests/ui_controls.rs` (T-0212). It proves each
`AppCommand` has a dispatch proof and statically scans shell sources for click
targets that bypass dispatch. Synthetic negative tests prove the gate fails on
a commandless button.

- Do not satisfy the gate by allowlisting. The command allowlist is reviewed at
  exactly two no-op entries, `open-dialog` and `copy-selection`
  (`ui_controls.rs` around lines 748-760). Adding a third is a deliberate
  decision that needs evidence. New `AppCommand` variants get a real harness
  proof.
- Tested gotcha (T-0504, T-0510): the scanner matches literal call patterns
  (`CONTROL_PATTERNS`, including `.button(` and `shell_button(`). A helper
  named so that it does not match is invisible to the gate, so add any new
  button helper to `CONTROL_PATTERNS` rather than naming around it.
- Lesson from the 2026-11-23 finish review: tests that dispatch an
  `AppCommand` directly miss widget-level bugs such as dead keyboard shortcuts.
  Drive the widget through the egui harness as well.

Migrated on 2026-12-13 from the old memory store; the allowlist and pattern
list were re-read in `ui_controls.rs` at commit `32f7bc5`.

Revalidated on 2026-12-19 against `RULES.md`, `crates/pdfxi-app/tests/ui_controls.rs` and ADR 0009/0020; the no-dead-controls rule is unchanged.

Revalidated on 2026-12-25 against `crates/pdfxi-app/tests/ui_controls.rs`: the command allowlist is still exactly `open-dialog` and `copy-selection`, and `CONTROL_PATTERNS` still requires new button helpers to be registered.
