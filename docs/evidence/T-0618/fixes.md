# Four faults found while testing the Linux package

Cards: BUG-224 (`my078tey-o8-2yah8w`), BUG-225 (`my07uoqt-ob-oav4x2`), BUG-226
(`my08rmyd-om-om8lxw`) and BUG-227 (`my0c6rf2-qe-nl1suh`). The first three are also in the
released Windows 0.1.16; BUG-227 was not tried there.

## BUG-225: Redact said "clean" and left the text in the file

Seen on Linux Mint with a PDF from `pdfxi create text`: one line selected, Redact pressed,
status "Redacted 32 area(s) on 1 page(s); verification: clean". The text of the new file
was identical to the original. Three causes:

| Cause | Fix |
|---|---|
| A standard font without `/Widths` was measured as zero wide. Every letter sat at the start of its line, so no mark touched it. | `FontInfo::width_of_code` uses the real widths of the standard font. The tables cover the whole WinAnsi range; the values come from the metric-compatible URW font files on Mint, and the four older tables match them exactly. |
| The check compared the selection letter for letter. A selection longer than one line never matched, because the line break differs, and "not found" was reported as clean. | `verify_redaction` ignores line breaks. The viewer also asks PDFium whether a character is left in the marked area, and writes no file if so. |
| A finished selection counted as a drag still going on. Pressing the button stretched it to the text behind the card: one line became 32 areas. | `SelectionModel::is_dragging` is true only from the press on the page to the release, and only then may the selection move. |

| Test | Proves |
|---|---|
| `a_word_in_a_font_without_widths_is_removed_and_nothing_else` | 17 font names, line with accents and curly quotes: PDFium reads exactly the other words afterwards |
| `words_on_two_lines_that_were_not_removed_are_reported` | a two-line selection that is still there is found |
| `a_copy_with_text_left_in_the_marked_area_is_refused` | the check of the place itself |
| `pressing_redact_removes_the_selected_line_and_no_other` | the whole action in the window. Fails without the first fix ("No file was written") and without the third ("selection line 04 was lost") |

The blue frame of Edit PDF used the same widths; it was too wide for such text and now fits.

Limit, not changed: selecting part of a line highlights, and removes, the whole run of
text it belongs to.

## BUG-224: the Find button did not let you type

The Tools search field read its own response in the frame of any click, so egui took the
keyboard away from the search bar that the click had just opened. It is skipped in a frame
with a click. `clicking_the_find_button_focuses_the_query_field` fails without the fix.

## BUG-226: shortcuts were lost when the window was slow

On Mint under heavy load Ctrl+S saved 0 of 20 times. The viewer asked which modifier keys
were down when the frame was drawn. In a slow frame they are already up again, so Ctrl+S
did nothing and Ctrl+F counted as a plain F, which picks the form tool. Every shortcut now
uses the modifiers stored with its own key press (`keyboard::presses`). The same mistake was
fixed for Shift+Enter in Find, Shift+Tab in questions, the presentation keys, and Ctrl or
Shift clicks on thumbnails. `a_shortcut_released_before_the_frame_still_works` fails without
the fix ("Ctrl+F opens Find").

## BUG-227: Edit text could not be applied when the window was slow

Seen with the real mouse in the package built from `3f775ac`: a click in the "Replace text"
box cleared the page selection, and Apply text answered "Select a text object first". A slow
frame holds a press and its release together. The release is always passed to the page tools,
so that a drag can end anywhere, and the press went along with it although the pointer was
over the card. The press now counts only when the page owns the pointer. The comment
selection had the same fault. Also, a quick click on an object left a drag open that followed
the bare pointer; it is closed now.

| Test | Fails without the fix |
|---|---|
| `edit_text_is_applied_when_clicks_fit_in_one_frame` | "a click on the card keeps the page selection" |
| `a_quick_click_on_a_window_keeps_the_selected_comment` | the comment is no longer selected |
| `a_quick_click_on_an_object_leaves_no_drag_open` | "drag open" |

Not changed: after Edit text, the box must be clicked once before typing.

## macOS test run

The test suite ran in the macOS 14.8.9 VM on the commit before these fixes: 5,934 passed,
5 failed. Four failures were evidence documents missing from the copied source folder. The
fifth was a test that expected the window buttons to change to the Mac style, which is
already the default on a Mac; it now starts from the other style.

## Check

[verify.log](verify.log): `cargo xtask verify` on Windows with these changes, exit 0.
