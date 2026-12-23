# BUG-166 round 2

The first review asked for two corrections to public comments in
`crates/pdfxi-edit/src/content_edit.rs`. Behaviour did not change.

1. `OcrWordPlacement` now says its boxes are measured on the displayed page
   (CropBox clipped to MediaBox, turned by `/Rotate`), not in user space.
2. The module limits no longer say "horizontal text only". They name the four
   quarter turns and say that other slants are treated as horizontal.
3. `resize_object` described an older method and rejected turned text. It now
   describes the reflow the code does, and lists only errors it can return.
4. `recognized_words_land_on_the_pixels_they_came_from` also runs with a CropBox
   that reaches past the MediaBox, at all four rotations. PDFium and the mapping
   agree.
