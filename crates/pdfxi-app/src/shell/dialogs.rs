//! Open dialog, dismissible error banner, and open-error window.

use super::session::SecretText;
use super::widgets::{shell_button, shell_button_named, text_box};
use crate::design::typography::TypeRole;
use crate::design::{ButtonKind, Palette, metrics};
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
    ///
    /// The banner lives in `error_banner.rs` so the plain sentence, Details and
    /// Copy share one typed error; this method is kept as the call site the
    /// shell already uses.
    pub(crate) fn error_banner_ui(
        &mut self,
        ctx: &egui::Context,
        palette: Palette,
        question_open: bool,
    ) {
        self.user_error_banner_ui(ctx, palette, question_open);
    }

    pub(crate) fn open_errors_ui(&mut self, ui: &mut egui::Ui) {
        ui.label("Recent document-open failures:");
        let messages: Vec<String> = self.open_errors.iter().map(ToString::to_string).collect();
        for message in messages {
            ui.label(message);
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
        let page = super::widgets::page_card_area(ctx);
        let card_width = PASSWORD_CARD_WIDTH.min(super::widgets::card_window_width(page));
        let body_height = super::widgets::card_body_height(page, 42.0);
        let mut submit = None;
        // The box gives up the keyboard on Escape, so read the key here.
        let mut cancel = ctx.input(|input| input.key_pressed(egui::Key::Escape));
        let mut focus_ids: Vec<egui::Id> = Vec::new();
        egui::Window::new("Password required")
            .collapsible(false)
            .resizable(false)
            // BUG-071: the question is above the dimming scrim and centres in
            // the page, not the whole window.
            .order(egui::Order::Foreground)
            .pivot(egui::Align2::CENTER_CENTER)
            .fixed_pos(super::widgets::page_area(ctx).center())
            .max_width(super::widgets::card_window_width(page))
            .max_height(page.height())
            .constrain_to(page)
            .show(ctx, |ui| {
                // BUG-082: confine Tab and the arrows to this question.
                ctx.memory_mut(|memory| memory.set_modal_layer(ui.layer_id()));
                ui.set_max_width(ui.available_width());
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                // BUG-219: a bar only when the question does not fit, and then
                // beside the controls instead of on top of Show.
                let bar = &mut ui.spacing_mut().scroll;
                bar.floating_allocated_width = bar.bar_width + bar.bar_outer_margin + 2.0;
                let body = super::widgets::card_scroll("password-body", body_height)
                    .scroll_bar_visibility(
                        egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded,
                    );
                body.show(ui, |ui| {
                    ui.set_width(card_width.min(ui.available_width()));
                    ui.add(
                        egui::Label::new(
                            TypeRole::Body
                                .strong_in(ui, &prompt.title)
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
                            focus_ids.push(show.id);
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
                    // The password box is first in the Tab order, then Show,
                    // Open and Cancel. Pushing it after the row would put Show
                    // before the box and make the first Tab skip it.
                    focus_ids.insert(0, response.id);
                    if response.lost_focus()
                        && ui.input(|input| input.key_pressed(egui::Key::Enter))
                    {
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
                    // Ask once: asking every frame trapped the Tab key here.
                    if std::mem::take(&mut prompt.focus_pending) {
                        response.request_focus();
                    }
                });
                ui.add_space(6.0);
                let row = egui::vec2(ui.available_width(), metrics::CONTROL);
                let right = egui::Layout::right_to_left(egui::Align::Center);
                ui.allocate_ui_with_layout(row, right, |ui| {
                    let open = shell_button(ui, palette, "Open", ButtonKind::Main);
                    focus_ids.push(open.id);
                    // The toolbar and Home also have an "Open".
                    open.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Open document")
                    });
                    if open.clicked() {
                        submit = Some(prompt.input.clone());
                    }
                    let cancel_button = shell_button(ui, palette, "Cancel", ButtonKind::Normal);
                    focus_ids.push(cancel_button.id);
                    if cancel_button.clicked() {
                        cancel = true;
                    }
                });
            });
        self.register_question_focus_ids(
            ctx,
            super::super::keyboard::ModalKind::PasswordPrompt,
            focus_ids,
        );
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
            self.dispatch(
                AppCommand::SubmitPassword(SecretText::new(password)),
                Some(ctx),
            );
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
        let palette = Palette::for_mode(self.theme);
        let mut choice = None;
        let mut focus_ids: Vec<egui::Id> = Vec::new();
        let page = super::widgets::page_card_area(ctx);
        egui::Window::new("Unsaved changes")
            .collapsible(false)
            .resizable(false)
            .order(egui::Order::Foreground)
            .pivot(egui::Align2::CENTER_CENTER)
            .fixed_pos(super::widgets::page_area(ctx).center())
            .max_width(super::widgets::card_window_width(page))
            .max_height(page.height())
            .constrain_to(page)
            .show(ctx, |ui| {
                // BUG-082: keep Tab and the arrows inside this question so no
                // focused widget behind the window can take them.
                ctx.memory_mut(|memory| memory.set_modal_layer(ui.layer_id()));
                ui.set_max_width(ui.available_width());
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                let name = self
                    .state
                    .tab(pending.id)
                    .map_or(pending.title.as_str(), |tab| tab.display_name());
                ui.label(format!("\"{name}\" has unsaved changes."));
                ui.horizontal_wrapped(|ui| {
                    let save = shell_button(ui, palette, "Save", ButtonKind::Main);
                    focus_ids.push(save.id);
                    if self.take_modal_focus_request(
                        ctx,
                        super::super::keyboard::ModalKind::UnsavedChanges,
                    ) {
                        save.request_focus();
                    }
                    if save.clicked() {
                        choice = Some(CloseChoice::Save);
                    }
                    let discard = shell_button(ui, palette, "Discard", ButtonKind::Danger);
                    focus_ids.push(discard.id);
                    if discard.clicked() {
                        choice = Some(CloseChoice::Discard);
                    }
                    let cancel = shell_button(ui, palette, "Cancel", ButtonKind::Normal);
                    focus_ids.push(cancel.id);
                    if cancel.clicked() {
                        choice = Some(CloseChoice::Cancel);
                    }
                });
            });
        self.register_question_focus_ids(
            ctx,
            super::super::keyboard::ModalKind::UnsavedChanges,
            focus_ids,
        );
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
        let palette = Palette::for_mode(self.theme);
        let mut choice = None;
        let mut focus_ids: Vec<egui::Id> = Vec::new();
        let page = super::widgets::page_card_area(ctx);
        let body_height = super::widgets::card_body_height(page, 104.0);
        let narrow = page.width() < 240.0;
        let window = egui::Window::new(if narrow {
            "File changed"
        } else {
            "File changed on disk"
        })
        .id(egui::Id::new("File changed on disk"))
        .collapsible(false)
        .resizable(false)
        .order(egui::Order::Foreground)
        .pivot(egui::Align2::CENTER_CENTER)
        .fixed_pos(super::widgets::page_area(ctx).center())
        .max_width(super::widgets::card_window_width(page))
        .max_height(page.height())
        .constrain_to(page)
        .show(ctx, |ui| {
            // BUG-082: keep Tab and the arrows inside this question.
            ctx.memory_mut(|memory| memory.set_modal_layer(ui.layer_id()));
            ui.set_max_width(ui.available_width());
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            super::widgets::card_scroll("save-conflict-body", body_height).show(ui, |ui| {
                ui.label(format!(
                    "{} changed after it was opened. Saving would overwrite those changes.",
                    conflict.path.display()
                ));
            });
            ui.separator();
            let narrow = page.width() < 240.0;
            ui.horizontal_wrapped(|ui| {
                let save_as = if narrow {
                    shell_button_named(ui, palette, "Save As", "Save As...", ButtonKind::Main)
                } else {
                    shell_button(ui, palette, "Save As...", ButtonKind::Main)
                };
                focus_ids.push(save_as.id);
                if self
                    .take_modal_focus_request(ctx, super::super::keyboard::ModalKind::SaveConflict)
                {
                    save_as.request_focus();
                }
                if save_as.clicked() {
                    choice = Some(AppCommand::SaveAs);
                }
                let overwrite = if narrow {
                    shell_button_named(ui, palette, "Replace", "Overwrite", ButtonKind::Danger)
                } else {
                    shell_button(ui, palette, "Overwrite", ButtonKind::Danger)
                };
                focus_ids.push(overwrite.id);
                if overwrite.clicked() {
                    choice = Some(AppCommand::OverwriteDocument);
                }
                let cancel = shell_button(ui, palette, "Cancel", ButtonKind::Normal);
                focus_ids.push(cancel.id);
                if cancel.clicked() {
                    choice = Some(AppCommand::DismissSaveConflict);
                }
            });
        });
        if narrow && let Some(window) = &window {
            super::widgets::accessible_window_name(&window.response, "File changed on disk");
        }
        self.register_question_focus_ids(
            ctx,
            super::super::keyboard::ModalKind::SaveConflict,
            focus_ids,
        );
        // Save As and Overwrite need the original tab, not the foreground tab.
        self.save_conflict = Some(conflict);
        if let Some(command) = choice {
            self.dispatch(command, Some(ctx));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::session::{PasswordPrompt, PendingClose, SecretText};
    use crate::design::{Palette, ThemeMode};
    use crate::ui::AppCommand;
    use crate::ui::PdfxiApp;
    use egui::accesskit::Role;
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT, Queryable};

    /// Press, release and settle at `pos` with real pointer events, one per
    /// frame, exactly as a person clicks.
    fn click_at(harness: &mut Harness<'_, PdfxiApp>, pos: egui::Pos2) {
        for pressed in [None, Some(true), Some(false)] {
            match pressed {
                None => harness.event(egui::Event::PointerMoved(pos)),
                Some(pressed) => harness.event(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                }),
            }
            harness.step();
        }
        harness.run_steps(2);
    }

    /// A copy of the minimal fixture on disk, so a save never touches the
    /// committed fixture. The caller removes it.
    fn savable_copy() -> std::path::PathBuf {
        let source =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/minimal.pdf");
        let target = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp/T0582-save-centre.pdf");
        std::fs::create_dir_all(target.parent().expect("target parent"))
            .expect("create target/tmp");
        std::fs::copy(source, &target).expect("copy the fixture");
        target
    }

    /// The unsaved-changes prompt with a dirty, savable tab.
    fn unsaved_prompt_harness(path: &std::path::Path) -> Harness<'static, PdfxiApp> {
        let mut app = PdfxiApp::new();
        app.open_document(path);
        app.set_active_document_title("dirty")
            .expect("mark the fixture dirty");
        let id = app.state.active_tab_id().expect("one active tab");
        app.pending_close = Some(PendingClose {
            id,
            title: "dirty".to_owned(),
        });
        let mut harness = Harness::builder()
            .with_size(egui::vec2(1280.0, 800.0))
            .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), app);
        harness.run_steps(3);
        harness
    }

    /// D-04 observed defect: a Save button centre click was ignored while
    /// Enter saved. The whole button rect must be the hit target, so a real
    /// pointer click at its centre (and just inside each edge) resolves the
    /// prompt.
    #[test]
    fn the_save_button_answers_a_click_across_its_whole_rect() {
        let path = savable_copy();
        // Every point is well inside the allocated 32-point button rect.
        for (name, place) in [
            ("centre", 0.5_f32),
            ("left edge", 0.06),
            ("right edge", 0.94),
        ] {
            let mut harness = unsaved_prompt_harness(&path);
            let rect = harness.get_by_role_and_label(Role::Button, "Save").rect();
            assert!(
                rect.width() >= 24.0 && rect.height() >= 24.0,
                "{name}: Save is only {rect:?}"
            );
            let at = egui::pos2(rect.left() + rect.width() * place, rect.center().y);
            click_at(&mut harness, at);
            assert_eq!(
                harness.state().state().tab_count(),
                0,
                "{name}: clicking {at:?} inside {rect:?} must save and close"
            );
            assert!(
                harness.state().pending_close.is_none(),
                "{name}: the prompt must be resolved"
            );
        }
        let _ = std::fs::remove_file(path);
    }

    /// BUG-080: a submitted password must not be readable from the command's
    /// Debug output.
    #[test]
    fn submit_password_command_debug_redacts_the_password() {
        const SECRET: &str = "P@ssw0rd-command-8d2e";
        let command = AppCommand::SubmitPassword(SecretText::new(SECRET));
        let rendered = format!("{command:?}");
        assert!(
            !rendered.contains(SECRET),
            "the Debug output leaked the password: {rendered:?}"
        );
        assert!(rendered.contains("<redacted>"));
        assert!(rendered.contains("SubmitPassword"));
    }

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

    /// BUG-219: the scrollbar was always drawn, over the edge of Show.
    #[test]
    fn the_password_scrollbar_is_only_there_when_needed_and_covers_nothing() {
        for (size, wrong, needed) in [
            ([640.0, 760.0], false, false),
            ([640.0, 760.0], true, false),
            ([1200.0, 760.0], false, false),
            ([1200.0, 760.0], true, false),
            ([640.0, 480.0], false, false),
            ([800.0, 340.0], true, true),
        ] {
            let mut app = PdfxiApp::new();
            let mut prompt = PasswordPrompt::new(std::path::Path::new("bank statement.pdf"));
            prompt.error = wrong.then(|| pdfxi_document::SessionError::WrongPassword.to_string());
            app.password_prompt = Some(prompt);
            let mut harness = Harness::builder()
                .with_size(egui::Vec2::from(size))
                .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), app);
            harness.run_steps(6);
            let show = harness.get_by_label("Show password").rect();
            let open = harness
                .get_by_role_and_label(Role::Button, "Open document")
                .rect();
            let free = open.right() - show.right();
            if needed {
                assert!(free >= 10.0, "{size:?}: {free} points for the bar");
            } else {
                assert!(free.abs() <= 1.5, "{size:?}: no bar, {free} points");
            }
        }
    }

    /// Pictures for the review; set `PDFXI_PROMPT_SHOTS` to a folder.
    #[test]
    fn password_window_pictures() {
        use crate::settings::ThemePreference;
        use crate::ui::shell::shots::{draw_with_scale, write_bmp};
        let Some(folder) = std::env::var_os("PDFXI_PROMPT_SHOTS").map(std::path::PathBuf::from)
        else {
            return;
        };
        std::fs::create_dir_all(&folder).expect("pictures");
        for (theme, label) in [
            (ThemePreference::Light, "light"),
            (ThemePreference::Dark, "dark"),
        ] {
            for width in [1200, 640] {
                for (state, height, wrong) in [
                    ("fits", 760.0, false),
                    ("wrong", 760.0, true),
                    ("short", 340.0, true),
                ] {
                    let mut app = PdfxiApp::new();
                    app.set_theme_for_picture(theme);
                    let mut prompt =
                        PasswordPrompt::new(std::path::Path::new("bank statement.pdf"));
                    prompt.error =
                        wrong.then(|| pdfxi_document::SessionError::WrongPassword.to_string());
                    app.password_prompt = Some(prompt);
                    let size = egui::vec2(width as f32, height);
                    let frame = draw_with_scale(&mut app, size, None, 1.0, &mut |app, ctx| {
                        app.frame_ui(ctx);
                    });
                    write_bmp(&folder.join(format!("{label}-{width}-{state}.bmp")), &frame);
                }
            }
        }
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

    /// BUG-082: Tab cycles inside the password question and does not leave it.
    #[test]
    fn tab_cycles_inside_the_password_prompt() {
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
            "Tab moves on to the next control inside the question"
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
