//! Deterministic coverage for [`pdfxi_edit::move_annotation`].
//!
//! Every test loads `fixtures/minimal.pdf`, writes a real annotation through the
//! public library API, moves it, and reads the geometry back from a reparsed
//! document. The appearance streams are checked to stay relative to `/Rect`, so
//! a viewer that maps the form onto the annotation rectangle draws the moved
//! marker at its new place without a library-side appearance rewrite.

use std::path::PathBuf;

use pdfxi_core::{Dictionary, Document, Object, ObjectId};
use pdfxi_edit::document_annotations::{delete_annotation_object, move_annotation_object};
use pdfxi_edit::{
    AnnotationEditError, AnnotationSubtype, Point, Rect, add_callout, add_highlight, add_ink,
    add_line, add_polygon, add_square, add_text_note, list_annotations, move_annotation, reply_to,
};

/// Read the deterministic one-page letter fixture.
fn fixture_bytes() -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/minimal.pdf");
    std::fs::read(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn open() -> Document {
    Document::from_bytes(fixture_bytes()).expect("parse the fixture")
}

fn rect(x0: f32, y0: f32, x1: f32, y1: f32) -> Rect {
    Rect::new(x0, y0, x1, y1).expect("test rectangle")
}

/// Save every staged change and parse the result, like the session write path.
fn reopen(document: &Document) -> Document {
    let bytes = document.save_incremental().expect("stage the changes");
    Document::from_bytes(bytes).expect("reparse the staged document")
}

/// Find the indirect annotation object and dictionary for an `/NM` identifier.
fn annotation_object(document: &Document, page: usize, id: &str) -> (ObjectId, Dictionary) {
    let page = document.page(page).expect("page metadata");
    let page_dictionary = document
        .object(page.id)
        .expect("page object")
        .as_dictionary()
        .expect("page dictionary")
        .clone();
    let items = match page_dictionary.get("Annots") {
        Some(Object::Array(items)) => items.clone(),
        Some(Object::Reference(reference)) => document
            .object(*reference)
            .expect("annots array")
            .as_array()
            .expect("/Annots array")
            .to_vec(),
        None => Vec::new(),
        other => panic!("unexpected /Annots value: {other:?}"),
    };
    for item in items {
        let Some(object_id) = item.as_reference() else {
            continue;
        };
        let Some(dictionary) = document
            .object(object_id)
            .ok()
            .and_then(|value| value.as_dictionary().cloned())
        else {
            continue;
        };
        let found = match dictionary.get("NM") {
            Some(Object::String(bytes)) => Some(pdfxi_core::decode_text_string(bytes)),
            _ => None,
        };
        if found.as_deref() == Some(id) {
            return (object_id, dictionary);
        }
    }
    panic!("annotation {id:?} not found on page 0");
}

fn numbers(dictionary: &Dictionary, key: &str) -> Vec<f64> {
    dictionary
        .get(key)
        .and_then(Object::as_array)
        .unwrap_or_else(|| panic!("/{key} must be a numeric array"))
        .iter()
        .map(|item| item.as_f64().expect("/{key} entry is a number"))
        .collect()
}

fn appearance_bytes(document: &Document, dictionary: &Dictionary) -> Vec<u8> {
    let reference = dictionary
        .get("AP")
        .and_then(Object::as_dictionary)
        .and_then(|appearance| appearance.get("N"))
        .and_then(Object::as_reference)
        .expect("AP /N reference");
    match document.object(reference).expect("appearance object") {
        Object::Stream { data, .. } => data.clone(),
        other => panic!("appearance is not a stream: {other:?}"),
    }
}
#[test]
fn move_note_translates_the_rect_and_survives_save_and_reopen() {
    let mut document = open();
    let note = add_text_note(
        &mut document,
        0,
        Point::new(100.0, 120.0),
        "Please check the total",
        "Reviewer",
        "note-1",
    )
    .expect("add note");
    let before = list_annotations(&document, 0).expect("list")[0].rect;
    assert_eq!(before, rect(100.0, 120.0, 124.0, 144.0));

    let moved = move_annotation(&mut document, 0, "note-1", 15.0, -10.0).expect("move");
    assert_eq!(moved.id, "note-1");
    assert_eq!(moved.object, note.object);
    assert_eq!(moved.subtype, AnnotationSubtype::Text);
    let after = list_annotations(&document, 0).expect("list")[0].rect;
    assert_eq!(after, rect(115.0, 110.0, 139.0, 134.0));

    let reopened = reopen(&document);
    let saved = list_annotations(&reopened, 0).expect("list saved");
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].rect, rect(115.0, 110.0, 139.0, 134.0));
    assert_eq!(saved[0].contents, "Please check the total");
}

#[test]
fn move_ink_translates_every_point_of_every_stroke() {
    let mut document = open();
    add_ink(
        &mut document,
        0,
        &[
            vec![Point::new(100.0, 100.0), Point::new(120.0, 140.0)],
            vec![
                Point::new(200.0, 200.0),
                Point::new(220.0, 230.0),
                Point::new(240.0, 210.0),
            ],
        ],
        2.0,
        "Circle this",
        "Reviewer",
    )
    .expect("add ink");
    let id = list_annotations(&document, 0).expect("list")[0].id.clone();
    let before = list_annotations(&document, 0).expect("list")[0].clone();

    move_annotation(&mut document, 0, &id, 12.5, -7.0).expect("move ink");
    let after = &list_annotations(&document, 0).expect("list")[0];
    assert_eq!(
        after.ink_paths,
        vec![
            vec![Point::new(112.5, 93.0), Point::new(132.5, 133.0)],
            vec![
                Point::new(212.5, 193.0),
                Point::new(232.5, 223.0),
                Point::new(252.5, 203.0),
            ],
        ]
    );
    assert_eq!(after.rect.x0(), before.rect.x0() + 12.5);
    assert_eq!(after.rect.y0(), before.rect.y0() - 7.0);

    let reopened = reopen(&document);
    let saved = &list_annotations(&reopened, 0).expect("list saved")[0];
    assert_eq!(saved.ink_paths, after.ink_paths);
    assert_eq!(saved.rect, after.rect);
}

#[test]
fn move_markup_translates_quads_and_keeps_the_appearance_rect_relative() {
    let mut document = open();
    add_highlight(
        &mut document,
        0,
        &[
            rect(100.0, 300.0, 200.0, 316.0),
            rect(100.0, 320.0, 180.0, 336.0),
        ],
        "Highlighted",
        "Reviewer",
    )
    .expect("add highlight");

    let staged = reopen(&document);
    let id = list_annotations(&staged, 0).expect("list")[0].id.clone();
    let (_, before_dictionary) = annotation_object(&staged, 0, &id);
    let before_quads = numbers(&before_dictionary, "QuadPoints");
    let before_appearance = appearance_bytes(&staged, &before_dictionary);

    move_annotation(&mut document, 0, &id, 8.0, 4.0).expect("move markup");
    let reopened = reopen(&document);
    let view = &list_annotations(&reopened, 0).expect("list")[0];
    assert_eq!(view.quads[0], rect(108.0, 304.0, 208.0, 320.0));
    assert_eq!(view.quads[1], rect(108.0, 324.0, 188.0, 340.0));

    let (_, after_dictionary) = annotation_object(&reopened, 0, &view.id);
    let after_quads = numbers(&after_dictionary, "QuadPoints");
    assert_eq!(after_quads.len(), before_quads.len());
    for (index, (before, after)) in before_quads.iter().zip(&after_quads).enumerate() {
        let shift = if index % 2 == 0 { 8.0 } else { 4.0 };
        assert!((after - before - shift).abs() < 1e-6, "quad entry {index}");
    }
    assert_eq!(
        appearance_bytes(&reopened, &after_dictionary),
        before_appearance,
        "the highlight appearance is relative to /Rect and must not be rewritten"
    );
}
#[test]
fn move_line_and_polygon_translate_their_absolute_geometry() {
    let mut document = open();
    let line = add_line(
        &mut document,
        0,
        Point::new(100.0, 100.0),
        Point::new(200.0, 150.0),
        "Line",
        "Reviewer",
    )
    .expect("add line");
    add_polygon(
        &mut document,
        0,
        &[
            Point::new(300.0, 400.0),
            Point::new(360.0, 400.0),
            Point::new(330.0, 460.0),
        ],
        "Polygon",
        "Reviewer",
    )
    .expect("add polygon");

    move_annotation(&mut document, 0, &line.id, 5.0, 7.0).expect("move line");
    let views = list_annotations(&document, 0).expect("list");
    let line_view = views.iter().find(|view| view.id == line.id).expect("line");
    assert_eq!(
        line_view.line,
        Some((Point::new(105.0, 107.0), Point::new(205.0, 157.0)))
    );

    let polygon = views
        .iter()
        .find(|view| view.kind == Some(pdfxi_edit::AnnotationKind::Polygon))
        .expect("polygon");
    let polygon_id = polygon.id.clone();
    move_annotation(&mut document, 0, &polygon_id, -10.0, 20.0).expect("move polygon");
    let reopened = reopen(&document);
    let views = list_annotations(&reopened, 0).expect("list saved");
    let polygon = views
        .iter()
        .find(|view| view.id == polygon_id)
        .expect("polygon");
    assert_eq!(
        polygon.vertices,
        vec![
            Point::new(290.0, 420.0),
            Point::new(350.0, 420.0),
            Point::new(320.0, 480.0),
        ]
    );
}

#[test]
fn move_leaves_rectangle_differences_unchanged() {
    let mut document = open();
    let square = add_square(
        &mut document,
        0,
        rect(100.0, 100.0, 200.0, 180.0),
        "Square",
        "Reviewer",
    )
    .expect("add square");

    // `/RD` is written by other producers, not this crate; stage it directly and
    // reparse so the move sees it in the document it reads.
    let mut staged = reopen(&document);
    let (object, mut dictionary) = annotation_object(&staged, 0, &square.id);
    let before_rect = numbers(&dictionary, "Rect");
    dictionary.insert(
        "RD".to_owned(),
        Object::Array(vec![
            Object::Real(1.0),
            Object::Real(-2.0),
            Object::Real(3.0),
            Object::Real(-4.0),
        ]),
    );
    staged
        .set_object(object, Object::Dictionary(dictionary))
        .expect("stage /RD");

    move_annotation(&mut staged, 0, &square.id, 20.0, 10.0).expect("move square");
    let reopened = reopen(&staged);
    let (_, dictionary) = annotation_object(&reopened, 0, &square.id);
    assert_eq!(
        numbers(&dictionary, "RD"),
        vec![1.0, -2.0, 3.0, -4.0],
        "/RD is an inset from /Rect, so a move must leave it unchanged"
    );
    let after_rect = numbers(&dictionary, "Rect");
    assert_eq!(after_rect[0], before_rect[0] + 20.0);
    assert_eq!(after_rect[1], before_rect[1] + 10.0);
    assert_eq!(after_rect[2], before_rect[2] + 20.0);
    assert_eq!(after_rect[3], before_rect[3] + 10.0);
}

#[test]
fn move_rejects_non_finite_deltas_without_mutating() {
    let mut document = open();
    add_text_note(
        &mut document,
        0,
        Point::new(90.0, 90.0),
        "Fixed",
        "Reviewer",
        "note-fixed",
    )
    .expect("add note");
    let before = list_annotations(&document, 0).expect("list")[0].rect;

    for (dx, dy) in [
        (f32::NAN, 0.0),
        (0.0, f32::INFINITY),
        (f32::NEG_INFINITY, 0.0),
    ] {
        let error = move_annotation(&mut document, 0, "note-fixed", dx, dy)
            .expect_err("non-finite delta is rejected");
        assert!(
            matches!(error, AnnotationEditError::Geometry(_)),
            "unexpected error: {error:?}"
        );
    }
    let after = list_annotations(&document, 0).expect("list")[0].rect;
    assert_eq!(after, before);
}

#[test]
fn move_rejects_an_unknown_annotation() {
    let mut document = open();
    let error =
        move_annotation(&mut document, 0, "missing", 1.0, 1.0).expect_err("unknown id is rejected");
    assert!(matches!(
        error,
        AnnotationEditError::AnnotationNotFound { .. }
    ));
}
/// Replace one annotation dictionary through a mutation callback.
fn edit_annotation(
    document: &mut Document,
    object: ObjectId,
    update: impl FnOnce(&mut Dictionary),
) {
    let mut dictionary = document
        .object(object)
        .expect("annotation object")
        .as_dictionary()
        .expect("annotation dictionary")
        .clone();
    update(&mut dictionary);
    document
        .set_object(object, Object::Dictionary(dictionary))
        .expect("stage the annotation dictionary");
}

/// A rectangle as `[x0, y0, x1, y1]` numbers from a dictionary.
fn rect_values(dictionary: &Dictionary) -> [f64; 4] {
    let values = numbers(dictionary, "Rect");
    [values[0], values[1], values[2], values[3]]
}

#[test]
fn object_move_uses_the_clicked_annotation_not_the_first_duplicate_nm() {
    let mut document = open();
    add_text_note(
        &mut document,
        0,
        Point::new(90.0, 90.0),
        "First",
        "Reviewer",
        "first",
    )
    .expect("first note");
    add_text_note(
        &mut document,
        0,
        Point::new(300.0, 90.0),
        "Second",
        "Reviewer",
        "second",
    )
    .expect("second note");
    document = reopen(&document);
    let views = list_annotations(&document, 0).expect("list");
    let first = views[0].clone();
    let second = views[1].clone();
    edit_annotation(&mut document, first.object, |dictionary| {
        dictionary.insert(
            "NM".to_owned(),
            pdfxi_core::Object::String(pdfxi_core::encode_text_string("duplicate")),
        );
    });
    edit_annotation(&mut document, second.object, |dictionary| {
        dictionary.insert(
            "NM".to_owned(),
            pdfxi_core::Object::String(pdfxi_core::encode_text_string("duplicate")),
        );
    });

    move_annotation_object(&mut document, 0, second.object, 15.0, 5.0)
        .expect("the clicked object moves");

    let reopened = reopen(&document);
    let after = list_annotations(&reopened, 0).expect("list");
    let moved_first = after
        .iter()
        .find(|view| view.object == first.object)
        .expect("first is still present");
    let moved_second = after
        .iter()
        .find(|view| view.object == second.object)
        .expect("second is still present");
    assert_eq!(
        (moved_first.rect.x0(), moved_first.rect.y0()),
        (first.rect.x0(), first.rect.y0()),
        "the first annotation with the same /NM must not move"
    );
    assert_eq!(
        (moved_second.rect.x0(), moved_second.rect.y0()),
        (second.rect.x0() + 15.0, second.rect.y0() + 5.0)
    );
}

#[test]
fn nm_less_annotations_move_and_delete_independently_by_object() {
    let mut document = open();
    add_text_note(
        &mut document,
        0,
        Point::new(80.0, 80.0),
        "Left",
        "Reviewer",
        "left",
    )
    .expect("left note");
    add_text_note(
        &mut document,
        0,
        Point::new(300.0, 80.0),
        "Right",
        "Reviewer",
        "right",
    )
    .expect("right note");
    document = reopen(&document);
    let views = list_annotations(&document, 0).expect("list");
    let left = views[0].clone();
    let right = views[1].clone();
    for object in [left.object, right.object] {
        edit_annotation(&mut document, object, |dictionary| {
            dictionary.remove("NM");
        });
    }
    let views = list_annotations(&document, 0).expect("list");
    assert!(views.iter().all(|view| view.id.is_empty()), "{views:?}");

    move_annotation_object(&mut document, 0, left.object, 10.0, 0.0).expect("left moves by object");
    let reopened = reopen(&document);
    let after = list_annotations(&reopened, 0).expect("list");
    let moved_left = after
        .iter()
        .find(|view| view.object == left.object)
        .expect("left present");
    let unmoved_right = after
        .iter()
        .find(|view| view.object == right.object)
        .expect("right present");
    assert_eq!(moved_left.rect.x0(), left.rect.x0() + 10.0);
    assert_eq!(unmoved_right.rect.x0(), right.rect.x0());

    delete_annotation_object(&mut document, 0, right.object).expect("right deletes by object");
    let reopened = reopen(&document);
    let remaining = list_annotations(&reopened, 0).expect("list");
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].object, left.object);
}

#[test]
fn locked_and_read_only_annotations_refuse_move_and_delete() {
    for flags in [1_i64 << 7, 1_i64 << 6] {
        let mut document = open();
        add_text_note(
            &mut document,
            0,
            Point::new(100.0, 100.0),
            "Immutable",
            "Reviewer",
            "immutable",
        )
        .expect("note");
        document = reopen(&document);
        let view = list_annotations(&document, 0).expect("list")[0].clone();
        edit_annotation(&mut document, view.object, |dictionary| {
            dictionary.insert("F".to_owned(), Object::Integer(flags));
        });
        let view = list_annotations(&document, 0).expect("list")[0].clone();
        assert!(view.is_immutable(), "flags {flags} must be immutable");
        assert!(view.is_visible(), "flags {flags} stay visible");

        let error = move_annotation(&mut document, 0, "immutable", 5.0, 5.0)
            .expect_err("a locked note refuses the move");
        assert!(
            matches!(error, AnnotationEditError::ImmutableAnnotation { .. }),
            "unexpected move error: {error:?}"
        );
        let error = delete_annotation_object(&mut document, 0, view.object)
            .expect_err("a locked note refuses deletion");
        assert!(
            matches!(error, AnnotationEditError::ImmutableAnnotation { .. }),
            "unexpected delete error: {error:?}"
        );
        assert_eq!(list_annotations(&document, 0).expect("list").len(), 1);
    }
}

#[test]
fn hidden_and_no_view_flags_suppress_visibility() {
    let mut document = open();
    for id in ["hidden", "no-view", "visible"] {
        add_text_note(&mut document, 0, Point::new(90.0, 90.0), id, "Reviewer", id).expect("note");
    }
    document = reopen(&document);
    let views = list_annotations(&document, 0).expect("list");
    edit_annotation(&mut document, views[0].object, |dictionary| {
        dictionary.insert("F".to_owned(), Object::Integer(1 << 1));
    });
    edit_annotation(&mut document, views[1].object, |dictionary| {
        dictionary.insert("F".to_owned(), Object::Integer(1 << 5));
    });
    let views = list_annotations(&document, 0).expect("list");
    assert!(!views[0].is_visible(), "Hidden must not be visible");
    assert!(!views[1].is_visible(), "NoView must not be visible");
    assert!(views[2].is_visible());
}

/// The page `/Annots` array exactly as stored, following an indirect array.
fn page_annots(document: &Document) -> Vec<Object> {
    let page = document.page(0).expect("page metadata");
    let dictionary = document
        .object(page.id)
        .expect("page object")
        .as_dictionary()
        .expect("page dictionary")
        .clone();
    match dictionary.get("Annots") {
        Some(Object::Array(items)) => items.clone(),
        Some(Object::Reference(reference)) => document
            .object(*reference)
            .expect("annots array")
            .as_array()
            .expect("/Annots array")
            .to_vec(),
        None => Vec::new(),
        other => panic!("unexpected /Annots value: {other:?}"),
    }
}

/// Append `object` to the page `/Annots` array (direct or indirect).
fn append_to_page_annots(document: &mut Document, object: ObjectId) {
    let page = document.page(0).expect("page metadata");
    let page_id = page.id;
    let mut dictionary = document
        .object(page_id)
        .expect("page object")
        .as_dictionary()
        .expect("page dictionary")
        .clone();
    match dictionary.get("Annots").cloned() {
        Some(Object::Array(mut items)) => {
            items.push(Object::Reference(object));
            dictionary.insert("Annots".to_owned(), Object::Array(items));
        }
        Some(Object::Reference(array_id)) => {
            let mut items = document
                .object(array_id)
                .expect("annots array")
                .as_array()
                .expect("/Annots array")
                .to_vec();
            items.push(Object::Reference(object));
            document
                .set_object(array_id, Object::Array(items))
                .expect("stage the annots array");
        }
        None => {
            dictionary.insert(
                "Annots".to_owned(),
                Object::Array(vec![Object::Reference(object)]),
            );
        }
        other => panic!("unexpected /Annots value: {other:?}"),
    }
    document
        .set_object(page_id, Object::Dictionary(dictionary))
        .expect("stage the page dictionary");
}

/// T-0448 item 8: a popup listed in `/Annots` must lose its reference before
/// its dictionary is nulled, so deleting a reply never leaves a null entry.
#[test]
fn deleting_a_reply_with_a_popup_leaves_no_null_annots_entries() {
    let mut document = open();
    let root = add_text_note(
        &mut document,
        0,
        Point::new(90.0, 90.0),
        "Root",
        "Reviewer",
        "root",
    )
    .expect("root note");
    reply_to(&mut document, 0, "root", "Reply", "Reviewer").expect("reply");
    document = reopen(&document);
    let reply = list_annotations(&document, 0)
        .expect("list")
        .into_iter()
        .find(|view| view.parent_object == Some(root.object))
        .expect("reply view");

    // A /Popup dictionary for the reply, listed in /Annots the way some
    // interactive producers do.
    let popup_id = ObjectId::new(document.allocate_object_number().expect("object number"), 0);
    let mut popup = Dictionary::new();
    popup.insert("Type".to_owned(), Object::Name("Annot".to_owned()));
    popup.insert("Subtype".to_owned(), Object::Name("Popup".to_owned()));
    popup.insert(
        "Rect".to_owned(),
        Object::Array(vec![
            Object::Real(400.0),
            Object::Real(400.0),
            Object::Real(600.0),
            Object::Real(500.0),
        ]),
    );
    popup.insert("Parent".to_owned(), Object::Reference(reply.object));
    document
        .set_object(popup_id, Object::Dictionary(popup))
        .expect("stage the popup");
    edit_annotation(&mut document, reply.object, |dictionary| {
        dictionary.insert("Popup".to_owned(), Object::Reference(popup_id));
    });
    append_to_page_annots(&mut document, popup_id);
    // `object()` reads the source bytes; reparse so the staged page array, the
    // reply `/Popup` and the popup dictionary are all visible together.
    document = reopen(&document);
    assert_eq!(
        page_annots(&document).len(),
        3,
        "the array lists the root, the reply and the popup: {:?}",
        page_annots(&document)
    );

    delete_annotation_object(&mut document, 0, reply.object).expect("the reply deletes");
    let reopened = reopen(&document);
    let items = page_annots(&reopened);
    assert_eq!(items.len(), 1, "only the root may remain: {items:?}");
    assert!(
        !items
            .iter()
            .any(|item| item.as_reference() == Some(popup_id)),
        "the popup reference must be removed, not left as null: {items:?}"
    );
    for item in &items {
        if let Some(id) = item.as_reference() {
            assert!(
                matches!(reopened.object(id).expect("object"), Object::Dictionary(_)),
                "no /Annots entry may resolve to null: {item:?}"
            );
        }
    }
    assert_eq!(
        list_annotations(&reopened, 0).expect("list").len(),
        1,
        "the root thread survives the reply delete"
    );
    assert!(matches!(
        reopened.object(popup_id).expect("popup object"),
        Object::Null
    ));
}

#[test]
fn thread_replies_and_popup_move_with_the_root_and_delete_together() {
    let mut document = open();
    let root = add_text_note(
        &mut document,
        0,
        Point::new(90.0, 90.0),
        "Root",
        "Reviewer",
        "root",
    )
    .expect("root note");
    reply_to(&mut document, 0, "root", "Reply", "Reviewer").expect("reply");
    document = reopen(&document);
    let root_view = list_annotations(&document, 0)
        .expect("list")
        .into_iter()
        .find(|view| view.object == root.object)
        .expect("root view");
    let reply_view = list_annotations(&document, 0)
        .expect("list")
        .into_iter()
        .find(|view| view.parent_object == Some(root.object))
        .expect("reply view");
    assert_eq!(
        reply_view.rect, root_view.rect,
        "the reply shares the root rect"
    );

    // Attach a /Popup dictionary the way an interactive viewer does.
    let popup_id = ObjectId::new(document.allocate_object_number().expect("object number"), 0);
    let mut popup = Dictionary::new();
    popup.insert("Type".to_owned(), Object::Name("Annot".to_owned()));
    popup.insert("Subtype".to_owned(), Object::Name("Popup".to_owned()));
    popup.insert(
        "Rect".to_owned(),
        Object::Array(vec![
            Object::Real(400.0),
            Object::Real(400.0),
            Object::Real(600.0),
            Object::Real(500.0),
        ]),
    );
    popup.insert("Parent".to_owned(), Object::Reference(root.object));
    document
        .set_object(popup_id, Object::Dictionary(popup))
        .expect("stage the popup");
    edit_annotation(&mut document, root.object, |dictionary| {
        dictionary.insert("Popup".to_owned(), Object::Reference(popup_id));
    });

    move_annotation_object(&mut document, 0, root.object, 12.0, -7.0)
        .expect("the thread root moves its replies");

    let reopened = reopen(&document);
    let views = list_annotations(&reopened, 0).expect("list");
    let moved_root = views
        .iter()
        .find(|view| view.object == root.object)
        .expect("root present");
    let moved_reply = views
        .iter()
        .find(|view| view.object == reply_view.object)
        .expect("reply present");
    assert_eq!(moved_root.rect.x0(), root_view.rect.x0() + 12.0);
    assert_eq!(moved_root.rect.y0(), root_view.rect.y0() - 7.0);
    assert_eq!(
        (moved_reply.rect.x0(), moved_reply.rect.y0()),
        (reply_view.rect.x0() + 12.0, reply_view.rect.y0() - 7.0),
        "one root move must translate the reply by the same delta"
    );
    let popup_object = reopened.object(popup_id).expect("popup object");
    let popup_dictionary = popup_object.as_dictionary().expect("popup dictionary");
    assert_eq!(
        rect_values(popup_dictionary),
        [412.0, 393.0, 612.0, 493.0],
        "the popup follows the thread root"
    );
    assert_eq!(views.len(), 2);

    delete_annotation_object(&mut document, 0, root.object).expect("the thread deletes");
    let reopened = reopen(&document);
    assert!(
        list_annotations(&reopened, 0).expect("list").is_empty(),
        "deleting the root removes the reply too"
    );
    assert!(matches!(
        reopened.object(popup_id).expect("popup object"),
        Object::Null
    ));
}

#[test]
fn the_certificate_signature_note_is_created_locked() {
    let mut document = open();
    add_text_note(
        &mut document,
        0,
        Point::new(100.0, 100.0),
        "Digitally signed by PDFXI",
        "Signer",
        "pdfxi-signature-1",
    )
    .expect("signature note");
    document = reopen(&document);
    let view = list_annotations(&document, 0).expect("list")[0].clone();
    assert!(
        view.is_immutable(),
        "the signature appearance must be locked"
    );
    assert!(view.is_visible(), "the signature appearance stays visible");
    assert_eq!(view.flags, (1 << 2) | (1 << 7));
    let error = move_annotation(&mut document, 0, "pdfxi-signature-1", 10.0, 0.0)
        .expect_err("a signed appearance cannot move");
    assert!(matches!(
        error,
        AnnotationEditError::ImmutableAnnotation { .. }
    ));
    let error = delete_annotation_object(&mut document, 0, view.object)
        .expect_err("a signed appearance cannot be deleted");
    assert!(matches!(
        error,
        AnnotationEditError::ImmutableAnnotation { .. }
    ));
}

/// Clone the dictionary stored in an indirect object.
fn dictionary_of(document: &Document, object: ObjectId) -> Dictionary {
    document
        .object(object)
        .expect("indirect object")
        .as_dictionary()
        .expect("dictionary")
        .clone()
}

/// Read an indirect array object as `f64` values.
fn object_numbers(document: &Document, object: ObjectId) -> Vec<f64> {
    document
        .object(object)
        .expect("indirect geometry object")
        .as_array()
        .expect("indirect geometry array")
        .iter()
        .map(|item| item.as_f64().expect("geometry entry is a number"))
        .collect()
}

/// Replace one direct geometry array with a reference to a new array object.
fn make_geometry_indirect(document: &mut Document, annotation: ObjectId, key: &str) -> ObjectId {
    let mut dictionary = dictionary_of(document, annotation);
    let items = dictionary
        .get(key)
        .and_then(Object::as_array)
        .unwrap_or_else(|| panic!("/{key} must be a direct array"))
        .to_vec();
    let number = document.allocate_object_number().expect("object number");
    let reference = ObjectId::new(number, 0);
    document
        .set_object(reference, Object::Array(items))
        .expect("stage the indirect geometry");
    dictionary.insert(key.to_owned(), Object::Reference(reference));
    document
        .set_object(annotation, Object::Dictionary(dictionary))
        .expect("stage the annotation");
    reference
}

/// Read an annotation's `/Rect` through the staged state, like the shell does.
fn listed_rect(document: &Document, object: ObjectId) -> [f64; 4] {
    let view = list_annotations(document, 0)
        .expect("list annotations")
        .into_iter()
        .find(|view| view.object == object)
        .expect("annotation view");
    [
        f64::from(view.rect.x0()),
        f64::from(view.rect.y0()),
        f64::from(view.rect.x1()),
        f64::from(view.rect.y1()),
    ]
}

#[test]
fn indirect_geometry_references_are_translated_and_saved() {
    let mut document = open();
    let highlight = add_highlight(
        &mut document,
        0,
        &[rect(100.0, 600.0, 200.0, 620.0)],
        "Highlight",
        "Reviewer",
    )
    .expect("add highlight");
    let line = add_line(
        &mut document,
        0,
        Point::new(100.0, 300.0),
        Point::new(200.0, 350.0),
        "Line",
        "Reviewer",
    )
    .expect("add line");
    let polygon = add_polygon(
        &mut document,
        0,
        &[
            Point::new(300.0, 400.0),
            Point::new(360.0, 400.0),
            Point::new(330.0, 460.0),
        ],
        "Polygon",
        "Reviewer",
    )
    .expect("add polygon");
    let callout = add_callout(
        &mut document,
        0,
        rect(100.0, 500.0, 240.0, 540.0),
        Point::new(260.0, 520.0),
        "Callout",
        12.0,
        "Reviewer",
    )
    .expect("add callout");
    document = reopen(&document);

    let annotations = [
        highlight.object,
        line.object,
        polygon.object,
        callout.object,
    ];
    let keys = ["QuadPoints", "L", "Vertices", "CL"];
    let mut references = Vec::new();
    for (annotation, key) in annotations.iter().zip(keys) {
        references.push(make_geometry_indirect(&mut document, *annotation, key));
    }
    document = reopen(&document);

    let mut before = Vec::new();
    for (index, reference) in references.iter().enumerate() {
        before.push((
            object_numbers(&document, *reference),
            rect_values(&dictionary_of(&document, annotations[index])),
        ));
    }

    let dx = 7.5_f32;
    let dy = -3.25_f32;
    for annotation in annotations {
        move_annotation_object(&mut document, 0, annotation, dx, dy)
            .expect("move an annotation with indirect geometry");
    }

    let reopened = reopen(&document);
    for index in 0..annotations.len() {
        let reference = references[index];
        let key = keys[index];
        let (old_values, old_rect) = &before[index];
        let new_values = object_numbers(&reopened, reference);
        assert_eq!(
            new_values.len(),
            old_values.len(),
            "/{key} must keep its entry count"
        );
        for (position, (old, new)) in old_values.iter().zip(&new_values).enumerate() {
            let shift = if position.is_multiple_of(2) {
                f64::from(dx)
            } else {
                f64::from(dy)
            };
            assert!(
                (new - (old + shift)).abs() < 1e-6,
                "/{key} entry {position} must move from {old} to {}, got {new}",
                old + shift
            );
        }
        let dictionary = dictionary_of(&reopened, annotations[index]);
        assert_eq!(
            dictionary.get(key),
            Some(&Object::Reference(reference)),
            "/{key} must stay an indirect reference, not an inlined array"
        );
        let new_rect = rect_values(&dictionary);
        for (position, value) in new_rect.iter().enumerate() {
            let shift = if position.is_multiple_of(2) {
                f64::from(dx)
            } else {
                f64::from(dy)
            };
            assert!(
                (value - (old_rect[position] + shift)).abs() < 1e-6,
                "/{key}: /Rect entry {position} must move with the annotation"
            );
        }
    }
}

#[test]
fn indirect_geometry_that_cannot_be_resolved_is_malformed_and_mutates_nothing() {
    for key in ["QuadPoints", "Vertices", "L", "CL"] {
        let mut document = open();
        let annotation = match key {
            "QuadPoints" => add_highlight(
                &mut document,
                0,
                &[rect(100.0, 600.0, 200.0, 620.0)],
                "Highlight",
                "Reviewer",
            )
            .expect("add highlight"),
            "Vertices" => add_polygon(
                &mut document,
                0,
                &[
                    Point::new(300.0, 400.0),
                    Point::new(360.0, 400.0),
                    Point::new(330.0, 460.0),
                ],
                "Polygon",
                "Reviewer",
            )
            .expect("add polygon"),
            "L" => add_line(
                &mut document,
                0,
                Point::new(100.0, 300.0),
                Point::new(200.0, 350.0),
                "Line",
                "Reviewer",
            )
            .expect("add line"),
            "CL" => add_callout(
                &mut document,
                0,
                rect(100.0, 500.0, 240.0, 540.0),
                Point::new(260.0, 520.0),
                "Callout",
                12.0,
                "Reviewer",
            )
            .expect("add callout"),
            other => panic!("unexpected geometry key {other}"),
        };
        document = reopen(&document);
        let before = listed_rect(&document, annotation.object);

        // A reference to an object number that was never written.
        edit_annotation(&mut document, annotation.object, |dictionary| {
            dictionary.insert(key.to_owned(), Object::Reference(ObjectId::new(9000, 0)));
        });
        let error = move_annotation_object(&mut document, 0, annotation.object, 4.0, 4.0)
            .expect_err("an unresolvable geometry reference is rejected");
        assert!(
            matches!(error, AnnotationEditError::MalformedAnnotation(object) if object == annotation.object),
            "/{key}: unexpected error {error:?}"
        );
        assert_eq!(
            listed_rect(&document, annotation.object),
            before,
            "/Rect must not move when /{key} cannot be resolved"
        );

        // A reference that resolves to a value that is not an array.
        let number = document.allocate_object_number().expect("object number");
        let scalar = ObjectId::new(number, 0);
        document
            .set_object(scalar, Object::Integer(1))
            .expect("stage a scalar object");
        edit_annotation(&mut document, annotation.object, |dictionary| {
            dictionary.insert(key.to_owned(), Object::Reference(scalar));
        });
        let error = move_annotation_object(&mut document, 0, annotation.object, 4.0, 4.0)
            .expect_err("a non-array geometry reference is rejected");
        assert!(
            matches!(error, AnnotationEditError::MalformedAnnotation(object) if object == annotation.object),
            "/{key}: unexpected error {error:?}"
        );
        assert_eq!(
            listed_rect(&document, annotation.object),
            before,
            "/Rect must not move when /{key} resolves to a scalar"
        );
    }
}

#[test]
fn flat_path_geometry_is_translated_but_segmented_paths_are_preserved() {
    let mut document = open();
    let flat = add_square(
        &mut document,
        0,
        rect(100.0, 100.0, 160.0, 140.0),
        "Flat",
        "Reviewer",
    )
    .expect("flat path square");
    let segmented = add_square(
        &mut document,
        0,
        rect(200.0, 100.0, 260.0, 140.0),
        "Segmented",
        "Reviewer",
    )
    .expect("segmented path square");
    let indirect = add_square(
        &mut document,
        0,
        rect(300.0, 100.0, 360.0, 140.0),
        "Indirect",
        "Reviewer",
    )
    .expect("indirect path square");
    document = reopen(&document);

    edit_annotation(&mut document, flat.object, |dictionary| {
        dictionary.insert(
            "Path".to_owned(),
            Object::Array(vec![
                Object::Real(10.0),
                Object::Real(20.0),
                Object::Real(30.0),
                Object::Real(40.0),
            ]),
        );
    });
    let segmented_path = Object::Array(vec![
        Object::Array(vec![Object::Real(1.0), Object::Real(2.0)]),
        Object::Array(vec![Object::Real(3.0), Object::Real(4.0)]),
    ]);
    edit_annotation(&mut document, segmented.object, |dictionary| {
        dictionary.insert("Path".to_owned(), segmented_path.clone());
    });
    let number = document.allocate_object_number().expect("object number");
    let path_reference = ObjectId::new(number, 0);
    document
        .set_object(
            path_reference,
            Object::Array(vec![
                Object::Real(5.0),
                Object::Real(6.0),
                Object::Real(7.0),
                Object::Real(8.0),
            ]),
        )
        .expect("stage an indirect flat path");
    edit_annotation(&mut document, indirect.object, |dictionary| {
        dictionary.insert("Path".to_owned(), Object::Reference(path_reference));
    });

    let dx = 5.0_f32;
    let dy = -2.5_f32;
    for annotation in [flat.object, segmented.object, indirect.object] {
        move_annotation_object(&mut document, 0, annotation, dx, dy)
            .expect("a /Path annotation moves");
    }

    let reopened = reopen(&document);
    assert_eq!(
        numbers(&dictionary_of(&reopened, flat.object), "Path"),
        vec![15.0, 17.5, 35.0, 37.5],
        "a direct flat /Path is translated"
    );
    assert_eq!(
        dictionary_of(&reopened, segmented.object).get("Path"),
        Some(&segmented_path),
        "the segmented /Path form is preserved unchanged"
    );
    let indirect_dictionary = dictionary_of(&reopened, indirect.object);
    assert_eq!(
        indirect_dictionary.get("Path"),
        Some(&Object::Reference(path_reference)),
        "an indirect /Path stays a reference"
    );
    assert_eq!(
        object_numbers(&reopened, path_reference),
        vec![10.0, 3.5, 12.0, 5.5],
        "an indirect flat /Path is translated"
    );
}

#[test]
fn move_does_not_clamp_to_the_media_box() {
    let mut document = open();
    let note = add_text_note(
        &mut document,
        0,
        Point::new(100.0, 120.0),
        "Corner",
        "Reviewer",
        "off-page",
    )
    .expect("add note");
    move_annotation_object(&mut document, 0, note.object, 1000.0, 1000.0)
        .expect("a programmatic move is not clamped to the page");

    let reopened = reopen(&document);
    let (_, dictionary) = annotation_object(&reopened, 0, "off-page");
    assert_eq!(
        rect_values(&dictionary),
        [1100.0, 1120.0, 1124.0, 1144.0],
        "the library does not clamp a move against the /MediaBox"
    );
}
