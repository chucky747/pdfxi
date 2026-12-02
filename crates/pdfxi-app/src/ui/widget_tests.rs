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
        let mut reveal = clip.contains_rect(sign);
        let mut last_top = sign.top();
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
                reveal = true;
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
            if sign_now.top() == last_top && step > 0 {
                // The body reached its end: further wheel events move nothing.
                break;
            }
            last_top = sign_now.top();

            harness.event(egui::Event::PointerMoved(clip_now.center()));
            harness.event(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: egui::vec2(0.0, -1.0),
                modifiers: egui::Modifiers::NONE,
            });
            harness.run();
        }
        assert!(
            reveal,
            "{width}x{height}: the Sign button never scrolled fully into the body viewport"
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
