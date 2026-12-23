//! Compare a shared XFDF review file with the comments in a document.

use pdfxi_core::Document;

use super::{
    AnnotationEditError, AnnotationView, RawXfdfAnnot, effective_document, list_on_page,
    parse_xfdf_annots,
};

/// What replacing an XFDF file with this document's comments would lose.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct XfdfDifference {
    /// Comments in the file that the document does not contain.
    pub missing: usize,
    /// Comments in both whose text, author, type or review state differs.
    pub changed: usize,
}

/// Compare the comments in `xml` with those in `document`.
///
/// Comments are paired by page and `/NM` identifier. A comment without an
/// identifier is paired only with an identical one.
///
/// # Errors
///
/// Returns a parse error when `xml` is malformed, or a core error when a page
/// cannot be read.
pub fn xfdf_difference(
    document: &Document,
    xml: &str,
) -> Result<XfdfDifference, AnnotationEditError> {
    let annotations = parse_xfdf_annots(xml)?;
    let current = effective_document(document)?;
    let mut pages = Vec::new();
    for page_index in 0..current.page_count()? {
        pages.push(list_on_page(&current, page_index)?);
    }
    let mut difference = XfdfDifference::default();
    for raw in &annotations {
        let page = raw
            .attribute("page")
            .and_then(|page| page.parse::<usize>().ok())
            .and_then(|page| pages.get(page))
            .map_or(&[][..], Vec::as_slice);
        let id = raw.attribute("id").unwrap_or("");
        let mut paired = page.iter().filter(|view| view.id == id).peekable();
        if id.is_empty() {
            if !paired.any(|view| same_comment(raw, view)) {
                difference.missing += 1;
            }
        } else if paired.peek().is_none() {
            difference.missing += 1;
        } else if !paired.any(|view| same_comment(raw, view)) {
            difference.changed += 1;
        }
    }
    Ok(difference)
}

/// Whether both sides say the same thing. Dates and rectangles may be
/// normalized by an import, so they are not compared.
fn same_comment(raw: &RawXfdfAnnot, view: &AnnotationView) -> bool {
    raw.contents == view.contents.trim()
        && raw.attribute("author").unwrap_or("") == view.author
        && raw
            .attribute("subtype")
            .is_some_and(|subtype| subtype.eq_ignore_ascii_case(view.subtype.as_pdf_name()))
        && raw.attribute("state").unwrap_or("") == view.state.as_deref().unwrap_or("")
}
