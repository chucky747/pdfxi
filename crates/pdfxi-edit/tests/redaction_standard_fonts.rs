//! Redaction of text in a standard font that lists no widths (BUG-225).
//!
//! PDFs may use Helvetica, Times and Courier by name alone. Redaction once
//! measured every letter of such text as zero wide, removed nothing, and the
//! check afterwards still reported a clean file. PDFium is the judge here: it
//! says where the words are drawn before, and what is left there afterwards.

use pdfxi_core::Document;
use pdfxi_edit::{Rect, RedactionMark, RedactionRequest, apply_redaction, verify_redaction};
use pdfxi_render::pdfium_backend::PdfiumRenderer;
use pdfxi_text::{CancellationToken, TextExtractor};

const SIZE: f32 = 12.0;
const LEFT: f32 = 40.0;

/// WinAnsi bytes, with accents and typographic marks so that a wrong width
/// anywhere in the line moves the secret away from its mark.
const BEFORE: &[u8] =
    b"\x93Wa\xefve\x94 \x96 l'\xe9t\xe9, \xc6r\xf8 AVA fij 100% `quote` it's {x}|~ \x80 42 ";
const SECRET: &[u8] = b"SECRET-ALPHA";
const AFTER: &[u8] = b" public words";

/// One page per call; each entry of `lines` is one line of text.
fn page(font: &str, encoding: &str, lines: &[&[u8]]) -> Vec<u8> {
    let mut content = format!("BT /F1 {SIZE} Tf 20 TL {LEFT} 700 Td").into_bytes();
    for (index, line) in lines.iter().enumerate() {
        content.extend_from_slice(if index == 0 { b" <" } else { b" T* <" });
        for byte in *line {
            content.extend_from_slice(format!("{byte:02X}").as_bytes());
        }
        content.extend_from_slice(b"> Tj");
    }
    content.extend_from_slice(b" ET");
    let objects = [
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 900 792] /Contents 4 0 R \
          /Resources << /Font << /F1 5 0 R >> >> >>"
            .to_vec(),
        [
            format!("<< /Length {} >>\nstream\n", content.len()).into_bytes(),
            content,
            b"\nendstream".to_vec(),
        ]
        .concat(),
        format!("<< /Type /Font /Subtype /Type1 /BaseFont /{font} {encoding} >>").into_bytes(),
    ];
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (index, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", index + 1).as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref = out.len();
    out.extend_from_slice(b"xref\n0 6\n0000000000 65535 f \n");
    for offset in offsets {
        out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!("trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").as_bytes(),
    );
    out
}

/// The right edge of the drawn text, as PDFium sees it.
fn right_edge(bytes: Vec<u8>) -> f32 {
    PdfiumRenderer::from_bytes(bytes)
        .expect("PDFium opens the page")
        .extract_page(0, &CancellationToken::new(), &mut |_| {})
        .expect("PDFium reads the text")
        .spans()
        .iter()
        .map(|span| span.x + span.width)
        .fold(0.0, f32::max)
}

/// Everything PDFium can read on the page, without spaces.
fn visible(bytes: Vec<u8>) -> String {
    PdfiumRenderer::from_bytes(bytes)
        .expect("PDFium opens the page")
        .text_inside(0, &[[0.0, 0.0, 900.0, 792.0]])
        .expect("PDFium reads the text")
}

fn check(font: &str, encoding: &str) {
    let start = right_edge(page(font, encoding, &[&BEFORE[..BEFORE.len() - 1]]));
    let end = right_edge(page(font, encoding, &[&[BEFORE, SECRET].concat()]));
    let whole = page(font, encoding, &[&[BEFORE, SECRET, AFTER].concat()]);
    let expected = visible(page(font, encoding, &[&[BEFORE, AFTER].concat()]));

    let mut document = Document::from_bytes(whole).expect("the page parses");
    let mark = Rect::new(start + 1.5, 699.0, end, 709.0).expect("a mark");
    let report = apply_redaction(
        &mut document,
        &RedactionRequest {
            marks: vec![RedactionMark::new(0, mark)],
            ..RedactionRequest::default()
        },
    )
    .expect("redaction runs");
    let verified = verify_redaction(&document, &["SECRET-ALPHA"], &report).expect("it verifies");
    let after = visible(document.save().expect("it saves"));

    assert_eq!(
        after, expected,
        "{font} {encoding}: only the secret may go; removed {:?}",
        report.removed_runs
    );
    assert!(verified.clean, "{font}: {:?}", verified.survivors);
}

#[test]
fn a_word_in_a_font_without_widths_is_removed_and_nothing_else() {
    for font in [
        "Helvetica",
        "Helvetica-Bold",
        "Helvetica-Oblique",
        "Helvetica-BoldOblique",
        "Times-Roman",
        "Times-Bold",
        "Times-Italic",
        "Times-BoldItalic",
        "Courier",
        "Courier-Bold",
        "Courier-Oblique",
        "Courier-BoldOblique",
        "Arial",
        "Arial,Bold",
        "ArialMT",
        "TimesNewRomanPS-ItalicMT",
        "CourierNew",
    ] {
        check(font, "/Encoding /WinAnsiEncoding");
    }
}

/// A selection of two lines never matches the file letter for letter, because
/// the line break differs. The check must still see that the words are there.
#[test]
fn words_on_two_lines_that_were_not_removed_are_reported() {
    let bytes = page(
        "Helvetica",
        "/Encoding /WinAnsiEncoding",
        &[b"The first secret", b"goes on here"],
    );
    let mut document = Document::from_bytes(bytes).expect("the page parses");
    let far_away = Rect::new(10.0, 10.0, 20.0, 20.0).expect("a mark");
    let report = apply_redaction(
        &mut document,
        &RedactionRequest {
            marks: vec![RedactionMark::new(0, far_away)],
            ..RedactionRequest::default()
        },
    )
    .expect("redaction runs");
    assert!(report.removed_runs.is_empty());
    for selected in [
        "The first secret\r\ngoes on here",
        "first secret\n\r\ngoes on",
        "The first secret\r\n",
    ] {
        let verified = verify_redaction(&document, &[selected], &report).expect("it verifies");
        assert!(!verified.clean, "missed {selected:?}");
    }
    let verified = verify_redaction(&document, &["another secret"], &report).expect("it verifies");
    assert!(verified.clean, "{:?}", verified.survivors);
}
