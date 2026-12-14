//! Regression tests for Identity-H text recovery without `/ToUnicode` (BUG-112 / T-0550).
//!
//! The owner document behind BUG-112 actually carries a partial `/ToUnicode`
//! on every font. Its Type1 (WinAnsi) body fonts declare a two-byte code
//! space (`<0000> <FFFF>`) while their `bfchar` sources are one byte, so the
//! decoder paired up single-byte letters and replaced every pair with
//! U+FFFD. The word "following" lives in that Type1 body text. These tests
//! reproduce that shape synthetically, and cover the embedded TrueType
//! `cmap` fallback for Identity-H fonts that genuinely have no
//! `/ToUnicode`.

use std::sync::Arc;

use pdfxi_core::font::parse_embedded_cmap;
use pdfxi_core::{Document, FontMap, ToUnicodeMap, extract_text_with_fonts};

/// Build a classic-xref PDF from binary object bodies `1..=N`.
fn pdf_from_objects(objects: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Vec::from(&b"%PDF-1.7\n"[..]);
    let mut offsets = Vec::with_capacity(objects.len());
    for (index, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", index + 1).as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n", objects.len() + 1).as_bytes());
    out.extend_from_slice(b"0000000000 65535 f \n");
    for offset in &offsets {
        out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    out
}

/// Wrap `body` in a stream object with an accurate `/Length`.
fn stream(body: &[u8]) -> Vec<u8> {
    let mut out = format!("<< /Length {} >>\nstream\n", body.len()).into_bytes();
    out.extend_from_slice(body);
    out.extend_from_slice(b"\nendstream");
    out
}

fn push_u16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_be_bytes());
}

fn push_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_be_bytes());
}

/// The glyph assignments used by every synthetic font below: the letters of
/// "following" receive glyph IDs 10..=16 in reading order.
fn following_mappings() -> Vec<(u32, u16)> {
    vec![
        ('f' as u32, 10),
        ('o' as u32, 11),
        ('l' as u32, 12),
        ('w' as u32, 13),
        ('i' as u32, 14),
        ('n' as u32, 15),
        ('g' as u32, 16),
    ]
}

/// Two-byte Identity-H codes spelling "following" under [`following_mappings`]
/// with an identity CID-to-glyph map.
fn following_cid_bytes() -> Vec<u8> {
    [10u16, 11, 12, 12, 11, 13, 14, 15, 16]
        .iter()
        .flat_map(|gid| gid.to_be_bytes())
        .collect()
}

fn hex_bytes(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect()
}

/// Wrap one `cmap` subtable in a minimal sfnt program (one `cmap` table).
fn sfnt_with_cmap(subtable: &[u8], platform: u16, encoding: u16) -> Vec<u8> {
    let mut cmap = Vec::new();
    push_u16(&mut cmap, 0);
    push_u16(&mut cmap, 1);
    push_u16(&mut cmap, platform);
    push_u16(&mut cmap, encoding);
    push_u32(&mut cmap, 12);
    cmap.extend_from_slice(subtable);

    let mut out = Vec::new();
    out.extend_from_slice(&[0x00, 0x01, 0x00, 0x00]);
    push_u16(&mut out, 1); // numTables
    push_u16(&mut out, 0);
    push_u16(&mut out, 0);
    push_u16(&mut out, 0);
    out.extend_from_slice(b"cmap");
    push_u32(&mut out, 0); // checksum
    push_u32(&mut out, 28); // offset: 12-byte header + one 16-byte record
    push_u32(&mut out, cmap.len() as u32);
    out.extend_from_slice(&cmap);
    out
}

fn cmap_format0(mappings: &[(u32, u16)]) -> Vec<u8> {
    let mut out = Vec::new();
    push_u16(&mut out, 0);
    push_u16(&mut out, 262);
    push_u16(&mut out, 0);
    let mut glyphs = vec![0u8; 256];
    for (code, gid) in mappings {
        glyphs[*code as usize] = *gid as u8;
    }
    out.extend_from_slice(&glyphs);
    out
}

fn cmap_format4(mappings: &[(u32, u16)]) -> Vec<u8> {
    let mut sorted = mappings.to_vec();
    sorted.sort_by_key(|(code, _)| *code);
    // One single-character segment per mapping, plus the 0xFFFF sentinel.
    let seg_count = sorted.len() + 1;
    let length = 14 + seg_count * 8 + 2;
    let mut out = Vec::new();
    push_u16(&mut out, 4);
    push_u16(&mut out, length as u16);
    push_u16(&mut out, 0);
    push_u16(&mut out, (seg_count * 2) as u16);
    push_u16(&mut out, 0);
    push_u16(&mut out, 0);
    push_u16(&mut out, 0);
    for (code, _) in &sorted {
        push_u16(&mut out, *code as u16);
    }
    push_u16(&mut out, 0xFFFF);
    push_u16(&mut out, 0); // reservedPad
    for (code, _) in &sorted {
        push_u16(&mut out, *code as u16);
    }
    push_u16(&mut out, 0xFFFF);
    for (code, gid) in &sorted {
        push_u16(&mut out, gid.wrapping_sub(*code as u16));
    }
    push_u16(&mut out, 1);
    for _ in 0..seg_count {
        push_u16(&mut out, 0);
    }
    out
}

fn cmap_format6(mappings: &[(u32, u16)]) -> Vec<u8> {
    let first = mappings.iter().map(|(code, _)| *code).min().unwrap_or(0);
    let last = mappings.iter().map(|(code, _)| *code).max().unwrap_or(0);
    let count = (last - first + 1) as u16;
    let mut glyphs = vec![0u16; count as usize];
    for (code, gid) in mappings {
        glyphs[(code - first) as usize] = *gid;
    }
    let mut out = Vec::new();
    push_u16(&mut out, 6);
    push_u16(&mut out, 10 + count * 2);
    push_u16(&mut out, 0);
    push_u16(&mut out, first as u16);
    push_u16(&mut out, count);
    for gid in glyphs {
        push_u16(&mut out, gid);
    }
    out
}

fn cmap_format12(mappings: &[(u32, u16)]) -> Vec<u8> {
    let mut sorted = mappings.to_vec();
    sorted.sort_by_key(|(code, _)| *code);
    let mut out = Vec::new();
    push_u16(&mut out, 12);
    push_u16(&mut out, 0);
    push_u32(&mut out, (16 + sorted.len() * 12) as u32);
    push_u32(&mut out, 0);
    push_u32(&mut out, sorted.len() as u32);
    for (code, gid) in &sorted {
        push_u32(&mut out, *code);
        push_u32(&mut out, *code);
        push_u32(&mut out, u32::from(*gid));
    }
    out
}

/// A one-byte `bfchar` CMap declaring a two-byte code space, mirroring the
/// RDSP body fonts. Every character in `phrase` gets an identity mapping.
fn rdsp_style_cmap(phrase: &str) -> Vec<u8> {
    let mut seen = std::collections::BTreeSet::new();
    let mut entries = String::new();
    for ch in phrase.chars() {
        if seen.insert(ch) {
            entries.push_str(&format!("<{:02X}> <{:04X}>\n", ch as u32, ch as u32));
        }
    }
    format!(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n\
         1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n\
         {} beginbfchar\n{}endbfchar\nendcmap\nend\nend\n",
        seen.len(),
        entries
    )
    .into_bytes()
}

#[test]
fn one_byte_tounicode_with_two_byte_codespace_decodes_following() {
    let phrase = "in the following circumstances:";
    let cmap = rdsp_style_cmap(phrase);
    let content = format!("BT /F1 9 Tf ({phrase}) Tj ET");
    let objects = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] \
          /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>"
            .to_vec(),
        stream(content.as_bytes()),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Body \
          /Encoding /WinAnsiEncoding /ToUnicode 6 0 R >>"
            .to_vec(),
        stream(&cmap),
    ];
    let document = Document::from_bytes(pdf_from_objects(&objects)).expect("valid PDF");
    let text = document.page_text(0).expect("page text");
    assert_eq!(text, phrase);
    // `pdfxi search` is a substring search over `page_text`.
    assert!(text.contains("following"), "search term lost: {text:?}");
}

#[test]
fn embedded_cmap_formats_decode_following_without_tounicode() {
    let mappings = following_mappings();
    let variants: Vec<(&str, Vec<u8>, u16, u16)> = vec![
        ("format0", cmap_format0(&mappings), 0, 0),
        ("format4", cmap_format4(&mappings), 3, 1),
        ("format6", cmap_format6(&mappings), 3, 1),
        ("format12", cmap_format12(&mappings), 3, 10),
    ];
    for (name, subtable, platform, encoding) in &variants {
        let program = sfnt_with_cmap(subtable, *platform, *encoding);
        let parsed =
            parse_embedded_cmap(&program).unwrap_or_else(|| panic!("{name}: cmap must parse"));
        assert_eq!(parsed.get(&('f' as u32)), Some(&10), "{name}");
        assert_eq!(parsed.get(&('g' as u32)), Some(&16), "{name}");
        assert!(!parsed.contains_key(&('x' as u32)), "{name}");

        let map = ToUnicodeMap::from_embedded_font_cmap(&program, None)
            .unwrap_or_else(|| panic!("{name}: decoding map must build"));
        assert_eq!(map.decode(&following_cid_bytes()), "following", "{name}");

        // The wiring a document-layer font map performs: register the map
        // under the resource name and extract with fonts.
        let mut fonts = FontMap::new();
        fonts.insert("F1", Arc::new(map));
        let content = format!("BT /F1 12 Tf <{}> Tj ET", hex_bytes(&following_cid_bytes()));
        let text = extract_text_with_fonts(content.as_bytes(), &fonts)
            .expect("extract with embedded cmap");
        assert_eq!(text, "following", "{name}");
    }
}

#[test]
fn cid_to_gid_map_stream_is_honored() {
    let program = sfnt_with_cmap(&cmap_format4(&following_mappings()), 3, 1);
    // CID 100..=106 -> GIDs 10..=16 (following order: f o l w i n g).
    let mut stream_bytes = vec![0u8; 107 * 2];
    for (cid, gid) in [
        (100u16, 10u16),
        (101, 11),
        (102, 12),
        (103, 13),
        (104, 14),
        (105, 15),
        (106, 16),
    ] {
        stream_bytes[cid as usize * 2..cid as usize * 2 + 2].copy_from_slice(&gid.to_be_bytes());
    }
    let map = ToUnicodeMap::from_embedded_font_cmap(&program, Some(&stream_bytes))
        .expect("stream CIDToGIDMap must build");
    let cid_bytes: Vec<u8> = [100u16, 101, 102, 102, 101, 103, 104, 105, 106]
        .iter()
        .flat_map(|cid| cid.to_be_bytes())
        .collect();
    assert_eq!(map.decode(&cid_bytes), "following");
    // GID identity no longer applies: raw GID 10 is CID 10, unmapped here.
    assert_eq!(map.decode(&10u16.to_be_bytes()), "\u{FFFD}");
}

#[test]
fn unmapped_gid_yields_replacement_without_stalling() {
    let program = sfnt_with_cmap(&cmap_format4(&following_mappings()), 3, 1);
    let map = ToUnicodeMap::from_embedded_font_cmap(&program, None).expect("map");
    assert_eq!(map.decode(&99u16.to_be_bytes()), "\u{FFFD}");
    let mut mixed = following_cid_bytes();
    mixed.extend_from_slice(&99u16.to_be_bytes());
    mixed.extend_from_slice(&10u16.to_be_bytes());
    assert_eq!(map.decode(&mixed), "following\u{FFFD}f");
}

#[test]
fn malformed_embedded_cmap_fails_closed() {
    assert_eq!(parse_embedded_cmap(&[]), None);
    assert_eq!(parse_embedded_cmap(b"not a font at all, nope"), None);
    // Bare CFF (CIDFontType0C) has no sfnt directory to read.
    assert!(
        ToUnicodeMap::from_embedded_font_cmap(&[0x01, 0x00, 0x04, 0x02, 0x00, 0x01], None)
            .is_none()
    );

    let good = sfnt_with_cmap(&cmap_format4(&following_mappings()), 3, 1);
    let truncated = &good[..good.len() / 2];
    assert_eq!(parse_embedded_cmap(truncated), None, "truncated program");

    // Format 12 claiming a million groups in a 16-byte subtable.
    let mut evil12 = Vec::new();
    push_u16(&mut evil12, 12);
    push_u16(&mut evil12, 0);
    push_u32(&mut evil12, 16);
    push_u32(&mut evil12, 0);
    push_u32(&mut evil12, 1_000_000);
    assert_eq!(
        parse_embedded_cmap(&sfnt_with_cmap(&evil12, 3, 10)),
        None,
        "oversized format 12"
    );

    // Format 4 claiming far more segments than its length can hold.
    let mut evil4 = Vec::new();
    push_u16(&mut evil4, 4);
    push_u16(&mut evil4, 14);
    push_u16(&mut evil4, 0);
    push_u16(&mut evil4, 60_000);
    push_u16(&mut evil4, 0);
    push_u16(&mut evil4, 0);
    push_u16(&mut evil4, 0);
    assert_eq!(
        parse_embedded_cmap(&sfnt_with_cmap(&evil4, 3, 1)),
        None,
        "oversized format 4"
    );

    // Odd-length CIDToGIDMap stream.
    assert!(
        ToUnicodeMap::from_embedded_font_cmap(&good, Some(&[0x00])).is_none(),
        "odd CIDToGIDMap stream"
    );
}

#[test]
fn tounicode_document_keeps_its_mapping_and_unmapped_is_replacement() {
    let cmap = b"1 begincodespacerange <0000> <FFFF> endcodespacerange \
                1 beginbfchar <0001> <0058> endbfchar";
    let content = "BT /F1 12 Tf <00010002> Tj ET";
    let objects = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] \
          /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>"
            .to_vec(),
        stream(content.as_bytes()),
        b"<< /Type /Font /Subtype /Type0 /BaseFont /TestSubset \
          /Encoding /Identity-H /ToUnicode 6 0 R >>"
            .to_vec(),
        stream(cmap),
    ];
    let document = Document::from_bytes(pdf_from_objects(&objects)).expect("valid PDF");
    assert_eq!(document.page_text(0).expect("page text"), "X\u{FFFD}");
}

/// Automatic `Document::page_text` recovery for a `/ToUnicode`-less
/// Identity-H font: the document-layer font-map builder in
/// `crates/pdfxi-core/src/lib.rs` (`Document::page_font_map`) falls back to
/// the descendant font's embedded `cmap` via
/// [`ToUnicodeMap::from_embedded_font_cmap`] when `/ToUnicode` is absent.
#[test]
fn page_text_identity_h_without_tounicode_uses_embedded_cmap() {
    let program = sfnt_with_cmap(&cmap_format4(&following_mappings()), 3, 1);
    let content = format!("BT /F1 12 Tf <{}> Tj ET", hex_bytes(&following_cid_bytes()));
    let objects = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] \
          /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>"
            .to_vec(),
        stream(content.as_bytes()),
        b"<< /Type /Font /Subtype /Type0 /BaseFont /ABCDEF+Embedded \
          /Encoding /Identity-H /DescendantFonts [6 0 R] >>"
            .to_vec(),
        b"<< /Type /Font /Subtype /CIDFontType2 /BaseFont /ABCDEF+Embedded \
          /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> \
          /FontDescriptor 7 0 R /DW 1000 /CIDToGIDMap /Identity >>"
            .to_vec(),
        b"<< /Type /FontDescriptor /FontName /ABCDEF+Embedded /Flags 32 \
          /FontBBox [0 -200 1000 900] /ItalicAngle 0 /Ascent 800 /Descent -200 \
          /CapHeight 700 /StemV 80 /FontFile2 8 0 R >>"
            .to_vec(),
        stream(&program),
    ];
    let document = Document::from_bytes(pdf_from_objects(&objects)).expect("valid PDF");
    let text = document.page_text(0).expect("page text");
    assert_eq!(text, "following");
}

/// Same embedded-cmap recovery through `page_text`, but with a stream
/// `/CIDToGIDMap` (CID 100..=106 → GID 10..=16) instead of `/Identity`, so
/// the stream-decoding branch of the font-map builder is exercised too.
#[test]
fn page_text_identity_h_with_cidtogidmap_stream_uses_embedded_cmap() {
    let program = sfnt_with_cmap(&cmap_format4(&following_mappings()), 3, 1);
    let mut cid_bytes = vec![0u8; 107 * 2];
    for (cid, gid) in [
        (100u16, 10u16),
        (101, 11),
        (102, 12),
        (103, 13),
        (104, 14),
        (105, 15),
        (106, 16),
    ] {
        cid_bytes[cid as usize * 2..cid as usize * 2 + 2].copy_from_slice(&gid.to_be_bytes());
    }
    let codes: Vec<u8> = [100u16, 101, 102, 102, 101, 103, 104, 105, 106]
        .iter()
        .flat_map(|cid| cid.to_be_bytes())
        .collect();
    let content = format!("BT /F1 12 Tf <{}> Tj ET", hex_bytes(&codes));
    let objects = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] \
          /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>"
            .to_vec(),
        stream(content.as_bytes()),
        b"<< /Type /Font /Subtype /Type0 /BaseFont /ABCDEF+Embedded \
          /Encoding /Identity-H /DescendantFonts [6 0 R] >>"
            .to_vec(),
        b"<< /Type /Font /Subtype /CIDFontType2 /BaseFont /ABCDEF+Embedded \
          /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> \
          /FontDescriptor 7 0 R /DW 1000 /CIDToGIDMap 8 0 R >>"
            .to_vec(),
        b"<< /Type /FontDescriptor /FontName /ABCDEF+Embedded /Flags 32 \
          /FontBBox [0 -200 1000 900] /ItalicAngle 0 /Ascent 800 /Descent -200 \
          /CapHeight 700 /StemV 80 /FontFile2 9 0 R >>"
            .to_vec(),
        stream(&cid_bytes),
        stream(&program),
    ];
    let document = Document::from_bytes(pdf_from_objects(&objects)).expect("valid PDF");
    let text = document.page_text(0).expect("page text");
    assert_eq!(text, "following");
}
