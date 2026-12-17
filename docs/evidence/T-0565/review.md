# T-0565 — BUG-142 Save As status line and same-file alias tab rebinding

Date: 2026-12-16. Card `mxqvseym-40-ngpmpf`. Origin: non-blocking observations
from the independent Reviewer on BUG-134 (`ses_d7e7319c3ffe397qi6an2L7kKC`).

## Cause and fix

- `save_active_as` in `crates/pdfxi-app/src/shell/session.rs` wrote
  `Saved {full path}` to the status line, while the status-bar convention is
  file name only (`set_open_success_status`). It now writes
  `Saved {file name}`.
- When Save As targeted the already-open file through an alias path, the
  document session kept its original path (same-file save delegates to
  `save()`), but the tab was rebound to the alias, so the tab's path key and
  the session path diverged. The tab now rebinds to the session's actual path,
  so the tab key, display name and session agree.

## Regression test

`save_as_uses_file_name_and_keeps_alias_tab_key_on_the_open_file` in
`crates/pdfxi-app/src/shell/session.rs` opens a copy as `original.pdf`, edits
it, saves through `sub/../original.pdf`, and asserts: the tab path and session
path stay on the original path; the status line says `Saved original.pdf`;
reopening the original path focuses the existing single tab; and a real Save
As to `renamed.pdf` rebinds the tab and reports `Saved renamed.pdf`.

- Pre-fix red: exit 101, assertion failed on the alias tab path (`red.log`).
- Post-fix: 1 passed, exit 0 (`checks.log`).
- Full workspace check: `cargo xtask verify` exit 0 (`verify.log`).

Delivery check and independent Reviewer verdict are recorded on the card.
