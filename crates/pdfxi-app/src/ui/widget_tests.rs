//! Widget-level tests for the modals and tool cards the review exercised.
//!
//! These tests render the real `egui` widgets through AccessKit instead of
//! dispatching `AppCommand` directly, so a dropped pending state or an
//! unreachable button fails here.

use super::*;

use super::shell::session::{PendingClose, SaveConflict};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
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
    harness.get_by_label("This document is encrypted. Enter its open password.");
    harness.get_by_label("Open").click();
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

/// BUG-015: at 1600x1000 the Sign card was about 1007 points tall, so its top
/// instruction text and the bottom Close row fell outside the window and there
/// was no scroll area. The body now scrolls inside a screen-bounded height and
/// the Close row is pinned below the scroll area.
#[test]
fn sign_card_fits_inside_a_1600x1000_window() {
    let mut app = PdfxiApp::new();
    app.signing.open = true;

    let mut harness = Harness::builder()
        .with_size(egui::vec2(1600.0, 1000.0))
        .build_state(|ctx, app| app.signing_dialog_ui(ctx), app);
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

    let mut harness = Harness::builder()
        .with_size(egui::vec2(1600.0, 1000.0))
        .build_state(|ctx, app| app.signing_dialog_ui(ctx), app);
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
