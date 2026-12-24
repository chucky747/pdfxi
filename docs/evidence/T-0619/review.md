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
`pdfxi replace` did the same. Now the editor shows one row per line and only the changed
characters of a changed line are replaced. The glyphs and position numbers around them stay,
and so does every byte of the other lines. Columns stay in place, drawn as separate strings or
as one string with position numbers (`TJ`). When lines are added or removed, or a line gets too
long for the page, the block is written again: unchanged lines keep their glyphs, fonts,
spacing and colour and only move, and new lines take the spacing and colour of the line whose
place they take.

The first review (`1b75d06`) found three faults in the fix: `TJ` numbers of a changed line were
lost, a rebuild dropped letter spacing and scale, and a line feed was drawn as a space in the
replacement font. Tests that fail on that version:
`position_numbers_around_the_changed_word_stay`,
`a_rebuild_keeps_the_spacing_and_fonts_of_unchanged_lines`,
`a_line_feed_in_a_string_is_not_drawn_as_a_space_in_another_font`,
`a_removed_column_leaves_the_others_in_place`, `a_rebuild_keeps_the_colour_of_every_line` and
`edits_in_real_files_leave_the_other_lines_in_place`, which edits blocks on every page of the
browser, Excel and PowerPoint sample files. `pdfxi restyle` now also keeps the font of text that
contains a line feed.

An early check of the corrected code found four more faults, fixed with a test each:

- `pdfxi replace` counted words in another text model than it edits, so it failed on words that
  only a position number separates: `replace_finds_words_that_a_position_number_separates`.
- A font size of zero could write an infinite number:
  `a_zero_font_size_never_writes_an_infinite_number`. An edit with such a number is now refused.
- Text that continues after a rebuilt string started at the beginning of the line again:
  `a_rebuild_keeps_the_text_that_continues_after_it`. A second check found that mirrored text
  and runs out of order still moved it: `continued_text_keeps_its_place_in_unusual_lines`.
- A new text colour also coloured the text after the block:
  `a_new_colour_ends_with_its_block`.

BUG-231 (`my0oba9i-y-5fp6bl`), found in the same test: with long text the Edit PDF panel cut
off **Apply text** and its bottom buttons. The text box now comes first, scrolls inside, opens
at the clicked line, and the line about the selection is one row.
`editing_one_word_of_a_full_page_keeps_the_lines_and_the_buttons` checks both faults and the
clicked line at 800x512 and 1440x900.

### Visual check of the Edit PDF panel

Standard: [DESIGN.md](../../design/DESIGN.md), sections 3.7, 5, 6.7, 6.8, 6.12 and 8. Pictures of
the real viewer with a 49-line page, line 20 clicked:
[light 800x512](edit-text/text-light-800.png), [dark 800x512](edit-text/text-dark-800.png),
[light 1440x900](edit-text/text-light-1440.png), [dark 1440x900](edit-text/text-dark-1440.png).

| Item | Result |
| --- | --- |
| Apply text and all bottom buttons whole | Pass at both sizes |
| Card inside the page area, all edges and corners whole | Pass; at 800x512 the bottom edge was cut by 4 points before this check |
| Clicked line in view when the box opens | Pass, line 20 is in the middle |
| One left edge, even spacing (5.1, 6.8) | Pass |
| Long text wraps or ends with an ellipsis, never cut | Pass; the selection line ends with an ellipsis |
| Contrast in light and dark (3.7) | Pass |
| Scroll bars (6.12) | Pass; the box and the card each have one, side by side |
| Reading comfort | Limit: at 800x512 the box shows four lines at a time |

BUG-232 (`my0twvfi-1u-0vwwfi`), hands-on case 9: a long path squeezed **Remove** in Combine until
its label broke letter by letter. Convert had the same row. `chosen_file_row` in
`shell/widgets.rs` now draws both: the button takes its room first, then the file name and its
folder, each shortened with an ellipsis. `a_long_file_path_leaves_the_remove_button_whole` checks
and presses it in both cards at three window sizes. The old pictures used short paths, so they
did not show the fault.

Standard: [DESIGN.md](../../design/DESIGN.md), sections 3.7, 5.1, 6.2, 6.8 and 8. Pictures:
[light 640](file-rows/light-640.png), [dark 640](file-rows/dark-640.png),
[light 800](file-rows/light-800.png), [dark 800](file-rows/dark-800.png),
[light 1200](file-rows/light-1200.png), [dark 1200](file-rows/dark-1200.png).

| Item | Result |
| --- | --- |
| Remove whole on one line and clear of the scroll bar | Pass |
| Names and buttons on straight edges, even spacing | Pass |
| File name easy to find, folder weaker | Pass |
| Contrast in light and dark | Pass |
| Long folder shortened, whole path on hover | Shortening pass by test; the hover text is checked in the installed app |

BUG-233 (`my0twxft-1x-0dr3dz`), hands-on case 10: **Cancel** in the password question was shown as
a red error with Diagnose. It is now a normal status line, "... was not opened: it needs a
password". `encrypted_document_asks_for_a_password_and_cancel_opens_no_tab` checks it; a wrong
password still shows its message.

Standard: [DESIGN.md](../../design/DESIGN.md), sections 3.7, 6.2 and 8. Pictures after Cancel:
[light 800](password-cancel/light-800-cancelled.png),
[dark 800](password-cancel/dark-800-cancelled.png),
[light 1200](password-cancel/light-1200-cancelled.png),
[dark 1200](password-cancel/dark-1200-cancelled.png). After a wrong password:
[light 800](password-cancel/light-800-wrong.png), [dark 800](password-cancel/dark-800-wrong.png),
[light 1200](password-cancel/light-1200-wrong.png),
[dark 1200](password-cancel/dark-1200-wrong.png).

| Item | Result |
| --- | --- |
| After Cancel no error banner, no Diagnose, no red text | Pass |
| The status line names the file and the reason, whole in one line | Pass |
| The start page is usable again | Pass |
| A wrong password is still named in the question, in red | Pass |
| Contrast in light and dark | Pass |

BUG-234 (`my0vvjtw-24-d2b5eh`), hands-on case 13: after the window was made smaller, the active
tab could be outside the tab strip. The strip now brings it back whenever its own width or the
width of the tabs changes; the wheel still scrolls it.
`active_tab_stays_visible_when_the_window_shrinks` fails on the old code.

Standard: [DESIGN.md](../../design/DESIGN.md), sections 3.7 and 6.3. Pictures of four tabs in a
strip that was not scrolled before: [light 800](tab-strip/light-800.png),
[dark 800](tab-strip/dark-800.png). The red message is there because the made-up files do not
exist.

| Item | Result |
| --- | --- |
| Active tab whole, with its outline and close button | Pass |
| Long names end with an ellipsis | Pass |
| Tabs clear of the title and the buttons on the right | Pass |
| Contrast in light and dark | Pass |

BUG-235 (`my0w0p9u-26-n7xx5t`), hands-on case 13: at 800x512 the list in Combine and Convert was
about 110 points high. The space kept free for one button was too large, so the list is now 70
points higher. `a_long_file_path_leaves_the_remove_button_whole` checks that two files are in
view above the main button; it fails on the old height of either card. Pictures: the 800 point
ones of BUG-232 and Convert in [light 800](file-rows/light-800-convert.png),
[dark 800](file-rows/dark-800-convert.png), [light 1200](file-rows/light-1200-convert.png) and
[dark 1200](file-rows/dark-1200-convert.png). Convert now also shows the folder of each file.

| Item | Result |
| --- | --- |
| Two chosen files in view at 800x512 | Pass in Combine and in Convert |
| Main button and card edges whole, scroll bar clear of Remove | Pass in both |
| Output and its button below the fold | Limit: they need the scroll bar at 800x512 |

Not changed from case 13: the Print question scrolls at 800x512 and shows its scroll bar, and
Combine and Convert keep the chosen files when they are closed and opened again.

BUG-236 (`my0whnfm-2i-byjnqx`), hands-on case 14: in the App log every column was a few letters
wide, so words were broken letter by letter. Only the message wraps now and it gets the width
the other columns leave; without room for five columns each entry is one wrapped line, which also
shows whether it is selected. Warnings had orange text with too little contrast in the light
theme; they now use the normal text colour, also in Fill & Sign.
`app_log_rows_are_never_broken_into_letters` checks three window sizes, and that the area is
always shown, and fails on the old code.

Standard: [DESIGN.md](../../design/DESIGN.md), sections 3.7, 5.1, 6.8 and 8. Pictures in
[app-log](app-log/), each in light and dark: all entries at rest (`*-1280-rest.png`,
`*-800-rest.png`), a selected warning (`*-1280-selected.png`, `*-800-selected.png`), only errors
with Diagnose (`*-1280-error.png`, `*-800-error.png`), and a warning in Fill & Sign
(`*-800-form.png`).

| Item | Result |
| --- | --- |
| Time, level and area whole on one line, in both layouts | Pass |
| Message uses the free width and wraps between words | Pass |
| Columns aligned, Diagnose clear of the scroll bar | Pass |
| Selected entry visible in both layouts | Pass |
| Contrast in light and dark: warning at rest and selected, error, Fill & Sign warning | Pass |
| Diagnose whole and in view for an error at 800x512 | Pass |
| Reading comfort | Limit: at 800x512 about two entries fit above the buttons |

BUG-230 and BUG-231 are also in 0.1.16 and in 0.1.17 for Linux and macOS. BUG-232 to
BUG-236 were not checked there.

## Full check

[verify.log](verify.log): `cargo xtask verify` on Windows before the build commit.

## Qualification

The installer is built from the commit that contains this page, so its results are added
after publication.
