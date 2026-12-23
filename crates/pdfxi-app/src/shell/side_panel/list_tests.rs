//! The Files, Recent, Starred and Shared lists, through the real window.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};

use super::RailItem;
use crate::ui::PdfxiApp;
use crate::ui::library::{Library, LibraryEntry};

const PDF: &[u8] = include_bytes!("../../../../../fixtures/minimal.pdf");
/// The drawer at the smallest window, and the docked panel.
const SIZES: [(f32, f32); 2] = [(800.0, 512.0), (1280.0, 800.0)];

fn folder(tag: &str, files: usize) -> (PathBuf, Vec<PathBuf>) {
    let dir = crate::test_scratch::folder(tag);
    let paths = (0..files)
        .map(|number| {
            let path = dir.join(format!("doc-{number:02}.pdf"));
            std::fs::write(&path, PDF).expect("document");
            path
        })
        .collect();
    (dir, paths)
}

fn window(mut app: PdfxiApp, rail: RailItem, size: (f32, f32)) -> Harness<'static, PdfxiApp> {
    app.active_rail = rail;
    app.pages_drawer_closed = false;
    let mut harness = Harness::builder()
        .with_size(egui::vec2(size.0, size.1))
        .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), app);
    harness.run_steps(20);
    harness
}

/// Turn the wheel over the panel until its end.
fn wheel(harness: &mut Harness<'_, PdfxiApp>, at: egui::Pos2) {
    harness.event(egui::Event::PointerMoved(at));
    harness.step();
    harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -20_000.0),
        modifiers: egui::Modifiers::NONE,
    });
    harness.run_steps(30);
}

/// Press at a point, as a mouse does: only what is on top there reacts.
fn press(harness: &mut Harness<'_, PdfxiApp>, at: egui::Pos2) {
    harness.event(egui::Event::PointerMoved(at));
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        harness.step();
    }
    harness.run_steps(3);
}

fn library_app(files: &[PathBuf]) -> PdfxiApp {
    let mut app = PdfxiApp::new();
    app.library = Library::new(None);
    app.library_loaded = true;
    app.library_entries = files
        .iter()
        .map(|path| LibraryEntry {
            path: path.clone(),
            title: path
                .file_stem()
                .expect("stem")
                .to_string_lossy()
                .into_owned(),
            modified: None,
        })
        .collect();
    app
}

/// BUG-143: the last rows were below the panel and nothing scrolled.
#[test]
fn the_last_row_of_every_list_can_be_reached_and_used() {
    let (dir, files) = folder("panel-lists", 40);
    for size in SIZES {
        let mut harness = window(library_app(&files), RailItem::Files, size);
        let first = harness.get_by_label("doc-00").rect().center();
        wheel(&mut harness, first);
        let last = harness.get_by_label("doc-39").rect();
        press(&mut harness, last.center());
        let opened = harness
            .state()
            .state
            .active_tab()
            .and_then(|tab| tab.path());
        assert!(
            opened.is_some_and(|path| path.ends_with("doc-39.pdf")),
            "{size:?} {last:?}"
        );

        let mut app = library_app(&[]);
        app.library.record_open(&dir.join("gone.pdf"), "gone", 1);
        for path in &files[..19] {
            let title = path.file_stem().expect("stem").to_string_lossy();
            app.library.record_open(path, &title, 1);
        }
        let mut harness = window(app, RailItem::Recent, size);
        until(&mut harness, |harness| {
            harness.query_by_label("Remove").is_some()
        });
        let first = harness.get_by_label("doc-18").rect().center();
        wheel(&mut harness, first);
        let remove = harness.get_by_label("Remove").rect();
        press(&mut harness, remove.center());
        let recent = harness.state().library.recent();
        assert_eq!(recent.len(), 19, "{size:?} {remove:?}");
        assert!(recent.iter().all(|entry| entry.title != "gone"));

        let mut app = library_app(&[]);
        for path in &files {
            app.library.toggle_star(path).expect("starred");
        }
        let mut harness = window(app, RailItem::Starred, size);
        let first = harness.get_by_label("doc-00.pdf").rect().center();
        wheel(&mut harness, first);
        let last = harness
            .query_all_by_label("Unstar")
            .last()
            .expect("last")
            .rect();
        press(&mut harness, last.center());
        let app = harness.state();
        assert_eq!(app.library.starred().len(), 39, "{size:?} {last:?}");
        assert!(!app.library.is_starred(&files[39]));
    }
    std::fs::remove_dir_all(dir).expect("cleanup");
}

fn until(harness: &mut Harness<'_, PdfxiApp>, done: impl Fn(&Harness<'_, PdfxiApp>) -> bool) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while !done(harness) {
        assert!(std::time::Instant::now() < deadline, "the worker answers");
        std::thread::yield_now();
        harness.step();
    }
}

/// BUG-146: a path that does not answer must not hold up the frame.
#[test]
fn the_recent_list_is_drawn_while_a_file_check_hangs() {
    let gate = Arc::new(Mutex::new(()));
    let checks = Arc::new(AtomicUsize::new(0));
    let blocked = gate.lock().expect("gate");
    let mut app = library_app(&[]);
    for number in 0..20 {
        let name = format!("far-{number:02}");
        app.library
            .record_open(Path::new(&format!("{name}.pdf")), &name, 1);
    }
    app.active_rail = RailItem::Recent;
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        .build_state(
            {
                let (gate, checks) = (Arc::clone(&gate), Arc::clone(&checks));
                let mut hooked = false;
                move |ctx: &egui::Context, app: &mut PdfxiApp| {
                    if !hooked {
                        hooked = true;
                        let (gate, checks) = (Arc::clone(&gate), Arc::clone(&checks));
                        super::super::empty_state::set_missing_checker(ctx, move |path| {
                            checks.fetch_add(1, Ordering::SeqCst);
                            drop(gate.lock());
                            path.ends_with("far-07.pdf")
                        });
                        return;
                    }
                    app.frame_ui(ctx);
                }
            },
            app,
        );
    // These frames return while the check cannot: the test holds its gate.
    harness.run_steps(60);
    let first = harness.get_by_label("far-19").rect().center();
    wheel(&mut harness, first);
    assert!(harness.query_by_label("Remove").is_none(), "not known yet");
    assert!(
        checks.load(Ordering::SeqCst) <= 1,
        "one check, not one a frame"
    );
    drop(blocked);
    until(&mut harness, |harness| {
        harness.query_by_label("Remove").is_some()
    });
    assert!(
        harness
            .get_by_label("Missing: far-07")
            .accesskit_node()
            .is_disabled()
    );
    assert!(
        !harness
            .get_by_label("far-08")
            .accesskit_node()
            .is_disabled()
    );
}

/// A long or wide title ends before its button and is read out in full.
#[test]
fn a_long_title_does_not_run_under_the_button() {
    let mut app = library_app(&[PathBuf::from("wide.pdf")]);
    let title = "WWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWW";
    app.library_entries[0].title = title.to_owned();
    let harness = window(app, RailItem::Files, SIZES[1]);
    let (row, button) = (harness.get_by_label(title), harness.get_by_label("Reveal"));
    assert!(row.rect().right() <= button.rect().left());
}

/// BUG-149: the painted line, not only its words, must fit the footer.
#[test]
fn the_storage_line_fits_the_docked_footer() {
    const MB: u64 = 1024 * 1024;
    for scale in [1.0, 1.5, 2.0] {
        for used in [1023 * MB + 900_000, 12_800 * MB, 999 * 1024 * MB] {
            let mut app = library_app(&[]);
            app.storage_bytes = used;
            app.active_rail = RailItem::Files;
            let mut harness = Harness::builder()
                .with_size(egui::vec2(1280.0, 800.0))
                .with_pixels_per_point(scale)
                .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), app);
            harness.run_steps(3);
            let line = harness.output().shapes.iter().find_map(|clipped| {
                let egui::Shape::Text(text) = &clipped.shape else {
                    return None;
                };
                let painted = &text.galley.job.text;
                painted.starts_with("Library \u{b7}").then(|| {
                    (
                        painted.clone(),
                        text.galley.elided,
                        text.visual_bounding_rect(),
                        clipped.clip_rect,
                    )
                })
            });
            let (text, elided, bounds, clip) = line.expect("the storage line");
            assert!(text.contains("10.0 GB") && !elided, "{text}");
            assert!(
                bounds.right() <= clip.right(),
                "{text}: {bounds:?} in {clip:?}"
            );
            assert!(bounds.width() <= 200.0, "{text}: {bounds:?}");
        }
    }
}

fn shared_app(dir: &Path) -> PdfxiApp {
    let mut app = PdfxiApp::new();
    app.set_shared_folder(Some(dir.to_path_buf()));
    app.open_document(&dir.join("doc-00.pdf"));
    assert!(app.state.active_tab_id().is_some());
    app
}

/// A shared folder whose path takes several lines in the panel.
fn shared_folder(files: usize) -> (PathBuf, PathBuf) {
    let (dir, _) = folder("panel-shared", 0);
    let long = dir.join("Quarterly planning and budget review for the northern region");
    std::fs::create_dir(&long).expect("folder");
    for number in 0..files {
        std::fs::write(long.join(format!("doc-{number:02}.pdf")), PDF).expect("document");
    }
    (dir, long)
}

/// BUG-203: Share and Import fell below the panel once the folder filled.
#[test]
fn the_review_buttons_work_in_a_full_folder() {
    let (dir, long) = shared_folder(14);
    for size in SIZES {
        let mut harness = window(shared_app(&long), RailItem::Shared, size);
        for (label, result) in [
            ("Share review comments", "Shared review comments"),
            ("Import review comments", "No new review comments"),
        ] {
            let button = harness.get_by_label(label).rect();
            assert!(button.height() < 40.0, "{button:?}");
            press(&mut harness, button.center());
            harness.state_mut().finish_review();
            harness.run_steps(2);
            let status = harness.state().status.clone();
            assert!(status.starts_with(result), "{size:?} {button:?}: {status}");
        }
        let title = harness.get_by_label("Shared review").rect().center();
        wheel(&mut harness, title);
        let last = harness
            .get_by(|node| {
                node.label()
                    .is_some_and(|label| label.starts_with("doc-13.pdf"))
            })
            .rect();
        press(&mut harness, last.center());
        let opened = harness
            .state()
            .state
            .active_tab()
            .and_then(|tab| tab.path());
        assert!(
            opened.is_some_and(|path| path.ends_with("doc-13.pdf")),
            "{last:?}"
        );
        std::fs::remove_file(long.join("doc-00.xfdf")).expect("reset");
    }
    std::fs::remove_dir_all(dir).expect("cleanup");
}

/// Offscreen pictures for the visual review.
#[test]
fn list_pictures() {
    use crate::settings::ThemePreference;
    use crate::ui::shell::shots::{draw_with_scale, write_bmp};
    let Some(out) = std::env::var_os("PDFXI_LIST_SHOTS").map(PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&out).expect("pictures");
    let (dir, files) = folder("panel-pictures", 40);
    let (shared, long) = shared_folder(14);
    for (theme, label) in [
        (ThemePreference::Light, "light"),
        (ThemePreference::Dark, "dark"),
    ] {
        for width in [1200, 640] {
            for state in ["files", "recent", "starred", "shared", "reading"] {
                let mut app = library_app(&files);
                app.storage_bytes = 12_800 * 1024 * 1024;
                app.active_rail = match state {
                    "files" => RailItem::Files,
                    "recent" => RailItem::Recent,
                    "starred" => RailItem::Starred,
                    _ => RailItem::Shared,
                };
                for path in files.iter().take(12) {
                    let title = path.file_stem().expect("stem").to_string_lossy();
                    app.library.record_open(path, &title, 1);
                }
                app.library
                    .record_open(&dir.join("gone.pdf"), "Budget 2026 final", 1);
                app.library
                    .record_open(&files[20], "Quarterly planning and budget review", 1);
                for path in &files {
                    app.library.toggle_star(path).expect("starred");
                }
                if app.active_rail == RailItem::Shared {
                    app.set_shared_folder(Some(long.clone()));
                    app.open_document(&long.join("doc-00.pdf"));
                    app.active_rail = RailItem::Shared;
                    if state == "reading" {
                        app.shared_files.hang_for_test();
                    }
                }
                app.pages_drawer_closed = false;
                app.set_theme_for_picture(theme);
                let size = egui::vec2(width as f32, 760.0);
                let frame = draw_with_scale(&mut app, size, None, 1.0, &mut |app, ctx| {
                    app.frame_ui(ctx);
                    std::thread::sleep(std::time::Duration::from_millis(5));
                });
                write_bmp(&out.join(format!("{label}-{width}-{state}.bmp")), &frame);
            }
        }
    }
    for dir in [dir, shared] {
        std::fs::remove_dir_all(dir).expect("cleanup");
    }
}
