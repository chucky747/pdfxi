//! Privacy test for the structured app log (T-0491).
//!
//! Drives the real password, form, comment and search paths with unique
//! sentinel values, then asserts the log file contains none of them, none of
//! the page text, and no full directory path. The test also requires one real
//! record per area, so an empty log (which would pass a leak check by accident)
//! fails.

#![cfg(all(feature = "ui", feature = "pdfium"))]

use std::path::{Path, PathBuf};

use pdfxi_app::app_log::{AppLogReader, Area, ReadOptions};
use pdfxi_app::ui::{AppCommand, PdfxiApp, SecretText};
use pdfxi_text::TextExtractor;

/// Unique values a leak would be easy to spot in the file.
const PASSWORD: &str = "SENTINEL-PASSWORD-7f3a9c";
const COMMENT: &str = "SENTINEL-COMMENT-2b8d41";
const SEARCH: &str = "SENTINEL-SEARCH-9e4c62";
const FORM_VALUE: &str = "SENTINEL-FORMVALUE-5a1d73";

fn fixture(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(relative)
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir()
        .join("PDFXI")
        .join("app-log-tests")
        .join(format!("{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create the app log test directory");
    dir
}

/// Write a one-page PDF with an editable choice field named `field`.
///
/// The edit flag (`/Ff 262144`) lets the field accept a value that is not one
/// of its listed options, so the privacy test can drive a successful choice
/// selection whose value and label both contain a sentinel.
fn write_pdf(path: &Path, objects: &[String]) {
    let mut pdf = String::from("%PDF-1.7\n");
    let mut offsets = Vec::new();
    for (index, body) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.push_str(&format!("{} 0 obj\n{body}\nendobj\n", index + 1));
    }
    let xref = pdf.len();
    pdf.push_str(&format!(
        "xref\n0 {}\n0000000000 65535 f \n",
        objects.len() + 1
    ));
    for offset in &offsets {
        pdf.push_str(&format!("{offset:010} 00000 n \n"));
    }
    pdf.push_str(&format!(
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
        objects.len() + 1
    ));
    std::fs::write(path, pdf).expect("write the test PDF");
}

/// Write a text field whose AcroForm also carries an XFA packet.
fn xfa_notice_pdf(path: &Path) {
    write_pdf(
        path,
        &[
            "<< /Type /Catalog /Pages 2 0 R /AcroForm 5 0 R >>".to_owned(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] \
             /Resources << >> /Contents 4 0 R /Annots [6 0 R] >>"
                .to_owned(),
            "<< /Length 0 >>\nstream\n\nendstream".to_owned(),
            "<< /Fields [6 0 R] /DA (/Helv 0 Tf 0 g) /NeedAppearances false \
             /XFA (dummy XFA packet) >>"
                .to_owned(),
            "<< /Type /Annot /Subtype /Widget /FT /Tx /T (text-field) \
             /V (typed value) /Rect [72 700 272 720] /F 4 /P 3 0 R >>"
                .to_owned(),
        ],
    );
}

fn editable_choice_pdf(path: &Path, field: &str) {
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 5 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] \
         /Resources << >> /Contents 4 0 R /Annots [6 0 R] >>"
            .to_owned(),
        "<< /Length 0 >>\nstream\n\nendstream".to_owned(),
        "<< /Fields [6 0 R] /DA (/Helv 0 Tf 0 g) /NeedAppearances false >>".to_owned(),
        format!(
            "<< /Type /Annot /Subtype /Widget /FT /Ch /Ff 262144 /T ({field}) \
             /V (two) /Opt [(one) (two) (three)] /Rect [72 600 272 620] /F 4 /P 3 0 R >>"
        ),
    ];
    let mut pdf = String::from("%PDF-1.7\n");
    let mut offsets = Vec::new();
    for (index, body) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.push_str(&format!("{} 0 obj\n{body}\nendobj\n", index + 1));
    }
    let xref = pdf.len();
    pdf.push_str(&format!(
        "xref\n0 {}\n0000000000 65535 f \n",
        objects.len() + 1
    ));
    for offset in &offsets {
        pdf.push_str(&format!("{offset:010} 00000 n \n"));
    }
    pdf.push_str(&format!(
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
        objects.len() + 1
    ));
    std::fs::write(path, pdf).expect("write the editable-choice PDF");
}

/// The longest word on the fixture's first page that is not part of its file
/// name, so the assertion cannot accidentally match the file name.
fn page_word(path: &Path) -> String {
    let bytes = std::fs::read(path).expect("read the fixture");
    let renderer = pdfxi_render::PdfiumRenderer::from_bytes(bytes).expect("PDFium renderer");
    let cancellation = pdfxi_text::CancellationToken::new();
    let page = renderer
        .extract_page(0, &cancellation, &mut |_| {})
        .expect("page text");
    let stem = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or_default()
        .to_lowercase();
    let mut best = String::new();
    for span in page.spans() {
        for token in span
            .text
            .split(|character: char| !character.is_alphanumeric())
        {
            let length = token.chars().count();
            if length >= 6 && length > best.chars().count() && !stem.contains(&token.to_lowercase())
            {
                best = token.to_owned();
            }
        }
    }
    assert!(
        !best.is_empty(),
        "the fixture must contain a word long enough to prove document text is absent"
    );
    best
}

#[test]
fn normal_flows_never_put_a_password_comment_search_form_value_text_or_path_in_the_log() {
    let form_fixture = fixture("fixtures/realworld/pdfxi-forms-selfmade.pdf");
    let text_fixture = fixture("fixtures/realworld/microsoft-excel-2019-sample.pdf");
    let word = page_word(&text_fixture);

    let dir = temp_dir("privacy");
    let mut app = PdfxiApp::new();
    app.set_app_log_directory(dir.clone());

    app.dispatch(
        AppCommand::OpenPath(text_fixture.to_string_lossy().into_owned()),
        None,
    );
    app.dispatch(
        AppCommand::OpenPath(form_fixture.to_string_lossy().into_owned()),
        None,
    );
    assert_eq!(app.state().tab_count(), 2, "both fixtures must open");
    app.refresh_forms();
    app.dispatch(AppCommand::FillAndSign, None);
    app.dispatch(
        AppCommand::SetFormText {
            name: "text-field".to_owned(),
            value: FORM_VALUE.to_owned(),
        },
        None,
    );
    app.dispatch(
        AppCommand::AddNote {
            page: 0,
            x: 72.0,
            y: 200.0,
            contents: COMMENT.to_owned(),
        },
        None,
    );
    app.dispatch(AppCommand::OpenFind, None);
    app.dispatch(AppCommand::SetFindQuery(SEARCH.to_owned()), None);
    app.dispatch(AppCommand::FindNext, None);
    // No password prompt is open; the typed secret still goes through the
    // normal command path and must never reach the file.
    app.dispatch(AppCommand::SubmitPassword(SecretText::new(PASSWORD)), None);

    app.flush_app_log();
    let read = AppLogReader::new(&dir).read(&ReadOptions::with_limit(1000));
    let areas: Vec<Area> = read.records.iter().map(|record| record.area).collect();
    for area in [
        Area::App,
        Area::Open,
        Area::Forms,
        Area::Comments,
        Area::Search,
    ] {
        assert!(
            areas.contains(&area),
            "the log has no {area} record; the flow was not instrumented. areas: {areas:?}"
        );
    }

    let file = std::fs::read_to_string(dir.join("app.jsonl")).expect("read app.jsonl");
    for secret in [PASSWORD, COMMENT, SEARCH, FORM_VALUE] {
        assert!(
            !file.contains(secret),
            "the app log leaked a user value: {secret}"
        );
    }
    assert!(
        !file.to_lowercase().contains(&word.to_lowercase()),
        "the app log leaked page text: {word}"
    );
    assert!(
        !file.contains(&dir.to_string_lossy().to_string()),
        "the app log leaked the full log directory path"
    );
    assert!(
        !file.contains("C:\\Users"),
        "the app log leaked a Windows profile path"
    );

    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn statuses_with_user_text_are_never_logged() {
    let text_fixture = fixture("fixtures/realworld/microsoft-excel-2019-sample.pdf");
    let form_fixture = fixture("fixtures/realworld/pdfxi-forms-selfmade.pdf");
    let dir = temp_dir("status-privacy");
    let mut app = PdfxiApp::new();
    app.set_app_log_directory(dir.clone());

    app.dispatch(
        AppCommand::OpenPath(form_fixture.to_string_lossy().into_owned()),
        None,
    );
    app.refresh_forms();
    app.dispatch(AppCommand::FillAndSign, None);
    // A choice value that happens to be the word "Error" must not turn a
    // successful selection into an ERROR log line carrying the value.
    app.dispatch(
        AppCommand::SetFormChoice {
            name: "choice-field".to_owned(),
            value: Some("Error".to_owned()),
        },
        None,
    );
    let choice_status = app.status().to_owned();
    // A radio on-state is user/document text too.
    app.dispatch(
        AppCommand::SetFormRadio {
            name: "radio-field".to_owned(),
            on_state: "SENTINEL-ERROR-RADIO".to_owned(),
        },
        None,
    );

    // A reset on a document without a form is a failure; it must be a fixed
    // error event, not a status line.
    app.dispatch(
        AppCommand::OpenPath(text_fixture.to_string_lossy().into_owned()),
        None,
    );
    app.refresh_forms();
    app.dispatch(AppCommand::ResetFormFields, None);

    // A dirty document title reaches the close prompt status line.
    app.dispatch(
        AppCommand::SetDocumentTitle("SENTINEL-ERROR-DOC".to_owned()),
        None,
    );
    app.dispatch(AppCommand::CloseActiveTab, None);

    app.flush_app_log();
    let read = AppLogReader::new(&dir).read(&ReadOptions::with_limit(1000));
    for record in &read.records {
        for needle in [
            "SENTINEL",
            "Selected Error",
            "Error for",
            "only accepts its listed options",
            "This document has no form fields",
            "Unsaved changes in",
        ] {
            assert!(
                !record.message.contains(needle),
                "the app log leaked status text {needle:?}: {}",
                record.message
            );
        }
    }
    // If the choice field accepted "Error", the status held the word; the log
    // still must not copy it.
    let _ = choice_status;
    assert!(
        read.records.iter().any(|record| {
            record.level == pdfxi_app::app_log::Level::Error
                && record.area == Area::Forms
                && record.message == "Form action failed"
        }),
        "a reset failure is a fixed Forms error event; records: {:?}",
        read.records
            .iter()
            .map(|record| (&record.level, record.area, &record.message))
            .collect::<Vec<_>>()
    );

    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_xfa_notice_is_not_logged_as_a_form_error_and_keeps_success_events() {
    let dir = temp_dir("xfa-notice");
    let document = dir.join("xfa-notice.pdf");
    xfa_notice_pdf(&document);
    let mut app = PdfxiApp::new();
    app.set_app_log_directory(dir.clone());

    app.open_path_text(document.to_string_lossy().as_ref());
    app.refresh_forms();
    app.dispatch(AppCommand::FillAndSign, None);
    assert!(
        app.forms_banner()
            .is_some_and(|banner| banner.contains("XFA")),
        "the XFA notice is shown, but it is a notice, not an error"
    );
    app.dispatch(
        AppCommand::SetFormText {
            name: "text-field".to_owned(),
            value: "changed value".to_owned(),
        },
        None,
    );
    app.flush_app_log();

    let read = AppLogReader::new(&dir).read(&ReadOptions::with_limit(1000));
    assert!(
        !read.records.iter().any(|record| {
            record.level == pdfxi_app::app_log::Level::Error && record.area == Area::Forms
        }),
        "the XFA notice must not log a Forms error: {:?}",
        read.records
            .iter()
            .map(|record| (&record.level, record.area, &record.message))
            .collect::<Vec<_>>()
    );
    assert!(
        read.records
            .iter()
            .any(|record| record.level == pdfxi_app::app_log::Level::Info
                && record.area == Area::Forms
                && record.message == "Form action finished"),
        "the notice must not suppress a real form success event"
    );

    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_successful_choice_selection_with_a_sentinel_label_is_not_an_error() {
    let dir = temp_dir("choice-success");
    let document = dir.join("editable-choice.pdf");
    editable_choice_pdf(&document, "SENTINEL-CHOICE-FIELD");
    let mut app = PdfxiApp::new();
    app.set_app_log_directory(dir.clone());

    app.open_path_text(document.to_string_lossy().as_ref());
    app.refresh_forms();
    app.dispatch(AppCommand::FillAndSign, None);
    app.dispatch(
        AppCommand::SetFormChoice {
            name: "SENTINEL-CHOICE-FIELD".to_owned(),
            value: Some("Error SENTINEL-CHOICE-VALUE".to_owned()),
        },
        None,
    );
    let status = app.status().to_owned();
    assert!(
        status.contains("SENTINEL-CHOICE-VALUE"),
        "the editable choice must accept the value; status: {status}"
    );

    app.flush_app_log();
    let read = AppLogReader::new(&dir).read(&ReadOptions::with_limit(1000));
    for record in &read.records {
        assert!(
            !record.message.contains("SENTINEL") && !record.message.contains("Error SENTINEL"),
            "a successful choice selection leaked its value or field name: {}",
            record.message
        );
    }
    assert!(
        read.records
            .iter()
            .any(|record| record.level == pdfxi_app::app_log::Level::Info
                && record.area == Area::Forms
                && record.message == "Form action finished"),
        "the successful selection is an Info Forms event"
    );
    assert!(
        !read.records.iter().any(|record| {
            record.level == pdfxi_app::app_log::Level::Error && record.area == Area::Forms
        }),
        "a successful selection must not log a Forms error"
    );

    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_reader_shows_the_privacy_rule_holds_for_a_sanitized_message() {
    // The type-level guard: a file name cannot be a path, and a free-form
    // message is stripped before it is stored.
    let name = pdfxi_app::app_log::FileName::from_path(Path::new(
        "C:\\Users\\reader\\Documents\\report.pdf",
    ))
    .expect("a file name");
    assert_eq!(name.as_str(), "report.pdf");
    assert_eq!(
        pdfxi_app::app_log::sanitize_message(
            "could not open C:\\Users\\reader\\Documents\\report.pdf"
        ),
        "could not open report.pdf"
    );
}
