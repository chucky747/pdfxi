---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"selected-area-one-rule","title":"Redact letters by origin; one function gives area","tags":["selection","redaction","ui","testing"],"kind":"lesson","updated":"2026-12-25","verified":"2026-12-25","sources":["crates/pdfxi-app/src/selection.rs","crates/pdfxi-edit/src/redact_document.rs","docs/evidence/T-0619/review.md"],"claims":[{"id":"selected-area-one-rule","type":"tested-lesson","status":"active","evidence":["docs/evidence/T-0619/review.md"]}]}
---

BUG-237: selecting one word redacted its whole line, because every tool used one box for each line.

- What is painted: ask `SelectionModel::selected_areas`. Highlight and the page share it.
- Which text Redact removes: `selected_letters`, matched by glyph origin (`PageLetters::takes`). Do
  not decide this with rectangles: boxes overlap in slanted text, tight lines, kerning and ligatures.
- Which pixels, comments and fields go: `covering_areas`, slightly larger than the words, never
  smaller, or the rim of scanned letters stays.

- Proof: compare the copy with the original letter by letter (`check_letters`). Looking only for the
  selected letters at their old places misses letters that moved.
  When exact removal fails that proof, remove whole text operators (`whole_runs`) and compare again.
- `/ActualText`: PDFium reports the replacement letters all at one place; they go as a whole.
- A content stream can belong to several pages: never write one page's content into a shared one.

A redaction test must check that everything else is still there, not only that the secret is gone.
A one-letter secret is always refused, because the letter also occurs in the PDF commands.

An open PDF adds a page bar, about 44 points less for cards. Test and draw small windows with a
PDF open.

Shipped in Windows 0.1.18 (published 2026-12-25) after independent Reviewer ACCEPT; later changes to the redaction engine kept the rule (registered encodings, rare filters, unreadable drawings fail closed).
