//! Compare and merge a shared XFDF review file with a document's comments.

use std::collections::{HashMap, HashSet};

use pdfxi_core::{Document, Object, ObjectId};

use super::{
    AnnotationEditError, AnnotationState, AnnotationView, RawXfdfAnnot, TextMarkup,
    add_highlight_with, add_note_with, add_text_markup_with, add_text_note_with_date,
    effective_document, list_on_page, now_pdf_date, parse_xfdf_annots, parse_xfdf_rect, pdf_name,
    pdf_text, required_attribute, set_state, unique_annotation_id,
};
use crate::geometry::Point;

/// The most comments read from one review file.
pub const MAX_XFDF_COMMENTS: usize = 20_000;

/// What replacing an XFDF file with this document's comments would lose.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct XfdfDifference {
    /// Comments in the file that the document does not contain.
    pub missing: usize,
    /// Comments in both whose text or review state differs.
    pub changed: usize,
}

/// What [`merge_xfdf`] did with the comments in a review file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct XfdfMerge {
    /// Comments added because the document did not have them.
    pub added: usize,
    /// Comments updated to the version in the file.
    pub updated: usize,
    /// Comments that differ on both sides; the document's version was kept.
    pub conflicts: usize,
    /// Comments of a kind that cannot be recreated, or replies to nothing.
    pub skipped: usize,
}

/// Compare the comments in `xml` with those in `document`.
///
/// Comments are paired as in [`merge_xfdf`].
///
/// # Errors
///
/// Returns a parse error when `xml` is malformed, or a core error when a page
/// cannot be read.
pub fn xfdf_difference(
    document: &Document,
    xml: &str,
) -> Result<XfdfDifference, AnnotationEditError> {
    let raws = bounded_annots(xml)?;
    let pages = comments_by_page(document)?;
    let mut difference = XfdfDifference::default();
    for (raw, view) in raws.iter().zip(pair(&raws, &pages)) {
        match view {
            None => difference.missing += 1,
            Some(view) if !same_comment(raw, view) => difference.changed += 1,
            Some(_) => {}
        }
    }
    Ok(difference)
}

/// Bring the comments in `xml` into `document`, each exactly once.
///
/// A comment is the same one when page, author, type and `/NM` identifier
/// match, or when everything it says and its date match. Two reviewers may have
/// used one identifier for different comments; the incoming one then gets a new
/// identifier derived from its author, which later merges recognise.
///
/// A comment that differs is updated when the document still holds the version
/// in `base`, the file as it was last merged. Otherwise both sides changed it:
/// the document's version is kept and counted as a conflict, unless
/// `use_shared` asks for the file's version of those comments. A comment only
/// the document changed always keeps its text. Nothing is ever deleted.
///
/// `author` is used for comments that name none. On an error `document` may be
/// partly changed, so merge into a copy.
///
/// # Errors
///
/// Returns a parse or value error for malformed markup, or any error from
/// adding a comment.
pub fn merge_xfdf(
    document: &mut Document,
    xml: &str,
    base: Option<&str>,
    author: &str,
    use_shared: bool,
) -> Result<XfdfMerge, AnnotationEditError> {
    let raws = bounded_annots(xml)?;
    let base = base.map_or_else(|| Ok(Vec::new()), bounded_annots)?;
    let pages = comments_by_page(document)?;
    let current = effective_document(document)?;
    let mut merge = XfdfMerge::default();
    let mut names: HashSet<(usize, String)> = HashSet::new();
    for (page, views) in pages.iter().enumerate() {
        names.extend(views.iter().map(|view| (page, view.id.clone())));
    }
    // Where each identifier used in the file now lives, for replies.
    let mut placed: HashMap<(usize, &str), ObjectId> = HashMap::new();
    let mut waiting = Vec::new();

    for (raw, view) in raws.iter().zip(pair(&raws, &pages)) {
        let page = page_index(raw)?;
        let id = raw.attribute("id").unwrap_or("");
        let Some(view) = view else {
            waiting.push((page, id, raw));
            continue;
        };
        placed.entry((page, id)).or_insert(view.object);
        if same_comment(raw, view) {
            continue;
        }
        let old = base
            .iter()
            .find(|old| page_index(old).ok() == Some(page) && names_view(old, view));
        let theirs_changed = old.is_none_or(|old| said(old) != said(raw));
        let mine_changed = old.is_none_or(|old| !same_comment(old, view));
        if mine_changed && !(theirs_changed && use_shared) {
            // A change on this side alone is an edit still to be shared.
            merge.conflicts += usize::from(theirs_changed);
        } else if creatable(raw) && !view.is_immutable() {
            update(document, &current, view.object, raw)?;
            merge.updated += 1;
        } else {
            merge.skipped += 1;
        }
    }

    // Parents first: each round adds what no longer waits for another comment.
    while !waiting.is_empty() {
        let mut later = Vec::new();
        let before = waiting.len();
        for (page, id, raw) in waiting {
            let parent = raw
                .attribute("replyto")
                .filter(|_| raw.attribute("subtype").is_some_and(is_text));
            let parent = match parent {
                None => None,
                Some(parent) => {
                    let found = placed.get(&(page, parent)).copied().or_else(|| {
                        let views = pages.get(page)?;
                        Some(views.iter().find(|view| view.id == parent)?.object)
                    });
                    let Some(found) = found else {
                        later.push((page, id, raw));
                        continue;
                    };
                    Some(found)
                }
            };
            if !creatable(raw) {
                merge.skipped += 1;
                continue;
            }
            let name = free_name(&names, page, id, raw.attribute("author").unwrap_or(author));
            let object = add(document, page, raw, &name, author, parent)?;
            names.insert((page, name));
            placed.entry((page, id)).or_insert(object);
            merge.added += 1;
        }
        if later.len() == before {
            merge.skipped += later.len();
            break;
        }
        waiting = later;
    }
    Ok(merge)
}

fn bounded_annots(xml: &str) -> Result<Vec<RawXfdfAnnot>, AnnotationEditError> {
    let annotations = parse_xfdf_annots(xml)?;
    if annotations.len() > MAX_XFDF_COMMENTS {
        return Err(AnnotationEditError::XfdfValue {
            name: "annots",
            value: format!("more than {MAX_XFDF_COMMENTS} comments"),
        });
    }
    Ok(annotations)
}

fn comments_by_page(document: &Document) -> Result<Vec<Vec<AnnotationView>>, AnnotationEditError> {
    let current = effective_document(document)?;
    (0..current.page_count()?)
        .map(|page| list_on_page(&current, page))
        .collect()
}

/// The document's comment for each entry of the file, used at most once each.
fn pair<'a>(
    raws: &[RawXfdfAnnot],
    pages: &'a [Vec<AnnotationView>],
) -> Vec<Option<&'a AnnotationView>> {
    let mut used = HashSet::new();
    let mut find = |raw: &RawXfdfAnnot, matches: &dyn Fn(&AnnotationView) -> bool| {
        let page = page_index(raw).ok()?;
        let views = pages.get(page)?;
        let view = views
            .iter()
            .find(|view| !used.contains(&view.object) && matches(view))?;
        used.insert(view.object);
        Some(view)
    };
    // Identifiers first, so an identical twin cannot take a named comment.
    let mut pairs: Vec<_> = raws
        .iter()
        .map(|raw| find(raw, &|view| names_view(raw, view)))
        .collect();
    for (raw, slot) in raws.iter().zip(&mut pairs) {
        if slot.is_none() {
            let id = raw.attribute("id").unwrap_or("");
            let date = raw.attribute("date").unwrap_or("");
            *slot = find(raw, &|view| {
                same_comment(raw, view)
                    && (id.is_empty() || date == view.date.as_deref().unwrap_or(""))
            });
        }
    }
    pairs
}

/// Whether `raw` names `view`: one identifier, author and type.
fn names_view(raw: &RawXfdfAnnot, view: &AnnotationView) -> bool {
    let id = raw.attribute("id").unwrap_or("");
    !id.is_empty()
        && !view.id.is_empty()
        && same_author(raw, view)
        && same_subtype(raw, view)
        && (id == view.id
            || authored(id, &view.author) == view.id
            || id == authored(&view.id, &view.author))
}

/// Whether both sides say the same thing. Dates and rectangles may be
/// normalized by an import, so they are not compared.
fn same_comment(raw: &RawXfdfAnnot, view: &AnnotationView) -> bool {
    raw.contents == view.contents.trim()
        && same_author(raw, view)
        && same_subtype(raw, view)
        && raw.attribute("state").unwrap_or("") == view.state.as_deref().unwrap_or("")
}

/// The parts of a comment a reviewer can change.
fn said(raw: &RawXfdfAnnot) -> (&str, &str) {
    (&raw.contents, raw.attribute("state").unwrap_or(""))
}

/// A comment without an author was given the importing reviewer's name.
fn same_author(raw: &RawXfdfAnnot, view: &AnnotationView) -> bool {
    let author = raw.attribute("author").unwrap_or("");
    author.is_empty() || author == view.author
}

fn same_subtype(raw: &RawXfdfAnnot, view: &AnnotationView) -> bool {
    raw.attribute("subtype")
        .is_some_and(|subtype| subtype.eq_ignore_ascii_case(view.subtype.as_pdf_name()))
}

fn is_text(subtype: &str) -> bool {
    subtype.eq_ignore_ascii_case("Text")
}

/// Whether this kind of comment can be written from its XFDF form.
fn creatable(raw: &RawXfdfAnnot) -> bool {
    raw.attribute("subtype").is_some_and(|subtype| {
        ["Text", "Highlight", "Underline", "StrikeOut"]
            .iter()
            .any(|known| subtype.eq_ignore_ascii_case(known))
    })
}

fn page_index(raw: &RawXfdfAnnot) -> Result<usize, AnnotationEditError> {
    let page = required_attribute(raw, "page")?;
    page.parse().map_err(|_| AnnotationEditError::XfdfValue {
        name: "page",
        value: page.to_owned(),
    })
}

/// The identifier an incoming comment gets when another reviewer already used
/// `id`. It depends only on the author, so every merge finds it again.
fn authored(id: &str, author: &str) -> String {
    let hash = author.bytes().fold(0x811c_9dc5_u32, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    });
    format!("{id}-{hash:08x}")
}

fn free_name(names: &HashSet<(usize, String)>, page: usize, id: &str, author: &str) -> String {
    if !id.is_empty() {
        for name in [id.to_owned(), authored(id, author)] {
            if !names.contains(&(page, name.clone())) {
                return name;
            }
        }
    }
    unique_annotation_id("pdfxi-import-")
}

fn update(
    document: &mut Document,
    current: &Document,
    object: ObjectId,
    raw: &RawXfdfAnnot,
) -> Result<(), AnnotationEditError> {
    let Object::Dictionary(mut dictionary) = current.object(object)? else {
        return Ok(());
    };
    dictionary.insert("Contents".to_owned(), pdf_text(&raw.contents));
    let date = raw
        .attribute("date")
        .filter(|date| !date.is_empty())
        .map_or_else(now_pdf_date, str::to_owned);
    dictionary.insert("M".to_owned(), pdf_text(&date));
    match raw
        .attribute("state")
        .and_then(AnnotationState::from_pdf_name)
    {
        Some(state) => {
            dictionary.insert("State".to_owned(), pdf_name(state.as_pdf_name()));
            dictionary.insert("StateModel".to_owned(), pdf_name("Review"));
        }
        None => {
            dictionary.remove("State");
            dictionary.remove("StateModel");
        }
    }
    document.set_object(object, Object::Dictionary(dictionary))?;
    Ok(())
}

fn add(
    document: &mut Document,
    page: usize,
    raw: &RawXfdfAnnot,
    id: &str,
    author: &str,
    parent: Option<ObjectId>,
) -> Result<ObjectId, AnnotationEditError> {
    let rect = parse_xfdf_rect(required_attribute(raw, "rect")?)?;
    let subtype = required_attribute(raw, "subtype")?;
    let author = raw
        .attribute("author")
        .filter(|value| !value.is_empty())
        .unwrap_or(author);
    let date = raw.attribute("date").filter(|value| !value.is_empty());
    let text = raw.contents.as_str();
    let quads = std::slice::from_ref(&rect);
    let created = if is_text(subtype) {
        match parent {
            Some(_) => add_note_with(document, page, rect, text, author, id, date, parent)?,
            None => {
                let point = Point::new(rect.x0(), rect.y0());
                add_text_note_with_date(document, page, point, text, author, id, date)?
            }
        }
    } else if subtype.eq_ignore_ascii_case("Highlight") {
        add_highlight_with(document, page, quads, text, author, date, Some(id))?
    } else {
        let markup = if subtype.eq_ignore_ascii_case("Underline") {
            TextMarkup::Underline
        } else {
            TextMarkup::StrikeOut
        };
        add_text_markup_with(document, page, quads, text, author, markup, date, Some(id))?
    };
    if let Some(state) = raw
        .attribute("state")
        .and_then(AnnotationState::from_pdf_name)
    {
        set_state(document, page, &created.id, state)?;
    }
    Ok(created.object)
}

#[cfg(test)]
mod tests {
    use super::super::{
        add_highlight, add_square, add_text_note, delete_annotation, export_xfdf, list_annotations,
        reply_to, update_contents,
    };
    use super::*;
    use crate::geometry::Rect;

    fn blank() -> Document {
        Document::from_bytes(include_bytes!("../../../../fixtures/minimal.pdf").to_vec())
            .expect("fixture")
    }

    fn note(document: &mut Document, id: &str, author: &str, text: &str) {
        add_text_note(document, 0, Point::new(20.0, 20.0), text, author, id).expect("note");
    }

    fn texts(document: &Document) -> Vec<String> {
        let mut texts: Vec<_> = list_annotations(document, 0)
            .expect("list")
            .into_iter()
            .map(|view| view.contents)
            .collect();
        texts.sort();
        texts
    }

    /// Merge what `from` shares into `into`, with the last merged file as base.
    fn sync(into: &mut Document, from: &Document, base: &mut Option<String>) -> XfdfMerge {
        let xml = export_xfdf(from).expect("export");
        let merge = merge_xfdf(into, &xml, base.as_deref(), "Me", false).expect("merge");
        *base = Some(xml);
        merge
    }

    #[test]
    fn repeated_merges_add_each_comment_once() {
        let (mut ann, mut ben, mut base) = (blank(), blank(), None);
        let area = Rect::new(10.0, 10.0, 60.0, 30.0).expect("rect");
        let first = add_highlight(&mut ann, 0, &[area], "First", "Ann").expect("highlight");
        assert_eq!(sync(&mut ben, &ann, &mut base).added, 1);
        assert_eq!(sync(&mut ben, &ann, &mut base), XfdfMerge::default());

        // The reported failure: a second highlight, plus a reply to a reply.
        add_highlight(&mut ann, 0, &[area], "Second", "Ann").expect("highlight");
        let reply = reply_to(&mut ann, 0, &first.id, "Reply", "Ann").expect("reply");
        reply_to(&mut ann, 0, &reply.id, "Nested", "Ann").expect("nested reply");
        assert_eq!(sync(&mut ben, &ann, &mut base).added, 3);
        assert_eq!(texts(&ben), ["First", "Nested", "Reply", "Second"]);
        let nested = list_annotations(&ben, 0).expect("list");
        let nested = nested.iter().find(|view| view.contents == "Nested");
        assert_eq!(
            nested.and_then(|view| view.parent_id.as_deref()),
            Some(&*reply.id)
        );

        // And back: Ann already has everything Ben would share.
        let shared = export_xfdf(&ben).expect("export");
        assert_eq!(
            xfdf_difference(&ann, &shared).expect("compare"),
            XfdfDifference::default()
        );
        assert_eq!(sync(&mut ann, &ben, &mut None), XfdfMerge::default());
    }

    #[test]
    fn replies_listed_before_their_parent_are_kept() {
        let mut ann = blank();
        note(&mut ann, "parent", "Ann", "Parent");
        reply_to(&mut ann, 0, "parent", "Reply", "Ann").expect("reply");
        let xml = export_xfdf(&ann).expect("export");
        let mut lines: Vec<_> = xml.lines().collect();
        let at = lines
            .iter()
            .position(|line| line.contains(">Parent<"))
            .expect("parent");
        lines.swap(at, at + 1);
        let mut ben = blank();
        let merge = merge_xfdf(&mut ben, &lines.join("\n"), None, "Me", false).expect("merge");
        assert_eq!((merge.added, merge.skipped), (2, 0));

        // A reply whose parent is nowhere is reported, not lost quietly.
        lines.retain(|line| !line.contains(">Parent<"));
        let merge = merge_xfdf(&mut blank(), &lines.join("\n"), None, "Me", false).expect("merge");
        assert_eq!((merge.added, merge.skipped), (0, 1));
    }

    #[test]
    fn a_change_on_one_side_is_taken_and_on_both_sides_is_asked() {
        let (mut ann, mut ben, mut base) = (blank(), blank(), None);
        note(&mut ann, "n", "Ann", "Draft");
        sync(&mut ben, &ann, &mut base);

        // Only Ann changed it: that is an update.
        update_contents(&mut ann, 0, "n", "Better").expect("edit");
        set_state(&mut ann, 0, "n", AnnotationState::Accepted).expect("resolve");
        assert_eq!(sync(&mut ben, &ann, &mut base).updated, 1);
        assert_eq!(texts(&ben), ["Better"]);

        // Only Ben changed it: his edit survives a repeated import.
        update_contents(&mut ben, 0, "n", "Ben's words").expect("edit");
        let same = export_xfdf(&ann).expect("export");
        let merge = merge_xfdf(&mut ben, &same, base.as_deref(), "Me", false).expect("merge");
        assert_eq!(merge, XfdfMerge::default());
        assert_eq!(texts(&ben), ["Ben's words"]);

        // Both changed it: Ben's stays until he asks for Ann's.
        update_contents(&mut ann, 0, "n", "Ann's words").expect("edit");
        let xml = export_xfdf(&ann).expect("export");
        let merge = merge_xfdf(&mut ben, &xml, base.as_deref(), "Me", false).expect("merge");
        assert_eq!(merge.conflicts, 1);
        assert_eq!(texts(&ben), ["Ben's words"]);
        let merge = merge_xfdf(&mut ben, &xml, base.as_deref(), "Me", true).expect("merge");
        assert_eq!((merge.updated, merge.conflicts), (1, 0));
        assert_eq!(texts(&ben), ["Ann's words"]);
    }

    #[test]
    fn two_reviewers_using_one_identifier_keep_both_comments() {
        let (mut ann, mut ben, mut base) = (blank(), blank(), None);
        note(&mut ann, "pdfxi-note-1", "Ann", "From Ann");
        note(&mut ben, "pdfxi-note-1", "Ben", "From Ben");
        let compared = xfdf_difference(&ben, &export_xfdf(&ann).expect("export"));
        assert_eq!(compared.expect("compare").missing, 1);
        assert_eq!(sync(&mut ben, &ann, &mut base).added, 1);
        update_contents(&mut ann, 0, "pdfxi-note-1", "Ann again").expect("edit");
        assert_eq!(sync(&mut ben, &ann, &mut base).updated, 1);
        assert_eq!(texts(&ben), ["Ann again", "From Ben"]);
        // Ann recognises her own comment under its new name.
        assert_eq!(sync(&mut ann, &ben, &mut None).added, 1);
        assert_eq!(texts(&ann), ["Ann again", "From Ben"]);
    }

    #[test]
    fn known_drawings_pass_and_unknown_ones_are_counted() {
        let mut ann = blank();
        note(&mut ann, "n", "Ann", "Note");
        let area = Rect::new(10.0, 10.0, 60.0, 30.0).expect("rect");
        add_square(&mut ann, 0, area, "", "Ann").expect("square");
        let mut copy = ann.clone();
        assert_eq!(sync(&mut copy, &ann, &mut None), XfdfMerge::default());
        let merge = sync(&mut blank(), &ann, &mut None);
        assert_eq!((merge.added, merge.skipped), (1, 1));
    }

    #[test]
    fn a_deleted_comment_can_be_imported_again_and_too_many_are_refused() {
        let (mut ann, mut ben, mut base) = (blank(), blank(), None);
        note(&mut ann, "n", "", "Unsigned");
        sync(&mut ben, &ann, &mut base);
        assert_eq!(sync(&mut ben, &ann, &mut base), XfdfMerge::default());
        delete_annotation(&mut ben, 0, "n").expect("delete");
        assert_eq!(sync(&mut ben, &ann, &mut base).added, 1);

        let one = "<annot page=\"0\" subtype=\"Text\" rect=\"1,1,9,9\"/>";
        let xml = format!("<annots>{}</annots>", one.repeat(MAX_XFDF_COMMENTS + 1));
        assert!(merge_xfdf(&mut ben, &xml, None, "Me", false).is_err());
    }
}
