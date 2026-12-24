---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"text-edit-replaces-only-changed-lines","title":"A text edit replaces only the changed line, and the editor shows one row per line","tags":["edit","text","ui"],"kind":"lesson","updated":"2026-12-23","verified":"2026-12-23","sources":["crates/pdfxi-edit/src/content_edit.rs","crates/pdfxi-app/src/shell/edit_tool.rs"],"claims":[{"id":"text-edit-replaces-only-changed-lines","type":"tested-lesson","status":"active","evidence":["crates/pdfxi-edit/src/content_edit.rs"]},{"id":"apply-button-before-long-text","type":"tested-lesson","status":"active","evidence":["crates/pdfxi-app/src/shell/edit_tool.rs"]}]}
---

BUG-230: changing one word joined all 49 lines of a page. The editor filled its box with the
block's words joined by spaces, and the edit wrote the whole block again with one font in black.
No word was lost, so a check of the words alone passed. Compare the lines too.

Fill the editor from `TextBlock::text`, one row per line. Replace only the string of a changed
line. Rebuild the block, with its line breaks, only when lines are added or removed or a changed
line no longer fits the page.

BUG-231: a long text pushed Apply text out of the panel. Put the button before the text box and
let the box scroll inside. Test the panel with a full page of text at 800x512.
