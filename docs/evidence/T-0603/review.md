# Feature claims match what a user can reach

Cards: BUG-163, BUG-164, BUG-165, BUG-185, BUG-199, BUG-212, BUG-213, BUG-214.

## New commands

- `pdfxi review comments <FILE> [--out PATH] [--json]` prints every comment with
  its page, author, date, state, text and nested replies (BUG-213). `--out` only
  creates a new file. Control characters in a document are not sent to the
  terminal.
- `pdfxi sync-plan <LOCAL> <SHARED> [--json]` compares the PDF files of two folders
  by content and reports upload, download, keep or resolve (BUG-212). It copies and
  changes nothing.

Both are tested by running the real program on real files in
`crates/pdfxi-cli/tests/cli.rs`.

## Feature list

- BUG-163: 18 rows that only a command reaches now say `cli`: VIEW-013, 015, 018;
  PRINT-001 to 006, 008; ACCESS-002, 004, 005; MANAGE-002 to 006. The count is 40
  `gui` and 102 `cli`; it was 58 and 84. `cargo xtask features verify` now needs a
  running test at the claimed host. A test in the viewer's crate counts only when it
  is window code or an integration test. `focused.log` shows the new check
  rejecting the old list, and `a_host_needs_a_test_that_exercises_it` is the
  negative test. Rows that kept their host got a test there.
- REVIEW-005 has two hosts and names both: exchange in the viewer, printing by
  command.
- BUG-164: SEC-009 claims what the viewer does: remove all document information and
  XMP from a copy. Removing single entries is library code without a caller. It was
  not given a command, because it keeps structured values, such as a title in
  several languages, only as escaped text and would damage them.
  `docs/FEATURES.md` lists such parts separately.
- BUG-165: PLAT-001 follows ADR 0020: a Windows x64 installer, no archive.
- BUG-214: MANAGE-001 describes the Document properties window and says that only
  the title is editable. CREATE-005 already named the Convert card (T-0586).

## Guides

- BUG-185: the viewer guide, the guide's start page, Pages panel, Security and
  Redaction pages called working tools unavailable. They now describe what the
  tools do and their limits, including local rather than server review. Several
  pages also called verified rows in progress. The test
  `guides_do_not_call_working_tools_unavailable` reads every guide page.
- BUG-199: the design audit and T-0577 name the real mockup card,
  `mxwjfkr0-p-pb26ej`.

## Stated limits

- The check proves that a cited test runs at the host, not that the test covers
  every word of a row.
- The guide test looks for known outdated phrases. It cannot find a new kind of
  outdated claim.
- EDIT-004 still lists replacing an image. BUG-170 tracks the missing button.
- No window changed, so there are no pictures.
