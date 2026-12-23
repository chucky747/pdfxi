# Organize pages and combine files

Two windows over the page planner: **Organize Pages** rearranges the pages of one
document; **Combine Files** merges several PDFs into one
([T-0231](../../../evidence/ui/T-0231.md)).

## Organize Pages

Open **Organize** from the Tools panel or command. With no document the status is
"Open a document to organize". While the card is open, clicking a thumbnail in
the Pages panel feeds its selection: plain click replaces, Ctrl toggles, Shift
fills from the nearest selected page. Outside the card the same click navigates.

| Button | Effect |
| --- | --- |
| Rotate left / right | Rotates the selected pages |
| Delete | Removes the selected pages. If you delete a page through the Page menu, the other selected pages stay selected |
| Move up / down | Reorders the selection |
| Extract selected | Writes the selected pages to a new PDF and opens it |
| Split each page | Writes one PDF per page |

Extract and Split only create new files, beside the document. If a name such as
`report-page-2.pdf` is taken or open, a free number is added, as in
`report-page-2 (2).pdf`; a split gives every page the same number. If a split
fails, the files it had created are removed.

## Combine Files

Add files with the native multi-select (PDFs only), remove rows, choose an output
path, then press **Combine**. The suggested name is `combined.pdf` or a free
numbered name such as `combined (2).pdf`. Combine only creates new files.
If the name is now in use, choose another name; even an input named
`combined.pdf` is never replaced. It reads each source as a
document, appends the remaining documents to the first, writes the result, and
reopens it with the merged page count. Fewer than two sources is a typed error
that writes nothing.

## How changes are written

A page plan rebuilds the page tree with fresh object numbers, so it is a full
rewrite and commits through `DocumentSession::edit_full`. The tab becomes dirty
and Save/Save As work, but the rewrite clears undo history: undo does not cross
that boundary ([ADR 0010](../../../decisions/0010-document-session-and-write-path.md)).

## Limits

- No pointer-drag reorder; use Move up/down. Blank pages are added in the
  [Pages panel](../pages-panel.md), not here.
- Combine accepts PDFs only; images are not converted into the merge list.
- Extracted and split files are new tabs; the source is left unchanged.
- Page operations clear undo at the full-rewrite boundary.

[Evidence: T-0231](../../../evidence/ui/T-0231.md) ·
[Pages panel](../pages-panel.md) ·
[Open, save, and print](../open-save-print.md)
