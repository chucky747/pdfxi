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

Limit: `pdfxi text` prints a line added in the editor and the next line as one row. On the page and
in the editor they are separate.

BUG-231 (`my0oba9i-y-5fp6bl`), found in the same test: with long text the Edit PDF panel cut
off **Apply text** and its bottom buttons. The text box now comes first, scrolls inside, opens
at the clicked line, and the line about the selection is one row.
`editing_one_word_of_a_full_page_keeps_the_lines_and_the_buttons` checks both faults and the
clicked line at 800x512 and 1440x900.

### Visual check of the Edit PDF panel (BUG-230 and BUG-231)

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
| One row per line in the box (BUG-230) | Pass |
| Reading comfort | Limit: at 800x512 the box shows about eight lines at a time |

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
`active_tab_stays_visible_when_the_window_shrinks` fails on the old code, and
`active_tab_stays_visible_when_its_name_gets_longer` covers a longer name after Save as. That case
passes on the old code too: tabs that do not all fit get fixed widths, whatever their names are.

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
points higher. The hands-on test of the second candidate found that the page bar of an open PDF
takes that room again, so a card now also uses the free space below it when the window is short.
`a_long_file_path_leaves_the_remove_button_whole` checks, with a PDF open, that two files are in
view above the main button; it fails on the old height of either card. Pictures: Combine in
[light 800](file-rows/light-800.png), [dark 800](file-rows/dark-800.png), Convert in [light 800](file-rows/light-800-convert.png),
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
The hands-on test of the second candidate found that with a PDF open only one line of the list was
in view, so a wrapped entry was cut off. The five buttons now share one row and the card uses the
free space below it. `app_log_rows_are_never_broken_into_letters` opens a PDF, checks three window
sizes, that the area is always shown and that a wrapped entry is whole above the buttons, and
fails on the old code.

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
| Selected entry visible in both layouts | Pass: one outline in a small window, an outline around each cell in the wide table |
| Contrast in light and dark: warning at rest and selected, error, Fill & Sign warning | Pass |
| Diagnose whole and in view for an error at 800x512 | Pass |
| Reading comfort | Pass: at 800x512 with a PDF open three to four entries fit above the buttons |

BUG-237 (`my12eflm-2x-rrl694`), hands-on case N5 of the second candidate: selecting one word in
Redact marked and removed the whole line. The PDF engine reports the place of every letter, but
PDFXI kept one box for each line and spread the letters evenly in it. Every letter now keeps its
place, and one function gives the area of a selection to the page, to Highlight, Underline,
Strikeout and Squiggly; Find uses the same places. The pointer selects up to the nearest end of a
letter, and never half of a ligature.

An early review showed that no rectangle can tell the letters of slanted text or overlapping lines
apart. Redact now names each letter by the point where the PDF places it, and removes the glyphs at
those points. A rectangle slightly larger than the words is used only for pictures, comments, links
and fields. A second early review showed that fonts with unusual widths could still slip through, so
the copy is now compared with the original letter by letter: every letter in it must be an
unselected one at its own place. If exact removal does not pass, the whole text operators around the
selection are removed and the copy is compared again; if that fails too, no file is written. Other
letters that went are counted and reported. Replacement text of tagged PDFs goes with its letters,
and a word left in text for screen readers is refused,
also when a drawing that could hold it cannot be read (such as one stored with `LZWDecode`). Raised text (`Ts`) is measured at its height, and widths stored as separate objects are
read. A content stream that another page also draws is no longer overwritten; before, the text of
one page could appear on the other. Other pages that change with a shared form or picture are named.

`one_selected_word_is_marked_highlighted_and_redacted_alone` drags over four words
in each of sixteen cases (text running right, up, down and left on pages turned by 0, 90, 180 and
270 degrees), checks the marked area, redacts it, and checks with the PDF engine that only that
word is gone. `letters_are_told_apart_where_their_boxes_overlap` does so for text slanted by 20, 45
and 70 degrees, skewed text, 14 point text on lines 5 points apart, raised and kerned letters, text
drawn twice and a ligature. `a_scanned_word_loses_all_its_pixels` checks the drawn copy of a scanned
page. `two_byte_fonts_are_redacted_exactly_or_as_a_whole` covers separate widths and vertical writing,
`text_with_unknown_widths_is_removed_as_a_whole` the second attempt,
`a_copy_must_match_the_page_without_the_selected_letters` the comparison,
`a_shared_form_in_a_comment_is_reported`, `replacement_text_goes_with_its_letters` and `a_word_left_for_screen_readers_is_refused` tagged PDFs,
`shared_page_content_is_kept_or_reported` shared streams and forms. `find_marks_the_letters_it_found` does the same for Find.

Standard: [DESIGN.md](../../design/DESIGN.md), sections 3 and 7. Pictures in [word](word/): a
selected and a highlighted word in light and dark, on an upright (`*-0-*`) and a turned page
(`*-90-*`).

| Item | Result |
| --- | --- |
| Mark covers the whole word, descenders included | Pass |
| Letters, spaces and lines beside the word stay free | Pass |
| Even height along the line | Pass on upright text |
| Messages after redacting ([light](word/light-0-redacted.png), [dark](word/dark-0-redacted.png)) | Pass: whole sentences, wrapped inside the card |
| Scanned word larger than its hidden text | Limit: PDFXI cannot see this; the card and the release notes say to look at the copy |
| Slanted text | Limit: selection and highlight are drawn as upright boxes; Redact is exact |
| Text readable through selection and highlight, light and dark | Pass |

BUG-240 (`my15qiaa-3s-9q5joj`), found while reworking BUG-237: Redact wrote a page into a content
stream that another page also drew, could lose the content of a page that lists one stream twice,
and deleted the fonts and drawings of a removed field or stamp although other pages used them.
`shared_page_content_is_kept_or_reported`, `removing_a_field_keeps_the_font_it_shares`,
`removing_a_field_keeps_a_drawing_all_fields_share`,
`removing_a_stamp_keeps_the_same_stamp_on_another_page` and
`removing_a_stamp_keeps_a_drawing_with_the_name_p` cover this.

BUG-238 (`my12g0p3-30-vv9mdo`): when the selected text also stands elsewhere, no copy is written,
as before. The message now says so in plain words, names the pages and tells what to do. It no
longer repeats the selected text, which also went to the status line. The check itself is
unchanged. `a_repeated_word_is_refused_in_plain_words` covers both outcomes. The hands-on test of the
third candidate showed that the message stood below the visible part of the card. After either button
is pressed, the card now scrolls to its message, also to "Redacted copy saved to" and the notices
with it. `the_message_after_redacting_is_in_view` presses both buttons at three window sizes and
fails without this.

Standard: [DESIGN.md](../../design/DESIGN.md), sections 3.7, 5.1, 6.2 and 8. Pictures after a
refusal: [light 1280](refused/light-1280.png), [dark 1280](refused/dark-1280.png),
[light 800](refused/light-800.png), [dark 800](refused/dark-800.png).

| Item | Result |
| --- | --- |
| Whole message in view after the press, at every size | Pass |
| Says what is wrong, where, that no file was written, and what to do | Pass |
| Wraps between words, clear of the scroll bar and the buttons | Pass |
| Buttons whole and in view | Pass |
| Contrast in light and dark | Pass |
| Status line | Limit: shortened at 800x512; the card has the whole message |

BUG-239 (`my12g2b1-32-zypjn1`), hands-on case N6: when the window shrinks and Tools or Pages stops
being docked, the open card stays in front of it; opening Tools by hand still brings it to the
front. `shrinking_the_window_keeps_an_open_card_in_front` checks both.

Standard: [DESIGN.md](../../design/DESIGN.md), sections 3.7 and 6.8. Pictures of the installed third
candidate after its window was made smaller with the App log open:
[light](card-front/light-800.png), [dark](card-front/dark-800.png).

| Item | Result |
| --- | --- |
| Card in front of Pages and Tools, nothing covers it | Pass |
| Title, close button and all five buttons whole | Pass |
| Edge of the card easy to see against the panels behind it | Pass |
| Contrast in light and dark | Pass |

BUG-230, BUG-231, BUG-237 and BUG-238 are also in 0.1.16 and in 0.1.17 for Linux and macOS.
BUG-232 to BUG-236 and BUG-239 were not checked there.

## Release checks

The first release-check runs of `9c0a30b` stopped at the `ci` step for reasons outside the
product. One run found no installed viewer for the screen-reader smoke, because the install
test before it ends with the silent uninstall; restoring the owner's 0.1.16 backup fixed the
setup. The next two runs failed the smoke journey `bug-003-auto-ocr` at step 6. That step
waited a fixed 1.2 s after clicking Edit text and then looked for the transient
"Recognizing ... Cancel" state. Automatic OCR now finishes inside that delay: the failure
picture shows "6 words on page 1: page made editable" and the inline editor. Step 6 now also
accepts the finished state (`recognizing|Cancel|page made editable`); the journey still fails
when automatic OCR does not start, and step 7 still requires the inline editor. The unit test
`ocr_progress_label_reports_rendering_then_recognizing` and the Cancel test cover the progress
label and the Cancel button. No program code changed.

After publication, full checks of this final evidence page (no program file changed since
`9196a00`) met timing tests failing under the parallel test load on this loaded machine
(another project's CPU benchmark was running): `storage_scan_runs_off_the_ui_thread_in_one_job`
saw no worker start within its 500 ms wait and `drop_after_a_clean_close_does_not_wait_for_ocr_twice`
measured 344.95 ms and 496.85 ms against its 200 ms bound, and in another run
`event_stream_yields_events_then_reports_the_idle_timeout` (pdfxi-assistant) missed its
150 ms idle timeout against a 700 ms server delay. Each passes alone. The run recorded in
`verify.log` passed all tests with `RUST_TEST_THREADS=6`, leaving headroom on the loaded
machine; no program file changed.

## Full check

[verify.log](verify.log): `cargo xtask verify` on Windows before the build commit.

## Qualification

Independent Reviewer verdict on `9196a00`: `journey bug-003-auto-ocr: ACCEPT` and
`QUALIFICATION 9196a00: ACCEPT`, no blocking defect. Owner approval, 2026-12-24: "Yes
approved." to tag `v0.1.18` and publish commit
`9196a004863de8cd88190c1d38e70fba789c2a54`, installer SHA-256
`ac09421bc347b9b36e087d111769b406433b33f85e19cb9373b13058eee41630`, manifest SHA-256
`c948dbb0a4cb38a279f6fcdc3460c1d5b142e10a73a2c5a0fb0660818b2f67bc`, signing `NotSigned`.
The record is [qualification.json](qualification.json): windows, fuzz, ci, legal,
reproducible `PASS`, skips 0, review `ACCEPT`.

Published on 2026-12-25T00:07:53Z: <https://github.com/chucky747/pdfxi/releases/tag/v0.1.18>,
release ID 496741495, not a draft, not a prerelease. Tag `v0.1.18` is the annotated tag object
`dee5bb873bd4e36c2fd5a707e12901fd180c6682`, peeled to
`9196a004863de8cd88190c1d38e70fba789c2a54`, which was `origin/main` at publication. The
release has exactly three assets and no archive:

| Asset | Bytes | SHA-256 |
| --- | --- | --- |
| `pdfxi-setup-0.1.18-windows-x86_64.exe` | 13,086,772 | `ac09421bc347b9b36e087d111769b406433b33f85e19cb9373b13058eee41630` |
| `pdfxi-setup-0.1.18-windows-x86_64.exe.sha256` | 104 | `65e2839bbcf56ebc86e7d73c0045a881f125d0b4e6ef257a5aa4897b05b0f389` |
| `manifest.json` | 32,187 | `c948dbb0a4cb38a279f6fcdc3460c1d5b142e10a73a2c5a0fb0660818b2f67bc` |

Commands, each exit 0 on the approved commit and candidate
`target/integration/T0619-9196a00-B`:

- `scripts/publish.ps1 -Mode DryRun ...` - `DRY RUN: draft missing for v0.1.18; would create
  draft and upload 3 named assets; no writes` (`T0619-9196a00-publish-dryrun.log`).
- `scripts/publish.ps1 -Mode Draft ...` - `DRAFT VERIFIED tag=v0.1.18 id=496741495 assets=3`
  (`T0619-9196a00-publish-draft.log`).
- `scripts/publish.ps1 -Mode Publish ...` - printed
  <https://github.com/chucky747/pdfxi/releases/tag/v0.1.18>
  (`T0619-9196a00-publish-publish.log`).

After publication the three assets were downloaded without signing in (anonymous HTTPS from
the release URL and the public API, HTTP 200). Their computed SHA-256 values equal the table
above, the downloaded installer and manifest are byte-identical to the tested candidate (the
same hashes), the `.sha256` file names the installer and its digest, and the release notes
body equals `docs/releases/0.1.18.md`. The approved installer was installed by the
human-tester round Q1 (its hash checked in the log) and remains installed on this computer as
0.1.18; the installed `pdfxi.exe` SHA-256 is
`5685486844f852b0e5cc4c4f5d41ad27794247ac87e95a69bdc387e000f75c8f`, the value in the approved
manifest.

Limits stay as stated above: `NotSigned`; setup tested with `TEMP`/`TMP` redirected; uninstall
through Windows Settings not tested; one Windows 11 x64 computer. This evidence page and
`qualification.json` are committed after publication; the tag and assets stay on the approved
commit and unchanged.
