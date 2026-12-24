//! Session-backed document actions: open, save, save-as, undo/redo, passwords.
//!
//! The app keeps one [`DocumentSession`] per tab. View-only state (zoom,
//! scroll, page) stays on [`crate::DocumentTab`]; byte-changing edits go through
//! the session so undo, redo and atomic save are available. This module owns the
//! pure close-plan decision and the small prompt-state structs the dialogs use.

use std::fmt;
use std::path::{Path, PathBuf};

use pdfxi_document::{DocumentSession, SessionError};
use pdfxi_edit::{Point, Rect};
use pdfxi_security::Permission;

use crate::canvas::{CanvasRect, rotate_point, unrotate_point};
use crate::tabs::{display_name_from_path, normalize_path_key};
use crate::ui::{ErrorKind, PdfxiApp};
use crate::{OpenOutcome, Rotation};

/// Hard upper bound for a document opened by the app.
const MAX_DOCUMENT_BYTES: u64 = 2 * 1024 * 1024 * 1024;

/// What the user chose in the unsaved-changes prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseChoice {
    /// Save the document, then close it.
    Save,
    /// Close without saving.
    Discard,
    /// Leave the tab open.
    Cancel,
}

/// The action a close request needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClosePlan {
    /// Close immediately; the document is clean.
    CloseNow,
    /// Ask the user first; the document is dirty.
    Prompt,
    /// Save, then close.
    SaveThenClose,
    /// Keep the tab open.
    KeepOpen,
}

/// Decide how a close request proceeds.
///
/// A clean tab never prompts. A dirty tab prompts when no choice was supplied;
/// Save and Discard both close after their step, Cancel keeps it open.
#[must_use]
pub fn plan_close(dirty: bool, choice: Option<CloseChoice>) -> ClosePlan {
    match (dirty, choice) {
        (false, _) => ClosePlan::CloseNow,
        (true, None) => ClosePlan::Prompt,
        (true, Some(CloseChoice::Save)) => ClosePlan::SaveThenClose,
        (true, Some(CloseChoice::Discard)) => ClosePlan::CloseNow,
        (true, Some(CloseChoice::Cancel)) => ClosePlan::KeepOpen,
    }
}

/// Whether a save error is the external-change conflict that offers Save As.
#[must_use]
pub fn save_conflict_offers_save_as(error: &SessionError) -> bool {
    matches!(error, SessionError::ExternallyModified { .. })
}

/// A password or pairing secret that must never appear in debug output.
///
/// The value is kept intact so it can be handed to the call that consumes it,
/// but [`fmt::Debug`] always prints `"<redacted>"`. Build one with
/// [`SecretText::new`] and read it with [`SecretText::expose`] only at the
/// boundary that needs the secret; never log the result.
#[derive(Clone, PartialEq, Eq)]
pub struct SecretText(String);

impl SecretText {
    /// Wrap a secret value.
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// The secret value, for the call that consumes it.
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SecretText {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("<redacted>")
    }
}

/// State for the password modal.
#[derive(Clone)]
pub(crate) struct PasswordPrompt {
    /// Document being opened.
    pub(crate) path: PathBuf,
    /// File name shown in the modal.
    pub(crate) title: String,
    /// Masked field contents.
    pub(crate) input: String,
    /// Typed error from the previous attempt, if any.
    pub(crate) error: Option<String>,
    /// Whether the typed password is readable on screen.
    pub(crate) reveal: bool,
    /// Whether the box still has to take the keyboard.
    pub(crate) focus_pending: bool,
}

impl PasswordPrompt {
    pub(crate) fn new(path: &Path) -> Self {
        Self {
            path: path.to_path_buf(),
            title: display_name_from_path(path),
            input: String::new(),
            error: None,
            reveal: false,
            focus_pending: true,
        }
    }
}

impl fmt::Debug for PasswordPrompt {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("PasswordPrompt")
            .field("path", &self.path)
            .field("title", &self.title)
            .field("input", &"<redacted>")
            .field("error", &self.error)
            .field("reveal", &self.reveal)
            .field("focus_pending", &self.focus_pending)
            .finish()
    }
}

/// State for the unsaved-changes prompt.
#[derive(Debug, Clone)]
pub(crate) struct PendingClose {
    /// Tab waiting to close.
    pub(crate) id: crate::TabId,
    /// Title shown in the prompt.
    pub(crate) title: String,
}

/// State for the external-modification dialog.
#[derive(Debug, Clone)]
pub(crate) struct SaveConflict {
    /// Tab whose save conflicted.
    pub(crate) id: crate::TabId,
    /// Path that changed on disk.
    pub(crate) path: PathBuf,
}

impl PdfxiApp {
    /// Open a path through a session, optionally with a password.
    pub(crate) fn open_document_session(
        &mut self,
        path: &Path,
        password: Option<&[u8]>,
    ) -> OpenOutcome {
        if let Some(id) = self.existing_tab_for(path) {
            let _ = self.state.activate_tab(id);
            self.on_active_tab_changed();
            return OpenOutcome::Focused { id };
        }
        if let Ok(metadata) = std::fs::metadata(path)
            && metadata.len() > MAX_DOCUMENT_BYTES
        {
            let message = "This PDF is too large (limit 2 GiB).".to_owned();
            self.show_error(ErrorKind::FileTooLarge, &message);
            return OpenOutcome::Failed { message };
        }
        match DocumentSession::open_with_password(path, password) {
            Ok(session) => {
                let read_only = session
                    .decryption_report()
                    .is_some_and(|report| !report.permissions.allows(Permission::MODIFY));
                let id = self.state.open_path(path);
                if read_only {
                    self.read_only_tabs.insert(id);
                }
                self.sessions.insert(id, session);
                self.finish_new_tab(id);
                // A signed PDF shows its chip and verification panel
                // immediately, once per opened document; an unsigned one
                // clears the previous readout without an error.
                self.verify_signature_on_open(id);
                if let Some(signer) = self
                    .signing
                    .verification
                    .as_ref()
                    .map(|verification| verification.signer_subject().to_owned())
                {
                    self.mark_returned_signature(path, Some(&signer));
                }
                self.sync_tab_dirty(id);
                self.refresh_annotations();
                self.refresh_forms();
                self.refresh_bookmarks();
                self.refresh_renderer_for_active_tab();
                let title = self.state.tab_title(id).unwrap_or_default();
                self.library.record_open(path, &title, 0);
                let opened_name = path.file_name().map_or_else(
                    || path.display().to_string(),
                    |name| name.to_string_lossy().into_owned(),
                );
                self.notify_real_event("Document opened", &opened_name);
                // A renderer failure above already put a summary in the status
                // line; a later success line must not overwrite it, and the
                // success line uses the file name, never the full path.
                self.set_open_success_status(&opened_name);
                OpenOutcome::Opened { id }
            }
            Err(SessionError::PasswordRequired) => {
                self.password_prompt = Some(PasswordPrompt::new(path));
                self.status = "Password required".to_owned();
                OpenOutcome::PasswordRequired {
                    path: path.to_path_buf(),
                }
            }
            Err(SessionError::WrongPassword) if password.is_some() => {
                let prompt = self
                    .password_prompt
                    .get_or_insert_with(|| PasswordPrompt::new(path));
                prompt.error = Some(SessionError::WrongPassword.to_string());
                // Put the caret back in the box so the next try can be typed.
                prompt.focus_pending = true;
                self.status = SessionError::WrongPassword.to_string();
                OpenOutcome::PasswordRequired {
                    path: path.to_path_buf(),
                }
            }
            Err(error) => {
                let message = error.to_string();
                self.show_error(ErrorKind::OpenFailed, &message);
                OpenOutcome::Failed { message }
            }
        }
    }

    /// Replace the status with the open success line only when no banner is
    /// visible.
    ///
    /// A renderer failure during the same open sets the banner and its summary;
    /// that summary must stay in the status line. The line uses the file name so
    /// the status bar never shows a full path.
    pub(crate) fn set_open_success_status(&mut self, opened_name: &str) {
        self.set_status_unless_banner(format!("Opened {opened_name}"));
    }

    /// Set a success line only when no error banner is visible.
    ///
    /// Every action that can fail during the same command must use this: a
    /// renderer or loader failure sets the banner and its summary, and a later
    /// success line would otherwise replace that summary with misleading text.
    pub(crate) fn set_status_unless_banner(&mut self, status: String) {
        if self.open_error_banner.is_none() {
            self.status = status;
        }
    }

    /// Retry opening the prompted document with `password`.
    ///
    /// Returns `true` when a tab opened.
    pub fn open_with_password(&mut self, path: &Path, password: &str) -> bool {
        match self.open_document_session(path, Some(password.as_bytes())) {
            OpenOutcome::Opened { .. } | OpenOutcome::Focused { .. } => {
                self.password_prompt = None;
                true
            }
            _ => false,
        }
    }

    /// Submit the currently prompted password.
    pub(crate) fn submit_password(&mut self, password: SecretText) {
        let Some(path) = self
            .password_prompt
            .as_ref()
            .map(|prompt| prompt.path.clone())
        else {
            return;
        };
        if self.open_with_password(&path, password.expose()) {
            self.set_status_unless_banner("Document unlocked".to_owned());
        }
    }

    /// Cancel the password prompt; no tab opens and the status line says so.
    ///
    /// The user chose this, so it is not an error (BUG-233).
    pub fn cancel_password_prompt(&mut self) {
        if let Some(prompt) = self.password_prompt.take() {
            self.set_status_unless_banner(format!(
                "{} was not opened: it needs a password",
                prompt.title
            ));
        }
    }

    /// Whether the password modal is open.
    #[must_use]
    pub fn password_prompt_open(&self) -> bool {
        self.password_prompt.is_some()
    }

    /// The typed error shown in the password modal, if any.
    #[must_use]
    pub fn password_prompt_error(&self) -> Option<&str> {
        self.password_prompt
            .as_ref()
            .and_then(|prompt| prompt.error.as_deref())
    }

    /// Whether the active tab's permissions deny modification.
    #[must_use]
    pub fn active_is_read_only(&self) -> bool {
        self.state
            .active_tab_id()
            .is_some_and(|id| self.read_only_tabs.contains(&id))
    }

    /// Whether the active session can undo.
    #[must_use]
    pub fn can_undo(&self) -> bool {
        self.state
            .active_tab_id()
            .and_then(|id| self.sessions.get(&id))
            .is_some_and(DocumentSession::can_undo)
            && !self.active_is_read_only()
    }

    /// Whether the active session can redo.
    #[must_use]
    pub fn can_redo(&self) -> bool {
        self.state
            .active_tab_id()
            .and_then(|id| self.sessions.get(&id))
            .is_some_and(DocumentSession::can_redo)
            && !self.active_is_read_only()
    }

    /// Save the active document through its session.
    pub fn save_active_document(&mut self) -> Result<(), SessionError> {
        let Some(id) = self.state.active_tab_id() else {
            return Err(SessionError::NoPath);
        };
        self.save_tab_by_id(id)
    }

    /// A close prompt can refer to a background tab. Never fall back to the
    /// foreground tab when resolving that document's conflict.
    fn save_target_id(&self) -> Option<crate::TabId> {
        self.save_conflict
            .as_ref()
            .map(|conflict| conflict.id)
            .or_else(|| self.state.active_tab_id())
    }

    fn finish_conflict_save(&mut self, id: crate::TabId) {
        if self.save_conflict.take().is_some()
            && self
                .pending_close
                .as_ref()
                .is_some_and(|pending| pending.id == id)
        {
            // The requested save already succeeded. Do not save twice or
            // leave a stale Discard prompt over the next document.
            self.pending_close = None;
            self.force_close_tab(id);
        }
    }

    /// Save the conflicted document (otherwise the active one) to a new path.
    pub fn save_active_as(&mut self, path: &Path) -> Result<(), SessionError> {
        let Some(id) = self.save_target_id() else {
            return Err(SessionError::NoPath);
        };
        let destination = std::fs::canonicalize(path).ok();
        if self.existing_tab_for(path).is_some_and(|other| other != id)
            || destination.as_ref().is_some_and(|resolved| {
                self.state.tabs().any(|tab| {
                    tab.id() != id
                        && tab
                            .path()
                            .and_then(|p| std::fs::canonicalize(p).ok())
                            .as_ref()
                            == Some(resolved)
                })
            })
        {
            return Err(SessionError::Io(std::io::Error::new(
                std::io::ErrorKind::AlreadyExists,
                "That file is open in another tab. Choose a different name.",
            )));
        }
        let result = {
            let Some(session) = self.sessions.get_mut(&id) else {
                return Err(SessionError::NoPath);
            };
            session.save_as(path)
        };
        result?;
        // A same-file Save As (directly or through an alias) keeps the
        // session's existing path; bind the tab to that path so the tab key
        // and session path never diverge.
        let saved_path = self
            .sessions
            .get(&id)
            .and_then(|session| session.path())
            .map_or_else(|| path.to_path_buf(), Path::to_path_buf);
        if let Some(tab) = self.state.tab_mut(id) {
            tab.replace_path(&saved_path);
        }
        self.sync_tab_dirty(id);
        self.refresh_renderer_for_active_tab();
        let saved_name = saved_path.file_name().map_or_else(
            || saved_path.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        );
        self.status = format!("Saved {saved_name}");
        self.notify_real_event("Document saved", &saved_name);
        self.finish_conflict_save(id);
        Ok(())
    }

    /// Save over an external change after the user confirms.
    pub fn save_forced_active(&mut self) -> Result<(), SessionError> {
        let Some(id) = self.save_target_id() else {
            return Err(SessionError::NoPath);
        };
        let result = {
            let Some(session) = self.sessions.get_mut(&id) else {
                return Err(SessionError::NoPath);
            };
            session.save_forced()
        };
        result?;
        self.sync_tab_dirty(id);
        self.status = "Saved over the external change".to_owned();
        let saved_name = self
            .state
            .tab(id)
            .and_then(|tab| tab.path())
            .and_then(|path| path.file_name())
            .map_or_else(
                || "document".to_owned(),
                |name| name.to_string_lossy().into_owned(),
            );
        self.notify_real_event("Document saved", &saved_name);
        self.finish_conflict_save(id);
        Ok(())
    }

    /// Show the native Save As picker and save through it.
    pub(crate) fn save_as_dialog(&mut self) {
        let Some(tab) = self.save_target_id().and_then(|id| self.state.tab(id)) else {
            return;
        };
        let suggested = tab
            .path()
            .and_then(|path| path.file_name())
            .and_then(|name| name.to_str())
            .unwrap_or("document.pdf")
            .to_owned();
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Save PDF as")
            .add_filter("PDF documents", &["pdf"])
            .set_file_name(&suggested)
            .save_file()
            && let Err(error) = self.save_active_as(&path)
        {
            self.show_error(ErrorKind::SaveFailed, error.to_string());
        }
    }

    /// Undo the newest session revision.
    pub fn undo_document(&mut self) -> Result<(), SessionError> {
        if self.active_is_read_only() {
            self.status = "The document permissions do not allow modification".to_owned();
            return Ok(());
        }
        let Some(id) = self.state.active_tab_id() else {
            return Err(SessionError::NothingToUndo);
        };
        let result = {
            let Some(session) = self.sessions.get_mut(&id) else {
                return Err(SessionError::NothingToUndo);
            };
            session.undo()
        };
        result?;
        self.after_session_edit(id);
        self.status = "Undo".to_owned();
        Ok(())
    }

    /// Redo the most recently undone revision.
    pub fn redo_document(&mut self) -> Result<(), SessionError> {
        if self.active_is_read_only() {
            self.status = "The document permissions do not allow modification".to_owned();
            return Ok(());
        }
        let Some(id) = self.state.active_tab_id() else {
            return Err(SessionError::NothingToRedo);
        };
        let result = {
            let Some(session) = self.sessions.get_mut(&id) else {
                return Err(SessionError::NothingToRedo);
            };
            session.redo()
        };
        result?;
        self.after_session_edit(id);
        self.status = "Redo".to_owned();
        Ok(())
    }

    /// Set the active document's Info title through a session edit.
    pub fn set_active_document_title(&mut self, title: &str) -> Result<(), SessionError> {
        if self.active_is_read_only() {
            self.status = "The document permissions do not allow modification".to_owned();
            return Ok(());
        }
        let Some(id) = self.state.active_tab_id() else {
            return Err(SessionError::NoPath);
        };
        let result = {
            let Some(session) = self.sessions.get_mut(&id) else {
                return Err(SessionError::NoPath);
            };
            session.edit(|document| {
                let mut info = document.info()?.unwrap_or_default();
                info.title = Some(title.to_owned());
                document.set_info(&info)?;
                Ok(())
            })
        };
        result?;
        self.sync_tab_dirty(id);
        self.refresh_renderer_for_active_tab();
        self.status = "Document title changed".to_owned();
        Ok(())
    }

    /// Ask to close a tab, prompting when it has unsaved changes.
    pub(crate) fn request_close_tab(&mut self, id: crate::TabId) {
        let dirty = self.sessions.get(&id).map_or_else(
            || self.state.tab(id).is_some_and(|tab| tab.is_dirty()),
            DocumentSession::is_dirty,
        );
        match plan_close(dirty, None) {
            ClosePlan::CloseNow => {
                let _ = self.force_close_tab(id);
            }
            ClosePlan::Prompt => {
                let title = self.state.tab_title(id).unwrap_or_default();
                self.pending_close = Some(PendingClose { id, title });
            }
            ClosePlan::SaveThenClose | ClosePlan::KeepOpen => {}
        }
    }

    /// Ask to close the active tab.
    pub(crate) fn request_close_active_tab(&mut self) {
        if let Some(id) = self.state.active_tab_id() {
            self.request_close_tab(id);
        } else {
            self.status = "No tab to close".to_owned();
        }
    }

    /// Resolve the unsaved-changes prompt.
    pub(crate) fn resolve_close(&mut self, choice: CloseChoice) {
        let Some(pending) = self.pending_close.take() else {
            return;
        };
        let mut closed = false;
        match plan_close(true, Some(choice)) {
            ClosePlan::CloseNow => {
                closed = self.force_close_tab(pending.id);
            }
            ClosePlan::SaveThenClose => {
                if self.save_tab_by_id(pending.id).is_ok() {
                    closed = self.force_close_tab(pending.id);
                } else {
                    self.pending_close = Some(pending);
                }
            }
            ClosePlan::KeepOpen | ClosePlan::Prompt => {}
        }
        if !self.close_window_after_resolve {
            return;
        }
        if choice == CloseChoice::Cancel || !closed {
            self.close_window_after_resolve = false;
            return;
        }
        // The window was closing: prompt for the next dirty tab, or finish.
        let mut dirty = self
            .sessions
            .iter()
            .filter(|(_, session)| session.is_dirty())
            .map(|(id, _)| *id);
        if let Some(id) = dirty.next() {
            let title = self.state.tab_title(id).unwrap_or_default();
            self.pending_close = Some(PendingClose { id, title });
        } else {
            self.close_window_after_resolve = false;
            self.request_window_close = true;
        }
    }

    /// Whether the external-modification dialog is open.
    #[must_use]
    pub fn save_conflict_open(&self) -> bool {
        self.save_conflict.is_some()
    }

    /// Dismiss the external-modification dialog.
    pub(crate) fn cancel_save_conflict(&mut self) {
        self.save_conflict = None;
    }

    /// The path shown in the external-modification dialog.
    #[must_use]
    pub fn save_conflict_path(&self) -> Option<&Path> {
        self.save_conflict
            .as_ref()
            .map(|conflict| conflict.path.as_path())
    }

    /// Save a specific tab and sync its dirty marker.
    fn save_tab_by_id(&mut self, id: crate::TabId) -> Result<(), SessionError> {
        if self.read_only_tabs.contains(&id) {
            self.status = "The document permissions do not allow modification".to_owned();
            return Ok(());
        }
        let result = {
            let Some(session) = self.sessions.get_mut(&id) else {
                return Err(SessionError::NoPath);
            };
            session.save()
        };
        match result {
            Ok(()) => {
                self.sync_tab_dirty(id);
                self.refresh_renderer_for_active_tab();
                self.status = "Saved".to_owned();
                let saved_name = self
                    .state
                    .tab(id)
                    .and_then(|tab| tab.path())
                    .and_then(|path| path.file_name())
                    .map_or_else(
                        || "document".to_owned(),
                        |name| name.to_string_lossy().into_owned(),
                    );
                self.notify_real_event("Document saved", &saved_name);
                Ok(())
            }
            Err(SessionError::ExternallyModified { path }) => {
                self.save_conflict = Some(SaveConflict {
                    id,
                    path: path.clone(),
                });
                Err(SessionError::ExternallyModified { path })
            }
            Err(error) => {
                self.show_error(ErrorKind::SaveFailed, error.to_string());
                Err(error)
            }
        }
    }

    /// Sync a tab after any session edit and rebuild everything derived from it.
    ///
    /// This is the single post-edit hook: dirty marker, canvas renderer and
    /// raster textures, thumbnails and the annotation list. A caller must not
    /// patch only one of them.
    pub(crate) fn after_session_edit(&mut self, id: crate::TabId) {
        self.sync_tab_dirty(id);
        self.force_canvas_reload();
        self.refresh_annotations();
        self.refresh_forms();
        self.refresh_bookmarks();
        // A verification readout describes one exact byte state, so any later
        // edit, undo or redo makes the E-signed badge stale until it is
        // checked again.
        self.signing.verification = None;
    }

    /// Sync a tab's dirty marker with its session.
    pub(crate) fn sync_tab_dirty(&mut self, id: crate::TabId) {
        let dirty = self
            .sessions
            .get(&id)
            .is_some_and(DocumentSession::is_dirty);
        if let Some(tab) = self.state.tab_mut(id) {
            tab.set_dirty(dirty);
        }
    }

    /// Find an existing tab for the same normalized path.
    fn existing_tab_for(&self, path: &Path) -> Option<crate::TabId> {
        let key = normalize_path_key(path);
        if key.is_empty() {
            return None;
        }
        self.state
            .tabs()
            .find(|tab| tab.path_key().as_deref() == Some(key.as_str()))
            .map(|tab| tab.id())
    }

    /// The active page's MediaBox in PDF user space, if the page exists.
    ///
    /// This is the page's physical medium, not the mapping frame: PDFium
    /// measures a page by its CropBox, so comments and signatures map through
    /// [`Self::page_display_frame`]. The MediaBox stays available for callers
    /// that need the whole medium.
    pub(crate) fn page_media_rect(&self, page: usize) -> Option<Rect> {
        let id = self.state.active_tab_id()?;
        let media_box = self
            .sessions
            .get(&id)?
            .document()
            .page(page)
            .ok()?
            .media_box;
        Some(Rect::saturating(
            media_box.left as f32,
            media_box.bottom as f32,
            media_box.right as f32,
            media_box.top as f32,
        ))
    }

    /// The active page's visible CropBox clipped to its MediaBox.
    ///
    /// PDFium reports a page's width and height "excluding non-displayable
    /// area", which is the CropBox, and the canvas lays out exactly that size.
    /// A missing CropBox falls back to the MediaBox and a hostile CropBox that
    /// escapes the MediaBox is clipped, matching ISO 32000-1 and PDFium.
    pub(crate) fn page_crop_rect(&self, page: usize) -> Option<Rect> {
        let media = self.page_media_rect(page)?;
        let id = self.state.active_tab_id()?;
        let document = self.sessions.get(&id)?.document();
        let crop = document
            .page_boxes(page)
            .ok()
            .map(|boxes| {
                let crop = boxes.crop();
                Rect::saturating(
                    crop.left as f32,
                    crop.bottom as f32,
                    crop.right as f32,
                    crop.top as f32,
                )
            })
            .and_then(|crop| crop.intersection(&media))
            .filter(|crop| !crop.is_empty())
            .unwrap_or(media);
        Some(crop)
    }

    /// The lower-left origin of the page's visible CropBox.
    ///
    /// The annotation overlay uses the full [`PageDisplayFrame`]; this named
    /// accessor is kept for callers and tests that need only the corner.
    #[allow(dead_code)]
    pub(crate) fn page_crop_origin(&self, page: usize) -> Option<Point> {
        let crop = self.page_crop_rect(page)?;
        Some(Point::new(crop.x0(), crop.y0()))
    }

    /// The frame a displayed page-local pointer is measured in.
    ///
    /// The CropBox is intersected with the MediaBox and combined with the
    /// page's own `/Rotate`. This matches the width and height PDFium reports,
    /// so it is the frame [`crate::CanvasLayout::page_point`] already returns.
    pub(crate) fn page_display_frame(&self, page: usize) -> Option<PageDisplayFrame> {
        let crop = self.page_crop_rect(page)?;
        let id = self.state.active_tab_id()?;
        let rotation = self
            .sessions
            .get(&id)?
            .document()
            .page_frame(page)
            .ok()
            .map_or(Rotation::Deg0, |frame| {
                Rotation::from_degrees(i32::from(frame.rotation))
            });
        Some(PageDisplayFrame { crop, rotation })
    }

    /// Map a page-local point (top-left origin, `y` down) into PDF user space.
    ///
    /// [`crate::CanvasLayout::page_point`] removes the *view* rotation and
    /// reports the point in PDFium's displayed frame: the CropBox with the
    /// page's own `/Rotate` applied. This reverses that quarter turn and adds
    /// the CropBox-∩-MediaBox origin, so the result is the PDF coordinate the
    /// annotation library writes.
    pub(crate) fn page_local_to_pdf(&self, page: usize, x_down: f32, y_down: f32) -> Option<Point> {
        self.page_display_frame(page)?.local_to_pdf(x_down, y_down)
    }

    /// Map a PDF user-space point back to page-local coordinates (`y` down).
    ///
    /// The inverse of [`Self::page_local_to_pdf`]. The rectangle path caches a
    /// [`PageDisplayFrame`], so this point form is kept for callers and tests
    /// that need a single inverse without building a rectangle.
    #[allow(dead_code)]
    pub(crate) fn page_pdf_to_local(&self, page: usize, point: Point) -> Option<(f32, f32)> {
        self.page_display_frame(page)?.pdf_to_local(point)
    }

    /// Map a page-local rectangle (top-left origin) into a PDF user-space rect.
    ///
    /// The result is the axis-aligned PDF bounding box of the four mapped
    /// corners, so a quarter turn exchanges width and height exactly as the
    /// page displays it.
    pub(crate) fn page_local_rect_to_pdf(&self, page: usize, local: CanvasRect) -> Option<Rect> {
        self.page_display_frame(page)?.local_rect_to_pdf(local)
    }

    /// Map a PDF user-space annotation rectangle into page-local coordinates.
    ///
    /// `Rect` is bottom-left based while page-local geometry is top-left based.
    /// The returned rectangle feeds [`crate::CanvasLayout::page_rect_to_canvas`],
    /// which applies the view rotation on top of the page's own `/Rotate`.
    pub(crate) fn page_pdf_rect_to_local(&self, page: usize, rect: Rect) -> Option<CanvasRect> {
        self.page_display_frame(page)?.pdf_rect_to_local(rect)
    }
}

/// The visible page frame that a displayed pointer is measured in.
///
/// `crop` is the CropBox intersected with the MediaBox in PDF user space and
/// `rotation` is the page's own `/Rotate` (never the view rotation). The
/// displayed extents are the crop extents with a quarter turn applied, which is
/// exactly what PDFium reports as the page width and height.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct PageDisplayFrame {
    /// Visible page rectangle in PDF user space.
    pub(crate) crop: Rect,
    /// The page's intrinsic `/Rotate`, normalized to a quarter turn.
    pub(crate) rotation: Rotation,
}

impl PageDisplayFrame {
    /// Visible width in PDF points before the page's own `/Rotate`.
    pub(crate) fn width_pt(&self) -> f32 {
        self.crop.width()
    }

    /// Visible height in PDF points before the page's own `/Rotate`.
    pub(crate) fn height_pt(&self) -> f32 {
        self.crop.height()
    }

    /// The displayed width and height, matching PDFium's page size.
    #[cfg(test)]
    pub(crate) fn displayed_size(&self) -> (f32, f32) {
        if self.rotation.swaps_dimensions() {
            (self.height_pt(), self.width_pt())
        } else {
            (self.width_pt(), self.height_pt())
        }
    }

    /// Map a displayed page-local point to PDF user space.
    fn local_to_pdf(&self, x_down: f32, y_down: f32) -> Option<Point> {
        if !x_down.is_finite() || !y_down.is_finite() {
            return None;
        }
        let (u, v) = unrotate_point(
            x_down,
            y_down,
            self.width_pt(),
            self.height_pt(),
            self.rotation,
        );
        Some(Point::new(self.crop.x0() + u, self.crop.y1() - v))
    }

    /// Map a PDF user-space point to displayed page-local coordinates.
    pub(crate) fn pdf_to_local(&self, point: Point) -> Option<(f32, f32)> {
        if !point.x.is_finite() || !point.y.is_finite() {
            return None;
        }
        let u = point.x - self.crop.x0();
        let v = self.crop.y1() - point.y;
        Some(rotate_point(
            u,
            v,
            self.width_pt(),
            self.height_pt(),
            self.rotation,
        ))
    }

    /// Map a displayed page-local rectangle to its PDF bounding box.
    pub(crate) fn local_rect_to_pdf(&self, local: CanvasRect) -> Option<Rect> {
        let corners = [
            (local.x, local.y),
            (local.x + local.width, local.y),
            (local.x + local.width, local.y + local.height),
            (local.x, local.y + local.height),
        ];
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for (x, y) in corners {
            let point = self.local_to_pdf(x, y)?;
            min_x = min_x.min(point.x);
            min_y = min_y.min(point.y);
            max_x = max_x.max(point.x);
            max_y = max_y.max(point.y);
        }
        Rect::new(min_x, min_y, max_x, max_y).ok()
    }

    /// Map a PDF rectangle to its displayed page-local bounding box.
    pub(crate) fn pdf_rect_to_local(&self, rect: Rect) -> Option<CanvasRect> {
        let corners = [
            (rect.x0(), rect.y0()),
            (rect.x1(), rect.y0()),
            (rect.x1(), rect.y1()),
            (rect.x0(), rect.y1()),
        ];
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for (x, y) in corners {
            let (local_x, local_y) = self.pdf_to_local(Point::new(x, y))?;
            min_x = min_x.min(local_x);
            min_y = min_y.min(local_y);
            max_x = max_x.max(local_x);
            max_y = max_y.max(local_y);
        }
        Some(CanvasRect::new(min_x, min_y, max_x - min_x, max_y - min_y))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(feature = "pdfium")]
    use crate::ui::{AppCommand, PdfxiApp};
    #[cfg(feature = "pdfium")]
    use pdfxi_text::TextExtractor;

    /// A fixture path for a pdfium-only session test.
    #[cfg(feature = "pdfium")]
    fn fixture(relative: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(relative)
    }

    /// A clean temp directory for a pdfium-only session test.
    #[cfg(feature = "pdfium")]
    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pdfxi-t0222-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    /// BUG-080: formatting the password modal with `{:?}` must never print the
    /// password the user typed.
    #[test]
    fn password_prompt_debug_redacts_the_typed_password() {
        const SECRET: &str = "P@ssw0rd-user-4f7c";
        let mut prompt = PasswordPrompt::new(Path::new("locked.pdf"));
        prompt.input = SECRET.to_owned();
        let rendered = format!("{prompt:?}");
        assert!(
            !rendered.contains(SECRET),
            "the Debug output leaked the password: {rendered:?}"
        );
        assert!(rendered.contains("<redacted>"));
        assert!(
            rendered.contains("locked.pdf"),
            "non-secret fields stay visible: {rendered:?}"
        );
    }

    /// A clean tab never prompts; a dirty tab prompts until answered.
    #[test]
    fn close_plans_prompt_only_for_dirty_tabs() {
        assert_eq!(plan_close(false, None), ClosePlan::CloseNow);
        assert_eq!(
            plan_close(false, Some(CloseChoice::Save)),
            ClosePlan::CloseNow
        );
        assert_eq!(plan_close(true, None), ClosePlan::Prompt);
        assert_eq!(
            plan_close(true, Some(CloseChoice::Save)),
            ClosePlan::SaveThenClose
        );
        assert_eq!(
            plan_close(true, Some(CloseChoice::Discard)),
            ClosePlan::CloseNow
        );
        assert_eq!(
            plan_close(true, Some(CloseChoice::Cancel)),
            ClosePlan::KeepOpen
        );
    }

    /// Closing the window after a dirty tab asks about every dirty tab before
    /// the window is allowed to close.
    #[cfg(feature = "pdfium")]
    #[test]
    fn window_close_prompts_for_each_dirty_tab() {
        let mut app = PdfxiApp::new();
        app.open_document(&fixture("../../fixtures/minimal.pdf"));
        app.set_active_document_title("first dirty")
            .expect("dirty first tab");
        app.open_document(&fixture("../../fixtures/text.pdf"));
        app.set_active_document_title("second dirty")
            .expect("dirty second tab");
        assert_eq!(app.sessions.len(), 2);
        assert_eq!(app.dirty_tab_ids().len(), 2);

        app.close_window_after_resolve = true;
        let ids: Vec<_> = app.sessions.keys().copied().collect();
        app.pending_close = Some(PendingClose {
            id: ids[0],
            title: "first".to_owned(),
        });
        app.resolve_close(CloseChoice::Discard);
        assert!(
            app.pending_close.is_some(),
            "the second dirty tab must still prompt"
        );
        assert!(!app.request_window_close);

        app.resolve_close(CloseChoice::Discard);
        assert!(app.pending_close.is_none());
        assert!(
            app.request_window_close,
            "the window may close after every dirty tab is resolved"
        );
        assert!(!app.close_window_after_resolve);
    }

    /// The password modal must put the prompt back before it dispatches, or
    /// the command cannot find the document and every submit closes the modal
    /// without opening anything.
    #[cfg(feature = "pdfium")]
    #[test]
    fn dialog_submission_restores_the_prompt_before_opening() {
        let path = fixture("../../fixtures/realworld/pdfxi-encrypted-selfmade.pdf");
        let mut app = PdfxiApp::new();
        let _ = app.open_document(&path);
        assert!(app.password_prompt_open());

        let prompt = app.password_prompt.take().expect("pending prompt");
        let ctx = egui::Context::default();
        app.apply_password_dialog(&ctx, prompt, Some("not-it".to_owned()), false);
        assert!(app.password_prompt_open(), "wrong password keeps the modal");
        assert_eq!(
            app.password_prompt_error(),
            Some(SessionError::WrongPassword.to_string().as_str())
        );
        assert_eq!(app.state().tab_count(), 0);

        let prompt = app
            .password_prompt
            .take()
            .expect("prompt after a wrong try");
        app.apply_password_dialog(&ctx, prompt, Some("pdfxi-test".to_owned()), false);
        assert!(!app.password_prompt_open());
        assert_eq!(app.state().tab_count(), 1);
    }

    /// Only an external modification offers "Save As"; other errors do not.
    #[test]
    fn only_external_changes_offer_save_as() {
        assert!(save_conflict_offers_save_as(
            &SessionError::ExternallyModified {
                path: PathBuf::from("report.pdf"),
            }
        ));
        assert!(!save_conflict_offers_save_as(&SessionError::NothingToUndo));
        assert!(!save_conflict_offers_save_as(&SessionError::NoPath));
    }

    /// Opening an encrypted document asks for the password, rejects a wrong
    /// one without opening a tab, and opens the real document on success.
    #[cfg(feature = "pdfium")]
    #[test]
    fn encrypted_document_asks_for_a_password_and_cancel_opens_no_tab() {
        let path = fixture("../../fixtures/realworld/pdfxi-encrypted-selfmade.pdf");
        let mut app = PdfxiApp::new();

        let outcome = app.open_document(&path);
        assert!(matches!(outcome, OpenOutcome::PasswordRequired { .. }));
        assert!(app.password_prompt_open());
        assert_eq!(app.state().tab_count(), 0);

        // Wrong password keeps the modal open with the typed message.
        app.dispatch(AppCommand::SubmitPassword(SecretText::new("not-it")), None);
        assert!(app.password_prompt_open());
        assert_eq!(
            app.password_prompt_error(),
            Some(SessionError::WrongPassword.to_string().as_str())
        );
        assert_eq!(app.state().tab_count(), 0);

        // The real password opens the decrypted document with visible text.
        app.dispatch(
            AppCommand::SubmitPassword(SecretText::new("pdfxi-test")),
            None,
        );
        assert!(!app.password_prompt_open());
        assert_eq!(app.state().tab_count(), 1);
        let text = app
            .state()
            .active_tab()
            .and_then(|tab| app.sessions.get(&tab.id()))
            .and_then(|session| session.document().page_text(0).ok())
            .expect("decrypted page text");
        assert!(
            text.contains("Encrypted selfmade page marker"),
            "text was {text:?}"
        );

        // Permissions are wired from the session to the tab.
        let read_only = app
            .state()
            .active_tab()
            .and_then(|tab| app.sessions.get(&tab.id()))
            .and_then(|session| session.decryption_report())
            .is_some_and(|report| !report.permissions.allows(Permission::MODIFY));
        assert_eq!(app.active_is_read_only(), read_only);

        // Cancel on a fresh open leaves no tab and is not an error (BUG-233).
        let mut cancelling = PdfxiApp::new();
        let _ = cancelling.open_document(&path);
        cancelling.dispatch(AppCommand::CancelPasswordPrompt, None);
        assert!(!cancelling.password_prompt_open());
        assert_eq!(cancelling.state().tab_count(), 0);
        assert!(cancelling.open_error_banner.is_none());
        assert!(cancelling.app_log_errors.is_empty(), "no error is logged");
        assert_eq!(
            cancelling.status(),
            "pdfxi-encrypted-selfmade.pdf was not opened: it needs a password"
        );
    }

    /// Offscreen pictures for the BUG-233 visual review.
    #[cfg(feature = "pdfium")]
    #[test]
    fn cancelled_password_pictures() {
        use crate::settings::ThemePreference;
        use crate::ui::shell::shots::{draw_with_scale, write_bmp};
        let Some(folder) = std::env::var_os("PDFXI_CANCEL_SHOTS").map(PathBuf::from) else {
            return;
        };
        std::fs::create_dir_all(&folder).expect("picture folder");
        for (theme, label) in [
            (ThemePreference::Light, "light"),
            (ThemePreference::Dark, "dark"),
        ] {
            for size in [egui::vec2(1200.0, 760.0), egui::vec2(800.0, 512.0)] {
                for state in ["wrong", "cancelled"] {
                    let mut app = PdfxiApp::new();
                    app.set_theme_for_picture(theme);
                    let _ = app.open_document(&fixture(
                        "../../fixtures/realworld/pdfxi-encrypted-selfmade.pdf",
                    ));
                    app.dispatch(AppCommand::SubmitPassword(SecretText::new("not-it")), None);
                    if state == "cancelled" {
                        app.dispatch(AppCommand::CancelPasswordPrompt, None);
                    }
                    let frame = draw_with_scale(&mut app, size, None, 1.0, &mut |app, ctx| {
                        app.frame_ui(ctx)
                    });
                    let name = format!("{label}-{}-{state}.bmp", size.x);
                    write_bmp(&folder.join(name), &frame);
                }
            }
        }
    }

    #[test]
    fn a_render_failure_summary_is_not_overwritten_by_the_open_success_line() {
        let mut app = crate::ui::PdfxiApp::new();
        app.show_error(
            ErrorKind::PdfEngineFailed,
            "Could not open this PDF: render backend error: failed",
        );
        app.set_open_success_status("report.pdf");
        assert_eq!(
            app.status(),
            "PDFXI could not display this document.",
            "the banner summary stays in the status line"
        );
        app.dismiss_open_error();
        app.set_open_success_status("report.pdf");
        assert_eq!(app.status(), "Opened report.pdf");
    }

    #[test]
    fn a_password_success_line_never_overwrites_a_banner_summary() {
        let mut app = crate::ui::PdfxiApp::new();
        app.show_error(
            ErrorKind::PdfEngineFailed,
            "Could not open this PDF: render backend error: failed",
        );
        app.set_status_unless_banner("Document unlocked".to_owned());
        assert_eq!(
            app.status(),
            "PDFXI could not display this document.",
            "the banner summary stays in the status line"
        );
        app.dismiss_open_error();
        app.set_status_unless_banner("Document unlocked".to_owned());
        assert_eq!(app.status(), "Document unlocked");
    }

    /// A session edit marks the tab dirty, undo clears the marker, redo
    /// restores it, and Save As writes a file that reopens with the new title
    /// and the same page text.
    #[cfg(feature = "pdfium")]
    #[test]
    fn edit_title_undo_redo_and_save_round_trip() {
        let source = fixture("../../fixtures/realworld/microsoft-excel-2019-sample.pdf");
        let dir = temp_dir("round-trip");
        let target = dir.join("saved.pdf");
        let mut app = PdfxiApp::new();
        assert!(matches!(
            app.open_document(&source),
            OpenOutcome::Opened { .. }
        ));
        let id = app.state().active_tab_id().expect("active tab");
        let original_text = app
            .sessions
            .get(&id)
            .and_then(|session| session.document().page_text(0).ok())
            .expect("original page text");
        let pages = app
            .state()
            .active_tab()
            .map(|tab| tab.page_count())
            .unwrap_or(0);
        assert!(pages > 0, "fixture must have pages");

        assert!(app.set_active_document_title("Round trip").is_ok());
        assert!(app.state().active_tab().is_some_and(|tab| tab.is_dirty()));
        assert!(
            app.state()
                .active_tab()
                .is_some_and(|tab| tab.title().contains('*'))
        );
        assert!(app.can_undo());

        assert!(app.undo_document().is_ok());
        assert!(!app.state().active_tab().is_some_and(|tab| tab.is_dirty()));
        assert!(app.can_redo());
        let title = app
            .sessions
            .get(&id)
            .and_then(|session| session.document().info().ok().flatten())
            .and_then(|info| info.title);
        assert_ne!(title.as_deref(), Some("Round trip"));

        assert!(app.redo_document().is_ok());
        assert!(app.state().active_tab().is_some_and(|tab| tab.is_dirty()));
        assert!(app.can_undo());

        app.save_active_as(&target).expect("save as");
        assert!(!app.state().active_tab().is_some_and(|tab| tab.is_dirty()));
        assert_eq!(
            app.state().active_tab().and_then(|tab| tab.path()),
            Some(target.as_path())
        );

        let reopened = DocumentSession::open(&target).expect("reopen saved file");
        let info = reopened
            .document()
            .info()
            .expect("info")
            .expect("info dictionary");
        assert_eq!(info.title.as_deref(), Some("Round trip"));
        assert_eq!(reopened.document().page_count().ok(), Some(pages));
        assert_eq!(
            reopened.document().page_text(0).expect("saved page text"),
            original_text
        );

        // `PdfiumRenderer::from_bytes` loads the saved artifact and extracts
        // the same first-page text, which is the renderer path the canvas uses.
        let bytes = std::fs::read(&target).expect("read saved bytes");
        let renderer = pdfxi_render::PdfiumRenderer::from_bytes(bytes).expect("render saved bytes");
        let cancellation = pdfxi_text::CancellationToken::new();
        let extracted = renderer
            .extract_page(0, &cancellation, &mut |_| {})
            .expect("extract saved text");
        let text: String = extracted
            .spans()
            .iter()
            .map(|span| span.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        let first_word = original_text.split_whitespace().next().unwrap_or("");
        assert!(
            !first_word.is_empty() && text.contains(first_word),
            "renderer text {text:?} should contain {first_word:?}"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// BUG-142: Save As reports only the file name and keeps the tab bound to
    /// the session's real path when the chosen alias resolves to the open file.
    #[cfg(feature = "pdfium")]
    #[test]
    fn save_as_uses_file_name_and_keeps_alias_tab_key_on_the_open_file() {
        let source = fixture("../../fixtures/realworld/microsoft-excel-2019-sample.pdf");
        let dir = temp_dir("save-as-alias");
        let target = dir.join("original.pdf");
        std::fs::copy(&source, &target).expect("copy fixture");
        let mut app = PdfxiApp::new();
        assert!(matches!(
            app.open_document(&target),
            OpenOutcome::Opened { .. }
        ));
        let id = app.state().active_tab_id().expect("active tab");
        app.set_active_document_title("Edited").expect("edit title");

        let alias_dir = dir.join("sub");
        std::fs::create_dir(&alias_dir).expect("create alias directory");
        let alias = alias_dir.join("..").join("original.pdf");
        app.save_active_as(&alias).expect("alias save");
        assert_eq!(
            app.state().tab(id).and_then(|tab| tab.path()),
            Some(target.as_path()),
            "same-file alias Save As must keep the open file's path key"
        );
        assert_eq!(
            app.sessions.get(&id).and_then(|session| session.path()),
            Some(target.as_path())
        );
        assert_eq!(app.status(), "Saved original.pdf");
        let _ = app.open_document(&target);
        assert_eq!(
            app.state().tab_count(),
            1,
            "the original path must focus the existing tab"
        );
        assert_eq!(app.state().active_tab_id(), Some(id));

        let other = dir.join("renamed.pdf");
        app.save_active_as(&other).expect("save as new name");
        assert_eq!(
            app.state().tab(id).and_then(|tab| tab.path()),
            Some(other.as_path())
        );
        assert_eq!(app.status(), "Saved renamed.pdf");

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Closing a dirty tab prompts; Cancel keeps it, Save saves then closes.
    #[cfg(feature = "pdfium")]
    #[test]
    fn dirty_close_prompt_cancel_then_save() {
        let source = fixture("../../fixtures/realworld/microsoft-excel-2019-sample.pdf");
        let dir = temp_dir("close");
        let target = dir.join("copy.pdf");
        std::fs::copy(&source, &target).expect("copy fixture");
        let mut app = PdfxiApp::new();
        assert!(matches!(
            app.open_document(&target),
            OpenOutcome::Opened { .. }
        ));
        assert!(app.set_active_document_title("Dirty copy").is_ok());

        app.close_active_tab();
        assert!(app.pending_close.is_some(), "dirty tab must prompt");
        app.resolve_close(CloseChoice::Cancel);
        assert_eq!(app.state().tab_count(), 1);
        assert!(app.pending_close.is_none());

        app.close_active_tab();
        app.resolve_close(CloseChoice::Save);
        assert_eq!(app.state().tab_count(), 0);
        assert!(app.pending_close.is_none());
        let saved = DocumentSession::open(&target).expect("saved copy");
        assert_eq!(
            saved
                .document()
                .info()
                .expect("info")
                .expect("dictionary")
                .title
                .as_deref(),
            Some("Dirty copy")
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(feature = "pdfium")]
    #[test]
    fn background_close_conflict_never_writes_the_foreground_document() {
        let source = fixture("../../fixtures/realworld/microsoft-excel-2019-sample.pdf");
        let dir = temp_dir("background-conflict");
        for overwrite in [false, true] {
            let first = dir.join("first.pdf");
            let second = dir.join("second.pdf");
            let recovered = dir.join("recovered.pdf");
            std::fs::copy(&source, &first).unwrap();
            std::fs::copy(&source, &second).unwrap();
            let mut app = PdfxiApp::new();
            let _ = app.open_document(&first);
            let id = app.state.active_tab_id().unwrap();
            app.set_active_document_title("First revision").unwrap();
            let edited = app.sessions[&id].bytes().to_vec();
            let _ = app.open_document(&second);
            let foreground = app.state.active_tab_id().unwrap();
            assert_ne!(id, foreground);
            app.set_active_document_title("Second revision").unwrap();
            std::fs::write(&first, b"external edit").unwrap();
            app.request_close_tab(id);
            app.resolve_close(CloseChoice::Save);
            assert_eq!(app.save_conflict_path(), Some(first.as_path()));
            assert!(app.save_active_as(&second).is_err());
            assert!(
                app.save_active_as(&dir.join(".").join("second.pdf"))
                    .is_err()
            );
            assert!(app.save_conflict_open());
            if overwrite {
                app.dispatch(AppCommand::OverwriteDocument, None);
                assert_eq!(std::fs::read(&first).unwrap(), edited);
            } else {
                app.save_active_as(&recovered).unwrap();
                assert_eq!(std::fs::read(&recovered).unwrap(), edited);
                assert_eq!(std::fs::read(&first).unwrap(), b"external edit");
            }
            assert_eq!(
                std::fs::read(&second).unwrap(),
                std::fs::read(&source).unwrap()
            );
            assert!(app.sessions[&foreground].is_dirty());
            assert_eq!(app.state.active_tab_id(), Some(foreground));
            assert!(app.pending_close.is_none());
            assert!(app.state.tab(id).is_none());
            assert!(!app.save_conflict_open());
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A save after the file changed on disk returns the typed conflict and
    /// opens the Save As / overwrite dialog state.
    #[cfg(feature = "pdfium")]
    #[test]
    fn external_modification_is_reported_and_offers_save_as() {
        let source = fixture("../../fixtures/realworld/microsoft-excel-2019-sample.pdf");
        let dir = temp_dir("conflict");
        let target = dir.join("changed.pdf");
        std::fs::copy(&source, &target).expect("copy fixture");
        let mut app = PdfxiApp::new();
        assert!(matches!(
            app.open_document(&target),
            OpenOutcome::Opened { .. }
        ));
        assert!(app.set_active_document_title("Edited").is_ok());

        // Simulate another program appending to the file after it was opened.
        let mut bytes = std::fs::read(&target).expect("read fixture");
        bytes.extend_from_slice(b"%changed\n");
        std::fs::write(&target, bytes).expect("touch file");

        let error = app
            .save_active_document()
            .expect_err("stale file must conflict");
        assert!(save_conflict_offers_save_as(&error));
        assert!(app.save_conflict_open());
        assert_eq!(app.save_conflict_path(), Some(target.as_path()));
        assert_eq!(
            app.state().tab_count(),
            1,
            "a failed save keeps the tab open"
        );
        assert!(app.state().active_tab().is_some_and(|tab| tab.is_dirty()));

        app.dispatch(AppCommand::OverwriteDocument, None);
        assert!(!app.save_conflict_open());

        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Deterministic synthetic documents for the page-mapping tests.
///
/// The mapping helpers read the active session's real MediaBox, so the tests
/// need a document whose page box does not start at the origin. These helpers
/// build one in memory and open it in a tab without touching the filesystem.
#[cfg(test)]
pub(crate) mod test_support {
    use super::*;
    use crate::{PageSize, Rotation, Zoom};
    use pdfxi_core::{Document, Object, ObjectId};

    /// An offset MediaBox: 612x792 points starting at `(20, 30)`.
    pub(crate) const OFFSET_MEDIA: [i64; 4] = [20, 30, 632, 822];

    /// A self-written, blank one-page 612x792 PDF.
    fn blank_pdf_bytes() -> Vec<u8> {
        b"%PDF-1.4\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << >> /Contents 4 0 R >>\nendobj\n4 0 obj\n<< /Length 0 >>\nstream\nendstream\nendobj\nxref\n0 5\n0000000000 65535 f \n0000000009 00000 n \n0000000058 00000 n \n0000000115 00000 n \n0000000219 00000 n \ntrailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n267\n%%EOF\n".to_vec()
    }

    /// A blank one-page PDF with a real `/CropBox` and `/Rotate`.
    pub(crate) fn pdf_with_boxes(
        media: [i64; 4],
        crop: Option<[i64; 4]>,
        rotate: Option<i64>,
    ) -> Vec<u8> {
        let mut document =
            Document::from_bytes(blank_pdf_bytes()).expect("synthetic blank page parses");
        let page_id = ObjectId::new(3, 0);
        let mut page = document
            .object(page_id)
            .expect("the page object exists")
            .as_dictionary()
            .expect("the page object is a dictionary")
            .clone();
        page.insert(
            "MediaBox".to_owned(),
            Object::Array(media.iter().map(|value| Object::Integer(*value)).collect()),
        );
        if let Some(crop) = crop {
            page.insert(
                "CropBox".to_owned(),
                Object::Array(crop.iter().map(|value| Object::Integer(*value)).collect()),
            );
        }
        if let Some(rotate) = rotate {
            page.insert("Rotate".to_owned(), Object::Integer(rotate));
        }
        document
            .set_object(page_id, Object::Dictionary(page))
            .expect("the page dictionary is replaced");
        document.save().expect("the synthetic document saves")
    }

    /// The CropBox clipped to `media`, or `media` when there is no CropBox.
    pub(crate) fn visible_rect(crop: Option<[i64; 4]>, media: [i64; 4]) -> Rect {
        let media = media_rect(media);
        crop.map(|crop| {
            Rect::saturating(
                crop[0] as f32,
                crop[1] as f32,
                crop[2] as f32,
                crop[3] as f32,
            )
        })
        .and_then(|crop| crop.intersection(&media))
        .filter(|crop| !crop.is_empty())
        .unwrap_or(media)
    }

    /// The PDF-space rectangle of `media`.
    pub(crate) fn media_rect(media: [i64; 4]) -> Rect {
        Rect::saturating(
            media[0] as f32,
            media[1] as f32,
            media[2] as f32,
            media[3] as f32,
        )
    }

    /// Open one synthetic page with `media`, at `zoom` and `rotation`.
    ///
    /// The tab is set up the way the canvas expects: one measured page size, one
    /// open session and the requested view state. No renderer is involved. This
    /// is the unrotated, uncropped case; [`app_with_boxes`] models a real
    /// `/CropBox` and intrinsic `/Rotate` the way PDFium reports them.
    pub(crate) fn app_with_media(
        media: [i64; 4],
        zoom: Zoom,
        rotation: Rotation,
    ) -> (PdfxiApp, crate::TabId) {
        app_with_boxes(media, None, 0, zoom, rotation)
    }

    /// Open one synthetic page with a real `/CropBox` and intrinsic `/Rotate`.
    ///
    /// PDFium reports the page size as the CropBox extents after the page's own
    /// `/Rotate` (the "non-displayable area" is excluded and a quarter turn
    /// swaps width and height). `app.page_sizes` therefore holds that displayed
    /// size, while `view_rotation` is the separate canvas view rotation.
    pub(crate) fn app_with_boxes(
        media: [i64; 4],
        crop: Option<[i64; 4]>,
        rotate: i32,
        zoom: Zoom,
        view_rotation: Rotation,
    ) -> (PdfxiApp, crate::TabId) {
        let mut app = PdfxiApp::new();
        let id = app.state.open_tab("boxed-page.pdf");
        if let Some(tab) = app.state.active_tab_mut() {
            tab.set_page_count(1);
        }
        let visible = visible_rect(crop, media);
        let intrinsic = Rotation::from_degrees(rotate);
        let (width_pt, height_pt) = if intrinsic.swaps_dimensions() {
            (visible.height(), visible.width())
        } else {
            (visible.width(), visible.height())
        };
        app.page_sizes = vec![PageSize::new(width_pt, height_pt)];
        let session =
            DocumentSession::open_bytes(&pdf_with_boxes(media, crop, Some(i64::from(rotate))))
                .expect("the synthetic session opens");
        app.sessions.insert(id, session);
        app.state.set_zoom(zoom).expect("the tab accepts a zoom");
        app.state
            .set_rotation(view_rotation)
            .expect("the tab accepts a rotation");
        (app, id)
    }
}

#[cfg(test)]
mod mapping_tests {
    use super::test_support::{
        OFFSET_MEDIA, app_with_boxes, app_with_media, media_rect, visible_rect,
    };
    use crate::canvas::CanvasPoint;
    use crate::{CanvasRect, CanvasSize, Rotation, Zoom};

    /// T-0432/BUG-024: `page_point` unrotates into intrinsic page points; adding
    /// the MediaBox origin and mapping back through the overlay must return the
    /// same canvas rectangle at zoom 1 and 1.75, rotation 0 and 90.
    #[test]
    fn page_mapping_round_trips_with_an_offset_media_box() {
        let viewport = CanvasSize::new(1200.0, 900.0);
        for zoom in [1.0_f32, 1.75] {
            for rotation in [Rotation::Deg0, Rotation::Deg90] {
                let (app, _id) = app_with_media(OFFSET_MEDIA, Zoom::custom(zoom), rotation);
                let layout = crate::ui::layout_for_state(&app.state, viewport, &app.page_sizes)
                    .expect("the synthetic page lays out");
                let geometry = layout.page(0).expect("page 0");
                let local = CanvasRect::new(40.0, 60.0, 30.0, 20.0);

                // A canvas point in the displayed frame, computed with the same
                // forward rotation the raster uses.
                let (dx, dy) = crate::canvas::rotate_point(
                    local.x,
                    local.y,
                    geometry.width_pt,
                    geometry.height_pt,
                    geometry.rotation,
                );
                let point = CanvasPoint::new(
                    geometry.rect.x + dx * geometry.scale,
                    geometry.rect.y + dy * geometry.scale,
                );
                let (page, x_down, y_down) = layout.page_point(point).expect("on the page");
                assert_eq!(page, 0);
                assert!((x_down - local.x).abs() < 0.01, "{zoom} {rotation:?}");
                assert!((y_down - local.y).abs() < 0.01, "{zoom} {rotation:?}");

                // Local -> PDF adds the offset origin and flips the axis.
                let pdf = app
                    .page_local_to_pdf(page, x_down, y_down)
                    .expect("the media box is readable");
                assert!((pdf.x - (20.0 + x_down)).abs() < 0.01);
                assert!((pdf.y - (822.0 - y_down)).abs() < 0.01);

                // PDF -> local is the exact inverse.
                let (back_x, back_y) = app.page_pdf_to_local(page, pdf).expect("inverse");
                assert!((back_x - x_down).abs() < 0.001);
                assert!((back_y - y_down).abs() < 0.001);

                // A full rectangle round-trip and the overlay transform.
                let pdf_rect = app
                    .page_local_rect_to_pdf(page, local)
                    .expect("the local rect maps");
                assert!((pdf_rect.x0() - (20.0 + local.x)).abs() < 0.01);
                assert!((pdf_rect.y0() - (822.0 - local.bottom())).abs() < 0.01);
                let local_again = app
                    .page_pdf_rect_to_local(page, pdf_rect)
                    .expect("the PDF rect maps back");
                assert!((local_again.x - local.x).abs() < 0.001);
                assert!((local_again.y - local.y).abs() < 0.001);
                assert!((local_again.width - local.width).abs() < 0.001);
                assert!((local_again.height - local.height).abs() < 0.001);

                let original = layout
                    .page_rect_to_canvas(page, local)
                    .expect("the local rect maps to the canvas");
                let round_tripped = layout
                    .page_rect_to_canvas(page, local_again)
                    .expect("the round-tripped rect maps to the canvas");
                assert!(
                    (original.x - round_tripped.x).abs() < 1.0,
                    "{zoom} {rotation:?}"
                );
                assert!(
                    (original.y - round_tripped.y).abs() < 1.0,
                    "{zoom} {rotation:?}"
                );
                assert!(
                    (original.width - round_tripped.width).abs() < 1.0,
                    "{zoom} {rotation:?}"
                );
                assert!(
                    (original.height - round_tripped.height).abs() < 1.0,
                    "{zoom} {rotation:?}"
                );
            }
        }
    }

    /// The media rect helper matches the document the session opened, for a
    /// box that is neither at the origin nor a standard page size.
    #[test]
    fn the_synthetic_document_reports_a_non_trivial_offset_media_box() {
        use pdfxi_edit::Point;
        let media = [37, 91, 555, 1003];
        let (app, _id) = app_with_media(media, Zoom::custom(1.0), Rotation::Deg0);
        assert_eq!(app.page_media_rect(0), Some(media_rect(media)));
        let page = app.page_sizes.first().expect("one measured page");
        assert!((page.width_pt - 518.0).abs() < 0.001);
        assert!((page.height_pt - 912.0).abs() < 0.001);

        // Both corners go through the real offset and the y flip.
        let top_left = app
            .page_pdf_to_local(0, Point::new(37.0, 1003.0))
            .expect("top-left corner maps");
        assert!(top_left.0.abs() < 0.001 && top_left.1.abs() < 0.001);
        let bottom_right = app
            .page_pdf_to_local(0, Point::new(555.0, 91.0))
            .expect("bottom-right corner maps");
        assert!((bottom_right.0 - 518.0).abs() < 0.001);
        assert!((bottom_right.1 - 912.0).abs() < 0.001);
    }

    /// T-0445/BUG-034: PDFium measures the page by its CropBox, so a comment or
    /// signature must be offset by the CropBox origin, not the MediaBox origin.
    #[test]
    fn page_mapping_uses_the_inset_crop_box_origin() {
        use pdfxi_edit::Point;
        let media = [0, 0, 612, 792];
        let crop = [50, 60, 562, 732];
        let (app, _id) = app_with_boxes(media, Some(crop), 0, Zoom::custom(1.0), Rotation::Deg0);
        let visible = visible_rect(Some(crop), media);
        assert_eq!(visible.x0(), 50.0);
        assert_eq!(visible.y0(), 60.0);
        let frame = app.page_display_frame(0).expect("the page has a frame");
        assert_eq!(frame.crop, visible);
        assert_eq!(frame.rotation, Rotation::Deg0);
        assert_eq!(frame.displayed_size(), (512.0, 672.0));
        assert_eq!(app.page_crop_origin(0), Some(Point::new(50.0, 60.0)));

        // The canvas lays out PDFium's CropBox size, not the MediaBox size.
        let size = app.page_sizes.first().copied().expect("one page");
        assert!((size.width_pt - 512.0).abs() < 0.001, "{size:?}");
        assert!((size.height_pt - 672.0).abs() < 0.001, "{size:?}");

        // The visible top-left is the CropBox top-left, not the MediaBox one.
        let pdf = app.page_local_to_pdf(0, 0.0, 0.0).expect("the page maps");
        assert!((pdf.x - 50.0).abs() < 0.001, "x {}", pdf.x);
        assert!((pdf.y - 732.0).abs() < 0.001, "y {}", pdf.y);

        // A point inside the crop keeps the crop origin.
        let pdf = app
            .page_local_to_pdf(0, 100.0, 150.0)
            .expect("the page maps");
        assert!((pdf.x - 150.0).abs() < 0.001, "x {}", pdf.x);
        assert!((pdf.y - 582.0).abs() < 0.001, "y {}", pdf.y);

        // Rect forms use the same frame.
        let local = CanvasRect::new(100.0, 150.0, 30.0, 20.0);
        let pdf_rect = app.page_local_rect_to_pdf(0, local).expect("the rect maps");
        assert!((pdf_rect.x0() - 150.0).abs() < 0.001);
        assert!((pdf_rect.y0() - 562.0).abs() < 0.001);
        assert!((pdf_rect.x1() - 180.0).abs() < 0.001);
        assert!((pdf_rect.y1() - 582.0).abs() < 0.001);

        // The inverse uses the same crop origin.
        let (back_x, back_y) = app
            .page_pdf_to_local(0, Point::new(150.0, 582.0))
            .expect("the point maps back");
        assert!((back_x - 100.0).abs() < 0.001);
        assert!((back_y - 150.0).abs() < 0.001);
        let back = app
            .page_pdf_rect_to_local(0, pdf_rect)
            .expect("the rect maps back");
        assert!((back.x - local.x).abs() < 0.001);
        assert!((back.y - local.y).abs() < 0.001);
        assert!((back.width - local.width).abs() < 0.001);
        assert!((back.height - local.height).abs() < 0.001);
    }

    /// T-0445/BUG-034: a pointer at a known canvas point on a page with an
    /// intrinsic `/Rotate 90` maps to the expected PDF point, and the placed
    /// rectangle keeps that frame at zoom 1 and 1.75 and either view rotation.
    #[test]
    fn page_mapping_unrotates_the_intrinsic_page_rotation() {
        use pdfxi_edit::Point;
        let media = [0, 0, 612, 792];
        let crop = [50, 60, 562, 732];
        let viewport = CanvasSize::new(1200.0, 900.0);
        for zoom in [1.0_f32, 1.75] {
            for view in [Rotation::Deg0, Rotation::Deg90] {
                let (app, _id) = app_with_boxes(media, Some(crop), 90, Zoom::custom(zoom), view);
                // PDFium reports the CropBox (512 x 672) swapped by `/Rotate 90`.
                let size = app.page_sizes.first().copied().expect("one page");
                assert!((size.width_pt - 672.0).abs() < 0.001, "{size:?}");
                assert!((size.height_pt - 512.0).abs() < 0.001, "{size:?}");
                let frame = app.page_display_frame(0).expect("the page has a frame");
                assert_eq!(frame.rotation, Rotation::Deg90);
                assert_eq!(frame.displayed_size(), (672.0, 512.0));

                let layout = crate::ui::layout_for_state(&app.state, viewport, &app.page_sizes)
                    .expect("the synthetic page lays out");
                let geometry = layout.page(0).expect("page 0");
                let local = CanvasRect::new(200.0, 300.0, 30.0, 20.0);
                let (dx, dy) = crate::canvas::rotate_point(
                    local.x,
                    local.y,
                    geometry.width_pt,
                    geometry.height_pt,
                    geometry.rotation,
                );
                let point = CanvasPoint::new(
                    geometry.rect.x + dx * geometry.scale,
                    geometry.rect.y + dy * geometry.scale,
                );
                let (page, x_down, y_down) = layout.page_point(point).expect("on the page");
                assert_eq!(page, 0);
                assert!((x_down - local.x).abs() < 0.01, "{zoom} {view:?}");
                assert!((y_down - local.y).abs() < 0.01, "{zoom} {view:?}");

                // /Rotate 90 clockwise: displayed (200, 300) is intrinsic
                // (u, v) = (300, 472) inside the crop, so PDF (350, 260).
                let pdf = app
                    .page_local_to_pdf(page, x_down, y_down)
                    .expect("the page maps");
                assert!((pdf.x - 350.0).abs() < 0.01, "{zoom} {view:?}: {pdf:?}");
                assert!((pdf.y - 260.0).abs() < 0.01, "{zoom} {view:?}: {pdf:?}");

                let (back_x, back_y) = app
                    .page_pdf_to_local(page, Point::new(350.0, 260.0))
                    .expect("the point maps back");
                assert!((back_x - local.x).abs() < 0.01);
                assert!((back_y - local.y).abs() < 0.01);

                // The axis-aligned PDF rectangle of a 30x20 displayed rect is
                // the swapped 20x30 rectangle around the pointer.
                let pdf_rect = app
                    .page_local_rect_to_pdf(page, local)
                    .expect("the rect maps");
                assert!((pdf_rect.x0() - 350.0).abs() < 0.01, "{pdf_rect:?}");
                assert!((pdf_rect.y0() - 260.0).abs() < 0.01, "{pdf_rect:?}");
                assert!((pdf_rect.x1() - 370.0).abs() < 0.01, "{pdf_rect:?}");
                assert!((pdf_rect.y1() - 290.0).abs() < 0.01, "{pdf_rect:?}");
                let local_again = app
                    .page_pdf_rect_to_local(page, pdf_rect)
                    .expect("the rect maps back");
                assert!((local_again.x - local.x).abs() < 0.01);
                assert!((local_again.y - local.y).abs() < 0.01);
                assert!((local_again.width - local.width).abs() < 0.01);
                assert!((local_again.height - local.height).abs() < 0.01);
            }
        }
    }

    /// T-0445: the plain US-Letter page with no CropBox and no `/Rotate` keeps
    /// the original identity mapping.
    #[test]
    fn letter_page_mapping_is_unchanged_without_a_crop_box_or_rotation() {
        let (app, _id) =
            app_with_boxes([0, 0, 612, 792], None, 0, Zoom::custom(1.0), Rotation::Deg0);
        let pdf = app
            .page_local_to_pdf(0, 72.0, 100.0)
            .expect("the page maps");
        assert!((pdf.x - 72.0).abs() < 0.001);
        assert!((pdf.y - 692.0).abs() < 0.001);
        let (x, y) = app
            .page_pdf_to_local(0, pdfxi_edit::Point::new(72.0, 692.0))
            .expect("the point maps back");
        assert!((x - 72.0).abs() < 0.001);
        assert!((y - 100.0).abs() < 0.001);
    }
}
