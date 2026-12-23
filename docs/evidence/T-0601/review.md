# BUG-215 and BUG-216 - Viewer tests clean up

The viewer's tests wrote PDFs, logs and markers into the shared `target/tmp` and
the temporary folder and left most of them. One full run left 816 files.

`crates/pdfxi-app/src/test_scratch.rs` now gives a test a private folder in the
lane's temporary directory and removes it when the test's thread ends, also when
the test fails. The edit-tool, App log window, notifications, bookmarks and
keyboard tests use it, and so does the notification file every test viewer makes.

`focused.log` lists files and folders before and after three runs: the edit-tool
tests, the App log tests and the whole viewer library. Each left nothing new and
removed nothing of other runs.
`a_test_folder_is_removed_when_its_test_ends_or_fails` covers the helper.

Only test code changed. One helper outside the tests is compiled differently for
them: `default_test_notifications_path`, which the shipped viewer does not call.

Stated limits: the integration tests in `crates/pdfxi-app/tests` are separate
programs and keep their own folders. A test process that is killed cannot clean
up.
