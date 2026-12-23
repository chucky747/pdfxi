# Search

Search runs over the extracted text of the **open document**. It does not search
the library, other tabs, or placeholder text.

## Options

| Option | Effect |
|---|---|
| Match case | Makes the search case-sensitive; off by default |
| Whole word | Matches only whole words instead of substrings |

## Moving through matches

- **Next** and **Previous** move through matches in document order.
- <kbd>F3</kbd> repeats Next; <kbd>Shift</kbd>+<kbd>F3</kbd> repeats Previous.
- The canvas scrolls to the match and draws per-span highlight boxes over the
  matched text.

The result list is capped at **10,000** matches. When the cap is reached, the
count is shown with a **+** to say that more matches exist; the list is not
silently truncated to look complete.

## Progressive extraction

Text extraction is progressive for large files:

- the first 8 pages are indexed when the document opens;
- two more pages are indexed per frame after that.

The remaining pages are read without any input from you. Until the last one is
read, Find shows **Searching…**, or for example **1 of 3, searching…** when it
already has matches. **No matches** appears only after every page was read. If
the text of some pages could not be read, their number is shown, for example
**No matches, 2 unreadable pages**.

In a narrow window the Find bar shows icons and the short labels **Case** and
**Word**; hover over them for the full name.

Extraction is text only. A scanned page with no text layer produces no matches;
OCR is not part of the viewer's search path in this build.

## Limits

- No regular expressions, wildcards, or proximity operators.
- No replace, and no search-and-redact. Redaction is a separate, unavailable
  command in this build; see [Security](security.md).
- No cross-document or folder-wide search.
- No persistent search history.
- Because indexing is progressive, a match may appear after you start searching
  rather than at the instant you press Enter.

## Related pages

[Pages panel](pages-panel.md) · [Comments](comments.md) ·
[Desktop viewer](gui.md)
