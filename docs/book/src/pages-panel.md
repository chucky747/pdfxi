# Pages panel

The pages panel shows the pages of the document on the left of the canvas. It
navigates, and its page menu makes small page changes.

## Thumbnails

- Thumbnails are **real page renders** produced by PDFium, not placeholders or a
  fixed icon. They reflect the page content of the open document.
- The panel can be shown as a **list** or a **grid**.
- Selecting a thumbnail navigates the canvas to that page.

## What the panel does

| Action | Available |
|---|---|
| Show page thumbnails | Yes |
| Switch list / grid view | Yes |
| Click a page to navigate | Yes |
| Add a blank page | Yes, with **Add page** |
| Insert, rotate, extract or delete the current page | Yes, in the page menu |
| Reorder pages, or change several at once | In [Organize Pages](tools/organize-and-combine.md) |

Rotation in the command bar rotates the **view**. It does not rotate the page in
the file, does not mark the document dirty, and does not change what Save writes.

## Limits

- The panel navigates only within the current document; it cannot move pages
  between documents.
- Thumbnail rendering is page work like any other render, so the cost grows with
  the document and the current zoom rather than being free.
- No page labels are edited and no page boxes are changed from this panel. Page
  box authoring belongs to [Authoring](authoring.md).

## Related pages

[Open, save, and print](open-save-print.md) · [Search](search.md) ·
[Desktop viewer](gui.md)
