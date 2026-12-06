# T-0504 claim conflict and concurrent gate block

Status: T-0504 code, tests, pictures and evidence are complete. The claim
ceremony and the final full-workspace gates are blocked by T-0502, which is
active again.

## Claim

Reviewer round 1 said "the T-0502 claim is released", so I edited the four
call-site files now listed in `orchestration/tasks/T-0504.json`. When I tried
`cargo xtask claim T-0504 --lane app` after the fixes, it failed:

```text
Error: claim conflict: T-0504 owns crates/pdfxi-app/src/shell/print_dialog.rs
which overlaps crates/pdfxi-app/src/shell/print_dialog.rs owned by app (T-0502)
```

`orchestration/claims/T-0502.json` is present again and owns
`print_dialog.rs`, `ui.rs`, `tests/ui_controls.rs`, `app_log.rs`,
`error_banner.rs` and `user_error.rs`. T-0504 holds no claim. My only edit in
`print_dialog.rs` is the three `shell_button` call sites and the two imports;
T-0502's error code in that file was not touched.

Next action: release or transfer T-0502's `print_dialog.rs` claim, then claim
and release T-0504. The code does not need another edit for this.

## Gates

The T-0504 tests are green: design 12/12, widgets 7/7, forms integration
21/21, and `ui_controls` 39/39.

The full `ui,pdfium` suite is currently red only in T-0502's in-flight
error/privacy files. The last full run was 1111 passed / 6 failed / 6 ignored;
the six failures are `app_log::tests::*`, `error_banner::tests::*`,
`user_error::tests::*` and `ui::tests::opening_a_non_file_*`. Excluding exactly
those six, the same suite is 1089 passed / 0 failed / 6 ignored
(`docs/evidence/app/T-0504-ui-pdfium-excluding-t0502.log`). T-0502 was still
writing `user_error.rs` during this round and a later targeted run had two
`user_error` failures, so the exact number is moving.

All-targets clippy is blocked by `crates/pdfxi-app/src/shell/user_error.rs:364`
(`explicit_counter_loop`, `index` used as a loop counter) in both feature sets.
`cargo fmt --all --check` lists only `app_log.rs`, `error_banner.rs` and
`user_error.rs`; the six T-0504 files pass `rustfmt --check`.

Next action: after T-0502 lands, re-run the full suite, both clippy runs and
workspace fmt. No T-0504 file is in the failing set.
