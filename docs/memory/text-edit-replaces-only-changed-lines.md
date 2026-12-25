---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"text-edit-replaces-only-changed-lines","title":"Text edit replaces changed lines; one row each","tags":["edit","text","ui"],"kind":"lesson","updated":"2026-12-25","verified":"2026-12-25","sources":["crates/pdfxi-edit/src/content_edit.rs","crates/pdfxi-app/src/shell/edit_tool.rs","crates/pdfxi-cli/src/replace.rs"],"claims":[{"id":"text-edit-replaces-only-changed-lines","type":"tested-lesson","status":"active","evidence":["crates/pdfxi-edit/src/content_edit.rs"]},{"id":"apply-button-before-long-text","type":"tested-lesson","status":"active","evidence":["crates/pdfxi-app/src/shell/edit_tool.rs"]},{"id":"count-in-the-edited-text-model","type":"tested-lesson","status":"active","evidence":["crates/pdfxi-cli/src/replace.rs"]}]}
---

BUG-230: changing one word joined all 49 lines of a page. The editor filled its box with the
block's words joined by spaces, and the edit wrote the whole block again with one font in black.
No word was lost, so a check of the words alone passed. Compare the lines too.

Fill the editor from `TextBlock::text`, one row per line. Replace only the changed characters of
a changed line. `TJ` numbers around them stay, and a column gap absorbs the change in width.
Rebuild the block only when lines are added or removed or a changed line no longer fits the page.
A rebuild keeps the glyphs, fonts, spacing and colour of unchanged lines.

A rebuild must leave the page state as it found it. Put back the fill colour, and put the text
position back with `[n] TJ`: `Tm` alone also moves text that continues without a `Td`. Refuse
numbers that are not finite; a font size of zero makes them. Test on real files (browser, Excel,
PowerPoint), because short made-up content has no `TJ` numbers, spacing or continued text.

A `TJ` gap of 200 or more reads as a space in the edit model, but `Document::page_text` ignores
it. Count matches in the model that is edited, or a replacement looks like a failure.

BUG-231: a long text pushed Apply text out of the panel. Put the button before the text box and
let the box scroll inside. Test the panel with a full page of text at 800x512.

Shipped in Windows 0.1.18 (published 2026-12-25) after independent Reviewer ACCEPT; later parsing of indirect `/W` widths with a bounded budget changed no part of this rule.
