//! One owner for the keyboard while a question is open (BUG-082).
//!
//! Every surface that asks the person a question before the document may be
//! touched again is listed in [`ModalKind`] and detected by
//! [`PdfxiApp::modal_open`]. [`PdfxiApp::handle_modal_keys`] runs before every
//! shortcut in `ui.rs`, gives the open question its own Escape/Enter, keeps
//! text entry alive only for questions that own a text field, removes the
//! remaining keys that would otherwise reach a widget behind it, and then tells
//! `handle_keyboard` to return without dispatching a single document command.
//!
//! Adding a question means adding a [`ModalKind`] variant, a detection arm in
//! `modal_open`, and a key arm in `handle_modal_keys`. The source-scan test in
//! this file fails when a new question-shaped field is added to the app without
//! being named in `modal_open`.

use egui::{Key, Modifiers};

use crate::ui::shell::diagnose::DiagnoseUiState;
use crate::ui::{AppCommand, CloseChoice, PdfxiApp};

/// Temp-data id: the question that owned the keyboard on the previous frame.
const LAST_MODAL_ID: &str = "pdfxi.shell.modal.last";
/// Temp-data id: a question asking its surface to focus its first control.
const MODAL_FOCUS_ID: &str = "pdfxi.shell.modal.focus";
/// Temp-data id prefix: the focusable widget ids of one question.
const MODAL_OWNED_IDS_ID: &str = "pdfxi.shell.modal.owned";
/// App log window focus contract: when `app_log_window.rs` publishes the ids
/// of its search box and Keep/Clear buttons, they are registered like any other
/// question. Until then the window layer decides ownership.
const APP_LOG_FOCUS_IDS_ID: &str = "pdfxi.app_log.focus_ids";
/// Fill & Sign focus contract: when `forms.rs` publishes the ids of its editor
/// and Flatten/Confirm button, they are registered like any other question.
/// Until then the window layer decides ownership.
const FORMS_FOCUS_IDS_ID: &str = "pdfxi.forms.focus_ids";
/// The Diagnose module keeps its state in this temp-data id. Keep it in sync so
/// `modal_open` can see an open preview without editing `diagnose.rs`.
/// Must match `STATE_ID` in `diagnose.rs`.
const DIAGNOSE_STATE_ID: &str = "pdfxi.shell.diagnose.state";

/// Every question the viewer can put in front of the document.
///
/// The order here is the order `modal_open` tests them, so the question drawn
/// last (topmost) wins when two are somehow set at once. It matches the draw
/// order in `frame_ui`: Diagnose preview and App log last, then file changed,
/// unsaved changes, password, flatten, print.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum ModalKind {
    /// The encrypted-document password prompt.
    PasswordPrompt,
    /// The unsaved-changes Save/Discard/Cancel prompt.
    UnsavedChanges,
    /// The file-changed-on-disk Save As/Overwrite/Cancel dialog.
    SaveConflict,
    /// The idle pre-print panel.
    PrintPanel,
    /// The running print job's progress window.
    PrintProgress,
    /// The App log window's inline Clear confirmation.
    AppLogClear,
    /// The Fill & Sign panel's armed "Confirm flatten" step.
    FlattenConfirm,
    /// The Diagnose with AI preview.
    DiagnosePreview,
}

impl ModalKind {
    /// Whether this question leaves a text field usable while it is open.
    ///
    /// Text-bearing questions are the password prompt, the print panel (page
    /// range and copies), the App log Clear step (the search box is still
    /// live), and the armed flatten step (the form editor behind it is still
    /// live). Every other question is a plain decision: it takes focus and
    /// drops text, paste, copy, cut, IME and navigation keys so none of them
    /// can reach a widget behind its window.
    pub(crate) fn has_text_field(self) -> bool {
        matches!(
            self,
            ModalKind::PasswordPrompt
                | ModalKind::PrintPanel
                | ModalKind::AppLogClear
                | ModalKind::FlattenConfirm
        )
    }
}

impl PdfxiApp {
    /// The one question that currently owns the keyboard, if any.
    ///
    /// This is deliberately the only list of question surfaces: a shortcut
    /// cannot act on the document behind one because `handle_keyboard` asks
    /// here first. Keep the field names in the body; the source-scan test
    /// checks that every question-shaped state field is named here.
    ///
    /// The order is topmost-drawn first: the App log window draws last, then
    /// the file-changed dialog, the unsaved-changes prompt, the password
    /// prompt, the armed flatten step, and the print surfaces.
    pub(crate) fn modal_open(&self) -> Option<ModalKind> {
        if self.diagnose.preview.is_some() {
            return Some(ModalKind::DiagnosePreview);
        }
        if self.app_log_ui.open && self.app_log_ui.clear_pending {
            return Some(ModalKind::AppLogClear);
        }
        if self.save_conflict.is_some() {
            return Some(ModalKind::SaveConflict);
        }
        if self.pending_close.is_some() {
            return Some(ModalKind::UnsavedChanges);
        }
        if self.password_prompt.is_some() {
            return Some(ModalKind::PasswordPrompt);
        }
        if self.forms.panel_open && self.forms.flatten_confirm {
            return Some(ModalKind::FlattenConfirm);
        }
        if self.print_ui.panel_open() {
            return Some(ModalKind::PrintPanel);
        }
        if self.print_ui.is_running() {
            return Some(ModalKind::PrintProgress);
        }
        None
    }

    /// Publish the focusable widget ids of one question for this frame.
    ///
    /// The question's draw code calls this after drawing; the next frame's
    /// [`Self::handle_modal_keys`] uses the list to decide whether the focused
    /// widget belongs to the question. Registering every control makes Tab and
    /// the arrows cycle inside the question instead of walking into the shell.
    pub(crate) fn register_question_focus_ids(
        &self,
        ctx: &egui::Context,
        kind: ModalKind,
        ids: impl IntoIterator<Item = egui::Id>,
    ) {
        let ids: Vec<egui::Id> = ids.into_iter().collect();
        ctx.data_mut(|data| {
            data.insert_temp(egui::Id::new((MODAL_OWNED_IDS_ID, kind)), ids.clone());
        });
        // `egui` computes Tab navigation before the app sees the raw event, so
        // lock Tab on every registered control and cycle the list explicitly.
        // Arrows are left for text fields and radio groups.
        ctx.memory_mut(|memory| {
            for id in ids {
                memory.set_focus_lock_filter(
                    id,
                    egui::EventFilter {
                        tab: true,
                        escape: true,
                        ..Default::default()
                    },
                );
            }
        });
    }

    /// The ids the App log window or the Fill & Sign panel published.
    fn external_question_focus_ids(&self, ctx: &egui::Context, kind: ModalKind) -> Vec<egui::Id> {
        let id = match kind {
            ModalKind::AppLogClear => APP_LOG_FOCUS_IDS_ID,
            ModalKind::FlattenConfirm => FORMS_FOCUS_IDS_ID,
            _ => return Vec::new(),
        };
        ctx.data(|data| data.get_temp::<Vec<egui::Id>>(egui::Id::new(id)))
            .unwrap_or_default()
    }

    /// Whether the focused widget is one of the question's own controls.
    ///
    /// Questions drawn in their own `egui::Window` (the App log Clear step and
    /// the Fill & Sign flatten step) can be recognised from the focused
    /// widget's layer even before the owning file publishes an id list. A
    /// control in a window behind the question is on a different layer, so its
    /// text is stripped.
    pub(crate) fn question_owns_focus(&self, ctx: &egui::Context, kind: ModalKind) -> bool {
        let Some(focused) = ctx.memory(|memory| memory.focused()) else {
            return false;
        };
        let owned = ctx
            .data(|data| data.get_temp::<Vec<egui::Id>>(egui::Id::new((MODAL_OWNED_IDS_ID, kind))))
            .unwrap_or_default();
        if owned.contains(&focused) {
            return true;
        }
        if let Some(layer) = question_window_layer(kind)
            && let Some(response) = ctx.read_response(focused)
        {
            if response.layer_id == layer {
                return true;
            }
            // A window's layer id is normally exactly its title, but a future
            // `.id(...)` would change it. The window's rectangle plus the
            // middle order still distinguishes its controls from the page and
            // panel widgets, which are drawn in the background layer.
            if response.layer_id.order == egui::Order::Middle
                && ctx
                    .memory(|memory| memory.area_rect(layer.id))
                    .is_some_and(|rect| rect.contains(response.rect.center()))
            {
                return true;
            }
        }
        false
    }

    /// Take a one-shot "focus your first control" request for `kind`.
    ///
    /// [`Self::handle_modal_keys`] sets the request when a question opens; the
    /// question's own draw code calls this and calls `Response::request_focus`
    /// on its first control. The App log and Fill & Sign surfaces consume their
    /// own temp-data request instead because their files are owned elsewhere.
    pub(crate) fn take_modal_focus_request(&self, ctx: &egui::Context, kind: ModalKind) -> bool {
        ctx.data_mut(|data| {
            if data.get_temp::<ModalKind>(egui::Id::new(MODAL_FOCUS_ID)) == Some(kind) {
                data.remove::<ModalKind>(egui::Id::new(MODAL_FOCUS_ID));
                true
            } else {
                false
            }
        })
    }

    /// Mirror the Diagnose temp-data state into `self.diagnose`.
    ///
    /// `diagnose.rs` keeps its state in egui temporary data; `modal_open` needs
    /// a value it can read without a `Context`, so the field follows the temp
    /// state at the safe boundaries in `frame_ui`.
    pub(crate) fn sync_diagnose_from_temp(&mut self, ctx: &egui::Context) {
        self.diagnose = ctx
            .data(|data| data.get_temp::<DiagnoseUiState>(egui::Id::new(DIAGNOSE_STATE_ID)))
            .unwrap_or_default();
    }

    /// Copy `self.diagnose` back into the Diagnose temp-data state.
    ///
    /// This is how an Escape handled here reaches the preview's own cancel
    /// path before `diagnose_tick` draws and drops it.
    pub(crate) fn sync_diagnose_to_temp(&self, ctx: &egui::Context) {
        ctx.data_mut(|data| {
            data.insert_temp(egui::Id::new(DIAGNOSE_STATE_ID), self.diagnose.clone());
        });
    }

    /// Give an open question its own keys before any shortcut sees them.
    ///
    /// Returns `true` when a question is open. `handle_keyboard` must then
    /// return without dispatching. Escape is always the question's key. When
    /// the focused widget belongs to the question, Tab/Space/Enter and the
    /// arrows reach it so its buttons and fields work. When focus is behind the
    /// question, text is stripped and the navigation keys are consumed.
    pub(crate) fn handle_modal_keys(&mut self, ctx: &egui::Context) -> bool {
        let last = egui::Id::new(LAST_MODAL_ID);
        let Some(modal) = self.modal_open() else {
            let previous = ctx
                .data(|data| data.get_temp::<Option<ModalKind>>(last))
                .flatten();
            ctx.data_mut(|data| {
                data.insert_temp(last, None::<ModalKind>);
                data.remove::<ModalKind>(egui::Id::new(MODAL_FOCUS_ID));
            });
            if previous.is_some() {
                self.clear_question_focus_state(ctx);
            }
            // BUG-082 review: closing the Fill & Sign panel while its flatten
            // confirmation is armed disarms it, so reopening the panel cannot
            // flatten the form on the first click. `forms.rs` owns the panel
            // close; this is the shell's side of the same guarantee.
            if previous == Some(ModalKind::FlattenConfirm) && !self.forms.panel_open {
                self.forms.flatten_confirm = false;
            }
            return false;
        };

        let previous = ctx
            .data(|data| data.get_temp::<Option<ModalKind>>(last))
            .flatten();
        ctx.data_mut(|data| data.insert_temp(last, Some(modal)));
        if previous != Some(modal) {
            match modal {
                // The password prompt focuses its own field. The Diagnose
                // preview manages its own tab cycle. The App log Clear step
                // is drawn in its own window and takes the modal layer below.
                // The Fill & Sign flatten step leaves the page form editor
                // usable, so it does not.
                ModalKind::PasswordPrompt
                | ModalKind::DiagnosePreview
                | ModalKind::AppLogClear
                | ModalKind::FlattenConfirm => {}
                _ => {
                    ctx.data_mut(|data| {
                        data.insert_temp(egui::Id::new(MODAL_FOCUS_ID), modal);
                    });
                }
            }
        }

        // Pull ids published by the App log window or the Fill & Sign panel
        // into the common registry before deciding who owns the focus.
        let external = self.external_question_focus_ids(ctx, modal);
        if !external.is_empty() {
            self.register_question_focus_ids(ctx, modal, external);
        }
        // A question drawn in its own window makes that window modal, so the
        // document behind it cannot be clicked or focused. This is effective
        // from the next frame; the text and key stripping below covers the
        // first frame.
        if let Some(layer) = question_window_layer(modal) {
            ctx.memory_mut(|memory| memory.set_modal_layer(layer));
        }
        let owns_focus = match modal {
            // The preview owns its own Tab cycle and modal layer.
            ModalKind::DiagnosePreview => true,
            // The inline flatten step is text-bearing by design: its target is
            // the form editor on the page, which lives in the page layer rather
            // than the Fill & Sign window, so the window layer cannot identify
            // it. Until `forms.rs` publishes the editor id, the editor stays
            // focused and typable; Tab is left to the forms panel's own
            // commit/traversal.
            ModalKind::FlattenConfirm
                if self.external_question_focus_ids(ctx, modal).is_empty() =>
            {
                true
            }
            _ => self.question_owns_focus(ctx, modal),
        };

        let escape = ctx.input(|input| input.key_pressed(Key::Escape));
        // The Protect card draws before every question. Record Escape ownership
        // now so it cannot close on the same press (BUG-083).
        self.protect.note_escape_claimed(escape);
        let has_text_field = modal.has_text_field();

        if escape {
            let _ = ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape));
            match modal {
                ModalKind::PasswordPrompt => {
                    self.dispatch(AppCommand::CancelPasswordPrompt, Some(ctx));
                }
                ModalKind::UnsavedChanges => {
                    self.dispatch(AppCommand::ResolveClose(CloseChoice::Cancel), Some(ctx));
                }
                ModalKind::SaveConflict => {
                    self.dispatch(AppCommand::DismissSaveConflict, Some(ctx));
                }
                ModalKind::PrintPanel | ModalKind::PrintProgress => {
                    self.dispatch(AppCommand::CancelPrint, Some(ctx));
                }
                ModalKind::AppLogClear => {
                    self.dispatch(AppCommand::AppLogClearCancel, Some(ctx));
                }
                ModalKind::FlattenConfirm => {
                    self.forms.flatten_confirm = false;
                    self.status = "Flatten cancelled".to_owned();
                }
                ModalKind::DiagnosePreview => self.diagnose.cancel(),
            }
            return true;
        }

        if has_text_field {
            if owns_focus {
                // Text, paste, IME and Enter reach the question's own field or
                // button. Tab cycles inside the question; the Fill & Sign
                // panel keeps its own Tab commit/move handling.
                if modal != ModalKind::FlattenConfirm {
                    cycle_tab_if_requested(ctx, modal);
                }
                return true;
            }
            // Focus is behind the question: nothing typed or navigated may
            // reach it. There is no central Enter default for a text-bearing
            // question; its own focused control owns Enter.
            strip_text_events(ctx);
            consume_navigation_keys(ctx);
            return true;
        }

        // Non-text question: nothing typed, pasted, copied, cut or composed may
        // land in a widget behind its window.
        strip_text_events(ctx);
        if owns_focus {
            // The question's buttons and arrow traversal work. Keep the
            // letter shortcuts that are not button activations, but let Enter
            // activate the focused button rather than a central default.
            if modal != ModalKind::DiagnosePreview {
                cycle_tab_if_requested(ctx, modal);
            }
            match modal {
                ModalKind::UnsavedChanges => {
                    if consume_plain(ctx, Key::S) {
                        self.dispatch(AppCommand::ResolveClose(CloseChoice::Save), Some(ctx));
                    } else if consume_plain(ctx, Key::D) {
                        self.dispatch(AppCommand::ResolveClose(CloseChoice::Discard), Some(ctx));
                    }
                }
                ModalKind::SaveConflict => {
                    if consume_plain(ctx, Key::S) {
                        self.dispatch(AppCommand::SaveAs, Some(ctx));
                    } else if consume_plain(ctx, Key::O) {
                        self.dispatch(AppCommand::OverwriteDocument, Some(ctx));
                    }
                }
                _ => {}
            }
            return true;
        }

        // Focus is behind the question: use the central default and consume
        // the navigation keys so no focused widget behind it can act.
        match modal {
            ModalKind::UnsavedChanges => {
                if consume_plain(ctx, Key::Enter) || consume_plain(ctx, Key::S) {
                    self.dispatch(AppCommand::ResolveClose(CloseChoice::Save), Some(ctx));
                } else if consume_plain(ctx, Key::D) {
                    self.dispatch(AppCommand::ResolveClose(CloseChoice::Discard), Some(ctx));
                }
            }
            ModalKind::SaveConflict => {
                if consume_plain(ctx, Key::Enter) || consume_plain(ctx, Key::S) {
                    self.dispatch(AppCommand::SaveAs, Some(ctx));
                } else if consume_plain(ctx, Key::O) {
                    self.dispatch(AppCommand::OverwriteDocument, Some(ctx));
                }
            }
            ModalKind::DiagnosePreview
            | ModalKind::PrintProgress
            | ModalKind::PrintPanel
            | ModalKind::PasswordPrompt
            | ModalKind::AppLogClear
            | ModalKind::FlattenConfirm => {}
        }
        consume_navigation_keys(ctx);
        true
    }

    /// Forget every question's registered focus ids when the last one closes.
    fn clear_question_focus_state(&self, ctx: &egui::Context) {
        for kind in [
            ModalKind::PasswordPrompt,
            ModalKind::UnsavedChanges,
            ModalKind::SaveConflict,
            ModalKind::PrintPanel,
            ModalKind::PrintProgress,
            ModalKind::AppLogClear,
            ModalKind::FlattenConfirm,
            ModalKind::DiagnosePreview,
        ] {
            ctx.data_mut(|data| {
                data.remove::<Vec<egui::Id>>(egui::Id::new((MODAL_OWNED_IDS_ID, kind)));
            });
        }
        ctx.data_mut(|data| {
            data.remove::<Vec<egui::Id>>(egui::Id::new(APP_LOG_FOCUS_IDS_ID));
            data.remove::<Vec<egui::Id>>(egui::Id::new(FORMS_FOCUS_IDS_ID));
        });
    }
}

/// The window layer that draws a question whose surface is its own
/// `egui::Window`.
///
/// Only the App log Clear step qualifies: its search and confirmation buttons
/// live in the App log window, so making that window modal confines focus to it.
/// The Fill & Sign flatten step must not make its window modal, because the
/// form editor it keeps usable is on the page below that window.
fn question_window_layer(kind: ModalKind) -> Option<egui::LayerId> {
    let title = match kind {
        ModalKind::AppLogClear => "App log",
        _ => return None,
    };
    // BUG-071: an App log Clear question, like every question, paints in the
    // Foreground order above the scrim, so its focus ids live in that layer.
    Some(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::new(title),
    ))
}

/// Cycle the registered controls of `kind` when Tab/Shift+Tab was pressed.
///
/// The controls carry a Tab focus lock (see
/// [`PdfxiApp::register_question_focus_ids`]), so this manual move is what
/// advances focus and wraps at the ends.
fn cycle_tab_if_requested(ctx: &egui::Context, kind: ModalKind) {
    let Some(held) = ctx.input(|input| presses(input, Key::Tab).next()) else {
        return;
    };
    let backwards = held.shift;
    if cycle_question_focus(ctx, kind, backwards) {
        let _ = consume_plain(ctx, Key::Tab);
    }
}

/// Move focus to the next or previous registered control, wrapping at the end.
fn cycle_question_focus(ctx: &egui::Context, kind: ModalKind, backwards: bool) -> bool {
    let ids = ctx
        .data(|data| data.get_temp::<Vec<egui::Id>>(egui::Id::new((MODAL_OWNED_IDS_ID, kind))))
        .unwrap_or_default();
    if ids.is_empty() {
        return false;
    }
    let focused = ctx.memory(|memory| memory.focused());
    let Some(index) = focused.and_then(|id| ids.iter().position(|owned| *owned == id)) else {
        return false;
    };
    let next = if backwards {
        (index + ids.len() - 1) % ids.len()
    } else {
        (index + 1) % ids.len()
    };
    ctx.memory_mut(|memory| memory.request_focus(ids[next]));
    true
}

/// The modifiers held at each press of `key` in this frame.
///
/// `InputState::modifiers` is the state when the frame is drawn. In a slow
/// frame the keys may already be up again, so Ctrl+S would be lost and Ctrl+F
/// would count as a plain F (BUG-226). A key's meaning is decided here, by the
/// modifiers stored with the press itself.
pub(crate) fn presses(input: &egui::InputState, key: Key) -> impl Iterator<Item = Modifiers> + '_ {
    input.events.iter().filter_map(move |event| match event {
        egui::Event::Key {
            key: pressed_key,
            pressed: true,
            modifiers,
            ..
        } if *pressed_key == key => Some(*modifiers),
        _ => None,
    })
}

/// The modifiers held at the last mouse button event of this frame, or the
/// current ones when there is none (a click made with the keyboard).
pub(crate) fn click_modifiers(input: &egui::InputState) -> Modifiers {
    input
        .events
        .iter()
        .rev()
        .find_map(|event| match event {
            egui::Event::PointerButton { modifiers, .. } => Some(*modifiers),
            _ => None,
        })
        .unwrap_or(input.modifiers)
}

/// Consume one plain press of `key`, ignoring extra Shift/Alt.
fn consume_plain(ctx: &egui::Context, key: Key) -> bool {
    ctx.input_mut(|input| input.consume_key(Modifiers::NONE, key))
}

/// Drop every event that could insert or read text.
///
/// Copy is included: a non-text question must not read a selection behind it
/// either, and the question itself has nothing to copy.
fn strip_text_events(ctx: &egui::Context) {
    ctx.input_mut(|input| {
        input.events.retain(|event| {
            !matches!(
                event,
                egui::Event::Text(_)
                    | egui::Event::Paste(_)
                    | egui::Event::Copy
                    | egui::Event::Cut
                    | egui::Event::Ime(egui::ImeEvent::Commit(_))
            )
        });
    });
}

/// Consume the keys that move focus, activate a focused widget, or scroll.
fn consume_navigation_keys(ctx: &egui::Context) {
    for key in [
        Key::Space,
        Key::Enter,
        Key::Tab,
        Key::ArrowUp,
        Key::ArrowDown,
        Key::ArrowLeft,
        Key::ArrowRight,
        Key::Home,
        Key::End,
        Key::PageUp,
        Key::PageDown,
        Key::Delete,
        Key::Backspace,
    ] {
        let _ = consume_plain(ctx, key);
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::*;
    use crate::OpenOutcome;
    use crate::ui::shell::diagnose::{
        DiagnoseError, DiagnosePreview, DiagnoseReport, DiagnoseSender, DiagnoseUiState,
        set_test_sender,
    };
    use crate::ui::shell::session::{PasswordPrompt, PendingClose, SaveConflict};
    use egui::accesskit::Role;
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT, Queryable};
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    /// A sender that counts how many reports reached it.
    struct CountingSender(Arc<AtomicUsize>);

    impl DiagnoseSender for CountingSender {
        fn send(&self, _text: &str) -> Result<String, DiagnoseError> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Ok("advice".to_owned())
        }
    }

    /// Clear the thread-local fake sender even when a test fails.
    struct SenderReset;

    impl Drop for SenderReset {
        fn drop(&mut self) {
            set_test_sender(None);
        }
    }

    /// Build a full frame with a Diagnose preview open.
    ///
    /// The preview state lives in the same temp-data id `diagnose.rs` uses; the
    /// test inserts it directly so it can choose online or offline without an
    /// assistant endpoint.
    fn diagnose_preview_harness(app: PdfxiApp, offline: bool) -> Harness<'static, PdfxiApp> {
        let mut harness = Harness::builder()
            .with_size(egui::vec2(1100.0, 780.0))
            .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), app);
        harness.state_mut().show_error(
            crate::ui::shell::user_error::ErrorKind::PdfEngineFailed,
            "diagnose-test",
        );
        let error = harness
            .state()
            .error_banner_error()
            .cloned()
            .expect("the banner error exists");
        let report = DiagnoseReport::for_user_error(&error);
        let state = DiagnoseUiState {
            checked_crash: true,
            preview: Some(DiagnosePreview::new(report, offline)),
            ..DiagnoseUiState::default()
        };
        let ctx = harness.ctx.clone();
        ctx.data_mut(|data| {
            data.insert_temp(egui::Id::new("pdfxi.shell.diagnose.state"), state);
        });
        harness.run_steps(4);
        harness
    }

    #[test]
    fn diagnose_preview_escape_cancels_and_sends_nothing() {
        let calls = Arc::new(AtomicUsize::new(0));
        set_test_sender(Some(Arc::new(CountingSender(calls.clone()))));
        let _reset = SenderReset;
        let mut harness = diagnose_preview_harness(PdfxiApp::new(), true);
        assert!(
            harness.state().diagnose.preview.is_some(),
            "the preview opens"
        );
        press_escape(&mut harness);
        assert!(
            harness.state().diagnose.preview.is_none(),
            "Escape cancels the preview"
        );
        assert_eq!(calls.load(Ordering::SeqCst), 0, "Escape sent nothing");
    }

    #[test]
    fn diagnose_preview_tab_cycles_and_buttons_activate() {
        let calls = Arc::new(AtomicUsize::new(0));
        set_test_sender(Some(Arc::new(CountingSender(calls.clone()))));
        let _reset = SenderReset;
        let mut harness = diagnose_preview_harness(PdfxiApp::new(), false);
        assert!(
            harness
                .state()
                .diagnose
                .preview
                .as_ref()
                .is_some_and(|preview| !preview.offline),
            "the online preview shows Send and Cancel"
        );
        assert!(
            label_focused(&harness, "Send the diagnosis to the AI assistant"),
            "Send starts focused"
        );
        harness.key_press(Key::Tab);
        harness.run_steps(2);
        assert!(label_focused(&harness, "Cancel diagnosis; nothing is sent"));
        harness.key_press(Key::Tab);
        harness.run_steps(3);
        assert!(
            label_focused(&harness, "Send the diagnosis to the AI assistant"),
            "Tab wraps inside"
        );

        harness.key_press(Key::Space);
        harness.run_steps(3);
        assert_eq!(
            calls.load(Ordering::SeqCst),
            1,
            "Space activates the focused Send button"
        );

        harness.key_press(Key::Tab);
        harness.run_steps(2);
        assert!(label_focused(
            &harness,
            "Cancel the diagnosis and stop waiting"
        ));
        harness.key_press(Key::Enter);
        harness.run_steps(3);
        assert!(
            harness.state().diagnose.preview.is_none(),
            "Enter activates the focused Cancel button"
        );
        assert_eq!(calls.load(Ordering::SeqCst), 1, "Cancel sent nothing new");
    }

    #[test]
    fn diagnose_preview_offline_tab_reaches_connect_and_copy() {
        let mut harness = diagnose_preview_harness(PdfxiApp::new(), true);
        assert!(
            harness
                .state()
                .diagnose
                .preview
                .as_ref()
                .is_some_and(|preview| preview.offline),
            "the offline preview shows all four buttons"
        );
        harness.key_press(Key::Tab);
        harness.run_steps(2);
        assert!(label_focused(&harness, "Cancel diagnosis; nothing is sent"));
        harness.key_press(Key::Tab);
        harness.run_steps(2);
        assert!(label_focused(&harness, "Connect to the AI assistant"));
        harness.key_press(Key::Tab);
        harness.run_steps(2);
        assert!(label_focused(&harness, "Copy the diagnostic report"));
    }

    fn fixture(relative: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(relative)
    }

    /// Two tabs with no session, so a shortcut that switches or closes a tab
    /// changes only the shell and never writes a fixture.
    fn question_app() -> PdfxiApp {
        let mut app = PdfxiApp::new();
        assert!(matches!(
            app.open_document(Path::new("first.pdf")),
            OpenOutcome::Opened { .. }
        ));
        assert!(matches!(
            app.open_document(Path::new("second.pdf")),
            OpenOutcome::Opened { .. }
        ));
        let first = app.tab_strip_snapshot()[0].0;
        app.activate_tab(first);
        assert_eq!(app.state.active_tab_id(), Some(first));
        app
    }

    fn with_question(kind: ModalKind) -> PdfxiApp {
        let mut app = question_app();
        let id = app.state.active_tab_id().expect("an active tab");
        match kind {
            ModalKind::PasswordPrompt => {
                app.password_prompt = Some(PasswordPrompt::new(Path::new("locked.pdf")));
            }
            ModalKind::UnsavedChanges => {
                app.pending_close = Some(PendingClose {
                    id,
                    title: "first.pdf".to_owned(),
                });
            }
            ModalKind::SaveConflict => {
                app.save_conflict = Some(SaveConflict {
                    id,
                    path: PathBuf::from("first.pdf"),
                });
            }
            ModalKind::PrintPanel => app.print_ui.open(),
            ModalKind::PrintProgress => app.print_ui.pretend_running_for_test(),
            ModalKind::AppLogClear => {
                app.app_log_ui.open = true;
                app.app_log_ui.clear_pending = true;
            }
            ModalKind::FlattenConfirm => {
                app.forms.panel_open = true;
                app.forms.flatten_confirm = true;
            }
            ModalKind::DiagnosePreview => {
                app.show_error(
                    crate::ui::shell::user_error::ErrorKind::PdfEngineFailed,
                    "diagnose-test",
                );
                let ctx = egui::Context::default();
                app.diagnose_open_from_banner(&ctx);
                app.sync_diagnose_from_temp(&ctx);
            }
        }
        assert_eq!(app.modal_open(), Some(kind), "question setup");
        app
    }

    /// Everything a shortcut could change in the document or the shell.
    #[derive(Debug, PartialEq)]
    struct DocSnapshot {
        tabs: Vec<(crate::TabId, String, bool)>,
        active: Option<crate::TabId>,
        page: Option<usize>,
        zoom: Option<String>,
        rotation: Option<String>,
        view_mode: Option<String>,
        dirty: Option<bool>,
        tool: String,
        scroll: (u32, u32),
        find_open: bool,
        open_dialog_open: bool,
        help_open: bool,
        app_log_open: bool,
        rail: String,
        tools_open: bool,
        protect_open: bool,
        signing_open: bool,
        convert_open: bool,
        print_panel: bool,
        print_running: bool,
        save_conflict: bool,
        pending_close: bool,
        password_prompt: bool,
        app_log_clear: bool,
        flatten_confirm: bool,
        status: String,
    }

    fn snapshot(app: &PdfxiApp) -> DocSnapshot {
        let tab = app.state.active_tab();
        DocSnapshot {
            tabs: app.tab_strip_snapshot(),
            active: app.state.active_tab_id(),
            page: tab.map(|tab| tab.current_page()),
            zoom: tab.map(|tab| format!("{:?}", tab.zoom())),
            rotation: tab.map(|tab| format!("{:?}", tab.rotation())),
            view_mode: tab.map(|tab| format!("{:?}", tab.view_mode())),
            dirty: tab.map(|tab| tab.is_dirty()),
            tool: format!("{:?}", app.state.active_tool()),
            scroll: (app.scroll_x.to_bits(), app.scroll_y.to_bits()),
            find_open: app.find_open,
            open_dialog_open: app.open_dialog_open,
            help_open: app.help_open,
            app_log_open: app.app_log_open(),
            rail: format!("{:?}", app.active_rail),
            tools_open: app.tools_open,
            protect_open: app.protect.open,
            signing_open: app.signing.open,
            convert_open: app.convert.open,
            print_panel: app.print_ui.panel_open(),
            print_running: app.print_ui.is_running(),
            save_conflict: app.save_conflict.is_some(),
            pending_close: app.pending_close.is_some(),
            password_prompt: app.password_prompt.is_some(),
            app_log_clear: app.app_log_ui.clear_pending,
            flatten_confirm: app.forms.flatten_confirm,
            status: app.status().to_owned(),
        }
    }

    fn send_key(app: &mut PdfxiApp, key: Key, modifiers: Modifiers) {
        let ctx = egui::Context::default();
        let mut input = egui::RawInput {
            modifiers,
            ..Default::default()
        };
        input.events.push(egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers,
        });
        let _ = ctx.run(input, |ctx| app.handle_keyboard(ctx));
    }

    /// Every global shortcut in `handle_keyboard`, every `ViewCommand`, the
    /// plain-artboard keys, Delete and the F-keys. Escape is the question's own
    /// key and is tested separately.
    fn shortcuts() -> Vec<(Key, Modifiers)> {
        let ctrl = Modifiers {
            ctrl: true,
            ..Modifiers::NONE
        };
        let shift = Modifiers {
            shift: true,
            ..Modifiers::NONE
        };
        let ctrl_shift = Modifiers {
            ctrl: true,
            shift: true,
            ..Modifiers::NONE
        };
        vec![
            (Key::N, ctrl),
            (Key::O, ctrl),
            (Key::S, ctrl),
            (Key::S, ctrl_shift),
            (Key::W, ctrl),
            (Key::P, ctrl),
            (Key::F, ctrl),
            (Key::Z, ctrl),
            (Key::Y, ctrl),
            (Key::Z, ctrl_shift),
            (Key::Tab, ctrl),
            (Key::Tab, ctrl_shift),
            (Key::Equals, ctrl),
            (Key::Minus, ctrl),
            (Key::Num0, ctrl),
            (Key::Num1, ctrl),
            (Key::Num2, ctrl),
            (Key::R, ctrl),
            (Key::R, ctrl_shift),
            (Key::Num0, ctrl_shift),
            (Key::A, ctrl_shift),
            (Key::L, ctrl_shift),
            (Key::F1, Modifiers::NONE),
            (Key::F3, Modifiers::NONE),
            (Key::F3, shift),
            (Key::F11, Modifiers::NONE),
            (Key::Delete, Modifiers::NONE),
            (Key::PageDown, Modifiers::NONE),
            (Key::PageUp, Modifiers::NONE),
            (Key::ArrowDown, Modifiers::NONE),
            (Key::ArrowUp, Modifiers::NONE),
            (Key::Home, Modifiers::NONE),
            (Key::End, Modifiers::NONE),
            (Key::V, Modifiers::NONE),
            (Key::T, Modifiers::NONE),
            (Key::H, Modifiers::NONE),
            (Key::Y, Modifiers::NONE),
            (Key::F, Modifiers::NONE),
            (Key::M, Modifiers::NONE),
            (Key::Space, Modifiers::NONE),
        ]
    }

    fn assert_every_shortcut_is_blocked(kind: ModalKind) {
        let mut app = with_question(kind);
        let before = snapshot(&app);
        for (key, modifiers) in shortcuts() {
            send_key(&mut app, key, modifiers);
            assert_eq!(
                snapshot(&app),
                before,
                "{kind:?}: {modifiers:?}+{key:?} acted behind the question"
            );
            assert_eq!(
                app.modal_open(),
                Some(kind),
                "{kind:?}: {modifiers:?}+{key:?} closed the question"
            );
        }
    }

    #[test]
    fn password_prompt_owns_every_shortcut() {
        assert_every_shortcut_is_blocked(ModalKind::PasswordPrompt);
    }

    #[test]
    fn unsaved_changes_prompt_owns_every_shortcut() {
        assert_every_shortcut_is_blocked(ModalKind::UnsavedChanges);
    }

    #[test]
    fn file_changed_dialog_owns_every_shortcut() {
        assert_every_shortcut_is_blocked(ModalKind::SaveConflict);
    }

    #[test]
    fn print_panel_owns_every_shortcut() {
        assert_every_shortcut_is_blocked(ModalKind::PrintPanel);
    }

    #[test]
    fn print_progress_owns_every_shortcut() {
        assert_every_shortcut_is_blocked(ModalKind::PrintProgress);
    }

    #[test]
    fn app_log_clear_owns_every_shortcut() {
        assert_every_shortcut_is_blocked(ModalKind::AppLogClear);
    }

    #[test]
    fn flatten_confirmation_owns_every_shortcut() {
        assert_every_shortcut_is_blocked(ModalKind::FlattenConfirm);
    }

    #[test]
    fn diagnose_preview_owns_every_shortcut() {
        assert_every_shortcut_is_blocked(ModalKind::DiagnosePreview);
    }

    fn frame_harness(app: PdfxiApp) -> Harness<'static, PdfxiApp> {
        let mut harness = Harness::builder()
            .with_size(egui::vec2(1280.0, 800.0))
            .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), app);
        harness.run_steps(4);
        harness
    }

    fn press_escape(harness: &mut Harness<'_, PdfxiApp>) {
        harness.key_press(Key::Escape);
        harness.run_steps(3);
    }

    /// The rectangle of a standard `egui::Window` by title.
    fn window_rect(harness: &Harness<'_, PdfxiApp>, title: &str) -> egui::Rect {
        harness
            .ctx
            .memory(|memory| memory.area_rect(egui::Id::new(title)))
            .unwrap_or_else(|| panic!("{title:?} was drawn"))
    }

    /// A window rect after the shell's card clamp moved its layer, if it did.
    fn card_rect(harness: &Harness<'_, PdfxiApp>, title: &str) -> egui::Rect {
        let id = egui::Id::new(title);
        let rect = window_rect(harness, title);
        let layer = harness
            .ctx
            .memory(|memory| memory.layer_ids().filter(|layer| layer.id == id).last());
        match layer {
            Some(layer) => harness
                .ctx
                .layer_transform_to_global(layer)
                .map_or(rect, |transform| transform * rect),
            None => rect,
        }
    }

    /// The page (central) rect the shell leaves for the document.
    fn page_rect(harness: &Harness<'_, PdfxiApp>) -> egui::Rect {
        harness.ctx.available_rect()
    }

    /// Every floating card and question, with the state that opens it.
    const CARD_TITLES: &[&str] = &[
        "Add comment",
        "App log",
        "Combine Files",
        "Convert to PDF",
        "Document properties",
        "Edit PDF",
        "File changed on disk",
        "Fill & Sign",
        "Notifications",
        "Open errors",
        "Organize Pages",
        "Page",
        "Password required",
        "PDFXI help",
        "Place signature",
        "Print",
        "Printing",
        "Protect PDF",
        "Redact and sanitize",
        "Sign",
        "Unsaved changes",
        "Your name",
    ];

    fn document_app() -> PdfxiApp {
        let mut app = PdfxiApp::new();
        let path = fixture("../../fixtures/realworld/microsoft-excel-2019-sample.pdf");
        app.open_document(&path);
        app
    }

    /// Which shell panels are open when a card is opened.
    #[derive(Clone, Copy, Debug)]
    enum CardLayout {
        /// The default Pages rail with the right tools panel.
        Default,
        /// The widest shell chrome: assistant panel, rail and tools panel.
        AssistantAndTools,
    }

    fn card_app_in_layout(title: &str, layout: CardLayout) -> PdfxiApp {
        let mut app = card_app_default(title);
        if matches!(layout, CardLayout::AssistantAndTools) {
            app.active_rail = crate::ui::shell::capabilities::RailItem::AiAssistant;
            app.tools_open = true;
        }
        app
    }

    fn card_app_default(title: &str) -> PdfxiApp {
        let mut app = document_app();
        match title {
            "Add comment" => app.begin_note_draft_at(0, 40.0, 40.0),
            "App log" => app.app_log_ui.open = true,
            "Combine Files" => app.combine.open = true,
            "Convert to PDF" => app.convert.open = true,
            "Document properties" => app.dispatch(AppCommand::DocumentProperties, None),
            "Edit PDF" => app.dispatch(AppCommand::EditDocument, None),
            "File changed on disk" => {
                let id = app.state.active_tab_id().expect("an active tab");
                app.save_conflict = Some(SaveConflict {
                    id,
                    path: PathBuf::from("first.pdf"),
                });
            }
            "Fill & Sign" => app.forms.panel_open = true,
            "Notifications" => app.notifications.open = true,
            "Open errors" => {
                app.record_open_error(crate::OpenError::Io("card placement".to_owned()));
            }
            "Organize Pages" => app.organize.open = true,
            "Page" => app.page_menu.open = true,
            "Password required" => {
                app.password_prompt = Some(PasswordPrompt::new(Path::new("locked.pdf")));
            }
            "PDFXI help" => app.help_open = true,
            "Place signature" => app.signature_place.open = true,
            "Print" => app.print_ui.open(),
            "Printing" => app.print_ui.pretend_running_for_test(),
            "Protect PDF" => app.protect.open = true,
            "Redact and sanitize" => app.redact.open = true,
            "Sign" => app.signing.open = true,
            "Unsaved changes" => {
                let id = app.state.active_tab_id().expect("an active tab");
                app.pending_close = Some(PendingClose {
                    id,
                    title: "first.pdf".to_owned(),
                });
            }
            "Your name" => app.identity_open = true,
            other => panic!("no setup for card {other:?}"),
        }
        app
    }

    /// BUG-071: every card opens over the page only, never the rail, title bar,
    /// command bar, status line or bottom bar. The smallest supported window is
    /// 800x400, and the assistant plus tools panels leave the narrowest page, so
    /// both are covered along with 2x scaling.
    #[test]
    fn every_card_opens_inside_the_page() {
        let mut failures = Vec::new();
        for (size, scale, layout) in [
            (egui::vec2(800.0, 400.0), 1.0_f32, CardLayout::Default),
            (egui::vec2(800.0, 600.0), 1.0, CardLayout::Default),
            (egui::vec2(1280.0, 800.0), 1.0, CardLayout::Default),
            (egui::vec2(1280.0, 800.0), 2.0, CardLayout::Default),
            (egui::vec2(800.0, 400.0), 1.0, CardLayout::AssistantAndTools),
            (
                egui::vec2(1280.0, 800.0),
                1.0,
                CardLayout::AssistantAndTools,
            ),
        ] {
            for title in CARD_TITLES {
                let app = card_app_in_layout(title, layout);
                let mut harness = Harness::builder()
                    .with_size(size)
                    .with_pixels_per_point(scale)
                    .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), app);
                harness.run_steps(8);
                let page = page_rect(&harness);
                let rect = card_rect(&harness, title);
                if !page.expand(0.5).contains_rect(rect) {
                    failures.push(format!(
                        "{size:?} at {scale}x {layout:?}: {title} {rect:?} is outside the page {page:?}"
                    ));
                }
            }
        }
        assert!(
            failures.is_empty(),
            "BUG-071: cards outside the page:\n{}",
            failures.join("\n")
        );
    }

    /// Primary action buttons per card, by their full AccessKit name.
    ///
    /// Each inner slice is one action row entry. A narrow page may paint a
    /// short label (`Del`, `Protect`, `Redact`, `Guide`, ...), but the
    /// accessible name stays full, so the slices below list only the full
    /// names and every entry must be visible.
    fn primary_action_groups(title: &str) -> &'static [&'static [&'static str]] {
        match title {
            "Add comment" => &[&["Save"], &["Cancel"]],
            "App log" => &[&["Clear"], &["Close"]],
            "Combine Files" => &[&["Combine"]],
            "Convert to PDF" => &[&["Convert"]],
            "Edit PDF" => &[&["Done"]],
            "Notifications" => &[&["Mark all read"]],
            "Open errors" => &[&["Clear"]],
            "Organize Pages" => &[&["Delete"]],
            "Password required" => &[&["Open document"], &["Cancel"]],
            "PDFXI help" => &[&["Open user guide"], &["App log"]],
            "Print" => &[&["Print..."], &["Cancel"]],
            "Protect PDF" => &[&["Protect and save as..."], &["Cancel"]],
            "Redact and sanitize" => &[&["Redact current selection"], &["Sanitize and save as..."]],
            "Sign" => &[&["Sign"], &["Close"]],
            _ => &[],
        }
    }

    /// BUG-071 round 4: a card's painted frame must end before the page's right
    /// edge. A content width equal to the page width pushed the frame margin
    /// outside the constrained window, clipping the close button and body text.
    #[test]
    fn every_card_right_edge_fits_the_page() {
        let mut failures = Vec::new();
        for (size, layout) in [
            (egui::vec2(800.0, 400.0), CardLayout::Default),
            (egui::vec2(800.0, 400.0), CardLayout::AssistantAndTools),
        ] {
            for title in CARD_TITLES {
                let app = card_app_in_layout(title, layout);
                let mut harness = Harness::builder()
                    .with_size(size)
                    .with_pixels_per_point(1.0)
                    .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), app);
                harness.run_steps(8);
                let page = page_rect(&harness);
                let rect = card_rect(&harness, title);
                if rect.right() > page.right() + 0.5 {
                    failures.push(format!(
                        "{size:?} {layout:?}: {title} ends at {} past the page right {}",
                        rect.right(),
                        page.right()
                    ));
                }
            }
        }

        let harness = diagnose_harness_at(egui::vec2(800.0, 400.0), 1.0);
        let page = page_rect(&harness);
        let rect = card_rect(&harness, "Diagnose with AI");
        if rect.right() > page.right() + 0.5 {
            failures.push(format!(
                "Diagnose ends at {} past the page right {}",
                rect.right(),
                page.right()
            ));
        }

        assert!(
            failures.is_empty(),
            "BUG-071: card frames past the page right edge:\n{}",
            failures.join("\n")
        );
    }

    /// BUG-071 round 4: the scrolling body keeps the same left inner margin as
    /// the pinned footer, and a control row at the top of a short body is fully
    /// inside the card instead of being cut by the viewport.
    #[test]
    fn card_body_keeps_its_margin_and_shows_whole_rows() {
        let mut failures = Vec::new();

        // Print: the first body sentence and Cancel must share a left edge
        // inside the card.
        let app = card_app_in_layout("Print", CardLayout::Default);
        let mut harness = Harness::builder()
            .with_size(egui::vec2(800.0, 400.0))
            .with_pixels_per_point(1.0)
            .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), app);
        harness.run_steps(8);
        let window = card_rect(&harness, "Print");
        let text = harness
            .get_all_by_label(crate::ui::shell::print_dialog::PRINT_INTRO)
            .next()
            .map(|node| node.rect());
        let first_button = harness
            .get_all_by_label("Print...")
            .map(|node| node.rect())
            .find(|rect| window.contains(rect.center()));
        match (text, first_button) {
            (Some(text), Some(button)) => {
                if text.left() < window.left() + 4.0 {
                    failures.push(format!(
                        "Print body text {} is flush with the card left {}",
                        text.left(),
                        window.left()
                    ));
                }
                if (text.left() - button.left()).abs() > 2.0 {
                    failures.push(format!(
                        "Print body text left {} does not match the Print... row left {}",
                        text.left(),
                        button.left()
                    ));
                }
                if text.right() > window.right() - 2.0 {
                    failures.push(format!(
                        "Print body text {} runs into the card right {}",
                        text.right(),
                        window.right()
                    ));
                }
            }
            _ => failures.push("Print: body text or Print... button was not found".to_owned()),
        }

        // App log: the filter row is the first control row in a short body; it
        // must be fully inside the card, not cut by the scroll viewport.
        let app = card_app_in_layout("App log", CardLayout::Default);
        let mut harness = Harness::builder()
            .with_size(egui::vec2(800.0, 400.0))
            .with_pixels_per_point(1.0)
            .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), app);
        harness.run_steps(8);
        let window = card_rect(&harness, "App log");
        for label in ["Level filter", "Search"] {
            let found = harness
                .get_all_by_label(label)
                .map(|node| node.rect())
                .find(|rect| window.contains(rect.center()));
            match found {
                Some(rect) if !window.contains_rect(rect) => failures.push(format!(
                    "App log {label:?} {rect:?} is cut by the card {window:?}"
                )),
                Some(rect) if rect.right() > window.right() - 2.0 => failures.push(format!(
                    "App log {label:?} {rect:?} runs into the card right {}",
                    window.right()
                )),
                Some(_) => {}
                None => failures.push(format!("App log has no visible {label:?}")),
            }
        }

        // Edit PDF: the selection status is a whole row, not a half-cut line at
        // the bottom of the scrolling body.
        let app = card_app_in_layout("Edit PDF", CardLayout::Default);
        let mut harness = Harness::builder()
            .with_size(egui::vec2(800.0, 400.0))
            .with_pixels_per_point(1.0)
            .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), app);
        harness.run_steps(8);
        let window = card_rect(&harness, "Edit PDF");
        let found = harness
            .get_all_by_label("No object selected")
            .map(|node| node.rect())
            .find(|rect| window.contains(rect.center()));
        match found {
            Some(rect) if !window.contains_rect(rect) => failures.push(format!(
                "Edit PDF status {rect:?} is cut by the card {window:?}"
            )),
            Some(_) => {}
            None => failures.push("Edit PDF has no visible selection status".to_owned()),
        }

        assert!(
            failures.is_empty(),
            "BUG-071: card body margin or clipped control rows:\n{}",
            failures.join("\n")
        );
    }

    /// BUG-071 round 5: a narrow page paints short labels so the footer fits,
    /// but a screen reader must still hear the full action name.
    #[test]
    fn short_painted_labels_keep_full_accessible_names() {
        let cases: &[(&str, &[&str])] = &[
            (
                "Edit PDF",
                &["Delete", "Edit text", "Add text", "Add image"],
            ),
            ("App log", &["Refresh"]),
            ("File changed on disk", &["Save As...", "Overwrite"]),
            ("PDFXI help", &["Open user guide", "App log"]),
            (
                "Organize Pages",
                &[
                    "Rotate left",
                    "Rotate right",
                    "Move up",
                    "Move down",
                    "Insert blank page before",
                    "Insert blank page after",
                ],
            ),
            (
                "Protect PDF",
                &["Protect and save as...", "Copying text and images"],
            ),
            (
                "Redact and sanitize",
                &[
                    "Redact current selection",
                    "Sanitize and save as...",
                    "Remove intersecting annotations",
                    "Remove intersecting links",
                    "Remove intersecting form fields",
                    "Remove /Info metadata",
                ],
            ),
            ("Place signature", &["Place typed signature"]),
        ];
        let mut failures = Vec::new();
        for (title, labels) in cases {
            let app = card_app_in_layout(title, CardLayout::AssistantAndTools);
            let mut harness = Harness::builder()
                .with_size(egui::vec2(800.0, 400.0))
                .with_pixels_per_point(1.0)
                .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), app);
            harness.run_steps(8);
            for label in *labels {
                if harness.query_all_by_label(label).next().is_none() {
                    failures.push(format!(
                        "{title} on the narrow page has no AccessKit node named {label:?}"
                    ));
                }
            }
        }
        assert!(
            failures.is_empty(),
            "BUG-071: short painted labels lost their full AccessKit name:\n{}",
            failures.join("\n")
        );
    }

    /// BUG-071 round 6: a narrow page paints a short window title (Alerts,
    /// Help, Organize, Protect, ...) and a short section heading, but a screen
    /// reader must still hear the full surface name. The painted title stays
    /// short so it fits; the AccessKit window/heading node carries the full
    /// name.
    #[test]
    fn narrow_window_titles_keep_the_full_accessible_name() {
        let windows: &[(&str, &str)] = &[
            ("Notifications", "Notifications"),
            ("PDFXI help", "PDFXI help"),
            ("Organize Pages", "Organize Pages"),
            ("Combine Files", "Combine Files"),
            ("Convert to PDF", "Convert to PDF"),
            ("Protect PDF", "Protect PDF"),
            ("Redact and sanitize", "Redact and sanitize"),
            ("Place signature", "Place signature"),
            ("File changed on disk", "File changed on disk"),
            ("Document properties", "Document properties"),
            ("Open errors", "Open errors"),
        ];
        let headings: &[(&str, &str)] = &[
            ("PDFXI help", "Privacy: what leaves this machine"),
            ("Protect PDF", "Password protection"),
        ];
        let mut failures = Vec::new();
        for (setup, full) in windows {
            let app = card_app_in_layout(setup, CardLayout::AssistantAndTools);
            let mut harness = Harness::builder()
                .with_size(egui::vec2(800.0, 400.0))
                .with_pixels_per_point(1.0)
                .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), app);
            harness.run_steps(8);
            let found = harness
                .query_all_by_role(Role::Window)
                .any(|node| node.accesskit_node().label().as_deref() == Some(*full));
            if !found {
                failures.push(format!(
                    "{setup} on the narrow page has no AccessKit Window named {full:?}"
                ));
            }
        }
        for (setup, full) in headings {
            let app = card_app_in_layout(setup, CardLayout::AssistantAndTools);
            let mut harness = Harness::builder()
                .with_size(egui::vec2(800.0, 400.0))
                .with_pixels_per_point(1.0)
                .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), app);
            harness.run_steps(8);
            if harness.query_all_by_label(full).next().is_none() {
                failures.push(format!(
                    "{setup} on the narrow page has no AccessKit node named {full:?}"
                ));
            }
        }
        assert!(
            failures.is_empty(),
            "BUG-071: short window titles or headings lost their full AccessKit name:\n{}",
            failures.join("\n")
        );
    }

    /// BUG-071 review: the primary action row of every scrolling card is pinned
    /// below its body, so its buttons stay inside the card and the page at the
    /// real minimum window and on the narrow assistant+tools page.
    #[test]
    fn primary_actions_stay_visible_inside_the_page() {
        let mut failures = Vec::new();
        for (size, layout) in [
            (egui::vec2(800.0, 400.0), CardLayout::Default),
            (egui::vec2(800.0, 400.0), CardLayout::AssistantAndTools),
        ] {
            for title in CARD_TITLES {
                let groups = primary_action_groups(title);
                if groups.is_empty() {
                    continue;
                }
                let app = card_app_in_layout(title, layout);
                let mut harness = Harness::builder()
                    .with_size(size)
                    .with_pixels_per_point(1.0)
                    .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), app);
                harness.run_steps(8);
                let page = page_rect(&harness);
                let window = card_rect(&harness, title);
                for group in groups {
                    let mut found = None;
                    for label in *group {
                        if let Some(rect) = harness
                            .get_all_by_role(Role::Button)
                            .filter(|node| node.accesskit_node().label().as_deref() == Some(*label))
                            .map(|node| node.rect())
                            .find(|rect| window.contains(rect.center()))
                        {
                            found = Some((label, rect));
                            break;
                        }
                    }
                    match found {
                        Some((label, rect)) => {
                            if !page.expand(0.5).contains_rect(rect)
                                || !window.expand(0.5).contains_rect(rect)
                            {
                                failures.push(format!(
                                    "{size:?} {layout:?}: {title} action {label:?} {rect:?} \
                                     must be inside window {window:?} and page {page:?}"
                                ));
                            }
                        }
                        None => failures.push(format!(
                            "{size:?} {layout:?}: {title} has no visible action in {group:?} \
                             inside {window:?}"
                        )),
                    }
                }
            }
        }

        // Diagnose is its own harness because it is opened from an error banner.
        let harness = diagnose_harness_at(egui::vec2(800.0, 400.0), 1.0);
        let page = page_rect(&harness);
        let window = card_rect(&harness, "Diagnose with AI");
        for group in [
            &["Send the diagnosis to the AI assistant"][..],
            &["Cancel diagnosis; nothing is sent"][..],
        ] {
            let mut found = None;
            for label in group {
                if let Some(rect) = harness
                    .get_all_by_role(Role::Button)
                    .filter(|node| node.accesskit_node().label().as_deref() == Some(*label))
                    .map(|node| node.rect())
                    .find(|rect| window.contains(rect.center()))
                {
                    found = Some((label, rect));
                    break;
                }
            }
            match found {
                Some((label, rect)) => {
                    if !page.expand(0.5).contains_rect(rect)
                        || !window.expand(0.5).contains_rect(rect)
                    {
                        failures.push(format!(
                            "Diagnose action {label:?} {rect:?} must be inside window {window:?} \
                             and page {page:?}"
                        ));
                    }
                }
                None => failures.push(format!(
                    "Diagnose has no visible action in {group:?} inside {window:?}"
                )),
            }
        }

        assert!(
            failures.is_empty(),
            "BUG-071: primary actions outside the card or page:\n{}",
            failures.join("\n")
        );
    }

    fn diagnose_harness_at(size: egui::Vec2, scale: f32) -> Harness<'static, PdfxiApp> {
        let mut harness = Harness::builder()
            .with_size(size)
            .with_pixels_per_point(scale)
            .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), PdfxiApp::new());
        harness.state_mut().show_error(
            crate::ui::shell::user_error::ErrorKind::PdfEngineFailed,
            "card placement",
        );
        let error = harness
            .state()
            .error_banner_error()
            .cloned()
            .expect("the banner error exists");
        let state = DiagnoseUiState {
            checked_crash: true,
            preview: Some(DiagnosePreview::new(
                DiagnoseReport::for_user_error(&error),
                true,
            )),
            ..DiagnoseUiState::default()
        };
        let ctx = harness.ctx.clone();
        ctx.data_mut(|data| {
            data.insert_temp(egui::Id::new("pdfxi.shell.diagnose.state"), state);
        });
        harness.run_steps(8);
        harness
    }

    /// BUG-071: the Diagnose preview is a question card and obeys the same
    /// page-only placement as every other window.
    #[test]
    fn diagnose_preview_opens_inside_the_page() {
        let mut failures = Vec::new();
        for (size, scale) in [
            (egui::vec2(800.0, 600.0), 1.0_f32),
            (egui::vec2(1280.0, 800.0), 1.0),
            (egui::vec2(1280.0, 800.0), 2.0),
        ] {
            let harness = diagnose_harness_at(size, scale);
            let page = page_rect(&harness);
            let rect = card_rect(&harness, "Diagnose with AI");
            if !page.expand(0.5).contains_rect(rect) {
                failures.push(format!(
                    "{size:?} at {scale}x: Diagnose with AI {rect:?} is outside {page:?}"
                ));
            }
        }
        assert!(
            failures.is_empty(),
            "BUG-071: Diagnose outside the page:\n{}",
            failures.join("\n")
        );
    }

    #[test]
    fn a_question_scrim_layers_above_cards_and_below_the_question() {
        let harness = frame_harness(with_question(ModalKind::UnsavedChanges));
        let scrim = egui::Id::new("pdfxi-question-scrim");
        let scrim_layer = harness
            .ctx
            .memory(|memory| memory.layer_ids().find(|layer| layer.id == scrim))
            .expect("the question paints a scrim");
        assert_eq!(
            scrim_layer.order,
            egui::Order::Middle,
            "the scrim paints above the Middle cards"
        );
        let scrim_rect = harness
            .ctx
            .memory(|memory| memory.area_rect(scrim))
            .expect("the scrim has a rect");
        assert_eq!(
            scrim_rect,
            harness.ctx.content_rect(),
            "the scrim covers the whole window, chrome included"
        );
        let question_layer = harness
            .ctx
            .memory(|memory| {
                memory
                    .layer_ids()
                    .find(|layer| layer.id == egui::Id::new("Unsaved changes"))
            })
            .expect("the question window is drawn");
        assert_eq!(
            question_layer.order,
            egui::Order::Foreground,
            "the question paints above the scrim"
        );

        let closed = frame_harness(question_app());
        assert!(
            !closed
                .ctx
                .memory(|memory| memory.layer_ids().any(|layer| layer.id == scrim)),
            "no question, no scrim"
        );
    }

    /// A question without egui's own modal layer (the Fill & Sign flatten
    /// confirmation) still dims and blocks the page through the scrim and the
    /// shell's question gate.
    #[test]
    fn a_flatten_confirmation_blocks_page_presses_and_wheel() {
        let mut app = with_question(ModalKind::FlattenConfirm);
        // Zoom in so the canvas has a real scroll range; otherwise the clamp
        // would hide a wheel scroll even without the question gate.
        app.state
            .set_zoom(crate::view::Zoom::custom(2.0))
            .expect("the active tab accepts a zoom");
        // Arm a page tool that would place a note on the first press if the
        // page behind the question were still live.
        app.comments.note_tool = true;
        let mut harness = frame_harness(app);
        let page = page_rect(&harness);
        let point = egui::pos2(page.right() - 30.0, page.top() + 30.0);

        harness.hover_at(point);
        harness.drag_at(point);
        harness.run_steps(2);
        harness.drop_at(point);
        harness.run_steps(3);
        assert!(
            harness.state().comments.note_draft.is_none(),
            "a page press and drag did nothing behind the flatten confirmation"
        );

        let scroll = harness.state().scroll_y;
        harness.hover_at(point);
        // A small Point delta is the smooth-scroll path the canvas reads; a
        // large one is reported as a raw wheel and would not exercise it.
        harness.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -3.0),
            modifiers: Modifiers::NONE,
        });
        harness.run_steps(3);
        assert_eq!(
            harness.state().scroll_y,
            scroll,
            "a wheel over the page did not scroll behind the question"
        );

        let zoom = harness
            .state()
            .state
            .active_tab()
            .expect("a document tab")
            .zoom();
        harness.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: egui::vec2(0.0, -3.0),
            modifiers: Modifiers::CTRL,
        });
        harness.run_steps(3);
        harness.event(egui::Event::Zoom(1.25));
        harness.run_steps(3);
        assert_eq!(
            harness
                .state()
                .state
                .active_tab()
                .expect("a document tab")
                .zoom(),
            zoom,
            "Ctrl+wheel and pinch did not zoom behind the question"
        );
    }

    /// AccessKit can invoke a widget without a pointer event, so the shell
    /// widgets are disabled while a question owns the frame, and the question's
    /// own controls stay enabled.
    #[test]
    fn an_open_question_blocks_accesskit_clicks_on_the_shell() {
        let mut harness = frame_harness(with_question(ModalKind::PasswordPrompt));
        assert!(
            !harness.state().find_open,
            "precondition: the find bar is closed"
        );
        harness.get_by_label("Find").click_accesskit();
        harness.run_steps(3);
        assert!(
            !harness.state().find_open,
            "AccessKit could not invoke the toolbar behind the question"
        );
        harness.get_by_label("Cancel").click_accesskit();
        harness.run_steps(3);
        assert!(
            harness.state().password_prompt.is_none(),
            "AccessKit still invokes the question's own Cancel"
        );
    }

    /// BUG-188: below 992 points the side panels are drawers, not docks. They
    /// must be just as inert behind a question, and while they slide away.
    #[test]
    fn accesskit_cannot_use_a_side_panel_behind_a_question_or_while_it_closes() {
        let pages = |harness: &Harness<'_, PdfxiApp>| {
            let tab = harness.state().state.active_tab().expect("a tab");
            tab.page_count()
        };
        for width in [800.0, 1280.0] {
            let mut app = document_app();
            app.active_rail = crate::ui::shell::capabilities::RailItem::Pages;
            app.tools_open = true;
            let mut harness = Harness::builder()
                .with_size(egui::vec2(width, 700.0))
                .with_step_dt(1.0 / 60.0)
                .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), app);
            harness.run_steps(30);
            let (count, grid) = (pages(&harness), harness.state().grid_view);

            harness.state_mut().password_prompt =
                Some(PasswordPrompt::new(Path::new("locked.pdf")));
            harness.run_steps(3);
            for label in ["Add page", "Toggle page layout"] {
                harness.get_by_label(label).click_accesskit();
                harness.run_steps(3);
            }
            assert_eq!(pages(&harness), count, "{width}: no page was added");
            assert_eq!(harness.state().grid_view, grid, "{width}: same layout");

            harness.get_by_label("Cancel").click_accesskit();
            harness.run_steps(3);
            assert!(harness.state().password_prompt.is_none(), "{width}");
            harness.get_by_label("Toggle page layout").click_accesskit();
            harness.run_steps(3);
            assert_ne!(
                harness.state().grid_view,
                grid,
                "{width}: the panel works again once the question is gone"
            );

            if width < 992.0 {
                harness.state_mut().pages_drawer_closed = true;
                harness.step();
                harness.get_by_label("Add page").click_accesskit();
                harness.run_steps(3);
                assert_eq!(pages(&harness), count, "a closing drawer is inert");
            }
        }
    }

    /// BUG-071 round 5: the error banner sits below a question too. Its
    /// Dismiss and Diagnose controls must be disabled in AccessKit, so a
    /// screen reader cannot dismiss the banner or replace the password prompt
    /// with the Diagnose preview.
    #[test]
    fn an_open_question_blocks_accesskit_on_the_error_banner() {
        let mut app = with_question(ModalKind::PasswordPrompt);
        app.show_open_error("PDFXI could not open \"locked.pdf\".");
        let mut harness = frame_harness(app);
        harness.run_steps(2);
        assert!(
            harness.state().open_error_banner.is_some(),
            "precondition: the banner is open"
        );

        harness
            .get_by_role_and_label(egui::accesskit::Role::Button, "Dismiss error")
            .click_accesskit();
        harness.run_steps(3);
        assert!(
            harness.state().open_error_banner.is_some(),
            "AccessKit dismissed the error banner behind the password question"
        );

        harness
            .get_by_role_and_label(egui::accesskit::Role::Button, "Diagnose with AI")
            .click_accesskit();
        harness.run_steps(3);
        assert!(
            harness.state().password_prompt.is_some(),
            "AccessKit opened Diagnose and hid the password question"
        );
        assert!(
            harness.state().open_error_banner.is_some(),
            "the banner disappeared when Diagnose was invoked behind a question"
        );
    }

    /// BUG-071 round 6: a bottom-bar menu is an `Order::Foreground` popup above
    /// the Middle scrim. A question that opens while the menu is showing must
    /// close it, or a screen reader could run a menu item behind the question.
    #[test]
    fn an_open_question_closes_the_shell_menu_that_was_showing() {
        let mut app = document_app();
        app.active_rail = crate::ui::shell::capabilities::RailItem::AiAssistant;
        app.tools_open = true;
        let mut harness = Harness::builder()
            .with_size(egui::vec2(800.0, 400.0))
            .with_pixels_per_point(1.0)
            .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), app);
        harness.state_mut().dispatch(AppCommand::ActualSize, None);
        harness.run_steps(6);
        assert!(
            harness.state().modal_open().is_none(),
            "precondition: no question is open"
        );
        let closed_count = harness.query_all_by_label("Single Page").count();
        harness.get_by_label("More view options").click();
        harness.run_steps(3);
        assert!(
            harness.query_all_by_label("Single Page").count() > closed_count,
            "precondition: the More menu is showing"
        );

        harness.key_press_modifiers(Modifiers::CTRL, Key::P);
        harness.run_steps(4);
        assert_eq!(
            harness.state().modal_open(),
            Some(ModalKind::PrintPanel),
            "Ctrl+P opened the print question"
        );
        assert_eq!(
            harness.query_all_by_label("Single Page").count(),
            closed_count,
            "the More menu stayed above the scrim after the question opened"
        );
    }

    /// BUG-071: a press on the rail or toolbar behind an open question does
    /// nothing, while the question's own controls still respond.
    #[test]
    fn an_open_question_blocks_clicks_on_the_shell_behind_it() {
        let mut harness = frame_harness(with_question(ModalKind::UnsavedChanges));
        let rail = harness.state().active_rail;
        assert!(
            !harness.state().find_open,
            "precondition: the find bar is closed"
        );

        // The rail is behind the scrim (its centre is left of the page).
        harness.get_by_label("Pages").click();
        harness.run_steps(3);
        assert_eq!(
            harness.state().active_rail,
            rail,
            "the rail click was eaten by the scrim"
        );

        // A toolbar button behind the scrim must not dispatch either.
        harness.get_by_label("Find").click();
        harness.run_steps(3);
        assert!(
            !harness.state().find_open,
            "the toolbar click was eaten by the scrim"
        );

        // The question is above the scrim, so its Cancel still works.
        harness.get_by_label("Cancel").click();
        harness.run_steps(3);
        assert!(
            harness.state().pending_close.is_none(),
            "the question's own button still acts"
        );
    }

    /// BUG-082 stays intact with the scrim: Escape and Enter still reach the
    /// open question and nothing else.
    #[test]
    fn the_scrim_keeps_escape_and_enter_on_the_question() {
        let mut escape = frame_harness(with_question(ModalKind::UnsavedChanges));
        press_escape(&mut escape);
        assert!(
            escape.state().pending_close.is_none(),
            "Escape still cancels the prompt"
        );
        assert!(
            !escape.state().find_open,
            "Escape did not open or close another surface"
        );

        let mut enter = frame_harness(with_question(ModalKind::PrintProgress));
        assert!(
            enter.state().print_ui.is_running(),
            "precondition: a print job is running"
        );
        enter.key_press(Key::Enter);
        enter.run_steps(3);
        assert!(
            enter.state().status().contains("Cancelling"),
            "Enter still activates the focused Cancel on the question"
        );
    }

    /// Focus the button named `label` inside the window named `title`.
    fn focus_in_window(harness: &Harness<'_, PdfxiApp>, title: &str, label: &str) {
        let rect = window_rect(harness, title);
        let node = harness
            .query_all_by_label(label)
            .find(|node| rect.contains(node.rect().center()))
            .unwrap_or_else(|| panic!("{label:?} is in {title:?}"));
        node.focus();
    }

    /// Whether any node with this accessible label has keyboard focus.
    fn label_focused(harness: &Harness<'_, PdfxiApp>, label: &str) -> bool {
        harness
            .query_all_by_label(label)
            .any(|node| node.accesskit_node().is_focused())
    }

    /// Tab, Shift+Tab, Space and Enter work on the question's own buttons.
    #[test]
    fn unsaved_changes_buttons_cycle_and_activate_from_the_keyboard() {
        let mut harness = frame_harness(with_question(ModalKind::UnsavedChanges));
        focus_in_window(&harness, "Unsaved changes", "Save");
        harness.run_steps(2);
        assert!(label_focused(&harness, "Save"), "Save starts focused");
        harness.key_press(Key::Tab);
        harness.run_steps(2);
        assert!(label_focused(&harness, "Discard"), "Tab moves to Discard");
        harness.key_press(Key::Tab);
        harness.run_steps(2);
        assert!(label_focused(&harness, "Cancel"), "Tab moves to Cancel");
        harness.key_press(Key::Tab);
        harness.run_steps(3);
        assert!(label_focused(&harness, "Save"), "Tab wraps to Save");
        harness.key_press_modifiers(
            Modifiers {
                shift: true,
                ..Modifiers::NONE
            },
            Key::Tab,
        );
        harness.run_steps(3);
        assert!(label_focused(&harness, "Cancel"), "Shift+Tab wraps back");
        harness.key_press(Key::Space);
        harness.run_steps(3);
        assert!(
            harness.state().pending_close.is_none(),
            "Space activates the focused Cancel button"
        );
    }

    /// Enter on a focused non-default button activates that button.
    #[test]
    fn enter_on_a_focused_discard_button_discards() {
        let mut harness = frame_harness(with_question(ModalKind::UnsavedChanges));
        let before = harness.state().tab_strip_snapshot().len();
        focus_in_window(&harness, "Unsaved changes", "Discard");
        harness.run_steps(2);
        assert!(label_focused(&harness, "Discard"));
        harness.key_press(Key::Enter);
        harness.run_steps(3);
        assert!(harness.state().pending_close.is_none());
        assert_eq!(
            harness.state().tab_strip_snapshot().len(),
            before - 1,
            "Enter on Discard discards, rather than choosing Save As"
        );
    }

    /// Tab cycles the file-changed buttons and Enter activates the focused one.
    #[test]
    fn file_changed_buttons_cycle_and_activate_from_the_keyboard() {
        let mut harness = frame_harness(with_question(ModalKind::SaveConflict));
        focus_in_window(&harness, "File changed on disk", "Save As...");
        harness.run_steps(2);
        assert!(label_focused(&harness, "Save As..."));
        harness.key_press(Key::Tab);
        harness.run_steps(2);
        assert!(label_focused(&harness, "Overwrite"));
        harness.key_press(Key::Tab);
        harness.run_steps(2);
        assert!(label_focused(&harness, "Cancel"));
        harness.key_press(Key::Tab);
        harness.run_steps(3);
        assert!(label_focused(&harness, "Save As..."), "Tab wraps");
        focus_in_window(&harness, "File changed on disk", "Cancel");
        harness.run_steps(2);
        harness.key_press(Key::Enter);
        harness.run_steps(3);
        assert!(
            harness.state().save_conflict.is_none(),
            "Enter activates the focused Cancel, not the default Save As"
        );
    }

    /// Enter and Space activate the focused print-progress Cancel button.
    #[test]
    fn print_progress_cancel_activates_from_enter_and_space() {
        let mut enter_harness = frame_harness(with_question(ModalKind::PrintProgress));
        enter_harness.key_press(Key::Enter);
        enter_harness.run_steps(3);
        assert!(
            enter_harness.state().status().contains("Cancelling"),
            "Enter activates Cancel"
        );

        let mut space_harness = frame_harness(with_question(ModalKind::PrintProgress));
        space_harness.key_press(Key::Space);
        space_harness.run_steps(3);
        assert!(
            space_harness.state().status().contains("Cancelling"),
            "Space activates Cancel"
        );
    }

    #[test]
    fn escape_cancels_the_password_prompt_only() {
        let mut app = with_question(ModalKind::PasswordPrompt);
        app.dispatch(AppCommand::OpenFind, None);
        let mut harness = frame_harness(app);
        press_escape(&mut harness);
        assert!(!harness.state().password_prompt_open());
        assert!(harness.state().find_open, "Escape must not also close Find");
    }

    #[test]
    fn escape_cancels_the_unsaved_changes_prompt() {
        let mut harness = frame_harness(with_question(ModalKind::UnsavedChanges));
        press_escape(&mut harness);
        assert!(harness.state().pending_close.is_none());
    }

    #[test]
    fn enter_saves_the_unsaved_changes_prompt() {
        let dir = crate::test_scratch::folder("unsaved");
        let path = dir.join("unsaved.pdf");
        std::fs::copy(fixture("../../fixtures/minimal.pdf"), &path).expect("copy the fixture");
        let mut app = PdfxiApp::new();
        assert!(matches!(
            app.open_document(&path),
            OpenOutcome::Opened { .. }
        ));
        app.dispatch(
            AppCommand::AddNote {
                page: 0,
                x: 100.0,
                y: 100.0,
                contents: "dirty".to_owned(),
            },
            None,
        );
        let id = app.state.active_tab_id().expect("the open tab");
        app.pending_close = Some(PendingClose {
            id,
            title: "unsaved.pdf".to_owned(),
        });
        let mut harness = frame_harness(app);
        harness.key_press(Key::Enter);
        harness.run_steps(3);
        assert!(
            harness.state().pending_close.is_none(),
            "Enter chooses Save and resolves the prompt"
        );
    }

    #[test]
    fn escape_dismisses_the_file_changed_dialog() {
        let mut harness = frame_harness(with_question(ModalKind::SaveConflict));
        press_escape(&mut harness);
        assert!(harness.state().save_conflict.is_none());
    }

    #[test]
    fn escape_cancels_the_idle_print_panel() {
        let mut harness = frame_harness(with_question(ModalKind::PrintPanel));
        press_escape(&mut harness);
        assert!(!harness.state().print_ui.panel_open());
    }

    #[test]
    fn escape_requests_cancellation_of_a_running_print() {
        let mut harness = frame_harness(with_question(ModalKind::PrintProgress));
        press_escape(&mut harness);
        assert!(
            harness.state().print_ui.is_running(),
            "the progress window stays until the worker stops"
        );
        assert!(harness.state().status().contains("Cancelling"));
    }

    #[test]
    fn escape_keeps_the_app_log() {
        let mut app = with_question(ModalKind::AppLogClear);
        let dir = crate::test_scratch::folder("applog");
        app.set_app_log_directory(&dir);
        app.app_log_ui.open = true;
        app.app_log_ui.clear_pending = true;
        let mut harness = frame_harness(app);
        press_escape(&mut harness);
        assert!(!harness.state().app_log_clear_pending());
        assert!(harness.state().status().contains("kept"));
    }

    #[test]
    fn enter_confirms_the_app_log_clear() {
        let mut app = with_question(ModalKind::AppLogClear);
        let dir = crate::test_scratch::folder("applog-enter");
        // Seed one row, then install a writer whose Clear is queued but never
        // runs. A real worker could finish before the frame, making the test
        // depend on the 40 ms retry versus the first frame.
        {
            let log = crate::app_log::AppLog::with_directory(dir.clone());
            log.info(crate::app_log::Area::App, "A line to clear");
            log.flush();
        }
        app.set_app_log_for_test(crate::app_log::AppLog::queued_clear_for_test(dir.clone()));
        app.app_log_ui.open = true;
        app.refresh_app_log();
        app.app_log_ui.clear_pending = true;
        let mut harness = frame_harness(app);
        harness.get_by_label("Clear the log").focus();
        harness.run_steps(2);
        harness.key_press(Key::Enter);
        // One frame dispatches the confirm. Even if that frame happens to pass
        // the retry interval, the old row keeps the clear pending.
        harness.run_steps(1);
        assert!(!harness.state().app_log_clear_pending());
        assert_eq!(
            harness.state().status(),
            "App log clear requested",
            "Enter requests the clear; it must not claim success before the re-read"
        );
        // Simulate the queued clear landing, then run one explicit retry.
        std::fs::remove_file(dir.join(crate::app_log::LOG_FILE_NAME))
            .expect("remove the seed file");
        harness
            .state_mut()
            .app_log_poll_clear(Instant::now() + Duration::from_millis(100));
        assert_eq!(harness.state().status(), "App log cleared");
    }

    #[test]
    fn escape_cancels_the_flatten_confirmation() {
        let mut harness = frame_harness(with_question(ModalKind::FlattenConfirm));
        press_escape(&mut harness);
        assert!(!harness.state().forms.flatten_confirm);
    }

    /// Delete is read by the canvas, not `handle_keyboard`; with a question open
    /// it must not remove the selected comment behind it.
    #[cfg(feature = "pdfium")]
    #[test]
    fn delete_does_not_remove_a_comment_behind_a_question() {
        let path = fixture("../../fixtures/minimal.pdf");
        let mut app = PdfxiApp::new();
        assert!(matches!(
            app.open_document(&path),
            OpenOutcome::Opened { .. }
        ));
        app.dispatch(
            AppCommand::AddNote {
                page: 0,
                x: 100.0,
                y: 100.0,
                contents: "a note behind the question".to_owned(),
            },
            None,
        );
        assert_eq!(app.annotation_count(), 1, "the note was added");
        let note = app.annotations()[0].clone();
        app.comments.selected = Some((note.page, note.object));
        let id = app.state.active_tab_id().expect("the note tab");
        app.save_conflict = Some(SaveConflict {
            id,
            path: path.clone(),
        });
        let mut harness = frame_harness(app);
        // The question is centred; hover the canvas below it.
        harness.hover_at(egui::pos2(300.0, 650.0));
        harness.run_steps(2);
        harness.key_press(Key::Delete);
        harness.run_steps(3);
        assert_eq!(
            harness.state().annotation_count(),
            1,
            "Delete must not remove the comment behind the question"
        );
        assert!(harness.state().save_conflict.is_some());
    }

    /// BUG-061: a tab switch keeps closing document cards and clears typed
    /// text. Protect and Sign close and lose their secrets; Fill & Sign keeps
    /// its panel but drops the draft; Export stays (tools-panel section) but
    /// drops the old result; the Convert card is not document-scoped and stays.
    #[test]
    fn switching_tabs_closes_document_cards_and_clears_typed_text() {
        let mut app = PdfxiApp::new();
        for relative in ["../../fixtures/minimal.pdf", "../../fixtures/text.pdf"] {
            assert!(matches!(
                app.open_document(&fixture(relative)),
                OpenOutcome::Opened { .. }
            ));
        }
        let first = app.tab_strip_snapshot()[0].0;
        app.activate_tab(first);

        app.protect.open = true;
        app.protect.user_password = "old-user-secret".to_owned();
        app.protect.owner_password = "old-owner-secret".to_owned();
        app.protect.remove_password = "old-remove-secret".to_owned();

        app.signing.open = true;
        app.signing.password = "old-sign-secret".to_owned();

        app.redact.open = true;
        app.redact.result = Some("Redacted copy saved to old.pdf".to_owned());
        app.redact.verified = Some("verified old".to_owned());

        app.forms.panel_open = true;
        app.forms.active = Some("field".to_owned());
        app.forms.draft = "old-form-secret".to_owned();

        app.export_ui.open = true;
        app.export_ui.last_path = Some(PathBuf::from("old-export.docx"));

        app.convert.open = true;
        app.convert.title = "old-convert-title".to_owned();

        app.dispatch(AppCommand::ActivateNextTab, None);
        assert_eq!(
            app.state.active_tab_id(),
            Some(app.tab_strip_snapshot()[1].0),
            "the tab switched"
        );

        assert!(!app.protect.open, "Protect closes with its document");
        assert!(app.protect.user_password.is_empty());
        assert!(app.protect.owner_password.is_empty());
        assert!(app.protect.remove_password.is_empty());

        assert!(!app.signing.open, "Sign closes with its document");
        assert!(app.signing.password.is_empty(), "the sign password is gone");

        assert!(!app.redact.open, "Redact closes with its document");

        assert!(app.forms.draft.is_empty(), "the form draft is gone");
        assert!(
            app.forms.panel_open,
            "the Fill & Sign panel stays open (not a document card)"
        );

        assert!(app.export_ui.open, "Export is a tools-panel section");
        assert!(
            app.export_ui.last_path.is_none(),
            "the old export result is dropped"
        );

        assert!(
            app.convert.open,
            "Convert is not document-scoped and stays open"
        );
        assert_eq!(
            app.convert.title, "old-convert-title",
            "the Convert title is not a secret and survives (recorded finding)"
        );
    }

    /// BUG-061 review: the Sign card's request and signature text are
    /// per-document and must not follow the person to the next file.
    #[test]
    fn switching_tabs_clears_sign_request_and_signature_text() {
        let mut app = PdfxiApp::new();
        for relative in ["../../fixtures/minimal.pdf", "../../fixtures/text.pdf"] {
            assert!(matches!(
                app.open_document(&fixture(relative)),
                OpenOutcome::Opened { .. }
            ));
        }
        let first = app.tab_strip_snapshot()[0].0;
        app.activate_tab(first);

        app.signing.open = true;
        app.signing.password = "old-sign-secret".to_owned();
        app.signing.reason = "old reason".to_owned();
        app.signing.location = "old location".to_owned();
        app.signing.request_recipient = "old@example.com".to_owned();
        app.signing.request_subject = "old subject".to_owned();
        app.signing.request_message = "old message".to_owned();

        app.dispatch(AppCommand::ActivateNextTab, None);

        assert!(!app.signing.open, "Sign closes with its document");
        assert!(
            app.signing.password.is_empty(),
            "the container password goes"
        );
        assert!(app.signing.reason.is_empty(), "the old reason goes");
        assert!(app.signing.location.is_empty(), "the old location goes");
        assert!(
            app.signing.request_recipient.is_empty(),
            "the old recipient goes"
        );
        assert!(
            app.signing.request_subject.is_empty(),
            "the old subject goes"
        );
        assert!(
            app.signing.request_message.is_empty(),
            "the old message goes"
        );
    }

    /// BUG-061 review: closing the Sign card also drops the container password.
    #[test]
    fn closing_the_sign_card_clears_the_container_password() {
        let mut app = PdfxiApp::new();
        app.signing.open = true;
        app.signing.password = "old-sign-secret".to_owned();
        app.close_sign_dialog();
        assert!(!app.signing.open);
        assert!(app.signing.password.is_empty());
    }

    /// BUG-082 review: text-bearing questions keep their own text events.
    #[test]
    fn non_text_questions_strip_text_ime_cut_copy_and_paste() {
        fn text_events() -> Vec<egui::Event> {
            vec![
                egui::Event::Text("typed".to_owned()),
                egui::Event::Paste("pasted".to_owned()),
                egui::Event::Copy,
                egui::Event::Cut,
                egui::Event::Ime(egui::ImeEvent::Commit("ime".to_owned())),
            ]
        }
        let is_text_event = |event: &egui::Event| {
            matches!(
                event,
                egui::Event::Text(_)
                    | egui::Event::Paste(_)
                    | egui::Event::Copy
                    | egui::Event::Cut
                    | egui::Event::Ime(egui::ImeEvent::Commit(_))
            )
        };

        for kind in [
            ModalKind::UnsavedChanges,
            ModalKind::SaveConflict,
            ModalKind::PrintProgress,
        ] {
            let mut app = with_question(kind);
            let ctx = egui::Context::default();
            let input = egui::RawInput {
                events: text_events(),
                ..Default::default()
            };
            let mut remaining = Vec::new();
            let _ = ctx.run(input, |ctx| {
                let _ = app.handle_modal_keys(ctx);
                remaining = ctx.input(|input| input.events.clone());
            });
            assert!(
                !remaining.iter().any(is_text_event),
                "{kind:?} let a text event through"
            );
        }

        for kind in [
            ModalKind::PasswordPrompt,
            ModalKind::PrintPanel,
            ModalKind::AppLogClear,
            ModalKind::FlattenConfirm,
        ] {
            let mut app = with_question(kind);
            let ctx = egui::Context::default();
            // Focus a registered control so the question owns the keyboard.
            let focus_id = egui::Id::new(("text-bearing-focus", kind));
            app.register_question_focus_ids(&ctx, kind, [focus_id]);
            ctx.memory_mut(|memory| memory.request_focus(focus_id));
            let input = egui::RawInput {
                events: text_events(),
                ..Default::default()
            };
            let mut remaining = Vec::new();
            let _ = ctx.run(input, |ctx| {
                let _ = app.handle_modal_keys(ctx);
                remaining = ctx.input(|input| input.events.clone());
            });
            assert!(
                remaining
                    .iter()
                    .any(|event| matches!(event, egui::Event::Text(_))),
                "{kind:?} must keep its text fields working"
            );
        }
    }

    /// BUG-082 review: a drop must not open a file behind a question.
    #[test]
    fn drag_and_drop_is_ignored_while_a_question_is_open() {
        let mut app = with_question(ModalKind::SaveConflict);
        let before = app.state.tab_count();
        let ctx = egui::Context::default();
        let input = egui::RawInput {
            dropped_files: vec![egui::DroppedFile {
                path: Some(fixture("../../fixtures/minimal.pdf")),
                name: "minimal.pdf".to_owned(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| app.frame_ui(ctx));
        assert_eq!(
            app.state().tab_count(),
            before,
            "a drop must not open a tab behind the question"
        );
        assert!(app.save_conflict.is_some(), "the question stays open");
    }

    /// BUG-082 review: the dialog drawn last (file changed) owns Escape, not
    /// the unsaved-changes prompt below it.
    #[test]
    fn save_conflict_wins_escape_over_the_unsaved_changes_prompt() {
        let mut app = with_question(ModalKind::UnsavedChanges);
        let id = app.state.active_tab_id().expect("a tab");
        app.save_conflict = Some(SaveConflict {
            id,
            path: PathBuf::from("first.pdf"),
        });
        assert_eq!(app.modal_open(), Some(ModalKind::SaveConflict));
        send_key(&mut app, Key::Escape, Modifiers::NONE);
        assert!(
            app.save_conflict.is_none(),
            "the topmost dialog owns Escape"
        );
        assert!(
            app.pending_close.is_some(),
            "the prompt below must stay open"
        );
    }

    /// BUG-082 review: a second close request keeps the prompt already open
    /// and closes the window after it resolves.
    #[test]
    fn a_second_close_request_keeps_an_open_prompt() {
        let mut app = PdfxiApp::new();
        for relative in ["../../fixtures/minimal.pdf", "../../fixtures/text.pdf"] {
            assert!(matches!(
                app.open_document(&fixture(relative)),
                OpenOutcome::Opened { .. }
            ));
        }
        let first = app.tab_strip_snapshot()[0].0;
        app.pending_close = Some(PendingClose {
            id: first,
            title: "keep me".to_owned(),
        });
        app.dispatch(
            AppCommand::AddNote {
                page: 0,
                x: 100.0,
                y: 100.0,
                contents: "dirty".to_owned(),
            },
            None,
        );
        assert!(app.begin_window_close_prompt());
        assert_eq!(
            app.pending_close
                .as_ref()
                .map(|pending| pending.title.as_str()),
            Some("keep me"),
            "the open prompt must not be overwritten"
        );
        assert!(app.close_window_after_resolve);
    }

    #[cfg(feature = "pdfium")]
    fn forms_app_with_text_editor() -> (PdfxiApp, String) {
        let mut app = PdfxiApp::new();
        assert!(matches!(
            app.open_document(&fixture(
                "../../fixtures/realworld/pdfxi-forms-selfmade.pdf"
            )),
            OpenOutcome::Opened { .. }
        ));
        app.refresh_forms();
        let field = app
            .forms
            .model
            .as_ref()
            .expect("the form fixture loads a model")
            .fields()
            .iter()
            .find(|field| field.kind == pdfxi_forms::FormFieldKind::Text)
            .expect("a text field")
            .clone();
        app.forms.panel_open = true;
        app.forms.active = Some(field.name.clone());
        app.forms.focus_index = 0;
        app.forms.draft = "before".to_owned();
        (app, field.name)
    }

    /// BUG-082 review: the armed flatten step is inline, so the form editor
    /// behind it must keep receiving text, paste and Backspace.
    #[cfg(feature = "pdfium")]
    #[test]
    fn flatten_confirmation_keeps_the_form_editor_typable() {
        let (mut app, _name) = forms_app_with_text_editor();
        app.forms.flatten_confirm = true;
        assert_eq!(app.modal_open(), Some(ModalKind::FlattenConfirm));
        let mut harness = frame_harness(app);
        harness.state_mut().forms.draft.clear();
        harness.run_steps(2);
        let input = harness
            .get_all_by_role(Role::TextInput)
            .find(|node| node.accesskit_node().value().as_deref() == Some(""))
            .expect("the form editor is drawn");
        input.focus();
        harness.run_steps(2);
        harness
            .get_all_by_role(Role::TextInput)
            .find(|node| node.accesskit_node().value().as_deref() == Some(""))
            .expect("the form editor is still drawn")
            .type_text("a b");
        harness.run_steps(2);
        assert_eq!(
            harness.state().forms.draft,
            "a b",
            "typing, including Space, must reach the form editor"
        );
        harness.event(egui::Event::Paste("!".to_owned()));
        harness.run_steps(2);
        assert_eq!(
            harness.state().forms.draft,
            "a b!",
            "Paste must reach the form editor"
        );
        harness.key_press(Key::Backspace);
        harness.run_steps(2);
        assert_eq!(
            harness.state().forms.draft,
            "a b",
            "Backspace must reach the form editor"
        );
    }

    /// BUG-082 review: closing the Fill & Sign panel while the flatten step is
    /// armed disarms it, so reopening the panel cannot flatten the form on the
    /// first click.
    #[cfg(feature = "pdfium")]
    #[test]
    fn closing_the_forms_panel_disarms_the_flatten_confirmation() {
        let (mut app, _name) = forms_app_with_text_editor();
        app.forms.flatten_confirm = true;
        let mut harness = frame_harness(app);
        harness.run_steps(2);
        assert!(
            harness.state().forms.flatten_confirm,
            "precondition: the confirmation is armed while the panel is open"
        );
        harness.state_mut().forms.panel_open = false;
        harness.run_steps(3);
        assert!(
            !harness.state().forms.flatten_confirm,
            "closing the panel must clear the armed confirmation"
        );
    }

    /// BUG-082 review: the print panel is a text-bearing question. A form
    /// editor focused behind it must not receive the page-range typing or
    /// Enter, whether the panel opens from Ctrl+P or the toolbar path.
    #[cfg(feature = "pdfium")]
    #[test]
    fn print_panel_takes_the_range_field_from_a_focused_form_editor() {
        let (mut app, _name) = forms_app_with_text_editor();
        app.print_ui.open();
        app.print_ui.prepare_custom_range_for_test("");
        app.print_ui.set_copies_for_test(1);
        let mut harness = frame_harness(app);
        let form_input = harness
            .get_all_by_role(Role::TextInput)
            .find(|node| node.accesskit_node().value().as_deref() == Some("before"))
            .expect("the form editor is drawn");
        form_input.focus();
        harness.run_steps(2);

        // Re-open through Ctrl+P after closing the panel the harness opened.
        harness.state_mut().print_ui.close();
        harness.run_steps(2);
        harness.key_press_modifiers(
            Modifiers {
                ctrl: true,
                ..Modifiers::NONE
            },
            Key::P,
        );
        harness.run_steps(4);
        assert!(harness.state().print_ui.panel_open(), "Ctrl+P opens it");
        assert!(
            harness
                .get_by_role_and_label(Role::TextInput, "Pages")
                .accesskit_node()
                .is_focused(),
            "the range field takes focus from the form editor"
        );
        let draft = harness.state().forms.draft.clone();
        harness
            .get_by_role_and_label(Role::TextInput, "Pages")
            .type_text("1-3");
        harness.run_steps(2);
        assert_eq!(
            harness.state().print_ui.range_text_for_test(),
            "1-3",
            "typing reaches the range field"
        );
        harness.key_press(Key::Enter);
        harness.run_steps(3);
        assert_eq!(
            harness.state().print_ui.range_text_for_test(),
            "1-3",
            "Enter keeps the typed range"
        );
        assert_eq!(
            harness.state().forms.draft,
            draft,
            "Enter must not commit the form editor behind the panel"
        );

        // The toolbar path calls the same method.
        harness.state_mut().print_ui.close();
        harness
            .state_mut()
            .print_ui
            .prepare_custom_range_for_test("");
        let form_input = harness
            .get_all_by_role(Role::TextInput)
            .find(|node| node.accesskit_node().value().as_deref() == Some("before"))
            .expect("the form editor is still drawn");
        form_input.focus();
        harness.run_steps(2);
        harness.state_mut().open_print_panel();
        harness.run_steps(4);
        assert!(
            harness
                .get_by_role_and_label(Role::TextInput, "Pages")
                .accesskit_node()
                .is_focused(),
            "the toolbar path also focuses the range field"
        );
        let draft = harness.state().forms.draft.clone();
        harness
            .get_by_role_and_label(Role::TextInput, "Pages")
            .type_text("4-5");
        harness.run_steps(2);
        assert_eq!(harness.state().print_ui.range_text_for_test(), "4-5");
        assert_eq!(harness.state().forms.draft, draft);
    }

    /// BUG-082 review: a password prompt keeps its own field focused and takes
    /// text and paste in a full frame.
    #[test]
    fn password_prompt_keeps_text_and_paste_in_a_full_frame() {
        let mut harness = frame_harness(with_question(ModalKind::PasswordPrompt));
        assert!(
            harness
                .get_by_role_and_label(Role::PasswordInput, "Password")
                .accesskit_node()
                .is_focused(),
            "the password field starts focused"
        );
        harness
            .get_by_role_and_label(Role::PasswordInput, "Password")
            .type_text("abc");
        harness.run_steps(2);
        harness.event(egui::Event::Paste("d".to_owned()));
        harness.run_steps(2);
        assert_eq!(
            harness
                .state()
                .password_prompt
                .as_ref()
                .expect("the prompt is open")
                .input,
            "abcd",
            "text and paste reach the password field"
        );

        // Tab stays in the password question and never reaches the shell.
        for _ in 0..5 {
            harness.key_press(Key::Tab);
            harness.run_steps(2);
            assert!(
                ["Password", "Show password", "Open document", "Cancel"]
                    .iter()
                    .any(|label| label_focused(&harness, label)),
                "Tab must stay inside the password question"
            );
        }
    }

    /// BUG-082 review: the App log search keeps text and paste in a full frame
    /// while the Clear confirmation is open, and Tab stays in that window.
    #[test]
    fn app_log_search_keeps_text_and_paste_in_a_full_frame() {
        let dir = crate::test_scratch::folder("applog-search");
        let mut app = PdfxiApp::new();
        app.set_app_log_directory(&dir);
        app.app_log_ui.open = true;
        app.app_log_ui.clear_pending = true;
        app.app_log_ui.search.clear();
        let mut harness = frame_harness(app);
        harness
            .get_by_role_and_label(Role::TextInput, "Search")
            .focus();
        harness.run_steps(2);
        harness
            .get_by_role_and_label(Role::TextInput, "Search")
            .type_text("abc");
        harness.run_steps(2);
        harness.event(egui::Event::Paste("d".to_owned()));
        harness.run_steps(2);
        assert_eq!(
            harness.state().app_log_search(),
            "abcd",
            "text and paste reach the App log search"
        );

        // Tab is confined to the App log window, not the document behind it.
        let focused = harness.ctx.memory(|memory| memory.focused());
        let app_log_layer = focused
            .and_then(|id| harness.ctx.read_response(id))
            .map(|response| response.layer_id)
            .expect("the search has a response");
        for step in 0..40 {
            harness.key_press(Key::Tab);
            harness.run_steps(2);
            let after = harness.ctx.memory(|memory| memory.focused());
            let layer = after.and_then(|id| harness.ctx.read_response(id).map(|r| r.layer_id));
            assert!(
                after.is_none() || layer == Some(app_log_layer),
                "Tab left the App log window at step {step}: {layer:?}"
            );
        }
        assert!(
            !label_focused(&harness, "Page number"),
            "Tab must not reach the shell behind the App log"
        );
        assert!(
            !label_focused(&harness, "Page number"),
            "Tab must not reach the shell behind the App log"
        );
    }

    /// BUG-082 review: App log Clear must not let typing reach a form editor
    /// that had focus behind its window. The App log is its own layer, so the
    /// focused form editor is not one of the question's controls and its text
    /// is stripped. The App log search itself stays usable.
    #[cfg(feature = "pdfium")]
    #[test]
    fn app_log_clear_strips_typing_from_a_focused_form_editor() {
        let dir = crate::test_scratch::folder("applog-clear");
        let (mut app, _name) = forms_app_with_text_editor();
        app.set_app_log_directory(&dir);
        app.app_log_ui.open = true;
        let mut harness = frame_harness(app);
        let form_input = harness
            .get_all_by_role(Role::TextInput)
            .find(|node| node.accesskit_node().value().as_deref() == Some("before"))
            .expect("the form editor is drawn");
        form_input.focus();
        harness.run_steps(2);
        assert!(
            harness.ctx.wants_keyboard_input(),
            "precondition: the form editor has the keyboard"
        );
        let form_focus = harness.ctx.memory(|memory| memory.focused());
        assert!(form_focus.is_some(), "the form editor holds a focus id");
        harness.state_mut().app_log_ui.clear_pending = true;
        harness.run_steps(4);
        assert_ne!(
            harness.ctx.memory(|memory| memory.focused()),
            form_focus,
            "the App log question must not leave the form editor focused"
        );
        let draft = harness.state().forms.draft.clone();
        harness.key_press(Key::A);
        harness.run_steps(2);
        assert_eq!(
            harness.state().forms.draft,
            draft,
            "keys pressed while the App log question is open must not reach the form editor"
        );

        // The App log's own search still takes text and paste once focused.
        harness
            .get_by_role_and_label(Role::TextInput, "Search")
            .focus();
        harness.run_steps(2);
        harness
            .get_by_role_and_label(Role::TextInput, "Search")
            .type_text("abc");
        harness.run_steps(2);
        assert_eq!(harness.state().app_log_search(), "abc");
    }

    /// BUG-082 review: a non-text question takes focus on open, and while it is
    /// open its keys do not reach the form editor that had focus.
    #[cfg(feature = "pdfium")]
    #[test]
    fn non_text_question_blocks_a_focused_form_editor() {
        let (app, _name) = forms_app_with_text_editor();
        let id = app.state.active_tab_id().expect("the form tab");
        let mut harness = frame_harness(app);
        let form_input = harness
            .get_all_by_role(Role::TextInput)
            .find(|node| node.accesskit_node().value().as_deref() == Some("before"))
            .expect("the form editor is drawn");
        form_input.focus();
        harness.run_steps(2);
        assert!(
            harness.ctx.wants_keyboard_input(),
            "precondition: the form editor has the keyboard"
        );
        let form_focus = harness.ctx.memory(|memory| memory.focused());
        assert!(form_focus.is_some(), "the form editor holds a focus id");

        // The question opens now; it must ask for its first control.
        harness.state_mut().print_ui.pretend_running_for_test();
        harness.run_steps(4);
        let focused = harness.ctx.memory(|memory| memory.focused());
        assert_ne!(
            focused, form_focus,
            "the question must take focus from the form editor"
        );
        assert!(focused.is_some(), "the question focuses its first control");
        assert!(
            harness
                .state()
                .question_owns_focus(&harness.ctx, ModalKind::PrintProgress),
            "the focused control belongs to the question"
        );

        // Whatever the focus change committed once, the keys pressed while the
        // question is open must not touch the form editor again.
        let draft = harness.state().forms.draft.clone();
        let revisions = harness
            .state()
            .sessions
            .get(&id)
            .expect("session")
            .revision_count();
        harness.key_press(Key::Tab);
        harness.run_steps(3);
        assert!(
            harness
                .state()
                .question_owns_focus(&harness.ctx, ModalKind::PrintProgress),
            "Tab stays inside the question"
        );
        harness.key_press(Key::Space);
        harness.run_steps(3);
        assert!(
            harness.state().status().contains("Cancelling"),
            "Space activates the focused Cancel button, not the form"
        );
        assert_eq!(
            harness.state().forms.draft,
            draft,
            "Space changed the form draft"
        );
        assert_eq!(
            harness
                .state()
                .sessions
                .get(&id)
                .expect("session")
                .revision_count(),
            revisions,
            "Space committed a form edit"
        );
    }

    /// BUG-082 review: a focused card button behind a non-text question is not
    /// activated by Space; the question's own Cancel is.
    #[test]
    fn non_text_question_blocks_a_focused_card_button() {
        let mut app = PdfxiApp::new();
        assert!(matches!(
            app.open_document(&fixture("../../fixtures/minimal.pdf")),
            OpenOutcome::Opened { .. }
        ));
        let mut harness = Harness::builder()
            .with_size(egui::vec2(800.0, 400.0))
            .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), app);
        harness.run_steps(4);
        harness.get_by_label("More view options").focus();
        harness.run_steps(2);
        harness.state_mut().print_ui.pretend_running_for_test();
        harness.run_steps(4);
        harness.key_press(Key::Space);
        harness.run_steps(3);
        assert!(
            harness.query_by_label("Side by side").is_none(),
            "the card menu behind the question must stay closed"
        );
        assert!(
            harness.state().status().contains("Cancelling"),
            "Space activates the question's Cancel, not the card behind it"
        );
    }

    /// T-0502 round 5 handoff: focusing an already-open tab must not overwrite
    /// the banner summary.
    #[test]
    fn focusing_an_already_open_tab_keeps_the_banner_summary() {
        let mut app = PdfxiApp::new();
        let path = fixture("../../fixtures/minimal.pdf");
        assert!(matches!(
            app.open_document(&path),
            OpenOutcome::Opened { .. }
        ));
        app.show_error(
            crate::ui::shell::user_error::ErrorKind::OpenFailed,
            "locked.pdf",
        );
        let summary = app.open_error_banner().map(str::to_owned);
        assert!(summary.is_some(), "precondition: a banner is showing");
        assert!(matches!(
            app.open_document(&path),
            OpenOutcome::Focused { .. }
        ));
        assert_eq!(
            app.open_error_banner().map(str::to_owned),
            summary,
            "the Focused existing tab line must not overwrite the banner"
        );
    }

    /// BUG-082 guard: a new question-shaped field must be named in `modal_open`.
    #[test]
    fn every_question_field_is_listed_in_modal_open() {
        fn scan(dir: &Path, fields: &mut Vec<String>) {
            for entry in std::fs::read_dir(dir).expect("read the source directory") {
                let path = entry.expect("a source entry").path();
                if path.is_dir() {
                    scan(&path, fields);
                    continue;
                }
                if path.extension().is_none_or(|extension| extension != "rs") {
                    continue;
                }
                let text = std::fs::read_to_string(&path).expect("read a source file");
                for line in text.lines() {
                    let trimmed = line.trim();
                    let after_visibility = trimmed
                        .strip_prefix("pub(crate) ")
                        .or_else(|| trimmed.strip_prefix("pub(super) "))
                        .or_else(|| trimmed.strip_prefix("pub "))
                        .unwrap_or(trimmed);
                    let Some((name, _)) = after_visibility.split_once(':') else {
                        continue;
                    };
                    let name = name.trim();
                    if !name
                        .chars()
                        .all(|character| character.is_ascii_alphanumeric() || character == '_')
                    {
                        continue;
                    }
                    let question_suffix = ["_prompt", "_confirm", "_conflict"]
                        .iter()
                        .any(|suffix| name.ends_with(suffix));
                    let print_panel = path
                        .file_name()
                        .is_some_and(|file| file == "print_dialog.rs")
                        && name == "panel_open";
                    if question_suffix
                        || matches!(name, "pending_close" | "clear_pending")
                        || print_panel
                    {
                        fields.push(name.to_owned());
                    }
                }
            }
        }

        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut fields = Vec::new();
        scan(&root, &mut fields);
        fields.sort();
        fields.dedup();
        assert!(!fields.is_empty(), "the scanner found no question fields");

        let keyboard =
            std::fs::read_to_string(root.join("shell/keyboard.rs")).expect("read keyboard.rs");
        let start = keyboard.find("fn modal_open").expect("modal_open exists");
        let tail = &keyboard[start..];
        let end = tail
            .find("pub(crate) fn handle_modal_keys")
            .unwrap_or(tail.len());
        let modal_open = &tail[..end];
        for field in fields {
            assert!(
                modal_open.contains(&field),
                "question field `{field}` is not listed in modal_open; add it to \
                 ModalKind and modal_open"
            );
        }
    }
}
