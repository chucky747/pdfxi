//! Find on a document whose text is still being read (BUG-208, BUG-209).

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

use crate::settings::ThemePreference;
use crate::ui::{AppCommand, PdfxiApp};

/// Write a PDF with `count` pages; only the last page says "lantern".
fn long_document(name: &str, count: usize) -> std::path::PathBuf {
    let kids: String = (0..count)
        .map(|page| format!("{} 0 R ", 4 + page * 2))
        .collect();
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        format!("<< /Type /Pages /Count {count} /Kids [{kids}] >>"),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
    ];
    for page in 0..count {
        let word = if page + 1 == count {
            "lantern"
        } else {
            "plain"
        };
        let text = format!("BT /F1 24 Tf 72 700 Td ({word} text) Tj ET");
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] \
             /Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R >>",
            5 + page * 2
        ));
        objects.push(format!(
            "<< /Length {} >>\nstream\n{text}\nendstream",
            text.len()
        ));
    }
    let mut pdf = "%PDF-1.4\n".to_owned();
    let mut offsets = Vec::new();
    for (index, body) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.push_str(&format!("{} 0 obj\n{body}\nendobj\n", index + 1));
    }
    let start = pdf.len();
    pdf.push_str(&format!(
        "xref\n0 {}\n0000000000 65535 f \n",
        objects.len() + 1
    ));
    for offset in offsets {
        pdf.push_str(&format!("{offset:010} 00000 n \n"));
    }
    pdf.push_str(&format!(
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{start}\n%%EOF\n",
        objects.len() + 1
    ));
    let path = crate::test_scratch::file(name);
    std::fs::write(&path, pdf).expect("write the long document");
    path
}

fn app_searching(name: &str, count: usize, query: &str) -> PdfxiApp {
    let mut app = PdfxiApp::new();
    app.open_document(&long_document(name, count));
    app.dispatch(AppCommand::OpenFind, None);
    app.dispatch(AppCommand::SetFindQuery(query.to_owned()), None);
    app
}

/// BUG-208: nothing sounds final while pages are unread, and an idle viewer
/// reads the rest by itself.
#[test]
fn find_says_searching_until_every_page_was_read() {
    for (query, last) in [("lantern", "1 of 1"), ("absent", "No matches")] {
        // Building the harness already draws until nothing asks for a frame,
        // so the document is opened afterwards.
        let mut harness = Harness::builder()
            .with_size(egui::vec2(1000.0, 700.0))
            .with_max_steps(400)
            .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), PdfxiApp::new());
        *harness.state_mut() = app_searching("find-long.pdf", 200, query);
        harness.run_steps(3);
        harness.get_by_label("Searching\u{2026}");
        harness.state_mut().dispatch(AppCommand::FindNext, None);
        assert_eq!(harness.state().status, "Searching\u{2026}");
        // `run` draws only while the viewer asks for another frame.
        harness.run();
        assert!(harness.state().pending_text_pages.is_empty(), "all read");
        // The Find bar and the status line both show it.
        assert_eq!(harness.query_all_by_label(last).count(), 2, "{last}");
        assert_eq!(harness.state().status, last, "the status line follows");
    }
}

/// BUG-208: the result can be read and Close reached in every window size.
#[test]
fn the_find_bar_fits_every_window_width() {
    for (width, height) in [
        (533.0, 267.0),
        (640.0, 480.0),
        (800.0, 400.0),
        (915.0, 600.0),
        (917.0, 600.0),
        (1200.0, 800.0),
    ] {
        let mut app = app_searching("find-width.pdf", 60, "text");
        app.pending_text_pages.clear();
        app.find.set_progress(100, 0);
        let summary = app.find.match_summary();
        assert_eq!(summary, "1 of 8, searching\u{2026}");
        let mut harness = Harness::builder()
            .with_size(egui::vec2(width, height))
            .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), app);
        harness.run_steps(4);
        let mut right = 0.0;
        for name in [
            "Find text",
            "Match case",
            "Whole word",
            "Previous",
            "Next",
            summary.as_str(),
            "Close find",
        ] {
            let rect = harness.get_by_label(name).rect();
            assert!(rect.left() >= right, "{name} {rect:?} at {width}");
            right = rect.right();
        }
        assert!(right <= width, "Close ends at {right} of {width}");
        let font = egui::TextStyle::Body.resolve(&harness.ctx.style());
        let needed = harness
            .ctx
            .debug_painter()
            .layout_no_wrap(summary.clone(), font, egui::Color32::WHITE)
            .size()
            .x;
        let shown = harness.get_by_label(&summary).rect().width();
        assert!(shown + 1.0 >= needed, "{shown} of {needed} at {width}");
        harness.get_by_label("Match case").click();
        harness.run_steps(2);
        assert!(harness.state().find_case, "the option works at {width}");
        harness.get_by_label("Close find").click();
        harness.run_steps(2);
        assert!(!harness.state().find_open, "Close works at {width}");
    }
}

/// BUG-209: reading 200 pages visits every page once, or twice with a query.
#[test]
fn reading_a_long_document_visits_every_page_once() {
    for (query, limit) in [("", 200), ("text", 408)] {
        let mut app = app_searching("find-work.pdf", 200, query);
        let mut found = Vec::new();
        while !app.pending_text_pages.is_empty() {
            app.pump_text_extraction();
            found.push(app.find_state().match_count());
        }
        assert_eq!(app.text_pages.len(), 200);
        assert!(
            app.find.work <= limit,
            "{query:?}: {} page visits for 200 pages",
            app.find.work
        );
        if !query.is_empty() {
            assert_eq!(app.find_state().match_count(), 200);
            assert!(found.is_sorted(), "matches only grow: {found:?}");
        }
    }
}

/// Pictures for the review; set `PDFXI_FIND_SHOTS` to a folder.
#[test]
fn find_pictures() {
    use crate::ui::shell::shots::{draw_with_scale, write_bmp};
    let Some(folder) = std::env::var_os("PDFXI_FIND_SHOTS").map(std::path::PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&folder).expect("pictures");
    for (theme, label) in [
        (ThemePreference::Light, "light"),
        (ThemePreference::Dark, "dark"),
    ] {
        for width in [1200, 640] {
            for state in ["searching", "partial", "unreadable", "print"] {
                let query = if state == "searching" {
                    "lantern"
                } else {
                    "text"
                };
                let mut app = app_searching("find-picture.pdf", 200, query);
                app.set_theme_for_picture(theme);
                if state == "unreadable" {
                    app.pending_text_pages.clear();
                    app.find.set_progress(0, 2);
                }
                if state == "print" {
                    app.close_find();
                    app.dispatch(AppCommand::Print, None);
                }
                let frame = draw_with_scale(
                    &mut app,
                    egui::vec2(width as f32, 760.0),
                    None,
                    1.0,
                    &mut |app, ctx| app.frame_ui(ctx),
                );
                write_bmp(&folder.join(format!("{label}-{width}-{state}.bmp")), &frame);
            }
        }
    }
}

/// Pictures for the review; set `PDFXI_SHORT_SHOTS` to a folder.
#[cfg(feature = "pdfium")]
#[test]
fn short_drawer_pictures() {
    use crate::settings::ThemePreference;
    use crate::ui::shell::shots::{draw_with_scale, write_bmp};
    let Some(folder) = std::env::var_os("PDFXI_SHORT_SHOTS").map(std::path::PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&folder).expect("pictures");
    for (theme, label) in [
        (ThemePreference::Light, "light"),
        (ThemePreference::Dark, "dark"),
    ] {
        for (width, height) in [(533.0, 267.0), (640.0, 760.0), (1200.0, 760.0)] {
            for (state, pages, find) in [
                ("pages", true, false),
                ("pagesfind", true, true),
                ("tools", false, false),
                ("toolsfind", false, true),
            ] {
                let mut app = crate::ui::PdfxiApp::new();
                app.set_theme_for_picture(theme);
                app.open_document(
                    &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                        .join("../../fixtures/multipage-10.pdf"),
                );
                app.active_rail = crate::ui::RailItem::Pages;
                app.pages_drawer_closed = !pages;
                app.tools_open = !pages;
                app.find_open = find;
                let size = egui::vec2(width, height);
                let frame = draw_with_scale(&mut app, size, None, 1.0, &mut |app, ctx| {
                    app.frame_ui(ctx);
                });
                write_bmp(&folder.join(format!("{label}-{width}-{state}.bmp")), &frame);
            }
        }
    }
}
