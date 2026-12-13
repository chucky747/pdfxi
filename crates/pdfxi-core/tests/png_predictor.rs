//! Regression coverage for PNG-predicted cross-reference streams.
//!
//! The fixture is a one-page PDF whose `/XRef` stream is compressed with
//! `/Predictor 12` and `/Columns 4`, so every row is a tag byte (2 = Up)
//! followed by four data bytes. It is assembled byte by byte, including a real
//! zlib stream made of stored DEFLATE blocks, so the test needs no external PDF
//! generator and no codec dependency.

use pdfxi_core::Document;

/// Adler-32 of `data` (RFC 1950), used to build a valid zlib stream.
fn adler32(data: &[u8]) -> u32 {
    let mut a = 1u32;
    let mut b = 0u32;
    for &byte in data {
        a = (a + u32::from(byte)) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

/// Wrap `data` in a valid zlib stream made of stored DEFLATE blocks.
fn zlib_stored(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 0x01];
    let mut chunks = data.chunks(0xffff).peekable();
    while let Some(chunk) = chunks.next() {
        let last = chunks.peek().is_none();
        out.push(u8::from(last));
        let length = chunk.len() as u16;
        out.extend_from_slice(&length.to_le_bytes());
        out.extend_from_slice(&(!length).to_le_bytes());
        out.extend_from_slice(chunk);
    }
    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

/// Encode `data` as PNG `Up` predictor rows, each prefixed by its tag byte.
fn png_up_tagged_encode(data: &[u8], columns: usize) -> Vec<u8> {
    assert!(columns > 0 && data.len().is_multiple_of(columns));
    let mut out = Vec::with_capacity(data.len() + data.len() / columns);
    let mut previous = vec![0u8; columns];
    for row in data.chunks_exact(columns) {
        out.push(2); // PNG Up
        for (index, &byte) in row.iter().enumerate() {
            out.push(byte.wrapping_sub(previous[index]));
        }
        previous.copy_from_slice(row);
    }
    out
}

/// Append one big-endian field of `width` bytes to `out`.
fn push_field(out: &mut Vec<u8>, width: usize, value: u64) {
    for shift in (0..width).rev() {
        out.push((value >> (8 * shift)) as u8);
    }
}

/// A document whose `/XRef` stream uses tagged PNG Up rows must open, page
/// count must be one, and the page text must survive.
#[test]
fn document_opens_with_tagged_png_predictor_xref_stream() {
    let content = "BT /F1 12 Tf 72 720 Td (following circumstances) Tj ET";
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] \
         /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>"
            .to_owned(),
        format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len()
        ),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
    ];
    let mut pdf = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::with_capacity(objects.len());
    for (index, body) in objects.iter().enumerate() {
        offsets.push(pdf.len() as u64);
        pdf.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", index + 1).as_bytes());
    }

    // Object 6 is the xref stream and covers object numbers 0..=6.
    let xref_offset = pdf.len() as u64;
    let widths = [1usize, 2, 1];
    let row_width: usize = widths.iter().sum();
    let mut decoded = Vec::with_capacity(7 * row_width);
    for number in 0..=6u64 {
        let (kind, field_two, field_three) = match number {
            0 => (0u64, 0u64, 0u64),
            6 => (1, xref_offset, 0),
            other => (1, offsets[other as usize - 1], 0),
        };
        push_field(&mut decoded, widths[0], kind);
        push_field(&mut decoded, widths[1], field_two);
        push_field(&mut decoded, widths[2], field_three);
    }
    let encoded = zlib_stored(&png_up_tagged_encode(&decoded, row_width));
    let dictionary = format!(
        "<< /Type /XRef /Size 7 /W [1 2 1] /Root 1 0 R /Length {} \
         /Filter /FlateDecode /DecodeParms << /Predictor 12 /Colors 1 \
         /BitsPerComponent 8 /Columns {row_width} >> >>",
        encoded.len()
    );
    pdf.extend_from_slice(format!("6 0 obj\n{dictionary}\nstream\n").as_bytes());
    pdf.extend_from_slice(&encoded);
    pdf.extend_from_slice(b"\nendstream\nendobj\n");
    pdf.extend_from_slice(format!("startxref\n{xref_offset}\n%%EOF\n").as_bytes());

    let document = Document::from_bytes(pdf).expect("predictor xref stream parses");
    assert_eq!(document.page_count().expect("page count"), 1);
    let text = document.page_text(0).expect("page text");
    assert!(
        text.contains("following circumstances"),
        "unexpected page text: {text:?}"
    );
}
