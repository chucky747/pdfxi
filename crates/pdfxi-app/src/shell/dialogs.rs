//! Open dialog, dismissible error banner, and open-error window.

use super::widgets::{primary_button, shell_panel_frame, text_box};
use crate::design::{Palette, metrics};
use crate::ui::{AppCommand, CloseChoice, PdfxiApp};
use pdfxi_document::SessionError;

/// What a person sees after a wrong password.
const WRONG_PASSWORD_TEXT: &str = "That password did not work. Try again.";
/// Inner width of the password card, so every row shares one right edge.
const PASSWORD_CARD_WIDTH: f32 = 360.0;
/// Width that fits both "Show" and "Hide", so the row never jumps.
const SHOW_BUTTON_WIDTH: f32 = 64.0;

impl PdfxiApp {
    /// Draw the in-app "Open PDF" path dialog.
    ///
    /// The shell links no native file picker, so this is intentionally a typed
    /// path plus drag-and-drop support. It mutates only in-memory state.
    pub(crate) fn open_dialog_ui(&mut self, _ctx: &egui::Context) {
        if !self.open_dialog_open {
            return;
        }
        // Consume the request first so a failed or cancelled picker cannot
        // reopen the dialog on the next frame.
        self.open_dialog_open = false;
        // The native picker is modal; it runs between frames, never inside a
        // paint callback, so the window cannot deadlock itself. Multi-select
        // opens each chosen file in its own tab.
        let chosen = rfd::FileDialog::new()
            .set_title("Open PDF")
            .add_filter("PDF documents", &["pdf"])
            .pick_files();
        if let Some(paths) = chosen {
            for path in paths {
                self.open_document(&path);
            }
        }
    }

    /// Draw the dismissible open-error banner above the command bar.
    pub(crate) fn error_banner_ui(&mut self, ctx: &egui::Context, palette: Palette) {
        let Some(message) = self.open_error_banner.clone() else {
            return;
        };
        egui::TopBottomPanel::top("shell_error")
            .frame(shell_panel_frame(palette, 14))
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.label(egui::RichText::new(message).color(palette.accent));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Dismiss").clicked() {
                            self.dispatch(AppCommand::DismissOpenError, Some(ui.ctx()));
                        }
                    });
                });
            });
    }

    pub(crate) fn open_errors_ui(&mut self, ui: &mut egui::Ui) {
        ui.label("Recent document-open failures:");
        let messages: Vec<String> = self.open_errors.iter().map(ToString::to_string).collect();
        for message in messages {
            ui.label(message);
        }
        if ui.button("Clear").clicked() {
            self.dispatch(AppCommand::ClearOpenErrors, Some(ui.ctx()));
        }
    }

    /// Modal prompt for an encrypted document's open password.
    ///
    /// The field is masked, a wrong password keeps the modal open with the
    /// typed reason, and Cancel opens no tab.
    pub(crate) fn password_dialog_ui(&mut self, ctx: &egui::Context) {
        let Some(mut prompt) = self.password_prompt.take() else {
            return;
        };
        let palette = Palette::for_mode(self.theme);
        let mut submit = None;
        // The box gives up the keyboard on Escape, so read the key here.
        let mut cancel = ctx.input(|input| input.key_pressed(egui::Key::Escape));
        egui::Window::new("Password required")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.set_width(PASSWORD_CARD_WIDTH);
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(&prompt.title)
                            .strong()
                            .color(palette.text),
                    )
                    .truncate(),
                );
                ui.label("This PDF is locked. Type its password to open it.");
                ui.add_space(6.0);
                let name = ui.label("Password");
                let response = ui
                    .horizontal(|ui| {
                        let gap = ui.spacing().item_spacing.x;
                        let box_width = ui.available_width() - SHOW_BUTTON_WIDTH - gap;
                        let response = ui
                            .add_sized(
                                egui::vec2(box_width, metrics::CONTROL),
                                text_box(&mut prompt.input).password(!prompt.reveal),
                            )
                            .labelled_by(name.id);
                        let (text, label) = if prompt.reveal {
                            ("Hide", "Hide password")
                        } else {
                            ("Show", "Show password")
                        };
                        let show = ui.add_sized(
                            egui::vec2(SHOW_BUTTON_WIDTH, metrics::CONTROL),
                            egui::Button::new(text),
                        );
                        show.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label)
                        });
                        if show.clicked() {
                            prompt.reveal = !prompt.reveal;
                        }
                        // A mouse click must not take Enter away from the box.
                        if show.clicked_by(egui::PointerButton::Primary) {
                            prompt.focus_pending = true;
                        }
                        response
                    })
                    .inner;
                if response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
                    submit = Some(prompt.input.clone());
                }
                if let Some(error) = &prompt.error {
                    // The stored error is a log-style sentence; say it plainly.
                    let shown = if *error == SessionError::WrongPassword.to_string() {
                        WRONG_PASSWORD_TEXT
                    } else {
                        error.as_str()
                    };
                    ui.colored_label(ui.visuals().error_fg_color, shown);
                }
                ui.add_space(6.0);
                let row = egui::vec2(ui.available_width(), metrics::CONTROL);
                let right = egui::Layout::right_to_left(egui::Align::Center);
                ui.allocate_ui_with_layout(row, right, |ui| {
                    let open = ui.add(primary_button(palette, "Open"));
                    // The toolbar and Home also have an "Open".
                    open.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Open document")
                    });
                    if open.clicked() {
                        submit = Some(prompt.input.clone());
                    }
                    if ui.button("Cancel").clicked() {
                        cancel = true;
                    }
                });
                // Ask once: asking every frame trapped the Tab key here.
                if std::mem::take(&mut prompt.focus_pending) {
                    response.request_focus();
                }
            });
        if submit.is_some() || cancel {
            self.apply_password_dialog(ctx, prompt, submit, cancel);
            return;
        }
        self.password_prompt = Some(prompt);
    }

    /// Apply the password modal's outcome.
    ///
    /// The prompt is put back before dispatching: `submit_password` and
    /// `cancel_password_prompt` read the pending path from `password_prompt`,
    /// and a wrong password must leave the modal open with its error. Without
    /// this the prompt was dropped first, so every submit closed the dialog
    /// without opening anything.
    pub(crate) fn apply_password_dialog(
        &mut self,
        ctx: &egui::Context,
        prompt: super::session::PasswordPrompt,
        submit: Option<String>,
        cancel: bool,
    ) {
        self.password_prompt = Some(prompt);
        if let Some(password) = submit {
            self.dispatch(AppCommand::SubmitPassword(password), Some(ctx));
            return;
        }
        if cancel {
            self.dispatch(AppCommand::CancelPasswordPrompt, Some(ctx));
        }
    }

    /// Modal save / discard / cancel prompt for a dirty tab.
    pub(crate) fn close_prompt_ui(&mut self, ctx: &egui::Context) {
        let Some(pending) = self.pending_close.take() else {
            return;
        };
        let mut choice = None;
        egui::Window::new("Unsaved changes")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.label(format!("\"{}\" has unsaved changes.", pending.title));
                ui.horizontal(|ui| {
                    if ui.button("Save").clicked() {
                        choice = Some(CloseChoice::Save);
                    }
                    if ui.button("Discard").clicked() {
                        choice = Some(CloseChoice::Discard);
                    }
                    if ui.button("Cancel").clicked() {
                        choice = Some(CloseChoice::Cancel);
                    }
                });
            });
        if choice.is_none() {
            // Keyboard access to the modal: D discards, S saves and Escape
            // cancels. The buttons remain the primary pointer targets.
            choice = ctx.input(|input| {
                if input.key_pressed(egui::Key::D) {
                    Some(CloseChoice::Discard)
                } else if input.key_pressed(egui::Key::S) {
                    Some(CloseChoice::Save)
                } else if input.key_pressed(egui::Key::Escape) {
                    Some(CloseChoice::Cancel)
                } else {
                    None
                }
            });
        }
        // `resolve_close` consumes the pending prompt; put it back before
        // dispatching or every choice becomes a silent no-op.
        self.pending_close = Some(pending);
        if let Some(choice) = choice {
            self.dispatch(AppCommand::ResolveClose(choice), Some(ctx));
        }
    }

    /// Dialog offered when a save finds the file changed on disk.
    pub(crate) fn save_conflict_ui(&mut self, ctx: &egui::Context) {
        let Some(conflict) = self.save_conflict.take() else {
            return;
        };
        let mut choice = None;
        egui::Window::new("File changed on disk")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.label(format!(
                    "{} changed after it was opened. Saving would overwrite those changes.",
                    conflict.path.display()
                ));
                ui.horizontal(|ui| {
                    if ui.button("Save As...").clicked() {
                        choice = Some(AppCommand::SaveAs);
                    }
                    if ui.button("Overwrite").clicked() {
                        choice = Some(AppCommand::OverwriteDocument);
                    }
                    if ui.button("Cancel").clicked() {
                        choice = Some(AppCommand::DismissSaveConflict);
                    }
                });
            });
        match choice {
            Some(command) => self.dispatch(command, Some(ctx)),
            None => self.save_conflict = Some(conflict),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::session::PasswordPrompt;
    use crate::design::{Palette, ThemeMode};
    use crate::ui::PdfxiApp;
    use egui::accesskit::Role;
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT, Queryable};

    /// The full viewer frame with a password prompt on top.
    fn password_harness() -> Harness<'static, PdfxiApp> {
        let mut app = PdfxiApp::new();
        app.password_prompt = Some(PasswordPrompt::new(std::path::Path::new(
            "bank statement.pdf",
        )));
        let mut harness = Harness::builder()
            .with_size(egui::vec2(1280.0, 800.0))
            .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), app);
        harness.run_steps(4);
        harness
    }

    fn press(harness: &mut Harness<'_, PdfxiApp>, key: egui::Key) {
        harness.key_press(key);
        harness.run_steps(3);
    }

    /// BUG-065: the box has a name, is tall enough, and lines up with the row.
    #[test]
    fn password_box_is_labelled_tall_and_fills_the_card() {
        let harness = password_harness();
        let field = harness
            .get_by_role_and_label(Role::PasswordInput, "Password")
            .rect();
        let show = harness.get_by_label("Show password").rect();
        let cancel = harness.get_by_label("Cancel").rect();
        let open = harness
            .get_by_role_and_label(Role::Button, "Open document")
            .rect();
        assert!(field.height() >= 32.0, "box is {} tall", field.height());
        assert!(field.width() >= 240.0, "box is {} wide", field.width());
        assert!((field.center().y - show.center().y).abs() <= 1.0);
        let edge = open.right().max(cancel.right());
        assert!((show.right() - edge).abs() <= 1.5, "one right edge");
        assert!(open.height() >= 32.0 && cancel.height() >= 32.0);
    }

    /// BUG-065: the typed password can be shown and hidden again.
    #[test]
    fn password_can_be_shown_and_hidden() {
        let mut harness = password_harness();
        harness.get_by_label("Show password").click();
        harness.run_steps(3);
        harness.get_by_role_and_label(Role::TextInput, "Password");
        harness.get_by_label("Hide password").click();
        harness.run_steps(3);
        harness.get_by_role_and_label(Role::PasswordInput, "Password");
    }

    /// BUG-065: the box starts with the keyboard but does not keep taking it.
    #[test]
    fn tab_can_leave_the_password_box() {
        let mut harness = password_harness();
        assert!(
            harness
                .get_by_role_and_label(Role::PasswordInput, "Password")
                .accesskit_node()
                .is_focused()
        );
        press(&mut harness, egui::Key::Tab);
        assert!(
            harness
                .get_by_label("Show password")
                .accesskit_node()
                .is_focused(),
            "Tab moves on to the next control"
        );
    }

    /// BUG-065: Escape cancels the prompt.
    #[test]
    fn escape_cancels_the_password_prompt() {
        let mut harness = password_harness();
        press(&mut harness, egui::Key::Escape);
        assert!(!harness.state().password_prompt_open());
    }

    /// BUG-065: Escape answers the prompt only; it must not reach what is behind.
    #[test]
    fn escape_in_the_password_prompt_leaves_the_find_bar_open() {
        let mut harness = frame_harness(|app| {
            app.dispatch(crate::ui::AppCommand::OpenFind, None);
            app.password_prompt = Some(PasswordPrompt::new(std::path::Path::new("locked.pdf")));
        });
        assert!(harness.state().find_open, "precondition: find is open");
        press(&mut harness, egui::Key::Escape);
        assert!(!harness.state().password_prompt_open());
        assert!(harness.state().find_open, "Escape must not close Find too");
    }

    /// BUG-065: after Show, the keyboard is still in the box and Enter submits.
    #[cfg(feature = "pdfium")]
    #[test]
    fn enter_submits_after_the_password_was_shown() {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/realworld/pdfxi-encrypted-selfmade.pdf");
        let mut harness = frame_harness(|app| {
            app.open_document(&path);
            app.password_prompt.as_mut().expect("locked file").input = "pdfxi-test".to_owned();
        });
        harness.get_by_label("Show password").click();
        harness.run_steps(3);
        press(&mut harness, egui::Key::Enter);
        assert!(!harness.state().password_prompt_open(), "Enter submits");
        assert_eq!(harness.state().state().tab_count(), 1);
    }

    /// BUG-065: a real wrong password shows the plain sentence.
    #[cfg(feature = "pdfium")]
    #[test]
    fn a_wrong_password_shows_the_plain_message() {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/realworld/pdfxi-encrypted-selfmade.pdf");
        let mut harness = frame_harness(|app| {
            app.open_document(&path);
            app.password_prompt.as_mut().expect("locked file").input = "wrong".to_owned();
        });
        press(&mut harness, egui::Key::Enter);
        assert!(harness.state().password_prompt_open());
        harness.get_by_label(super::WRONG_PASSWORD_TEXT);
    }

    /// BUG-068: the bar still fits a narrow window.
    #[test]
    fn find_bar_fits_a_narrow_window() {
        let mut app = PdfxiApp::new();
        app.dispatch(crate::ui::AppCommand::OpenFind, None);
        let mut harness = Harness::builder()
            .with_size(egui::vec2(800.0, 600.0))
            .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), app);
        harness.run_steps(4);
        for name in ["Find text", "Previous", "Next", "Close find"] {
            let rect = harness.get_by_label(name).rect();
            assert!(
                rect.left() >= 0.0 && rect.right() <= 800.0,
                "{name} {rect:?} fits in 800 pt"
            );
        }
    }

    fn frame_harness(configure: impl FnOnce(&mut PdfxiApp)) -> Harness<'static, PdfxiApp> {
        let mut app = PdfxiApp::new();
        configure(&mut app);
        let mut harness = Harness::builder()
            .with_size(egui::vec2(1280.0, 800.0))
            .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), app);
        harness.run_steps(4);
        harness
    }

    /// BUG-066: the three password boxes are named and share both edges.
    #[test]
    fn protect_boxes_are_labelled_and_aligned() {
        let harness = frame_harness(|app| app.protect.open = true);
        let boxes: Vec<egui::Rect> = [
            "Password to open the PDF",
            "Owner password",
            "Owner password of the protected PDF",
        ]
        .iter()
        .map(|name| {
            let field = harness
                .get_by_role_and_label(Role::PasswordInput, name)
                .rect();
            let label = harness.get_by_role_and_label(Role::Label, name).rect();
            assert!(label.bottom() <= field.top(), "{name} is above its box");
            field
        })
        .collect();
        let card = harness
            .ctx
            .memory(|memory| memory.area_rect(egui::Id::new("Protect PDF")))
            .expect("the card was drawn");
        for help in [
            "Leave empty to let anyone open it.",
            "Needed to remove the protection. Leave empty to use the password above.",
            "If the PDF has only one password, use that one.",
        ] {
            let rect = harness.get_by_role_and_label(Role::Label, help).rect();
            assert!(card.contains_rect(rect), "{help:?} is inside the card");
        }
        for field in &boxes {
            assert!(field.height() >= 32.0 && field.width() >= 300.0);
            assert!((field.left() - boxes[0].left()).abs() <= 1.0, "left edge");
            assert!(
                (field.right() - boxes[0].right()).abs() <= 1.0,
                "right edge"
            );
        }
        let last = harness.get_by_label("Remove protection...").rect();
        assert!(
            last.bottom() <= 800.0 - 26.0 - 44.0,
            "the card stays above the bottom bar: {last:?}"
        );
    }

    /// BUG-066: the card stays above the bottom bar with a result showing and in
    /// a short window, and its last control can be scrolled into view.
    #[test]
    fn protect_card_fits_with_a_result_and_in_a_short_window() {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/realworld/microsoft-excel-2019-sample.pdf");
        for size in [egui::vec2(1280.0, 800.0), egui::vec2(900.0, 520.0)] {
            let mut app = PdfxiApp::new();
            app.open_document(&path);
            app.protect.open = true;
            app.protect.decrypted_path = Some(std::path::PathBuf::from("copy-decrypted.pdf"));
            app.protect.result = Some("Protection removed".to_owned());
            let mut harness = Harness::builder()
                .with_size(size)
                .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), app);
            harness.run_steps(6);
            let card = harness
                .ctx
                .memory(|memory| memory.area_rect(egui::Id::new("Protect PDF")))
                .expect("the card was drawn");
            assert!(
                card.bottom() <= size.y - 26.0 - 44.0,
                "{size:?}: {card:?} stays above the bottom bar"
            );
            harness.hover_at(card.center());
            harness.run_steps(2);
            for _ in 0..12 {
                harness.event(egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, -200.0),
                    modifiers: egui::Modifiers::NONE,
                });
                harness.run_steps(4);
            }
            let last = harness.get_by_label("Protection removed").rect();
            assert!(
                card.contains_rect(last),
                "{size:?}: the result {last:?} can be reached in {card:?}"
            );
        }
    }

    /// BUG-068: the find bar is one centred row with room above and below.
    #[test]
    fn find_bar_controls_share_a_centre_with_room_around_them() {
        let harness = frame_harness(|app| {
            app.dispatch(crate::ui::AppCommand::OpenFind, None);
        });
        let bar = harness.state().find_bar_rect.expect("the bar was drawn");
        for name in [
            "Find text",
            "Match case",
            "Whole word",
            "Previous",
            "Next",
            "Close find",
        ] {
            let rect = harness.get_by_label(name).rect();
            assert!(
                (rect.center().y - bar.center().y).abs() <= 1.0,
                "{name} is centred in the bar"
            );
            assert!(
                rect.top() - bar.top() >= 4.0 && bar.bottom() - rect.bottom() >= 4.0,
                "{name} {rect:?} has room inside {bar:?}"
            );
            assert!(
                (rect.height() - crate::design::metrics::CONTROL).abs() <= 1.0,
                "{name} is one control tall: {rect:?}"
            );
        }
    }

    /// BUG-064: a hint never looks like typed text.
    #[test]
    fn hints_are_dimmer_than_typed_text() {
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            let ctx = egui::Context::default();
            crate::design::apply(&ctx, mode);
            let mut color = None;
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let galley = egui::WidgetText::from("hint").into_galley(
                        ui,
                        None,
                        200.0,
                        egui::TextStyle::Body,
                    );
                    color = Some(galley.job.sections[0].format.color);
                });
            });
            assert_ne!(
                color,
                Some(Palette::for_mode(mode).text),
                "{mode:?}: a hint uses the hint colour, not the text colour"
            );
            let visuals = ctx.style().visuals.clone();
            let ratio = crate::design::contrast_ratio(
                visuals.weak_text_color(),
                visuals.text_edit_bg_color(),
            );
            assert!(ratio >= 4.5, "{mode:?}: hint contrast {ratio}");
        }
    }
}
