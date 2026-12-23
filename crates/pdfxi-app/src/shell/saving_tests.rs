//! What the viewer says and keeps when one of its own files cannot be written.

use std::path::{Path, PathBuf};

use super::notifications::NotificationStore;
#[cfg(feature = "pdfium")]
use super::session::SecretText;
#[cfg(feature = "pdfium")]
use crate::ui::OpenOutcome;
use crate::ui::library::Library;
use crate::ui::{AppCommand, PdfxiApp, settings};
#[cfg(feature = "pdfium")]
use pdfxi_document::SessionError;

/// A path that cannot be written, because its folder is a file.
fn unusable(name: &str) -> PathBuf {
    let blocker = crate::test_scratch::file("blocker");
    std::fs::write(&blocker, b"not a folder").expect("blocker");
    blocker.join(name)
}

fn assert_not_saved(app: &PdfxiApp, done: &str) {
    let status = app.status();
    assert!(status.starts_with("Could not save"), "{status}");
    assert!(
        status.contains(&format!("{done} until PDFXI closes")),
        "{status}"
    );
    assert!(app.status_failed(), "it has the error colour: {status}");
}

/// BUG-174: "Reduced motion on" replaced the failed save.
#[test]
fn reduced_motion_says_when_it_was_not_saved() {
    let good = crate::test_scratch::file("shell.toml");
    let mut app = PdfxiApp::new();
    for (on, done) in [(true, "Reduced motion on"), (false, "Reduced motion off")] {
        app.shell_prefs_path = Some(unusable("shell.toml"));
        app.set_reduce_motion(on);
        assert_eq!(app.shell_prefs.reduce_motion, on, "it still applies now");
        assert_not_saved(&app, done);

        app.shell_prefs_path = Some(good.clone());
        app.set_reduce_motion(on);
        assert_eq!(app.status(), done);
        assert_eq!(super::preferences::load(&good).reduce_motion, on);
    }
}

/// BUG-200: the same for the three changes in settings.toml.
#[test]
fn settings_changes_say_when_they_were_not_saved() {
    let good = crate::test_scratch::file("settings.toml");
    let folder = crate::test_scratch::folder("shared");
    let changes = [
        (AppCommand::SetDisplayName("Pat".to_owned()), None),
        (
            AppCommand::SetDisplayName("Pat".to_owned()),
            Some(Some(folder.clone())),
        ),
        (AppCommand::SetDisplayName("Pat".to_owned()), Some(None)),
    ];
    let done = [
        "Display name updated",
        "Shared folder updated",
        "Shared folder cleared",
    ];
    let mut app = PdfxiApp::new();
    for ((name, shared), done) in changes.into_iter().zip(done) {
        for path in [unusable("settings.toml"), good.clone()] {
            app.settings_path = Some(path.clone());
            match shared.clone() {
                None => app.dispatch(name.clone(), None),
                Some(folder) => app.set_shared_folder(folder),
            }
            if path == good {
                assert_eq!(app.status(), done);
            } else {
                assert_not_saved(&app, done);
            }
        }
        let saved = settings::load(&good);
        assert_eq!(saved.display_name, "Pat");
        assert_eq!(saved.shared_folder, app.settings.shared_folder);
    }
}

/// BUG-178: a star or a removal that is not saved did not happen.
#[test]
fn stars_and_removals_need_a_saved_library() {
    let file = crate::test_scratch::file("report.pdf");
    std::fs::write(&file, b"pdf").expect("file");
    let good = crate::test_scratch::file("library.toml");
    let mut app = PdfxiApp::new();
    app.library = Library::new(Some(good.clone()));
    app.library.record_open(&file, "report", 1);
    let star = || AppCommand::ToggleStar(file.clone());
    let remove = || AppCommand::RemoveRecent(file.clone());

    // The file becomes unwritable: a folder takes the temporary file's place.
    let blocked = good.with_extension("toml.tmp");
    std::fs::create_dir(&blocked).expect("block");
    app.dispatch(star(), None);
    assert!(
        app.status()
            .starts_with("The star was not changed: could not")
    );
    assert!(app.status_failed());
    assert!(!app.library.is_starred(&file));
    app.dispatch(remove(), None);
    assert!(
        app.status()
            .starts_with("The recent file was not removed: could not")
    );
    assert_eq!(app.library.recent().len(), 1);
    let reopened = Library::new(Some(good.clone()));
    assert_eq!(reopened.data(), app.library.data(), "nothing differs later");

    std::fs::remove_dir(&blocked).expect("unblock");
    app.dispatch(star(), None);
    assert!(app.status().starts_with("Starred "));
    app.dispatch(remove(), None);
    assert!(app.status().starts_with("Removed "));
    let reopened = Library::new(Some(good));
    assert!(reopened.is_starred(&file) && reopened.recent().is_empty());
}

/// A PDF with five pages.
fn five_pages() -> PathBuf {
    use pdfxi_core::Document;
    use pdfxi_core::pages::PagePlan;
    let one = include_bytes!("../../../../fixtures/minimal.pdf");
    let mut bytes = one.to_vec();
    for _ in 1..5 {
        let next = Document::from_bytes(one.to_vec()).expect("page");
        bytes = Document::from_bytes(bytes)
            .expect("pages")
            .apply_page_plan(&PagePlan::merge(vec![next]))
            .expect("joined");
    }
    let path = crate::test_scratch::file("Novel.pdf");
    std::fs::write(&path, bytes).expect("write");
    path
}

/// BUG-177: closing a document or the window keeps the page for Home.
#[test]
fn the_reached_page_is_kept_when_a_document_or_the_window_closes() {
    let document = five_pages();
    let store = crate::test_scratch::file("library.toml");
    let page = |store: &Path| Library::new(Some(store.to_owned())).recent()[0].last_page;
    let open = |target: &str| {
        let mut app = PdfxiApp::new();
        app.library = Library::new(Some(store.clone()));
        app.open_document(&document);
        assert!(app.submit_page_number(target), "{}", app.status());
        app
    };

    let mut app = open("4");
    assert_eq!(page(&store), 0, "reading writes nothing");
    let id = app.state.active_tab_id().expect("tab");
    assert!(app.close_tab_by_id(id));
    assert_eq!(page(&store), 4);
    assert_eq!(app.library.recent()[0].last_page, 4, "Home shows p4");
    // Opening it again does not lose the page before it is closed.
    app.open_document(&document);
    assert_eq!(page(&store), 4);
    drop(app);

    let mut app = open("3");
    let id = app.state.active_tab_id().expect("tab");
    assert!(app.force_close_tab(id), "closed without saving");
    assert_eq!(page(&store), 3);

    let mut app = open("5");
    app.finish_clean_window_close();
    assert_eq!(page(&store), 5, "closed by the system");

    let mut app = open("2");
    app.request_window_close = true;
    assert!(app.resolve_window_close());
    assert_eq!(page(&store), 2, "closed with the window button");
}

fn details(store: &NotificationStore) -> Vec<(u64, String, bool)> {
    store
        .all()
        .iter()
        .map(|entry| (entry.id, entry.detail.clone(), entry.read))
        .collect()
}

/// BUG-201: opening the list reloaded the file and dropped the new event.
#[test]
fn an_unsaved_notification_stays_until_it_is_saved() {
    let path = unusable("notifications.tsv");
    let blocker = path.parent().expect("parent").to_owned();
    let mut app = PdfxiApp::new();
    app.set_notifications_path(path.clone());
    app.notify_real_event("Document saved", "one.pdf");
    assert_eq!(app.notification_badge_count(), 1);
    for _ in 0..2 {
        app.toggle_notifications();
        assert_eq!(app.notification_count(), 1, "opening keeps the event");
        let error = app.notifications.error.clone().expect("the reason");
        assert!(
            error.starts_with("Could not save notifications: "),
            "{error}"
        );
        let ctx = egui::Context::default();
        let _ = ctx.run(egui::RawInput::default(), |ctx| app.notifications_ui(ctx));
        assert_eq!(app.unread_notification_count(), 0, "it was seen");
        assert!(app.notifications.error.is_some(), "still not saved");
        app.toggle_notifications();
    }

    // The folder works again: the next event saves both, once.
    std::fs::remove_file(&blocker).expect("unblock");
    app.notify_real_event("Document saved", "two.pdf");
    assert!(app.notifications.error.is_none());
    app.toggle_notifications();
    let restarted = NotificationStore::load(path);
    assert_eq!(
        details(&restarted),
        [
            (1, "one.pdf".to_owned(), true),
            (2, "two.pdf".to_owned(), false)
        ]
    );
}

/// Two viewers share the file; neither may drop or repeat the other's events.
#[test]
fn two_viewers_keep_each_others_notifications() {
    let path = crate::test_scratch::file("notifications.tsv");
    let mut first = NotificationStore::load(path.clone());
    first.record("Document opened", "a");
    first.save().expect("save");
    let mut second = NotificationStore::load(path.clone());
    first.record("Document opened", "b");
    first.save().expect("save");
    second.record("Document opened", "c");
    second.mark_all_read();
    second.save().expect("save");
    second.save().expect("save again");
    first.record("Document opened", "d");
    first.save().expect("save");
    let expected = [
        (1, "a".to_owned(), true),
        (2, "b".to_owned(), false),
        (3, "c".to_owned(), true),
        (4, "d".to_owned(), false),
    ];
    assert_eq!(details(&NotificationStore::load(path)), expected);
    assert_eq!(details(&first), expected);
}

/// Pictures for the visual review; set `PDFXI_SAVE_SHOTS` to a folder.
#[test]
fn saving_pictures() {
    use super::shots::{draw_with_scale, write_bmp};
    use crate::settings::ThemePreference;
    let Some(out) = std::env::var_os("PDFXI_SAVE_SHOTS").map(PathBuf::from) else {
        return;
    };
    let document = five_pages();
    for width in [640_u32, 1200] {
        for (theme, label) in [
            (ThemePreference::Light, "light"),
            (ThemePreference::Dark, "dark"),
        ] {
            for state in ["home", "status", "alerts"] {
                let mut app = PdfxiApp::new();
                app.library = Library::new(None);
                app.library_loaded = true;
                app.set_theme_for_picture(theme);
                app.open_document(&document);
                assert!(app.submit_page_number("4"));
                match state {
                    "home" => {
                        let id = app.state.active_tab_id().expect("tab");
                        assert!(app.close_tab_by_id(id));
                        app.active_rail = crate::ui::RailItem::Home;
                    }
                    "status" => {
                        app.settings_path = Some(unusable("settings.toml"));
                        app.dispatch(AppCommand::SetDisplayName("Pat".to_owned()), None);
                    }
                    _ => {
                        app.set_notifications_path(unusable("notifications.tsv"));
                        app.notify_real_event("Document saved", "Novel.pdf");
                        app.toggle_notifications();
                    }
                }
                let frame = draw_with_scale(
                    &mut app,
                    egui::vec2(width as f32, 760.0),
                    None,
                    1.0,
                    &mut |app, ctx| app.frame_ui(ctx),
                );
                write_bmp(&out.join(format!("{label}-{width}-{state}.bmp")), &frame);
            }
        }
    }
}

#[cfg(feature = "pdfium")]
fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join(name)
}

/// BUG-193: file names and words such as "unlocked" never make a success
/// red, and real failures are red without any special word.
#[cfg(feature = "pdfium")]
#[test]
fn only_a_failed_operation_has_the_error_colour() {
    let dir = crate::test_scratch::folder("status-colour");
    let source = fixture("realworld/pdfxi-encrypted-selfmade.pdf");
    let mut app = PdfxiApp::new();
    let submit = |text: &str| AppCommand::SubmitPassword(SecretText::new(text));
    let _ = app.open_document(&source);
    assert_eq!(app.status(), "Password required");
    assert!(!app.status_failed(), "a question is not a failure");
    app.dispatch(submit("not-it"), None);
    assert_eq!(app.status(), SessionError::WrongPassword.to_string());
    assert!(app.status_failed());
    app.dispatch(submit("pdfxi-test"), None);
    assert_eq!(app.status(), "Document unlocked");
    assert!(!app.status_failed());

    let opened = |outcome: &OpenOutcome| matches!(outcome, OpenOutcome::Opened { .. });
    let plain = fixture("minimal.pdf");
    for name in [
        "invalid.pdf",
        "locked.pdf",
        "could not, cannot, failed.pdf",
        "error- unsupported encrypted.pdf",
        "notes.pdf",
    ] {
        let mut app = PdfxiApp::new();
        assert!(opened(&app.open_document(&plain)), "{}", app.status());
        app.save_active_as(&dir.join(name)).expect("saved");
        assert_eq!(app.status(), format!("Saved {name}"));
        assert!(!app.status_failed(), "{name}");
        let mut app = PdfxiApp::new();
        assert!(opened(&app.open_document(&dir.join(name))));
        assert_eq!(app.status(), format!("Opened {name}"));
        assert!(!app.status_failed(), "{name}");
    }

    let broken = dir.join("notes 2.pdf");
    std::fs::write(&broken, b"not a pdf").expect("file");
    let mut app = PdfxiApp::new();
    assert!(!opened(&app.open_document(&broken)));
    assert!(app.status_failed(), "{}", app.status());
    app.dispatch(AppCommand::AiAssistant, None);
    assert!(!app.status_failed(), "the next message is neutral again");
}

/// BUG-193: a command that a read-only document refuses, or that has no tab to
/// act on, has the error colour too.
#[cfg(feature = "pdfium")]
#[test]
fn a_refused_command_has_the_error_colour() {
    let mut app = PdfxiApp::new();
    app.dispatch(AppCommand::CloseActiveTab, None);
    assert_eq!(app.status(), "No tab to close");
    assert!(app.status_failed());
    let _ = app.open_document(&fixture("minimal.pdf"));
    assert!(!app.status_failed(), "{}", app.status());
    let title = || AppCommand::SetDocumentTitle("Failed, locked".to_owned());
    for (command, done) in [
        (title(), "Document title changed"),
        (AppCommand::Undo, "Undo"),
        (AppCommand::Redo, "Redo"),
    ] {
        app.dispatch(command, None);
        assert_eq!(app.status(), done);
        assert!(!app.status_failed(), "{done}");
    }
    let id = app.state.active_tab_id().expect("a tab");
    app.read_only_tabs.insert(id);
    for command in [
        title(),
        AppCommand::Undo,
        AppCommand::Redo,
        AppCommand::Save,
    ] {
        app.status = "Zoom: 100%".to_owned();
        assert!(!app.status_failed());
        app.dispatch(command.clone(), None);
        assert!(app.status().contains("do not allow"), "{command:?}");
        assert!(app.status_failed(), "{command:?}");
    }
}

/// Pictures for the review; set `PDFXI_STATUS_SHOTS` to a folder.
#[cfg(feature = "pdfium")]
#[test]
fn status_colour_pictures() {
    use super::shots::{draw_with_scale, write_bmp};
    use crate::settings::ThemePreference;
    let Some(folder) = std::env::var_os("PDFXI_STATUS_SHOTS").map(PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&folder).expect("pictures");
    let dir = crate::test_scratch::folder("status-pictures");
    for (theme, label) in [
        (ThemePreference::Light, "light"),
        (ThemePreference::Dark, "dark"),
    ] {
        for width in [640, 1200] {
            for state in ["saved", "refused"] {
                let mut app = PdfxiApp::new();
                app.set_theme_for_picture(theme);
                let _ = app.open_document(&fixture("minimal.pdf"));
                app.pages_drawer_closed = true;
                app.save_active_as(&dir.join("invalid.pdf")).expect("saved");
                if state == "refused" {
                    let id = app.state.active_tab_id().expect("a tab");
                    app.read_only_tabs.insert(id);
                    app.dispatch(AppCommand::Undo, None);
                }
                let size = egui::vec2(width as f32, 400.0);
                let frame = draw_with_scale(&mut app, size, None, 1.0, &mut |app, ctx| {
                    app.frame_ui(ctx);
                });
                write_bmp(&folder.join(format!("{label}-{width}-{state}.bmp")), &frame);
            }
        }
    }
}
