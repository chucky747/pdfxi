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
- An **Edit text** click (the **Edit text** button, double-click, or an armed
  click) prefers a recognized text line at the point: the card reports
  `Text line N: ...` and a thin accent outline marks that line inside the block.
  The editor shows the whole block with one row per line on the page, and
  **Apply text** rewrites only the lines you changed.
- A normal click keeps the topmost-object order. After a searchable OCR layer is
  added, the page image remains selectable by an ordinary click so it can still
  be moved, resized or deleted; only the explicit Edit text action prefers the
  invisible text.
- On a genuinely image-only page, every ordinary click selects the page image.
  An **Edit text** action there starts OCR automatically (see below) instead of
  selecting the scan. This also works with nothing selected: the current page's
  centre is used, so no canvas click is needed. A page with existing content is
  never treated as a scan: text pages edit in place, and other content is
  refused with a status instead of being rewritten.
- Click empty space to clear the selection (`Edit PDF: no object at that point`).
- A selection rectangle with four corner handles is drawn over the page raster;
  an Edit text line hit adds the thin inset line outline inside it.

## Edits

| Action | How | Effect |
| --- | --- | --- |
| Move | Drag the selection | Object moves by the PDF-space delta |
| Resize | Drag a corner handle | Text blocks reflow at the new width with the same font size; images scale. The opposite corner stays in place |
| Replace image | Select an image, choose **Replace image**, pick PNG/JPEG | The new image fills the same place on the page, so a picture with other proportions is stretched |
| Delete | Press Delete | Object removed; selection cleared |
| Change words | Select text, choose **Edit text** (or double-click), edit the text, then **Apply text** | On a page with text the inline editor opens immediately. On a genuinely image-only page one editable OCR job runs first, with progress and **Cancel**, then the editor opens on the recognized (or nearest) line. A page that fails that content check keeps its content and reports `This page has content that OCR would replace. Use Make page editable to continue.` Lines you do not change stay exactly as they are, and so do columns and letter spacing. Added words stay on their line, which wraps only at the page edge. A new row in the editor is a new line on the page and the lines below it move down. The original font is reused when it can encode the new words |
| Add text | Type text, then place | New text box at a clamped 220x28 pt box |
| Add image | Add image, pick PNG/JPEG, then click to place | Image at a 120x120 pt box |
| Recognize text | Select the scanned page, choose **Recognize text**, then **Add searchable text** or **Make page editable** | OCR runs on the page at 300 DPI; searchable adds invisible text over the scan, editable replaces the scan with real text |

## Recognize text (OCR)

A scanned page is a single image, so **Edit text** cannot target individual
words until a text layer exists. Choosing **Edit text** (the button, a
double-click or an armed click) on a genuinely image-only page therefore starts
one bounded **editable** OCR job automatically. That gate is strict: the run
model must have no text block, the renderer (PDFium) must extract no
non-whitespace text, and the page content must paint only images — no
text-showing, path-painting or shading operator. A page that fails the content
check is left untouched and reports
`This page has content that OCR would replace. Use Make page editable to continue.`
Only the explicit **Recognize text** controls rewrite the page. With no object
selected the job targets the active tab's current page at its measured centre,
so the button is enough and no canvas click is required; a selected whole-page
scan uses that selection's centre instead.
The card shows `OCR page N: Rendering...` and then `Recognizing...` with a
**Cancel** button; **Edit text** and **Recognize text** are disabled until the
job ends. When the words arrive they are committed as one undoable edit and the
inline editor opens on the recognized line closest to the click, prefilled with
the whole text block. **Apply text** then writes the lines you changed. Pages that
already contain text (including a previous OCR layer) never start OCR: the
editor opens immediately. With no selection, a text-capable page instead arms
the next canvas click and reports `Edit PDF: click the text to edit`; no editor
opens and no OCR job starts.

The content check does not look inside a Form XObject, so a `Do` that paints a
form is refused automatically even when the form only paints an image. A page
whose content is a Form XObject therefore needs one explicit **Make page
editable** click, even for a real scan wrapped in a form.

**Recognize text** remains the explicit path for re-OCR or for a
searchable-only layer that must not replace the scan:

- **Add searchable text** keeps the scan and appends an invisible text layer at
  each recognized word. Find, search and copy work; the page still looks like
  the scan. An ordinary Edit PDF click still selects the image; an **Edit text**
  click selects the recognized line under the pointer for editing.
- **Make page editable** replaces the page content with real text at the
  recognized positions and removes the image from the page. The words become
  ordinary text blocks: click one, choose **Edit text**, and change it. The
  bundled Courier Prime face is embedded, so the result is editable but is not
  a pixel-perfect recreation of the scan.

Words are placed on the page as you see it, so they line up with the scan on
cropped pages and on pages turned by 90, 180 or 270 degrees. Editing or resizing
such text keeps its direction.

Both buttons cover the selected page, or the current page when nothing is
selected. Only one page is processed per action, and both use the same job,
progress line and **Cancel** button as the automatic path. Each successful
layer is one undoable edit; save to keep the result.

A job is cancelled when **Cancel** is clicked, the Edit PDF card or its tab is
closed, the viewer window is closed, another tab is activated, or the document
changes while it runs; a cancelled or stale result never modifies the document.
Cancellation stops the sidecar process and removes its private temporary
directory. Window close is the one path that cannot rely on a flag alone: on
Windows the viewer exits immediately after the close resolves, so it cancels the
job and then **waits up to 2 seconds** for the OCR worker to kill the sidecar and
remove its private directory before the process exits. A normal close joins in
well under 100 ms; if a wedged worker has not stopped within the 2-second bound
the viewer still exits and that sidecar may outlive it.
The sidecar has a hard 120-second limit: on timeout the card reports it and **Recognize text** stays
available for another attempt. Sidecar failures are reported the same way.

## How changes are written

Each edit clones the document, applies the matching `content_edit` operation,
and commits through `DocumentSession::edit`, followed by the standard post-edit
refresh. It is one incremental revision, so Undo/Redo covers it. Read-only tabs
and documents whose permissions deny modification are refused before any change.
Save to write the edits to disk ([Open, save, and print](../open-save-print.md)).

## Limits

- No font picker, size, or colour control; text replacement keeps the object's
  existing styling. A simple font that cannot encode the replacement falls back
  to the bundled Courier Prime face, for the changed line only.
- When a line is added or removed, or a changed line is too long for the page, the
  block is written again. Unchanged lines keep their glyphs, fonts, spacing and
  colour and only move; a new line takes the style of the line whose place it takes.
- Standard-14 fonts without a `/Widths` array use a half-em advance for hit
  testing and reflow; the text stays in its original font, but exact glyph
  advances may differ until the font is embedded.
- Resizing a text block changes its wrap width and reflows the same words; the
  font size does not change, so the block's height follows from the words and a
  vertical-only drag has no effect.
- Edited text extends to the page's right edge. A block in a narrow column can
  therefore grow past the column; resize it afterwards to restore the column
  width.
- No multi-select, grouping, z-order control, snapping, or alignment guides.
- Object ids are positional; deleting a block renumbers later blocks, so the
  selection is cleared after a delete.
- An image that the document uses more than once cannot be replaced on its own;
  the card says so. Delete that copy and add the new image instead.
- Line selection is a hit-test and overlay hint only: the editor always opens the
  whole text block, and word or run selection on the page is not offered.
- OCR uses the Windows.Media.Ocr engine through PowerShell. It covers one page
  per action, has a 120-second sidecar limit, has no deskew or rotation detection,
  and follows the Windows OCR language profile. Editable mode substitutes the
  bundled font and approximates the original glyph positions; decorative or
  multi-column layouts may reflow.
- Automatic editable OCR only runs on a genuinely image-only page: no run-model
  text block, no renderer-extracted text, and no text, path or shading operator
  in the page content. Vector art refuses it, and a page whose content is a Form
  XObject refuses it even when the form only paints an image; that page needs
  one explicit **Make page editable** click. A click between recognized lines
  opens the nearest line, not necessarily the one clicked. Auto-OCR is editable
  only; use **Recognize text** first for a searchable layer. If the page
  geometry is unavailable, **Edit text** falls back to arming the next canvas
  click rather than guessing a target.

[Evidence: T-0264](../../../evidence/ui/T-0264.md), [T-0388](../../../evidence/app/T-0388.md), [T-0399](../../../evidence/ui/T-0399.md), [T-0410](../../../evidence/ui/T-0410.md) ·
[Desktop viewer](../gui.md) · [Security](../security.md)
