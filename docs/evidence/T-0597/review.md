# BUG-166 - OCR words land on the scan

Windows OCR reads the page as displayed: cropped and turned. The words were then
placed as if the picture covered the whole uncropped, unturned page, so on
cropped or rotated scans they missed the text they came from.

Word boxes are now measured on the displayed page (CropBox clipped to MediaBox,
turned by `/Rotate`) and mapped back when written, with the text turned to read
upright. The Edit PDF text model used to assume horizontal text. It now follows
quarter turns, so clicking, editing and resizing such words works and keeps
their direction.

Tests:

- `recognized_words_land_on_the_pixels_they_came_from` renders pages with an
  offset MediaBox, a crop and each `/Rotate` in PDFium, finds a scanned bar in
  the pixels, applies a word there and measures the new pixels. It checks both
  OCR modes, an edit afterwards, and that the searchable mode leaves the scan
  pixel-identical.
- `turned_ocr_text_keeps_its_place_and_direction_when_edited` checks exact
  positions, line growth and wrapping at 0, 90, 180 and 270 degrees.

`focused.log` records the runs. The recognized word is injected; the ignored
`windows_ocr_recognizes_a_rendered_page` test covers the real engine.

Stated limits: slanted (not quarter-turn) text keeps the old horizontal
approximation. The bundled font is not stretched to the exact box width.

## Visual review - 2026-12-23

[pages.png](pages.png): the scan above, the page after **Make page editable**
below, at 0, 90, 180 and 270 degrees. The pages are PDFium renders; no viewer
control changed, so panel spacing, themes and window widths do not apply.

- Position PASS: each word starts at the left edge of its bar and on its line.
- Direction PASS: all four words read upright, left to right.
- Legibility PASS: glyphs are whole, not clipped by the crop.
