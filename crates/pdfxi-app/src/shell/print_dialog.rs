//! Pre-print panel, progress window, and the background print job.
//!
//! The panel is deliberately not a system dialog: it collects the choices the
//! Windows dialog does not expose on every driver (fit vs actual size and
//! orientation) plus an initial page range and copy count. "Print..." then opens
//! the real `PrintDlgW`, and the chosen job runs on a named worker thread so the
//! window keeps painting. Cancel is checked between pages. macOS and Linux have
//! no such dialog here: the job goes to the default printer (`system_print`).

#[cfg(any(feature = "pdfium", test))]
#[cfg_attr(not(windows), allow(dead_code))]
mod selected_pages;
#[cfg(any(not(windows), test))]
#[cfg_attr(windows, allow(dead_code))]
mod system_print;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};

use pdfxi_render::Orientation;
use pdfxi_render::PageScaleMode;
use pdfxi_security::Permission;

use crate::design::{ButtonKind, Palette};
use crate::print::{self, PrintModel, PrintPageRange};
use crate::ui::shell::widgets::shell_button;
use crate::ui::{AppCommand, ErrorKind, PdfxiApp};

/// The first sentence of the panel: where the pages go.
pub(crate) const PRINT_INTRO: &str = if cfg!(windows) {
    "PDFXI then opens the Windows print dialog for printer, paper and final copies."
} else {
    "PDFXI sends the pages to your default printer."
};

/// The one selected entry of the panel's Pages row (BUG-206).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RangeChoice {
    /// Every page.
    All,
    /// The page showing in the viewer.
    Current,
    /// The page list typed below the row.
    Pages,
}

impl RangeChoice {
    /// The entry that shows `range`.
    fn of(range: &PrintPageRange) -> Self {
        match range {
            PrintPageRange::Current => Self::Current,
            PrintPageRange::Custom(_) => Self::Pages,
            PrintPageRange::All | PrintPageRange::Selection => Self::All,
        }
    }
}

/// One progress or completion message from the print worker.
enum PrintEvent {
    /// `done` of `total` page images have reached the driver.
    #[cfg(feature = "pdfium")]
    #[cfg_attr(not(windows), allow(dead_code))]
    Progress { done: usize, total: usize },
    /// The worker finished; the payload is the status line.
    Done(Result<String, String>),
}

/// A running print job.
struct PrintJob {
    events: Receiver<PrintEvent>,
    cancel: Arc<AtomicBool>,
    done: usize,
    total: usize,
}

/// Window-free-ish state for the print surfaces.
///
/// It owns the editable model and the worker handle; every mutation goes
/// through a command or a method here so the shell stays testable.
#[derive(Default)]
pub(crate) struct PrintUiState {
    panel_open: bool,
    model: PrintModel,
    range_text: String,
    job: Option<PrintJob>,
    message: Option<String>,
    /// Whether `message` is a failure rather than progress or completion.
    message_is_error: bool,
}

impl PrintUiState {
    /// Whether a job is currently running.
    pub(crate) fn is_running(&self) -> bool {
        self.job.is_some()
    }

    /// Whether the idle pre-print panel is showing (BUG-082).
    pub(crate) fn panel_open(&self) -> bool {
        self.panel_open
    }

    /// Put a running job in place for the modal-key tests (BUG-082).
    ///
    /// The worker is never started. The sender is leaked so the channel stays
    /// connected and `poll_print_job` sees an empty queue instead of a
    /// disconnect; the helper exists only in test builds.
    #[cfg(test)]
    pub(crate) fn pretend_running_for_test(&mut self) {
        let (sender, receiver) = mpsc::channel();
        std::mem::forget(sender);
        self.job = Some(PrintJob {
            events: receiver,
            cancel: Arc::new(AtomicBool::new(false)),
            done: 0,
            total: 1,
        });
        self.panel_open = false;
    }

    /// The panel's current failure, for the central app-log error watcher.
    ///
    /// Progress and completion messages are not errors and return `None`.
    pub(crate) fn error(&self) -> Option<&str> {
        if self.message_is_error {
            self.message.as_deref()
        } else {
            None
        }
    }

    /// Show a failure in the panel.
    fn set_error(&mut self, message: String) {
        self.message = Some(message);
        self.message_is_error = true;
    }

    /// Open the panel with a fresh message area.
    pub(crate) fn open(&mut self) {
        self.panel_open = true;
        self.message = None;
        self.message_is_error = false;
    }

    /// Hide the panel without starting a job.
    pub(crate) fn close(&mut self) {
        self.panel_open = false;
    }

    /// Put the page range in the custom field for a keyboard test.
    #[cfg(all(test, feature = "pdfium"))]
    pub(crate) fn prepare_custom_range_for_test(&mut self, text: &str) {
        self.model.range = PrintPageRange::Custom(text.to_owned());
        self.range_text = text.to_owned();
    }

    /// Set the copy count for a keyboard test.
    #[cfg(all(test, feature = "pdfium"))]
    pub(crate) fn set_copies_for_test(&mut self, copies: u32) {
        self.model.copies = copies;
    }

    /// The page-range text for a keyboard test.
    #[cfg(all(test, feature = "pdfium"))]
    pub(crate) fn range_text_for_test(&self) -> &str {
        &self.range_text
    }
}

impl PdfxiApp {
    /// Whether the active document's permissions deny printing.
    ///
    /// Unencrypted and owner-password documents are allowed. A user-password
    /// session is bound by its `/P` mask.
    #[must_use]
    pub fn print_denied(&self) -> bool {
        let Some(id) = self.state.active_tab_id() else {
            return false;
        };
        let Some(session) = self.sessions.get(&id) else {
            return false;
        };
        match session.decryption_report() {
            Some(report) => !report.permissions.allows(Permission::PRINT),
            None => false,
        }
    }

    /// Open the pre-print panel, refusing when there is nothing to print or the
    /// permissions deny printing.
    pub(crate) fn open_print_panel(&mut self) {
        if self.state.active_tab().is_none() {
            self.status = "Open a document before printing".to_owned();
            return;
        }
        if self.print_denied() {
            let message = "This document's permissions do not allow printing.";
            self.show_error(ErrorKind::PrintFailed, message);
            return;
        }
        // BUG-100 round 4: re-read the form at guard time so a stale cache
        // cannot hide a password field; an unreadable form is refused.
        if let Some(message) = self.raster_password_refusal() {
            self.print_ui.set_error(message.to_owned());
            self.fail(message.to_owned());
            return;
        }
        if self.print_ui.is_running() {
            self.status = "A print job is already running".to_owned();
            return;
        }
        self.print_ui.open();
    }

    /// Cancel the running job between pages.
    pub(crate) fn cancel_print_job(&mut self) {
        if let Some(job) = &self.print_ui.job {
            job.cancel.store(true, Ordering::Relaxed);
            self.status = "Cancelling the print job...".to_owned();
        }
        self.print_ui.close();
    }

    /// Close the idle pre-print panel and drop document-scoped choices.
    ///
    /// A running job is left alone: it captured the old document's bytes when
    /// it started and keeps its progress window. Only the panel that would
    /// start a new job closes. The custom page range named pages of the old
    /// file, so it returns to All; copies, scale and orientation are user
    /// preferences and stay.
    pub(crate) fn reset_print_panel_for_document_change(&mut self) {
        self.print_ui.panel_open = false;
        self.print_ui.message = None;
        self.print_ui.message_is_error = false;
        self.print_ui.model.range = PrintPageRange::All;
        self.print_ui.range_text.clear();
    }

    /// Draw the pre-print panel and the progress window, and poll the worker.
    pub(crate) fn print_ui_ui(&mut self, ctx: &egui::Context) {
        self.poll_print_job(ctx);
        self.print_progress_ui(ctx);
        self.print_panel_ui(ctx);
    }

    /// Poll the worker without blocking; keep repainting while it runs.
    fn poll_print_job(&mut self, ctx: &egui::Context) {
        let mut finished = None;
        if let Some(job) = &mut self.print_ui.job {
            // Without pdfium the only event that does not break is absent, so
            // the drain loop degenerates to a single receive; that is expected.
            #[cfg_attr(not(feature = "pdfium"), allow(clippy::never_loop))]
            loop {
                match job.events.try_recv() {
                    #[cfg(feature = "pdfium")]
                    Ok(PrintEvent::Progress { done, total }) => {
                        job.done = done;
                        job.total = total;
                    }
                    Ok(PrintEvent::Done(result)) => {
                        finished = Some(result);
                        break;
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        finished = Some(Err("The print worker stopped unexpectedly".to_owned()));
                        break;
                    }
                }
            }
        }
        if let Some(result) = finished {
            self.print_ui.job = None;
            match result {
                Ok(message) => {
                    self.status = message.clone();
                    self.print_ui.message = Some(message.clone());
                    self.print_ui.message_is_error = false;
                    self.notify_real_event("Print finished", &message);
                }
                Err(message) => {
                    self.fail(message.clone());
                    self.print_ui.set_error(message);
                }
            }
        }
        if self.print_ui.job.is_some() {
            ctx.request_repaint();
        }
    }

    /// The modal-looking pre-print panel.
    fn print_panel_ui(&mut self, ctx: &egui::Context) {
        if !self.print_ui.panel_open || self.print_ui.job.is_some() {
            return;
        }
        let mut start = false;
        let mut cancel = false;
        let palette = Palette::for_mode(self.theme);
        let mut focus_ids: Vec<egui::Id> = Vec::new();
        let focus_requested =
            self.take_modal_focus_request(ctx, super::super::keyboard::ModalKind::PrintPanel);
        let mut focus_done = false;
        let page = super::widgets::page_card_area(ctx);
        let body_height = super::widgets::card_body_height(page, 40.0);
        egui::Window::new("Print")
            .collapsible(false)
            .resizable(false)
            // BUG-071: a question paints above the dimming scrim and centres
            // in the page.
            .order(egui::Order::Foreground)
            .pivot(egui::Align2::CENTER_CENTER)
            .fixed_pos(super::widgets::page_area(ctx).center())
            .default_width(super::widgets::card_window_width(page))
            .max_width(super::widgets::card_window_width(page))
            .max_height(page.height())
            .constrain_to(page)
            .show(ctx, |ui| {
                // BUG-082: the panel is a question too. Tab and the arrows stay
                // inside it, and its own range field takes focus on open.
                ctx.memory_mut(|memory| memory.set_modal_layer(ui.layer_id()));
                ui.set_max_width(ui.available_width());
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                super::widgets::card_scroll("print-body", body_height).show(ui, |ui| {
                    ui.label(PRINT_INTRO);
                    ui.separator();
                    let pages_label = ui.label("Pages");
                    // BUG-206: one value, so choosing a range always leaves the
                    // previous one. The typed page list lives in `range_text` and
                    // survives a visit to All or Current.
                    let mut choice = RangeChoice::of(&self.print_ui.model.range);
                    ui.horizontal_wrapped(|ui| {
                        let all_radio = ui.radio_value(&mut choice, RangeChoice::All, "All");
                        focus_ids.push(all_radio.id);
                        let current_radio =
                            ui.radio_value(&mut choice, RangeChoice::Current, "Current");
                        focus_ids.push(current_radio.id);
                        let pages_radio = ui.radio_value(&mut choice, RangeChoice::Pages, "Pages");
                        focus_ids.push(pages_radio.id);
                        if focus_requested && choice != RangeChoice::Pages && !focus_done {
                            all_radio.request_focus();
                            focus_done = true;
                        }
                    });
                    if choice == RangeChoice::Pages {
                        let range = ui.add(
                            crate::ui::shell::widgets::text_box(&mut self.print_ui.range_text)
                                .hint_text("e.g. 1-3,5")
                                .desired_width(160.0),
                        );
                        let range = range.labelled_by(pages_label.id);
                        focus_ids.push(range.id);
                        if focus_requested && !focus_done {
                            range.request_focus();
                            focus_done = true;
                        }
                    }
                    self.print_ui.model.range = match choice {
                        RangeChoice::All => PrintPageRange::All,
                        RangeChoice::Current => PrintPageRange::Current,
                        RangeChoice::Pages => {
                            PrintPageRange::Custom(self.print_ui.range_text.clone())
                        }
                    };
                    let copies = ui.add(
                        egui::DragValue::new(&mut self.print_ui.model.copies)
                            .range(1..=999)
                            .prefix("Copies: "),
                    );
                    focus_ids.push(copies.id);
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Scale");
                        let fit = ui.radio_value(
                            &mut self.print_ui.model.scale,
                            PageScaleMode::Fit,
                            "Fit to paper",
                        );
                        focus_ids.push(fit.id);
                        let actual = ui.radio_value(
                            &mut self.print_ui.model.scale,
                            PageScaleMode::Actual,
                            "Actual size",
                        );
                        focus_ids.push(actual.id);
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Orientation");
                        let portrait = ui.radio_value(
                            &mut self.print_ui.model.orientation,
                            Orientation::Portrait,
                            "Portrait",
                        );
                        focus_ids.push(portrait.id);
                        let landscape = ui.radio_value(
                            &mut self.print_ui.model.orientation,
                            Orientation::Landscape,
                            "Landscape",
                        );
                        focus_ids.push(landscape.id);
                    });
                    if let Some(message) = &self.print_ui.message {
                        ui.colored_label(ui.visuals().error_fg_color, message);
                    }
                });
                // The action row is pinned below the scrolling body, so Print
                // and Cancel are visible at 800x400 without scrolling.
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    let print = shell_button(ui, palette, "Print...", ButtonKind::Main);
                    focus_ids.push(print.id);
                    if print.clicked() {
                        start = true;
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
            super::super::keyboard::ModalKind::PrintPanel,
            focus_ids,
        );
        if start {
            self.dispatch(AppCommand::ConfirmPrint, Some(ctx));
        }
        if cancel {
            self.dispatch(AppCommand::CancelPrint, Some(ctx));
        }
    }

    /// Progress window for a running job.
    fn print_progress_ui(&mut self, ctx: &egui::Context) {
        let Some(job) = &self.print_ui.job else {
            return;
        };
        let done = job.done;
        let total = job.total.max(1);
        let fraction = done as f32 / total as f32;
        let mut cancel_id = None;
        let page = super::widgets::page_card_area(ctx);
        egui::Window::new("Printing")
            .collapsible(false)
            .resizable(false)
            .order(egui::Order::Foreground)
            .pivot(egui::Align2::CENTER_CENTER)
            .fixed_pos(super::widgets::page_area(ctx).center())
            .max_width(super::widgets::card_window_width(page))
            .max_height(page.height())
            .constrain_to(page)
            .show(ctx, |ui| {
                // BUG-082: keep Tab and the arrows inside this question so a
                // focused field behind the window cannot take them.
                ctx.memory_mut(|memory| memory.set_modal_layer(ui.layer_id()));
                ui.set_max_width(ui.available_width());
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                ui.label(format!("Sending page {} of {total}", done + 1));
                ui.add(egui::ProgressBar::new(fraction).show_percentage());
                let palette = Palette::for_mode(self.theme);
                let cancel = shell_button(ui, palette, "Cancel", ButtonKind::Normal);
                cancel_id = Some(cancel.id);
                if self
                    .take_modal_focus_request(ctx, super::super::keyboard::ModalKind::PrintProgress)
                {
                    cancel.request_focus();
                }
                if cancel.clicked() {
                    self.dispatch(AppCommand::CancelPrint, Some(ctx));
                }
            });
        if let Some(id) = cancel_id {
            self.register_question_focus_ids(
                ctx,
                super::super::keyboard::ModalKind::PrintProgress,
                [id],
            );
        }
    }

    /// Build the model, validate it against the document, then start the worker.
    pub(crate) fn start_print_job(&mut self) {
        let Some(id) = self.state.active_tab_id() else {
            self.print_ui.set_error("No document is open".to_owned());
            return;
        };
        let page_count = self.state.active_tab().map_or(0, |tab| tab.page_count());
        let current_page = self.state.active_tab().map_or(0, |tab| tab.current_page());
        if page_count == 0 {
            self.print_ui
                .set_error("The document has no pages to print".to_owned());
            return;
        }
        // BUG-100 round 4: the render path re-reads the form so a stale cache
        // cannot hide a password field; an unreadable form is refused.
        if let Some(message) = self.raster_password_refusal() {
            self.print_ui.set_error(message.to_owned());
            return;
        }
        let context = print::PrintContext::new(page_count, current_page, &[]);
        let pages = match self.print_ui.model.build_plan(&context) {
            Ok(plan) => selected_pages::once_each(plan.pages),
            Err(error) => {
                self.print_ui.set_error(error.to_string());
                return;
            }
        };
        let copies = self.print_ui.model.copies as usize;
        let total = pages.len().saturating_mul(copies);
        let last = match native_job_size(pages.len()) {
            Ok(last) => last,
            Err(message) => {
                self.print_ui.set_error(message.to_owned());
                return;
            }
        };
        let Some(session) = self.sessions.get(&id) else {
            self.print_ui
                .set_error("The document has no open session".to_owned());
            return;
        };
        let bytes = session.bytes().to_vec();
        let model = self.print_ui.model.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = Arc::clone(&cancel);
        let (events, receiver) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("pdfxi-print".to_owned())
            .spawn(move || {
                run_print_worker(
                    bytes,
                    pages,
                    last,
                    current_page,
                    model,
                    worker_cancel,
                    events,
                )
            });
        match spawned {
            Ok(_) => {
                self.print_ui.job = Some(PrintJob {
                    events: receiver,
                    cancel,
                    done: 0,
                    total,
                });
                self.print_ui.panel_open = false;
                self.status = "Printing...".to_owned();
            }
            Err(error) => {
                self.print_ui
                    .set_error(format!("Could not start the print worker: {error}"));
            }
        }
    }
}

fn native_job_size(total: usize) -> Result<u16, &'static str> {
    u16::try_from(total).map_err(|_| "Select at most 65,535 pages per print job.")
}

/// Render and print on the worker thread.
fn run_print_worker(
    bytes: Vec<u8>,
    pages: Vec<usize>,
    last: u16,
    current_page: usize,
    model: PrintModel,
    cancel: Arc<AtomicBool>,
    events: mpsc::Sender<PrintEvent>,
) {
    #[cfg(not(windows))]
    {
        let _ = (last, current_page);
        let result = if cancel.load(Ordering::SeqCst) {
            Err("Printing was cancelled".to_owned())
        } else {
            system_print::print(&bytes, &pages, &model)
        };
        let _ = events.send(PrintEvent::Done(result));
    }
    #[cfg(all(windows, feature = "pdfium"))]
    {
        let renderer = match pdfxi_render::PdfiumRenderer::from_bytes(bytes) {
            Ok(renderer) => renderer,
            Err(error) => {
                let _ = events.send(PrintEvent::Done(Err(format!(
                    "Could not render the document for printing: {error}"
                ))));
                return;
            }
        };
        let selection = selected_pages::SelectedPages {
            source: &renderer,
            pages: &pages,
        };
        let result = print::print_with_dialog(
            &selection,
            pages.len(),
            selection.current(current_page),
            1,
            last,
            model.copies.min(u32::from(u16::MAX)) as u16,
            model.scale,
            model.orientation,
            &cancel,
            &mut |done, total| {
                let _ = events.send(PrintEvent::Progress { done, total });
            },
        );
        let message = match result {
            Ok(outcome) => Ok(format!("Printed {} page(s)", outcome.pages_printed)),
            Err(error) => Err(error.to_string()),
        };
        let _ = events.send(PrintEvent::Done(message));
    }
    #[cfg(all(windows, not(feature = "pdfium")))]
    {
        let _ = (bytes, pages, last, current_page, model, cancel);
        let _ = events.send(PrintEvent::Done(Err(
            "Printing requires the pdfium feature".to_owned(),
        )));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::OpenOutcome;
    use egui::accesskit::Role;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    fn fixture(relative: &str) -> std::path::PathBuf {
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(relative)
    }

    #[test]
    fn native_job_size_rejects_overflow_before_printing() {
        assert_eq!(super::native_job_size(65535), Ok(u16::MAX));
        let message = super::native_job_size(65536).expect_err("must not wrap");
        use crate::settings::ThemePreference;
        use crate::ui::shell::shots::{draw_with_scale, write_bmp};
        let Some(folder) = std::env::var_os("PDFXI_PRINT_SHOTS").map(std::path::PathBuf::from)
        else {
            return;
        };
        std::fs::create_dir_all(&folder).expect("pictures");
        for (theme, label) in [
            (ThemePreference::Light, "light"),
            (ThemePreference::Dark, "dark"),
        ] {
            for width in [1200, 640] {
                for state in ["range", "limit"] {
                    let mut app = PdfxiApp::new();
                    app.set_theme_for_picture(theme);
                    app.open_document(&fixture("../../fixtures/minimal.pdf"));
                    app.open_print_panel();
                    if state == "range" {
                        app.print_ui.model.range = PrintPageRange::Custom("1-3,5".into());
                        app.print_ui.range_text = "1-3,5".into();
                    } else {
                        app.print_ui.set_error(message.to_owned());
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

    /// BUG-206: every range can be left for every other one, by pointer and by
    /// keyboard, and the job that would be sent follows the choice.
    #[test]
    fn every_print_range_can_be_left_for_every_other() {
        const NAMES: [&str; 3] = ["All", "Current", "Pages"];
        for keyboard in [false, true] {
            for from in NAMES {
                for to in NAMES.into_iter().filter(|name| *name != from) {
                    let mut app = PdfxiApp::new();
                    app.open_document(&fixture("../../fixtures/multipage-10.pdf"));
                    app.state
                        .active_tab_mut()
                        .expect("open tab")
                        .set_current_page(6);
                    app.open_print_panel();
                    app.print_ui.range_text = "2,4".to_owned();
                    let mut harness = Harness::builder()
                        .with_size(egui::vec2(1000.0, 700.0))
                        .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), app);
                    harness.run_steps(4);
                    for name in [from, to] {
                        let radio = harness.get_by_role_and_label(Role::RadioButton, name);
                        if keyboard {
                            radio.focus();
                            harness.run_steps(2);
                            harness.key_press(egui::Key::Space);
                        } else {
                            radio.click();
                        }
                        harness.run_steps(3);
                    }
                    let app = harness.state();
                    let context = print::PrintContext::new(10, 6, &[]);
                    let pages = app
                        .print_ui
                        .model
                        .build_plan(&context)
                        .expect("a valid range")
                        .pages;
                    let expected = match to {
                        "All" => (0..10).collect(),
                        "Current" => vec![6],
                        _ => vec![1, 3],
                    };
                    assert_eq!(pages, expected, "{from} to {to}, keyboard {keyboard}");
                    assert_eq!(app.print_ui.range_text, "2,4", "the typed list is kept");
                }
            }
        }
    }

    /// BUG-059 review: a custom page range and the panel belong to the file
    /// that was showing. Switching documents closes the idle panel and returns
    /// the range to All instead of printing pages of the new file by the old
    /// document's numbers.
    #[test]
    fn a_document_change_closes_the_print_panel_and_resets_the_page_range() {
        let mut app = PdfxiApp::new();
        assert!(matches!(
            app.open_document(&fixture("../../fixtures/minimal.pdf")),
            OpenOutcome::Opened { .. }
        ));
        app.open_print_panel();
        assert!(app.print_ui.panel_open, "the panel opens");
        app.print_ui.message = Some("old document message".to_owned());
        app.print_ui.model.range = PrintPageRange::Custom("3-5".to_owned());
        app.print_ui.range_text = "3-5".to_owned();

        assert!(matches!(
            app.open_document(&fixture("../../fixtures/text.pdf")),
            OpenOutcome::Opened { .. }
        ));

        assert!(!app.print_ui.panel_open, "the print panel closes");
        assert!(app.print_ui.message.is_none(), "the old message is dropped");
        assert_eq!(
            app.print_ui.model.range,
            PrintPageRange::All,
            "the old page range is dropped"
        );
        assert!(app.print_ui.range_text.is_empty());
    }

    /// BUG-082 review: the print panel has text fields, so its question must
    /// not strip text, paste or Backspace. The full frame is used; calling
    /// `print_ui_ui` directly would miss `handle_modal_keys`.
    #[test]
    fn print_panel_keeps_its_text_entry_while_it_owns_the_keyboard() {
        let mut app = PdfxiApp::new();
        app.print_ui.open();
        app.print_ui.model.range = PrintPageRange::Custom(String::new());
        app.print_ui.range_text.clear();
        app.print_ui.model.copies = 1;

        let mut harness = Harness::builder()
            .with_size(egui::vec2(1000.0, 700.0))
            .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), app);
        harness.run_steps(4);

        let range = harness.get_by_role_and_label(Role::TextInput, "Pages");
        range.focus();
        harness.run_steps(2);
        harness
            .get_by_role_and_label(Role::TextInput, "Pages")
            .type_text("1-3");
        harness.run_steps(2);
        assert_eq!(harness.state().print_ui.range_text, "1-3");

        harness.event(egui::Event::Paste("5".to_owned()));
        harness.run_steps(2);
        assert_eq!(
            harness.state().print_ui.range_text,
            "1-35",
            "Paste must reach the range field"
        );

        harness.key_press(egui::Key::Backspace);
        harness.run_steps(2);
        assert_eq!(
            harness.state().print_ui.range_text,
            "1-3",
            "Backspace must reach the range field"
        );

        let copies = harness.get_by_role(Role::SpinButton);
        copies.focus();
        harness.run_steps(2);
        harness.key_press(egui::Key::Backspace);
        harness.run_steps(2);
        harness.get_by_role(Role::SpinButton).type_text("3");
        harness.run_steps(2);
        assert_eq!(
            harness.state().print_ui.model.copies,
            3,
            "the copies value stays editable"
        );
    }
}
