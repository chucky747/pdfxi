# Edit PDF

**Edit PDF** changes objects on an existing page: move, resize, delete, replace
text in place, and add text or images. It edits the open document; it does not
create new PDFs. The tool is backed by `pdfxi-edit::content_edit` and the UI in
`crates/pdfxi-app/src/shell/edit_tool.rs` ([T-0264](../../../evidence/ui/T-0264.md)).

## Getting there

Activate **Tools - Edit PDF** (the `EditDocument` command) with a document open.
The status becomes `Edit PDF: click an object`; dispatching again closes the tool.
Where the Tools row is capability-gated, the Edit command and the tool's launch
route reach the same state.

## Selecting an object

- Click an object to select the topmost item whose bounding box contains the
  point. The card shows its kind, page, and rectangle.
- Click text to select it, then choose **Edit text**; double-clicking the text
  does the same. The card opens a prefilled editor for the block.
- Click empty space to clear the selection (`Edit PDF: no object at that point`).
- A selection rectangle with four corner handles is drawn over the page raster.

## Edits

| Action | How | Effect |
| --- | --- | --- |
| Move | Drag the selection | Object moves by the PDF-space delta |
| Resize | Drag a corner handle | Text blocks reflow at the new width with the same font size; images scale about the lower-left origin |
| Delete | Press Delete | Object removed; selection cleared |
| Change words | Select text, choose **Edit text** (or double-click), edit the text, then **Apply text** | The block extends toward the page edge so added words stay on the line; it wraps only at the page edge. The original font is reused when it can encode the new words |
| Add text | Type text, then place | New text box at a clamped 220x28 pt box |
| Add image | Add image, pick PNG/JPEG, then click to place | Image at a 120x120 pt box |
| Recognize text | Select the scanned page, choose **Recognize text**, then **Add searchable text** or **Make page editable** | OCR runs on the page at 300 DPI; searchable adds invisible text over the scan, editable replaces the scan with real text |

## Recognize text (OCR)

A scanned page is a single image, so **Edit text** cannot target individual
words. Select the page and choose **Recognize text** to run the Windows OCR
engine on it. Two outcomes are offered:

- **Add searchable text** keeps the scan and appends an invisible text layer at
  each recognized word. Find, search and copy work; the page still looks like
  the scan and Edit PDF still selects the image.
- **Make page editable** replaces the page content with real text at the
  recognized positions and removes the image from the page. The words become
  ordinary text blocks: click one, choose **Edit text**, and change it. The
  bundled Courier Prime face is embedded, so the result is editable but is not
  a pixel-perfect recreation of the scan.

Both actions cover the selected page, or the current page when nothing is
selected, and are one undoable edit. Save to keep the result.

## How changes are written

Each edit clones the document, applies the matching `content_edit` operation,
and commits through `DocumentSession::edit`, followed by the standard post-edit
refresh. It is one incremental revision, so Undo/Redo covers it. Read-only tabs
and documents whose permissions deny modification are refused before any change.
Save to write the edits to disk ([Open, save, and print](../open-save-print.md)).

## Limits

- No font picker, size, or colour control; text replacement keeps the object's
  existing styling. A simple font that cannot encode the replacement falls back
  to the bundled Courier Prime face.
- Standard-14 fonts without a `/Widths` array use a half-em advance for hit
  testing and reflow; the text stays in its original font, but exact glyph
  advances may differ until the font is embedded.
- Resizing a text block changes its wrap width and reflows the same words; the
  font size does not change. A vertical-only drag has no extra effect. Images
  still scale from their lower-left corner.
- Edited text extends to the page's right edge. A block in a narrow column can
  therefore grow past the column; resize it afterwards to restore the column
  width.
- No multi-select, grouping, z-order control, snapping, or alignment guides.
- Object ids are positional; deleting a block renumbers later blocks, so the
  selection is cleared after a delete.
- Image replacement in place is not offered: delete the old image, then add one.
- OCR uses the Windows.Media.Ocr engine through PowerShell. It covers one page
  per action, has no deskew or rotation detection, and follows the Windows OCR
  language profile. Editable mode substitutes the bundled font and approximates
  the original glyph positions; decorative or multi-column layouts may reflow.

[Evidence: T-0264](../../../evidence/ui/T-0264.md), [T-0388](../../../evidence/app/T-0388.md) ·
[Desktop viewer](../gui.md) · [Security](../security.md)
