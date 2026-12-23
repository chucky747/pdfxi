# Windows release 0.1.18

Card: TASK-149 (`my0ifhyx-rm-kf5k80`). The owner asked for it on 2026-12-23, because Redact in
Windows 0.1.16 can leave text in the file and still say "clean" (BUG-225). It is 0.1.18 and
not 0.1.17, because 0.1.17 was already published for Linux and macOS and a published release is
never changed.

## Changed after 0.1.17

`Document::page_text` in `pdfxi-core` says that a document is password-protected when an
encrypted page cannot be read or gives no text. Before, `pdfxi text` and `pdfxi search`
showed a parser error or, now and then, nothing with exit code 0. Text that is readable
anyway is still returned. Tests: `protect_and_unprotect_round_trip`,
`extracts_marker_words_or_asserts_the_recorded_limitation` and
`every_authoring_fixture_parses_through_pdfxi_core`.

BUG-228 (`my0kd6lq-0-4ou0fi`): the release check on `59c45a9` stopped with "document shell has 1
unnamed invokable control(s)". The invisible area around a drawer took clicks and had no name;
the dimmed layer behind a question was built the same way. The area is no longer a control, and
the layers inside have names, also the one that covers a closing drawer for 0.2 s.
`no_large_clickable_layer_is_without_a_name` fails without any part of the fix. The published 0.1.17 for Linux and macOS has this fault too.

BUG-229 (`my0lfs2f-d-5z0vnm`): `scripts/ui-smoke.ps1`, `test-installer.ps1`,
`screen-reader-smoke.ps1` and `capture-ui.ps1` started the viewer with the user's own settings
folder, so test files filled the recent list and pushed out older notifications. They now
use a private folder, and the smoke test checks that the user's folder is unchanged. The
owner's two changed files were restored from the backup made before the test run.

BUG-230 (`my0ob8wd-w-eo1cmz`), found in the hands-on test of the first candidate (`1ef8ec0`):
changing one word joined all 49 lines of a page into one paragraph. The editor joined the
lines with spaces, and `pdfxi-edit` wrote the whole block again in black with one font.
`pdfxi replace` did the same. Now the editor shows one row per line and only the string of a
changed line is replaced; every other byte of the page content stays. Text in another column
of that line stays too. When lines are added or removed, or a line gets too long for the page,
the block is written again with its line breaks, line distance, indents, colour and scale.
Tests: `editing_one_line_keeps_every_other_byte`, `columns_on_one_line_stay_in_place`,
`scaled_and_flipped_pages_keep_text_in_place` and five more in `content_edit::tests`.

BUG-231 (`my0oba9i-y-5fp6bl`), found in the same test: with long text the Edit PDF panel cut
off **Apply text** and its bottom buttons. The text box now comes first, scrolls inside, opens
at the clicked line, and the line about the selection is one row.
`editing_one_word_of_a_full_page_keeps_the_lines_and_the_buttons` checks both faults at
800x512 and 1440x900 and fails without either fix.

Both faults are also in 0.1.16 and in 0.1.17 for Linux and macOS.

## Full check

[verify.log](verify.log): `cargo xtask verify` on Windows before the build commit.

## Qualification

The installer is built from the commit that contains this page, so its results are added
after publication.
