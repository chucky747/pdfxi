//! Protect PDF card (A-30 / O-04 save half): password-protect the active
//! document and remove protection from an encrypted copy.
//!
//! Protection goes through `pdfxi_security::protect::protect_document` on the
//! active session document. The saved file is reopened with both passwords and
//! its page count and permission flags are checked before success is reported.
//! Removal reads the chosen bytes, calls `remove_protection` with the owner
//! password, writes a decrypted copy and opens it. Passwords are typed into
//! masked fields, never persisted or logged, and erased whenever the card is
//! left (BUG-083), including egui's own text-edit undo history.
//!
//! Erasure is **best effort**, not a guarantee: safe Rust has no volatile store
//! and this crate forbids `unsafe`, so buffers are overwritten in place and
//! fenced, but blocks freed by earlier reallocations, copies inside the crypto
//! dependencies, and OS swap files or crash dumps are outside this crate's
//! reach. AccessKit and the clipboard are masked/suppressed.

use std::fmt;
use std::io::Write;
use std::path::{Path, PathBuf};

use pdfxi_security::protect::{password_role, stored_permission_mask};
use pdfxi_security::{
    PasswordRole, Permission, ProtectOptions, ProtectPermissions, open_encrypted, protect_document,
    remove_protection,
};

use super::widgets::{labelled_field, text_box};
use crate::design::Palette;
use crate::tabs::normalize_path_key;
use crate::ui::PdfxiApp;

/// Thickness of the separator egui draws above the pinned action rows.
///
/// The separator is a hairline; its gap to the neighbours comes from the
/// live item spacing, as in the Sign card (BUG-028).
const PROTECT_CARD_SEPARATOR_HEIGHT: f32 = 6.0;

/// Clearance between the body's clip edge and the pinned rows (BUG-131).
///
/// The measured footer is a lower bound: egui rounds the separator and the
/// wrapped rows up by a fraction of a point, so the body keeps a small inset
/// and the last pinned row stays inside the page even at the 800x400 minimum.
/// It also leaves room for the window's bottom frame, which was cut off by the
/// page edge at 12 points (BUG-180 visual review).
const PROTECT_CARD_BODY_INSET: f32 = 20.0;

/// Width kept free for the floating scrollbar so it never covers a field.
const PROTECT_CARD_SCROLLBAR_GUTTER: f32 = 12.0;

/// Height the pinned action rows consume below the scrolling body (BUG-131).
///
/// Measured from the live style instead of a fixed constant: the gap before
/// the separator, the separator, the gap after it, and the two button rows
/// (Remove protection; then Protect and save as / Cancel) with the spacing
/// between them. A theme or font change moves the footer and this value
/// together, so the body edge always stays above the first pinned row.
fn protect_card_footer_height(ctx: &egui::Context, style: &egui::Style) -> f32 {
    let button_font = style
        .text_styles
        .get(&egui::TextStyle::Button)
        .cloned()
        .unwrap_or_default();
    let button_text = ctx.fonts_mut(|fonts| fonts.row_height(&button_font));
    let button =
        (button_text + style.spacing.button_padding.y * 2.0).max(style.spacing.interact_size.y);
    style.spacing.item_spacing.y
        + PROTECT_CARD_SEPARATOR_HEIGHT
        + style.spacing.item_spacing.y
        + button
        + style.spacing.item_spacing.y
        + button
}

/// State of the Protect PDF window.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct ProtectUiState {
    /// Whether the window is visible.
    pub(crate) open: bool,
    /// User (open) password.
    pub(crate) user_password: String,
    /// Owner (permissions) password.
    pub(crate) owner_password: String,
    /// Allow printing.
    pub(crate) allow_print: bool,
    /// Allow copying or extracting content.
    pub(crate) allow_copy: bool,
    /// Allow annotations.
    pub(crate) allow_annotate: bool,
    /// Allow filling forms.
    pub(crate) allow_forms: bool,
    /// Password typed for the remove operation.
    pub(crate) remove_password: String,
    /// Typed error from the last protect or remove call.
    pub(crate) error: Option<String>,
    /// Success or status line for the card.
    pub(crate) result: Option<String>,
    /// Decrypted copy produced by the last successful removal.
    pub(crate) decrypted_path: Option<PathBuf>,
    /// Bit mask of the other document cards that were last seen open.
    ///
    /// Opening one of them leaves this card (BUG-083). The mask is primed when
    /// the card opens, so a card that was already open cannot dismiss it on the
    /// first frame.
    witnessed_cards: u8,
    /// Stable egui ids of the three password fields from the last draw.
    ///
    /// The ids are kept across a close so the next frame can clear the fields'
    /// egui undo history even though the card is gone (BUG-083).
    field_ids: [Option<egui::Id>; 3],
    /// Set when the typed text was erased; the next frame also clears the egui
    /// `TextEditState` undo history for the three fields (BUG-083).
    pending_undo_clear: bool,
    /// Whether another surface claimed this frame's Escape.
    escape_claimed: bool,
}

impl fmt::Debug for ProtectUiState {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ProtectUiState")
            .field("open", &self.open)
            .field("user_password", &"<redacted>")
            .field("owner_password", &"<redacted>")
            .field("allow_print", &self.allow_print)
            .field("allow_copy", &self.allow_copy)
            .field("allow_annotate", &self.allow_annotate)
            .field("allow_forms", &self.allow_forms)
            .field("remove_password", &"<redacted>")
            .field("error", &self.error)
            .field("result", &self.result)
            .field("decrypted_path", &self.decrypted_path)
            .finish()
    }
}

/// Overwrite every byte of a typed password's allocation with NUL.
///
/// The replacement is as long as the current capacity, so `replace_range`
/// writes into the spare capacity too: a shorter value after a longer one does
/// not leave the older tail behind. `black_box` and a compiler fence keep the
/// stores observable, but this is best effort: safe Rust has no volatile store,
/// and blocks freed by an earlier reallocation are not reachable from here.
/// Returns the capacity that was overwritten.
fn overwrite_secret(secret: &mut String) -> usize {
    let capacity = secret.capacity();
    if capacity == 0 {
        return 0;
    }
    secret.replace_range(.., &"\0".repeat(capacity));
    std::hint::black_box(secret.as_bytes());
    std::sync::atomic::compiler_fence(std::sync::atomic::Ordering::SeqCst);
    capacity
}

/// Overwrite a typed password in place, then release its storage.
///
/// Best effort, for the reasons in [`overwrite_secret`]: the whole allocation is
/// filled with NUL and the string is cleared, so the buffer this state owns no
/// longer holds the password when it is dropped. Crate-visible so the
/// application-close path can scrub the signing card's password too (BUG-097).
pub(crate) fn scrub_secret(secret: &mut String) {
    if overwrite_secret(secret) == 0 {
        return;
    }
    std::hint::black_box(secret.as_ptr());
    std::sync::atomic::compiler_fence(std::sync::atomic::Ordering::SeqCst);
    secret.clear();
}

impl ProtectUiState {
    /// Overwrite and clear the three typed passwords.
    ///
    /// This is the only place that clears them, so a close path cannot clear
    /// the wrong field or forget one (BUG-083).
    pub(crate) fn erase_secrets(&mut self) {
        scrub_secret(&mut self.user_password);
        scrub_secret(&mut self.owner_password);
        scrub_secret(&mut self.remove_password);
        // egui keeps its own per-field undo history in `TextEditState`; the
        // next frame with a Context clears it (BUG-083).
        self.pending_undo_clear = true;
    }

    /// Close the card: hide it, drop its per-document messages and erase every
    /// typed password from memory and the UI.
    ///
    /// Every way of leaving the Protect card calls this method: the title-bar
    /// X, Escape, Cancel, another document card opening, a tab switch or
    /// document close, a successful protect or removal, and application close
    /// (the `Drop` impl below). Reopening the card therefore shows empty boxes
    /// (BUG-083).
    pub(crate) fn close(&mut self) {
        self.open = false;
        self.witnessed_cards = 0;
        self.escape_claimed = false;
        self.error = None;
        self.result = None;
        self.decrypted_path = None;
        self.erase_secrets();
    }

    /// Clear egui's own undo history for the three password fields.
    ///
    /// `TextEditState` keeps an `Undoer` fed the raw text every frame; without
    /// this, Ctrl+Z after the card reopens restores a password the close already
    /// erased (BUG-083). The ids are the ones recorded by the last draw; a
    /// close before any draw has no state to clear. Called at the top of
    /// `protect_card_ui`, the first frame with a `Context` after every close
    /// path.
    fn clear_undo_history(&mut self, ctx: &egui::Context) {
        if !self.pending_undo_clear {
            return;
        }
        self.clear_undo_history_now(ctx);
        self.pending_undo_clear = false;
    }

    /// Clear the recorded fields' egui undo history immediately.
    ///
    /// Used by the deferred close-path clear and, with the same field ids, by
    /// the process-exit path where no later frame runs (BUG-097). Loading and
    /// storing an absent state is a no-op, so this is safe to call more than
    /// once and without a pending request.
    pub(crate) fn clear_undo_history_now(&self, ctx: &egui::Context) {
        for id in self.field_ids.into_iter().flatten() {
            if let Some(mut state) = egui::widgets::text_edit::TextEditState::load(ctx, id) {
                state.clear_undoer();
                state.store(ctx, id);
            }
        }
    }

    /// Record whether another surface claims this frame's Escape.
    ///
    /// `handle_keyboard` sets this before it dispatches `CloseFind`,
    /// `AssistantStop` or the unsaved-changes prompt, so the card cannot react
    /// to the same press after those surfaces changed the state (BUG-083).
    pub(crate) fn note_escape_claimed(&mut self, claimed: bool) {
        self.escape_claimed = claimed;
    }
}

impl Drop for ProtectUiState {
    /// Erase typed passwords when the app or the state is dropped.
    ///
    /// This is the application-close path: the viewer is dropped at exit (and a
    /// replaced state is dropped in place), so no typed password outlives the
    /// Protect card even without an explicit close.
    fn drop(&mut self) {
        self.erase_secrets();
    }
}

impl Default for ProtectUiState {
    fn default() -> Self {
        Self {
            open: false,
            user_password: String::new(),
            owner_password: String::new(),
            allow_print: true,
            allow_copy: true,
            allow_annotate: true,
            allow_forms: true,
            remove_password: String::new(),
            error: None,
            result: None,
            decrypted_path: None,
            witnessed_cards: 0,
            field_ids: [None; 3],
            pending_undo_clear: false,
            escape_claimed: false,
        }
    }
}

impl PdfxiApp {
    /// Handle [`AppCommand::Protect`]: explain the missing document or open
    /// the Protect PDF window.
    pub(crate) fn handle_protect_command(&mut self) {
        if self.state.active_tab_id().is_none() {
            self.status = "Open a document to protect".to_owned();
            return;
        }
        self.open_protect_card();
        self.protect.error = None;
        self.protect.result = None;
        self.status = "Protect PDF: choose passwords and permissions".to_owned();
    }

    /// Whether the Protect PDF window is open (harness accessor).
    #[must_use]
    pub fn protect_card_open(&self) -> bool {
        self.protect.open
    }

    /// Close the Protect card and drop the passwords and result of the old file.
    ///
    /// The Protect and Remove buttons act on whichever document is active, so
    /// leaving the card open after a tab switch could apply the old password to
    /// the next file. The permission checkboxes are preferences and stay; the
    /// typed passwords (secrets), error, result and decrypted path are dropped.
    pub(crate) fn reset_protect_card_for_document_change(&mut self) {
        self.protect.close();
    }

    /// Show the card and remember which document cards are already open.
    ///
    /// Both the Protect command and a successful removal open the card, so they
    /// share this helper. Priming the mask is what stops `protect_card_ui` from
    /// closing a freshly opened card just because another document card is also
    /// open (BUG-083).
    fn open_protect_card(&mut self) {
        self.protect.open = true;
        self.protect.witnessed_cards = self.open_document_cards();
    }

    /// Bit mask of the other document cards that are open right now.
    ///
    /// Protect, Sign, Redact, Organize, Combine, Convert, Export, Fill & Sign,
    /// Place signature, Edit PDF and Document properties all act on the active
    /// document. Opening one while the Protect card is open is a way of leaving
    /// it, so `protect_card_ui` closes the Protect card, and erases its typed
    /// passwords, when a bit appears that was not open before (BUG-083).
    fn open_document_cards(&self) -> u8 {
        let mut cards = 0_u8;
        for (index, open) in [
            self.signing.open,
            self.redact.open,
            self.organize.open,
            self.combine.open,
            self.convert.open,
            self.export_ui.open,
            self.forms.panel_open,
            self.signature_place.open,
            self.edit.active,
            self.document_properties_open(),
        ]
        .into_iter()
        .enumerate()
        {
            if open {
                cards |= 1 << index;
            }
        }
        cards
    }

    /// The permissions selected in the card.
    fn protect_permissions(&self) -> ProtectPermissions {
        ProtectPermissions {
            print: self.protect.allow_print,
            copy: self.protect.allow_copy,
            annotate: self.protect.allow_annotate,
            fill_forms: self.protect.allow_forms,
            // Not exposed in this round; keep the conservative-but-usable
            // defaults the READ_ONLY preset uses for accessibility and
            // high-quality printing.
            accessibility: true,
            print_high_quality: self.protect.allow_print,
            // Annotations are a modification, so the library's consistency
            // check requires this bit whenever annotations are granted.
            modify: self.protect.allow_annotate,
            assemble: false,
        }
    }

    /// Draw the Protect PDF window.
    pub(crate) fn protect_card_ui(&mut self, ctx: &egui::Context) {
        let palette = Palette::for_mode(self.theme);
        // BUG-083: egui's TextEdit undo history is cleared in the first frame
        // after a close, which is the first frame with a Context.
        self.protect.clear_undo_history(ctx);
        if !self.protect.open {
            return;
        }
        // BUG-125: the form text editor now consumes Escape itself, so a
        // focused field that really drew has already taken the key. A
        // read-only or off-screen field never draws, leaves the key to the
        // card, and Protect closes normally. No state-diff confirmation is
        // needed here.
        // BUG-083: Escape closes the card like the title-bar X, but only when
        // no other surface claimed the same press. `handle_keyboard` records
        // Find, a running assistant turn and the password/unsaved-changes
        // prompts before it dispatches them, so the card cannot act after they
        // changed the state.
        if !self.protect.escape_claimed
            && ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.protect.close();
            // The undo-history clear is deferred to the next frame; ask for it
            // even if egui would otherwise go idle after the key/click (BUG-097).
            ctx.request_repaint();
            self.status = "Protect PDF closed".to_owned();
            return;
        }
        // BUG-083: opening another document card leaves this one. Compare with
        // the cards seen while this card was open, so a card that was already
        // open when Protect opened cannot dismiss it immediately.
        let document_cards = self.open_document_cards();
        if document_cards & !self.protect.witnessed_cards != 0 {
            self.protect.close();
            // The deferred undo clear needs one more frame (BUG-097).
            ctx.request_repaint();
            self.status = "Protect PDF closed".to_owned();
            return;
        }
        self.protect.witnessed_cards = document_cards;
        let mut open = true;
        let mut protect_save = false;
        let mut remove_pick = false;
        let mut open_decrypted = false;
        let mut cancel = false;

        // The panels are drawn first, so this is the space over the page only.
        let area = super::widgets::page_card_area(ctx);
        // BUG-071: a narrow page (assistant plus tools panels at 800 wide)
        // gives the card less than its preferred 380 points, so the width and
        // max size follow the page and the body scrolls.
        let narrow = area.width() < 240.0;
        let window = egui::Window::new(if narrow { "Protect" } else { "Protect PDF" })
            .id(egui::Id::new("Protect PDF"))
            .open(&mut open)
            .resizable([true, false])
            .default_size(egui::vec2(
                380.0_f32.min(super::widgets::card_window_width(area)),
                area.height(),
            ))
            .max_width(super::widgets::card_window_width(area))
            .max_height(area.height())
            .constrain_to(area)
            .show(ctx, |ui| {
                ui.set_max_width(ui.available_width());
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                // BUG-131: the body ends above the pinned action rows. The
                // footer height is measured from the live style (two button
                // rows and the separator), so a theme or font change moves
                // the body edge with it instead of hiding the last control.
                let footer_height = protect_card_footer_height(ui.ctx(), ui.style());
                let body_height =
                    (ui.available_height() - footer_height - PROTECT_CARD_BODY_INSET).max(32.0);
                super::widgets::card_scroll("protect-card-body", body_height).show(ui, |ui| {
                    ui.set_max_width(ui.available_width() - PROTECT_CARD_SCROLLBAR_GUTTER);
                    // Tight rows keep the whole card visible without scrolling
                    // in a normal window.
                    ui.spacing_mut().item_spacing.y = 4.0;
                    let heading = ui.heading(if narrow {
                        "Protection"
                    } else {
                        "Password protection"
                    });
                    if narrow {
                        super::widgets::accessible_name_as(
                            &heading,
                            egui::WidgetType::Label,
                            "Password protection",
                        );
                    }
                    let user_field = labelled_field(
                        ui,
                        "Password to open the PDF",
                        text_box(&mut self.protect.user_password).password(true),
                    );
                    self.protect.field_ids[0] = Some(user_field.id);
                    ui.weak("Leave empty to let anyone open it.");
                    ui.add_space(8.0);
                    let owner_field = labelled_field(
                        ui,
                        "Owner password",
                        text_box(&mut self.protect.owner_password).password(true),
                    );
                    self.protect.field_ids[1] = Some(owner_field.id);
                    ui.weak(
                        "Needed to remove the protection. Leave empty to use the password above.",
                    );
                    ui.add_space(8.0);
                    ui.label("Allow");
                    ui.scope(|ui| {
                        // A tight list keeps the whole card above the bottom bar.
                        ui.spacing_mut().interact_size.y = 24.0;
                        ui.spacing_mut().item_spacing.y = 4.0;
                        if super::widgets::shell_checkbox(
                            ui,
                            palette,
                            self.protect.allow_print,
                            "Printing",
                        )
                        .clicked()
                        {
                            self.protect.allow_print = !self.protect.allow_print;
                        }
                        let allow_copy = super::widgets::shell_checkbox(
                            ui,
                            palette,
                            self.protect.allow_copy,
                            if narrow {
                                "Copying"
                            } else {
                                "Copying text and images"
                            },
                        );
                        if allow_copy.clicked() {
                            self.protect.allow_copy = !self.protect.allow_copy;
                        }
                        if narrow {
                            super::widgets::accessible_name_as(
                                &allow_copy,
                                egui::WidgetType::Checkbox,
                                "Copying text and images",
                            );
                        }
                        if super::widgets::shell_checkbox(
                            ui,
                            palette,
                            self.protect.allow_annotate,
                            "Annotations",
                        )
                        .clicked()
                        {
                            self.protect.allow_annotate = !self.protect.allow_annotate;
                        }
                        if super::widgets::shell_checkbox(
                            ui,
                            palette,
                            self.protect.allow_forms,
                            "Form filling",
                        )
                        .clicked()
                        {
                            self.protect.allow_forms = !self.protect.allow_forms;
                        }
                    });
                    ui.separator();
                    ui.heading("Remove protection");
                    let remove_field = labelled_field(
                        ui,
                        "Owner password of the protected PDF",
                        text_box(&mut self.protect.remove_password).password(true),
                    );
                    self.protect.field_ids[2] = Some(remove_field.id);
                    ui.weak("If the PDF has only one password, use that one.");
                    if let Some(path) = &self.protect.decrypted_path {
                        ui.label(format!("Decrypted copy: {}", path.display()));
                        if super::widgets::shell_button(
                            ui,
                            palette,
                            "Open decrypted copy",
                            crate::design::ButtonKind::Normal,
                        )
                        .clicked()
                        {
                            open_decrypted = true;
                        }
                    }

                    if let Some(result) = &self.protect.result {
                        ui.label(result);
                    }
                    if let Some(error) = &self.protect.error {
                        ui.colored_label(ui.visuals().error_fg_color, error);
                    }
                });
                ui.separator();
                // BUG-131: the Remove action is pinned with the primary row
                // instead of ending the scrolling body, where the footer
                // covered its lower part at 1280x800 and a click could not
                // reach it. Each row is its own wrapped line, so the two
                // actions can never share a rectangle.
                ui.horizontal_wrapped(|ui| {
                    if super::widgets::shell_button(
                        ui,
                        palette,
                        "Remove protection...",
                        crate::design::ButtonKind::Danger,
                    )
                    .clicked()
                    {
                        remove_pick = true;
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    let save_label = if narrow {
                        "Protect"
                    } else {
                        "Protect and save as..."
                    };
                    let protect_button = if narrow {
                        super::widgets::shell_button_named(
                            ui,
                            palette,
                            save_label,
                            "Protect and save as...",
                            crate::design::ButtonKind::Main,
                        )
                    } else {
                        super::widgets::shell_button(
                            ui,
                            palette,
                            save_label,
                            crate::design::ButtonKind::Main,
                        )
                    };
                    if protect_button.clicked() {
                        protect_save = true;
                    }
                    if super::widgets::shell_button(
                        ui,
                        palette,
                        "Cancel",
                        crate::design::ButtonKind::Normal,
                    )
                    .clicked()
                    {
                        cancel = true;
                    }
                });
            });
        if narrow && let Some(window) = &window {
            super::widgets::accessible_window_name(&window.response, "Protect PDF");
        }

        if cancel {
            self.protect.close();
            // The deferred undo clear needs one more frame (BUG-097).
            ctx.request_repaint();
            return;
        }
        if protect_save {
            self.choose_protect_output();
        }
        if remove_pick {
            self.choose_removal_source();
        }
        if open_decrypted && let Some(path) = self.protect.decrypted_path.clone() {
            let _ = self.open_document(&path);
        }
        if !open {
            self.protect.close();
            // The window's X is a close path; the undo clear runs next frame.
            ctx.request_repaint();
        }
    }

    /// Show the save dialog and protect the active document there.
    pub(crate) fn choose_protect_output(&mut self) {
        let Some(stem) = self.protected_stem() else {
            self.status = "Open a document to protect".to_owned();
            return;
        };
        let name = format!("{stem}-protected.pdf");
        let mut dialog = rfd::FileDialog::new()
            .set_title("Save the protected PDF")
            .add_filter("PDF documents", &["pdf"]);
        let folder = self
            .state
            .active_tab_id()
            .and_then(|id| self.sessions.get(&id)?.path()?.parent());
        // Suggest a free name, so replacing a file is never the default.
        let free = folder.and_then(|folder| self.suggest_new_pdf(&folder.join(&name)));
        if let Some(folder) = folder {
            dialog = dialog.set_directory(folder);
        }
        dialog = match free.as_deref().and_then(Path::file_name) {
            Some(free) => dialog.set_file_name(free.to_string_lossy()),
            None => dialog.set_file_name(name),
        };
        let Some(path) = dialog.save_file() else {
            return;
        };
        // The dialog returns an existing name only after the user confirmed
        // replacing it. A file that appears later was never confirmed.
        let _ = if path.symlink_metadata().is_ok() {
            self.protect_replacing(&path)
        } else {
            self.protect_to_path(&path)
        };
    }

    /// Protect the active document into a new file at `path`.
    pub(crate) fn protect_to_path(&mut self, path: &Path) -> Result<(), String> {
        let result = self.write_protected(path, false);
        self.finish_protect(path, result)
    }

    /// Protect the active document over a closed file the user chose to replace.
    fn protect_replacing(&mut self, path: &Path) -> Result<(), String> {
        let result = self.write_protected(path, true);
        self.finish_protect(path, result)
    }

    fn finish_protect(&mut self, path: &Path, result: Result<(), String>) -> Result<(), String> {
        match result {
            Ok(()) => {
                self.protect.error = None;
                // The typed passwords have done their job; do not keep them
                // for the next visit to the card (BUG-083).
                self.protect.erase_secrets();
                self.protect.result = Some(format!("Protected copy saved to {}", path.display()));
                Ok(())
            }
            Err(error) => {
                self.protect.error = Some(error.clone());
                self.protect.result = None;
                self.status = format!("Protect failed: {error}");
                Err(error)
            }
        }
    }

    /// Protect the active document, write the bytes to `path`, and reopen the
    /// saved file before reporting success.
    ///
    /// The write is refused when `path` is open in any tab, and, unless `replace`
    /// is set, when it already exists. A file that
    /// fails the independent reopen is removed and reported as an error, so a
    /// half-good output is never presented as protected (BUG-084).
    fn write_protected(&mut self, path: &Path, replace: bool) -> Result<(), String> {
        let Some(id) = self.state.active_tab_id() else {
            return Err("Open a document to protect".to_owned());
        };
        let Some(session) = self.sessions.get(&id) else {
            return Err("The document has no open session".to_owned());
        };
        if let Some(open_path) = session.path()
            && same_document_file(open_path, path)
        {
            return Err(format!(
                "Refusing to overwrite the open document {}; choose a different name",
                open_path.display()
            ));
        }
        // Another tab would keep showing, and later save, the replaced bytes
        // (BUG-217). A tab counts even when its file was moved away.
        let open_elsewhere = self
            .sessions
            .values()
            .filter_map(|session| session.path())
            .chain(self.state.tabs().filter_map(|tab| tab.path()))
            .any(|open| same_document_file(open, path));
        if open_elsewhere {
            return Err(
                "That file is open in another tab. Close the tab or choose a different name."
                    .to_owned(),
            );
        }
        let source_pages = session
            .document()
            .page_count()
            .map_err(|error| format!("Could not read the page count: {error}"))?;
        let permissions = self.protect_permissions();
        let mut user_password = self.protect.user_password.clone();
        let mut owner_password = if self.protect.owner_password.is_empty() {
            user_password.clone()
        } else {
            self.protect.owner_password.clone()
        };
        let result: Result<(), String> = (|| {
            let mut options =
                ProtectOptions::new(user_password.as_bytes()).with_permissions(permissions);
            if !self.protect.owner_password.is_empty() {
                options = options.with_owner_password(owner_password.as_bytes());
            }
            let bytes =
                protect_document(session.document(), options).map_err(|error| error.to_string())?;
            save_verified_protected(
                path,
                &bytes,
                source_pages,
                user_password.as_bytes(),
                owner_password.as_bytes(),
                permissions,
                replace,
            )
        })();
        // These are this operation's copies of the typed passwords, not the
        // card state; erase them before they are dropped (BUG-083).
        scrub_secret(&mut user_password);
        scrub_secret(&mut owner_password);
        result?;
        let name = path.file_name().map_or_else(
            || path.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        );
        self.status = format!("Protected {name} and saved it to {}", path.display());
        self.notify_real_event("PDF protected", &name);
        Ok(())
    }

    /// Pick an encrypted PDF with the native dialog and remove its protection.
    pub(crate) fn choose_removal_source(&mut self) {
        let Some(source) = rfd::FileDialog::new()
            .set_title("Choose an encrypted PDF")
            .add_filter("PDF documents", &["pdf"])
            .pick_file()
        else {
            return;
        };
        let mut dialog = rfd::FileDialog::new()
            .set_title("Save the decrypted copy as a new PDF")
            .add_filter("PDF documents", &["pdf"]);
        if let Some(parent) = source.parent() {
            dialog = dialog.set_directory(parent);
        }
        if let Some(name) = self
            .removal_output_suggestion(&source)
            .as_deref()
            .and_then(Path::file_name)
        {
            dialog = dialog.set_file_name(name.to_string_lossy());
        }
        let selected = dialog.save_file();
        self.finish_removal(&source, selected);
    }

    /// An unused `<stem>-unprotected.pdf` beside `source`, numbered if needed.
    fn removal_output_suggestion(&self, source: &Path) -> Option<PathBuf> {
        let mut name = source.file_stem()?.to_owned();
        name.push("-unprotected.pdf");
        self.suggest_new_pdf(&source.with_file_name(name))
    }

    /// Continue after the save dialog; `None` means it was cancelled, which
    /// reads and writes nothing and keeps the typed password.
    fn finish_removal(&mut self, source: &Path, selected: Option<PathBuf>) {
        let Some(output) = selected else {
            return;
        };
        let mut password = self.protect.remove_password.clone();
        let _ = self.remove_protection_from(source, &password, &output);
        // Erase this operation's copy of the typed password (BUG-083).
        scrub_secret(&mut password);
    }

    /// Remove protection from `source` with its owner password, write a
    /// decrypted copy, then open it.
    ///
    /// The owner (permissions) password is required. A user (open) password
    /// unlocks reading but is refused by `remove_protection`, because it must
    /// not strip the owner's permission mask.
    pub(crate) fn remove_protection_from(
        &mut self,
        source: &Path,
        password: &str,
        output: &Path,
    ) -> Result<(), String> {
        let result = self
            .write_decrypted(source, password, output)
            .and_then(|bytes| self.open_decrypted_copy(output, &bytes));
        match result {
            Ok(()) => {
                // Opening the decrypted copy is a document change, which clears
                // the card's per-document result and passwords. Set this
                // operation's own result afterwards so the card names the new
                // copy (BUG-059).
                self.protect.error = None;
                self.protect.result = Some(format!(
                    "Protection removed; the decrypted copy is at {}",
                    output.display()
                ));
                self.protect.decrypted_path = Some(output.to_path_buf());
                self.protect.erase_secrets();
                self.status = format!("Protection removed; decrypted copy at {}", output.display());
                self.notify_real_event("Protection removed", &output.display().to_string());
                Ok(())
            }
            Err(error) => {
                self.protect.error = Some(error.clone());
                self.protect.result = None;
                self.protect.decrypted_path = None;
                self.status = format!("Remove protection failed: {error}");
                Err(error)
            }
        }
    }

    /// Open the copy and require a new active tab holding exactly `bytes`.
    ///
    /// Focusing a tab that was already open would show older content (BUG-180).
    fn open_decrypted_copy(&mut self, output: &Path, bytes: &[u8]) -> Result<(), String> {
        let opened = self.open_document(output);
        self.open_protect_card();
        if let crate::OpenOutcome::Opened { id } = opened
            && self.state.active_tab_id() == Some(id)
            && self
                .sessions
                .get(&id)
                .is_some_and(|session| session.bytes() == bytes)
        {
            return Ok(());
        }
        Err(format!(
            "Copy saved to {}, but the viewer could not confirm its contents.",
            output.display()
        ))
    }

    /// Read and decrypt `source`, then write a new file; never replace one.
    fn write_decrypted(
        &mut self,
        source: &Path,
        password: &str,
        output: &Path,
    ) -> Result<Vec<u8>, String> {
        let bytes = std::fs::read(source)
            .map_err(|error| format!("Could not read {}: {error}", source.display()))?;
        let decrypted =
            remove_protection(&bytes, password.as_bytes()).map_err(|error| error.to_string())?;
        self.write_new_pdf(output, &decrypted)?;
        Ok(decrypted)
    }

    /// File stem of the active document for the protected default name.
    fn protected_stem(&self) -> Option<String> {
        let id = self.state.active_tab_id()?;
        Some(
            self.sessions
                .get(&id)
                .and_then(|session| session.path())
                .and_then(Path::file_stem)
                .map_or_else(
                    || "document".to_owned(),
                    |stem| stem.to_string_lossy().into_owned(),
                ),
        )
    }

    /// Permission bits exposed for the tests and capture readout.
    #[must_use]
    pub fn protect_selected_permission(&self, permission: Permission) -> bool {
        let permissions = self.protect_permissions();
        match permission {
            Permission::PRINT => permissions.print,
            Permission::COPY => permissions.copy,
            Permission::ANNOTATE => permissions.annotate,
            Permission::FILL_FORMS => permissions.fill_forms,
            Permission::MODIFY => permissions.modify,
            Permission::ASSEMBLE => permissions.assemble,
            _ => false,
        }
    }
}

/// Compare two paths as the same file.
///
/// Canonicalization resolves relative segments, symlinks and, on Windows, drive
/// and case differences. A target that does not exist yet is resolved through
/// its canonical parent. `normalize_path_key` lowercases the final key, which is
/// required on Windows and only makes the guard stricter on other platforms.
fn path_identity(path: &Path) -> String {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().map_or_else(|_| path.to_path_buf(), |cwd| cwd.join(path))
    };
    if let Ok(canonical) = std::fs::canonicalize(&absolute) {
        return normalize_path_key(&canonical);
    }
    if let (Some(parent), Some(name)) = (absolute.parent(), absolute.file_name())
        && let Ok(canonical_parent) = std::fs::canonicalize(parent)
    {
        return normalize_path_key(&canonical_parent.join(name));
    }
    normalize_path_key(&absolute)
}

/// Whether `candidate` is the open document, including hard links and aliases.
///
/// The path key above catches relative segments, symlinks and Windows case
/// variants. Two existing names can still be one file: hard links share a file
/// record, and a drive path and a UNC path can reach the same file.
///
/// Stable Rust does not expose the Windows volume serial number and file index
/// (`windows_by_handle` is unstable) and this crate forbids `unsafe`, so the
/// exact handle identity cannot be compared here. The safe equivalent is: when
/// both names exist, require the same stable metadata signature and then the
/// same bytes. A hard link or alias is byte-identical to the open document; a
/// distinct destination is refused only when it already holds exactly the same
/// bytes, which is conservative rather than destructive. A destination that
/// does not exist yet falls back to the parent-plus-name path key.
fn same_document_file(open_document: &Path, candidate: &Path) -> bool {
    if path_identity(open_document) == path_identity(candidate) {
        return true;
    }
    let (Ok(open_meta), Ok(candidate_meta)) = (
        std::fs::metadata(open_document),
        std::fs::metadata(candidate),
    ) else {
        // The destination may not exist yet; the path key is the fallback.
        return false;
    };
    if !open_meta.is_file() || !candidate_meta.is_file() || open_meta.len() != candidate_meta.len()
    {
        return false;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // Hard links share one file record, so these values are identical.
        if open_meta.creation_time() != candidate_meta.creation_time()
            || open_meta.last_write_time() != candidate_meta.last_write_time()
            || open_meta.file_size() != candidate_meta.file_size()
        {
            return false;
        }
    }
    match (std::fs::read(open_document), std::fs::read(candidate)) {
        (Ok(open_bytes), Ok(candidate_bytes)) => open_bytes == candidate_bytes,
        // If an existing destination cannot be read, refuse rather than risk
        // overwriting the open document through an alias.
        _ => true,
    }
}

// Test-only flag that makes the next verification fail.
//
// The atomic save and the public card flow must be proven to keep an existing
// file untouched when verification fails, but a real protected document always
// verifies. This thread-local seam forces exactly one failure in the test
// thread; it is compiled only for tests.
#[cfg(test)]
thread_local! {
    static FORCE_VERIFICATION_FAILURE: std::cell::Cell<bool> =
        const { std::cell::Cell::new(false) };
}

#[cfg(test)]
fn force_next_verification_failure() {
    FORCE_VERIFICATION_FAILURE.with(|flag| flag.set(true));
}

#[cfg(test)]
fn take_forced_verification_failure() -> bool {
    FORCE_VERIFICATION_FAILURE.with(|flag| flag.replace(false))
}

/// Reopen the protected file that was just written and check it independently.
///
/// The opening password must decrypt the file, the page count must match the
/// source, the stored `/P` mask must match the selected grants, and the owner
/// password must authenticate as the owner role. The stored mask is read from
/// the encryption dictionary, so it is checked even when the owner password
/// equals the user password. The owner check is authenticate-only: it derives
/// and validates the key without decrypting the document a second time. Errors
/// name the failed check but never include a password or document content.
fn verify_protected_file(
    path: &Path,
    expected_pages: usize,
    user_password: &[u8],
    owner_password: &[u8],
    expected_permissions: ProtectPermissions,
) -> Result<(), String> {
    #[cfg(test)]
    if take_forced_verification_failure() {
        return Err("the verification was forced to fail for this test".to_owned());
    }
    let saved = std::fs::read(path)
        .map_err(|error| format!("the saved file could not be read back ({error})"))?;
    let (document, _) = open_encrypted(&saved, Some(user_password))
        .map_err(|error| format!("it does not open with the opening password ({error})"))?;
    let pages = document
        .page_count()
        .map_err(|error| format!("its page count could not be read ({error})"))?;
    if pages != expected_pages {
        return Err(format!(
            "it has {pages} page(s) but the source has {expected_pages}"
        ));
    }
    let expected = expected_permissions
        .to_permission()
        .map_err(|error| format!("the selected permissions are inconsistent ({error})"))?;
    let stored = stored_permission_mask(&saved)
        .map_err(|error| format!("its stored permission flags could not be read ({error})"))?;
    if stored != expected {
        return Err("its stored permission flags do not match the selected grants".to_owned());
    }
    let owner_role = password_role(&saved, owner_password)
        .map_err(|error| format!("it does not authenticate the owner password ({error})"))?;
    if owner_role != PasswordRole::Owner {
        return Err("the owner password did not grant the owner role".to_owned());
    }
    Ok(())
}

/// Create a unique sibling temporary file in the destination folder.
///
/// The name includes the process id and a per-process counter, and the file is
/// opened with `create_new`, so a pre-existing file is never truncated or
/// reused. The file lives beside the destination, on the same volume, so the
/// final rename is atomic on Windows.
fn create_temporary_sibling(path: &Path) -> Result<(PathBuf, std::fs::File), String> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let name = path.file_name().map_or_else(
        || "protected.pdf".to_owned(),
        |name| name.to_string_lossy().into_owned(),
    );
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    for _ in 0..64 {
        let unique = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let candidate = parent.join(format!(".{name}.{}.{unique}.tmp", std::process::id()));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(file) => return Ok((candidate, file)),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => {
                return Err(format!(
                    "Could not create a temporary file in {}: {error}",
                    parent.display()
                ));
            }
        }
    }
    Err(format!(
        "Could not create a unique temporary file in {}",
        parent.display()
    ))
}

/// Write `bytes` to a sibling temporary file, verify it, and only then rename it
/// to `path`. Unless `replace` is set, the name is first claimed with exclusive
/// creation, so a file that appeared meanwhile is kept.
///
/// A failed verification or a failed rename removes only the temporary file.
/// The destination is never written or deleted before the rename, so an existing
/// user file stays byte-identical when verification fails.
fn save_verified_protected(
    path: &Path,
    bytes: &[u8],
    expected_pages: usize,
    user_password: &[u8],
    owner_password: &[u8],
    expected_permissions: ProtectPermissions,
    replace: bool,
) -> Result<(), String> {
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("Could not create {}: {error}", parent.display()))?;
    }
    let (temporary, mut file) = create_temporary_sibling(path)?;
    if let Err(error) = file.write_all(bytes) {
        drop(file);
        let _ = std::fs::remove_file(&temporary);
        return Err(format!("Could not write {}: {error}", temporary.display()));
    }
    drop(file);
    if let Err(reason) = verify_protected_file(
        &temporary,
        expected_pages,
        user_password,
        owner_password,
        expected_permissions,
    ) {
        let _ = std::fs::remove_file(&temporary);
        return Err(format!(
            "The saved protection did not verify: {reason}. The unverified file was removed."
        ));
    }
    if !replace && let Err(error) = std::fs::File::create_new(path) {
        let _ = std::fs::remove_file(&temporary);
        return Err(if error.kind() == std::io::ErrorKind::AlreadyExists {
            "That file already exists. Choose a new PDF name.".to_owned()
        } else {
            format!("Could not create {}: {error}", path.display())
        });
    }
    if let Err(error) = std::fs::rename(&temporary, path) {
        let _ = std::fs::remove_file(&temporary);
        if !replace {
            // Only the empty file claimed above.
            let _ = std::fs::remove_file(path);
        }
        return Err(format!(
            "Could not move the verified file to {}: {error}",
            path.display()
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::AppCommand;
    use crate::ui::shell::assistant_chat::{TurnOutcome, TurnRequest, TurnRunner};
    use crate::ui::shell::session::{PasswordPrompt, PendingClose};
    use egui::accesskit::Role;
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT, Queryable};
    use pdfxi_assistant::{AssistantError, CancelFlag, ModelRef, ServiceEndpoint};
    use pdfxi_document::DocumentSession;
    use pdfxi_security::{PasswordRole, open_encrypted};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn fixture() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/realworld/microsoft-excel-2019-sample.pdf")
    }

    fn temp_dir(tag: &str) -> PathBuf {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp/protect-card")
            .join(format!("{}-{unique}-{tag}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("create the protect directory");
        dir
    }

    fn assert_no_temporary_files(dir: &Path) {
        let leftovers: Vec<String> = std::fs::read_dir(dir)
            .expect("read the test directory")
            .map(|entry| {
                entry
                    .expect("directory entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .filter(|name| name.ends_with(".tmp"))
            .collect();
        assert!(
            leftovers.is_empty(),
            "temporary files must not be left behind: {leftovers:?}"
        );
    }

    fn app_with_excel() -> PdfxiApp {
        let mut app = PdfxiApp::new();
        app.open_document(&fixture());
        assert!(app.state.active_tab_id().is_some(), "the fixture opens");
        app
    }

    /// BUG-080: formatting the Protect card state with `{:?}` must never print
    /// any of the three typed passwords.
    #[test]
    fn protect_card_debug_redacts_typed_passwords() {
        const USER: &str = "P@ssw0rd-user-91ab";
        const OWNER: &str = "P@ssw0rd-owner-2c3d";
        const REMOVE: &str = "P@ssw0rd-remove-7e8f";
        let mut state = ProtectUiState::default();
        state.user_password = USER.to_owned();
        state.owner_password = OWNER.to_owned();
        state.remove_password = REMOVE.to_owned();
        let rendered = format!("{state:?}");
        for secret in [USER, OWNER, REMOVE] {
            assert!(
                !rendered.contains(secret),
                "the Debug output leaked {secret:?}: {rendered:?}"
            );
        }
        assert!(rendered.contains("<redacted>"));
        assert!(
            rendered.contains("open: false"),
            "non-secret fields stay visible: {rendered:?}"
        );
    }

    #[test]
    fn protects_with_passwords_and_permission_restrictions() {
        let dir = temp_dir("protect");
        let output = dir.join("protected.pdf");
        let mut app = app_with_excel();
        app.protect.user_password = "open-secret".to_owned();
        app.protect.owner_password = "owner-secret".to_owned();
        app.protect.allow_print = true;
        app.protect.allow_copy = false;
        app.protect.allow_annotate = false;
        app.protect.allow_forms = true;

        app.protect_to_path(&output).expect("protect the document");
        assert!(app.protect.error.is_none(), "{:?}", app.protect.error);
        let bytes = std::fs::read(&output).expect("read the protected file");

        let (document, report) =
            open_encrypted(&bytes, Some(b"open-secret")).expect("the user password opens it");
        assert_eq!(document.page_count().expect("page count"), 2);
        assert_eq!(report.role, PasswordRole::User);
        assert!(report.permissions.allows(Permission::PRINT));
        assert!(!report.permissions.allows(Permission::COPY));
        assert!(!report.permissions.allows(Permission::ANNOTATE));
        assert!(report.permissions.allows(Permission::FILL_FORMS));

        assert!(
            open_encrypted(&bytes, Some(b"wrong")).is_err(),
            "a wrong password must be a typed error"
        );
        assert!(
            open_encrypted(&bytes, None).is_err(),
            "a missing password must be a typed error"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn removal_writes_a_copy_that_opens_without_a_password() {
        let dir = temp_dir("remove");
        let protected = dir.join("protected.pdf");
        let decrypted = dir.join("decrypted.pdf");
        let mut app = app_with_excel();
        app.protect.user_password = "open-secret".to_owned();
        app.protect.owner_password = "owner-secret".to_owned();
        app.protect_to_path(&protected).expect("protect");

        // The open password unlocks reading but must not strip the owner's
        // permission restrictions; that requires the owner password.
        let user_only = dir.join("user-only.pdf");
        assert!(
            app.remove_protection_from(&protected, "open-secret", &user_only)
                .is_err(),
            "the user password must not remove owner restrictions"
        );
        assert!(!user_only.exists(), "a refused removal writes no file");

        app.remove_protection_from(&protected, "owner-secret", &decrypted)
            .expect("remove protection with the owner password");
        assert!(
            app.protect
                .result
                .as_deref()
                .is_some_and(|result| { result.contains("Protection removed") })
        );
        assert_eq!(
            app.protect.decrypted_path.as_deref(),
            Some(decrypted.as_path())
        );
        let reopened = DocumentSession::open(&decrypted).expect("opens without a password");
        assert_eq!(reopened.document().page_count().expect("page count"), 2);

        let wrong = dir.join("wrong.pdf");
        assert!(
            app.remove_protection_from(&protected, "wrong", &wrong)
                .is_err(),
            "a wrong removal password is a typed error"
        );
        assert!(!wrong.exists(), "a failed removal writes no file");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// BUG-180: repeating the removal keeps the earlier, edited copy, and the
    /// copy reported as done is the one on screen.
    #[test]
    fn repeated_removal_preserves_the_earlier_copy_and_shows_the_new_one() {
        let dir = temp_dir("repeat-removal");
        let protected = dir.join("report.pdf");
        let mut app = app_with_excel();
        app.protect.owner_password = "owner-secret".to_owned();
        app.protect.user_password = "open-secret".to_owned();
        app.protect_to_path(&protected).expect("protect");
        let source_bytes = std::fs::read(&protected).expect("protected source");

        let first = app.removal_output_suggestion(&protected).expect("free");
        assert_eq!(first, dir.join("report-unprotected.pdf"));
        app.protect.remove_password = "owner-secret".to_owned();
        app.finish_removal(&protected, Some(first.clone()));
        assert!(app.protect.error.is_none(), "{:?}", app.protect.error);
        let first_tab = app.state.active_tab_id().expect("first copy");
        let first_disk = std::fs::read(&first).expect("first copy on disk");
        assert_eq!(app.sessions[&first_tab].bytes(), first_disk);
        app.set_active_document_title("Unsaved title")
            .expect("edit the first copy");
        let edited = app.sessions[&first_tab].bytes().to_vec();

        let second = app.removal_output_suggestion(&protected).expect("free");
        assert_eq!(second, dir.join("report-unprotected (2).pdf"));

        // Cancelling writes nothing and keeps the typed password.
        app.protect.remove_password = "owner-secret".to_owned();
        app.finish_removal(&protected, None);
        assert_eq!(app.protect.remove_password, "owner-secret");
        assert!(!second.exists());

        // The open copy, a closed file and an unwritable place are all refused.
        let closed = dir.join("closed.pdf");
        std::fs::write(&closed, b"someone else's file").expect("existing file");
        for refused in [&first, &closed, &closed.join("child.pdf")] {
            app.finish_removal(&protected, Some(refused.clone()));
            assert!(app.protect.error.is_some(), "{}", refused.display());
            assert!(app.protect.result.is_none() && app.protect.decrypted_path.is_none());
            assert_eq!(app.state.active_tab_id(), Some(first_tab));
        }
        assert_eq!(
            std::fs::read(&closed).expect("untouched"),
            b"someone else's file"
        );

        app.finish_removal(&protected, Some(second.clone()));
        assert!(app.protect.error.is_none(), "{:?}", app.protect.error);
        assert_eq!(app.protect.decrypted_path.as_ref(), Some(&second));
        let second_tab = app.state.active_tab_id().expect("second copy");
        assert_ne!(second_tab, first_tab);
        assert_eq!(
            app.sessions[&second_tab].bytes(),
            std::fs::read(&second).expect("second copy on disk")
        );
        assert_eq!(std::fs::read(&first).expect("first kept"), first_disk);
        assert_eq!(app.sessions[&first_tab].bytes(), edited);
        assert!(app.state.tab(first_tab).expect("first tab").is_dirty());
        assert_eq!(std::fs::read(&protected).expect("source"), source_bytes);

        // Focusing a tab that is already open is not proof of new content.
        let shown = app.sessions[&second_tab].bytes().to_vec();
        assert!(app.open_decrypted_copy(&second, &shown).is_err());
        drop(app);
        std::fs::remove_dir_all(dir).expect("cleanup");
    }

    /// Offscreen pictures for the BUG-180 visual review.
    #[test]
    fn removal_copy_pictures() {
        use crate::settings::ThemePreference;
        use crate::ui::shell::shots::{draw_with_scale, write_bmp};
        let Some(folder) = std::env::var_os("PDFXI_REMOVAL_SHOTS").map(PathBuf::from) else {
            return;
        };
        std::fs::create_dir_all(&folder).expect("pictures");
        for (theme, label) in [
            (ThemePreference::Light, "light"),
            (ThemePreference::Dark, "dark"),
        ] {
            for width in [1200, 640] {
                for state in ["saved", "occupied"] {
                    let dir = temp_dir("removal-pictures");
                    let protected = dir.join("report.pdf");
                    let mut app = app_with_excel();
                    app.set_theme_for_picture(theme);
                    app.protect.user_password = "open-secret".to_owned();
                    app.protect.owner_password = "owner-secret".to_owned();
                    app.protect_to_path(&protected).expect("protect");
                    app.handle_protect_command();
                    let taken = dir.join("report-unprotected.pdf");
                    std::fs::write(&taken, b"earlier copy").expect("earlier copy");
                    let output = if state == "saved" {
                        app.removal_output_suggestion(&protected).expect("free")
                    } else {
                        taken
                    };
                    app.protect.remove_password = "owner-secret".to_owned();
                    app.finish_removal(&protected, Some(output));
                    // Show a synthetic folder instead of the checkout path.
                    let prefix = dir.display().to_string();
                    app.status = app.status.replace(&prefix, "Reports");
                    if let Some(result) = &mut app.protect.result {
                        *result = result.replace(&prefix, "Reports");
                    }
                    if let Some(path) = &mut app.protect.decrypted_path {
                        *path = Path::new("Reports").join(path.file_name().expect("name"));
                    }
                    let frame = draw_with_scale(
                        &mut app,
                        egui::vec2(width as f32, 760.0),
                        Some(egui::pos2(if width == 640 { 484.0 } else { 708.0 }, 230.0)),
                        1.0,
                        &mut |app, ctx| {
                            // Scroll within the card, not the PDF behind it.
                            if ctx.input(|i| i.pointer.hover_pos().is_some()) {
                                ctx.input_mut(|i| i.smooth_scroll_delta.y = -900.0);
                            }
                            app.frame_ui(ctx);
                        },
                    );
                    write_bmp(&folder.join(format!("{label}-{width}-{state}.bmp")), &frame);
                    drop(app);
                    std::fs::remove_dir_all(dir).expect("cleanup");
                }
            }
        }
    }

    /// BUG-084: the save must never replace the document that is open.
    #[test]
    fn protect_refuses_to_overwrite_the_open_document() {
        let dir = temp_dir("guard");
        let source = dir.join("source.pdf");
        std::fs::copy(fixture(), &source).expect("copy the fixture");
        let before = std::fs::read(&source).expect("read the source");
        let mut app = PdfxiApp::new();
        app.open_document(&source);
        assert!(app.state.active_tab_id().is_some(), "the copy opens");
        app.protect.user_password = "open-secret".to_owned();
        app.protect.owner_password = "owner-secret".to_owned();

        let error = app
            .protect_to_path(&source)
            .expect_err("the open document must not be replaced");
        assert!(
            error.contains("overwrite") || error.contains("open document"),
            "the refusal must name the reason: {error}"
        );
        assert_eq!(
            std::fs::read(&source).expect("read the source again"),
            before,
            "the source bytes must be unchanged"
        );
        assert!(app.protect.result.is_none(), "no success message is shown");
        assert!(app.protect.error.is_some(), "the card shows the error");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// BUG-217: a file open in another tab is never replaced, even after the
    /// save dialog offered to; a closed file needs that explicit choice.
    #[test]
    fn protect_keeps_files_open_in_other_tabs_and_unconfirmed_files() {
        let dir = temp_dir("other-tab");
        let other = dir.join("other.pdf");
        std::fs::copy(second_fixture(), &other).expect("copy");
        let alias = dir.join("alias.pdf");
        std::fs::hard_link(&other, &alias).expect("hard link");
        let disk = std::fs::read(&other).expect("other bytes");
        let mut app = PdfxiApp::new();
        app.open_document(&other);
        let other_tab = app.state.active_tab_id().expect("other tab");
        app.set_active_document_title("Unsaved title")
            .expect("edit the other document");
        let edited = app.sessions[&other_tab].bytes().to_vec();
        assert_ne!(edited, disk);
        app.open_document(&fixture());
        assert_ne!(app.state.active_tab_id(), Some(other_tab));
        app.protect.user_password = "open-secret".to_owned();
        app.protect.owner_password = "owner-secret".to_owned();

        for taken in [&other, &alias] {
            for error in [
                app.protect_replacing(taken).expect_err("open elsewhere"),
                app.protect_to_path(taken).expect_err("open elsewhere"),
            ] {
                assert!(error.contains("another tab"), "{error}");
            }
            assert_eq!(std::fs::read(taken).expect("kept"), disk);
        }
        assert_eq!(app.sessions[&other_tab].bytes(), edited);
        assert_eq!(app.protect.user_password, "open-secret", "ready to retry");

        // The tab still owns its name after the file was moved away.
        let moved = dir.join("moved.pdf");
        std::fs::remove_file(&alias).expect("drop the alias");
        std::fs::rename(&other, &moved).expect("move");
        assert!(app.protect_to_path(&other).is_err());
        assert!(!other.exists());

        // A closed file is kept unless the user chose to replace it.
        let closed = dir.join("closed.pdf");
        std::fs::write(&closed, b"earlier file").expect("closed file");
        let error = app.protect_to_path(&closed).expect_err("not confirmed");
        assert!(error.contains("already exists"), "{error}");
        assert_eq!(std::fs::read(&closed).expect("kept"), b"earlier file");
        assert_no_temporary_files(&dir);
        app.protect_replacing(&closed).expect("confirmed");
        let bytes = std::fs::read(&closed).expect("protected");
        assert!(open_encrypted(&bytes, Some(b"open-secret")).is_ok());
        assert_no_temporary_files(&dir);
        drop(app);
        std::fs::remove_dir_all(dir).expect("cleanup");
    }

    /// Offscreen pictures for the BUG-217 visual review.
    #[test]
    fn protect_refusal_pictures() {
        use crate::settings::ThemePreference;
        use crate::ui::shell::shots::{draw_with_scale, write_bmp};
        let Some(folder) = std::env::var_os("PDFXI_PROTECT_SHOTS").map(PathBuf::from) else {
            return;
        };
        std::fs::create_dir_all(&folder).expect("pictures");
        for (theme, label) in [
            (ThemePreference::Light, "light"),
            (ThemePreference::Dark, "dark"),
        ] {
            for width in [1200, 640] {
                for state in ["open", "exists"] {
                    let dir = temp_dir("refusal-pictures");
                    let taken = dir.join("report.pdf");
                    std::fs::copy(second_fixture(), &taken).expect("copy");
                    let mut app = PdfxiApp::new();
                    app.set_theme_for_picture(theme);
                    if state == "open" {
                        app.open_document(&taken);
                    }
                    app.open_document(&fixture());
                    app.handle_protect_command();
                    app.protect.user_password = "open-secret".to_owned();
                    app.protect_to_path(&taken).expect_err("refused");
                    let frame = draw_with_scale(
                        &mut app,
                        egui::vec2(width as f32, 760.0),
                        None,
                        1.0,
                        &mut |app, ctx| app.frame_ui(ctx),
                    );
                    write_bmp(&folder.join(format!("{label}-{width}-{state}.bmp")), &frame);
                    drop(app);
                    std::fs::remove_dir_all(dir).expect("cleanup");
                }
            }
        }
    }

    /// BUG-084: on Windows the same file is reached through a different case.
    #[cfg(windows)]
    #[test]
    fn protect_refuses_a_case_variant_of_the_open_document() {
        let dir = temp_dir("guard-case");
        let source = dir.join("source.pdf");
        std::fs::copy(fixture(), &source).expect("copy the fixture");
        let mut app = PdfxiApp::new();
        app.open_document(&source);
        app.protect.user_password = "open-secret".to_owned();
        app.protect.owner_password = "owner-secret".to_owned();

        let variant = dir.join("SOURCE.PDF");
        assert!(
            app.protect_to_path(&variant).is_err(),
            "a case variant of the open path is the same file"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn protected_fixture_bytes(permissions: ProtectPermissions) -> (Vec<u8>, usize) {
        let session = DocumentSession::open(fixture()).expect("open the fixture");
        let pages = session.document().page_count().expect("source page count");
        let bytes = protect_document(
            session.document(),
            ProtectOptions::new(b"open-secret")
                .with_owner_password(b"owner-secret")
                .with_permissions(permissions),
        )
        .expect("protect the fixture");
        (bytes, pages)
    }

    #[test]
    fn verify_protected_file_accepts_a_real_protected_file() {
        let dir = temp_dir("verify-good");
        let path = dir.join("protected.pdf");
        let (bytes, pages) = protected_fixture_bytes(ProtectPermissions::ALL);
        std::fs::write(&path, &bytes).expect("write the protected file");
        verify_protected_file(
            &path,
            pages,
            b"open-secret",
            b"owner-secret",
            ProtectPermissions::ALL,
        )
        .expect("a real protected file verifies");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn verify_protected_file_rejects_bytes_that_do_not_open() {
        let dir = temp_dir("verify-junk");
        let path = dir.join("junk.pdf");
        std::fs::write(&path, b"this is not a pdf").expect("write junk");
        let error = verify_protected_file(
            &path,
            2,
            b"open-secret",
            b"owner-secret",
            ProtectPermissions::ALL,
        )
        .expect_err("junk must not verify");
        assert!(error.contains("opening password"), "{error}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn verify_protected_file_rejects_a_wrong_page_count() {
        let dir = temp_dir("verify-pages");
        let path = dir.join("protected.pdf");
        let (bytes, pages) = protected_fixture_bytes(ProtectPermissions::ALL);
        std::fs::write(&path, &bytes).expect("write the protected file");
        let error = verify_protected_file(
            &path,
            pages + 1,
            b"open-secret",
            b"owner-secret",
            ProtectPermissions::ALL,
        )
        .expect_err("a page mismatch must fail");
        assert!(error.contains("page"), "{error}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn verify_protected_file_rejects_the_wrong_owner_password() {
        let dir = temp_dir("verify-owner");
        let path = dir.join("protected.pdf");
        let (bytes, pages) = protected_fixture_bytes(ProtectPermissions::ALL);
        std::fs::write(&path, &bytes).expect("write the protected file");
        let error = verify_protected_file(
            &path,
            pages,
            b"open-secret",
            b"wrong-owner",
            ProtectPermissions::ALL,
        )
        .expect_err("a wrong owner password must fail");
        assert!(error.contains("owner password"), "{error}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn verify_protected_file_rejects_wrong_permission_flags() {
        let dir = temp_dir("verify-permissions");
        let path = dir.join("protected.pdf");
        let (bytes, pages) = protected_fixture_bytes(ProtectPermissions::READ_ONLY);
        std::fs::write(&path, &bytes).expect("write the protected file");
        let error = verify_protected_file(
            &path,
            pages,
            b"open-secret",
            b"owner-secret",
            ProtectPermissions::ALL,
        )
        .expect_err("a permission mismatch must fail");
        assert!(error.contains("permission"), "{error}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_verified_protected_removes_an_output_that_does_not_verify() {
        let dir = temp_dir("verify-cleanup");
        let path = dir.join("unverified.pdf");
        let error = save_verified_protected(
            &path,
            b"this is not a pdf",
            2,
            b"open-secret",
            b"owner-secret",
            ProtectPermissions::ALL,
            false,
        )
        .expect_err("junk must not be saved as a success");
        assert!(error.contains("did not verify"), "{error}");
        assert!(error.contains("removed"), "{error}");
        assert!(!path.exists(), "the unverified output must be removed");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn protect_with_only_an_open_password_still_verifies() {
        let dir = temp_dir("open-only");
        let output = dir.join("protected.pdf");
        let mut app = app_with_excel();
        app.protect.user_password = "open-only-secret".to_owned();
        app.protect.owner_password.clear();
        app.protect_to_path(&output)
            .expect("the effective owner password is the open password");
        assert!(app.protect.error.is_none(), "{:?}", app.protect.error);
        let bytes = std::fs::read(&output).expect("read the protected file");
        let (_, report) =
            open_encrypted(&bytes, Some(b"open-only-secret")).expect("reopen the protected file");
        assert_eq!(report.role, PasswordRole::Owner);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn protect_with_an_empty_open_password_still_verifies() {
        let dir = temp_dir("owner-only");
        let output = dir.join("protected.pdf");
        let mut app = app_with_excel();
        app.protect.user_password.clear();
        app.protect.owner_password = "owner-only-secret".to_owned();
        app.protect.allow_copy = false;
        app.protect.allow_annotate = false;
        app.protect_to_path(&output)
            .expect("an empty opening password with an owner password verifies");
        assert!(app.protect.error.is_none(), "{:?}", app.protect.error);
        let bytes = std::fs::read(&output).expect("read the protected file");
        let (_, report) = open_encrypted(&bytes, Some(b"")).expect("empty opening password");
        assert_eq!(report.role, PasswordRole::User);
        assert!(!report.permissions.allows(Permission::COPY));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn protect_refuses_a_hard_link_to_the_open_document() {
        let dir = temp_dir("guard-hardlink");
        let source = dir.join("source.pdf");
        std::fs::copy(fixture(), &source).expect("copy the fixture");
        let alias = dir.join("alias.pdf");
        std::fs::hard_link(&source, &alias).expect("create a hard link");
        let before = std::fs::read(&source).expect("read the source");
        let mut app = PdfxiApp::new();
        app.open_document(&source);
        assert!(app.state.active_tab_id().is_some(), "the copy opens");
        app.protect.user_password = "open-secret".to_owned();
        app.protect.owner_password = "owner-secret".to_owned();

        let error = app
            .protect_to_path(&alias)
            .expect_err("a hard link is the same file as the open document");
        assert!(
            error.contains("overwrite") || error.contains("open document"),
            "the refusal names the reason: {error}"
        );
        assert_eq!(
            std::fs::read(&source).expect("the source survives"),
            before,
            "the open document must be unchanged"
        );
        assert_eq!(
            std::fs::read(&alias).expect("the alias survives"),
            before,
            "the hard link must be unchanged"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_verified_protected_keeps_an_existing_destination_byte_for_byte() {
        let dir = temp_dir("atomic-failure");
        let path = dir.join("existing.pdf");
        let original = b"%PDF-1.7 an existing user file that must survive";
        std::fs::write(&path, original).expect("seed the destination");
        let error = save_verified_protected(
            &path,
            b"not a pdf",
            2,
            b"open-secret",
            b"owner-secret",
            ProtectPermissions::ALL,
            true,
        )
        .expect_err("junk must not verify");
        assert!(error.contains("did not verify"), "{error}");
        assert_eq!(
            std::fs::read(&path).expect("the existing file survives"),
            original,
            "a failed verification must not touch the existing destination"
        );
        assert_no_temporary_files(&dir);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn verify_protected_file_checks_the_stored_mask_even_for_the_owner_role() {
        let dir = temp_dir("verify-owner-mask");
        let path = dir.join("protected.pdf");
        // One password: reopening grants Owner (Permission::ALL), so a check
        // that consulted the role instead of /P would skip the mask entirely.
        let session = DocumentSession::open(fixture()).expect("open the fixture");
        let pages = session.document().page_count().expect("source page count");
        let bytes = protect_document(
            session.document(),
            ProtectOptions::new(b"single-secret").with_permissions(ProtectPermissions::READ_ONLY),
        )
        .expect("protect with one password");
        std::fs::write(&path, &bytes).expect("write the protected file");

        let error = verify_protected_file(
            &path,
            pages,
            b"single-secret",
            b"single-secret",
            ProtectPermissions::ALL,
        )
        .expect_err("the stored /P must be checked even when the role is Owner");
        assert!(error.contains("permission"), "{error}");
        verify_protected_file(
            &path,
            pages,
            b"single-secret",
            b"single-secret",
            ProtectPermissions::READ_ONLY,
        )
        .expect("the stored READ_ONLY mask verifies");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_failed_verification_through_protect_to_path_keeps_the_existing_file() {
        let dir = temp_dir("flow-failure");
        let output = dir.join("existing.pdf");
        let original = b"%PDF-1.7 an existing user file that must survive";
        std::fs::write(&output, original).expect("seed the destination");
        let mut app = app_with_excel();
        app.protect.user_password = "open-secret".to_owned();
        app.protect.owner_password = "owner-secret".to_owned();

        force_next_verification_failure();
        let error = app
            .protect_replacing(&output)
            .expect_err("the forced verification failure must be an error");
        assert!(error.contains("did not verify"), "{error}");
        assert!(
            app.protect
                .error
                .as_deref()
                .is_some_and(|shown| shown.contains("did not verify")),
            "the card shows the error: {:?}",
            app.protect.error
        );
        assert!(app.protect.result.is_none(), "no success message is shown");
        assert!(app.status().starts_with("Protect failed:"));
        assert_eq!(
            std::fs::read(&output).expect("the existing file survives"),
            original,
            "the public flow must leave the destination byte-identical"
        );
        assert_no_temporary_files(&dir);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn protect_replaces_an_existing_destination_only_after_verification() {
        let dir = temp_dir("atomic-success");
        let output = dir.join("existing.pdf");
        std::fs::write(&output, b"%PDF-1.7 an old file").expect("seed the destination");
        let mut app = app_with_excel();
        app.protect.user_password = "open-secret".to_owned();
        app.protect.owner_password = "owner-secret".to_owned();

        app.protect_replacing(&output)
            .expect("a verified protection replaces the destination");
        let bytes = std::fs::read(&output).expect("read the new destination");
        assert!(
            bytes.windows(8).any(|window| window == b"/Encrypt"),
            "the destination is the protected file"
        );
        let (_, report) =
            open_encrypted(&bytes, Some(b"open-secret")).expect("the destination reopens");
        assert_eq!(report.role, PasswordRole::User);
        assert_no_temporary_files(&dir);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn single_password_protection_verifies_its_restrictive_mask() {
        let dir = temp_dir("single-restricted");
        let output = dir.join("protected.pdf");
        let mut app = app_with_excel();
        app.protect.user_password = "single-secret".to_owned();
        app.protect.owner_password.clear();
        app.protect.allow_print = true;
        app.protect.allow_copy = false;
        app.protect.allow_annotate = false;
        app.protect.allow_forms = true;
        let expected = app
            .protect_permissions()
            .to_permission()
            .expect("consistent grants");

        app.protect_to_path(&output)
            .expect("single-password protection verifies the stored mask");
        let bytes = std::fs::read(&output).expect("read the protected file");
        assert_eq!(
            pdfxi_security::protect::stored_permission_mask(&bytes).expect("stored mask"),
            expected
        );
        assert_no_temporary_files(&dir);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn verify_protected_file_rejects_the_wrong_opening_password() {
        let dir = temp_dir("verify-open");
        let path = dir.join("protected.pdf");
        let (bytes, pages) = protected_fixture_bytes(ProtectPermissions::ALL);
        std::fs::write(&path, &bytes).expect("write the protected file");
        let error = verify_protected_file(
            &path,
            pages,
            b"wrong-open",
            b"owner-secret",
            ProtectPermissions::ALL,
        )
        .expect_err("a wrong opening password must fail");
        assert!(error.contains("opening password"), "{error}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Release timing probe for the Protect save path. Not part of the normal
    /// suite: run with `--release --ignored --nocapture` and point
    /// `PDFXI_TIMING_PDF` at a PDF.
    #[test]
    #[ignore = "timing probe; run with --release --ignored --nocapture"]
    fn protect_timing_probe() {
        let Ok(source) = std::env::var("PDFXI_TIMING_PDF") else {
            eprintln!("set PDFXI_TIMING_PDF to a PDF path");
            return;
        };
        let source = PathBuf::from(source);
        let session = DocumentSession::open(&source).expect("open the timing PDF");
        let pages = session.document().page_count().expect("page count");
        let output = source.with_file_name(format!("t0496-timing-out-{}.pdf", std::process::id()));
        let mut app = PdfxiApp::new();
        app.open_document(&source);
        let options = ProtectOptions::new(b"timing-secret")
            .with_owner_password(b"timing-owner")
            .with_permissions(app.protect_permissions());
        let start = std::time::Instant::now();
        let bytes = protect_document(session.document(), options).expect("protect");
        let protect_time = start.elapsed();
        let start = std::time::Instant::now();
        let (opened, _) = open_encrypted(&bytes, Some(b"timing-secret")).expect("open");
        let open_time = start.elapsed();
        let start = std::time::Instant::now();
        let role = password_role(&bytes, b"timing-owner").expect("authenticate the owner");
        let auth_time = start.elapsed();
        assert_eq!(opened.page_count().expect("page count"), pages);
        assert_eq!(role, PasswordRole::Owner);
        app.protect.user_password = "timing-secret".to_owned();
        app.protect.owner_password = "timing-owner".to_owned();
        let start = std::time::Instant::now();
        app.protect_to_path(&output).expect("protect_to_path");
        let total_time = start.elapsed();
        eprintln!(
            "TIMING {pages} pages: protect={protect_time:?} open={open_time:?} \
auth={auth_time:?} protect_to_path={total_time:?}"
        );
        let _ = std::fs::remove_file(&output);
    }

    #[test]
    fn empty_passwords_are_a_typed_error() {
        let dir = temp_dir("empty");
        let mut app = app_with_excel();
        let error = app
            .protect_to_path(&dir.join("empty.pdf"))
            .expect_err("both passwords empty");
        assert!(!error.is_empty());
        assert!(app.status().starts_with("Protect failed:"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn selected_permissions_follow_the_checkboxes() {
        let mut app = PdfxiApp::new();
        app.protect.allow_print = true;
        app.protect.allow_copy = false;
        app.protect.allow_annotate = false;
        app.protect.allow_forms = true;
        assert!(app.protect_selected_permission(Permission::PRINT));
        assert!(!app.protect_selected_permission(Permission::COPY));
        assert!(!app.protect_selected_permission(Permission::ANNOTATE));
        assert!(app.protect_selected_permission(Permission::FILL_FORMS));
    }

    // ---- BUG-083: every way of leaving the card clears the typed passwords ----

    /// Synthetic typed passwords for the close-path tests. No real secret is
    /// involved and no value is logged.
    const USER_SECRET: &str = "P@ssw0rd-user-91ab";
    const OWNER_SECRET: &str = "P@ssw0rd-owner-2c3d";
    const REMOVE_SECRET: &str = "P@ssw0rd-remove-7e8f";

    fn second_fixture() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/minimal.pdf")
    }

    fn forms_fixture() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/realworld/pdfxi-forms-selfmade.pdf")
    }

    fn type_close_path_secrets(app: &mut PdfxiApp) {
        app.protect.user_password = USER_SECRET.to_owned();
        app.protect.owner_password = OWNER_SECRET.to_owned();
        app.protect.remove_password = REMOVE_SECRET.to_owned();
    }

    fn assert_close_path_secrets_gone(app: &PdfxiApp) {
        assert!(
            app.protect.user_password.is_empty(),
            "the user password survived: {:?}",
            app.protect.user_password
        );
        assert!(
            app.protect.owner_password.is_empty(),
            "the owner password survived: {:?}",
            app.protect.owner_password
        );
        assert!(
            app.protect.remove_password.is_empty(),
            "the removal password survived: {:?}",
            app.protect.remove_password
        );
        let rendered = format!("{:?}", app.protect);
        for secret in [USER_SECRET, OWNER_SECRET, REMOVE_SECRET] {
            assert!(
                !rendered.contains(secret),
                "the closed card's Debug output leaked {secret:?}: {rendered:?}"
            );
        }
    }

    fn viewer_harness(app: PdfxiApp) -> Harness<'static, PdfxiApp> {
        viewer_harness_sized(app, 1280.0, 800.0)
    }

    fn viewer_harness_sized(app: PdfxiApp, width: f32, height: f32) -> Harness<'static, PdfxiApp> {
        let mut harness = Harness::builder()
            .with_size(egui::vec2(width, height))
            .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), app);
        harness.run_steps(4);
        harness
    }

    fn protect_open_app() -> PdfxiApp {
        let mut app = app_with_excel();
        app.dispatch(AppCommand::Protect, None);
        assert!(app.protect.open, "the Protect card opens for a document");
        type_close_path_secrets(&mut app);
        app
    }

    /// BUG-083: the title-bar X closes the card and erases the typed passwords;
    /// opening the card again shows empty boxes.
    #[test]
    fn closing_the_card_with_x_erases_the_typed_passwords() {
        let mut harness = viewer_harness(protect_open_app());
        harness.get_by_label("Close window").click();
        harness.run_steps(3);
        assert!(!harness.state().protect.open, "the X closes the card");
        assert_close_path_secrets_gone(harness.state());

        harness.state_mut().dispatch(AppCommand::Protect, None);
        harness.run_steps(2);
        assert!(harness.state().protect.open, "Protect reopens");
        assert_close_path_secrets_gone(harness.state());
        let field = harness.get_by_role_and_label(Role::PasswordInput, "Password to open the PDF");
        assert_eq!(
            field.accesskit_node().value().as_deref(),
            Some(""),
            "the reopened card shows an empty password box"
        );
    }

    /// BUG-083: Cancel is a close path and must clear the secrets too.
    #[test]
    fn cancel_closes_the_card_and_erases_the_typed_passwords() {
        let mut harness = viewer_harness(protect_open_app());
        harness.get_by_label("Cancel").click();
        harness.run_steps(3);
        assert!(!harness.state().protect.open, "Cancel closes the card");
        assert_close_path_secrets_gone(harness.state());
    }

    /// BUG-083: a card that was already open when Protect opened must not
    /// dismiss it on the first frame.
    #[test]
    fn an_already_open_card_does_not_dismiss_a_newly_opened_protect_card() {
        let mut app = app_with_excel();
        app.redact.open = true;
        app.dispatch(AppCommand::Protect, None);
        let harness = viewer_harness(app);
        assert!(
            harness.state().protect.open,
            "the Protect card stays open next to the card that was already open"
        );
    }

    /// BUG-083: the overwrite keeps the same allocation, so the old secret
    /// bytes are replaced before the buffer is released.
    #[test]
    fn scrub_secret_overwrites_the_buffer_then_clears_it() {
        let mut secret = "P@ssw0rd-scrub-4a5b".to_owned();
        let buffer = secret.as_ptr();
        let capacity = secret.capacity();
        scrub_secret(&mut secret);
        assert!(secret.is_empty());
        assert_eq!(
            secret.as_ptr(),
            buffer,
            "the overwrite must reuse the same allocation"
        );
        assert_eq!(
            secret.capacity(),
            capacity,
            "the overwrite must not reallocate"
        );
        let mut empty = String::new();
        scrub_secret(&mut empty);
        assert!(empty.is_empty());
    }

    /// BUG-097: the undo clear runs on the frame after the close, so the close
    /// path must request that frame instead of letting egui go idle with the
    /// password still in the text-edit undoer.
    #[test]
    fn closing_the_card_requests_the_frame_that_clears_the_undoer() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let mut app = app_with_excel();
        app.dispatch(AppCommand::Protect, None);
        type_close_path_secrets(&mut app);
        // Opening another document card closes Protect during a frame with no
        // input event, so only the close path can ask for the undo-clearing
        // frame. The click/key close paths already receive a repaint from the
        // input event itself and cannot isolate this request.
        app.protect.witnessed_cards = 0;
        app.redact.open = true;
        // A fresh context has no repaint pending, so the callback observes only
        // the requests made during this frame.
        let ctx = egui::Context::default();
        let requests = std::sync::Arc::new(AtomicUsize::new(0));
        let counter = std::sync::Arc::clone(&requests);
        ctx.set_request_repaint_callback(move |_| {
            counter.fetch_add(1, Ordering::SeqCst);
        });
        // The first pass consumes egui's initial "repaint twice" budget and
        // calls the callback at pass start. Two empty passes leave the next
        // pass with no pending repaint, so the callback then observes only the
        // request made by this close path.
        for _ in 0..2 {
            let _ = ctx.run(egui::RawInput::default(), |_ctx| {});
        }
        requests.store(0, Ordering::SeqCst);
        let _ = ctx.run(egui::RawInput::default(), |ctx| app.protect_card_ui(ctx));
        assert!(!app.protect.open, "another card closes Protect");
        assert!(
            requests.load(Ordering::SeqCst) > 0,
            "the close path must request the frame that clears the undo history"
        );
    }

    /// BUG-083: Escape is a close path and must clear the secrets too.
    #[test]
    fn escape_closes_the_card_and_erases_the_typed_passwords() {
        let mut harness = viewer_harness(protect_open_app());
        harness.key_press(egui::Key::Escape);
        harness.run_steps(3);
        assert!(!harness.state().protect.open, "Escape closes the card");
        assert_close_path_secrets_gone(harness.state());
    }

    /// BUG-083: opening another document card leaves the Protect card, so the
    /// typed passwords must not be kept for the next visit.
    #[test]
    fn another_card_closes_the_protect_card_and_erases_the_typed_passwords() {
        let mut harness = viewer_harness(protect_open_app());
        harness.state_mut().dispatch(AppCommand::Redact, None);
        harness.run_steps(3);
        assert!(harness.state().redact.open, "the Redact card opened");
        assert!(
            !harness.state().protect.open,
            "opening another card leaves the Protect card"
        );
        assert_close_path_secrets_gone(harness.state());
    }

    /// BUG-083: a tab switch and closing the document both clear the secrets.
    #[test]
    fn switching_tabs_or_closing_the_document_erases_the_typed_passwords() {
        let mut app = PdfxiApp::new();
        app.open_document(&fixture());
        app.open_document(&second_fixture());
        let second = app.state.active_tab_id().expect("the second tab");
        let first = app
            .state
            .tabs()
            .next()
            .map(|tab| tab.id())
            .expect("the first tab");

        app.activate_tab(first);
        app.dispatch(AppCommand::Protect, None);
        type_close_path_secrets(&mut app);
        app.activate_tab(second);
        assert!(!app.protect.open, "a tab switch closes the card");
        assert_close_path_secrets_gone(&app);

        app.activate_tab(first);
        app.dispatch(AppCommand::Protect, None);
        type_close_path_secrets(&mut app);
        app.close_active_tab();
        assert!(
            !app.protect.open,
            "closing the document closes the Protect card"
        );
        assert_close_path_secrets_gone(&app);
    }

    /// BUG-083: a successful protect erases the typed passwords and keeps the
    /// result line.
    #[test]
    fn a_successful_protect_erases_the_typed_passwords() {
        let dir = temp_dir("erase-after-protect");
        let output = dir.join("protected.pdf");
        let mut app = app_with_excel();
        type_close_path_secrets(&mut app);
        app.protect_to_path(&output).expect("protect the document");
        assert!(app.protect.result.is_some(), "the result line stays");
        assert_close_path_secrets_gone(&app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// BUG-083: a successful removal erases every typed password.
    #[test]
    fn a_successful_removal_erases_the_typed_passwords() {
        let dir = temp_dir("erase-after-removal");
        let protected = dir.join("protected.pdf");
        let decrypted = dir.join("decrypted.pdf");
        let mut app = app_with_excel();
        app.protect.user_password = "open-secret".to_owned();
        app.protect.owner_password = "owner-secret".to_owned();
        app.protect_to_path(&protected).expect("protect");
        app.protect.remove_password = "owner-secret".to_owned();
        app.remove_protection_from(&protected, "owner-secret", &decrypted)
            .expect("remove protection");
        assert_close_path_secrets_gone(&app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// BUG-083: no code may close the Protect card outside the one method that
    /// erases its passwords. A new close path that assigns `open = false`
    /// directly (or replaces the whole state) fails here.
    #[test]
    fn every_close_path_goes_through_the_shared_close_method() {
        fn scan(dir: &Path, findings: &mut Vec<String>) {
            for entry in std::fs::read_dir(dir).expect("read the source directory") {
                let path = entry.expect("a source entry").path();
                if path.is_dir() {
                    scan(&path, findings);
                    continue;
                }
                if path.extension().is_none_or(|extension| extension != "rs") {
                    continue;
                }
                let text = std::fs::read_to_string(&path).expect("read a source file");
                for (index, line) in text.lines().enumerate() {
                    let compact: String = line
                        .chars()
                        .filter(|character| !character.is_whitespace())
                        .collect();
                    // Built with `concat!` so this test's own source does not
                    // match the patterns it scans for.
                    for forbidden in [
                        concat!("protect", ".open", "=false"),
                        concat!("protect", "=ProtectUiState", "::default()"),
                        concat!("protect", "=Default", "::default()"),
                    ] {
                        if compact.contains(forbidden) {
                            findings.push(format!(
                                "{}:{}: {}",
                                path.display(),
                                index + 1,
                                line.trim()
                            ));
                        }
                    }
                }
            }
        }
        let mut findings = Vec::new();
        scan(
            &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut findings,
        );
        assert!(
            findings.is_empty(),
            "the Protect card must be closed through ProtectUiState::close so its \
             passwords are erased (BUG-083):\n{}",
            findings.join("\n")
        );
    }

    /// A turn runner that never answers until it is cancelled, so the assistant
    /// stays in the thinking state across the frames a test needs.
    struct CancelledRunner;

    impl TurnRunner for CancelledRunner {
        fn run(
            &self,
            _endpoint: &ServiceEndpoint,
            _request: TurnRequest,
            cancel: &CancelFlag,
        ) -> Result<TurnOutcome, AssistantError> {
            while !cancel.is_cancelled() {
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            Err(AssistantError::Cancelled)
        }
    }

    /// BUG-083 finding 1: egui keeps an undo history for the password fields, so
    /// Ctrl+Z after reopening must not restore a closed password.
    #[test]
    fn closing_clears_the_text_edit_undo_history() {
        let mut app = app_with_excel();
        app.dispatch(AppCommand::Protect, None);
        let mut harness = viewer_harness(app);
        harness
            .get_by_role_and_label(Role::PasswordInput, "Password to open the PDF")
            .click();
        harness.step();
        harness.event(egui::Event::Text(USER_SECRET.to_owned()));
        harness.step();
        // More than the undoer's 1 s stable time, so it snapshots the password.
        harness.run_steps(8);
        assert_eq!(
            harness.state().protect.user_password,
            USER_SECRET,
            "the typed password reached the bound field"
        );

        harness.get_by_label("Close window").click();
        harness.run_steps(3);
        assert!(!harness.state().protect.open);
        assert_close_path_secrets_gone(harness.state());

        harness.state_mut().dispatch(AppCommand::Protect, None);
        harness.run_steps(2);
        harness
            .get_by_role_and_label(Role::PasswordInput, "Password to open the PDF")
            .click();
        harness.step();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
        harness.run_steps(3);
        assert_eq!(
            harness.state().protect.user_password,
            "",
            "Ctrl+Z must not restore a password from the closed card"
        );
    }

    /// BUG-083 finding 4: the overwrite covers the whole allocation, not only
    /// the current length, so an earlier, longer password tail is gone too.
    #[test]
    fn overwrite_secret_fills_the_whole_capacity_with_nuls() {
        let mut secret = String::with_capacity(16);
        secret.push_str("P@ssw0rd-old-tail-that-was-longer");
        secret.truncate(8);
        let buffer = secret.as_ptr();
        let capacity = secret.capacity();
        assert!(capacity > secret.len(), "the buffer has spare capacity");
        let overwritten = overwrite_secret(&mut secret);
        assert_eq!(overwritten, capacity);
        assert_eq!(secret.len(), capacity, "the whole allocation is written");
        assert_eq!(secret.as_ptr(), buffer, "no reallocation");
        assert!(
            secret.as_bytes().iter().all(|&byte| byte == 0),
            "every byte including spare capacity is NUL"
        );
        secret.clear();
    }

    /// BUG-083 finding 1: the `TextEditState` stored for each password field
    /// has no undo entries after the close frame.
    #[test]
    fn closing_clears_the_stored_text_edit_undoer() {
        let mut app = app_with_excel();
        app.dispatch(AppCommand::Protect, None);
        let mut harness = viewer_harness(app);
        harness
            .get_by_role_and_label(Role::PasswordInput, "Password to open the PDF")
            .click();
        harness.step();
        harness.event(egui::Event::Text(USER_SECRET.to_owned()));
        harness.step();
        harness.run_steps(8);
        let ids: Vec<egui::Id> = harness
            .state()
            .protect
            .field_ids
            .iter()
            .flatten()
            .copied()
            .collect();
        assert_eq!(ids.len(), 3, "all three field ids were recorded");
        let before = egui::widgets::text_edit::TextEditState::load(&harness.ctx, ids[0])
            .expect("the first field state");
        assert!(
            !format!("{:?}", before.undoer()).contains("undo count: 0"),
            "precondition: the undoer holds the typed text"
        );

        harness.get_by_label("Close window").click();
        harness.run_steps(2);
        for id in ids {
            let state = egui::widgets::text_edit::TextEditState::load(&harness.ctx, id)
                .expect("the field state is kept");
            let debug = format!("{:?}", state.undoer());
            assert!(
                debug.contains("undo count: 0"),
                "the closed field kept its undo history: {debug}"
            );
        }
    }

    /// BUG-097: the process-exit path clears the recorded undo history with no
    /// later frame. This exercises the same helper `request_platform_close`
    /// calls just before `std::process::exit`.
    #[test]
    fn clear_undo_history_now_clears_the_stored_undoer() {
        let mut app = app_with_excel();
        app.dispatch(AppCommand::Protect, None);
        let mut harness = viewer_harness(app);
        harness
            .get_by_role_and_label(Role::PasswordInput, "Password to open the PDF")
            .click();
        harness.step();
        harness.event(egui::Event::Text(USER_SECRET.to_owned()));
        harness.step();
        harness.run_steps(8);
        let ids: Vec<egui::Id> = harness
            .state()
            .protect
            .field_ids
            .iter()
            .flatten()
            .copied()
            .collect();
        assert_eq!(ids.len(), 3, "all three field ids were recorded");
        let before = egui::widgets::text_edit::TextEditState::load(&harness.ctx, ids[0])
            .expect("the first field state");
        assert!(
            !format!("{:?}", before.undoer()).contains("undo count: 0"),
            "precondition: the undoer holds the typed text"
        );
        harness.state().protect.clear_undo_history_now(&harness.ctx);
        for id in ids {
            let state = egui::widgets::text_edit::TextEditState::load(&harness.ctx, id)
                .expect("the field state is kept");
            let debug = format!("{:?}", state.undoer());
            assert!(
                debug.contains("undo count: 0"),
                "the exit clear must empty the undo history: {debug}"
            );
        }
    }

    /// BUG-083 finding 2: Find claims Escape before the Protect card.
    #[test]
    fn escape_with_find_open_closes_find_only() {
        let mut app = app_with_excel();
        app.dispatch(AppCommand::OpenFind, None);
        app.dispatch(AppCommand::Protect, None);
        type_close_path_secrets(&mut app);
        let mut harness = viewer_harness(app);
        assert!(harness.state().find_open, "Find is open");
        harness.key_press(egui::Key::Escape);
        harness.run_steps(3);
        assert!(!harness.state().find_open, "Escape closes Find");
        assert!(
            harness.state().protect.open,
            "the Protect card keeps its typed password"
        );
        assert_eq!(harness.state().protect.user_password, USER_SECRET);
    }

    /// BUG-083 finding 2: a running assistant turn claims Escape before the card.
    #[test]
    fn escape_while_the_assistant_is_thinking_stops_it_only() {
        let mut app = app_with_excel();
        app.dispatch(AppCommand::Protect, None);
        type_close_path_secrets(&mut app);
        app.assistant_chat.set_runner(Arc::new(CancelledRunner));
        app.assistant_chat.set_input("question");
        let endpoint = ServiceEndpoint::explicit("http://127.0.0.1:1", "pw")
            .expect("an explicit loopback endpoint");
        let tab = app.state.active_tab_id();
        assert!(app.assistant_chat.begin(
            endpoint,
            ModelRef::new("provider", "model"),
            tab,
            "question".to_owned()
        ));
        let mut harness = viewer_harness(app);
        assert!(
            harness.state().assistant_chat.is_thinking(),
            "the turn is still running"
        );
        harness.key_press(egui::Key::Escape);
        harness.run_steps(3);
        assert!(
            !harness.state().assistant_chat.is_thinking(),
            "Escape stops the assistant turn"
        );
        assert!(
            harness.state().protect.open,
            "the Protect card keeps its typed password"
        );
        assert_eq!(harness.state().protect.user_password, USER_SECRET);
    }

    /// BUG-083 finding 2: the unsaved-changes prompt (drawn after the card)
    /// claims Escape, not the Protect card.
    #[test]
    fn escape_with_the_unsaved_changes_prompt_open_closes_the_prompt_only() {
        let mut app = app_with_excel();
        app.dispatch(AppCommand::Protect, None);
        type_close_path_secrets(&mut app);
        let id = app.state.active_tab_id().expect("a tab is open");
        app.pending_close = Some(PendingClose {
            id,
            title: "report.pdf".to_owned(),
        });
        let mut harness = viewer_harness(app);
        harness.key_press(egui::Key::Escape);
        harness.run_steps(3);
        assert!(
            harness.state().pending_close.is_none(),
            "Escape cancels the unsaved-changes prompt"
        );
        assert!(
            harness.state().protect.open,
            "the Protect card keeps its typed password"
        );
        assert_eq!(harness.state().protect.user_password, USER_SECRET);
    }

    /// BUG-083 finding 2: the password prompt claims Escape before the card.
    #[test]
    fn escape_with_the_password_prompt_open_closes_the_prompt_only() {
        let mut app = app_with_excel();
        app.dispatch(AppCommand::Protect, None);
        type_close_path_secrets(&mut app);
        app.password_prompt = Some(PasswordPrompt::new(Path::new("locked.pdf")));
        let mut harness = viewer_harness(app);
        harness.key_press(egui::Key::Escape);
        harness.run_steps(3);
        assert!(
            !harness.state().password_prompt_open(),
            "Escape cancels the password prompt"
        );
        assert!(
            harness.state().protect.open,
            "the Protect card keeps its typed password"
        );
        assert_eq!(harness.state().protect.user_password, USER_SECRET);
    }

    /// BUG-097: a real annotation thread `egui::Window` is drawn before the
    /// Protect card and reads Escape without consuming it. The press must close
    /// the thread and keep the typed password.
    #[test]
    fn escape_with_the_annotation_popup_open_keeps_the_protect_card() {
        let mut app = app_with_excel();
        // A real note in the real document gives `annotation_popup_ui` a
        // selected entry to draw; setting `popup_open` alone is not enough.
        app.dispatch(
            AppCommand::AddNote {
                page: 0,
                x: 72.0,
                y: 500.0,
                contents: "Root comment".to_owned(),
            },
            None,
        );
        let handle = app
            .annotations()
            .first()
            .expect("AddNote creates one annotation")
            .view
            .id
            .clone();
        app.dispatch(AppCommand::Protect, None);
        type_close_path_secrets(&mut app);
        app.open_annotation_popup(0, &handle);
        let mut harness = viewer_harness(app);
        assert!(
            harness.state().comments.popup_open,
            "precondition: the thread popup is open"
        );
        assert!(
            harness.query_by_label_contains("Comment -").is_some(),
            "precondition: the full frame actually drew the thread window"
        );
        harness.key_press(egui::Key::Escape);
        harness.run_steps(3);
        assert!(
            !harness.state().comments.popup_open,
            "Escape closes the annotation thread window"
        );
        assert!(
            harness.state().protect.open,
            "the Protect card keeps its typed password"
        );
        assert_eq!(harness.state().protect.user_password, USER_SECRET);
    }

    /// BUG-097: a real focused form text editor on the self-made AcroForm
    /// fixture reads Escape before the Protect card. The press must cancel the
    /// draft and keep the typed password.
    #[test]
    fn escape_with_a_real_form_editor_keeps_the_protect_card() {
        let mut app = PdfxiApp::new();
        assert!(matches!(
            app.open_document(&forms_fixture()),
            crate::OpenOutcome::Opened { .. }
        ));
        app.dispatch(AppCommand::Protect, None);
        type_close_path_secrets(&mut app);
        app.focus_form_widget("text-field", 0, [200.0, 200.0]);
        app.forms.draft = "B097-form-draft".to_owned();
        assert_eq!(app.forms.active.as_deref(), Some("text-field"));
        let mut harness = viewer_harness(app);
        assert_eq!(
            harness.state().forms.active.as_deref(),
            Some("text-field"),
            "precondition: the real editor is focused"
        );
        harness.key_press(egui::Key::Escape);
        harness.run_steps(3);
        assert!(
            harness.state().protect.open,
            "the Protect card keeps its typed password"
        );
        assert_eq!(harness.state().protect.user_password, USER_SECRET);
        assert!(
            harness.state().forms.active.is_none(),
            "the real editor handled Escape and cancelled the draft"
        );
        assert!(
            harness.state().forms.draft.is_empty(),
            "the cancelled draft was scrubbed"
        );
    }

    /// BUG-097: a focused field on a read-only tab never draws an editor, so it
    /// must not keep the Protect card from closing on Escape.
    #[test]
    fn escape_with_a_read_only_focused_field_closes_the_protect_card() {
        let mut app = PdfxiApp::new();
        assert!(matches!(
            app.open_document(&forms_fixture()),
            crate::OpenOutcome::Opened { .. }
        ));
        app.dispatch(AppCommand::Protect, None);
        type_close_path_secrets(&mut app);
        let id = app.state.active_tab_id().expect("a tab is open");
        app.read_only_tabs.insert(id);
        // A focused field that cannot draw its editor leaves `forms.active` set
        // while nothing handles Escape.
        app.forms.active = Some("text-field".to_owned());
        app.forms.focus_index = 0;
        let mut harness = viewer_harness(app);
        assert_eq!(
            harness.state().forms.active.as_deref(),
            Some("text-field"),
            "precondition: the field still looks focused"
        );
        harness.key_press(egui::Key::Escape);
        harness.run_steps(3);
        assert!(
            !harness.state().protect.open,
            "a read-only focused field must not block Escape"
        );
        assert_close_path_secrets_gone(harness.state());
    }

    /// BUG-125: the old confirmation inferred "the editor handled Escape" from
    /// `forms.active` becoming `None`. A same-frame non-Escape clear (the click
    /// that commits the field, through the same `set_form_text` path) also
    /// clears `active` and must not keep Protect open. With the editor
    /// consuming Escape itself, only a consumed key can keep the card open.
    #[test]
    fn a_same_frame_click_commit_does_not_hold_the_escape_claim() {
        let mut app = PdfxiApp::new();
        assert!(matches!(
            app.open_document(&forms_fixture()),
            crate::OpenOutcome::Opened { .. }
        ));
        app.dispatch(AppCommand::Protect, None);
        type_close_path_secrets(&mut app);
        app.focus_form_widget("text-field", 0, [200.0, 200.0]);
        app.forms.draft = "B125-form-draft".to_owned();
        let mut harness = viewer_harness(app);
        assert_eq!(
            harness.state().forms.active.as_deref(),
            Some("text-field"),
            "precondition: the real editor is focused"
        );
        // Queue the Escape, then commit the field through the click path before
        // the frame runs. `active` is already `None` when the page is drawn, so
        // no editor consumes the key; the clear came from the commit, not from
        // the editor's Escape handler.
        harness.key_press(egui::Key::Escape);
        harness
            .state_mut()
            .set_form_text("text-field", "B125-form-committed");
        assert!(
            harness.state().forms.active.is_none(),
            "precondition: the click commit cleared the field"
        );
        harness.run_steps(3);
        assert!(
            !harness.state().protect.open,
            "a non-Escape clear must not keep the Escape claim"
        );
        assert_close_path_secrets_gone(harness.state());
    }

    /// BUG-097: an egui popup drawn before the Protect card (the title-bar
    /// Settings menu is an `egui::Popup`) reads Escape without consuming it.
    /// The press must close the popup and keep the typed password.
    #[test]
    fn escape_with_a_title_bar_popup_open_keeps_the_protect_card() {
        let mut app = app_with_excel();
        app.dispatch(AppCommand::Protect, None);
        type_close_path_secrets(&mut app);
        let mut harness = viewer_harness(app);
        harness.get_by_label("Settings").click();
        harness.run_steps(2);
        assert!(
            egui::Popup::is_any_open(&harness.ctx),
            "precondition: the Settings popup is open"
        );
        harness.key_press(egui::Key::Escape);
        harness.run_steps(3);
        assert!(
            harness.state().protect.open,
            "the Protect card keeps its typed password"
        );
        assert_eq!(harness.state().protect.user_password, USER_SECRET);
    }

    /// BUG-097: the bottom-bar More menu is an `egui::Popup` drawn before the
    /// Protect card. In the narrowest window it is the only way to reach those
    /// controls; its Escape must not also close and wipe the card.
    #[test]
    fn escape_with_the_bottom_bar_more_menu_open_keeps_the_protect_card() {
        let mut app = app_with_excel();
        app.dispatch(AppCommand::Protect, None);
        type_close_path_secrets(&mut app);
        let [width, height] = crate::ui::MIN_WINDOW;
        let mut harness = viewer_harness_sized(app, width, height);
        harness.set_size(egui::vec2(width, height));
        harness.run_steps(3);
        harness.get_by_label("More view options").click();
        harness.run_steps(3);
        assert!(
            egui::Popup::is_any_open(&harness.ctx),
            "precondition: the More menu is open"
        );
        harness.key_press(egui::Key::Escape);
        harness.run_steps(3);
        assert!(
            harness.state().protect.open,
            "the Protect card keeps its typed password"
        );
        assert_eq!(harness.state().protect.user_password, USER_SECRET);
    }

    /// BUG-083 finding 3: a removal that reopens the card must prime the
    /// already-open cards, so the next frame does not close it and lose the
    /// result and decrypted-copy lines.
    #[test]
    fn removal_keeps_the_card_open_when_another_card_is_already_open() {
        let dir = temp_dir("removal-with-card");
        let protected = dir.join("protected.pdf");
        let decrypted = dir.join("decrypted.pdf");
        let mut app = app_with_excel();
        app.protect.user_password = "open-secret".to_owned();
        app.protect.owner_password = "owner-secret".to_owned();
        app.protect_to_path(&protected).expect("protect");
        app.redact.open = true;
        app.remove_protection_from(&protected, "owner-secret", &decrypted)
            .expect("remove protection");
        assert!(app.protect.open, "the success path reopens the card");

        let harness = viewer_harness(app);
        assert!(
            harness.state().protect.open,
            "the card stays open next to an already-open card"
        );
        assert!(
            harness
                .state()
                .protect
                .result
                .as_deref()
                .is_some_and(|result| result.contains("Protection removed")),
            "the result line survives: {:?}",
            harness.state().protect.result
        );
        assert_eq!(
            harness.state().protect.decrypted_path.as_deref(),
            Some(decrypted.as_path())
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// BUG-083 finding 6: a platform close request that may still be cancelled
    /// must not erase the typed passwords. Only a real close does.
    #[test]
    fn a_cancelled_platform_close_keeps_the_typed_passwords() {
        let mut app = app_with_excel();
        app.dispatch(AppCommand::Protect, None);
        type_close_path_secrets(&mut app);
        let ctx = egui::Context::default();
        let mut input = egui::RawInput::default();
        input.viewports.insert(
            egui::ViewportId::ROOT,
            egui::ViewportInfo {
                events: vec![egui::ViewportEvent::Close],
                ..egui::ViewportInfo::default()
            },
        );
        let _ = ctx.run(input, |ctx| app.protect_card_ui(ctx));
        assert!(
            app.protect.open,
            "a close request that can be cancelled keeps the card"
        );
        assert_eq!(app.protect.user_password, USER_SECRET);
    }

    /// BUG-131: the Remove and Protect actions are pinned in the footer, never
    /// share a rectangle, stay inside the card and each takes the pointer.
    ///
    /// Before the fix Remove ended the scrolling body: at 1280x800 its lower
    /// part sat under the footer (rects intersected and a click could not reach
    /// it), and at 800x600 it was scrolled out of the card entirely. The hover
    /// check is the hit test: egui gives the pointer to the topmost widget, so
    /// a covered or clipped button is not hovered at its centre.
    #[test]
    fn protect_actions_do_not_overlap_and_are_pointer_reachable() {
        use crate::settings::ThemePreference;
        use crate::ui::shell::widgets::{painted_buttons, reset_painted_buttons};

        for (width, height) in [(1280.0_f32, 800.0_f32), (800.0, 600.0)] {
            for theme in [ThemePreference::Light, ThemePreference::Dark] {
                let mut app = protect_open_app();
                app.set_theme_for_picture(theme);
                let mut harness = viewer_harness_sized(app, width, height);

                let remove = harness.get_by_label("Remove protection...").rect();
                let protect = harness.get_by_label("Protect and save as...").rect();
                let card = harness
                    .ctx
                    .memory(|memory| memory.area_rect(egui::Id::new("Protect PDF")))
                    .expect("the Protect card was drawn");
                assert!(
                    !remove.intersects(protect),
                    "{width}x{height} {theme:?}: Remove {remove:?} overlaps Protect {protect:?}"
                );
                assert!(
                    card.contains_rect(remove),
                    "{width}x{height} {theme:?}: Remove {remove:?} is outside the card {card:?}"
                );
                assert!(
                    card.contains_rect(protect),
                    "{width}x{height} {theme:?}: Protect {protect:?} is outside the card {card:?}"
                );

                for (label, rect, other) in [
                    ("Remove protection...", remove, "Protect and save as..."),
                    ("Protect and save as...", protect, "Remove protection..."),
                ] {
                    reset_painted_buttons();
                    harness.hover_at(rect.center());
                    // egui hit-tests the previous frame's rectangles, so the
                    // hover of the moved pointer shows on the second frame.
                    harness.run_steps(2);
                    let painted = painted_buttons();
                    let hovered = |wanted: &str| {
                        painted
                            .iter()
                            .rev()
                            .find(|button| button.label == wanted)
                            .is_some_and(|button| button.hovered)
                    };
                    assert!(
                        hovered(label),
                        "{width}x{height} {theme:?}: {label} at {rect:?} does not take the \
                         pointer; hovered buttons were {:?}",
                        painted
                            .iter()
                            .filter(|button| button.hovered)
                            .map(|button| button.label.as_str())
                            .collect::<Vec<_>>()
                    );
                    assert!(
                        !hovered(other),
                        "{width}x{height} {theme:?}: hovering {label} also reports {other}"
                    );
                }
            }
        }
    }
}
