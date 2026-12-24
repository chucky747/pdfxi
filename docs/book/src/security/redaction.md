# Redaction

Redaction removes content instead of covering it. In the viewer, select text
and use **Redact** to make a redacted copy. **Sanitize** removes supported
hidden data from a copy of the document. This page states what
the implementation removes, what an independent reader can still recover, and
how the removal is verified. The API and evidence are in
[T-0237](../../../evidence/hardening/T-0237.md); the surrounding security model
is in [Security](../security.md).

The viewer saves a new `-redacted.pdf` or `-sanitized.pdf` beside the source.
If that name is taken it tries a numbered name, leaving earlier copies and
their unsaved edits untouched. A verification message applies only to a newly
opened tab whose bytes match the copy. If the viewer cannot confirm the
contents after saving, it reports the path and does not claim success.

> **PDFXI 0.1.16 and earlier: check files you redacted.** When a PDF used a
> standard font such as Helvetica, Times or Courier without listing its letter
> widths, Redact could leave the text in the copy and still report
> "verification: clean". PDFs that PDFXI makes from plain text are of this kind.
> Pressing the Redact button could also stretch the selection to the text
> behind the card, so more lines were marked than you chose. Both are fixed in
> 0.1.17 for Linux and macOS and in 0.1.18 for Windows (BUG-225). Open an older redacted copy and search for the removed
> words before you share it.

> Up to 0.1.17, selecting one word marked and removed its whole line. From
> 0.1.18 only the selected letters are marked (BUG-237).

If the selected text also stands elsewhere in the document, no copy is written:
it would still contain the text. The message names the pages. For a common word,
select more of the text around it, so that the selection stands there only once.

## A mark is a rectangle on a page, with its letters

`pdfxi_edit::redact_document` takes marks, each a page and a rectangle. For a
selection it also takes the letters of the page (`PageLetters`), each named by
the point where the PDF places it. These points decide which text goes, so
tight lines and slanted text do not matter. The rectangle, slightly larger than
the words, then only decides about images, annotations and fields. A letter that
shares its place with a selected one, such as the "f" in a ligature "fi", goes
with it, and the card says how many did. The app then compares the copy with
the original letter by letter, with the engine that draws the page. When a
selected letter is left or another one moved, it tries again and removes the
whole text operators around the selection. This happens with vertical writing
and with fonts whose letter widths PDFXI cannot read. If the copy still does not
match, no file is written. In a tagged PDF, replacement text (`/ActualText`) goes
together with all letters it stands for. Without letters, all text a rectangle
touches goes. Removal
is by content: the marked content is rewritten, not painted over. Anything
outside a mark is deliberately left alone.

Two things need your eyes, and the card reminds you of both. On a scanned page
the hidden text decides where the picture is blacked out; if it is smaller than
the printed word, part of the word stays visible. And a picture or form that
other pages use as well changes on those pages too.

## What redaction removes

- **Text.** Each marked page's content stream is tokenized with its text state
  tracked. Glyphs that belong to a selected letter are removed, or, for a mark
  without letters, glyphs whose transformed text-space box shares positive area
  with it; surviving glyphs keep their encoded bytes inside `TJ`
  adjustments so text does not slide into the redacted area. A partial run splits
  at glyph boundaries. A font that lists no widths is measured with the standard
  font of the same name (Arial, Times New Roman and Courier New count as
  Helvetica, Times and Courier). If a font resource is missing, a size or horizontal scale
  is zero, or an advance is non-finite, the whole operator is neutralised rather
  than leaving part of a secret.
- **Annotations, links, and form widgets.** An annotation whose `/Rect`
  intersects a mark is nulled when its class is enabled: ordinary annotations,
  `/Link`, and form widgets. The streams their `/AP` draws are nulled, unless a
  page or another annotation still uses them; fonts are never touched. Removed widgets are filtered out of
  `/AcroForm /Fields` and `/CO`; emptied parent fields are nulled.
- **Metadata, when requested.** `remove_metadata` clears the `/Info` title,
  author, subject, keywords, creator and producer, and removes the catalog
  `/Metadata` XMP stream. It is a flag, not an unconditional behaviour.
- **Image pixels, for supported formats.** For an image XObject intersecting a
  mark, the mark is mapped through the inverse CTM and covered pixels are filled
  opaque black; an `/SMask` has its alpha set in the same region. The sample
  buffer is re-encoded as Flate in the same object, replacing the original
  compressed bytes. Supported at 8 bits per component: DeviceGray, DeviceRGB,
  Indexed and DCTDecode JPEG; ICCBased with one or three components. A
  4-component ICCBased CMYK profile is rejected.
- **The old revision.** Redaction is a **full rewrite**, never an incremental
  append. The rewritten content replaces the page's first own `/Contents` stream and
  its other streams are staged as `null`. A stream that another page also draws is
  left alone; the page then gets a new one. Saving writes every
  live object, so history is cleared rather than left reachable through an
  unreferenced stream ([ADR 0010](../../../decisions/0010-document-session-and-write-path.md)
  point 5).

## What an independent reader can still recover

Redaction is scoped to the marks and to the content classes above. It is **not**
a whole-document sanitizer. After a redaction, an independent reader can still
see:

- **Vector paths and graphics under a mark.** A rectangle drawn over a mark is
  not removed by this implementation. Lines, shapes, and other path operators can
  still reveal the redacted geometry or values. Do not treat a mark as erasing
  vector content.
- **Content outside the mark**, including text that visually overlaps the mark
  but whose glyph box does not share positive area with it. Marks are geometric,
  not semantic.
- **Annotations, form fields, and images that do not intersect a mark.** They
  are left in place by design.
- **Metadata when `remove_metadata` is not enabled.** Author, title, XMP, and
  producer survive unless the flag is set.
- **Bytes outside the rewritten content.** The full rewrite clears the old
  content stream, but it does not claim that every unrelated object is gone.
- **Hidden structures.** Thumbnails, optional content and embedded files are not
  removed by a redaction. Use **Sanitize** in the viewer for those.

Some content is not silently left behind: unsupported images and form XObjects
fail the request closed (see below), so the operation reports "not
redacted" rather than producing a file with a known survivor.

## Fail-closed image handling

With `keep_images = false` — the default — the whole request returns
`UnsupportedImage` before anything is staged for:

- JPXDecode, CCITTFaxDecode, JBIG2Decode, and unknown filters;
- Separation, DeviceN, ImageMask, `/Decode`, and non-8-bit samples;
- ICCBased with more than four components or a 4-component CMYK profile;
- inline images (`BI … ID … EI`) with an unsupported filter or colour space;
- form XObjects that form a cycle, nest deeper than 16 levels or cannot be decoded;
- a missing resource, an unresolvable reference, a direct or non-stream object;
- corrupt sample buffers;
- an image over 100 megapixels or 64 MiB of decoded samples
  (`ImageLimitExceeded`).

Validation, decoding, filling, and re-encoding happen before any page content or
image object is staged, so a rejected request does not write a half-redacted
stream. With `keep_images = true`, an intersecting image or form is reported in
`surviving_spans`, `clean` is false, and the caller must read the report; no
error is returned.

## Verify by re-extraction and byte scan

`verify_redaction` performs a full save, reparses the saved bytes, and checks
four independent surfaces:

1. **Page text re-extraction** for every secret.
2. **A byte scan** of the stored file and of every text-candidate stream in
   UTF-8 and UTF-16LE with Flate decompression. A text-candidate Flate stream
   that cannot be decompressed is `UnreadableStream`, which fails closed.
3. **Surviving annotation and field rectangles** against the marks.
4. **Text for screen readers** (`/ActualText`, `/Alt` and `/E`), in dictionaries and content streams
   and in any encoding. A drawing that cannot be decoded or parsed is
   `UnreadableStream` too.

`clean` is true only when there are no survivors. A test places a secret outside
the mark to prove the verifier is not always-true.

The caller must pass the **real secrets** and require `clean`. Treat
`UnsupportedImage` as "not redacted", not as a warning. For content that matters,
also open the saved file in an independent reader and search for the secret
there; the viewer does not do that step for you.

## Limits

- **No command-line entry point.** Redaction is available in the viewer only.
- **Vector paths under a mark are not removed.** This is the most important
  recovery surface.
- Form XObjects are followed and supported inline images are decoded
  ([T-0268](../../../evidence/hardening/T-0268.md)); vector graphics inside a form
  stay, as on the page.
- The byte scan deliberately excludes image streams, so image redaction rests on
  the supported-format checks and the image tests, not on the secret scan.
- ICCBased and Indexed handling is narrow (no indirect Indexed lookup, no CMYK
  fill) and fails closed rather than guessing.
- A form, appearance or pattern stored with a filter PDFXI cannot decode, such as
  the old `LZWDecode`, makes it refuse the copy: hidden text could be inside.
- A tagged PDF that keeps its replacement text in named `/Properties` is refused,
  and so is a line whose letter widths PDFXI cannot read when more text follows
  in the same line without its own position.
- A mark is not proof of erasure. Require `clean` and verify independently.

## Related pages

[Security](../security.md) · [Signatures](signatures.md) ·
[What the assistant sends](assistant-data.md) ·
[Open, save, and print](../open-save-print.md)
