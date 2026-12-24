//! Widget-level tests for the modals and tool cards the review exercised.
//!
//! These tests render the real `egui` widgets through AccessKit instead of
//! dispatching `AppCommand` directly, so a dropped pending state or an
//! unreachable button fails here.

use super::*;

use super::shell::session::{PendingClose, SaveConflict};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use pdfxi_security::SigningIdentity;
use std::path::{Path, PathBuf};

fn fixture(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(relative)
}

#[test]
fn close_prompt_discard_closes_the_tab_and_requests_the_window_close() {
    let mut app = PdfxiApp::new();
    app.open_document(&fixture("../../fixtures/minimal.pdf"));
    app.set_active_document_title("dirty")
        .expect("mark the fixture dirty");
    let id = app.state().active_tab_id().expect("one active tab");
    app.close_window_after_resolve = true;
    app.pending_close = Some(PendingClose {
        id,
        title: "dirty".to_owned(),
    });

    let mut harness = Harness::builder()
        .with_size(egui::vec2(1000.0, 700.0))
        .build_state(|ctx, app| app.close_prompt_ui(ctx), app);
    harness.run();
    harness.get_by_label("Unsaved changes");
    harness.get_by_label("Discard").click();
    harness.run();

    assert_eq!(harness.state().state().tab_count(), 0);
    assert!(harness.state().request_window_close);
    assert!(harness.state().pending_close.is_none());
}

#[test]
fn password_dialog_keeps_the_prompt_after_a_wrong_password() {
    let mut app = PdfxiApp::new();
    app.open_document(&fixture(
        "../../fixtures/realworld/pdfxi-encrypted-selfmade.pdf",
    ));
    assert!(app.password_prompt_open());
    app.password_prompt.as_mut().expect("password prompt").input =
        "definitely-not-the-password".to_owned();

    let mut harness = Harness::builder()
        .with_size(egui::vec2(1000.0, 700.0))
        .build_state(|ctx, app| app.password_dialog_ui(ctx), app);
    harness.run();
    harness.get_by_label("This PDF is locked. Type its password to open it.");
    harness.get_by_label("Open document").click();
    harness.run();

    assert!(harness.state().password_prompt_open());
    assert!(harness.state().password_prompt_error().is_some());
    assert_eq!(harness.state().state().tab_count(), 0);
}

#[test]
fn organize_card_enables_rotation_after_a_page_is_selected() {
    let mut app = PdfxiApp::new();
    app.open_document(&fixture("../../fixtures/realworld/powerpoint-slides.pdf"));
    assert_eq!(
        app.state().active_tab().map(crate::DocumentTab::page_count),
        Some(3)
    );
    app.organize.open = true;

    let mut harness = Harness::builder()
        .with_size(egui::vec2(1200.0, 800.0))
        .build_state(|ctx, app| app.organize_card_ui(ctx), app);
    harness.run();
    harness.get_by_label("0 of 3 page(s) selected");
    harness.state_mut().organize_select_page(0, false, false);
    harness.run();
    harness.get_by_label("1 of 3 page(s) selected");
    harness.get_by_label("Rotate left").click();
    harness.run();

    assert!(harness.state().status().contains("Rotated 1 page"));
}

#[test]
fn redact_card_disables_redaction_without_a_selection() {
    let mut app = PdfxiApp::new();
    app.open_document(&fixture("../../fixtures/minimal.pdf"));
    app.redact.open = true;

    let mut harness = Harness::builder()
        .with_size(egui::vec2(1000.0, 700.0))
        .build_state(|ctx, app| app.redact_card_ui(ctx), app);
    harness.run();
    harness.get_by_label("Redact and sanitize");
    let button = harness.get_by_label("Redact current selection");
    assert!(button.accesskit_node().is_disabled());
}

#[test]
fn save_conflict_dialog_keeps_the_conflict_until_a_choice_is_made() {
    let mut app = PdfxiApp::new();
    let path = fixture("../../fixtures/minimal.pdf");
    app.open_document(&path);
    let id = app.state().active_tab_id().expect("one active tab");
    app.save_conflict = Some(SaveConflict {
        id,
        path: path.clone(),
    });

    let mut harness = Harness::builder()
        .with_size(egui::vec2(1000.0, 700.0))
        .build_state(|ctx, app| app.save_conflict_ui(ctx), app);
    harness.run();
    harness.get_by_label("File changed on disk");
    assert!(harness.state().save_conflict.is_some());
    harness.get_by_label("Cancel").click();
    harness.run();

    assert!(
        harness.state().save_conflict.is_none(),
        "Cancel must resolve the pending conflict"
    );
}

#[test]
fn convert_card_starts_with_no_sources_and_disables_convert() {
    let mut app = PdfxiApp::new();
    app.convert.open = true;

    let mut harness = Harness::builder()
        .with_size(egui::vec2(1000.0, 700.0))
        .build_state(|ctx, app| app.convert_card_ui(ctx), app);
    harness.run();
    harness.get_by_label("No files chosen");
    let button = harness.get_by_label("Convert");
    assert!(button.accesskit_node().is_disabled());
    assert!(harness.state().convert.source_names.is_empty());
}

#[test]
fn protect_card_toggles_permissions_in_place() {
    let mut app = PdfxiApp::new();
    app.open_document(&fixture("../../fixtures/minimal.pdf"));
    app.protect.open = true;
    let before = app.protect.allow_print;

    let mut harness = Harness::builder()
        .with_size(egui::vec2(1000.0, 700.0))
        .build_state(|ctx, app| app.protect_card_ui(ctx), app);
    harness.run();
    harness.get_by_label("Password protection");
    harness.get_by_label("Printing").click();
    harness.run();

    assert_eq!(harness.state().protect.allow_print, !before);
    assert!(
        harness.state().protect.open,
        "toggling a permission must not close the card"
    );
}

#[test]
fn document_properties_lists_file_facts_for_the_open_document() {
    let mut app = PdfxiApp::new();
    app.open_document(&fixture("../../fixtures/minimal.pdf"));
    app.open_document_properties();
    assert!(app.document_properties_open());

    let mut harness = Harness::builder()
        .with_size(egui::vec2(1000.0, 700.0))
        .build_state(|ctx, app| app.document_properties_ui(ctx), app);
    harness.run();
    harness.get_by_label("Document properties");
    harness.get_by_label("File name");
    harness.get_by_label("minimal.pdf");
}

#[test]
fn help_window_lists_getting_started_and_shortcuts() {
    let mut app = PdfxiApp::new();
    app.help_open = true;

    let mut harness = Harness::builder()
        .with_size(egui::vec2(1000.0, 700.0))
        .build_state(|ctx, app| app.help_window_ui(ctx), app);
    harness.run();
    harness.get_by_label("Getting started");
    harness.get_by_label("Keyboard shortcuts");
    harness.get_by_label("Privacy: what leaves this machine");
    harness.get_by_label("Open user guide");
}

#[test]
fn place_signature_dialog_enables_typed_placement_after_a_name() {
    let mut app = PdfxiApp::new();
    app.open_document(&fixture("../../fixtures/minimal.pdf"));
    app.open_place_signature_dialog();
    assert!(app.signature_place.open);
    app.signature_place.typed.clear();

    let mut harness = Harness::builder()
        .with_size(egui::vec2(1000.0, 700.0))
        .build_state(|ctx, app| app.place_signature_dialog_ui(ctx), app);
    harness.run();
    harness.get_by_label("Place signature");
    let button = harness.get_by_label("Place typed signature");
    assert!(
        button.accesskit_node().is_disabled(),
        "an empty typed signature cannot be placed"
    );
    harness.state_mut().signature_place.typed = "Ada Lovelace".to_owned();
    harness.run();
    harness.get_by_label("Place typed signature").click();
    harness.run();
    assert!(harness.state().status().contains("Placed typed signature"));
}

#[test]
fn combine_card_starts_empty_and_disables_combine() {
    let mut app = PdfxiApp::new();
    app.open_document(&fixture("../../fixtures/minimal.pdf"));
    app.combine.open = true;

    let mut harness = Harness::builder()
        .with_size(egui::vec2(1000.0, 700.0))
        .build_state(|ctx, app| app.combine_card_ui(ctx), app);
    harness.run();
    harness.get_by_label("Add files");
    let button = harness.get_by_label("Combine");
    assert!(
        button.accesskit_node().is_disabled(),
        "Combine needs at least two sources"
    );
    assert!(harness.state().combine.sources.is_empty());
}

/// Folder of the files in the test below.
const LONG_FOLDER: &str = "D:/Documents/Reports for the yearly meeting/Department of Records";

/// Press Remove of the first file and check that only the second one is left.
fn app_files_after_remove(harness: &mut Harness<'_, PdfxiApp>, title: &str) {
    if title == "Convert to PDF" {
        harness.state_mut().convert.sources = vec![
            pdfxi_convert::ConvertSource::Text {
                name: None,
                text: "one".to_owned(),
            },
            pdfxi_convert::ConvertSource::Text {
                name: None,
                text: "two".to_owned(),
            },
        ];
    }
    let button = harness
        .get_by_label(&format!("Remove first quarter.pdf in {LONG_FOLDER}"))
        .rect()
        .center();
    quick_click_at(harness, button);
    harness.run_steps(2);
    assert!(harness.query_by_label("first quarter.pdf").is_none());
    harness.get_by_label(&format!("Remove second quarter.pdf in {LONG_FOLDER}"));
}

/// BUG-232: a long path squeezed Remove until its label broke letter by letter.
#[test]
fn a_long_file_path_leaves_the_remove_button_whole() {
    let files: Vec<std::path::PathBuf> = ["first quarter.pdf", "second quarter.pdf"]
        .map(|name| std::path::PathBuf::from(format!("{LONG_FOLDER}/{name}")))
        .to_vec();
    for size in [
        egui::vec2(640.0, 512.0),
        egui::vec2(800.0, 512.0),
        egui::vec2(1440.0, 900.0),
    ] {
        for title in ["Combine Files", "Convert to PDF"] {
            let mut app = PdfxiApp::new();
            // The page bar of an open document takes room from the card.
            app.open_document(&fixture("../../fixtures/minimal.pdf"));
            if title == "Combine Files" {
                app.combine.open = true;
                app.combine.sources = files.clone();
            } else {
                app.convert.open = true;
                app.convert.source_names = files
                    .iter()
                    .map(|path| path.display().to_string())
                    .collect();
            }
            let mut harness = Harness::builder()
                .with_size(size)
                .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), app);
            harness.run_steps(4);
            let card = harness
                .get_by_role_and_label(egui::accesskit::Role::Window, title)
                .rect();
            for name in ["first quarter.pdf", "second quarter.pdf"] {
                let button = harness
                    .get_by_label(&format!("Remove {name} in {LONG_FOLDER}"))
                    .rect();
                assert!(
                    button.height() <= 36.0 && button.width() >= 60.0,
                    "{title} at {size:?}: {button:?}"
                );
                assert!(
                    button.right() <= card.right() - 12.0,
                    "{title} at {size:?}: {button:?} is under the scroll bar of {card:?}"
                );
                let shown = harness.get_by_label(name).rect();
                assert!(shown.right() <= button.left(), "{shown:?} {button:?}");
            }
            // The body reaches down to the main button (BUG-235).
            let main = title.split(' ').next().expect("name");
            let main = harness
                .get_all_by_role_and_label(egui::accesskit::Role::Button, main)
                .map(|node| node.rect())
                .find(|rect| card.contains_rect(*rect))
                .expect("the main button is whole inside the card");
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
            assert!(screen.contains_rect(card), "{title} at {size:?}: {card:?}");
            let seen = "second quarter.pdf";
            let row = harness
                .get_by_label(&format!("Remove {seen} in {LONG_FOLDER}"))
                .rect();
            assert!(
                // The body ends above a separator and its spacing.
                size.x < 800.0 || row.bottom() + 16.0 < main.top(),
                "{title} at {size:?}: {seen} {row:?} is hidden behind {main:?}"
            );
            // It still removes its own file.
            app_files_after_remove(&mut harness, title);
        }
    }
}

#[test]
fn export_card_lists_implemented_targets_for_an_open_document() {
    let mut app = PdfxiApp::new();
    app.open_document(&fixture(
        "../../fixtures/realworld/microsoft-excel-2019-sample.pdf",
    ));
    app.export_ui.open = true;

    let mut harness = Harness::builder()
        .with_size(egui::vec2(1200.0, 800.0))
        .build_state(
            |ctx, app| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let palette = Palette::for_mode(app.theme);
                    app.export_card_ui(ui, palette);
                });
            },
            app,
        );
    harness.run();
    let target = harness.get_by_role(egui::accesskit::Role::ComboBox);
    assert_eq!(
        target.accesskit_node().value(),
        Some("Plain text (.txt)".to_owned())
    );
    harness
        .get_by_role_and_label(egui::accesskit::Role::Button, "Export")
        .click();
}

#[test]
fn bottom_bar_page_layout_switches_the_view_mode() {
    let mut app = PdfxiApp::new();
    app.open_document(&fixture("../../fixtures/realworld/powerpoint-slides.pdf"));
    assert_eq!(
        app.state().active_tab().map(crate::DocumentTab::view_mode),
        Some(ViewMode::Continuous)
    );

    let mut harness = Harness::builder()
        .with_size(egui::vec2(1200.0, 120.0))
        .build_state(
            |ctx, app| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let palette = Palette::for_mode(app.theme);
                    app.bottom_bar_ui(ui, palette);
                });
            },
            app,
        );
    harness.run();
    harness.get_by_label("Page layout");
    harness.get_by_label("Page layout").click();
    harness.run();
    harness.get_by_label("Two Page").click();
    harness.run();
    assert_eq!(
        harness
            .state()
            .state()
            .active_tab()
            .map(crate::DocumentTab::view_mode),
        Some(ViewMode::TwoPage),
        "choosing a layout dispatches SetViewMode"
    );
    assert!(
        harness.state().status.contains("Two Page"),
        "status reports the mode: {}",
        harness.state().status
    );
}

#[test]
fn bottom_bar_present_button_enters_presentation_mode() {
    let mut app = PdfxiApp::new();
    app.open_document(&fixture("../../fixtures/realworld/powerpoint-slides.pdf"));
    assert!(!app.is_presenting());

    let mut harness = Harness::builder()
        .with_size(egui::vec2(1200.0, 120.0))
        .build_state(
            |ctx, app| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let palette = Palette::for_mode(app.theme);
                    app.bottom_bar_ui(ui, palette);
                });
            },
            app,
        );
    harness.run();
    harness.get_by_label("Present").click();
    harness.run();
    assert!(
        harness.state().is_presenting(),
        "the Present control starts presentation mode"
    );
}

#[test]
fn bottom_bar_split_picker_creates_and_clears_two_panes() {
    let mut app = PdfxiApp::new();
    app.open_document(&fixture("../../fixtures/realworld/powerpoint-slides.pdf"));
    assert!(!app.is_split());

    let mut harness = Harness::builder()
        .with_size(egui::vec2(1200.0, 120.0))
        .build_state(
            |ctx, app| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let palette = Palette::for_mode(app.theme);
                    app.bottom_bar_ui(ui, palette);
                });
            },
            app,
        );
    harness.run();
    harness.get_by_label("Split view").click();
    harness.run();
    harness.get_by_label("Side by side").click();
    harness.run();
    assert!(
        harness.state().is_split(),
        "the split picker creates a split"
    );
    assert!(harness.state().status.contains("Side by side"));

    harness.get_by_label("Split view").click();
    harness.run();
    harness.get_by_label("Single pane").click();
    harness.run();
    assert!(!harness.state().is_split(), "Single pane clears the split");
}

#[test]
fn print_panel_offers_pages_scale_and_orientation() {
    let mut app = PdfxiApp::new();
    app.open_document(&fixture(
        "../../fixtures/realworld/microsoft-excel-2019-sample.pdf",
    ));
    app.open_print_panel();

    let mut harness = Harness::builder()
        .with_size(egui::vec2(1000.0, 700.0))
        .build_state(|ctx, app| app.print_ui_ui(ctx), app);
    harness.run();
    harness.get_by_label("Print");
    harness.get_by_label("Scale");
    harness.get_by_label("Orientation");
    harness.get_by_label("Print...");
}

#[test]
fn page_menu_offers_insert_rotate_and_delete_for_an_open_document() {
    let mut app = PdfxiApp::new();
    app.open_document(&fixture(
        "../../fixtures/realworld/microsoft-excel-2019-sample.pdf",
    ));
    app.page_menu.open = true;

    let mut harness = Harness::builder()
        .with_size(egui::vec2(1000.0, 700.0))
        .build_state(|ctx, app| app.page_menu_ui(ctx), app);
    harness.run();
    harness.get_by_label("Page 1 of 2");
    harness.get_by_label("Insert blank page before");
    harness.get_by_label("Rotate left");
    harness.get_by_label("Delete page");
    harness.get_by_label("Extract page");
}

#[test]
fn forms_panel_lists_the_fields_of_the_form_fixture() {
    let mut app = PdfxiApp::new();
    app.open_document(&fixture("../../fixtures/ui-smoke/ff-test-gui.pdf"));
    app.forms.panel_open = true;

    let mut harness = Harness::builder()
        .with_size(egui::vec2(1200.0, 800.0))
        .build_state(|ctx, app| app.forms_panel_ui(ctx), app);
    harness.run();
    harness.get_by_label("Fill & Sign");
    harness.get_by_label("plain_ff0");
    harness.get_by_label("required_ff2");
    harness.get_by_label("readonly_ff1");
}

#[test]
fn identity_window_edits_the_local_display_name() {
    let mut app = PdfxiApp::new();
    app.identity_open = true;

    let mut harness = Harness::builder()
        .with_size(egui::vec2(1000.0, 700.0))
        .build_state(|ctx, app| app.identity_window_ui(ctx), app);
    harness.run();
    harness.get_by_label("Your name");
    harness.get_by_label("Shown on comments and signatures. It stays on this machine.");
    harness.state_mut().identity_name.clear();
    harness.run();
    harness
        .get_by_role(egui::accesskit::Role::TextInput)
        .focus();
    harness.run();
    harness
        .get_by_role(egui::accesskit::Role::TextInput)
        .type_text("Grace Hopper");
    harness.run();
    assert_eq!(harness.state().identity_name, "Grace Hopper");
}

#[test]
fn signing_dialog_exposes_identity_controls_without_a_document() {
    let mut app = PdfxiApp::new();
    app.signing.open = true;

    let mut harness = Harness::builder()
        .with_size(egui::vec2(1000.0, 700.0))
        .build_state(|ctx, app| app.signing_dialog_ui(ctx), app);
    harness.run();
    harness.get_by_label("Certificate signature");
    harness.get_by_label("Choose PFX...");
}

/// The screen rect of a harness built with [`Harness::builder().with_size`].
fn harness_screen(width: f32, height: f32) -> egui::Rect {
    egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, height))
}

/// Assert a painted rect is fully visible on the screen, with `what` named.
fn assert_visible(rect: egui::Rect, screen: egui::Rect, what: &str) {
    assert!(
        rect.top() >= screen.top() - 0.5
            && rect.bottom() <= screen.bottom() + 0.5
            && rect.left() >= screen.left() - 0.5
            && rect.right() <= screen.right() + 0.5,
        "{what} must be inside the visible screen {screen:?}, got {rect:?}"
    );
}

/// Build a card harness with the shipped shell style applied.
///
/// The shell installs [`crate::design::apply`] on its first frame. A card test
/// that skips it measures egui's compact default style (6 pt window margin,
/// 4 pt item spacing) instead of the shipped layout (14 pt and 8 pt), which is
/// how the 150% overflow escaped the earlier tests (BUG-026). Three frames let
/// the style settle before the card is measured.
fn styled_card_harness(
    size: egui::Vec2,
    app: PdfxiApp,
    mut draw: impl FnMut(&mut PdfxiApp, &egui::Context) + 'static,
) -> Harness<'static, PdfxiApp> {
    let mut harness = Harness::builder().with_size(size).build_state(
        move |ctx, app| {
            crate::design::apply(ctx, crate::design::ThemeMode::Light);
            draw(app, ctx);
        },
        app,
    );
    for _ in 0..3 {
        harness.run();
    }
    harness
}

/// BUG-015: at 1600x1000 the Sign card was about 1007 points tall, so its top
/// instruction text and the bottom Close row fell outside the window and there
/// was no scroll area. The body now scrolls inside a screen-bounded height and
/// the Close row is pinned below the scroll area.
#[test]
fn sign_card_fits_inside_a_1600x1000_window() {
    let mut app = PdfxiApp::new();
    app.signing.open = true;

    let mut harness = styled_card_harness(egui::vec2(1600.0, 1000.0), app, |app, ctx| {
        app.signing_dialog_ui(ctx)
    });
    harness.run();
    let screen = harness_screen(1600.0, 1000.0);

    // The heading is outside the scroll area and always visible.
    let heading = harness.get_by_label("Certificate signature").rect();
    assert_visible(heading, screen, "the card's heading");

    // The pinned Close row is outside the scroll area, so it is visible on
    // open without scrolling to the bottom of the card.
    let close = harness
        .get_by_role_and_label(egui::accesskit::Role::Button, "Close")
        .rect();
    assert_visible(close, screen, "the pinned Close row");
    assert!(
        close.bottom() <= screen.bottom() - 8.0,
        "the pinned Close row must keep a margin under the screen bottom: {close:?}"
    );

    // The recorded frame proves the card itself is clamped, not only the
    // individual widgets.
    let window = harness
        .state()
        .signing
        .window_rect
        .expect("the drawn card records its frame");
    assert!(
        window.bottom() <= screen.bottom() - 8.0,
        "the Sign card bottom must sit above the screen bottom minus a margin: {window:?}"
    );
    assert!(
        window.top() >= screen.top() + 8.0,
        "the Sign card top must sit below the screen top plus a margin: {window:?}"
    );
    assert!(
        window.height() < screen.height(),
        "the drawn Sign card must be shorter than the screen: {window:?}"
    );
}

/// BUG-015: no field or button may be hidden by the bound. Every control has
/// to remain in the tree and come into view by scrolling the body.
#[test]
fn sign_card_scroll_reaches_every_field_and_button() {
    let mut app = PdfxiApp::new();
    app.signing.open = true;
    // A recipient enables Send request and gives the request form real values.
    app.signing.request_recipient = "ada@example.com".to_owned();

    let mut harness = styled_card_harness(egui::vec2(1600.0, 1000.0), app, |app, ctx| {
        app.signing_dialog_ui(ctx)
    });
    harness.run();
    let screen = harness_screen(1600.0, 1000.0);
    let window = harness
        .state()
        .signing
        .window_rect
        .expect("the drawn card records its frame");

    // Top to bottom, in the order the card lays them out.
    let controls = [
        "Identity",
        "Choose PFX...",
        "Signature options",
        "Reason",
        "Location",
        "Page",
        "Appearance",
        "Request signature",
        "Recipient email",
        "Subject",
        "Message",
        "Send request",
        "Signature request help",
        "Tracked requests",
    ];
    // Every control is laid out, even the ones below the fold.
    for label in controls {
        harness.get_by_label(label);
    }

    // Scroll the body until each control has been visible in document order.
    let mut next = 0;
    let mut steps = 0;
    while next < controls.len() && steps < 200 {
        while next < controls.len() {
            let rect = harness.get_by_label(controls[next]).rect();
            if rect.top() >= screen.top() && rect.bottom() <= screen.bottom() {
                next += 1;
            } else {
                break;
            }
        }
        if next == controls.len() {
            break;
        }
        harness.event(egui::Event::PointerMoved(window.center()));
        harness.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: egui::vec2(0.0, -2.0),
            modifiers: egui::Modifiers::NONE,
        });
        harness.run();
        steps += 1;
    }
    assert_eq!(
        next,
        controls.len(),
        "controls never became visible by scrolling: {:?}",
        &controls[next..]
    );

    // `Signature request help` is the last control inside the scroll body, so
    // the previous step already proved the body scrolls to its end. The Close
    // row stays pinned and visible the whole time.
    let close = harness
        .get_by_role_and_label(egui::accesskit::Role::Button, "Close")
        .rect();
    assert_visible(close, screen, "the pinned Close row after scrolling");
}

/// BUG-026: at 150% a 1600x1000 px window is about 1067x667 points. The old cap
/// subtracted only the screen margin, so the window title bar pushed the painted
/// frame past the client rect, and the tests measured the screen instead of the
/// scroll viewport. The frame is now inside the screen exactly (no tolerance),
/// and every scrolled control has to be inside the `ScrollArea` clip rect.
#[test]
fn sign_card_fits_a_150_percent_screen_and_scrolls_inside_the_clip_rect() {
    const WIDTH: f32 = 1067.0;
    const HEIGHT: f32 = 667.0;
    let mut app = PdfxiApp::new();
    app.signing.open = true;
    // A recipient enables Send request and gives the request form real values.
    app.signing.request_recipient = "ada@example.com".to_owned();

    let mut harness = styled_card_harness(egui::vec2(WIDTH, HEIGHT), app, |app, ctx| {
        app.signing_dialog_ui(ctx)
    });
    harness.run();
    let screen = harness_screen(WIDTH, HEIGHT);

    // The painted frame itself must be inside the screen, with no tolerance.
    let window = harness
        .state()
        .signing
        .window_rect
        .expect("the drawn card records its frame");
    assert!(
        screen.contains_rect(window),
        "the painted card frame {window:?} must be inside the {WIDTH}x{HEIGHT} screen {screen:?}"
    );

    // The visible part of the scrolling body, not the screen, is the bound for
    // everything that scrolls.
    let clip = harness
        .state()
        .signing
        .scroll_clip_rect
        .expect("the drawn card records its scroll viewport");
    assert!(
        window.contains_rect(clip),
        "the scroll viewport {clip:?} must be inside the card frame {window:?}"
    );
    assert!(
        clip.height() < window.height(),
        "the scroll viewport must be shorter than the card, or nothing scrolls: {clip:?}"
    );

    // The pinned Close row sits outside the scroll viewport, so it never
    // scrolls away, and it is inside the card.
    let close = harness
        .get_by_role_and_label(egui::accesskit::Role::Button, "Close")
        .rect();
    assert!(
        window.contains_rect(close),
        "the pinned Close row {close:?} must be inside the card frame {window:?}"
    );
    assert!(
        close.top() >= clip.bottom(),
        "the pinned Close row {close:?} must be below the scroll viewport {clip:?}"
    );

    let controls = [
        "Identity",
        "Choose PFX...",
        "Signature options",
        "Reason",
        "Location",
        "Page",
        "Appearance",
        "Request signature",
        "Recipient email",
        "Subject",
        "Message",
        "Send request",
        "Signature request help",
        "Tracked requests",
    ];
    // Every control is laid out, even the ones below the fold.
    for label in controls {
        harness.get_by_label(label);
    }

    // The last control starts below the viewport, not merely below the screen.
    let last = *controls.last().expect("a last control");
    let before = harness.get_by_label(last).rect();
    assert!(
        before.top() >= clip.bottom(),
        "`{last}` {before:?} must start outside the scroll viewport {clip:?}"
    );

    // Scroll the body until each control has been inside the clip rect.
    let mut next = 0;
    let mut steps = 0;
    while next < controls.len() && steps < 400 {
        while next < controls.len() {
            let rect = harness.get_by_label(controls[next]).rect();
            if clip.contains_rect(rect) {
                next += 1;
            } else {
                break;
            }
        }
        if next == controls.len() {
            break;
        }
        harness.event(egui::Event::PointerMoved(clip.center()));
        harness.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: egui::vec2(0.0, -1.0),
            modifiers: egui::Modifiers::NONE,
        });
        harness.run();
        steps += 1;
    }
    assert_eq!(
        next,
        controls.len(),
        "controls never came inside the scroll viewport: {:?}",
        &controls[next..]
    );

    // Scrolling does not move the pinned Close row, and the frame still fits.
    let close_after = harness
        .get_by_role_and_label(egui::accesskit::Role::Button, "Close")
        .rect();
    assert_eq!(
        close_after, close,
        "the pinned Close row must not move when the body scrolls"
    );
    let window_after = harness
        .state()
        .signing
        .window_rect
        .expect("the drawn card records its frame");
    assert!(
        screen.contains_rect(window_after),
        "scrolling must not push the frame outside the screen: {window_after:?}"
    );
}

/// Read the Sign card's pinned footer band and the body viewport.
///
/// The footer band starts at the painted separator, so the body clip has to end
/// a whole item spacing above it; it is not the boundary the body was sized
/// against.
fn sign_card_footer_and_clip(app: &PdfxiApp) -> (egui::Rect, egui::Rect) {
    let footer = app
        .signing
        .footer_rect
        .expect("the drawn card records its footer band");
    let clip = app
        .signing
        .scroll_clip_rect
        .expect("the drawn card records its scroll viewport");
    (footer, clip)
}

/// The card's `Sign` button rect, looked up by its exact AccessKit label.
fn sign_card_sign_button(harness: &Harness<'static, PdfxiApp>) -> egui::Rect {
    harness
        .get_by_role_and_label(egui::accesskit::Role::Button, "Sign")
        .rect()
}

/// BUG-028: the installed 0.1.11 card let the scroll body reach into its pinned
/// footer (Close top 1110 < Sign bottom 1185) because the body height reserved a
/// fixed 200-point chrome constant. The footer is now measured from its own
/// row, the body takes the room the capped window really offers minus that
/// footer and a bottom inset, and the clip ends above the separator at both
/// screen sizes.
#[test]
fn sign_card_body_stays_above_the_measured_footer_at_both_sizes() {
    for (width, height) in [(1600.0_f32, 1000.0_f32), (1067.0, 667.0)] {
        let mut app = PdfxiApp::new();
        app.signing.open = true;
        // A recipient enables Send request and gives the request form values.
        app.signing.request_recipient = "ada@example.com".to_owned();

        let mut harness = styled_card_harness(egui::vec2(width, height), app, |app, ctx| {
            app.signing_dialog_ui(ctx)
        });
        harness.run();
        let screen = harness_screen(width, height);

        // The painted frame still fits the screen with no tolerance (BUG-026).
        let window = harness
            .state()
            .signing
            .window_rect
            .expect("the drawn card records its frame");
        assert!(
            screen.contains_rect(window),
            "{width}x{height}: the card frame {window:?} must fit the screen {screen:?}"
        );

        let (footer, clip) = sign_card_footer_and_clip(harness.state());
        assert!(
            window.contains_rect(clip),
            "{width}x{height}: the body viewport {clip:?} must be inside the frame {window:?}"
        );
        assert!(
            window.contains_rect(footer),
            "{width}x{height}: the footer band {footer:?} must be inside the frame {window:?}"
        );
        // The whole point of the fix: the body clip ends above the separator.
        assert!(
            clip.bottom() <= footer.top(),
            "{width}x{height}: body clip {clip:?} must end above the footer {footer:?}"
        );

        // The footer reservation is measured from the row egui paints, not from
        // a constant: the painted band plus the gap above it is what the body
        // was charged.
        let spacing = harness.ctx.style().spacing.item_spacing.y;
        let measured =
            super::shell::signing::sign_card_footer_height(&harness.ctx, &harness.ctx.style());
        let painted = footer.height() + spacing;
        assert!(
            (painted - measured).abs() <= 1.0,
            "{width}x{height}: reserved footer {measured} must match the painted row {painted} \
             (footer {footer:?}, spacing {spacing})"
        );

        let close = harness
            .get_by_role_and_label(egui::accesskit::Role::Button, "Close")
            .rect();
        let sign = sign_card_sign_button(&harness);
        assert!(
            close.top() >= footer.top() && close.bottom() <= footer.bottom() + 1.0,
            "{width}x{height}: the pinned Close row {close:?} must be in the footer {footer:?}"
        );

        // At the opening scroll position the Sign button is either fully above
        // the footer (1600x1000: the installed check's own assertion,
        // `Close top >= Sign bottom`) or still below the body viewport, so it
        // cannot be reached or read yet (1067x667).
        if clip.contains_rect(sign) {
            assert!(
                sign.bottom() <= footer.top(),
                "{width}x{height}: the Sign button {sign:?} must sit above the footer {footer:?}"
            );
            assert!(
                close.top() >= sign.bottom(),
                "{width}x{height}: Close top {} must not be above Sign bottom {}",
                close.top(),
                sign.bottom()
            );
        } else {
            assert!(
                sign.top() >= clip.bottom(),
                "{width}x{height}: an unreached Sign button {sign:?} must be below the body \
                 viewport {clip:?}"
            );
        }

        // Scroll through every position to the end of the body. The clip always
        // ends above the footer, the pinned row never moves, and at every
        // position where the Sign button is fully inside the viewport it sits
        // above the footer and cannot overlap Close. (egui's AccessKit bounds
        // are layout rects, not clipped paint rects, so a *partially* clipped
        // button still reports bounds below the clip; a fully visible one is the
        // state a user or a screen reader can act on.)
        let mut last_top = harness.get_by_label("Tracked requests").rect().top();
        for step in 0..600 {
            let sign_now = sign_card_sign_button(&harness);
            let close_now = harness
                .get_by_role_and_label(egui::accesskit::Role::Button, "Close")
                .rect();
            let (footer_now, clip_now) = sign_card_footer_and_clip(harness.state());
            assert_eq!(
                footer_now, footer,
                "{width}x{height}: the footer must not move while the body scrolls"
            );
            assert_eq!(
                close_now, close,
                "{width}x{height}: the pinned Close row must not move while the body scrolls"
            );
            assert!(
                clip_now.bottom() <= footer_now.top(),
                "{width}x{height}: the body clip must stay above the footer while scrolling"
            );
            if clip_now.contains_rect(sign_now) {
                assert!(
                    sign_now.bottom() <= footer_now.top(),
                    "{width}x{height}: step {step}: the visible Sign button {sign_now:?} must sit \
                     above the footer {footer_now:?}"
                );
                assert!(
                    !sign_now.intersects(close_now),
                    "{width}x{height}: step {step}: the visible Sign button {sign_now:?} must not \
                     overlap Close {close_now:?}"
                );
            }
            let heading_top = harness.get_by_label("Tracked requests").rect().top();
            if heading_top == last_top && step > 0 {
                // The body reached its end: further wheel events move nothing.
                break;
            }
            last_top = heading_top;

            harness.event(egui::Event::PointerMoved(clip_now.center()));
            harness.event(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: egui::vec2(0.0, -1.0),
                modifiers: egui::Modifiers::NONE,
            });
            harness.run();
        }
        // BUG-071 round 3 moved Sign next to Close as a pinned action row, so
        // it no longer scrolls inside the body. It must still be fully inside
        // the frame and must not overlap the Close row.
        assert!(
            window.contains_rect(sign),
            "{width}x{height}: the pinned Sign button {sign:?} must stay inside the frame {window:?}"
        );
        assert!(
            !sign.intersects(close),
            "{width}x{height}: the pinned Sign button {sign:?} must not overlap Close {close:?}"
        );

        // The frame still fits after scrolling, and the last control can be
        // scrolled a whole inset above the clip bottom.
        let window_after = harness
            .state()
            .signing
            .window_rect
            .expect("the drawn card records its frame");
        assert!(
            screen.contains_rect(window_after),
            "{width}x{height}: scrolling must not push the frame outside the screen"
        );
        let last = harness.get_by_label("Tracked requests").rect();
        let clip_after = harness
            .state()
            .signing
            .scroll_clip_rect
            .expect("the drawn card records its scroll viewport");
        assert!(
            last.bottom() <= clip_after.bottom(),
            "{width}x{height}: the last body heading {last:?} must scroll inside the viewport \
             {clip_after:?}"
        );
    }
}

/// BUG-035: `Request signature` opened the Sign card with the request form
/// below the fold at 1067x667 and no visible scrollbar, while the status line
/// named the recipient field. The command must scroll the body to the request
/// section and focus `Recipient email`; the certificate fields stay reachable
/// by scrolling back up.
#[test]
fn request_signature_scrolls_to_and_focuses_the_recipient_field_at_150_percent() {
    const WIDTH: f32 = 1067.0;
    const HEIGHT: f32 = 667.0;
    let mut app = PdfxiApp::new();
    app.open_document(&fixture("../../fixtures/minimal.pdf"));
    app.dispatch(AppCommand::RequestSignature, None);
    assert!(app.sign_dialog_open(), "the command opens the Sign card");
    assert!(
        app.signing.focus_request,
        "the command requests the first focus"
    );

    let mut harness = styled_card_harness(egui::vec2(WIDTH, HEIGHT), app, |app, ctx| {
        app.signing_dialog_ui(ctx)
    });
    harness.run();

    let clip = harness
        .state()
        .signing
        .scroll_clip_rect
        .expect("the drawn card records its scroll viewport");
    let label = harness
        .get_by_role_and_label(egui::accesskit::Role::Label, "Recipient email")
        .rect();
    assert!(
        clip.contains_rect(label),
        "the Recipient email label {label:?} must be inside the body clip {clip:?} on open"
    );
    let focused = harness
        .query_all_by_role(egui::accesskit::Role::TextInput)
        .find(|node| node.is_focused())
        .expect("a text field is focused on open");
    assert!(
        clip.contains_rect(focused.rect()),
        "the focused field {:?} must be inside the body clip {clip:?}",
        focused.rect()
    );
    assert!(
        focused.rect().top() >= label.bottom() - 1.0,
        "the focused field {:?} must be the recipient editor below its label {label:?}",
        focused.rect()
    );
    assert!(
        harness.state().signing.request_recipient.is_empty(),
        "the focused field is the empty recipient editor"
    );
    assert!(
        !harness.state().signing.focus_request,
        "the one-shot focus request is cleared after the frame"
    );

    // The certificate controls stay reachable: scroll the body back to the top.
    let mut steps = 0;
    while !clip.contains_rect(harness.get_by_label("Choose PFX...").rect()) && steps < 200 {
        harness.event(egui::Event::PointerMoved(clip.center()));
        harness.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: egui::vec2(0.0, 1.0),
            modifiers: egui::Modifiers::NONE,
        });
        harness.run();
        steps += 1;
    }
    assert!(
        clip.contains_rect(harness.get_by_label("Choose PFX...").rect()),
        "the certificate controls must stay reachable by scrolling up"
    );
}

/// BUG-016: at 1600x1000 Help opened with Getting started, Keyboard shortcuts,
/// Themes and the long Privacy paragraph above the fold, so the six task
/// topics were below the viewport. The topics now come first and the window
/// scrolls inside the screen.
#[test]
fn help_window_shows_the_task_topics_on_open_at_1600x1000() {
    let mut app = PdfxiApp::new();
    app.help_open = true;

    let mut harness = Harness::builder()
        .with_size(egui::vec2(1600.0, 1000.0))
        .build_state(|ctx, app| app.help_window_ui(ctx), app);
    harness.run();
    let screen = harness_screen(1600.0, 1000.0);

    // The first task topic is visible on open, without touching a scrollbar.
    let edit_text = harness.get_by_label("Task: edit text").rect();
    assert_visible(edit_text, screen, "`Task: edit text` on open");

    // All six task topics are laid out and reachable.
    for topic in HelpTopic::ALL {
        harness.get_by_label(topic.title());
    }
    let topics = harness.get_by_label("Task topics").rect();
    assert_visible(topics, screen, "the `Task topics` heading");

    // The task list comes before the long privacy section.
    let privacy = harness
        .get_by_label("Privacy: what leaves this machine")
        .rect();
    assert!(
        privacy.top() > topics.bottom(),
        "the task topics must precede the privacy section: topics={topics:?} privacy={privacy:?}"
    );

    // The existing sections and controls stay, and the window bottom stays on
    // screen (the frame scrolls rather than growing past the display).
    harness.get_by_label("Getting started");
    harness.get_by_label("Keyboard shortcuts");
    harness.get_by_label_contains("F1 help");
    let guide = harness.get_by_label("Open user guide").rect();
    assert!(
        guide.bottom() <= screen.bottom() - 8.0,
        "the end of the help content must stay on screen: {guide:?}"
    );
}

/// Ctrl+wheel is reported by egui as a zoom delta, not a scroll delta. The
/// canvas must turn it into a document zoom (centred on the pointer) and keep a
/// plain wheel scrolling.
#[test]
fn ctrl_wheel_zooms_the_canvas_and_plain_wheel_still_scrolls() {
    let mut app = PdfxiApp::new();
    app.state.open_tab("zoom.pdf");
    if let Some(tab) = app.state.active_tab_mut() {
        tab.set_page_count(1);
    }
    app.page_sizes = vec![PageSize::new(612.0, 2000.0)];

    let mut harness = Harness::builder()
        .with_size(egui::vec2(1200.0, 900.0))
        .build_state(
            |ctx, app| {
                egui::CentralPanel::default().show(ctx, |ui| app.canvas_content_ui(ui));
            },
            app,
        );
    harness.run();
    harness.event(egui::Event::PointerMoved(egui::pos2(600.0, 450.0)));
    harness.run();

    let before = harness
        .state()
        .state()
        .active_tab()
        .expect("tab")
        .zoom()
        .scale()
        .expect("custom zoom");

    // A plain wheel scrolls and leaves the document zoom alone.
    harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Line,
        delta: egui::vec2(0.0, -1.0),
        modifiers: egui::Modifiers::NONE,
    });
    harness.run_steps(20);
    assert_eq!(
        harness
            .state()
            .state()
            .active_tab()
            .expect("tab")
            .zoom()
            .scale(),
        Some(before),
        "a plain wheel must not change the document zoom"
    );
    assert!(
        harness.state().scroll_y > 0.0,
        "a plain wheel down must still scroll toward later content"
    );

    // Ctrl+wheel up zooms the document in.
    harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Line,
        delta: egui::vec2(0.0, 1.0),
        modifiers: egui::Modifiers::CTRL,
    });
    harness.run_steps(40);
    let zoomed_in = harness
        .state()
        .state()
        .active_tab()
        .expect("tab")
        .zoom()
        .scale()
        .expect("custom zoom");
    assert!(
        zoomed_in > before,
        "ctrl+wheel up must zoom in: {before} -> {zoomed_in}"
    );
    assert!(
        zoomed_in <= 8.0,
        "zoom must stay within the supported range, got {zoomed_in}"
    );
    assert!(
        harness.state().status().contains("Zoom:"),
        "status should report the zoom, got {:?}",
        harness.state().status()
    );
}

/// DESIGN.md 6.12/10: the wheel over the rail, the pages panel or the tools
/// panel scrolls that surface (when it can) and never the document behind it.
/// Only the canvas turns a wheel into document scrolling.
#[test]
fn wheel_over_rail_or_panels_never_scrolls_the_document() {
    use crate::ui::shell::capabilities::RailItem;

    let mut app = app_with_measured_letter();
    app.page_sizes = vec![PageSize::new(612.0, 2000.0)];
    app.active_rail = RailItem::Pages;
    app.tools_open = true;
    let mut harness = full_harness(app);
    harness.run_steps(2);

    let wheel = |harness: &mut Harness<'_, PdfxiApp>, at: egui::Pos2| {
        harness.event(egui::Event::PointerMoved(at));
        harness.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: egui::vec2(0.0, -3.0),
            modifiers: egui::Modifiers::NONE,
        });
        harness.run_steps(3);
    };

    let before = (harness.state().scroll_x, harness.state().scroll_y);
    // The rail is the left 72 points; the pages panel follows it; the tools
    // panel is docked at the right edge of a 1600-point window.
    for (name, at) in [
        ("rail", egui::pos2(36.0, 300.0)),
        ("pages panel", egui::pos2(72.0 + 112.0, 300.0)),
        ("tools panel", egui::pos2(1600.0 - 112.0, 300.0)),
    ] {
        wheel(&mut harness, at);
        assert_eq!(
            (harness.state().scroll_x, harness.state().scroll_y),
            before,
            "{name}: a wheel over the panel must not scroll the document"
        );
    }

    // The same wheel over the canvas does scroll the document.
    wheel(&mut harness, egui::pos2(800.0, 450.0));
    assert!(
        harness.state().scroll_y > before.1,
        "the canvas must still scroll on wheel: {:?} -> {:?}",
        before,
        (harness.state().scroll_x, harness.state().scroll_y)
    );
}

/// Screen size every overlay test below uses.
const OVERLAY_CANVAS_SIZE: egui::Vec2 = egui::vec2(1600.0, 1000.0);

/// The inner margin `canvas_content_ui` frames its content with, in points.
const OVERLAY_CANVAS_INSET: f32 = 18.0;

/// The app layered exactly like `PdfxiApp::ui`: the canvas on the central
/// panel, then the Help window drawn above it as an `egui` area.
fn canvas_overlay_harness(app: PdfxiApp) -> Harness<'static, PdfxiApp> {
    Harness::builder()
        .with_size(OVERLAY_CANVAS_SIZE)
        .build_state(
            |ctx, app| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ctx, |ui| app.canvas_content_ui(ui));
                // Windows are shown after the panels, exactly like the shell;
                // the canvas sees the window's area from the next frame on.
                app.help_window_ui(ctx);
            },
            app,
        )
}

/// An open one-page document, zoomed past the viewport so page 0 lies under
/// every point of the canvas and an overlay always lands on the page.
fn app_with_zoomed_page() -> PdfxiApp {
    let mut app = PdfxiApp::new();
    let outcome = app.open_document(&fixture("../../fixtures/minimal.pdf"));
    assert!(
        matches!(outcome, OpenOutcome::Opened { .. }),
        "the fixture must open: {outcome:?}"
    );
    if let Some(tab) = app.state.active_tab_mut() {
        tab.set_page_count(1);
    }
    app.page_sizes = vec![PageSize::new(612.0, 792.0)];
    app.state
        .set_zoom(Zoom::custom(2.0))
        .expect("the tab is open");
    app
}

/// The screen rectangle of page `page`, mapped with the same layout helpers and
/// frame inset the canvas uses.
fn canvas_page_rect(harness: &Harness<'_, PdfxiApp>, page: usize) -> egui::Rect {
    let app = harness.state();
    let viewport = CanvasSize::new(
        OVERLAY_CANVAS_SIZE.x - 2.0 * OVERLAY_CANVAS_INSET,
        OVERLAY_CANVAS_SIZE.y - 2.0 * OVERLAY_CANVAS_INSET,
    );
    let layout = layout_for_state(&app.state, viewport, &app.page_sizes)
        .expect("the canvas lays the page out");
    let pad_x = canvas_pad_x(&layout, viewport);
    let geometry = layout.pages().get(page).expect("page 0 is laid out");
    egui::Rect::from_min_size(
        egui::pos2(
            OVERLAY_CANVAS_INSET + geometry.rect.x - app.scroll_x + pad_x,
            OVERLAY_CANVAS_INSET + geometry.rect.y - app.scroll_y,
        ),
        egui::vec2(geometry.rect.width, geometry.rect.height),
    )
}

/// Whether the canvas owns `pos`, decided exactly as the canvas decides it.
fn canvas_owns(harness: &Harness<'_, PdfxiApp>, pos: egui::Pos2) -> bool {
    super::shell::document_view::canvas_owns_pointer(
        harness.ctx.layer_id_at(pos),
        egui::LayerId::background(),
    )
}

/// A point inside `rect` that an `egui` area (the Help window) covers
/// (`covered`) or that the canvas owns (`!covered`).
fn overlay_point(
    harness: &Harness<'_, PdfxiApp>,
    rect: egui::Rect,
    covered: bool,
) -> Option<egui::Pos2> {
    let step = 16.0;
    let mut y = rect.top() + 8.0;
    while y < rect.bottom() - 8.0 {
        let mut x = rect.left() + 8.0;
        while x < rect.right() - 8.0 {
            let pos = egui::pos2(x, y);
            if canvas_owns(harness, pos) != covered {
                return Some(pos);
            }
            x += step;
        }
        y += step;
    }
    None
}

/// Move the pointer to `pos` and click the primary button there.
///
/// The Help window keeps requesting repaints (its area re-measures itself), so
/// every frame here is an explicit `step` instead of `run`.
fn click_at(harness: &mut Harness<'_, PdfxiApp>, pos: egui::Pos2) {
    harness.event(egui::Event::PointerMoved(pos));
    harness.step();
    harness.event(egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    });
    harness.step();
    harness.event(egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    });
    harness.step();
}

/// BUG-017: the top-bar `Request signature` tile dispatched `AppCommand::Sign`.
/// With the Sign card already open and an identity loaded, that command started
/// the certificate signing flow, while the Tools row with the same label only
/// opened the card. The tile now dispatches `request-signature`, so a click on
/// it repeats the next step and never signs.
#[test]
fn the_request_signature_tile_never_signs_with_a_loaded_identity() {
    let mut app = PdfxiApp::new();
    let outcome = app.open_document(&fixture("../../fixtures/minimal.pdf"));
    assert!(
        matches!(outcome, OpenOutcome::Opened { .. }),
        "the fixture must open: {outcome:?}"
    );
    let id = app.state.active_tab_id().expect("the fixture opened a tab");
    // The card open with a real identity loaded is exactly the state in which
    // `AppCommand::Sign` applies a certificate signature.
    app.signing.open = true;
    app.signing.tab = Some(id);
    app.signing.page = 0;
    let pfx = fixture("../pdfxi-security/tests/fixtures/pfx/leaf-aes256.pfx");
    let identity = SigningIdentity::from_pfx(
        &std::fs::read(&pfx).expect("the pinned PFX fixture is readable"),
        "pdfxi-test-pfx",
    )
    .expect("the pinned PFX imports");
    app.signing.subject = Some(identity.signer_subject());
    app.signing.identity = Some(identity);
    assert!(app.signing_ready(), "the Sign card is ready to sign");

    let mut harness = Harness::builder()
        .with_size(egui::vec2(1600.0, 120.0))
        .build_state(
            |ctx, app| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let palette = Palette::for_mode(app.theme);
                    app.document_bar_ui(ui, palette);
                });
            },
            app,
        );
    harness.run();
    harness.get_by_label("Request signature").click();
    harness.run();

    let app = harness.state();
    assert!(
        !app.can_undo(),
        "a top-bar click must not add a signing revision"
    );
    assert!(
        app.signing.identity.is_some(),
        "the loaded identity is untouched"
    );
    assert!(
        app.signing.verification.is_none(),
        "the tile must not produce a signature"
    );
    assert!(
        app.signing.error.is_none(),
        "no signing attempt may run: {:?}",
        app.signing.error
    );
    assert!(
        app.signing_ready(),
        "the card is still ready to sign on its own Sign button"
    );
    assert_eq!(
        app.status(),
        "Signature request: type the recipient, then Send request",
        "the tile repeats the request step instead of signing"
    );
}

/// BUG-018: with the Place signature card armed, a press inside the Help window
/// covering the page placed a signature behind the window, closed the card and
/// reported the placement in the status line. The canvas now requires its own
/// layer to own the pointer, so the click inside Help does nothing and the same
/// page clicked outside Help still places.
#[test]
fn a_click_inside_the_help_window_does_not_place_a_signature_behind_it() {
    let mut app = app_with_zoomed_page();
    app.open_place_signature_dialog();
    app.signature_place.typed = "Ada Lovelace".to_owned();
    app.signature_place.armed = true;
    app.help_open = true;
    let before = app.status().to_owned();
    assert!(
        app.signature_placement_armed(),
        "the card is open, armed and bound to the active tab"
    );

    let mut harness = canvas_overlay_harness(app);
    harness.run_steps(2);
    assert!(harness.state().help_open(), "the Help window is open");

    let page = canvas_page_rect(&harness, 0);
    let in_help = overlay_point(&harness, page, true)
        .expect("the Help window must cover part of the page for this test");
    click_at(&mut harness, in_help);

    {
        let app = harness.state();
        assert_eq!(
            app.annotation_count(),
            0,
            "a click inside Help must not place a signature behind it"
        );
        assert!(
            !app.can_undo(),
            "a click inside Help must not add a document revision"
        );
        assert_eq!(
            app.status(),
            before,
            "the click must not report a placement"
        );
        assert!(
            app.signature_place.open && app.signature_place.armed,
            "the card must stay open and armed"
        );
        assert!(app.help_open(), "the click must not close Help");
        assert!(
            !app.signature_place.press_held,
            "the canvas must not hold a gesture for a press it does not own"
        );
    }

    // The same page, outside the Help window, still places.
    let page = canvas_page_rect(&harness, 0);
    let outside = overlay_point(&harness, page, false)
        .expect("part of the page must be outside every window");
    click_at(&mut harness, outside);

    let app = harness.state();
    assert!(
        !app.signature_place.open,
        "a page click outside Help still places and closes the card"
    );
    assert!(app.can_undo(), "the placement is one undoable revision");
    assert_eq!(app.annotation_count(), 1, "one signature was placed");
    assert!(
        app.status().contains("Placed typed signature"),
        "the placement is reported: {:?}",
        app.status()
    );
}

/// BUG-018: the comment tool had the same hole. With the note tool armed, a
/// click inside the Help window opened a note draft for the point behind the
/// window. The click inside Help must now do nothing, and the same page outside
/// Help must still open the draft.
#[test]
fn a_click_inside_the_help_window_does_not_start_a_comment_behind_it() {
    let mut app = app_with_zoomed_page();
    app.dispatch(AppCommand::Comment, None);
    assert!(app.note_tool_active(), "the note tool is armed");
    app.help_open = true;
    let before = app.status().to_owned();

    let mut harness = canvas_overlay_harness(app);
    harness.run_steps(2);

    let page = canvas_page_rect(&harness, 0);
    let in_help = overlay_point(&harness, page, true)
        .expect("the Help window must cover part of the page for this test");
    click_at(&mut harness, in_help);

    {
        let app = harness.state();
        assert!(
            !app.note_draft_open(),
            "a click inside Help must not open a note draft behind it"
        );
        assert_eq!(app.status(), before, "the click must not report a note");
        assert!(
            app.note_tool_active(),
            "the click inside Help leaves the note tool armed"
        );
        assert!(app.help_open(), "the click must not close Help");
    }

    // The same page, outside the Help window, still opens the draft.
    let page = canvas_page_rect(&harness, 0);
    let outside = overlay_point(&harness, page, false)
        .expect("part of the page must be outside every window");
    click_at(&mut harness, outside);

    let app = harness.state();
    assert!(
        app.note_draft_open(),
        "a page click outside Help still opens the note draft"
    );
    assert!(
        !app.note_tool_active(),
        "the draft takes the note tool out of placement mode"
    );
}

/// T-0430/T-0434: Delete acts only while the canvas owns the pointer. An
/// overlay drawn over the page (here a toolbar window) takes the key, while the
/// same key over bare page still deletes.
#[test]
fn delete_over_a_toolbar_does_not_delete_the_selected_comment() {
    let mut app = app_with_zoomed_page();
    app.dispatch(
        AppCommand::AddNote {
            page: 0,
            x: 100.0,
            y: 500.0,
            contents: "Toolbar guard".to_owned(),
        },
        None,
    );
    assert_eq!(app.annotation_count(), 1);
    let entry = app.annotations()[0].clone();
    assert!(app.begin_comment_drag_object(0, entry.object, 112.0, 512.0));
    assert!(!app.finish_comment_drag(112.0, 512.0), "a click selects");
    assert!(app.selected_annotation().is_some());

    let mut harness = Harness::builder()
        .with_size(OVERLAY_CANVAS_SIZE)
        .build_state(
            |ctx, app| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ctx, |ui| app.canvas_content_ui(ui));
                egui::Window::new("Toolbar")
                    .fixed_pos(egui::pos2(30.0, 30.0))
                    .fixed_size(egui::vec2(260.0, 90.0))
                    .show(ctx, |ui| {
                        let _ = ui.button("Delete");
                    });
            },
            app,
        );
    harness.run_steps(2);

    fn send_delete(harness: &mut Harness<'_, PdfxiApp>) {
        harness.event(egui::Event::Key {
            key: egui::Key::Delete,
            physical_key: Some(egui::Key::Delete),
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        });
        harness.step();
    }

    // Pointer inside the toolbar window: the canvas does not own it.
    harness.event(egui::Event::PointerMoved(egui::pos2(80.0, 70.0)));
    harness.step();
    assert!(!canvas_owns(&harness, egui::pos2(80.0, 70.0)));
    send_delete(&mut harness);
    assert_eq!(
        harness.state().annotation_count(),
        1,
        "Delete over a toolbar must not remove a page annotation"
    );
    assert!(harness.state().selected_annotation().is_some());

    // Pointer over bare page: Delete removes the same selection.
    let page = canvas_page_rect(&harness, 0);
    let outside = overlay_point(&harness, page, false)
        .expect("part of the page must be outside every window");
    harness.event(egui::Event::PointerMoved(outside));
    harness.step();
    send_delete(&mut harness);
    assert_eq!(
        harness.state().annotation_count(),
        0,
        "Delete over the page still deletes the visible selection"
    );
}

// ---------------------------------------------------------------------------
// BUG-032 / T-0443: the shell bars and panels share the canvas layer.
// ---------------------------------------------------------------------------

/// The full product shell exactly as `PdfxiApp::update` draws it: title bar,
/// command bar, find bar, rail, Pages and Tools panels, status line, bottom bar
/// and the canvas central panel. BUG-032 only exists in that real layout, so
/// these tests never hand-build a central panel.
fn shell_harness(app: PdfxiApp) -> Harness<'static, PdfxiApp> {
    Harness::builder()
        .with_size(egui::vec2(1600.0, 1000.0))
        .build_state(|ctx, app| app.shell_ui(ctx), app)
}

/// The real shell's visible canvas: the central panel rectangle left after
/// every bar and side panel, its content origin (the frame's 18 pt inset), the
/// layout the canvas built for it, and the horizontal centring padding.
fn shell_canvas(harness: &Harness<'_, PdfxiApp>) -> (egui::Rect, egui::Pos2, CanvasLayout, f32) {
    let rect = harness.ctx.available_rect();
    let origin = rect.min + egui::vec2(OVERLAY_CANVAS_INSET, OVERLAY_CANVAS_INSET);
    let viewport = CanvasSize::new(
        (rect.width() - 2.0 * OVERLAY_CANVAS_INSET).max(1.0),
        (rect.height() - 2.0 * OVERLAY_CANVAS_INSET).max(1.0),
    );
    let app = harness.state();
    let layout = layout_for_state(&app.state, viewport, &app.page_sizes)
        .expect("the real shell lays the page out");
    let pad_x = canvas_pad_x(&layout, viewport);
    (rect, origin, layout, pad_x)
}

/// A one-page document at 150% and scrolled, so the page lies under the command
/// bar, the bottom bar and the Pages thumbnails in canvas coordinates. The
/// ledger page is wide enough to scroll horizontally and small enough at 150%
/// that the harness's texture side limit is respected. Without this the shell
/// clicks could not map onto the page at all and the regression tests would
/// pass for the wrong reason.
fn app_under_shell_bars() -> PdfxiApp {
    let mut app = PdfxiApp::new();
    let outcome = app.open_document(&fixture("../../fixtures/size-ledger.pdf"));
    assert!(
        matches!(outcome, OpenOutcome::Opened { .. }),
        "the fixture must open: {outcome:?}"
    );
    if let Some(tab) = app.state.active_tab_mut() {
        tab.set_page_count(1);
    }
    app.page_sizes = vec![PageSize::new(1224.0, 792.0)];
    app.state
        .set_zoom(Zoom::custom(1.5))
        .expect("the tab is open");
    app.scroll_x = 200.0;
    app.scroll_y = 300.0;
    app
}

/// Re-park the page under the bars after a bar click scrolled it to a page.
fn park_page_under_bars(harness: &mut Harness<'_, PdfxiApp>) {
    harness.state_mut().scroll_x = 200.0;
    harness.state_mut().scroll_y = 300.0;
    harness.run_steps(2);
}

/// The PDF point a screen position maps to in the real shell canvas.
fn shell_pdf_point(harness: &Harness<'_, PdfxiApp>, screen: egui::Pos2) -> (usize, f32, f32) {
    let (_, origin, layout, pad_x) = shell_canvas(harness);
    let app = harness.state();
    let point = screen_to_canvas(screen, origin, app.scroll_x - pad_x, app.scroll_y);
    let (page, x_down, y_down) = layout
        .page_point(point)
        .unwrap_or_else(|| panic!("{screen:?} must map onto the scrolled page for this test"));
    let pdf = app
        .page_local_to_pdf(page, x_down, y_down)
        .expect("the page media box maps");
    (page, pdf.x, pdf.y)
}

/// The screen rectangle of page 0 in the real shell.
fn shell_page_rect(harness: &Harness<'_, PdfxiApp>) -> egui::Rect {
    let (_, origin, layout, pad_x) = shell_canvas(harness);
    let app = harness.state();
    let geometry = layout.pages().first().expect("one laid-out page").rect;
    egui::Rect::from_min_size(
        egui::pos2(
            origin.x + geometry.x - app.scroll_x + pad_x,
            origin.y + geometry.y - app.scroll_y,
        ),
        egui::vec2(geometry.width, geometry.height),
    )
}

/// The screen rectangle of one annotation in the real shell.
fn shell_note_rect(harness: &Harness<'_, PdfxiApp>, entry: &AnnotationEntry) -> egui::Rect {
    let (_, origin, layout, pad_x) = shell_canvas(harness);
    let app = harness.state();
    let local = app
        .page_pdf_rect_to_local(entry.page, entry.view.rect)
        .expect("the note maps back to the page");
    let mapped = layout
        .page_rect_to_canvas(entry.page, local)
        .expect("the note's page is laid out");
    egui::Rect::from_min_size(
        egui::pos2(
            origin.x + mapped.x - app.scroll_x + pad_x,
            origin.y + mapped.y - app.scroll_y,
        ),
        egui::vec2(mapped.width, mapped.height),
    )
}

/// T-0445/BUG-034: the real shell maps a pointer on a cropped, intrinsically
/// rotated page through the CropBox origin to the expected PDF point, and a
/// note placed at that pointer commits the same page-local rectangle.
#[test]
fn shell_pointer_on_a_cropped_rotated_page_uses_the_crop_origin() {
    use crate::ui::shell::session::test_support;
    let media = [0, 0, 612, 792];
    let crop = [50, 60, 562, 732];
    let (app, _id) = test_support::app_with_boxes(
        media,
        Some(crop),
        90,
        crate::Zoom::custom(1.0),
        crate::Rotation::Deg0,
    );
    let mut harness = shell_harness(app);
    harness.run_steps(1);
    let (_, origin, layout, pad_x) = shell_canvas(&harness);
    let geometry = layout.page(0).expect("page 0");
    // PDFium's page size is the CropBox (512 x 672) swapped by `/Rotate 90`.
    assert!((geometry.width_pt - 672.0).abs() < 0.01);
    assert!((geometry.height_pt - 512.0).abs() < 0.01);
    let local = (200.0_f32, 300.0_f32);
    let (dx, dy) = crate::canvas::rotate_point(
        local.0,
        local.1,
        geometry.width_pt,
        geometry.height_pt,
        geometry.rotation,
    );
    let screen = egui::pos2(
        origin.x + geometry.rect.x + dx * geometry.scale - harness.state().scroll_x + pad_x,
        origin.y + geometry.rect.y + dy * geometry.scale - harness.state().scroll_y,
    );
    let (page, pdf_x, pdf_y) = shell_pdf_point(&harness, screen);
    assert_eq!(page, 0);
    assert!((pdf_x - 350.0).abs() < 0.01, "x expected 350, got {pdf_x}");
    assert!((pdf_y - 260.0).abs() < 0.01, "y expected 260, got {pdf_y}");

    let app = harness.state_mut();
    app.begin_note_draft_at_pointer(0, local.0, local.1);
    assert!(app.note_draft_open(), "the pointer opens a note draft");
    app.set_note_draft_text("Crop and rotate".to_owned());
    app.dispatch(AppCommand::SaveNoteDraft, None);
    assert_eq!(app.annotation_count(), 1, "{:?}", app.comments_error());
    let rect = app.annotations()[0].view.rect;
    let saved = app
        .page_pdf_rect_to_local(0, rect)
        .expect("the note maps back");
    assert!((saved.x - local.0).abs() < 0.02, "{saved:?}");
    assert!(
        (saved.y + saved.height - local.1).abs() < 0.02,
        "the icon's lower-left anchor is the pointer: {saved:?}"
    );
    assert!(
        rect.x0() >= 50.0 - 0.02
            && rect.x1() <= 562.0 + 0.02
            && rect.y0() >= 60.0 - 0.02
            && rect.y1() <= 732.0 + 0.02,
        "the note must stay inside the CropBox: {rect:?}"
    );
}

/// The cursor icon the app requested for the frame just run.
fn cursor_icon(harness: &Harness<'_, PdfxiApp>) -> egui::CursorIcon {
    harness.ctx.output(|out| out.cursor_icon)
}

/// A shell-bar press placed nothing, closed nothing, and showed no cue.
fn assert_shell_press_placed_nothing(harness: &Harness<'_, PdfxiApp>, what: &str) {
    let app = harness.state();
    assert_eq!(
        app.annotation_count(),
        0,
        "{what}: a shell-bar press must not place a signature"
    );
    assert!(
        !app.can_undo(),
        "{what}: a shell-bar press must not add a document revision"
    );
    assert!(
        app.signature_place.open,
        "{what}: the Place signature card must stay open"
    );
    assert!(
        app.signature_place.armed,
        "{what}: placement must stay armed"
    );
    assert!(
        !app.signature_place.press_held,
        "{what}: the canvas must not hold a gesture it does not own"
    );
    assert!(
        !app.status().contains("Placed"),
        "{what}: the status must not report a placement: {:?}",
        app.status()
    );
    assert_ne!(
        cursor_icon(harness),
        egui::CursorIcon::Crosshair,
        "{what}: a shell bar outside the visible canvas must not show the placement crosshair"
    );
}

/// BUG-032: every shell bar and panel is drawn on the canvas's background
/// layer. With the Place signature card armed on open, a press over the command
/// bar, the bottom bar or a Pages thumbnail used to map onto a hidden part of
/// the page, place a typed signature there and close the card. The canvas now
/// gates every gesture on its visible interaction region as well as the layer,
/// while a press inside the visible page still places.
#[test]
fn place_signature_armed_ignores_shell_bars_and_thumbnails() {
    let mut app = app_under_shell_bars();
    app.open_place_signature_dialog();
    app.signature_place.typed = "Ada Lovelace".to_owned();
    assert!(
        app.signature_placement_armed(),
        "the card is open, armed and bound to the active tab"
    );
    let before_zoom = app.state.active_tab().and_then(|tab| tab.zoom().scale());

    let mut harness = shell_harness(app);
    harness.run_steps(2);

    let controls = [
        (egui::accesskit::Role::Button, "Find"),
        (egui::accesskit::Role::Button, "Next page"),
        (egui::accesskit::Role::Button, "Page 1"),
    ];
    for (role, label) in controls {
        park_page_under_bars(&mut harness);
        let center = harness.get_by_role_and_label(role, label).rect().center();
        let (rect, ..) = shell_canvas(&harness);
        assert!(
            !rect.contains(center),
            "{label} must lie outside the visible canvas: center={center:?} canvas={rect:?}"
        );
        // Red precondition: the control's position maps onto the page when the
        // canvas is scrolled, so before the fix it placed a hidden signature.
        let _ = shell_pdf_point(&harness, center);

        // Drive press and release in separate frames: a canvas gesture reads
        // `primary_pressed`, which a batched synthetic click would not show.
        click_at(&mut harness, center);
        harness.run_steps(2);
        assert_shell_press_placed_nothing(&harness, label);
    }

    // The same page, inside the visible canvas, still places and closes.
    park_page_under_bars(&mut harness);
    let (rect, ..) = shell_canvas(&harness);
    let visible = shell_page_rect(&harness).intersect(rect);
    assert!(
        visible.width() > 8.0 && visible.height() > 8.0,
        "part of the page must be inside the visible canvas: {visible:?}"
    );
    click_at(&mut harness, visible.center());
    harness.run_steps(2);

    let app = harness.state();
    assert_eq!(
        app.annotation_count(),
        1,
        "a press inside the visible page still places: {:?}",
        app.status()
    );
    assert!(app.can_undo(), "the placement is one undoable revision");
    assert!(
        !app.signature_place.open,
        "a real placement closes the card"
    );
    assert!(
        app.status().contains("Placed typed signature"),
        "the placement is reported: {:?}",
        app.status()
    );
    assert_eq!(
        app.state.active_tab().and_then(|tab| tab.zoom().scale()),
        before_zoom,
        "no shell-bar click changed the zoom"
    );
}

/// BUG-032 for the note tool: with the note tool armed, a press over the
/// command bar, the bottom bar or a thumbnail used to open a note draft for the
/// hidden point behind it and show the crosshair over the panel. None of them
/// may open a draft, and a press inside the visible page still must.
#[test]
fn note_tool_on_shell_bars_opens_no_draft_but_the_visible_page_does() {
    let mut app = app_under_shell_bars();
    app.dispatch(AppCommand::Comment, None);
    assert!(app.note_tool_active(), "the note tool is armed");

    let mut harness = shell_harness(app);
    harness.run_steps(2);

    let controls = [
        (egui::accesskit::Role::Button, "Find"),
        (egui::accesskit::Role::Button, "Next page"),
        (egui::accesskit::Role::Button, "Page 1"),
    ];
    for (role, label) in controls {
        park_page_under_bars(&mut harness);
        let center = harness.get_by_role_and_label(role, label).rect().center();
        let _ = shell_pdf_point(&harness, center);

        click_at(&mut harness, center);
        harness.run_steps(2);

        let app = harness.state();
        assert!(
            !app.note_draft_open(),
            "{label}: a shell-bar press must not open a note draft behind it"
        );
        assert!(
            app.note_tool_active(),
            "{label}: the note tool stays armed after a shell press"
        );
        assert_eq!(
            app.annotation_count(),
            0,
            "{label}: no note may be committed by a shell press"
        );
        assert_ne!(
            cursor_icon(&harness),
            egui::CursorIcon::Crosshair,
            "{label}: no note crosshair over a shell bar"
        );
    }

    // A click inside the visible page still opens the draft.
    park_page_under_bars(&mut harness);
    let (rect, ..) = shell_canvas(&harness);
    let visible = shell_page_rect(&harness).intersect(rect);
    click_at(&mut harness, visible.center());
    harness.run_steps(2);

    let app = harness.state();
    assert!(
        app.note_draft_open(),
        "a visible page click still opens the note draft"
    );
    assert!(
        !app.note_tool_active(),
        "the draft takes the note tool out of placement mode"
    );
}

/// BUG-032: a note below the visible canvas was selected by a press on the
/// bottom bar, because the bar's position mapped onto the note's hidden page
/// point. The press must not select, drag or delete a marker the user cannot
/// see.
#[test]
fn a_note_below_the_viewport_is_not_selected_by_a_bottom_bar_click() {
    let app = app_under_shell_bars();
    let mut harness = shell_harness(app);
    harness.run_steps(2);
    park_page_under_bars(&mut harness);

    let next = harness
        .get_by_role_and_label(egui::accesskit::Role::Button, "Next page")
        .rect()
        .center();
    let (page, x, y) = shell_pdf_point(&harness, next);
    // The library anchors a note at its lower-left corner, so placing it 24 pt
    // below the mapped click makes the click the marker's top edge while the
    // whole marker hangs below the visible canvas.
    harness.state_mut().dispatch(
        AppCommand::AddNote {
            page,
            x,
            y: y - 24.0,
            contents: "Hidden note".to_owned(),
        },
        None,
    );
    harness.run_steps(2);
    assert_eq!(
        harness.state().annotation_count(),
        1,
        "the fixture note was added: {:?}",
        harness.state().comments_error()
    );

    let entry = harness.state().annotations()[0].clone();
    let note = shell_note_rect(&harness, &entry);
    let (canvas, ..) = shell_canvas(&harness);
    assert!(
        !note.intersects(canvas),
        "the note must be entirely below the visible canvas: note={note:?} canvas={canvas:?}"
    );

    // Before the fix this press mapped onto the hidden marker and selected it.
    click_at(&mut harness, next);
    harness.run_steps(2);

    let app = harness.state();
    assert!(
        app.selected_annotation().is_none(),
        "a bottom-bar press must not select a note below the viewport"
    );
    assert!(
        !app.comment_drag_active(),
        "no drag may anchor on a hidden note"
    );
    assert_eq!(
        app.annotation_count(),
        1,
        "the bottom-bar press must not delete the hidden note"
    );
}

/// Build the B1 selection fixture: a marker line followed by eleven numbered
/// lines, exactly like `scripts/ui-smoke.ps1`'s `New-SelectionPdf`.
fn selection_fixture_bytes() -> Vec<u8> {
    let mut lines = vec!["B1SELECTIONPROBE alpha".to_owned()];
    for line in 2..=12 {
        lines.push(format!("selection line {line:02}"));
    }
    let mut content = String::from("BT /F1 18 Tf 60 740 Td 18 TL ");
    for line in &lines {
        content.push('(');
        content.push_str(line);
        content.push_str(") Tj T* ");
    }
    content.push_str("ET");
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources \
         << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>"
            .to_owned(),
        format!(
            "<< /Length {} >>\nstream\n{}\nendstream",
            content.len(),
            content
        ),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
    ];
    let mut out = String::from("%PDF-1.4\n%PDFXI B1 selection probe\n");
    let mut offsets = Vec::new();
    for (index, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.push_str(&format!("{} 0 obj\n{}\nendobj\n", index + 1, body));
    }
    let xref = out.len();
    out.push_str(&format!("xref\n0 {}\n", objects.len() + 1));
    out.push_str("0000000000 65535 f \n");
    for offset in offsets {
        out.push_str(&format!("{offset:010} 00000 n \n"));
    }
    out.push_str(&format!(
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
        objects.len() + 1
    ));
    out.into_bytes()
}

/// Press at `from`, drag through eight steps to `to`, then release.
fn drag_primary(harness: &mut Harness<'_, PdfxiApp>, from: egui::Pos2, to: egui::Pos2) {
    harness.event(egui::Event::PointerMoved(from));
    harness.step();
    harness.event(egui::Event::PointerButton {
        pos: from,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    });
    harness.step();
    for step in 1..=8 {
        let t = step as f32 / 8.0;
        harness.event(egui::Event::PointerMoved(egui::pos2(
            from.x + (to.x - from.x) * t,
            from.y + (to.y - from.y) * t,
        )));
        harness.step();
    }
    harness.event(egui::Event::PointerButton {
        pos: to,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    });
    harness.step();
}

/// T-0453 item 2: text spans are stored in the page-local displayed frame, so a
/// cropped page's text lands at its real position instead of being treated as a
/// raw PDF coordinate. The fixture's only line is drawn at PDF `(72, 720)` on a
/// page with `/CropBox [10 10 602 782]`.
#[test]
fn text_spans_use_the_page_local_crop_frame() {
    let mut app = PdfxiApp::new();
    let outcome = app.open_document(&fixture(
        "../../fixtures/authoring/authoring-page-boxes.pdf",
    ));
    assert!(matches!(outcome, OpenOutcome::Opened { .. }), "{outcome:?}");
    let page = app.extract_text_page(0).expect("page text extracts");
    let span = page.spans().first().expect("the fixture has text");
    // PDFium splits a line into several spans; the extracted words are what
    // matters, not the first span's boundary.
    let text: String = page.spans().iter().map(|span| span.text.as_str()).collect();
    assert!(
        text.contains("All five page boxes"),
        "unexpected extracted text: {text:?}"
    );
    // Local frame: x = PDF x - CropBox.x0, y measured down from CropBox.y1.
    assert!(
        (span.x - 62.0).abs() < 8.0,
        "local x must subtract the CropBox origin: {span:?}"
    );
    assert!(
        span.y < 100.0,
        "local y must be near the page top, not a raw PDF y: {span:?}"
    );
    let pdf = app
        .page_local_rect_to_pdf(0, CanvasRect::new(span.x, span.y, span.width, span.height))
        .expect("the span maps back to PDF");
    assert!(
        (pdf.x0() - 72.0).abs() < 8.0 && pdf.y0() > 700.0 && pdf.y1() < 745.0,
        "the round-trip must recover the drawn PDF box (72, ~720): {pdf:?}"
    );
    // The pre-T-0453 code stored the PDF y as if it were page-local. Prove the
    // two frames differ enough that the wrong one would highlight the bottom
    // of the page.
    assert!(
        (span.y - pdf.y1()).abs() > 500.0,
        "the local and PDF frames must not coincide on a cropped page: local={span:?} pdf={pdf:?}"
    );
}

/// T-0453 item 4: a top-to-bottom drag on the B1 fixture copies the marker and
/// the final line in document order. The pre-fix span frame put every selection
/// box on the wrong part of the page, so the endpoints mapped inversely and the
/// clipboard ended near the first line.
#[test]
fn shell_text_drag_selects_the_marker_and_last_line_in_order() {
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/tmp/t0453-selection");
    std::fs::create_dir_all(&dir).expect("create the selection fixture directory");
    let path = dir.join("selection-content.pdf");
    std::fs::write(&path, selection_fixture_bytes()).expect("write the selection fixture");

    let mut app = PdfxiApp::new();
    let outcome = app.open_document(&path);
    assert!(matches!(outcome, OpenOutcome::Opened { .. }), "{outcome:?}");
    assert_eq!(app.text_pages.len(), 1, "the page text extracts eagerly");
    // Fit the whole page in the harness canvas so the drag can reach the first
    // and last line; the selection path is the same at any zoom.
    app.state
        .set_zoom(Zoom::custom(0.75))
        .expect("the tab accepts a zoom");

    let mut harness = shell_harness(app);
    harness.run_steps(2);
    let (canvas, ..) = shell_canvas(&harness);
    let page = shell_page_rect(&harness);
    let visible = page.intersect(canvas);
    assert!(
        visible.width() > 40.0 && visible.height() > 40.0,
        "the fixture page must be visible: {visible:?}"
    );
    let from = visible.min + egui::vec2(12.0, 12.0);
    let to = visible.max - egui::vec2(12.0, 12.0);
    drag_primary(&mut harness, from, to);
    harness.run_steps(2);

    let app = harness.state();
    let selected = app.selected_text();
    assert!(
        selected.contains("B1SELECTIONPROBE"),
        "the drag must include the marker: {selected:?}"
    );
    let lines: Vec<&str> = selected.lines().collect();
    assert_eq!(
        lines.len(),
        12,
        "the drag must copy the marker and all eleven numbered lines: {selected:?}"
    );
    assert_eq!(lines[0], "B1SELECTIONPROBE alpha", "{selected:?}");
    let last = lines.last().copied().unwrap_or_default();
    assert_eq!(
        last, "selection line 12",
        "the last line must be complete, not one glyph short: {selected:?}"
    );
    let marker = selected.find("B1SELECTIONPROBE").expect("marker present");
    let tail = selected
        .rfind("selection line 1")
        .expect("a numbered line is present");
    assert!(
        marker < tail,
        "the selection must be in document order: {selected:?}"
    );
    assert!(
        app.status().starts_with("Selected ") && app.status().ends_with(" characters"),
        "the release must report the selection for UI Automation: {:?}",
        app.status()
    );
    assert!(
        app.status().contains(&selected.chars().count().to_string()),
        "the reported count must match the copied text: {:?} vs {}",
        app.status(),
        selected.chars().count()
    );
    let _ = std::fs::remove_file(&path);
}

/// BUG-225: a finished selection must not follow a later press on a card. The
/// Redact card lies over the page; pressing its button used to stretch the
/// selection to the text behind it, so other lines were marked than the ones
/// the reader had chosen. The marked words must really be gone from the copy.
#[test]
fn pressing_redact_removes_the_selected_line_and_no_other() {
    let dir = crate::test_scratch::folder("bug225-redact");
    let path = dir.join("selection-content.pdf");
    std::fs::write(&path, selection_fixture_bytes()).expect("write the selection fixture");

    let mut app = PdfxiApp::new();
    let outcome = app.open_document(&path);
    assert!(matches!(outcome, OpenOutcome::Opened { .. }), "{outcome:?}");
    // A wide page, so that the card lies over it.
    app.state
        .set_zoom(Zoom::custom(1.5))
        .expect("the tab accepts a zoom");
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        .build_state(
            |ctx, app: &mut PdfxiApp| {
                app.shell_ui(ctx);
                app.redact_card_ui(ctx);
            },
            app,
        );
    harness.run_steps(2);

    let (_, origin, layout, pad_x) = shell_canvas(&harness);
    // The reader may split a line into several spans; take the whole line.
    let spans = harness.state().text_pages[0].spans().to_vec();
    let last = spans
        .iter()
        .find(|span| span.text.contains("03"))
        .expect("the third line")
        .clone();
    let middle = last.y + last.height * 0.5;
    let left = spans
        .iter()
        .filter(|span| span.y < middle && middle < span.y + span.height)
        .map(|span| span.x)
        .fold(last.x, f32::min);
    let state = harness.state();
    let on_screen = |x: f32| {
        let mapped = layout
            .page_rect_to_canvas(0, crate::CanvasRect::new(x, last.y, 1.0, last.height))
            .expect("the line is on the page");
        egui::pos2(
            origin.x + mapped.x - state.scroll_x + pad_x,
            origin.y + mapped.y + mapped.height * 0.5 - state.scroll_y,
        )
    };
    let (from, to) = (on_screen(left + 0.5), on_screen(last.x + last.width - 1.0));
    drag_primary(&mut harness, from, to);
    harness.run_steps(2);
    let selected = harness.state().selected_text();
    assert_eq!(selected.trim(), "selection line 03");

    harness.state_mut().redact.open = true;
    harness.run_steps(3);
    // A press on the card that is dragged onto the page moves nothing either.
    let on_card = harness.get_by_label("Redact selection").rect().center();
    let (canvas, ..) = shell_canvas(&harness);
    let on_page = canvas.max - egui::vec2(40.0, 40.0);
    assert!(shell_page_rect(&harness).contains(on_page));
    drag_primary(&mut harness, on_card, on_page);
    harness.run_steps(2);
    assert_eq!(harness.state().selected_text(), selected);
    let button = harness
        .get_by_label("Redact current selection")
        .rect()
        .center();
    assert!(
        shell_page_rect(&harness).contains(button),
        "the button must lie over the page: {button:?} in {:?}",
        shell_page_rect(&harness)
    );
    click_at(&mut harness, button);
    harness.run_steps(2);

    let app = harness.state();
    assert_eq!(app.redact.error, None);
    let copy = dir.join("selection-content-redacted.pdf");
    let copy = pdfxi_core::Document::from_bytes(std::fs::read(&copy).expect("the copy exists"))
        .expect("the copy parses")
        .page_text(0)
        .expect("the copy has text");
    assert!(!copy.contains("selection line 03"), "{copy:?}");
    for kept in [
        "B1SELECTIONPROBE alpha",
        "selection line 02",
        "selection line 04",
        "selection line 12",
    ] {
        assert!(copy.contains(kept), "{kept} was lost: {copy:?}");
    }
}

/// Press and release in one frame, as a slow window receives a quick click.
fn quick_click_at(harness: &mut Harness<'_, PdfxiApp>, pos: egui::Pos2) {
    harness.event(egui::Event::PointerMoved(pos));
    harness.step();
    for pressed in [true, false] {
        // `Harness::event` would give each event a frame of its own.
        harness.input_mut().events.push(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
    }
    harness.step();
}

/// BUG-227: in a slow frame a click in the Replace text box cleared the page
/// selection, and Apply text answered "Select a text object first".
#[test]
fn edit_text_is_applied_when_clicks_fit_in_one_frame() {
    let dir = crate::test_scratch::folder("bug227-edit");
    let path = dir.join("one-line.pdf");
    std::fs::write(&path, selection_fixture_bytes()).expect("write the fixture");
    let mut app = PdfxiApp::new();
    let outcome = app.open_document(&path);
    assert!(matches!(outcome, OpenOutcome::Opened { .. }), "{outcome:?}");
    app.state
        .set_zoom(Zoom::custom(1.5))
        .expect("the tab accepts a zoom");
    app.edit.active = true;
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        .build_state(
            |ctx, app: &mut PdfxiApp| {
                app.shell_ui(ctx);
                app.edit_tool_ui(ctx);
            },
            app,
        );
    harness.run_steps(2);
    let app = harness.state_mut();
    let span = app.text_pages[0].spans()[0].clone();
    let point = app
        .page_local_to_pdf(0, span.x + 1.0, span.y + span.height * 0.5)
        .expect("the text is on the page");
    assert!(app.begin_text_edit_at(0, point.x, point.y));
    harness.run_steps(3);

    let label = harness.get_by_label("Replace text").rect();
    let in_box = egui::pos2(label.left() + 40.0, label.bottom() + 24.0);
    assert!(shell_page_rect(&harness).contains(in_box), "over the page");
    quick_click_at(&mut harness, in_box);
    assert!(
        harness.state().edit.selection.is_some(),
        "a click on the card keeps the page selection"
    );
    let ctrl = egui::Modifiers {
        ctrl: true,
        command: true,
        ..egui::Modifiers::NONE
    };
    harness.event(egui::Event::Key {
        key: egui::Key::A,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: ctrl,
    });
    harness.step();
    harness.event(egui::Event::Text("Changed words".to_owned()));
    harness.run_steps(3);
    let apply = harness.get_by_label("Apply text").rect().center();
    quick_click_at(&mut harness, apply);
    harness.run_steps(2);

    let app = harness.state();
    assert_eq!(app.edit.error, None);
    assert_eq!(app.status(), "Edit PDF: text replaced");
}

/// BUG-227: a quick click on an object selects it. The release is in the same
/// frame, so no drag may stay open and follow the bare pointer.
#[test]
fn a_quick_click_on_an_object_leaves_no_drag_open() {
    let mut app = app_with_zoomed_page();
    app.edit.active = true;
    let mut harness = canvas_overlay_harness(app);
    harness.run_steps(2);
    let page = canvas_page_rect(&harness, 0);
    let visible = page.intersect(egui::Rect::from_min_size(
        egui::Pos2::ZERO,
        OVERLAY_CANVAS_SIZE,
    ));
    let mut hit = false;
    for row in 0..40 {
        for column in 0..10 {
            let at = visible.lerp_inside(egui::vec2(
                (column as f32 + 0.5) / 10.0,
                (row as f32 + 0.5) / 40.0,
            ));
            quick_click_at(&mut harness, at);
            assert!(harness.state().edit.drag.is_none(), "drag open at {at:?}");
            hit |= harness.state().edit.selection.is_some();
        }
    }
    assert!(hit, "at least one click must select an object");
}

/// BUG-227: the comment selection has the same rule as the edit selection.
#[test]
fn a_quick_click_on_a_window_keeps_the_selected_comment() {
    let mut app = app_with_zoomed_page();
    app.dispatch(
        AppCommand::AddNote {
            page: 0,
            x: 100.0,
            y: 500.0,
            contents: "Quick click".to_owned(),
        },
        None,
    );
    let entry = app.annotations()[0].clone();
    assert!(app.begin_comment_drag_object(0, entry.object, 112.0, 512.0));
    assert!(!app.finish_comment_drag(112.0, 512.0), "a click selects");
    app.help_open = true;
    let mut harness = canvas_overlay_harness(app);
    harness.run_steps(2);
    let page = canvas_page_rect(&harness, 0);
    let in_help = overlay_point(&harness, page, true).expect("Help covers the page");
    quick_click_at(&mut harness, in_help);
    assert!(harness.state().selected_annotation().is_some());
}

/// BUG-226: when the window is slow, a shortcut is pressed and released before
/// the frame is drawn. The frame then sees no key held down; the press itself
/// still says Ctrl. Ctrl+F must open Find, and must not count as a plain F,
/// which picks the form tool.
#[test]
fn a_shortcut_released_before_the_frame_still_works() {
    let mut app = PdfxiApp::new();
    app.open_document(&fixture("../../fixtures/minimal.pdf"));
    let tool = app.state().active_tool();
    let ctx = egui::Context::default();
    let send = |app: &mut PdfxiApp, key: egui::Key, held: egui::Modifiers| {
        let event = |pressed| egui::Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: held,
        };
        let input = egui::RawInput {
            events: vec![event(true), event(false)],
            modifiers: egui::Modifiers::NONE,
            ..egui::RawInput::default()
        };
        let _ = ctx.run(input, |ctx| app.handle_keyboard(ctx));
    };
    let ctrl = egui::Modifiers {
        ctrl: true,
        command: true,
        ..egui::Modifiers::NONE
    };

    assert!(!app.find_open);
    send(&mut app, egui::Key::F, ctrl);
    assert!(app.find_open, "Ctrl+F opens Find");
    assert_eq!(app.state().active_tool(), tool, "it is not a plain F");

    let rotation = |app: &PdfxiApp| app.state().active_tab().map(|tab| tab.zoom().to_string());
    let before = rotation(&app);
    send(&mut app, egui::Key::Equals, ctrl);
    assert_ne!(rotation(&app), before, "Ctrl+= zooms in");

    send(&mut app, egui::Key::H, egui::Modifiers::NONE);
    assert_eq!(app.state().active_tool(), Toolset::Hand);
}

/// T-0453 item 1: a text-selection drag that ends over a shell bar still
/// finalizes. The press began on the page; requiring the release frame to own
/// the pointer as well left the head and the status unset, so UI Automation
/// could not read a selection count even though the drag had selected text.
#[test]
fn releasing_a_text_selection_outside_the_canvas_still_reports_it() {
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/tmp/t0453-selection-release");
    std::fs::create_dir_all(&dir).expect("create the selection fixture directory");
    let path = dir.join("selection-content.pdf");
    std::fs::write(&path, selection_fixture_bytes()).expect("write the selection fixture");

    let mut app = PdfxiApp::new();
    let outcome = app.open_document(&path);
    assert!(matches!(outcome, OpenOutcome::Opened { .. }), "{outcome:?}");
    app.state
        .set_zoom(Zoom::custom(0.75))
        .expect("the tab accepts a zoom");

    let mut harness = shell_harness(app);
    harness.run_steps(2);
    let (canvas, ..) = shell_canvas(&harness);
    let page = shell_page_rect(&harness);
    let visible = page.intersect(canvas);
    assert!(
        visible.width() > 40.0 && visible.height() > 40.0,
        "the fixture page must be visible: {visible:?}"
    );
    let from = visible.min + egui::vec2(12.0, 12.0);
    // Release below the canvas gate's rectangle, over the status/bottom bars.
    let to = egui::pos2(canvas.center().x, canvas.bottom() + 8.0);
    assert!(
        !canvas.contains(to),
        "the release point must be outside the gated canvas: {to:?} in {canvas:?}"
    );
    drag_primary(&mut harness, from, to);
    harness.run_steps(2);

    let app = harness.state();
    let selected = app.selected_text();
    assert!(
        selected.contains("B1SELECTIONPROBE"),
        "the drag must keep the page selection: {selected:?}"
    );
    assert!(
        app.status().starts_with("Selected ") && app.status().ends_with(" characters"),
        "a release outside the canvas must still report the selection: {:?}",
        app.status()
    );
    assert!(
        app.status().contains(&selected.chars().count().to_string()),
        "the reported count must match the selection: {:?} vs {}",
        app.status(),
        selected.chars().count()
    );
    let _ = std::fs::remove_file(&path);
}

/// T-0454 item 1: an Edit PDF drag that begins on the page must finish even
/// when the button is released over a shell bar. Before, the release frame was
/// dropped because the canvas no longer owned the pointer, so the drag stayed
/// active and the move was lost.
#[test]
fn an_edit_drag_released_over_the_command_bar_still_moves_the_object() {
    use pdfxi_edit::ObjectKind;
    use pdfxi_edit::content_edit::list_objects;

    let mut app = PdfxiApp::new();
    let outcome = app.open_document(&fixture("../../fixtures/text-hello.pdf"));
    assert!(
        matches!(outcome, OpenOutcome::Opened { .. }),
        "the text fixture must open: {outcome:?}"
    );
    app.state
        .set_zoom(Zoom::custom(1.0))
        .expect("the tab accepts a zoom");
    app.edit.active = true;
    let id = app.state.active_tab_id().expect("one active tab");
    let document = app
        .sessions
        .get(&id)
        .expect("an open session")
        .document()
        .clone();
    let objects = list_objects(&document, 0).expect("list the page objects");
    let object = objects
        .iter()
        .find(|object| object.kind == ObjectKind::TextBlock)
        .expect("the fixture has a text block");
    let center = pdfxi_edit::Point::new(
        (object.rect.x0() + object.rect.x1()) * 0.5,
        (object.rect.y0() + object.rect.y1()) * 0.5,
    );

    let mut harness = shell_harness(app);
    harness.run_steps(1);
    let (canvas, origin, layout, pad_x) = shell_canvas(&harness);
    let (local_x, local_y) = harness
        .state()
        .page_pdf_to_local(0, center)
        .expect("the object centre maps to the page");
    let mapped = layout
        .page_rect_to_canvas(0, CanvasRect::new(local_x, local_y, 0.0, 0.0))
        .expect("the page is laid out");
    // Park the object at the middle of the pane so the drag starts on bare page.
    // The vertical scroll can clamp when the page fits the viewport, so read the
    // real screen position back below instead of assuming the target holds.
    let target = canvas.center();
    harness.state_mut().scroll_x = origin.x + mapped.x + pad_x - target.x;
    harness.state_mut().scroll_y = origin.y + mapped.y - target.y;
    harness.run_steps(1);

    let (canvas, origin, layout, pad_x) = shell_canvas(&harness);
    let (local_x, local_y) = harness
        .state()
        .page_pdf_to_local(0, center)
        .expect("the object centre maps to the page");
    let mapped = layout
        .page_rect_to_canvas(0, CanvasRect::new(local_x, local_y, 0.0, 0.0))
        .expect("the page is laid out");
    let start = egui::pos2(
        origin.x + mapped.x + pad_x - harness.state().scroll_x,
        origin.y + mapped.y - harness.state().scroll_y,
    );
    assert!(
        canvas.contains(start),
        "the object centre {start:?} must be inside the visible canvas {canvas:?}"
    );
    let bar = harness
        .get_by_role_and_label(egui::accesskit::Role::Button, "Find")
        .rect()
        .center();
    assert!(
        !canvas.contains(bar),
        "the command bar must lie outside the visible canvas"
    );

    harness.event(egui::Event::PointerMoved(start));
    harness.step();
    harness.event(egui::Event::PointerButton {
        pos: start,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    });
    harness.step();
    let pressed = harness
        .state()
        .edit
        .selection
        .clone()
        .expect("the press selects the text block");
    assert!(
        harness.state().edit.drag.is_some(),
        "the press anchors a move drag"
    );

    // Move on the page, then keep the button down and leave the canvas for the
    // command bar before releasing there.
    harness.event(egui::Event::PointerMoved(start + egui::vec2(48.0, 40.0)));
    harness.step();
    harness.event(egui::Event::PointerMoved(bar));
    harness.step();
    harness.event(egui::Event::PointerButton {
        pos: bar,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    });
    harness.step();
    harness.run_steps(2);

    let app = harness.state();
    assert!(
        app.edit.drag.is_none(),
        "the release over the command bar must end the drag"
    );
    let after = app
        .edit
        .selection
        .as_ref()
        .expect("the object stays selected")
        .rect;
    assert!(
        (after[0] - pressed.rect[0]).abs() > 1.0 || (after[1] - pressed.rect[1]).abs() > 1.0,
        "the object must move once: before {:?} after {after:?}",
        pressed.rect
    );
    assert_eq!(
        app.status(),
        "Edit PDF: moved the object",
        "one move is committed on the release"
    );
}

/// T-0454 item 7: the gate used the frame's inner content rect, so the 18-point
/// paint margin showed the page and the preview but ignored clicks. A click six
/// points inside the pane edge must still open the note draft.
#[test]
fn a_click_six_points_inside_the_pane_edge_places_a_note() {
    let mut app = app_under_shell_bars();
    app.dispatch(AppCommand::Comment, None);
    assert!(app.note_tool_active(), "the note tool is armed");

    let mut harness = shell_harness(app);
    harness.run_steps(2);
    park_page_under_bars(&mut harness);

    let pane = harness.ctx.available_rect();
    let point = egui::pos2(pane.left() + 6.0, pane.center().y);
    assert!(
        !pane.shrink(OVERLAY_CANVAS_INSET).contains(point),
        "the click must land in the paint margin, not the old inner rect: {point:?} in {pane:?}"
    );
    // The scrolled page really does lie under the click, so a passing test is
    // not passing for the wrong reason.
    let _ = shell_pdf_point(&harness, point);

    click_at(&mut harness, point);
    harness.run_steps(2);

    let app = harness.state();
    assert!(
        app.note_draft_open(),
        "a click six points inside the pane edge must open the note draft"
    );
    assert!(
        !app.note_tool_active(),
        "the draft takes the note tool out of placement mode"
    );
}

/// T-0454 item 9: `Request signature` clicked while the Sign card is already
/// open only rewrote the status line. It must repeat the one-shot scroll and
/// focus so `Recipient email` is the focused field.
#[test]
fn request_signature_focuses_the_recipient_when_the_card_is_already_open() {
    const WIDTH: f32 = 1067.0;
    const HEIGHT: f32 = 667.0;
    let mut app = PdfxiApp::new();
    app.open_document(&fixture("../../fixtures/minimal.pdf"));
    app.open_sign_dialog();
    assert!(app.sign_dialog_open(), "the Sign card opens");
    assert!(
        !app.signing.focus_request,
        "opening the card is not a request"
    );

    let mut harness = styled_card_harness(egui::vec2(WIDTH, HEIGHT), app, |app, ctx| {
        app.signing_dialog_ui(ctx)
    });
    harness.run();

    harness
        .state_mut()
        .dispatch(AppCommand::RequestSignature, None);
    assert!(
        harness.state().signing.focus_request,
        "the open-card branch must request the scroll and focus"
    );

    harness.run();
    assert!(
        !harness.state().signing.focus_request,
        "the one-shot focus request is cleared after the frame"
    );
    let clip = harness
        .state()
        .signing
        .scroll_clip_rect
        .expect("the drawn card records its scroll viewport");
    let label = harness
        .get_by_role_and_label(egui::accesskit::Role::Label, "Recipient email")
        .rect();
    assert!(
        clip.contains_rect(label),
        "the Recipient email label {label:?} must be scrolled into the body clip {clip:?}"
    );
    let focused = harness
        .query_all_by_role(egui::accesskit::Role::TextInput)
        .find(|node| node.is_focused())
        .expect("a text field is focused after the request");
    assert!(
        clip.contains_rect(focused.rect()),
        "the focused field {:?} must be inside the body clip {clip:?}",
        focused.rect()
    );
    assert!(
        focused.rect().top() >= label.bottom() - 1.0,
        "the focused field {:?} must be the recipient editor below {label:?}",
        focused.rect()
    );
    assert!(
        harness.state().signing.request_recipient.is_empty(),
        "the focused field is the empty recipient editor"
    );
}

/// Ctrl+F must focus the query field so typed characters reach the search.
/// Without focus the smoke's keyboard find path silently searched nothing and
/// a broken harness summary hid the miss (T-0453).
#[test]
fn opening_find_focuses_the_query_field() {
    let mut harness = shell_harness(PdfxiApp::new());
    harness.run_steps(1);
    harness.state_mut().open_find();
    harness.run_steps(2);
    assert!(harness.state().is_find_open(), "Ctrl+F opens the find bar");
    assert!(
        harness.ctx.wants_keyboard_input(),
        "the find query field must take keyboard focus when the bar opens"
    );
}

/// A click on the toolbar's Find button must leave the query field focused too,
/// with the Tools panel open as it is by default. That panel looked the focused
/// field up again in the frame of the click, which made egui drop the focus, and
/// the typed text was lost (BUG-224).
#[test]
fn clicking_the_find_button_focuses_the_query_field() {
    let mut app = PdfxiApp::new();
    app.tools_open = true;
    let mut harness = shell_harness_with_keys(app);
    harness.run_steps(2);
    let button = harness
        .query_all_by_label("Find")
        .next()
        .expect("the toolbar shows Find")
        .rect()
        .center();
    harness.hover_at(button);
    harness.run_steps(1);
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton {
            pos: button,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
    }
    harness.run_steps(3);
    assert!(harness.state().is_find_open(), "the button opens the bar");
    harness.event(egui::Event::Text("line".to_owned()));
    harness.run_steps(2);
    assert_eq!(harness.state().find_query, "line");
}

/// The full product shell with the real keyboard handler in front of it.
///
/// `shell_ui` alone never sees a key: [`PdfxiApp::update`] runs
/// `handle_keyboard` before drawing, so a key-driven test must do the same.
fn shell_harness_with_keys(app: PdfxiApp) -> Harness<'static, PdfxiApp> {
    Harness::builder()
        .with_size(egui::vec2(1600.0, 1000.0))
        .build_state(
            |ctx, app| {
                app.handle_keyboard(ctx);
                app.shell_ui(ctx);
            },
            app,
        )
}

/// Type `text` into whichever text field currently owns the keyboard.
///
/// This is the real key path: the characters go to the focused widget, so a
/// field that never took focus receives nothing.
fn type_into_focused_field(harness: &mut Harness<'_, PdfxiApp>, text: &str) {
    harness
        .query_all_by_role(egui::accesskit::Role::TextInput)
        .find(|node| node.is_focused())
        .unwrap_or_else(|| panic!("no text field owns the keyboard"))
        .type_text(text);
}

/// BUG-043: closing Find must drop the canvas highlights and the result list,
/// the results belong to the document that produced them, Ctrl+F selects the
/// old query so typing replaces it, and reopening Find shows the old query's
/// results for the active file again.
#[test]
fn find_results_are_closed_with_the_bar_and_follow_the_document() {
    let excel = fixture("../../fixtures/realworld/microsoft-excel-2019-sample.pdf");
    let copy = std::env::temp_dir().join(format!("pdfxi-t0462-find-{}.pdf", std::process::id()));
    std::fs::copy(&excel, &copy).expect("copy the find fixture");
    let mut app = PdfxiApp::new();
    assert!(matches!(
        app.open_document(&excel),
        OpenOutcome::Opened { .. }
    ));
    let page_count = app
        .state()
        .active_tab()
        .map(crate::DocumentTab::page_count)
        .unwrap_or(0);
    let mut harness = shell_harness_with_keys(app);
    harness.run_steps(2);
    harness.key_press_modifiers(egui::Modifiers::CTRL, egui::Key::F);
    harness.run_steps(2);
    assert!(harness.state().is_find_open(), "Ctrl+F opens the bar");
    type_into_focused_field(&mut harness, "lighthouse");
    harness.run_steps(2);
    assert!(
        !harness.state().find_state().matches().is_empty(),
        "the typed query finds the fixture's word"
    );

    // Escape closes the bar and removes every highlight.
    harness.key_press(egui::Key::Escape);
    harness.run_steps(2);
    assert!(!harness.state().is_find_open(), "Escape closes the bar");
    assert!(
        harness.state().find_state().matches().is_empty(),
        "closing Find must drop the highlights and the result list"
    );
    assert_eq!(
        harness.state().find_query,
        "lighthouse",
        "the typed query stays for the next open"
    );

    // Another document must not inherit the previous file's matches, even when
    // it contains the same word.
    harness.state_mut().open_document(&copy);
    harness.run_steps(2);
    assert!(
        harness.state().find_state().matches().is_empty(),
        "no highlights from another document"
    );
    assert!(
        harness
            .state()
            .state()
            .active_tab()
            .is_some_and(|tab| tab.page_count() == page_count),
        "precondition: the copy opened as the active document"
    );

    // Reopening Find shows the old query's results for the active file, with
    // the text selected so typing replaces it instead of appending.
    harness.key_press_modifiers(egui::Modifiers::CTRL, egui::Key::F);
    harness.run_steps(2);
    assert!(harness.state().is_find_open(), "Ctrl+F reopens the bar");
    assert!(
        !harness.state().find_state().matches().is_empty(),
        "the old query runs on the active file's pages again"
    );
    assert!(
        harness
            .state()
            .find_state()
            .matches()
            .iter()
            .all(|hit| hit.page() < page_count),
        "every result belongs to the active document"
    );
    type_into_focused_field(&mut harness, "m");
    harness.run_steps(2);
    assert_eq!(
        harness.state().find_query,
        "m",
        "Ctrl+F selects the old query, so typing replaces it"
    );
    assert!(
        !harness.state().find_state().matches().is_empty(),
        "the replacement query searches the active file"
    );

    // The Close button behaves exactly like Escape.
    harness
        .get_by_role_and_label(egui::accesskit::Role::Button, "Close find")
        .click();
    harness.run_steps(2);
    assert!(
        !harness.state().is_find_open(),
        "the Close button closes the bar like Escape"
    );
    assert!(
        harness.state().find_state().matches().is_empty(),
        "the Close button drops the highlights like Escape"
    );

    // A tab switch with the bar closed leaves no highlight either.
    let other_tab = harness
        .state()
        .tab_strip_snapshot()
        .iter()
        .map(|entry| entry.0)
        .find(|id| harness.state().state().active_tab_id() != Some(*id))
        .expect("two tabs are open");
    harness.state_mut().activate_tab(other_tab);
    harness.run_steps(2);
    assert!(
        harness.state().find_state().matches().is_empty(),
        "switching tabs with Find closed leaves no highlights"
    );
    let _ = std::fs::remove_file(&copy);
}

/// BUG-045: the Add comment box must take the keyboard on the frame the card
/// opens, once. Typing goes into the box without a click, and a later focus
/// change is not stolen back.
#[test]
fn the_add_comment_box_takes_the_keyboard_once() {
    let mut app = PdfxiApp::new();
    app.begin_note_draft_at(0, 72.0, 500.0);
    let mut harness = Harness::builder()
        .with_size(egui::vec2(900.0, 600.0))
        .build_state(|ctx, app| app.note_draft_ui(ctx), app);
    harness.run_steps(2);

    let field = harness.get_by_role_and_label(egui::accesskit::Role::TextInput, "Comment text");
    assert!(
        field.is_focused(),
        "the Add comment box must take the keyboard on the frame it opens"
    );
    harness
        .get_by_role_and_label(egui::accesskit::Role::TextInput, "Comment text")
        .type_text("typed without a click");
    harness.run_steps(1);
    assert_eq!(
        harness.state().note_draft_text(),
        Some("typed without a click"),
        "the typed text lands in the open draft"
    );

    // The request is one-shot: the opening frame consumes it, so no later frame
    // calls `request_focus` again and cannot steal the keyboard from whatever
    // the user focuses next.
    assert!(
        !harness.state().comments.note_draft_focus,
        "the focus request must be consumed by the opening frame"
    );
    assert!(
        harness.ctx.wants_keyboard_input(),
        "the box keeps the keyboard on later frames"
    );
    harness.run_steps(2);
    harness
        .get_by_role_and_label(egui::accesskit::Role::TextInput, "Comment text")
        .type_text("!");
    harness.run_steps(1);
    assert_eq!(
        harness.state().note_draft_text(),
        Some("typed without a click!"),
        "later frames still deliver keys to the same box"
    );
}

// ---------------------------------------------------------------------------
// T-0462 review: re-activating the tab that is already active must not reset
// the shell's document state (BUG-039 regression).
// ---------------------------------------------------------------------------

/// The text fixture the same-tab tests search.
fn text_fixture() -> PathBuf {
    fixture("../../fixtures/realworld/microsoft-excel-2019-sample.pdf")
}

/// A viewer with the text document open and its real page text extracted.
fn app_with_text_document() -> PdfxiApp {
    let mut app = PdfxiApp::new();
    assert!(matches!(
        app.open_document(&text_fixture()),
        OpenOutcome::Opened { .. }
    ));
    assert!(
        !app.text_pages.is_empty(),
        "precondition: the fixture's text is extracted"
    );
    app
}

/// Open Find with `query` and return the number of matches.
///
/// The matches are computed from `text_pages`, so a non-zero count proves the
/// active document's text is still loaded after the gesture under test.
fn find_matches(app: &mut PdfxiApp, query: &str) -> usize {
    app.open_find();
    app.set_find_query(query);
    app.find_state().match_count()
}

/// A non-empty text selection over page 0 of the active document.
fn select_first_characters(app: &mut PdfxiApp) {
    use crate::selection::TextAnchor;
    app.selection
        .drag(TextAnchor::new(0, 0), TextAnchor::new(0, 12));
}

/// BUG-039 regression: clicking the tab that is already active used to reset
/// the whole document-scoped shell state while the renderer early-returned, so
/// the text, Find results, selection, comment window, note draft, reply text,
/// edit draft and armed signature were all lost.
#[test]
fn clicking_the_active_tab_keeps_text_find_selection_and_comment_state() {
    let mut app = app_with_text_document();
    app.open_place_signature_dialog();
    assert!(app.signature_placement_armed(), "precondition: armed card");
    app.dispatch(
        AppCommand::AddNote {
            page: 0,
            x: 100.0,
            y: 500.0,
            contents: "Keep this thread".to_owned(),
        },
        None,
    );
    let entry = app.annotations()[0].clone();
    app.open_annotation_popup(
        entry.page,
        &super::shell::comments::annotation_handle(entry.page, entry.object),
    );
    app.comments.reply_text = "half-typed reply".to_owned();
    app.comments.editing = true;
    app.comments.edit_text = "half-typed edit".to_owned();
    app.begin_note_draft_at(0, 60.0, 60.0);
    app.set_note_draft_text("draft for this file".to_owned());
    select_first_characters(&mut app);
    assert!(!app.selected_text().is_empty(), "precondition: selection");
    assert!(
        find_matches(&mut app, "lighthouse") > 0,
        "precondition: find"
    );
    app.close_find();
    let title = app.tab_strip_snapshot()[0].1.clone();

    let mut harness = shell_harness(app);
    harness.run_steps(2);
    harness
        .get_by_role_and_label(egui::accesskit::Role::Button, &title)
        .click();
    harness.run_steps(2);

    let app = harness.state();
    assert!(
        !app.selected_text().is_empty(),
        "the text selection must survive re-activating the active tab"
    );
    assert!(
        find_matches(harness.state_mut(), "lighthouse") > 0,
        "Find must still match the document's text"
    );
    let app = harness.state();
    assert!(app.comments.popup_open, "the comment window stays open");
    assert!(app.note_draft_open(), "the note draft must not be dropped");
    assert_eq!(app.comments.reply_text, "half-typed reply");
    assert!(app.comments.editing && app.comments.edit_text == "half-typed edit");
    assert!(
        app.signature_placement_armed(),
        "the armed signature card still targets this document"
    );
}

/// BUG-039 regression: opening a path that is already the active tab takes the
/// Focused path, which must not reset the shell's document state either.
#[test]
fn reopening_the_active_document_keeps_text_and_find() {
    let mut app = app_with_text_document();
    select_first_characters(&mut app);
    assert!(!app.selected_text().is_empty(), "precondition: selection");
    let expected = find_matches(&mut app, "lighthouse");
    assert!(expected > 0, "precondition: find");
    app.close_find();

    assert!(matches!(
        app.open_document(&text_fixture()),
        OpenOutcome::Focused { .. }
    ));

    assert!(!app.selected_text().is_empty(), "the selection survives");
    assert_eq!(
        find_matches(&mut app, "lighthouse"),
        expected,
        "the text is still loaded after re-focusing the active tab"
    );
}

/// BUG-039 regression: Activate next tab (Ctrl+Tab) with a single tab
/// re-activates the same tab. egui's own Tab focus traversal consumes a bare
/// Tab before the shell sees it, so this drives the exact command the Ctrl+Tab
/// shortcut builds (`AppCommand::ActivateNextTab`).
#[test]
fn ctrl_tab_with_one_tab_keeps_text_and_find() {
    let mut app = app_with_text_document();
    let expected = find_matches(&mut app, "lighthouse");
    assert!(expected > 0, "precondition: find");
    app.close_find();
    select_first_characters(&mut app);
    assert!(!app.selected_text().is_empty(), "precondition: selection");

    assert!(
        app.activate_next_tab(),
        "the command reports success with one tab"
    );
    let mut harness = shell_harness(app);
    harness.run_steps(2);

    assert_eq!(
        harness.state().state().tab_count(),
        1,
        "precondition: one tab"
    );
    assert_eq!(
        find_matches(harness.state_mut(), "lighthouse"),
        expected,
        "Ctrl+Tab on one tab keeps the document's text"
    );
    assert!(
        !harness.state().selected_text().is_empty(),
        "Ctrl+Tab on one tab keeps the text selection"
    );
}

/// BUG-039 regression: A to B to A must find on A again.
#[test]
fn switching_a_to_b_to_a_finds_on_a() {
    let other = fixture("../../fixtures/text.pdf");
    let mut app = app_with_text_document();
    assert!(
        find_matches(&mut app, "lighthouse") > 0,
        "precondition: find"
    );
    app.close_find();
    let a = app.state().active_tab_id().expect("A is active");
    assert!(matches!(
        app.open_document(&other),
        OpenOutcome::Opened { .. }
    ));
    let b = app.state().active_tab_id().expect("B is active");
    assert_ne!(a, b);
    app.activate_tab(a);
    assert_eq!(app.state().active_tab_id(), Some(a));
    assert!(
        find_matches(&mut app, "lighthouse") > 0,
        "the text comes back with tab A"
    );
    app.close_find();
    app.activate_tab(b);
    app.activate_tab(a);
    assert!(
        find_matches(&mut app, "lighthouse") > 0,
        "A to B to A still finds on A"
    );
}

/// BUG-039 regression: closing a background tab must keep the active document's
/// text and Find results.
#[test]
fn closing_a_background_tab_keeps_find_on_the_active_document() {
    let other = fixture("../../fixtures/text.pdf");
    let mut app = app_with_text_document();
    let a = app.state().active_tab_id().expect("A is active");
    assert!(matches!(
        app.open_document(&other),
        OpenOutcome::Opened { .. }
    ));
    let b = app.state().active_tab_id().expect("B is active");
    app.activate_tab(a);
    assert!(
        find_matches(&mut app, "lighthouse") > 0,
        "precondition: find"
    );
    app.close_find();

    assert!(app.close_tab_by_id(b), "the background tab closes");
    assert_eq!(app.state().active_tab_id(), Some(a));
    assert!(
        find_matches(&mut app, "lighthouse") > 0,
        "closing a background tab keeps the active document's text"
    );
}

/// BUG-039 regression: Close others keeps the active tab's text and Find.
#[test]
fn close_others_keeps_find_on_the_kept_tab() {
    let other = fixture("../../fixtures/text.pdf");
    let mut app = app_with_text_document();
    let a = app.state().active_tab_id().expect("A is active");
    assert!(matches!(
        app.open_document(&other),
        OpenOutcome::Opened { .. }
    ));
    app.activate_tab(a);
    assert!(
        find_matches(&mut app, "lighthouse") > 0,
        "precondition: find"
    );
    app.close_find();

    let outcome = app.close_other_tabs();
    assert_eq!(outcome.closed.len(), 1);
    assert_eq!(app.state().active_tab_id(), Some(a));
    assert!(
        find_matches(&mut app, "lighthouse") > 0,
        "the kept tab keeps its text after Close others"
    );
}

/// BUG-039 regression: force-closing the active tab (the discard path) leaves
/// the next document with its text and Find results.
#[test]
fn force_closing_the_active_tab_keeps_the_next_documents_text() {
    let other = fixture("../../fixtures/text.pdf");
    let mut app = app_with_text_document();
    let a = app.state().active_tab_id().expect("A is active");
    assert!(matches!(
        app.open_document(&other),
        OpenOutcome::Opened { .. }
    ));
    let b = app.state().active_tab_id().expect("B is active");
    assert_ne!(a, b);

    assert!(app.force_close_tab(b), "the active tab force-closes");
    assert_eq!(app.state().active_tab_id(), Some(a));
    assert!(
        find_matches(&mut app, "lighthouse") > 0,
        "the next document's text is re-extracted after a force close"
    );
}

/// BUG-039 regression: tabs without a path (Home/design previews) have no text,
/// and visiting them must not leave a real document without text afterwards.
#[test]
fn tabs_without_a_path_do_not_strip_a_real_documents_text() {
    let mut app = app_with_text_document();
    let text_tab = app.state().active_tab_id().expect("the text tab is active");
    let first = app.state.open_tab("untitled-one");
    app.finish_new_tab(first);
    let second = app.state.open_tab("untitled-two");
    app.finish_new_tab(second);

    app.activate_tab(first);
    app.activate_tab(second);
    app.activate_tab(text_tab);

    assert!(
        find_matches(&mut app, "lighthouse") > 0,
        "returning from path-less tabs re-extracts the real document's text"
    );
}

// ---------------------------------------------------------------------------
// BUG-049 review: the renderer key must distinguish "no document" from "a
// document without a path", and must identify the tab.
// ---------------------------------------------------------------------------

/// (a) Activating a path-less tab must drop the previous document's renderer,
/// page sizes and text, not keep them live behind an "unchanged" key.
#[test]
fn a_pathless_tab_drops_the_previous_documents_renderer_and_pages() {
    let mut app = app_with_text_document();
    assert!(
        app.pdfium_renderer.is_some(),
        "precondition: a live renderer"
    );
    assert!(!app.page_sizes.is_empty(), "precondition: measured pages");
    assert!(!app.text_pages.is_empty(), "precondition: extracted text");

    let pathless = app.state.open_tab("untitled-preview");
    app.activate_tab(pathless);

    assert!(
        app.pdfium_renderer.is_none(),
        "a path-less tab has no document to render"
    );
    assert!(
        app.page_sizes.is_empty(),
        "the previous document's page geometry must not stay live"
    );
    assert!(
        app.text_pages.is_empty(),
        "the previous document's text must not stay live"
    );
    assert!(
        app.find_state().matches().is_empty(),
        "no Find result may survive into the empty preview"
    );
    assert!(app.textures.is_empty(), "no page texture may stay live");
}

/// (b) Closing the only tab leaves nothing bound: no renderer, no page sizes,
/// no text.
#[test]
fn closing_the_only_tab_releases_the_renderer_and_pages() {
    let mut app = app_with_text_document();
    let id = app.state.active_tab_id().expect("one tab is active");
    assert!(
        app.pdfium_renderer.is_some(),
        "precondition: a live renderer"
    );

    assert!(app.close_tab_by_id(id), "the only tab closes");
    assert!(app.state.active_tab_id().is_none());
    assert!(app.pdfium_renderer.is_none(), "no tab, no renderer");
    assert!(app.page_sizes.is_empty(), "no tab, no page sizes");
    assert!(app.text_pages.is_empty(), "no tab, no text");
    assert!(app.textures.is_empty());
}

/// (c) Two tab sessions without a path at the same revision must still reload:
/// the cache key identifies the tab, not only the path and revision.
#[test]
fn two_pathless_sessions_reload_by_tab_identity() {
    use crate::ui::shell::session::test_support;
    let mut app = PdfxiApp::new();
    let first = app.state.open_tab("preview-one");
    let one_page =
        DocumentSession::open_bytes(&test_support::pdf_with_boxes([0, 0, 612, 792], None, None))
            .expect("the one-page synthetic document opens");
    let first_pages = one_page.document().page_count().expect("page count");
    app.sessions.insert(first, one_page);

    let second = app.state.open_tab("preview-two");
    let many = DocumentSession::open(fixture("../../fixtures/multipage-2.pdf"))
        .expect("the multi-page fixture opens");
    let second_pages = many.document().page_count().expect("page count");
    assert_ne!(first_pages, second_pages, "the fixtures differ in length");
    app.sessions.insert(second, many);
    assert_eq!(
        app.sessions[&first].revision_count(),
        app.sessions[&second].revision_count(),
        "precondition: equal revisions"
    );

    app.activate_tab(first);
    assert_eq!(
        app.state.active_tab().map(crate::DocumentTab::page_count),
        Some(first_pages),
        "the first path-less session shows its own page count"
    );
    assert_eq!(app.page_sizes.len(), first_pages);

    app.activate_tab(second);
    assert_eq!(
        app.state.active_tab().map(crate::DocumentTab::page_count),
        Some(second_pages),
        "switching to the other path-less session reloads it"
    );
    assert_eq!(app.page_sizes.len(), second_pages);
}

/// (d) Visiting a path-less tab and coming back must restore the file's text
/// and Find results.
#[test]
fn returning_from_a_pathless_tab_keeps_find_on_the_file() {
    let mut app = app_with_text_document();
    let text_tab = app.state.active_tab_id().expect("the text tab is active");
    let expected = find_matches(&mut app, "lighthouse");
    assert!(expected > 0, "precondition: find");
    app.close_find();

    let pathless = app.state.open_tab("untitled-preview");
    app.activate_tab(pathless);
    app.activate_tab(text_tab);

    assert_eq!(
        find_matches(&mut app, "lighthouse"),
        expected,
        "the file's text comes back after a path-less tab"
    );
}

// ---------------------------------------------------------------------------
// T-0469: frame-accurate pointer tests (move, press and release on separate
// frames, with idle frames between) through the full app UI.
// ---------------------------------------------------------------------------

/// The full app frame: keyboard, shell, and the floating cards the shell owns.
///
/// `shell_ui` alone never draws the Add comment card, and `PdfxiApp::update`
/// draws it after the shell, so a focus/pointer test needs the same order.
fn full_harness(app: PdfxiApp) -> Harness<'static, PdfxiApp> {
    Harness::builder()
        .with_size(egui::vec2(1600.0, 1000.0))
        .build_state(
            |ctx, app| {
                app.handle_keyboard(ctx);
                app.shell_ui(ctx);
                app.note_draft_ui(ctx);
                app.place_signature_dialog_ui(ctx);
            },
            app,
        )
}

/// Move the pointer to `pos` on its own frame.
fn pointer_move(harness: &mut Harness<'_, PdfxiApp>, pos: egui::Pos2) {
    harness.event(egui::Event::PointerMoved(pos));
    harness.step();
}

/// Press the primary button at `pos` on its own frame.
fn pointer_press(harness: &mut Harness<'_, PdfxiApp>, pos: egui::Pos2) {
    harness.event(egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    });
    harness.step();
}

/// Release the primary button at `pos` on its own frame.
fn pointer_release(harness: &mut Harness<'_, PdfxiApp>, pos: egui::Pos2) {
    harness.event(egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    });
    harness.step();
}

/// Two idle frames, as a person leaves between a click and the next key.
fn idle_frames(harness: &mut Harness<'_, PdfxiApp>) {
    harness.step();
    harness.step();
}

/// A viewer with a one-page US-Letter document measured by PDFium.
fn app_with_measured_letter() -> PdfxiApp {
    let mut app = PdfxiApp::new();
    let outcome = app.open_document(&fixture("../../fixtures/minimal.pdf"));
    assert!(
        matches!(outcome, OpenOutcome::Opened { .. }),
        "the fixture opens: {outcome:?}"
    );
    assert_eq!(
        app.page_sizes.len(),
        1,
        "precondition: the page is measured"
    );
    app
}

/// BUG-045 (reopened by T-0467): the Add comment box must hold the keyboard
/// after the press-and-release gesture that opened it, without a click on the
/// box. The card opens on the press frame; the release frame must not take the
/// focus away again.
#[test]
fn the_add_comment_box_keeps_the_keyboard_after_the_opening_click() {
    let mut app = app_with_measured_letter();
    app.dispatch(AppCommand::Comment, None);
    assert!(
        app.note_tool_active(),
        "precondition: the note tool is armed"
    );

    let mut harness = full_harness(app);
    harness.run_steps(2);
    let page = shell_page_rect(&harness);
    let point = page.left_top() + egui::vec2(page.width() * 0.3, page.height() * 0.3);

    pointer_move(&mut harness, point);
    pointer_press(&mut harness, point);
    assert!(
        harness.state().note_draft_open(),
        "precondition: the press opens the Add comment card"
    );
    pointer_release(&mut harness, point);
    idle_frames(&mut harness);

    let focused = harness
        .query_all_by_role(egui::accesskit::Role::TextInput)
        .any(|node| node.is_focused());
    assert!(
        focused,
        "the Add comment box must still own the keyboard after the release"
    );
    harness
        .query_all_by_role(egui::accesskit::Role::TextInput)
        .find(|node| node.is_focused())
        .expect("a focused text input")
        .type_text("typed at once");
    harness.step();
    assert_eq!(
        harness.state().note_draft_text(),
        Some("typed at once"),
        "typing right after the card opens lands in the box"
    );
}

/// The close x of a background tab must be clickable: hovering the tab shows
/// the x, and moving onto the x must not hide it again.
#[test]
fn a_background_tabs_close_button_closes_it() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
    let mut app = PdfxiApp::new();
    assert!(matches!(
        app.open_document(&root.join("minimal.pdf")),
        OpenOutcome::Opened { .. }
    ));
    assert!(matches!(
        app.open_document(&root.join("text.pdf")),
        OpenOutcome::Opened { .. }
    ));
    let active = app.state.active_tab_id().expect("the second tab is active");
    let titles = app.tab_strip_snapshot();
    let (background, background_title) = titles
        .iter()
        .find(|(id, _, _)| *id != active)
        .map(|(id, title, _)| (*id, title.clone()))
        .expect("a background tab");

    let mut harness = shell_harness(app);
    harness.run_steps(2);
    // Hover the background tab's own label area first: the x only exists while
    // the tab is hovered.
    let tab_rect = harness
        .get_by_role_and_label(egui::accesskit::Role::Button, &background_title)
        .rect();
    pointer_move(&mut harness, tab_rect.center());
    harness.step();
    let close_center = harness
        .get_by_role_and_label(
            egui::accesskit::Role::Button,
            &format!("Close tab {background_title}"),
        )
        .rect()
        .center();

    // Move onto the x, then click it on separate frames.
    pointer_move(&mut harness, close_center);
    pointer_press(&mut harness, close_center);
    pointer_release(&mut harness, close_center);
    idle_frames(&mut harness);

    let app = harness.state();
    assert!(
        app.state().tab(background).is_none(),
        "the background tab closes; active is still {:?}",
        active
    );
    assert_eq!(
        app.state().active_tab_id(),
        Some(active),
        "clicking a background tab's x must not activate it"
    );
}

/// Click a widget's centre with separate move, press and release frames.
fn click_node_frames(harness: &mut Harness<'_, PdfxiApp>, center: egui::Pos2) {
    pointer_move(harness, center);
    pointer_press(harness, center);
    pointer_release(harness, center);
    idle_frames(harness);
}

/// Add a note through the Comment tool and the Add comment card, frame by
/// frame, and return the saved entry.
fn add_note_with_the_tool(
    harness: &mut Harness<'_, PdfxiApp>,
    page_point: egui::Pos2,
    text: &str,
) -> AnnotationEntry {
    let before = harness.state().annotation_count();
    pointer_move(harness, page_point);
    pointer_press(harness, page_point);
    assert!(
        harness.state().note_draft_open(),
        "the press opens the Add comment card"
    );
    pointer_release(harness, page_point);
    idle_frames(harness);
    // Typing into the box is BUG-045's own test; here the note only has to be
    // added so its drawn icon can be grabbed.
    harness.state_mut().set_note_draft_text(text.to_owned());
    harness.step();
    let save = harness
        .get_by_role_and_label(egui::accesskit::Role::Button, "Save")
        .rect()
        .center();
    click_node_frames(harness, save);
    let app = harness.state();
    assert_eq!(
        app.annotation_count(),
        before + 1,
        "the note was added: {:?}",
        app.comments_error()
    );
    app.annotations().last().expect("the new note").clone()
}

/// BUG-052: a note added through the Comment tool must be draggable by the
/// icon that is drawn for it, right after Save.
#[test]
fn a_note_added_with_the_tool_can_be_dragged_by_its_drawn_icon() {
    let mut app = app_with_measured_letter();
    app.dispatch(AppCommand::Comment, None);
    let mut harness = full_harness(app);
    harness.run_steps(2);
    let page = shell_page_rect(&harness);
    let point = page.left_top() + egui::vec2(page.width() * 0.3, page.height() * 0.3);
    let entry = add_note_with_the_tool(&mut harness, point, "Drag me by the icon");

    let icon = shell_note_rect(&harness, &entry);
    assert!(
        page.contains_rect(icon),
        "precondition: the icon is inside the visible page: {icon:?}"
    );
    let app = harness.state();
    assert!(
        app.comment_hit_test_object(
            entry.page,
            entry.view.rect.x0() + 12.0,
            entry.view.rect.y0() + 12.0
        )
        .is_some(),
        "precondition: the library hit test finds the note"
    );

    // A press on the drawn icon must select the note, not start a selection.
    click_node_frames(&mut harness, icon.center());
    let app = harness.state();
    assert!(
        app.selected_annotation().is_some(),
        "a press on the drawn icon selects the note (status {:?})",
        app.status()
    );
    assert!(
        app.selected_text().is_empty(),
        "no text selection may start under the note icon"
    );
}

/// One BUG-052 condition: open the fixture, optionally zoom, show the Comments
/// panel, add a note at a page point, optionally save or press Escape, then
/// press the drawn icon and report whether the note was selected instead of
/// text.
fn note_press_case(
    label: &str,
    fixture_path: &Path,
    zoom: Option<f32>,
    comments_rail: bool,
    point_fraction: egui::Vec2,
    save: bool,
    escape: bool,
) {
    let mut app = PdfxiApp::new();
    assert!(matches!(
        app.open_document(fixture_path),
        OpenOutcome::Opened { .. }
    ));
    if let Some(zoom) = zoom {
        app.state
            .set_zoom(Zoom::custom(zoom))
            .expect("the tab accepts a zoom");
    }
    if comments_rail {
        app.active_rail = RailItem::Comments;
    }
    app.dispatch(AppCommand::Comment, None);
    let mut harness = full_harness(app);
    harness.run_steps(2);
    let page = shell_page_rect(&harness);
    let point = page.left_top()
        + egui::vec2(
            page.width() * point_fraction.x,
            page.height() * point_fraction.y,
        );
    let entry = add_note_with_the_tool(&mut harness, point, "Press me");

    if save {
        harness.key_press_modifiers(egui::Modifiers::CTRL, egui::Key::S);
        idle_frames(&mut harness);
    }
    if escape {
        harness.key_press(egui::Key::Escape);
        idle_frames(&mut harness);
    }

    let icon = shell_note_rect(&harness, &entry);
    click_node_frames(&mut harness, icon.center());
    let app = harness.state();
    assert!(
        app.selected_annotation().is_some(),
        "{label}: a press on the drawn icon must select the note, not text \
         (status {:?}, selection {:?}, hit {:?})",
        app.status(),
        app.selected_text(),
        app.comment_hit_test_object(
            entry.page,
            entry.view.rect.x0() + 12.0,
            entry.view.rect.y0() + 12.0
        )
    );
    assert!(
        app.selected_text().is_empty(),
        "{label}: no text selection may start under the note icon"
    );
}

/// BUG-052 reproduction matrix: the listed conditions, each in its own viewer.
#[test]
fn the_added_note_is_grabbable_under_the_reported_conditions() {
    let minimal = fixture("../../fixtures/minimal.pdf");
    let excel = fixture("../../fixtures/realworld/microsoft-excel-2019-sample.pdf");
    let temp = std::env::temp_dir().join(format!("pdfxi-t0469-{}.pdf", std::process::id()));
    std::fs::copy(&minimal, &temp).expect("copy the fixture");

    note_press_case(
        "100% pages",
        &minimal,
        None,
        false,
        egui::vec2(0.3, 0.3),
        false,
        false,
    );
    note_press_case(
        "150% pages",
        &minimal,
        Some(1.5),
        false,
        egui::vec2(0.3, 0.3),
        false,
        false,
    );
    note_press_case(
        "comments panel",
        &minimal,
        None,
        true,
        egui::vec2(0.3, 0.3),
        false,
        false,
    );
    note_press_case(
        "after Ctrl+S",
        &temp,
        None,
        false,
        egui::vec2(0.3, 0.3),
        true,
        false,
    );
    note_press_case(
        "after Escape",
        &minimal,
        None,
        false,
        egui::vec2(0.3, 0.3),
        false,
        true,
    );
    note_press_case(
        "text underneath",
        &excel,
        None,
        false,
        egui::vec2(0.2, 0.12),
        false,
        false,
    );
    note_press_case(
        "page 2",
        &excel,
        Some(1.5),
        false,
        egui::vec2(0.4, 0.5),
        false,
        false,
    );

    let _ = std::fs::remove_file(&temp);
}

/// BUG-053: the Place button places at the page's bottom-right, which can be
/// below the viewport on a tall page. The canvas must scroll it into view.
#[test]
fn placing_a_typed_signature_scrolls_it_into_view() {
    let mut app = app_under_shell_bars();
    app.open_place_signature_dialog();
    app.signature_place.typed = "Ada Lovelace".to_owned();
    let mut harness = full_harness(app);
    harness.run_steps(2);
    let place = harness
        .get_by_role_and_label(egui::accesskit::Role::Button, "Place typed signature")
        .rect()
        .center();
    click_node_frames(&mut harness, place);

    let app = harness.state();
    assert_eq!(
        app.annotation_count(),
        1,
        "the typed stamp is placed: {:?}",
        app.status()
    );
    let entry = app.annotations()[0].clone();
    let placed = shell_note_rect(&harness, &entry);
    let (canvas, ..) = shell_canvas(&harness);
    assert!(
        placed.top() >= canvas.top() - 0.5 && placed.bottom() <= canvas.bottom() + 0.5,
        "the placed signature {placed:?} must be scrolled into the visible canvas {canvas:?}"
    );
}

/// BUG-054: an edit reloads the same document's text; the Find match the user
/// was on must stay current when it still exists.
#[test]
fn an_edit_keeps_the_current_find_match() {
    let mut app = app_with_text_document();
    let total = find_matches(&mut app, "the");
    assert!(total >= 3, "precondition: several matches, got {total}");
    app.find_next();
    assert_eq!(app.find_state().current_index(), Some(1), "on match 2");
    let identity = app.find_state().current_identity();

    // An edit reloads the document's text through the renderer reload path.
    app.dispatch(
        AppCommand::AddNote {
            page: 0,
            x: 120.0,
            y: 500.0,
            contents: "Keep my place".to_owned(),
        },
        None,
    );

    assert_eq!(
        app.find_state().match_count(),
        total,
        "the text is unchanged, so the result set is unchanged"
    );
    assert_eq!(
        app.find_state().current_index(),
        Some(1),
        "editing must not jump Find back to the first result"
    );
    assert_eq!(
        app.find_state().current_identity(),
        identity,
        "the same match is still selected"
    );
}

/// BUG-055: "Selected N characters" describes the previous document and must be
/// replaced when another file is opened.
#[test]
fn opening_another_file_replaces_a_selection_status() {
    let excel = fixture("../../fixtures/realworld/microsoft-excel-2019-sample.pdf");
    let minimal = fixture("../../fixtures/minimal.pdf");
    let mut app = PdfxiApp::new();
    assert!(matches!(
        app.open_document(&excel),
        OpenOutcome::Opened { .. }
    ));
    assert!(matches!(
        app.open_document(&minimal),
        OpenOutcome::Opened { .. }
    ));
    let excel_tab = app
        .tab_strip_snapshot()
        .iter()
        .map(|entry| entry.0)
        .find(|id| {
            app.state
                .tab_title(*id)
                .as_deref()
                .is_some_and(|t| t.contains("excel"))
        })
        .expect("the excel tab");
    app.activate_tab(excel_tab);
    let mut harness = full_harness(app);
    harness.run_steps(2);

    // Drag across the page's text so the canvas writes the selection status.
    let page = shell_page_rect(&harness);
    let from = page.left_top() + egui::vec2(page.width() * 0.2, page.height() * 0.2);
    let to = from + egui::vec2(40.0, 60.0);
    pointer_move(&mut harness, from);
    pointer_press(&mut harness, from);
    pointer_move(&mut harness, to);
    pointer_release(&mut harness, to);
    idle_frames(&mut harness);
    assert!(
        harness.state().status().starts_with("Selected "),
        "precondition: a selection status, got {:?}",
        harness.state().status()
    );

    // Opening the already-open other file focuses it without its own status.
    harness.state_mut().open_document(&minimal);
    idle_frames(&mut harness);
    assert!(
        !harness.state().status().starts_with("Selected "),
        "the selection status must not survive the file change: {:?}",
        harness.state().status()
    );
}

/// BUG-056: note labels on a rotated page used to be placed independently, so
/// a cluster of notes painted labels on top of each other. A later label must
/// steer around the labels already drawn while there is room.
#[test]
fn note_labels_do_not_overlap_each_other_on_a_rotated_page() {
    let mut app = PdfxiApp::new();
    assert!(matches!(
        app.open_document(&fixture("../../fixtures/authoring/authoring-rotation.pdf")),
        OpenOutcome::Opened { .. }
    ));
    // Four notes in a tight cluster: at 100% the default "above my icon"
    // positions collide on every rotation of the page.
    for (index, (x, y)) in [
        (200.0_f32, 400.0_f32),
        (240.0, 400.0),
        (200.0, 440.0),
        (240.0, 440.0),
    ]
    .into_iter()
    .enumerate()
    {
        app.dispatch(
            AppCommand::AddNote {
                page: 0,
                x,
                y,
                contents: format!("Cluster note {index}"),
            },
            None,
        );
    }
    assert_eq!(
        app.annotation_count(),
        4,
        "the notes were added: {:?}",
        app.comments_error()
    );

    let mut harness = full_harness(app);
    harness.run_steps(2);
    let page = shell_page_rect(&harness);
    let labels: Vec<egui::Rect> = harness
        .state()
        .comments
        .drawn_labels
        .iter()
        .map(|(_, _, rect)| *rect)
        .collect();
    assert_eq!(labels.len(), 4, "every note draws one label");
    for (index, rect) in labels.iter().enumerate() {
        assert!(
            page.contains_rect(*rect),
            "label {index} {rect:?} must stay inside the page {page:?}"
        );
        for other in &labels[index + 1..] {
            assert!(
                !rect.intersects(*other),
                "label {index} {rect:?} overlaps the following label {other:?}"
            );
        }
    }
}

/// Press the pointer on a note icon, move it and release, one frame per step.
fn drag_note_icon(harness: &mut Harness<'_, PdfxiApp>, icon: egui::Rect, delta: egui::Vec2) {
    let from = icon.center();
    let to = from + delta;
    pointer_move(harness, from);
    pointer_press(harness, from);
    pointer_move(harness, from + delta * 0.5);
    pointer_move(harness, to);
    pointer_release(harness, to);
    idle_frames(harness);
}

/// BUG-052 reproduction attempt: drag a note added with the Comment tool, by
/// its drawn icon, over body text, under each condition the human reported.
#[test]
fn an_added_note_drags_by_its_drawn_icon_over_text() {
    let excel = fixture("../../fixtures/realworld/microsoft-excel-2019-sample.pdf");
    let temp = std::env::temp_dir().join(format!("pdfxi-t0469-drag-{}.pdf", std::process::id()));
    std::fs::copy(&excel, &temp).expect("copy the fixture");

    struct Case {
        label: &'static str,
        zoom: f32,
        comments_rail: bool,
        save: bool,
        escape: bool,
    }
    let cases = [
        Case {
            label: "100% plain",
            zoom: 1.0,
            comments_rail: false,
            save: false,
            escape: false,
        },
        Case {
            label: "150% Comments panel",
            zoom: 1.5,
            comments_rail: true,
            save: false,
            escape: false,
        },
        Case {
            label: "after Ctrl+S",
            zoom: 1.0,
            comments_rail: true,
            save: true,
            escape: false,
        },
        Case {
            label: "after Escape",
            zoom: 1.0,
            comments_rail: false,
            save: false,
            escape: true,
        },
    ];
    for case in cases {
        let mut app = PdfxiApp::new();
        let path = if case.save { &temp } else { &excel };
        assert!(matches!(
            app.open_document(path),
            OpenOutcome::Opened { .. }
        ));
        app.state
            .set_zoom(Zoom::custom(case.zoom))
            .expect("the tab accepts a zoom");
        if case.comments_rail {
            app.active_rail = RailItem::Comments;
        }
        app.dispatch(AppCommand::Comment, None);
        let mut harness = full_harness(app);
        harness.run_steps(2);
        let page = shell_page_rect(&harness);
        let point = page.left_top() + egui::vec2(page.width() * 0.2, page.height() * 0.12);
        let entry = add_note_with_the_tool(&mut harness, point, "Drag me");
        if case.escape {
            harness.key_press(egui::Key::Escape);
            idle_frames(&mut harness);
        }

        let icon = shell_note_rect(&harness, &entry);
        let before = entry.view.rect;
        drag_note_icon(&mut harness, icon, egui::vec2(36.0, 28.0));
        let app = harness.state();
        let after = app.annotations()[0].view.rect;
        assert_ne!(
            before,
            after,
            "{}: the note must move when its drawn icon is dragged (status {:?}, selection {:?})",
            case.label,
            app.status(),
            app.selected_text()
        );
        assert!(
            app.selected_text().is_empty(),
            "{}: dragging the icon must not start a text selection: {:?}",
            case.label,
            app.selected_text()
        );
    }
    let _ = std::fs::remove_file(&temp);
}

/// BUG-052 real path: a thread popup for one note stays visible while the user
/// drags another note. The popup is not over that note, so pressing its drawn
/// icon must start a drag, not a text selection.
#[test]
fn a_note_added_while_a_popup_is_open_is_still_draggable() {
    let excel = fixture("../../fixtures/realworld/microsoft-excel-2019-sample.pdf");
    let mut app = PdfxiApp::new();
    assert!(matches!(
        app.open_document(&excel),
        OpenOutcome::Opened { .. }
    ));
    app.dispatch(AppCommand::Comment, None);
    let mut harness = full_harness(app);
    harness.run_steps(2);
    let page = shell_page_rect(&harness);
    let first_point = page.left_top() + egui::vec2(page.width() * 0.2, page.height() * 0.12);
    let first = add_note_with_the_tool(&mut harness, first_point, "First note");
    // A second note is added through the same tool; the first note's thread
    // window is opened afterwards, from the Comments panel.
    harness.state_mut().dispatch(AppCommand::Comment, None);
    let second_point = page.left_top() + egui::vec2(page.width() * 0.6, page.height() * 0.6);
    let second = add_note_with_the_tool(&mut harness, second_point, "Second note");
    assert_ne!(first.object, second.object, "two distinct notes");
    let first_popup = super::shell::comments::annotation_handle(first.page, first.object);
    harness.state_mut().dispatch(
        AppCommand::OpenAnnotation {
            page: first.page,
            id: first_popup,
        },
        None,
    );
    harness.run_steps(2);
    assert!(
        harness.state().comments.popup_open,
        "precondition: the first note's popup is open"
    );

    let icon = shell_note_rect(&harness, &second);
    let before = second.view.rect;
    drag_note_icon(&mut harness, icon, egui::vec2(36.0, 28.0));
    let app = harness.state();
    let after = app
        .annotations()
        .iter()
        .find(|entry| entry.object == second.object)
        .expect("the second note is still listed")
        .view
        .rect;
    assert_ne!(
        before,
        after,
        "the second note must move from the popup-open state (status {:?}, selection {:?}, popup {})",
        app.status(),
        app.selected_text(),
        app.comments.popup_open
    );
    assert!(
        app.selected_text().is_empty(),
        "no text selection may start under the second note: {:?}",
        app.selected_text()
    );
}

/// BUG-052 point 3: a visible thread popup owns only its own window. A drag on
/// a different note, outside that window, must still move it.
#[test]
fn a_visible_popup_does_not_block_a_drag_on_another_note() {
    let mut app = app_with_measured_letter();
    for (x, y, text) in [(120.0_f32, 300.0_f32, "One"), (320.0, 640.0, "Two")] {
        app.dispatch(
            AppCommand::AddNote {
                page: 0,
                x,
                y,
                contents: text.to_owned(),
            },
            None,
        );
    }
    assert_eq!(app.annotation_count(), 2, "{:?}", app.comments_error());
    let first = app.annotations()[0].clone();
    let handle = super::shell::comments::annotation_handle(first.page, first.object);
    app.dispatch(
        AppCommand::OpenAnnotation {
            page: first.page,
            id: handle,
        },
        None,
    );
    let mut harness = full_harness(app);
    harness.run_steps(2);
    assert!(harness.state().comments.popup_open, "the popup is open");
    let popup_rect = harness
        .state()
        .comments
        .popup_rect
        .expect("the drawn popup records its window rectangle");
    let second = harness.state().annotations()[1].clone();
    let icon = shell_note_rect(&harness, &second);
    assert!(
        !popup_rect.contains(icon.center()),
        "precondition: the second note lies outside the popup {popup_rect:?}"
    );
    let before = second.view.rect;
    drag_note_icon(&mut harness, icon, egui::vec2(30.0, 24.0));
    let app = harness.state();
    let after = app
        .annotations()
        .iter()
        .find(|entry| entry.object == second.object)
        .expect("still listed")
        .view
        .rect;
    assert_ne!(before, after, "the outside note drags with the popup open");
}

/// BUG-052 invariant: an open popup with nothing to draw closes itself instead
/// of silently swallowing every later canvas press until Escape.
#[test]
fn a_popup_with_nothing_to_draw_closes_itself() {
    let mut app = app_with_measured_letter();
    app.dispatch(
        AppCommand::AddNote {
            page: 0,
            x: 120.0,
            y: 300.0,
            contents: "Selected".to_owned(),
        },
        None,
    );
    let entry = app.annotations()[0].clone();
    let handle = super::shell::comments::annotation_handle(entry.page, entry.object);
    app.dispatch(
        AppCommand::OpenAnnotation {
            page: entry.page,
            id: handle,
        },
        None,
    );
    let mut harness = full_harness(app);
    harness.run_steps(2);
    assert!(harness.state().comments.popup_open, "precondition: open");
    assert!(
        harness.state().comments.popup_rect.is_some(),
        "precondition: the popup was really drawn"
    );

    // The selected entry disappears without an explicit close (a document
    // change that did not re-resolve it). Nothing can be drawn from now on.
    harness
        .state_mut()
        .comments
        .entries
        .retain(|candidate| candidate.page != entry.page || candidate.object != entry.object);
    harness.step();
    assert!(
        !harness.state().comments.popup_open,
        "a popup with nothing to draw must close itself"
    );
    assert!(
        harness.state().selected_annotation().is_none(),
        "and it must not keep a stale selection"
    );
}

/// BUG-052 invariant: arming the Comment tool closes an open thread window, so
/// the tool's click and the following note drag never compete with it.
#[test]
fn starting_the_comment_tool_closes_an_open_popup() {
    let mut app = app_with_measured_letter();
    app.dispatch(
        AppCommand::AddNote {
            page: 0,
            x: 120.0,
            y: 300.0,
            contents: "Open".to_owned(),
        },
        None,
    );
    let entry = app.annotations()[0].clone();
    let handle = super::shell::comments::annotation_handle(entry.page, entry.object);
    app.dispatch(
        AppCommand::OpenAnnotation {
            page: entry.page,
            id: handle,
        },
        None,
    );
    let mut harness = full_harness(app);
    harness.run_steps(2);
    assert!(harness.state().comments.popup_open, "precondition: open");
    harness.state_mut().dispatch(AppCommand::Comment, None);
    harness.step();
    assert!(
        !harness.state().comments.popup_open,
        "the Comment tool closes the thread window"
    );
    assert!(harness.state().note_tool_active(), "and arms the tool");
}

/// BUG-054 review: text extraction is incremental (`EAGER_TEXT_PAGES`), so a
/// match on a later page is absent for a few frames after an edit reloads the
/// document. It must still be the current match once its page loads again.
#[test]
fn an_edit_keeps_a_find_match_on_a_late_page() {
    let mut app = PdfxiApp::new();
    assert!(matches!(
        app.open_document(&fixture("../../fixtures/multipage-10.pdf")),
        OpenOutcome::Opened { .. }
    ));
    assert!(
        app.page_sizes.len() >= 9,
        "precondition: at least nine measured pages"
    );
    let mut harness = shell_harness(app);
    harness.run_steps(2);
    // The widget harness drives `shell_ui`, so pump the text queue the real
    // `update` loop drains each frame.
    for _ in 0..4 {
        harness.state_mut().pump_text_extraction();
    }
    harness.step();
    assert!(
        harness
            .state()
            .text_pages
            .iter()
            .any(|page| page.page_number() == 8),
        "precondition: the ninth page's text was pumped in"
    );
    let total = find_matches(harness.state_mut(), "Page");
    assert_eq!(total, 10, "one match per page");
    // Walk to the match on the ninth page, so restoring it is observable.
    for _ in 0..8 {
        harness.state_mut().find_next();
    }
    let identity = harness.state().find_state().current_identity();
    assert_eq!(
        identity.map(|(page, ..)| page),
        Some(8),
        "the match is on the late page"
    );
    assert_eq!(harness.state().find_state().current_index(), Some(8));

    // An annotation edit reloads the renderer, which clears every page and then
    // extracts the eager pages first.
    harness.state_mut().dispatch(
        AppCommand::AddNote {
            page: 0,
            x: 72.0,
            y: 700.0,
            contents: "Keep my place".to_owned(),
        },
        None,
    );
    harness.run_steps(2);
    for _ in 0..4 {
        harness.state_mut().pump_text_extraction();
    }
    harness.step();
    let app = harness.state();
    assert!(
        app.text_pages.iter().any(|page| page.page_number() == 8),
        "the late page was extracted again"
    );
    assert_eq!(
        app.find_state().match_count(),
        10,
        "every page's match is back after the reload"
    );
    assert_eq!(
        app.find_state().current_identity(),
        identity,
        "the late-page match must still be current, not the first result"
    );
    assert_eq!(app.find_state().current_index(), Some(8));
}

/// BUG-055 review: the document change clears a character-selection status and
/// nothing else; the shape test must not swallow other status messages.
#[test]
fn a_document_change_clears_only_a_selection_status() {
    let mut app = PdfxiApp::new();
    app.status = "Comment added".to_owned();
    app.clear_document_ui_state();
    assert_eq!(
        app.status, "Comment added",
        "a status that is not a text selection must survive"
    );

    app.status = "Selected 12 characters".to_owned();
    app.clear_document_ui_state();
    assert!(
        app.status.is_empty(),
        "the previous document's character selection is cleared"
    );

    app.status = "Selected 2 pages".to_owned();
    app.clear_document_ui_state();
    assert_eq!(
        app.status, "Selected 2 pages",
        "a page selection is not a character selection"
    );
}

// ---------------------------------------------------------------------------
// BUG-059 / T-0477: the Place signature card closes with its document.
// ---------------------------------------------------------------------------

/// A valid 1x1 RGBA PNG, enough for the signature card to read a pixel size.
const PLACE_SIGNATURE_TEST_PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4,
    0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00,
    0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE,
    0x42, 0x60, 0x82,
];

/// Write a signature image under a name unique to this call.
///
/// The tests run in parallel and all use the same 1x1 artwork, so a fixed name
/// would let one test read a file another test was replacing.
fn place_signature_test_image(label: &str) -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let dir = fixture("../../target/tmp/place-signature-cards");
    std::fs::create_dir_all(&dir).expect("create the signature-card temp directory");
    let path = dir.join(format!(
        "T-0477-{label}-{}-{}.png",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::write(&path, PLACE_SIGNATURE_TEST_PNG).expect("write the test image");
    path
}

/// Two open documents: the second is active, plus both tab titles.
fn two_document_app() -> (PdfxiApp, String, String) {
    let mut app = PdfxiApp::new();
    assert!(matches!(
        app.open_document(&fixture("../../fixtures/minimal.pdf")),
        OpenOutcome::Opened { .. }
    ));
    assert!(matches!(
        app.open_document(&fixture("../../fixtures/text.pdf")),
        OpenOutcome::Opened { .. }
    ));
    let active = app.state.active_tab_id().expect("the second tab is active");
    let titles = app.tab_strip_snapshot();
    let active_title = titles
        .iter()
        .find(|(id, _, _)| *id == active)
        .map(|(_, title, _)| title.clone())
        .expect("the active tab has a title");
    let background_title = titles
        .iter()
        .find(|(id, _, _)| *id != active)
        .map(|(_, title, _)| title.clone())
        .expect("a background tab has a title");
    (app, active_title, background_title)
}

/// Open the Place signature card with a real chosen image on the active tab.
fn open_place_card_with_image(app: &mut PdfxiApp, label: &str) -> PathBuf {
    app.open_place_signature_dialog();
    assert!(app.signature_place.open, "the card opens");
    let image = place_signature_test_image(label);
    app.load_signature_image(&image);
    assert!(
        app.signature_place.error.is_none(),
        "the test image loads: {:?}",
        app.signature_place.error
    );
    assert!(app.signature_place.image_size.is_some());
    image
}

/// Click a tab's label area (not its close x) on separate input frames.
fn click_tab_label(harness: &mut Harness<'_, PdfxiApp>, title: &str) {
    let center = harness
        .get_by_role_and_label(egui::accesskit::Role::Button, title)
        .rect()
        .center();
    click_node_frames(harness, center);
}

/// Click a tab's close x on separate input frames.
fn close_tab_through_its_x(harness: &mut Harness<'_, PdfxiApp>, title: &str) {
    let tab_rect = harness
        .get_by_role_and_label(egui::accesskit::Role::Button, title)
        .rect();
    pointer_move(harness, tab_rect.center());
    harness.step();
    let close_center = harness
        .get_by_role_and_label(egui::accesskit::Role::Button, &format!("Close tab {title}"))
        .rect()
        .center();
    pointer_move(harness, close_center);
    pointer_press(harness, close_center);
    pointer_release(harness, close_center);
    idle_frames(harness);
}

/// The Place signature card's per-document state is fully back to default.
fn assert_place_signature_card_reset(app: &PdfxiApp) {
    assert!(!app.signature_place.open, "the card is closed");
    assert_eq!(app.signature_place.tab, None, "the card forgets its tab");
    assert!(
        app.signature_place.image_path.is_none(),
        "the last image name is dropped"
    );
    assert!(
        app.signature_place.image_size.is_none(),
        "the last image size is dropped"
    );
    assert!(
        app.signature_place.draw_points.is_empty(),
        "the freehand points are dropped"
    );
    assert!(
        app.signature_place.error.is_none(),
        "the last error is dropped"
    );
    assert!(
        app.signature_place.typed.is_empty(),
        "the typed name starts from the display name again"
    );
    assert!(!app.signature_place.armed, "placement is disarmed");
    assert!(
        app.signature_place.window_rect.is_none(),
        "the old card rectangle is dropped"
    );
    assert!(!app.signature_place.press_held, "no gesture is left held");
}

#[test]
fn closing_the_active_tab_closes_and_resets_the_place_signature_card() {
    let (mut app, active_title, _) = two_document_app();
    let active = app.state.active_tab_id().expect("the active tab");
    let image = open_place_card_with_image(&mut app, "active-close");
    app.signature_place.draw_points = vec![(0.1, 0.2), (0.3, 0.4)];
    app.signature_place.error = Some("stale placement error".to_owned());

    let mut harness = full_harness(app);
    harness.run_steps(2);
    close_tab_through_its_x(&mut harness, &active_title);

    let app = harness.state();
    assert!(app.state.tab(active).is_none(), "the active tab closes");
    assert_place_signature_card_reset(app);
    let _ = std::fs::remove_file(image);
}

#[test]
fn switching_tabs_closes_and_resets_the_place_signature_card() {
    let (mut app, _, background_title) = two_document_app();
    let image = open_place_card_with_image(&mut app, "tab-switch");
    app.signature_place.draw_points = vec![(0.2, 0.3), (0.4, 0.5)];
    app.signature_place.error = Some("stale placement error".to_owned());

    let mut harness = full_harness(app);
    harness.run_steps(2);
    click_tab_label(&mut harness, &background_title);

    let app = harness.state();
    assert_eq!(
        app.state
            .tab_title(app.state.active_tab_id().expect("a tab is active"))
            .as_deref(),
        Some(background_title.as_str()),
        "the clicked tab is active"
    );
    assert_place_signature_card_reset(app);
    let _ = std::fs::remove_file(image);
}

#[test]
fn closing_the_last_tab_closes_and_resets_the_place_signature_card() {
    let mut app = PdfxiApp::new();
    assert!(matches!(
        app.open_document(&fixture("../../fixtures/minimal.pdf")),
        OpenOutcome::Opened { .. }
    ));
    let title = app
        .tab_strip_snapshot()
        .first()
        .map(|(_, title, _)| title.clone())
        .expect("one tab");
    let image = open_place_card_with_image(&mut app, "last-close");

    let mut harness = full_harness(app);
    harness.run_steps(2);
    close_tab_through_its_x(&mut harness, &title);

    let app = harness.state();
    assert_eq!(app.state().tab_count(), 0, "the last tab closes");
    assert_place_signature_card_reset(app);
    let _ = std::fs::remove_file(image);
}

#[test]
fn closing_a_background_tab_keeps_the_place_signature_card_open() {
    let (mut app, active_title, background_title) = two_document_app();
    let active = app.state.active_tab_id().expect("the active tab");
    let image = open_place_card_with_image(&mut app, "background-close");

    let mut harness = full_harness(app);
    harness.run_steps(2);
    close_tab_through_its_x(&mut harness, &background_title);

    let app = harness.state();
    assert_eq!(
        app.state.active_tab_id(),
        Some(active),
        "closing a background tab leaves the active document showing"
    );
    assert!(
        app.signature_place.open,
        "a background close does not close the card"
    );
    assert!(app.signature_place.armed, "placement stays armed");
    assert_eq!(app.signature_place.tab, Some(active));
    assert!(
        app.signature_place.image_path.is_some(),
        "the chosen image stays while its document is active"
    );
    assert!(
        app.state
            .tab_title(active)
            .is_some_and(|title| title == active_title)
    );
    let _ = std::fs::remove_file(image);
}

#[test]
fn reactivating_the_active_tab_keeps_the_place_signature_card_open() {
    let (mut app, active_title, _) = two_document_app();
    let active = app.state.active_tab_id().expect("the active tab");
    let image = open_place_card_with_image(&mut app, "reactivate");

    let mut harness = full_harness(app);
    harness.run_steps(2);
    click_tab_label(&mut harness, &active_title);

    let app = harness.state();
    assert_eq!(
        app.state.active_tab_id(),
        Some(active),
        "the tab is still active"
    );
    assert!(
        app.signature_place.open,
        "re-activating the active tab must not close the card"
    );
    assert!(app.signature_place.armed, "placement stays armed");
    assert!(
        app.signature_place.image_path.is_some(),
        "the chosen image stays"
    );
    let _ = std::fs::remove_file(image);
}

#[test]
fn opening_another_document_resets_the_place_signature_card() {
    let mut app = PdfxiApp::new();
    assert!(matches!(
        app.open_document(&fixture("../../fixtures/minimal.pdf")),
        OpenOutcome::Opened { .. }
    ));
    let image = open_place_card_with_image(&mut app, "open-another");

    assert!(matches!(
        app.open_document(&fixture("../../fixtures/text.pdf")),
        OpenOutcome::Opened { .. }
    ));
    assert_place_signature_card_reset(&app);
    let _ = std::fs::remove_file(image);
}

#[test]
fn force_closing_the_active_tab_resets_the_place_signature_card() {
    let mut app = PdfxiApp::new();
    assert!(matches!(
        app.open_document(&fixture("../../fixtures/minimal.pdf")),
        OpenOutcome::Opened { .. }
    ));
    let active = app.state.active_tab_id().expect("the active tab");
    let image = open_place_card_with_image(&mut app, "force-close");

    assert!(app.force_close_tab(active), "the tab force-closes");
    assert_place_signature_card_reset(&app);
    let _ = std::fs::remove_file(image);
}

#[test]
fn closing_other_tabs_keeps_the_place_signature_card_open() {
    let (mut app, _, _) = two_document_app();
    let active = app.state.active_tab_id().expect("the active tab");
    let image = open_place_card_with_image(&mut app, "close-others");

    let outcome = app.close_other_tabs();
    assert_eq!(outcome.closed.len(), 1, "the background tab closes");
    assert_eq!(
        app.state.active_tab_id(),
        Some(active),
        "close others keeps the active document showing"
    );
    assert!(
        app.signature_place.open,
        "the card stays open while its active document is unchanged"
    );
    assert_eq!(app.signature_place.tab, Some(active));
    assert!(app.signature_place.image_path.is_some());
    let _ = std::fs::remove_file(image);
}

/// The other cards that describe the active document must not outlive it.
///
/// Sign, Redact, Organize and Document properties act on, or present facts
/// about, the file that was showing, so they close and drop their per-document
/// fields. Export is a tools-panel section with user preferences; it stays open
/// but drops the old output path and message. Print is covered by its own test.
#[test]
fn a_document_change_resets_the_other_document_scoped_cards() {
    let mut app = PdfxiApp::new();
    assert!(matches!(
        app.open_document(&fixture("../../fixtures/minimal.pdf")),
        OpenOutcome::Opened { .. }
    ));
    let first = app.state.active_tab_id().expect("the first tab");
    let pfx = fixture("../pdfxi-security/tests/fixtures/pfx/leaf-aes256.pfx");
    let identity = SigningIdentity::from_pfx(
        &std::fs::read(&pfx).expect("the pinned PFX fixture is readable"),
        "pdfxi-test-pfx",
    )
    .expect("the pinned PFX imports");
    let subject = identity.signer_subject();
    let chain_len = identity.chain_len();

    app.signing.open = true;
    app.signing.tab = Some(first);
    app.signing.pfx_path = Some(pfx);
    app.signing.page = 3;
    app.signing.appearance = "Digitally signed by the old file".to_owned();
    app.signing.password = "secret".to_owned();
    app.signing.error = Some("old signing error".to_owned());
    app.signing.identity_error = Some("old identity error".to_owned());
    app.signing.progress = Some("working".to_owned());
    app.signing.focus_request = true;
    app.signing.subject = Some(subject.clone());
    app.signing.chain_len = chain_len;
    app.signing.identity = Some(identity);

    app.redact.open = true;
    app.redact.result = Some("Redacted copy saved to old.pdf".to_owned());
    app.redact.verified = Some("verified old".to_owned());
    app.redact.error = Some("old redact error".to_owned());

    app.organize.open = true;
    app.organize.selection.insert(0);
    app.organize.selection.insert(1);
    app.organize.last_output = Some(PathBuf::from("old-pages.pdf"));
    app.organize.error = Some("old organize error".to_owned());

    app.export_ui.open = true;
    app.export_ui.last_path = Some(PathBuf::from("old-export.docx"));
    app.export_ui.error = Some("old export error".to_owned());
    app.export_ui.progress = Some("exporting".to_owned());

    app.protect.open = true;
    app.protect.user_password = "old-user".to_owned();
    app.protect.owner_password = "old-owner".to_owned();
    app.protect.remove_password = "old-remove".to_owned();
    app.protect.error = Some("old protect error".to_owned());
    app.protect.result = Some("Protection applied to old.pdf".to_owned());
    app.protect.decrypted_path = Some(PathBuf::from("old-decrypted.pdf"));

    app.open_document_properties();
    assert!(app.document_properties_open(), "properties opens");

    assert!(matches!(
        app.open_document(&fixture("../../fixtures/text.pdf")),
        OpenOutcome::Opened { .. }
    ));

    assert!(!app.signing.open, "the Sign card closes with its document");
    assert_eq!(app.signing.page, 0, "the old page number is dropped");
    assert!(
        app.signing.appearance.is_empty(),
        "the old appearance text is dropped"
    );
    assert!(
        app.signing.password.is_empty(),
        "the container password is not kept"
    );
    assert!(app.signing.error.is_none());
    assert!(app.signing.identity_error.is_none());
    assert!(app.signing.progress.is_none());
    assert!(!app.signing.focus_request);
    assert!(
        app.signing.identity.is_some(),
        "a loaded PFX identity is app-wide and survives"
    );
    assert_eq!(app.signing.subject.as_deref(), Some(subject.as_str()));
    assert_eq!(app.signing.chain_len, chain_len);
    assert!(app.signing.pfx_path.is_some());

    assert!(!app.redact.open, "the Redact card closes with its document");
    assert!(app.redact.result.is_none());
    assert!(app.redact.verified.is_none());
    assert!(app.redact.error.is_none());

    assert!(
        !app.organize.open,
        "the Organize card closes with its document"
    );
    assert!(
        app.organize.selection.is_empty(),
        "the old page selection is dropped"
    );
    assert!(app.organize.last_output.is_none());
    assert!(app.organize.error.is_none());

    assert!(
        app.export_ui.open,
        "the tools-panel Export section stays open"
    );
    assert!(
        app.export_ui.last_path.is_none(),
        "the old export path is dropped"
    );
    assert!(app.export_ui.error.is_none());
    assert!(app.export_ui.progress.is_none());

    assert!(
        !app.protect.open,
        "the Protect card closes with its document"
    );
    assert!(app.protect.user_password.is_empty());
    assert!(app.protect.owner_password.is_empty());
    assert!(app.protect.remove_password.is_empty());
    assert!(app.protect.error.is_none());
    assert!(app.protect.result.is_none());
    assert!(app.protect.decrypted_path.is_none());

    assert!(
        !app.document_properties_open(),
        "Document properties closes with its document"
    );
    assert!(
        app.properties_state.view.is_none(),
        "the old property rows are dropped"
    );
}

/// BUG-228: the layers behind a drawer and behind a question took clicks but had
/// no name, so a screen reader offered a large unnamed control.
#[test]
fn no_large_clickable_layer_is_without_a_name() {
    let unnamed = |harness: &Harness<'_, PdfxiApp>| {
        harness
            .query_all_by(|node| {
                let large = node
                    .raw_bounds()
                    .is_some_and(|bounds| bounds.width() > 24.0 && bounds.height() > 24.0);
                // egui's own title bar strip in a named window (see ui-smoke.ps1).
                let title_bar = node
                    .raw_bounds()
                    .is_some_and(|bounds| bounds.height() < 60.0)
                    && std::iter::successors(node.parent(), |node| node.parent()).any(|parent| {
                        parent.role() == egui::accesskit::Role::Window && parent.label().is_some()
                    });
                large
                    && !title_bar
                    && node.label().is_none_or(|label| label.trim().is_empty())
                    && node.data().supports_action(egui::accesskit::Action::Click)
            })
            .map(|node| format!("{:?} {:?}", node.accesskit_node().role(), node.rect()))
            .collect::<Vec<_>>()
    };
    for size in [egui::vec2(1067.0, 667.0), egui::vec2(533.0, 400.0)] {
        let mut app = PdfxiApp::new();
        app.open_document(&fixture("../../fixtures/minimal.pdf"));
        app.active_rail = RailItem::Pages;
        app.tools_open = true;
        let mut harness = Harness::builder()
            .with_size(size)
            .with_step_dt(1.0 / 60.0)
            .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), app);
        harness.run_steps(30);
        harness.get_by_label("Search tools");
        assert_eq!(
            unnamed(&harness),
            Vec::<String>::new(),
            "drawer at {size:?}"
        );

        harness.state_mut().tools_open = false;
        harness.run_steps(2);
        harness.get_by_label("Closing panel");
        assert_eq!(
            unnamed(&harness),
            Vec::<String>::new(),
            "closing drawer at {size:?}"
        );

        let id = harness.state().state().active_tab_id().expect("a tab");
        harness.state_mut().pending_close = Some(PendingClose {
            id,
            title: "minimal.pdf".to_owned(),
        });
        harness.run_steps(4);
        harness.get_by_label("Unsaved changes");
        assert_eq!(
            unnamed(&harness),
            Vec::<String>::new(),
            "question at {size:?}"
        );
    }
}

/// BUG-230 and BUG-231: a page of 49 separate lines opens in the Edit PDF card
/// one line per row, Apply text and the bottom buttons stay in the card, and
/// changing one word leaves every other line where it was.
#[test]
fn editing_one_word_of_a_full_page_keeps_the_lines_and_the_buttons() {
    let mut text = String::from("BT /F1 10 Tf 13 TL 72 720 Td ");
    for line in 1..=49 {
        text.push_str(&format!(
            "(Line {line} keeps the word alpha{line} here) Tj T* "
        ));
    }
    text.push_str("ET");
    let mut document =
        pdfxi_core::Document::from_bytes(selection_fixture_bytes()).expect("parse the fixture");
    let id = document.page(0).expect("page").contents[0];
    document
        .set_object(
            id,
            pdfxi_core::Object::Stream {
                dictionary: pdfxi_core::Dictionary::new(),
                data: text.into_bytes(),
            },
        )
        .expect("page content");
    let bytes = document.save().expect("save the fixture");
    for size in [egui::vec2(800.0, 512.0), egui::vec2(1440.0, 900.0)] {
        let dir = crate::test_scratch::folder("bug230-lines");
        let path = dir.join("lines.pdf");
        std::fs::write(&path, &bytes).expect("write the fixture");
        let mut app = PdfxiApp::new();
        let outcome = app.open_document(&path);
        assert!(matches!(outcome, OpenOutcome::Opened { .. }), "{outcome:?}");
        app.edit.active = true;
        let mut harness = Harness::builder()
            .with_size(size)
            .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), app);
        harness.run_steps(4);
        let y = 720.0 - 19.0 * 13.0 + 2.0;
        assert!(harness.state_mut().begin_text_edit_at(0, 90.0, y));
        harness.run_steps(6);
        let shown = harness.state().edit.edit_text.clone();
        assert_eq!(shown.lines().count(), 49, "{shown}");
        assert!(
            harness.state().edit.edit_text_row.is_none(),
            "the box scrolled to the clicked line"
        );
        // Line 20 of 49 is inside the box, just below Apply text.
        let below = harness.get_by_label("Apply text").rect().bottom();
        let rows = harness
            .get_all_by_role(egui::accesskit::Role::MultilineTextInput)
            .map(|node| node.rect())
            .find(|rect| rect.height() > 400.0)
            .expect("the text box");
        let clicked = rows.top() + rows.height() * 19.5 / 49.0;
        // Only controls of the card, not of the Pages panel behind it.
        let window = harness.get_by_role_and_label(egui::accesskit::Role::Window, "Edit PDF");
        let card = window.rect();
        let end = window
            .get_all_by_role(egui::accesskit::Role::Button)
            .chain(window.get_all_by_role(egui::accesskit::Role::Label))
            .map(|node| node.rect())
            .filter(|rect| rect.top() > below)
            .map(|rect| rect.top())
            .fold(size.y, f32::min);
        assert!(
            clicked > below && clicked < end,
            "the clicked line is at {clicked}, the box is between {below} and {end}"
        );

        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
        assert!(screen.contains_rect(card), "{card:?} at {size:?}");
        for name in ["Apply text", "Done", "Edit text", "Add image"] {
            let found = harness
                .get_all_by_role_and_label(egui::accesskit::Role::Button, name)
                .map(|node| node.rect())
                .any(|rect| card.contains_rect(rect));
            assert!(found, "{name} is not whole inside {card:?} at {size:?}");
        }

        harness.state_mut().edit.edit_text = shown.replace("alpha20 ", "EDITED20 ");
        harness.run_steps(2);
        let apply = harness.get_by_label("Apply text").rect().center();
        quick_click_at(&mut harness, apply);
        harness.run_steps(2);
        let app = harness.state();
        assert_eq!(app.edit.error, None);
        assert_eq!(app.status(), "Edit PDF: text replaced");
        let id = app.state.active_tab_id().expect("a tab");
        let saved = app
            .sessions
            .get(&id)
            .expect("a session")
            .document()
            .save()
            .expect("save");
        let saved = pdfxi_core::Document::from_bytes(saved).expect("reparse");
        let model = pdfxi_edit::text_blocks(&saved, 0).expect("model");
        assert_eq!(model.blocks.len(), 1);
        assert_eq!(
            model.blocks[0].text(),
            shown.replace("alpha20 ", "EDITED20 "),
            "at {size:?}"
        );
        for (index, line) in model.blocks[0].lines.iter().enumerate() {
            let y = model.blocks[0]
                .run(line.run_indices[0])
                .expect("a run")
                .start
                .y;
            let expected = 720.0 - 13.0 * index as f32;
            assert!((y - expected).abs() < 0.05, "line {index} is at {y}");
        }
    }
}

/// Shrinking the window puts Tools beside, not over, the open card (BUG-239).
#[test]
fn shrinking_the_window_keeps_an_open_card_in_front() {
    let mut app = PdfxiApp::new();
    app.open_document(&fixture("../../fixtures/minimal.pdf"));
    app.combine.open = true;
    app.tools_open = true;
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1440.0, 900.0))
        .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), app);
    harness.run_steps(4);
    harness.set_size(egui::vec2(800.0, 512.0));
    harness.run_steps(30);
    let layer_at_the_close_button = |harness: &Harness<'_, PdfxiApp>| {
        let card = harness
            .get_by_role_and_label(egui::accesskit::Role::Window, "Combine Files")
            .rect();
        let tools: egui::Rect = harness
            .ctx
            .data(|data| data.get_temp::<ShellLayoutMetrics>(egui::Id::new(SHELL_METRICS_ID)))
            .and_then(|drawn| drawn.tools_drawer)
            .expect("Tools is a drawer now");
        let both = card.intersect(tools);
        assert!(both.is_positive(), "{card:?} and {tools:?} must overlap");
        harness.ctx.layer_id_at(both.center()).expect("a layer").id
    };
    assert_eq!(
        layer_at_the_close_button(&harness),
        egui::Id::new("Combine Files")
    );
    // Opening Tools by hand brings it to the front, as before.
    for open in [false, true] {
        harness.state_mut().tools_open = open;
        harness.run_steps(30);
    }
    assert_eq!(
        layer_at_the_close_button(&harness),
        egui::Id::new("shell_tools_drawer")
    );
}

/// A one-page PDF with `content`, turned by `rotate`, in Helvetica.
pub(crate) fn turned_page_bytes(content: &str, rotate: u32) -> Vec<u8> {
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 400] /Rotate {rotate} /Resources \
             << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>"
        ),
        format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len()
        ),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
    ];
    pdf_of(&objects)
}

/// A PDF of `objects`, numbered from 1; the first one is the catalog.
fn pdf_of(objects: &[String]) -> Vec<u8> {
    let mut out = String::from("%PDF-1.4\n");
    let mut offsets = Vec::new();
    for (index, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.push_str(&format!("{} 0 obj\n{body}\nendobj\n", index + 1));
    }
    let xref = out.len();
    out.push_str(&format!("xref\n0 {}\n", objects.len() + 1));
    out.push_str("0000000000 65535 f \n");
    for offset in offsets {
        out.push_str(&format!("{offset:010} 00000 n \n"));
    }
    out.push_str(&format!(
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
        objects.len() + 1
    ));
    out.into_bytes()
}

/// The visible characters of the first page of `path`, without spaces.
fn visible_text(path: &std::path::Path) -> String {
    pdfxi_render::PdfiumRenderer::from_bytes(std::fs::read(path).expect("the copy exists"))
        .expect("the copy opens")
        .text_inside(0, &[[-1000.0, -1000.0, 2000.0, 2000.0]])
        .expect("the copy has text")
}

/// BUG-237: dragging over one word marks, highlights and redacts that word
/// and nothing else, on upright and turned pages and for turned text.
#[test]
fn one_selected_word_is_marked_highlighted_and_redacted_alone() {
    let dir = crate::test_scratch::folder("bug237-word");
    // Narrow and wide letters beside each other, kerned pairs and tight lines.
    let lines = [
        "Illicit Willow AVAWARE jigsaw",
        "Millimetre fly WAVY gymnast",
        "Filling Wimmin TAVERN quay",
    ];
    // The direction in which the text runs in the PDF, and where it begins.
    let runs = [
        ("1 0 0 1 40 220", "right"),
        ("0 1 -1 0 180 40", "up"),
        ("0 -1 1 0 200 360", "down"),
        ("-1 0 0 -1 360 180", "left"),
    ];
    for rotate in [0, 90, 180, 270] {
        for (matrix, run) in runs {
            let case = format!("{run} on a page turned by {rotate}");
            let mut content = format!("BT /F1 14 Tf 14.5 TL {matrix} Tm ");
            for line in lines {
                content.push_str(&format!("({line}) Tj T* "));
            }
            content.push_str("ET");
            let path = dir.join(format!("{run}-{rotate}.pdf"));
            std::fs::write(&path, turned_page_bytes(&content, rotate)).expect("fixture");
            for word in ["fly", "WAVY", "gymnast", "Millimetre"] {
                let mut app = PdfxiApp::new();
                app.open_document(&path);
                app.state
                    .set_zoom(Zoom::custom(1.0))
                    .expect("the tab accepts a zoom");
                let mut harness = shell_harness(app);
                harness.run_steps(2);
                let (_, origin, layout, pad_x) = shell_canvas(&harness);
                // The places of the first and the last letter of the word.
                let page = harness.state().text_pages[0].clone();
                let text: String = page.spans().iter().map(|span| span.text.as_str()).collect();
                let boxes: Vec<CanvasRect> = page
                    .spans()
                    .iter()
                    .flat_map(|span| {
                        assert_eq!(span.chars.len(), span.text.chars().count(), "{case}");
                        span.chars.clone()
                    })
                    .collect();
                let start = text[..text.find(word).expect("the word is on the page")]
                    .chars()
                    .count();
                let (first, last) = (boxes[start], boxes[start + word.len() - 1]);
                let state = harness.state();
                let (scroll_x, scroll_y) = (state.scroll_x, state.scroll_y);
                let on_screen = |area: CanvasRect| {
                    let mapped = layout.page_rect_to_canvas(0, area).expect("on the page");
                    egui::Rect::from_min_size(
                        egui::pos2(
                            origin.x + mapped.x - scroll_x + pad_x,
                            origin.y + mapped.y - scroll_y,
                        ),
                        egui::vec2(mapped.width, mapped.height),
                    )
                };
                let (first, last) = (on_screen(first), on_screen(last));
                // Press just inside the outer edge of both letters.
                let along = (last.center() - first.center()).normalized();
                let reach = |area: egui::Rect| {
                    (area.width() * along.x.abs() + area.height() * along.y.abs()) * 0.4
                };
                let from = first.center() - along * reach(first);
                let to = last.center() + along * reach(last);
                drag_primary(&mut harness, from, to);
                harness.run_steps(2);
                let app = harness.state();
                assert_eq!(app.selected_text(), word, "{case}");

                // The mark reaches from the first letter to the last one.
                let quads = app.selection_quads();
                let marks: Vec<CanvasRect> = quads
                    .iter()
                    .flat_map(|(page, rects)| {
                        rects
                            .iter()
                            .map(|rect| app.page_pdf_rect_to_local(*page, *rect).expect("a place"))
                    })
                    .collect();
                let mut drawn = on_screen(marks[0]);
                for mark in &marks[1..] {
                    drawn = drawn.union(on_screen(*mark));
                }
                let wanted = first.union(last);
                for (found, wanted) in [
                    (drawn.min.x, wanted.min.x),
                    (drawn.min.y, wanted.min.y),
                    (drawn.max.x, wanted.max.x),
                    (drawn.max.y, wanted.max.y),
                ] {
                    assert!(
                        (found - wanted).abs() < 1.5,
                        "{case}: {word} is drawn at {drawn:?}, not {wanted:?}"
                    );
                }

                let copy = dir.join(format!("{run}-{rotate}-{word}.pdf"));
                harness
                    .state_mut()
                    .redact_selection_to_path(&copy)
                    .unwrap_or_else(|error| panic!("{case}, {word}: {error}"));
                // PDFium lists the lines of turned text in its own order.
                let kept = visible_text(&copy);
                let wanted = lines.map(|line| line.replace(word, "").replace(' ', ""));
                assert_eq!(kept.len(), wanted.concat().len(), "{case}, {word}: {kept}");
                for line in wanted {
                    assert!(kept.contains(&line), "{case}, {word}: {line} in {kept}");
                }
            }
        }
    }
}

/// BUG-238: a word that also stands elsewhere is refused with a clear reason,
/// and selecting more of the text around it works.
#[test]
fn a_repeated_word_is_refused_in_plain_words() {
    let dir = crate::test_scratch::folder("bug238-repeated");
    let path = dir.join("repeated.pdf");
    let content = "BT /F1 14 Tf 20 TL 40 300 Td (The Zebulon file) Tj T* (Call Zebulon now) Tj ET";
    std::fs::write(&path, turned_page_bytes(content, 0)).expect("fixture");
    let mut app = PdfxiApp::new();
    app.open_document(&path);
    let text: String = app.text_pages[0]
        .spans()
        .iter()
        .map(|span| span.text.as_str())
        .collect();
    let select = |app: &mut PdfxiApp, words: &str| {
        let start = text[..text.find(words).expect("on the page")]
            .chars()
            .count();
        app.selection.drag(
            crate::TextAnchor::new(0, start),
            crate::TextAnchor::new(0, start + words.chars().count()),
        );
    };
    let copy = dir.join("copy.pdf");
    select(&mut app, "Zebulon");
    let error = app
        .redact_selection_to_path(&copy)
        .expect_err("the word is still on the second line");
    assert_eq!(
        error,
        "The same text is still in this document (on page 1), so the copy would not be clean. \
         No file was written. If it is a common word, select more of the text around it."
    );
    assert!(!app.status().contains("Zebulon"), "{}", app.status());
    assert!(!copy.exists());

    select(&mut app, "The Zebulon file");
    app.redact_selection_to_path(&copy)
        .expect("this text stands there once");
    assert_eq!(visible_text(&copy), "CallZebulonnow");
}

/// BUG-238: the message of a pressed button in the Redact card is in view without scrolling,
/// also when the same message comes again after the reader scrolled away.
#[test]
fn the_message_after_redacting_is_in_view() {
    let dir = crate::test_scratch::folder("bug238-in-view");
    let path = dir.join("Report.pdf");
    let content = "BT /F1 14 Tf 20 TL 40 300 Td (The Zebulon file) Tj T* (Call Zebulon now) Tj ET";
    std::fs::write(&path, turned_page_bytes(content, 0)).expect("fixture");
    for size in [
        egui::vec2(1280.0, 800.0),
        egui::vec2(800.0, 512.0),
        egui::vec2(640.0, 760.0),
    ] {
        // "Zebulon" stands there twice, "The Zebulon" once.
        for (start, press, message) in [
            (
                4,
                "Redact current selection",
                "The same text is still in this document",
            ),
            (0, "Redact current selection", "Redacted copy saved to"),
            (0, "Sanitize and save as...", "Sanitized copy saved to"),
        ] {
            let mut app = PdfxiApp::new();
            app.open_document(&path);
            app.selection.drag(
                crate::TextAnchor::new(0, start),
                crate::TextAnchor::new(0, 11),
            );
            app.redact.open = true;
            let mut harness = Harness::builder()
                .with_size(size)
                .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), app);
            harness.run_steps(4);
            for _ in 0..if start == 4 { 2 } else { 1 } {
                harness
                    .get_by_role_and_label(egui::accesskit::Role::Button, press)
                    .click();
                harness.run_steps(40);
                let card = harness
                    .get_by_role_and_label(egui::accesskit::Role::Window, "Redact and sanitize")
                    .rect();
                let button = harness
                    .get_by_role_and_label(
                        egui::accesskit::Role::Button,
                        "Redact current selection",
                    )
                    .rect();
                // The status line repeats the start of a refusal.
                let shown = harness
                    .query_all_by_label_contains(message)
                    .map(|node| node.rect())
                    .any(|found| {
                        card.contains_rect(found)
                            && found.top() > card.top() + 40.0
                            && found.right() <= card.right() - 16.0
                            && found.bottom() <= button.top()
                    });
                assert!(shown, "{message} at {size:?}, card {card:?}");
                harness.get_by_label("Redact selection").scroll_to_me();
                harness.run_steps(40);
            }
        }
    }
}

/// BUG-237: Find marks the letters it found, not a share of the line.
#[test]
fn find_marks_the_letters_it_found() {
    let dir = crate::test_scratch::folder("bug237-find");
    let path = dir.join("find.pdf");
    let content = "BT /F1 14 Tf 40 300 Td (WWWWWW illi mmmmmm) Tj ET";
    std::fs::write(&path, turned_page_bytes(content, 0)).expect("fixture");
    let mut app = PdfxiApp::new();
    app.open_document(&path);
    let hit = FindMatch::new(0, 7, 11, "illi");
    let area = match_rect(&hit, &app.text_pages).expect("a place");
    // Helvetica: W is 0.944 wide, a space 0.278, i and l 0.222.
    let left = 40.0 + (6.0 * 0.944 + 0.278) * 14.0;
    assert!((area.x - left).abs() < 0.5, "{area:?} starts at {left}");
    assert!((area.width - 4.0 * 0.222 * 14.0).abs() < 0.5, "{area:?}");
}

/// The letters of the copy after selecting `word` in `content` and redacting.
fn after_redacting(name: &str, content: &str, word: &str) -> (String, String) {
    let dir = crate::test_scratch::folder(&format!("bug237-{name}"));
    let path = dir.join("source.pdf");
    std::fs::write(&path, turned_page_bytes(content, 0)).expect("fixture");
    let mut app = PdfxiApp::new();
    app.open_document(&path);
    let text: String = app.text_pages[0]
        .spans()
        .iter()
        .map(|span| span.text.as_str())
        .collect();
    let start = text[..text
        .find(word)
        .unwrap_or_else(|| panic!("{name}: {word} in {text}"))]
        .chars()
        .count();
    app.selection.drag(
        crate::TextAnchor::new(0, start),
        crate::TextAnchor::new(0, start + word.chars().count()),
    );
    let copy = dir.join("copy.pdf");
    app.redact_selection_to_path(&copy)
        .unwrap_or_else(|error| panic!("{name}: {error}"));
    let mut left: Vec<char> = visible_text(&copy).chars().collect();
    left.sort_unstable();
    (left.into_iter().collect(), app.status().to_owned())
}

/// BUG-237: slanted text, overlapping lines, raised letters, repeated drawing
/// and ligatures lose the selected letters and no others.
#[test]
fn letters_are_told_apart_where_their_boxes_overlap() {
    let sorted = |text: &str| {
        let mut chars: Vec<char> = text.chars().filter(|char| *char != ' ').collect();
        chars.sort_unstable();
        chars.into_iter().collect::<String>()
    };
    let slanted = |degrees: f64| {
        let (sine, cosine) = degrees.to_radians().sin_cos();
        format!(
            "BT /F1 14 Tf {cosine} {sine} {} {cosine} 120 120 Tm (Axqz WAVY Tex) Tj ET",
            -sine
        )
    };
    for (name, content, word, kept) in [
        ("slant20", slanted(20.0), "xqz", "A WAVY Tex"),
        ("slant45", slanted(45.0), "WAVY", "Axqz Tex"),
        ("slant45b", slanted(45.0), "xq", "Az WAVY Tex"),
        ("slant70", slanted(70.0), "qz", "Ax WAVY Tex"),
        (
            "skewed",
            "BT /F1 14 Tf 1 0 0.6 1 60 200 Tm (Axqz WAVY Tex) Tj ET".to_owned(),
            "WAVY",
            "Axqz Tex",
        ),
        (
            "tight",
            "BT /F1 14 Tf 5 TL 40 300 Td (Agypq) Tj T* (SELECTME) Tj T* (Thmdk) Tj ET".to_owned(),
            "SELECTME",
            "AgypqThmdk",
        ),
        (
            "raised",
            "BT /F1 14 Tf 40 300 Td (x) Tj 6 Ts (q7j) Tj 0 Ts (yz) Tj ET".to_owned(),
            "7j",
            "xqyz",
        ),
        (
            "kerned",
            "BT /F1 14 Tf 40 300 Td [(A) 300 (Vj) 300 (AT) -200 (o)] TJ ET".to_owned(),
            "Vj",
            "AATo",
        ),
    ] {
        let (left, status) = after_redacting(name, &content, word);
        assert_eq!(left, sorted(kept), "{name}");
        assert!(!status.contains("more letter"), "{name}: {status}");
    }
    // Bold text drawn as two shifted copies: both go.
    let bold = "BT /F1 14 Tf 40 300 Td (one two) Tj ET BT /F1 14 Tf 40.3 300 Td (one two) Tj ET";
    let (left, _) = after_redacting("bold", bold, "two");
    assert!(!left.contains(['t', 'w']), "{left}");
    assert!(left.contains('n'), "{left}");
    // One glyph for "fi": the whole glyph goes and the status says so.
    let ligature = "BT /F1 14 Tf 40 300 Td (a\\256bq) Tj ET";
    let (left, _) = after_redacting("ligature", ligature, "fi");
    assert_eq!(left, "abq");
    let (left, status) = after_redacting("half-ligature", ligature, "ibq");
    assert_eq!(left, "a");
    assert!(status.contains("1 more letter(s) were removed"), "{status}");
}

/// BUG-237: on a scanned page every pixel of the selected word goes, and the
/// words beside it stay.
#[test]
fn a_scanned_word_loses_all_its_pixels() {
    let dir = crate::test_scratch::folder("bug237-scan");
    let path = dir.join("scan.pdf");
    // A grey picture 400 x 40 points large, at 144 dpi, under invisible text.
    let content = format!(
        "q 400 0 0 40 0 285 cm BI /W 800 /H 80 /BPC 8 /CS /G ID {} EI Q \\
         BT 3 Tr /F1 14 Tf 40 300 Td (Before Zebulon after) Tj ET",
        "U".repeat(800 * 80)
    );
    std::fs::write(&path, turned_page_bytes(&content, 0)).expect("fixture");
    let mut app = PdfxiApp::new();
    app.open_document(&path);
    let span = app.text_pages[0].spans()[0].clone();
    assert_eq!(span.text, "Before Zebulon after");
    app.selection
        .drag(crate::TextAnchor::new(0, 7), crate::TextAnchor::new(0, 14));
    let copy = dir.join("copy.pdf");
    app.redact_selection_to_path(&copy).expect("redacted");
    assert_eq!(visible_text(&copy), "Beforeafter");
    assert!(
        app.status().contains("A picture under the words"),
        "{}",
        app.status()
    );
    let scale = 4.0;
    let picture = pdfxi_render::PdfiumRenderer::from_bytes(std::fs::read(&copy).expect("copy"))
        .expect("the copy opens")
        .render_page(
            pdfxi_render::PageIndex::new(0),
            scale,
            &pdfxi_render::CancellationToken::new(),
            &mut |_| {},
        )
        .expect("the copy draws");
    let grey = |x: f32, y: f32| {
        let at = (y * scale) as usize * picture.width() as usize + (x * scale) as usize;
        picture.pixels()[at * 4].abs_diff(b'U') < 8
    };
    for (index, area) in span.chars.iter().enumerate() {
        let (right, bottom) = (area.x + area.width, area.y + area.height);
        let (x, y) = (area.x + area.width / 2.0, area.y + area.height / 2.0);
        if (7..14).contains(&index) {
            // The whole box, its edges and corners included.
            for (x, y) in [
                (x, y),
                (area.x + 0.1, area.y + 0.1),
                (right - 0.1, area.y + 0.1),
                (area.x + 0.1, bottom - 0.1),
                (right - 0.1, bottom - 0.1),
            ] {
                assert!(!grey(x, y), "letter {index} is still there at {x}, {y}");
            }
        } else {
            assert!(grey(x, y), "letter {index} must stay");
        }
    }
    let first = span.chars[7];
    assert!(
        grey(first.x + 5.0, first.y - 2.0),
        "the picture above stays"
    );
}

fn stream_object(entries: &str, content: &str) -> String {
    format!(
        "<< {entries} /Length {} >>\nstream\n{content}\nendstream",
        content.len()
    )
}

/// Open `bytes`, select `word` on the first page and redact it.
fn redact_word(
    name: &str,
    bytes: &[u8],
    word: &str,
) -> (PdfxiApp, std::path::PathBuf, Result<(), String>) {
    let dir = crate::test_scratch::folder(&format!("bug237-{name}"));
    let path = dir.join("source.pdf");
    std::fs::write(&path, bytes).expect("fixture");
    let mut app = PdfxiApp::new();
    app.open_document(&path);
    let text: String = app.text_pages[0]
        .spans()
        .iter()
        .map(|span| span.text.as_str())
        .collect();
    let start = text
        .find(word)
        .unwrap_or_else(|| panic!("{name}: {word} in {text}"));
    let start = text[..start].chars().count();
    app.selection.drag(
        crate::TextAnchor::new(0, start),
        crate::TextAnchor::new(0, start + word.chars().count()),
    );
    let copy = dir.join("copy.pdf");
    let result = app.redact_selection_to_path(&copy).map(|_| ());
    (app, copy, result)
}

/// The letters on `page` of the file at `path`.
fn letters_on(path: &std::path::Path, page: usize) -> String {
    pdfxi_render::PdfiumRenderer::from_bytes(std::fs::read(path).expect("the copy exists"))
        .expect("the copy opens")
        .text_inside(page, &[[-1000.0, -1000.0, 2000.0, 2000.0]])
        .expect("the copy has text")
}

/// BUG-237: letter widths stored as a separate object are read, and vertical
/// text, which the redaction does not follow, goes as a whole.
#[test]
fn two_byte_fonts_are_redacted_exactly_or_as_a_whole() {
    let map = "/CIDInit /ProcSet findresource begin begincmap /CMapName /X def \
               1 begincodespacerange <0000> <FFFF> endcodespacerange \
               1 beginbfrange <0041> <005A> <0041> endbfrange endcmap end";
    let font = |encoding: &str| {
        pdf_of(&[
            "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 400] /Resources << /Font << /F1 5 \
             0 R >> >> /Contents 4 0 R >>"
                .to_owned(),
            stream_object(
                "",
                "BT /F1 10 Tf 100 100 Td <00410042004300440045> Tj ET \
                 BT /F1 10 Tf 130 100 Td <0046004F004F> Tj ET",
            ),
            format!(
                "<< /Type /Font /Subtype /Type0 /BaseFont /Arial /Encoding /{encoding} \
                 /DescendantFonts [6 0 R] /ToUnicode 8 0 R >>"
            ),
            "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /Arial /CIDSystemInfo << /Registry \
             (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor 9 0 R /DW 1000 /W 7 0 \
             R >>"
                .to_owned(),
            "[65 [500 500 500 500 500] 70 [500] 79 [500 500]]".to_owned(),
            stream_object("", map),
            "<< /Type /FontDescriptor /FontName /Arial /Flags 32 /FontBBox [0 -200 1000 900] \
             /ItalicAngle 0 /Ascent 900 /Descent -200 /CapHeight 700 /StemV 80 >>"
                .to_owned(),
        ])
    };
    let (app, copy, result) = redact_word("cid", &font("Identity-H"), "ABCDE");
    result.expect("the widths are known");
    assert_eq!(letters_on(&copy, 0), "FOO");
    assert!(!app.status().contains("more letter"), "{}", app.status());

    // Vertical text is not followed letter by letter, so all of it goes.
    let (app, copy, result) = redact_word("vertical", &font("Identity-V"), "ABC");
    result.expect("the whole piece can go");
    assert_eq!(letters_on(&copy, 0), "FOO");
    assert!(
        app.status().contains("2 more letter(s) were removed"),
        "{}",
        app.status()
    );
}

/// BUG-237: content that several pages share never carries text to another
/// page, and a change on another page is reported.
#[test]
fn shared_page_content_is_kept_or_reported() {
    let font = "/Font << /F1 7 0 R >>";
    let page = |contents: &str, more: &str| {
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 400] /Resources << {font} {more} >> \
             /Contents {contents} >>"
        )
    };
    let start = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>".to_owned(),
    ];
    let helvetica = "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned();
    // Both pages begin and end with the same small streams.
    let wrapped = pdf_of(&[
        start[0].clone(),
        start[1].clone(),
        page("[5 0 R 6 0 R 8 0 R]", ""),
        page("[5 0 R 9 0 R 8 0 R]", ""),
        stream_object("", "q"),
        stream_object("", "BT /F1 14 Tf 40 300 Td (Before Zebulon) Tj ET"),
        helvetica.clone(),
        stream_object("", "Q"),
        stream_object("", "BT /F1 14 Tf 40 300 Td (Second page) Tj ET"),
    ]);
    let (app, copy, result) = redact_word("wrapped", &wrapped, "Zebulon");
    result.expect("redacted");
    assert_eq!(letters_on(&copy, 0), "Before");
    assert_eq!(letters_on(&copy, 1), "Secondpage");
    assert!(!app.status().contains("Page(s) 2"), "{}", app.status());

    // Both pages draw the same form, inside another one on the second page.
    let form = |more: &str, content: &str| {
        stream_object(
            &format!(
                "/Type /XObject /Subtype /Form /BBox [0 0 400 400] /Resources << {font} {more} >>"
            ),
            content,
        )
    };
    let shared = pdf_of(&[
        start[0].clone(),
        start[1].clone(),
        page("5 0 R", "/XObject << /X 6 0 R >>"),
        page("5 0 R", "/XObject << /X 8 0 R >>"),
        stream_object("", "/X Do"),
        form("", "BT /F1 14 Tf 40 300 Td (Before Zebulon) Tj ET"),
        helvetica,
        form("/XObject << /Y 6 0 R >>", "/Y Do"),
    ]);
    let (app, copy, result) = redact_word("form", &shared, "Zebulon");
    result.expect("redacted");
    assert_eq!(letters_on(&copy, 0), "Before");
    assert_eq!(letters_on(&copy, 1), "Before");
    assert!(
        app.status().contains("Page(s) 2 may have changed too"),
        "{}",
        app.status()
    );
}

/// BUG-237: a tagged PDF gives readers another text for some letters. They go
/// together, with that text, and the rest of the page stays.
#[test]
fn replacement_text_goes_with_its_letters() {
    for (name, hidden) in [
        ("tagged", "/ActualText (Hello Zebulon)"),
        (
            "tagged16",
            "/MCID 3 /ActualText <FEFF00480065006C006C006F0020005A006500620075006C006F006E>",
        ),
    ] {
        let content = format!(
            "/Span << {hidden} >> BDC BT /F1 12 Tf 72 300 Td (Hello Zebu) Tj (lon) Tj ET EMC \\
             BT /F1 12 Tf 150 300 Td (beside) Tj ET BT /F1 12 Tf 72 280 Td (Next line) Tj ET"
        );
        let (app, copy, result) = redact_word(name, &turned_page_bytes(&content, 0), "Zebulon");
        result.unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(letters_on(&copy, 0), "besideNextline", "{name}");
        assert!(
            app.status().contains("5 more letter(s) were removed"),
            "{name}: {}",
            app.status()
        );
        let bytes = std::fs::read(&copy).expect("copy");
        let left = String::from_utf8_lossy(&bytes);
        assert!(!left.contains("ActualText"), "{name}");
        assert_eq!(left.contains("/MCID 3"), name == "tagged16");
    }
}

/// BUG-237: this font names its letters itself, so their widths are not known
/// here. The whole piece of text goes, and the message says so. The page also
/// lists its content stream twice.
#[test]
fn text_with_unknown_widths_is_removed_as_a_whole() {
    let bytes = pdf_of(&[
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 400] /Resources << /Font << /F1 5 0 R \
         >> >> /Contents [4 0 R 4 0 R] >>"
            .to_owned(),
        stream_object(
            "",
            "BT /F1 12 Tf 100 100 Td (ABCD) Tj ET BT /F1 12 Tf 100 80 Td (FOO) Tj ET",
        ),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding << /Type /Encoding \
         /Differences [65 /W /i /M /l] >> >>"
            .to_owned(),
    ]);
    let (app, copy, result) = redact_word("codes", &bytes, "iM");
    result.expect("the whole piece can go");
    let left = letters_on(&copy, 0);
    assert!(left.contains("FOO"), "{left}");
    assert!(!left.contains(['W', 'i', 'M', 'l']), "{left}");
    assert!(
        app.status().contains("2 more letter(s) were removed"),
        "{}",
        app.status()
    );
}

/// BUG-237: words kept for screen readers are found, whatever their encoding
/// and wherever they are stored.
#[test]
fn a_word_left_for_screen_readers_is_refused() {
    let word = "<FEFF005A006500620075006C006F006E>";
    let form = "/Type /XObject /Subtype /Form /BBox [0 0 9 9]";
    let figure = format!("/Span << /ActualText {word} /MCID 1 >> BDC 9 9 9 9 re f EMC");
    for (name, alt, sixth, before) in [
        ("alt", word, "null".to_owned(), ""),
        ("alt-object", "6 0 R", word.to_owned(), ""),
        ("figure", "(none)", "null".to_owned(), figure.as_str()),
        (
            "form-figure",
            "(none)",
            stream_object(form, &figure),
            "/X Do",
        ),
        (
            "coded-figure",
            "(none)",
            stream_object(
                &format!("{form} /Filter [/ASCIIHexDecode]"),
                &figure
                    .bytes()
                    .map(|byte| format!("{byte:02X}"))
                    .chain([">".to_owned()])
                    .collect::<String>(),
            ),
            "/X Do",
        ),
        (
            "shading-form",
            "(none)",
            stream_object(&format!("{form} /ShadingType 4"), &figure),
            "/X Do",
        ),
        (
            "unreadable-shading-form",
            "(none)",
            stream_object(
                &format!("{form} /ShadingType 4 /BitsPerCoordinate 8"),
                "(open",
            ),
            "/X Do",
        ),
        (
            "unreadable",
            "(none)",
            stream_object(&format!("{form} /Filter /LZWDecode"), "x"),
            "/X Do",
        ),
    ] {
        let bytes = pdf_of(&[
            format!(
                "<< /Type /Catalog /Pages 2 0 R /StructTreeRoot << /K [<< /S /P /Alt {alt} >>] >> \
                 >>"
            ),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 400] /Resources << /Font << /F1 \
                 5 0 R >> {} >> /Contents 4 0 R >>",
                if before == "/X Do" {
                    "/XObject << /X 6 0 R >>"
                } else {
                    ""
                }
            ),
            stream_object(
                "",
                &format!("{before} BT /F1 12 Tf 40 300 Td (Call Zebulon) Tj ET"),
            ),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
            sixth,
        ]);
        let (_, copy, result) = redact_word(name, &bytes, "Zebulon");
        let error = result.expect_err(name);
        let reason = if name.starts_with("unreadable") {
            "a part of the file that cannot be read"
        } else {
            "hidden text for screen readers"
        };
        assert!(error.contains(reason), "{name}: {error}");
        assert!(!copy.exists());
    }
}

/// BUG-237: a page that uses the changed form only in a comment is named.
#[test]
fn a_shared_form_in_a_comment_is_reported() {
    let page = |more: &str| {
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 400] /Resources << /Font << /F1 6 0 \
             R >> >> {more} >>"
        )
    };
    let bytes = pdf_of(&[
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R 8 0 R] /Count 3 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 400] /Resources << /XObject << /X 5 0 R \
         >> >> /Contents 7 0 R >>"
            .to_owned(),
        page("/Annots [<< /Type /Annot /Subtype /Stamp /Rect [0 0 400 400] /AP << /N 5 0 R >> >>]"),
        stream_object(
            "/Type /XObject /Subtype /Form /BBox [0 0 400 400] /Resources << /Font << /F1 6 0 R \
             >> >>",
            "BT /F1 14 Tf 40 300 Td (Before Zebulon) Tj ET",
        ),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
        stream_object("", "/X Do"),
        page(""),
    ]);
    let (app, _, result) = redact_word("comment-form", &bytes, "Zebulon");
    result.expect("redacted");
    assert!(
        app.status().contains("Page(s) 2 may have changed too"),
        "{}",
        app.status()
    );
}

/// BUG-240: removing a form field keeps the font it shares with the page.
#[test]
fn removing_a_field_keeps_the_font_it_shares() {
    let bytes = pdf_of(&[
        "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [6 0 R] >> >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 400] /Resources << /Font << /F1 5 0 R \
         >> >> /Contents 4 0 R /Annots [6 0 R] >>"
            .to_owned(),
        stream_object("", "BT /F1 14 Tf 40 300 Td (Before Zebulon after) Tj ET"),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (name) /Rect [100 298 130 312] /AP << /N 7 \
         0 R >> >>"
            .to_owned(),
        stream_object(
            "/Type /XObject /Subtype /Form /BBox [0 0 30 14] /Resources << /Font << /F1 5 0 R >> \
             >>",
            "BT /F1 9 Tf 2 2 Td (Secretvalue) Tj ET",
        ),
    ]);
    let (_, copy, result) = redact_word("field-font", &bytes, "Zebulon");
    result.expect("redacted");
    assert_eq!(letters_on(&copy, 0), "Beforeafter");
    let saved = std::fs::read(&copy).expect("copy");
    let saved = String::from_utf8_lossy(&saved);
    assert!(saved.contains("/Helvetica"), "the font is still there");
    assert!(
        !saved.contains("Secretvalue"),
        "the field's picture is gone"
    );
}

/// BUG-240: a stamp on two pages goes only from the redacted place.
#[test]
fn removing_a_stamp_keeps_the_same_stamp_on_another_page() {
    let page = |contents: &str, stamp: u32| {
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 400] /Resources << /Font << /F1 5 0 \
             R >> >> /Contents {contents} /Annots [{stamp} 0 R] >>"
        )
    };
    let stamp = || {
        "<< /Type /Annot /Subtype /Stamp /Rect [95 298 140 312] /AP << /N 9 0 R >> >>".to_owned()
    };
    let bytes = pdf_of(&[
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>".to_owned(),
        page("6 0 R", 7),
        page("10 0 R", 8),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
        stream_object("", "BT /F1 14 Tf 40 300 Td (Before Zebulon after) Tj ET"),
        stamp(),
        stamp(),
        stream_object(
            "/Type /XObject /Subtype /Form /BBox [0 0 45 14]",
            "0 0 45 14 re S",
        ),
        stream_object("", "BT /F1 14 Tf 40 200 Td (Second page) Tj ET"),
    ]);
    let (_, copy, result) = redact_word("stamp", &bytes, "Zebulon");
    result.expect("redacted");
    let saved = std::fs::read(&copy).expect("copy");
    let saved = String::from_utf8_lossy(&saved);
    assert_eq!(saved.matches("/Stamp").count(), 1);
    assert!(saved.contains("0 0 45 14 re S"), "page 2 still draws it");
}

/// BUG-240: a drawing in the resources all form fields share stays, because
/// another field may draw it without naming it itself.
#[test]
fn removing_a_field_keeps_a_drawing_all_fields_share() {
    let field = |appearance: u32, name: &str| {
        format!(
            "<< /Type /Annot /Subtype /Widget /FT /Tx /T ({name}) /Rect [95 298 140 312] /AP << \
             /N {appearance} 0 R >> >>"
        )
    };
    let page = |contents: u32, field: u32| {
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 400] /Resources << /Font << /F1 5 0 \
             R >> >> /Contents {contents} 0 R /Annots [{field} 0 R] >>"
        )
    };
    let form = "/Type /XObject /Subtype /Form /BBox [0 0 45 14]";
    let bytes = pdf_of(&[
        "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [7 0 R 8 0 R] /DR << /XObject << \
         /Logo 11 0 R >> >> >> >>"
            .to_owned(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>".to_owned(),
        page(6, 7),
        page(12, 8),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
        stream_object("", "BT /F1 14 Tf 40 300 Td (Before Zebulon after) Tj ET"),
        field(9, "one"),
        field(10, "two"),
        stream_object(
            &format!("{form} /Resources << /XObject << /Logo 11 0 R >> >>"),
            "/Logo Do",
        ),
        stream_object(form, "/Logo Do"),
        stream_object(form, "0 0 45 14 re S"),
        stream_object("", "BT /F1 14 Tf 40 200 Td (Second page) Tj ET"),
    ]);
    let (_, copy, result) = redact_word("field-logo", &bytes, "Zebulon");
    result.expect("redacted");
    let saved = std::fs::read(&copy).expect("copy");
    let saved = String::from_utf8_lossy(&saved);
    assert_eq!(saved.matches("/Widget").count(), 1);
    assert!(saved.contains("0 0 45 14 re S"), "the other field draws it");
}

/// BUG-240: a page may give a drawing any name, also one that means something
/// else in a comment.
#[test]
fn removing_a_stamp_keeps_a_drawing_with_the_name_p() {
    let page = |resources: &str, contents: u32, more: &str| {
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 400] /Resources << /Font << /F1 5 0 \
             R >> {resources} >> /Contents {contents} 0 R {more} >>"
        )
    };
    let form = "/Type /XObject /Subtype /Form /BBox [0 0 45 14]";
    let bytes = pdf_of(&[
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>".to_owned(),
        page("", 6, "/Annots [7 0 R]"),
        page("/XObject << /P 8 0 R >>", 9, ""),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
        stream_object("", "BT /F1 14 Tf 40 300 Td (Before Zebulon after) Tj ET"),
        "<< /Type /Annot /Subtype /Stamp /Rect [95 298 140 312] /AP << /N 10 0 R >> >>".to_owned(),
        stream_object(form, "0 0 45 14 re S"),
        stream_object("", "/P Do BT /F1 14 Tf 40 200 Td (Second page) Tj ET"),
        stream_object(
            &format!("{form} /Resources << /XObject << /Logo 8 0 R >> >>"),
            "/Logo Do",
        ),
    ]);
    let (_, copy, result) = redact_word("stamp-p", &bytes, "Zebulon");
    result.expect("redacted");
    let saved = std::fs::read(&copy).expect("copy");
    let saved = String::from_utf8_lossy(&saved);
    assert!(!saved.contains("/Logo Do"), "the stamp is gone");
    assert!(saved.contains("0 0 45 14 re S"), "page 2 still draws it");
}

/// BUG-237: the numbers of a shading are no drawing operators, so a shading
/// does not stop a redaction.
#[test]
fn a_shading_does_not_stop_a_redaction() {
    for kind in ["", "/Type /Shading"] {
        let bytes = pdf_of(&[
            "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 400] /Resources << /Font << /F1 5 0 \
             R >> /Shading << /S1 6 0 R >> >> /Contents 4 0 R >>"
                .to_owned(),
            stream_object(
                "",
                "/S1 sh BT /F1 14 Tf 40 300 Td (Before Zebulon after) Tj ET",
            ),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
            // One triangle; its first number reads as an open bracket.
            stream_object(
                &format!(
                    "{kind} /ShadingType 4 /BBox [0 0 100 100] /ColorSpace /DeviceRGB \
                     /BitsPerCoordinate 8 /BitsPerComponent 8 /BitsPerFlag 8 /Decode [0 100 0 100 \
                     0 1 0 1 0 1]"
                ),
                "\0(2~\0\0\u{1}<F~\0\0\u{2}PZ~\0\0",
            ),
        ]);
        let (_, copy, result) = redact_word("shading", &bytes, "Zebulon");
        result.unwrap_or_else(|error| panic!("{kind}: {error}"));
        assert_eq!(letters_on(&copy, 0), "Beforeafter");
    }
}
