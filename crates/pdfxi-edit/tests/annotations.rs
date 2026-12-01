//! Deterministic coverage for [`pdfxi_edit::move_annotation`].
//!
//! Every test loads `fixtures/minimal.pdf`, writes a real annotation through the
//! public library API, moves it, and reads the geometry back from a reparsed
//! document. The appearance streams are checked to stay relative to `/Rect`, so
//! a viewer that maps the form onto the annotation rectangle draws the moved
//! marker at its new place without a library-side appearance rewrite.

use std::path::PathBuf;

use pdfxi_core::{Dictionary, Document, Object, ObjectId};
use pdfxi_edit::{
    AnnotationEditError, AnnotationSubtype, Point, Rect, add_highlight, add_ink, add_line,
    add_polygon, add_square, add_text_note, list_annotations, move_annotation,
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
