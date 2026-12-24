//! Help > App log: read and manage the structured application log.
//!
//! The window shows the newest record first, filters by level, searches the
//! message text, copies the selected rows (or every visible row), opens the log
//! folder and clears the files after an explicit confirmation. Every control
//! builds an [`AppCommand`] and goes through [`PdfxiApp::dispatch`], so the
//! no-dead-controls gate covers the window like every other surface.
//!
//! The window never re-implements log parsing: it reads through
//! [`AppLogReader`] and only draws what the reader returned.

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use crate::app_log::{
    AppLogReader, AppLogRecord, ClearOutcome, DEFAULT_READ_LIMIT, Level, ReadOptions,
};
use crate::design::typography::TypeRole;
use crate::ui::{AppCommand, PdfxiApp};

/// How long the window waits before re-reading after a queued Clear.
const CLEAR_RETRY: Duration = Duration::from_millis(40);

/// Upper bound on the Clear reload retries, so a writer that never finishes
/// cannot leave the window in a perpetual refresh loop.
const CLEAR_DEADLINE: Duration = Duration::from_millis(2000);

/// A Clear that could not be queued because the writer channel is full.
const CLEAR_BUSY_NOTICE: &str =
    "The app log could not be cleared because the writer is busy. Try again in a moment.";

/// Clear when no writer exists at all: there is no file to remove.
const CLEAR_DISABLED_NOTICE: &str =
    "The app log is not being written, so there is nothing to clear.";

/// Clear when the writer channel is disconnected (the worker stopped).
const CLEAR_STOPPED_NOTICE: &str = "The app log could not be cleared because its writer stopped. Close and reopen PDFXI, then try again.";

/// A synchronous writer could not remove the files because another program is
/// holding them.
const CLEAR_SYNC_FAILED_NOTICE: &str = "The app log could not be cleared because another program is holding the log files. Close it and try again.";

/// A queued Clear whose worker reported a failed removal.
const CLEAR_WORKER_FAILED_NOTICE: &str = "The app log could not be cleared. Close any program that is reading the log files, then try again.";

/// A queued Clear that did not remove the rows before the bound.
const CLEAR_TIMEOUT_NOTICE: &str =
    "The app log could not be cleared because it is still being written. Refresh and try again.";

/// One in-flight asynchronous Clear.
pub(crate) struct ClearProgress {
    /// [`crate::app_log::AppLog::clear_failures`] before the request.
    baseline_failures: u64,
    /// Give up and tell the user when this instant passes with rows still set.
    deadline: Instant,
    /// Earliest instant for the next reload attempt.
    next_attempt: Instant,
    /// The boundary between the rows this Clear must remove and rows written
    /// afterwards.
    cleared_at: ClearedAt,
}

/// Marker for the rows a Clear request is meant to remove.
///
/// Captured from the rows loaded when the user confirms. A record outside this
/// set was written after the request (or was already outside the read), so a
/// re-read that holds only such records proves the files were cleared even
/// though the new log is not empty. Comparing record identities instead of
/// wall-clock milliseconds keeps records written in the same millisecond
/// precise.
#[derive(Default)]
struct ClearedAt {
    before: BTreeSet<RecordKey>,
}

/// Identity of one record, matching the reader's de-duplication key.
type RecordKey = (String, u32, String, crate::app_log::Area, u64, String);

impl ClearedAt {
    /// Capture the rows currently on screen as the ones Clear must remove.
    fn capture(records: &[AppLogRecord]) -> Self {
        Self {
            before: records.iter().map(record_key).collect(),
        }
    }

    /// Whether `record` was already loaded before the Clear was requested.
    fn was_loaded_before(&self, record: &AppLogRecord) -> bool {
        self.before.contains(&record_key(record))
    }

    /// Whether every row arrived after the Clear request.
    ///
    /// An empty list is trivially only new rows, which is how a fully emptied
    /// log confirms the clear.
    fn only_new_rows(&self, records: &[AppLogRecord]) -> bool {
        records.iter().all(|record| !self.was_loaded_before(record))
    }
}

/// The stable identity used to compare a record across a re-read.
fn record_key(record: &AppLogRecord) -> RecordKey {
    (
        record.time.clone(),
        record.pid,
        record.session.clone(),
        record.area,
        record.seq,
        record.message.clone(),
    )
}

/// State of the App log window.
#[derive(Default)]
pub(crate) struct AppLogUiState {
    /// Whether the window is visible.
    pub(crate) open: bool,
    /// Exact level filter, or every level when `None`.
    pub(crate) level: Option<Level>,
    /// Case-insensitive message search.
    pub(crate) search: String,
    /// Rows loaded from disk, newest first.
    pub(crate) loaded: Vec<AppLogRecord>,
    /// Rows from the last read, newest first.
    pub(crate) rows: Vec<AppLogRecord>,
    /// Row indexes selected for Copy.
    pub(crate) selected: BTreeSet<usize>,
    /// Whether the Clear confirmation is showing.
    pub(crate) clear_pending: bool,
    /// A load/clear message shown above the list.
    pub(crate) notice: Option<String>,
    /// Corrupt lines the last read skipped.
    pub(crate) skipped: usize,
    /// Whether the last read stopped at the row cap.
    pub(crate) truncated: bool,
    /// Number of matching in-memory rows hidden by the display row cap.
    pub(crate) hidden_matches: usize,
    /// A queued Clear that still needs its reload retries.
    pub(crate) clear: Option<ClearProgress>,
}

impl PdfxiApp {
    /// Open the App log window and load the newest rows.
    ///
    /// A Clear that was still in flight when the window closed is picked up
    /// here. If its worker failed while the window was closed, the failure is
    /// reported now instead of being lost; otherwise the retry continues.
    pub(crate) fn open_app_log(&mut self) {
        let abandoned = self.app_log_ui.clear.take();
        self.app_log_ui.open = true;
        self.app_log_ui.clear_pending = false;
        self.refresh_app_log();
        let shown = match abandoned {
            Some(progress) if self.app_log.clear_failures() > progress.baseline_failures => {
                self.app_log_ui.notice = Some(CLEAR_WORKER_FAILED_NOTICE.to_owned());
                self.record_failure(crate::app_log::FailureEvent::AppFailed);
                Err("The app log could not be cleared".to_owned())
            }
            Some(progress) if progress.cleared_at.only_new_rows(&self.app_log_ui.loaded) => {
                self.app_log_ui.notice = None;
                Ok("App log cleared".to_owned())
            }
            Some(progress) => {
                self.app_log_ui.clear = Some(progress);
                Ok("App log clear requested".to_owned())
            }
            None => Ok("App log".to_owned()),
        };
        self.report(shown);
    }

    /// Close the App log window.
    ///
    /// An in-flight Clear is kept so a worker failure that happens after the
    /// window closes is reported on the next open.
    pub(crate) fn close_app_log(&mut self) {
        self.app_log_ui.open = false;
        self.app_log_ui.clear_pending = false;
        self.status = "App log closed".to_owned();
    }

    /// Re-read the log once with the current level and search applied in
    /// memory.
    ///
    /// This is the only disk read; the search box calls [`Self::filter_app_log`]
    /// instead, so typing never touches the disk or the writer.
    pub(crate) fn refresh_app_log(&mut self) {
        // Ask the writer to flush without waiting; a stalled writer must not
        // delay open or Refresh.
        self.app_log.request_flush();
        let read = AppLogReader::new(self.app_log_directory())
            .read(&ReadOptions::with_limit(crate::app_log::MAX_READ_LIMIT));
        self.app_log_ui.loaded = read.records;
        self.app_log_ui.skipped = read.skipped_lines;
        self.app_log_ui.truncated = read.truncated;
        self.filter_app_log();
    }

    /// Filter the already loaded rows by level and search text.
    fn filter_app_log(&mut self) {
        let search = self.app_log_ui.search.trim().to_lowercase();
        let mut matches: Vec<AppLogRecord> = self
            .app_log_ui
            .loaded
            .iter()
            .filter(|record| {
                self.app_log_ui
                    .level
                    .is_none_or(|level| record.level == level)
                    && (search.is_empty() || record.message.to_lowercase().contains(&search))
            })
            .cloned()
            .collect();
        let total = matches.len();
        matches.truncate(DEFAULT_READ_LIMIT);
        self.app_log_ui.hidden_matches = total.saturating_sub(matches.len());
        self.app_log_ui.rows = matches;
        self.app_log_ui.selected.clear();
        self.app_log_ui.notice = None;
    }

    /// Select or deselect one visible row.
    pub(crate) fn app_log_select_row(&mut self, row: usize) {
        if row >= self.app_log_ui.rows.len() {
            return;
        }
        if !self.app_log_ui.selected.remove(&row) {
            self.app_log_ui.selected.insert(row);
        }
    }

    /// Copy the selected rows, or every visible row when nothing is selected.
    pub(crate) fn app_log_copy(&mut self, ctx: Option<&egui::Context>) {
        let indexes: Vec<usize> = if self.app_log_ui.selected.is_empty() {
            (0..self.app_log_ui.rows.len()).collect()
        } else {
            self.app_log_ui.selected.iter().copied().collect()
        };
        let mut text = String::new();
        for index in &indexes {
            if let Some(record) = self.app_log_ui.rows.get(*index) {
                text.push_str(&record.display_line());
                text.push('\n');
            }
        }
        if let Some(ctx) = ctx {
            ctx.copy_text(text);
        }
        self.status = format!("Copied {} log line(s)", indexes.len());
    }

    /// Open the log folder in the platform file manager.
    ///
    /// A headless dispatch (no GUI context) only reports the proof action; it
    /// never starts the file manager from a test process. With a real context
    /// the status reports whether the launcher actually started.
    pub(crate) fn app_log_open_folder(&mut self, ctx: Option<&egui::Context>) {
        let directory = self.app_log_directory();
        if ctx.is_none() {
            self.status = "Opened the app log folder".to_owned();
            return;
        }
        if std::fs::create_dir_all(&directory).is_err() {
            self.fail("Could not open the app log folder".to_owned());
            self.note_failure(crate::app_log::FailureEvent::AppFailed);
            return;
        }
        if self.reveal_path(&directory) {
            self.status = "Opened the app log folder".to_owned();
        } else {
            self.fail("Could not open the app log folder".to_owned());
            self.note_failure(crate::app_log::FailureEvent::AppFailed);
        }
    }

    /// Ask for confirmation before deleting the log files.
    pub(crate) fn app_log_clear_request(&mut self) {
        self.app_log_ui.clear_pending = true;
    }

    /// Dismiss the Clear confirmation without deleting anything.
    pub(crate) fn app_log_clear_cancel(&mut self) {
        self.app_log_ui.clear_pending = false;
        self.status = "The app log was kept".to_owned();
    }

    /// Delete both log files without waiting, then reload on later frames.
    ///
    /// A queued Clear has no acknowledgement, so the status says "App log
    /// clear requested" until a re-read confirms that only rows written after
    /// the request remain. A second confirmation while one is pending is
    /// ignored, so it cannot replace the first clear's boundary. A busy writer,
    /// a stopped writer, a synchronous removal failure and a missing writer
    /// each report their own plain sentence. A failed clear re-reads, so the
    /// rows that remain are visible again.
    pub(crate) fn app_log_clear_confirm(&mut self) {
        self.app_log_ui.clear_pending = false;
        // A second confirmation must not replace the in-flight boundary with
        // one captured from the already-emptied rows.
        if self.app_log_ui.clear.is_some() {
            self.status = "App log clear requested".to_owned();
            return;
        }
        // Read the counter before queueing: the worker may fail the clear
        // before this call returns.
        let baseline_failures = self.app_log.clear_failures();
        // Capture the rows this Clear must remove before the request, so a
        // later record can never be mistaken for a leftover.
        let cleared_at = ClearedAt::capture(&self.app_log_ui.loaded);
        match self.app_log.request_clear() {
            ClearOutcome::Queued => {
                // The rows may be removed optimistically, but the status must
                // not claim success until a re-read proves the files cleared.
                self.app_log_ui.loaded.clear();
                self.app_log_ui.rows.clear();
                self.app_log_ui.selected.clear();
                self.app_log_ui.hidden_matches = 0;
                self.app_log_ui.notice = None;
                let now = Instant::now();
                self.app_log_ui.clear = Some(ClearProgress {
                    baseline_failures,
                    deadline: now + CLEAR_DEADLINE,
                    next_attempt: now + CLEAR_RETRY,
                    cleared_at,
                });
                self.status = "App log clear requested".to_owned();
            }
            ClearOutcome::Cleared => {
                // A synchronous writer has already removed the files.
                self.app_log_ui.loaded.clear();
                self.app_log_ui.rows.clear();
                self.app_log_ui.selected.clear();
                self.app_log_ui.hidden_matches = 0;
                self.app_log_ui.notice = None;
                self.status = "App log cleared".to_owned();
            }
            ClearOutcome::Busy => self.app_log_clear_failed(CLEAR_BUSY_NOTICE),
            ClearOutcome::Failed => self.app_log_clear_failed(CLEAR_STOPPED_NOTICE),
            ClearOutcome::SyncFailed => self.app_log_clear_failed(CLEAR_SYNC_FAILED_NOTICE),
            ClearOutcome::Disabled => {
                // No writer exists, so this is not a failure and nothing is
                // logged; the status and notice say exactly that.
                self.app_log_ui.clear = None;
                self.refresh_app_log();
                self.app_log_ui.notice = Some(CLEAR_DISABLED_NOTICE.to_owned());
                self.status = "Nothing to clear".to_owned();
            }
        }
    }

    /// Report a failed Clear, re-read the rows that remain, and stop retries.
    fn app_log_clear_failed(&mut self, notice: &str) {
        self.app_log_ui.clear = None;
        // A worker-side failure can leave rows (or new rows) on disk. Read
        // them before showing the failure so the list is not left empty.
        self.refresh_app_log();
        self.app_log_ui.notice = Some(notice.to_owned());
        self.fail("The app log could not be cleared".to_owned());
        self.record_failure(crate::app_log::FailureEvent::AppFailed);
    }

    /// Advance one in-flight Clear: detect a worker failure, retry the reload,
    /// and stop when the rows are empty or the deadline passes.
    ///
    /// Called once per frame while a clear is pending. Taking `now` makes the
    /// bounded retry deterministic in tests without sleeping.
    pub(crate) fn app_log_poll_clear(&mut self, now: Instant) {
        let Some(progress) = self.app_log_ui.clear.take() else {
            return;
        };
        if self.app_log.clear_failures() > progress.baseline_failures {
            self.app_log_clear_failed(CLEAR_WORKER_FAILED_NOTICE);
            return;
        }
        if now < progress.next_attempt {
            self.app_log_ui.clear = Some(progress);
            return;
        }
        self.refresh_app_log();
        if progress.cleared_at.only_new_rows(&self.app_log_ui.loaded) {
            // The files were cleared. A record written during the retry is a
            // new line, not evidence that the clear is still in progress.
            self.app_log_ui.notice = None;
            self.status = "App log cleared".to_owned();
            return;
        }
        if now >= progress.deadline {
            self.app_log_clear_failed(CLEAR_TIMEOUT_NOTICE);
            return;
        }
        self.app_log_ui.clear = Some(ClearProgress {
            baseline_failures: progress.baseline_failures,
            deadline: progress.deadline,
            next_attempt: now + CLEAR_RETRY,
            cleared_at: progress.cleared_at,
        });
    }

    /// Replace the exact level filter.
    pub(crate) fn app_log_set_level(&mut self, level: Option<Level>) {
        self.app_log_ui.level = level;
        self.filter_app_log();
    }

    /// Replace the case-insensitive message search.
    pub(crate) fn app_log_set_search(&mut self, search: &str) {
        self.app_log_ui.search = search.to_owned();
        self.filter_app_log();
    }

    /// Whether the App log window is open (harness accessor).
    #[must_use]
    pub fn app_log_open(&self) -> bool {
        self.app_log_ui.open
    }

    /// Number of visible log rows (harness accessor).
    #[must_use]
    pub fn app_log_row_count(&self) -> usize {
        self.app_log_ui.rows.len()
    }

    /// Matching in-memory rows hidden by the display cap (harness accessor).
    #[must_use]
    pub fn app_log_hidden_matches(&self) -> usize {
        self.app_log_ui.hidden_matches
    }

    /// Number of selected rows (harness accessor).
    #[must_use]
    pub fn app_log_selected_count(&self) -> usize {
        self.app_log_ui.selected.len()
    }

    /// Whether the Clear confirmation is showing (harness accessor).
    #[must_use]
    pub fn app_log_clear_pending(&self) -> bool {
        self.app_log_ui.clear_pending
    }

    /// The current search text (harness accessor).
    #[must_use]
    pub fn app_log_search(&self) -> &str {
        &self.app_log_ui.search
    }

    /// The current exact level filter (harness accessor).
    #[must_use]
    pub fn app_log_level(&self) -> Option<Level> {
        self.app_log_ui.level
    }

    /// Draw the App log window while it is open.
    pub(crate) fn app_log_window_ui(&mut self, ctx: &egui::Context) {
        if !self.app_log_ui.open {
            return;
        }
        if self.app_log_ui.clear.is_some() {
            self.app_log_poll_clear(Instant::now());
            if let Some(progress) = &self.app_log_ui.clear {
                let wait = progress
                    .next_attempt
                    .saturating_duration_since(Instant::now());
                ctx.request_repaint_after(wait.max(Duration::from_millis(5)));
            }
        }
        let palette = crate::design::Palette::for_mode(self.theme);
        let mut open = self.app_log_ui.open;
        // BUG-071: size the window from the page rect, not the whole client,
        // so it never covers the rail or the bottom bar.
        let page = super::widgets::page_card_area(ctx);
        let default_width = super::widgets::card_window_width(page).max(120.0);
        egui::Window::new("App log")
            .open(&mut open)
            .resizable(true)
            .collapsible(false)
            .order(if self.app_log_ui.clear_pending {
                egui::Order::Foreground
            } else {
                egui::Order::Middle
            })
            .default_pos(page.min)
            .max_width(super::widgets::card_window_width(page))
            .max_height(page.height())
            .default_width(default_width)
            .constrain_to(page)
            .show(ctx, |ui| {
                ui.set_max_width(ui.available_width());
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                let narrow = page.width() < 240.0;
                // Room for all five buttons beside each other.
                let one_row = page.width() >= 440.0;
                // The footer is one row on a wide page and two on a narrow one. Reserving its real height leaves the
                // first filter row fully inside the body instead of half cut.
                let footer_space = if self.app_log_ui.clear_pending {
                    100.0
                } else if one_row {
                    44.0
                } else {
                    84.0
                };
                let body_height = super::widgets::card_body_height(page, footer_space);
                super::widgets::card_scroll("app-log-body", body_height).show(ui, |ui| {
                    // The filter row is the first control row in the body, so
                    // the viewport never cuts it. The privacy sentence moves to
                    // the end of the scroll content.
                    ui.horizontal_wrapped(|ui| {
                        let level_label = ui.label("Level filter");
                        let mut level = self.app_log_ui.level;
                        let combo = egui::ComboBox::from_id_salt("app-log-level")
                            .selected_text(level.map_or("All levels", Level::label))
                            .show_ui(ui, |ui| {
                                let mut changed = false;
                                for option in [
                                    None,
                                    Some(Level::Error),
                                    Some(Level::Warn),
                                    Some(Level::Info),
                                ] {
                                    changed |= ui
                                        .selectable_value(
                                            &mut level,
                                            option,
                                            option.map_or("All levels", Level::label),
                                        )
                                        .changed();
                                }
                                if changed {
                                    self.dispatch(
                                        AppCommand::AppLogSetLevel(level),
                                        Some(ui.ctx()),
                                    );
                                }
                            });
                        combo.response.labelled_by(level_label.id);
                        ui.add_space(12.0);
                        let label = ui.label("Search");
                        let response = ui
                            .add(
                                super::widgets::text_box(&mut self.app_log_ui.search)
                                    .hint_text("Search the log")
                                    .desired_width((ui.available_width() - 8.0).clamp(96.0, 260.0)),
                            )
                            .labelled_by(label.id);
                        if response.changed() {
                            let search = self.app_log_ui.search.clone();
                            self.dispatch(
                                AppCommand::AppLogSetSearch(crate::ui::SecretText::new(search)),
                                Some(ui.ctx()),
                            );
                        }
                    });

                    if narrow
                        && super::widgets::shell_button(
                            ui,
                            palette,
                            "Open folder",
                            crate::design::ButtonKind::Normal,
                        )
                        .clicked()
                    {
                        self.dispatch(AppCommand::AppLogOpenFolder, Some(ui.ctx()));
                    }
                    if let Some(notice) = &self.app_log_ui.notice {
                        ui.colored_label(ui.visuals().error_fg_color, notice);
                    }

                    let count = self.app_log_ui.rows.len();
                    let selected = self.app_log_ui.selected.len();
                    let summary = if self.app_log_ui.truncated {
                        format!(
                            "{count} line(s) shown (older lines are not shown), {selected} selected"
                        )
                    } else {
                        format!("{count} line(s), {selected} selected")
                    };
                    ui.label(summary);
                    if self.app_log_ui.hidden_matches > 0 {
                        ui.label(format!(
                            "Showing the newest {count} of {} matches; the older ones are hidden.",
                            count + self.app_log_ui.hidden_matches
                        ));
                    }
                    if self.app_log_ui.skipped > 0 {
                        ui.label(format!(
                            "{} corrupt line(s) were skipped",
                            self.app_log_ui.skipped
                        ));
                    }

                    // Copy the display strings before drawing: a click dispatches a
                    // command that replaces the row list.
                    let rows: Vec<LogRow> = self
                        .app_log_ui
                        .rows
                        .iter()
                        .enumerate()
                        .map(|(index, record)| LogRow {
                            index,
                            time: local_time_label(&record.time),
                            level: record.level,
                            area: record.area.as_str().to_owned(),
                            message: message_without_area(record.area, &record.message).to_owned(),
                            record: record.clone(),
                        })
                        .collect();
                    if rows.is_empty() {
                        ui.label("No log lines match.");
                    }
                    let message_width = message_column_width(ui, &rows);
                    if narrow || message_width < MIN_MESSAGE_WIDTH {
                        // Without room for the five columns each row becomes one
                        // wrapped line: no horizontal clipping and no window
                        // wider than the page.
                        for row in &rows {
                            let color = level_color(row.level, &palette, ui);
                            let text = format!(
                                "{} {} {}: {}",
                                row.time,
                                level_badge(row.level),
                                row.area,
                                row.message
                            );
                            let selected = self.app_log_ui.selected.contains(&row.index);
                            let text = egui::RichText::new(text).small().color(color);
                            // The scroll bar is drawn over the right edge.
                            let label = ui
                                .scope(|ui| {
                                    ui.set_max_width((ui.available_width() - 12.0).max(24.0));
                                    ui.selectable_label(selected, text)
                                })
                                .inner;
                            if label.clicked() {
                                self.dispatch(
                                    AppCommand::AppLogSelectRow(row.index),
                                    Some(ui.ctx()),
                                );
                            }
                            if row.level == Level::Error {
                                let diagnose = ui.add(egui::Button::new("Diagnose").small());
                                diagnose.widget_info(|| {
                                    egui::WidgetInfo::labeled(
                                        egui::WidgetType::Button,
                                        true,
                                        "Diagnose this logged error",
                                    )
                                });
                                if diagnose.clicked() {
                                    let record = row.record.clone();
                                    self.diagnose_open_log_row(&record, ui.ctx());
                                }
                            }
                        }
                    } else {
                        egui::Grid::new("app-log-grid")
                            .num_columns(5)
                            .striped(true)
                            .spacing([COLUMN_SPACING, 6.0])
                            .show(ui, |ui| {
                                // A wrapped cell takes the narrow column it finds,
                                // so only the message may wrap (BUG-236).
                                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                                for heading in ["Time", "Level", "Area", "Message", "Action"] {
                                    ui.label(TypeRole::Caption.strong_in(ui, heading));
                                }
                                ui.end_row();
                                for row in &rows {
                                    let is_selected = self.app_log_ui.selected.contains(&row.index);
                                    let color = level_color(row.level, &palette, ui);
                                    let time = super::widgets::shell_tooltip(
                                        ui.selectable_label(
                                            is_selected,
                                            TypeRole::MonoData.rich_in(ui, &row.time),
                                        ),
                                        ui,
                                        "Local time; the file and Copy use UTC",
                                    );
                                    let level = ui.selectable_label(
                                        is_selected,
                                        TypeRole::Caption
                                            .strong_in(ui, level_badge(row.level))
                                            .color(color),
                                    );
                                    let area = ui.selectable_label(is_selected, &row.area);
                                    let message = ui
                                        .scope(|ui| {
                                            ui.set_width(message_width);
                                            ui.style_mut().wrap_mode =
                                                Some(egui::TextWrapMode::Wrap);
                                            ui.selectable_label(is_selected, &row.message)
                                        })
                                        .inner;
                                    if time.clicked()
                                        || level.clicked()
                                        || area.clicked()
                                        || message.clicked()
                                    {
                                        self.dispatch(
                                            AppCommand::AppLogSelectRow(row.index),
                                            Some(ui.ctx()),
                                        );
                                    }
                                    // Every error row offers the same sanitized
                                    // Diagnose preview; informational rows have
                                    // nothing to diagnose.
                                    if row.level == Level::Error {
                                        let diagnose =
                                            ui.add(egui::Button::new("Diagnose").small());
                                        diagnose.widget_info(|| {
                                            egui::WidgetInfo::labeled(
                                                egui::WidgetType::Button,
                                                true,
                                                "Diagnose this logged error",
                                            )
                                        });
                                        if diagnose.clicked() {
                                            let record = row.record.clone();
                                            self.diagnose_open_log_row(&record, ui.ctx());
                                        }
                                    } else {
                                        ui.label("");
                                    }
                                    ui.end_row();
                                }
                            });
                    }
                    if !narrow {
                        ui.separator();
                        ui.label(
                            egui::RichText::new(
                                "Newest first. File names only: passwords, document text, \
                                 comments, searches and form values are never recorded.",
                            )
                            .weak(),
                        );
                    }
                });
                ui.separator();
                // Two explicit rows: `ui.scope` (inside `shell_button`) does
                // not participate in `horizontal_wrapped`'s wrapping, so a
                // single wrapped row overflowed the narrow App log card
                // (T-0515). While Clear is armed, the confirmation replaces
                // the normal footer so the card keeps one footer height.
                if self.app_log_ui.clear_pending {
                    ui.label(
                        "Clear the app log? This removes both log files and cannot be undone.",
                    );
                    ui.horizontal(|ui| {
                        if super::widgets::shell_button(
                            ui,
                            palette,
                            "Clear the log",
                            crate::design::ButtonKind::Danger,
                        )
                        .clicked()
                        {
                            self.dispatch(AppCommand::AppLogClearConfirm, Some(ui.ctx()));
                        }
                        if super::widgets::shell_button(
                            ui,
                            palette,
                            "Keep the log",
                            crate::design::ButtonKind::Normal,
                        )
                        .clicked()
                        {
                            self.dispatch(AppCommand::AppLogClearCancel, Some(ui.ctx()));
                        }
                    });
                } else {
                    ui.horizontal(|ui| {
                        if !narrow
                            && super::widgets::shell_button(
                                ui,
                                palette,
                                "Open folder",
                                crate::design::ButtonKind::Normal,
                            )
                            .clicked()
                        {
                            self.dispatch(AppCommand::AppLogOpenFolder, Some(ui.ctx()));
                        }
                        let refresh = if narrow { "Reload" } else { "Refresh" };
                        let refresh_button = if narrow {
                            super::widgets::shell_button_named(
                                ui,
                                palette,
                                refresh,
                                "Refresh",
                                crate::design::ButtonKind::Normal,
                            )
                        } else {
                            super::widgets::shell_button(
                                ui,
                                palette,
                                refresh,
                                crate::design::ButtonKind::Normal,
                            )
                        };
                        if refresh_button.clicked() {
                            self.dispatch(AppCommand::AppLogRefresh, Some(ui.ctx()));
                        }
                        if super::widgets::shell_button(
                            ui,
                            palette,
                            "Copy",
                            crate::design::ButtonKind::Normal,
                        )
                        .clicked()
                        {
                            self.dispatch(AppCommand::AppLogCopy, Some(ui.ctx()));
                        }
                        if one_row {
                            self.app_log_close_and_clear_ui(ui, palette);
                        }
                    });
                    if !one_row {
                        ui.horizontal(|ui| self.app_log_close_and_clear_ui(ui, palette));
                    }
                }
            });
        if !open {
            self.close_app_log();
        }
    }

    /// The Close and Clear buttons of the App log.
    fn app_log_close_and_clear_ui(&mut self, ui: &mut egui::Ui, palette: crate::design::Palette) {
        let close =
            super::widgets::shell_button(ui, palette, "Close", crate::design::ButtonKind::Normal);
        if close.clicked() {
            self.dispatch(AppCommand::CloseAppLog, Some(ui.ctx()));
        }
        let clear =
            super::widgets::shell_button(ui, palette, "Clear", crate::design::ButtonKind::Danger);
        if clear.clicked() {
            self.dispatch(AppCommand::AppLogClearRequest, Some(ui.ctx()));
        }
    }
}

/// One log row prepared for the table.
struct LogRow {
    index: usize,
    time: String,
    level: Level,
    area: String,
    message: String,
    record: AppLogRecord,
}

/// Space between two columns of the log table.
const COLUMN_SPACING: f32 = 14.0;

/// Below this message width a table is harder to read than wrapped lines.
const MIN_MESSAGE_WIDTH: f32 = 200.0;

/// Width that the other four columns leave for the message.
fn message_column_width(ui: &egui::Ui, rows: &[LogRow]) -> f32 {
    let widest = |texts: &mut dyn Iterator<Item = &str>, font: &egui::FontId| {
        texts
            .map(|text| {
                ui.painter()
                    .layout_no_wrap(text.to_owned(), font.clone(), egui::Color32::WHITE)
                    .size()
                    .x
            })
            .fold(0.0, f32::max)
    };
    let caption = TypeRole::Caption.font_id_in(ui);
    let button = egui::TextStyle::Button.resolve(ui.style());
    let time = widest(
        &mut rows.iter().map(|row| row.time.as_str()),
        &TypeRole::MonoData.font_id_in(ui),
    );
    let level = widest(&mut ["ERROR", "Level"].into_iter(), &caption);
    // Every area counts, so a filter never changes the layout.
    let areas = crate::app_log::Area::ALL.iter().map(|area| area.as_str());
    let area = widest(&mut areas.chain(["Area"]), &button);
    let action = widest(&mut ["Diagnose"].into_iter(), &button);
    let padding = ui.spacing().button_padding.x * 2.0;
    // The scroll bar is drawn over the right edge, and bold text is wider.
    let rest = 4.0 * (padding + COLUMN_SPACING) + 24.0;
    ui.available_width() - time - level - area - action - rest
}

/// Short badge text for a level.
fn level_badge(level: Level) -> &'static str {
    match level {
        Level::Error => "ERROR",
        Level::Warn => "WARN",
        Level::Info => "INFO",
    }
}

/// Badge colour: danger red for errors, normal text for warnings and muted text
/// for information.
fn level_color(level: Level, palette: &crate::design::Palette, ui: &egui::Ui) -> egui::Color32 {
    match level {
        Level::Error => palette.danger,
        Level::Warn => ui.visuals().warn_fg_color,
        Level::Info => palette.text_muted,
    }
}

/// Strip a leading `<area>: ` prefix, because the area has its own column.
fn message_without_area(area: crate::app_log::Area, message: &str) -> &str {
    message
        .strip_prefix(area.as_str())
        .and_then(|rest| rest.strip_prefix(": "))
        .unwrap_or(message)
}

/// A stored UTC time as a readable local time, or the stored text when it does
/// not parse. The file and the clipboard keep the UTC value.
///
/// The stored shape is fixed (`YYYY-MM-DDTHH:MM:SS.mmmZ`), so it is parsed by
/// hand: the `time` dependency in this crate is built without its `parsing`
/// feature.
fn local_time_label(utc: &str) -> String {
    fn number(value: &str, start: usize, end: usize) -> Option<u32> {
        value.get(start..end)?.parse().ok()
    }
    let Some(value) = (|| {
        let year = i32::try_from(number(utc, 0, 4)?).ok()?;
        let month = u8::try_from(number(utc, 5, 7)?).ok()?;
        let day = u8::try_from(number(utc, 8, 10)?).ok()?;
        let hour = u8::try_from(number(utc, 11, 13)?).ok()?;
        let minute = u8::try_from(number(utc, 14, 16)?).ok()?;
        let second = u8::try_from(number(utc, 17, 19)?).ok()?;
        let month = time::Month::try_from(month).ok()?;
        let date = time::Date::from_calendar_date(year, month, day).ok()?;
        let clock = time::Time::from_hms(hour, minute, second).ok()?;
        Some(time::OffsetDateTime::new_utc(date, clock))
    })() else {
        return utc.to_owned();
    };
    let offset = time::UtcOffset::current_local_offset().unwrap_or(time::UtcOffset::UTC);
    let local = value.to_offset(offset);
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        local.year(),
        u8::from(local.month()),
        local.day(),
        local.hour(),
        local.minute(),
        local.second()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::accesskit::Role;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use std::path::PathBuf;

    use crate::test_scratch::folder as temp_dir;

    fn with_two_records() -> PdfxiApp {
        let dir = temp_dir("window");
        let mut app = PdfxiApp::new();
        app.set_app_log_directory(dir);
        app.log_app(
            crate::app_log::Level::Info,
            crate::app_log::Area::App,
            "app: Older line",
        );
        app.log_app(
            crate::app_log::Level::Error,
            crate::app_log::Area::Open,
            "open: Newer line",
        );
        app.flush_app_log();
        app.dispatch(AppCommand::OpenAppLog, None);
        app
    }

    /// Write one valid record into the rotated file, so a blocked current file
    /// cannot hide it from the reader.
    fn write_rotated_record(directory: &std::path::Path, message: &str) {
        let line = format!(
            "{{\"time\":\"2026-12-05T12:00:00.000Z\",\"level\":\"info\",\"area\":\"app\",\
             \"message\":\"{message}\",\"version\":\"test\",\"pid\":1,\"session\":\"s\",\
             \"seq\":1}}\n"
        );
        std::fs::write(directory.join(crate::app_log::ROTATED_FILE_NAME), line)
            .expect("write the rotated record");
    }

    /// D-01 follow-up: the time column paints the mono data face. A revert to
    /// the default body face turns this red.
    #[test]
    fn app_log_time_column_paints_in_the_mono_data_face() {
        let app = with_two_records();
        let mut harness = Harness::builder()
            .with_size(egui::vec2(1000.0, 760.0))
            .build_state(|ctx, app| app.app_log_window_ui(ctx), app);
        harness.run_steps(2);
        let painted = crate::ui::shell::shots::painted_text(harness.output());
        let times: Vec<_> = painted
            .iter()
            .filter(|(text, _)| {
                text.len() == 19
                    && text.as_bytes()[4] == b'-'
                    && text.as_bytes()[10] == b' '
                    && text.as_bytes()[13] == b':'
            })
            .collect();
        assert!(
            times.len() >= 2,
            "both time cells must be painted; painted texts were {:?}",
            painted.iter().map(|(text, _)| text).collect::<Vec<_>>()
        );
        for (text, formats) in times {
            assert_eq!(formats.len(), 1, "{text} is one run");
            assert_eq!(
                formats[0].font_id.family,
                egui::FontFamily::Monospace,
                "{text} is numeric data"
            );
            assert_eq!(formats[0].font_id.size, TypeRole::MonoData.size(), "{text}");
        }
    }

    /// BUG-236: the columns were a few letters wide, so every word was broken.
    /// `PDFXI_LOG_SHOTS=<folder>` also writes pictures for the visual review.
    #[test]
    fn app_log_rows_are_never_broken_into_letters() {
        use crate::settings::ThemePreference;
        use crate::ui::shell::shots::{draw_with_scale, write_bmp};
        let long = "Convert finished, but two pictures were larger than the page and were \
                    made smaller so that they fit between the margins";
        let filled = || {
            let mut app = with_two_records();
            // The page bar of an open document takes room from the card.
            app.open_document(
                &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../fixtures/minimal.pdf"),
            );
            for (level, area, message) in [
                (Level::Warn, crate::app_log::Area::Convert, long),
                (Level::Info, crate::app_log::Area::Organize, "Organize done"),
            ] {
                app.log_app(level, area, message);
            }
            app.flush_app_log();
            app.dispatch(AppCommand::AppLogRefresh, None);
            app.flush_app_log();
            app
        };
        for size in [
            egui::vec2(1920.0, 1080.0),
            egui::vec2(1280.0, 800.0),
            egui::vec2(800.0, 512.0),
        ] {
            let mut harness = Harness::builder()
                .with_size(size)
                .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), filled());
            harness.run_steps(4);
            let card = harness
                .get_by_role_and_label(Role::Window, "App log")
                .rect();
            let row = harness.get_by_label_contains("Organize done").rect();
            assert!(row.height() < 40.0, "{size:?}: {row:?}");
            let wrapped = harness.get_by_label_contains(long).rect();
            assert!(wrapped.height() < 70.0, "{size:?}: {wrapped:?}");
            // A wrapped entry is whole above the buttons after scrolling to it.
            let buttons = harness.get_by_label("Refresh").rect();
            let search = harness.get_by_label("Search").rect();
            harness.get_by_label_contains(long).scroll_to_me();
            harness.run_steps(4);
            let shown = harness.get_by_label_contains(long).rect();
            assert!(
                shown.top() >= card.top() + 40.0 && shown.bottom() + 8.0 <= buttons.top(),
                "{size:?}: {shown:?} above {buttons:?}, search {search:?}"
            );
            let diagnose = harness.get_by_label("Diagnose this logged error").rect();
            // The area is shown in both layouts, also when no message names it.
            if size.x < 900.0 {
                harness.get_by_label_contains("ERROR open: Newer line");
            } else {
                harness.get_by_label("open");
            }
            for rect in [row, wrapped, diagnose] {
                assert!(
                    rect.left() >= card.left() && rect.right() <= card.right() - 18.0,
                    "{size:?}: {rect:?} in {card:?}"
                );
            }
        }
        let Some(folder) = std::env::var_os("PDFXI_LOG_SHOTS").map(std::path::PathBuf::from) else {
            return;
        };
        std::fs::create_dir_all(&folder).expect("picture folder");
        for (theme, label) in [
            (ThemePreference::Light, "light"),
            (ThemePreference::Dark, "dark"),
        ] {
            for size in [egui::vec2(1280.0, 800.0), egui::vec2(800.0, 512.0)] {
                for state in ["rest", "selected", "error"] {
                    let mut app = filled();
                    app.set_theme_for_picture(theme);
                    match state {
                        "selected" => app.dispatch(AppCommand::AppLogSelectRow(1), None),
                        "error" => {
                            app.dispatch(AppCommand::AppLogSetLevel(Some(Level::Error)), None);
                        }
                        _ => {}
                    }
                    app.flush_app_log();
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
    fn app_log_window_shows_newest_first_and_names_every_control() {
        let app = with_two_records();
        assert!(app.app_log_open());
        let mut harness = Harness::builder()
            .with_size(egui::vec2(1000.0, 760.0))
            .build_state(|ctx, app| app.app_log_window_ui(ctx), app);
        harness.run();

        harness.get_by_label_contains("Newest first");
        harness.get_by_label("Level filter");
        harness.get_by_role_and_label(Role::ComboBox, "Level filter");
        harness.get_by_label("Search");
        harness.get_by_label("Refresh");
        harness.get_by_label("Copy");
        harness.get_by_label("Open folder");
        harness.get_by_label("Clear");
        harness.get_by_label("Close");
        for heading in ["Time", "Level", "Area", "Message"] {
            harness.get_by_label(heading);
        }
        // Clear asks first: the confirmation names what it removes.
        harness.get_by_role_and_label(Role::Button, "Clear").click();
        harness.run();
        harness.get_by_label_contains("removes both log files");

        let newer = harness.get_by_label_contains("Newer line").rect().top();
        let older = harness.get_by_label_contains("Older line").rect().top();
        assert!(
            newer < older,
            "the newest record is drawn first: newer {newer}, older {older}"
        );
    }

    #[test]
    fn local_time_is_readable_while_the_file_and_copy_keep_utc() {
        let dir = temp_dir("local-time");
        let mut app = PdfxiApp::new();
        app.set_app_log_directory(dir.clone());
        app.log_app(Level::Info, crate::app_log::Area::App, "Time line");
        app.flush_app_log();
        app.dispatch(AppCommand::OpenAppLog, None);
        app.flush_app_log();

        let record = app
            .app_log_ui
            .rows
            .iter()
            .find(|record| record.message == "Time line")
            .expect("the time line");
        assert!(record.time.ends_with('Z'), "stored time is UTC");
        let local = local_time_label(&record.time);
        assert_eq!(local.len(), 19, "local: {local}");
        assert_eq!(&local[4..5], "-");
        assert_eq!(&local[7..8], "-");
        assert_eq!(&local[10..11], " ");
        assert_eq!(&local[13..14], ":");
        assert_eq!(&local[16..17], ":");
        assert_eq!(
            record.display_line(),
            format!("{} info app Time line", record.time),
            "Copy keeps the UTC value"
        );
        assert_eq!(local_time_label("not a time"), "not a time");
        drop(app);
    }

    #[test]
    fn a_repeated_area_prefix_is_removed_from_the_message_column() {
        assert_eq!(
            message_without_area(
                crate::app_log::Area::Save,
                "save: could not save report.pdf"
            ),
            "could not save report.pdf"
        );
        assert_eq!(
            message_without_area(crate::app_log::Area::Save, "could not save report.pdf"),
            "could not save report.pdf"
        );
        // A different word is not a prefix.
        assert_eq!(
            message_without_area(crate::app_log::Area::Save, "saved by the user"),
            "saved by the user"
        );
    }

    #[test]
    fn raw_status_and_bookmark_title_never_reach_the_log() {
        let dir = temp_dir("status-privacy");
        let mut app = PdfxiApp::new();
        app.set_app_log_directory(dir.clone());
        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/realworld/microsoft-excel-2019-sample.pdf");
        app.open_path_text(fixture.to_string_lossy().as_ref());
        app.refresh_bookmarks();
        let _ = app.add_bookmark_at_current_page();
        let _ = app.rename_selected_bookmark("SENTINEL-ERROR-TITLE");
        // The close prompt and any other status line are user-facing text, not
        // a log event.
        app.status =
            "Unsaved changes in SENTINEL-ERROR-DOC; save or discard before closing".to_owned();
        app.sync_app_log_errors();
        app.flush_app_log();

        let read = AppLogReader::new(&dir).read(&ReadOptions::with_limit(1000));
        for record in &read.records {
            assert!(
                !record.message.contains("SENTINEL"),
                "raw status text reached the log: {}",
                record.message
            );
        }
        drop(app);
    }

    #[test]
    fn open_and_search_do_not_wait_on_a_stalled_writer() {
        use std::time::Instant;

        let dir = temp_dir("stalled");
        {
            let log = crate::app_log::AppLog::with_directory(dir.clone());
            log.info(crate::app_log::Area::App, "Older line");
            log.info(crate::app_log::Area::App, "Newer line");
            log.flush();
        }
        let mut app = PdfxiApp::new();
        app.set_app_log_for_test(crate::app_log::AppLog::stalled_for_test(dir.clone()));

        let started = Instant::now();
        app.dispatch(AppCommand::OpenAppLog, None);
        let opened = started.elapsed();
        assert_eq!(app.app_log_row_count(), 2, "the disk rows were read once");
        assert!(
            opened < std::time::Duration::from_millis(500),
            "open waited on the stalled writer: {opened:?}"
        );

        let started = Instant::now();
        app.dispatch(
            AppCommand::AppLogSetSearch(crate::ui::SecretText::new("Older")),
            None,
        );
        let searched = started.elapsed();
        assert_eq!(app.app_log_row_count(), 1, "search filters in memory");
        assert!(
            searched < std::time::Duration::from_millis(200),
            "search waited on the stalled writer: {searched:?}"
        );

        drop(app);
    }

    #[test]
    fn a_toggling_error_slot_is_rate_limited() {
        let dir = temp_dir("rate-limit");
        let mut app = PdfxiApp::new();
        app.set_app_log_directory(dir.clone());
        for _ in 0..crate::ui::MAX_IDENTICAL_FAILURES_PER_MINUTE + 4 {
            app.comments.error = Some("toggle".to_owned());
            app.sync_app_log_errors();
            app.comments.error = None;
            app.sync_app_log_errors();
        }
        app.flush_app_log();

        // Count the raw lines: the reader intentionally de-duplicates records
        // with the same identity, and rapid toggles share a millisecond.
        let raw = std::fs::read_to_string(dir.join(crate::app_log::LOG_FILE_NAME))
            .expect("read the raw log");
        let errors = raw
            .lines()
            .filter(|line| line.contains("\"message\":\"Comment action failed\""))
            .count();
        let repeated = raw
            .lines()
            .filter(|line| line.contains("\"message\":\"Repeated failures suppressed"))
            .count();
        assert_eq!(
            errors,
            crate::ui::MAX_IDENTICAL_FAILURES_PER_MINUTE,
            "the same toggle cannot write more than the limit"
        );
        assert_eq!(repeated, 1, "one fixed suppression notice is written");
        drop(app);
    }

    #[test]
    fn each_untyped_failure_path_logs_one_fixed_error_and_no_success() {
        fn one_dispatch(tag: &str, command: AppCommand, area: crate::app_log::Area, message: &str) {
            let dir = temp_dir(tag);
            let mut app = PdfxiApp::new();
            app.set_app_log_directory(dir.clone());
            app.dispatch(command, None);
            app.flush_app_log();
            let read = AppLogReader::new(&dir).read(&ReadOptions::with_limit(1000));
            let errors: Vec<_> = read
                .records
                .iter()
                .filter(|record| record.level == Level::Error && record.area == area)
                .collect();
            assert_eq!(
                errors.len(),
                1,
                "{tag} must log exactly one {area} error: {:?}",
                read.records
                    .iter()
                    .map(|record| (&record.level, record.area, &record.message))
                    .collect::<Vec<_>>()
            );
            assert_eq!(errors[0].message, message, "{tag} fixed event");
            assert!(
                !read
                    .records
                    .iter()
                    .any(|record| record.level == Level::Info && record.area == area),
                "{tag} must not also log a success event"
            );
            drop(app);
        }

        one_dispatch(
            "fill-and-sign-no-doc",
            AppCommand::FillAndSign,
            crate::app_log::Area::Forms,
            "Form action failed",
        );
        one_dispatch(
            "flatten-no-doc",
            AppCommand::FlattenForm,
            crate::app_log::Area::Forms,
            "Form action failed",
        );
        one_dispatch(
            "undo-no-doc",
            AppCommand::Undo,
            crate::app_log::Area::Edit,
            "Edit failed",
        );
        one_dispatch(
            "redo-no-doc",
            AppCommand::Redo,
            crate::app_log::Area::Edit,
            "Edit failed",
        );
        one_dispatch(
            "title-no-doc",
            AppCommand::SetDocumentTitle("New title".to_owned()),
            crate::app_log::Area::Edit,
            "Edit failed",
        );
        one_dispatch(
            "find-no-doc",
            AppCommand::FindNext,
            crate::app_log::Area::Search,
            "Search failed",
        );
    }

    #[test]
    fn a_changed_typed_error_identity_is_logged_again() {
        let dir = temp_dir("identity");
        let mut app = PdfxiApp::new();
        app.set_app_log_directory(dir.clone());
        app.edit.error = Some("edit failure".to_owned());
        app.sync_app_log_errors();
        // The same edit slot now carries the OCR identity while it is visible.
        app.edit.error = None;
        app.edit.ocr_failed = true;
        app.sync_app_log_errors();
        app.sync_app_log_errors();
        app.flush_app_log();

        let read = AppLogReader::new(&dir).read(&ReadOptions::with_limit(1000));
        let edit = read
            .records
            .iter()
            .filter(|record| {
                record.level == Level::Error && record.area == crate::app_log::Area::Edit
            })
            .count();
        let ocr = read
            .records
            .iter()
            .filter(|record| {
                record.level == Level::Error && record.area == crate::app_log::Area::Ocr
            })
            .count();
        assert_eq!(edit, 1, "the edit identity is logged once");
        assert_eq!(ocr, 1, "the changed OCR identity is logged once");
        drop(app);
    }

    #[test]
    fn clear_with_a_stalled_writer_reports_failure_without_waiting() {
        use std::time::{Duration, Instant};

        let dir = temp_dir("clear-stalled");
        let mut app = PdfxiApp::new();
        app.set_app_log_for_test(crate::app_log::AppLog::stalled_for_test(dir.clone()));
        let started = Instant::now();
        app.dispatch(AppCommand::AppLogClearConfirm, None);
        let elapsed = started.elapsed();
        assert!(
            elapsed < Duration::from_millis(200),
            "Clear waited on a full writer channel: {elapsed:?}"
        );
        assert!(
            app.app_log_ui
                .notice
                .as_deref()
                .is_some_and(|notice| notice.contains("could not be cleared")),
            "the window tells the user the clear did not happen"
        );
        assert_eq!(app.status(), "The app log could not be cleared");
        assert!(!app.app_log_clear_pending());
        assert!(
            app.failure_budget
                .contains_key(&crate::app_log::FailureEvent::AppFailed),
            "the Clear failure is a fixed App action failed event"
        );
        assert!(
            app.app_log.dropped_writes() >= 1,
            "the disabled/stalled writer still saw the failure record"
        );
        drop(app);
    }

    #[test]
    fn clear_asks_first_and_keep_keeps_the_rows() {
        let app = with_two_records();
        let mut harness = Harness::builder()
            .with_size(egui::vec2(1000.0, 760.0))
            .build_state(|ctx, app| app.app_log_window_ui(ctx), app);
        harness.run();
        let before = harness.state().app_log_row_count();
        assert!(before >= 2);

        harness.get_by_label("Clear").click();
        harness.run();
        assert!(harness.state().app_log_clear_pending(), "Clear asks first");
        harness.get_by_label("Keep the log").click();
        harness.run();
        assert!(!harness.state().app_log_clear_pending());
        assert_eq!(harness.state().app_log_row_count(), before);

        harness.get_by_label("Clear").click();
        harness.run();
        harness.get_by_label("Clear the log").click();
        // The confirmed clear keeps a bounded reload retry in flight. Let the
        // worker finish, then run the retry explicitly, so the assertion does
        // not depend on how many frames the harness happens to step.
        harness.run_steps(1);
        harness.state_mut().flush_app_log();
        harness
            .state_mut()
            .app_log_poll_clear(Instant::now() + Duration::from_millis(100));
        assert_eq!(
            harness.state().app_log_row_count(),
            0,
            "the empty reload confirms the clear"
        );
    }

    #[test]
    fn the_central_watcher_logs_each_card_error_once() {
        let dir = temp_dir("watcher");
        let mut app = PdfxiApp::new();
        app.set_app_log_directory(dir.clone());
        app.comments.error = Some("could not add the note".to_owned());
        app.status = "Could not save report.pdf".to_owned();

        // Two frames in a row must not duplicate the fixed event. The status
        // strings, including a user-like message, are never read.
        app.sync_app_log_errors();
        app.sync_app_log_errors();
        app.status = "Recognized text on page 2".to_owned();
        app.sync_app_log_errors();
        app.flush_app_log();

        let read = AppLogReader::new(&dir).read(&ReadOptions::with_limit(100));
        let comments: Vec<_> = read
            .records
            .iter()
            .filter(|record| {
                record.level == Level::Error && record.area == crate::app_log::Area::Comments
            })
            .collect();
        assert_eq!(comments.len(), 1, "one card error is logged once");
        assert_eq!(comments[0].message, "Comment action failed");
        for record in &read.records {
            assert!(
                !record.message.contains("could not add the note")
                    && !record.message.contains("Could not save")
                    && !record.message.contains("Recognized"),
                "status or card text leaked: {}",
                record.message
            );
        }
        drop(app);
    }

    #[test]
    fn a_print_panel_error_is_logged_once() {
        let dir = temp_dir("print-panel");
        let mut app = PdfxiApp::new();
        app.set_app_log_directory(dir.clone());

        // No document is open, so ConfirmPrint puts a real error in the print
        // panel. The central watcher must log it, and only once.
        app.dispatch(AppCommand::ConfirmPrint, None);
        app.sync_app_log_errors();
        app.sync_app_log_errors();
        app.flush_app_log();

        let read = AppLogReader::new(&dir).read(&ReadOptions::with_limit(100));
        let errors: Vec<_> = read
            .records
            .iter()
            .filter(|record| {
                record.level == Level::Error && record.area == crate::app_log::Area::Print
            })
            .collect();
        assert_eq!(errors.len(), 1, "the print-panel error is logged once");
        assert_eq!(errors[0].message, "Print failed");
        drop(app);
    }

    #[test]
    fn set_search_debug_redacts_the_search_words() {
        let command =
            AppCommand::AppLogSetSearch(crate::ui::SecretText::new("secret search words"));
        let debug = format!("{command:?}");
        assert!(
            !debug.contains("secret search words"),
            "Debug leaked the search words: {debug}"
        );
        assert!(debug.contains("<redacted>"), "Debug: {debug}");
    }

    #[test]
    fn ctrl_shift_l_opens_the_app_log_from_the_keyboard() {
        let mut app = PdfxiApp::new();
        app.set_app_log_directory(temp_dir("keyboard"));
        assert!(!app.app_log_open());
        let ctx = egui::Context::default();
        let modifiers = egui::Modifiers::CTRL | egui::Modifiers::SHIFT;
        let mut input = egui::RawInput {
            modifiers,
            ..Default::default()
        };
        input.events.push(egui::Event::Key {
            key: egui::Key::L,
            physical_key: Some(egui::Key::L),
            pressed: true,
            repeat: false,
            modifiers,
        });
        let _ = ctx.run(input, |ctx| app.handle_keyboard(ctx));
        assert!(app.app_log_open(), "Ctrl+Shift+L opens the app log");
    }

    #[test]
    fn a_worker_side_clear_failure_is_reported_with_a_plain_sentence() {
        let dir = temp_dir("clear-worker-fail");
        let log = crate::app_log::AppLog::with_directory(dir.clone());
        log.info(crate::app_log::Area::App, "A line to clear");
        log.flush();
        // A directory at the rotated name makes the worker's second removal
        // fail after the current file is already gone. The rows look empty but
        // the clear did not complete.
        std::fs::create_dir(dir.join(crate::app_log::ROTATED_FILE_NAME))
            .expect("create the blocking rotated name");
        let mut app = PdfxiApp::new();
        app.set_app_log_for_test(log);
        app.dispatch(AppCommand::OpenAppLog, None);
        app.dispatch(AppCommand::AppLogClearConfirm, None);
        // The blocking Flush is acknowledged only after the queued Clear ran.
        app.flush_app_log();
        assert!(
            app.app_log.clear_failures() >= 1,
            "the worker observed the failed removal"
        );
        app.app_log_poll_clear(std::time::Instant::now());
        let app = &app;
        assert!(
            app.app_log_ui.clear.is_none(),
            "a failed clear stops its retries"
        );
        assert!(
            app.app_log_ui
                .notice
                .as_deref()
                .is_some_and(|notice| notice.contains("could not be cleared")),
            "the window explains the failure: {:?}",
            app.app_log_ui.notice
        );
        assert_eq!(app.status(), "The app log could not be cleared");
        assert!(!app.app_log_clear_pending());
        assert!(
            app.failure_budget
                .contains_key(&crate::app_log::FailureEvent::AppFailed),
            "the failure is a fixed App action failed event"
        );
    }

    #[test]
    fn a_queued_clear_retries_the_reload_and_stops_when_the_rows_are_empty() {
        use std::time::{Duration, Instant};

        let dir = temp_dir("clear-retry-ok");
        {
            let log = crate::app_log::AppLog::with_directory(dir.clone());
            log.info(crate::app_log::Area::App, "A line to clear");
            log.flush();
        }
        let mut app = PdfxiApp::new();
        app.set_app_log_for_test(crate::app_log::AppLog::queued_clear_for_test(dir.clone()));
        app.dispatch(AppCommand::OpenAppLog, None);
        assert_eq!(app.app_log_row_count(), 1, "the line loaded first");

        let start = Instant::now();
        app.dispatch(AppCommand::AppLogClearConfirm, None);
        assert_eq!(app.status(), "App log clear requested");
        assert_eq!(
            app.app_log_row_count(),
            0,
            "the status is requested, not cleared"
        );
        assert!(
            app.app_log_ui.clear.is_some(),
            "a queued clear keeps a retry in flight"
        );

        // Before the retry interval nothing has been re-read.
        app.app_log_poll_clear(start);
        assert!(
            app.app_log_ui.clear.is_some(),
            "the retry waits for its interval"
        );
        assert_eq!(app.app_log_row_count(), 0, "the rows are still hidden");

        // Simulate the queued clear landing between frames.
        std::fs::remove_file(dir.join(crate::app_log::LOG_FILE_NAME))
            .expect("remove the seed file");
        // The first retry runs at CLEAR_RETRY, not at the start instant.
        app.app_log_poll_clear(start + Duration::from_millis(1000));
        assert!(
            app.app_log_ui.clear.is_none(),
            "the retry stops when the reload is empty"
        );
        assert_eq!(app.app_log_row_count(), 0, "the empty reload wins");
        assert!(app.app_log_ui.notice.is_none());
        assert_eq!(app.status(), "App log cleared");
        drop(app);
    }

    #[test]
    fn a_queued_clear_gives_up_after_a_bounded_retry() {
        use std::time::{Duration, Instant};

        let dir = temp_dir("clear-retry-bound");
        {
            let log = crate::app_log::AppLog::with_directory(dir.clone());
            log.info(crate::app_log::Area::App, "A line that never clears");
            log.flush();
        }
        let mut app = PdfxiApp::new();
        app.set_app_log_for_test(crate::app_log::AppLog::queued_clear_for_test(dir.clone()));
        app.dispatch(AppCommand::OpenAppLog, None);
        assert_eq!(app.app_log_row_count(), 1);

        let start = Instant::now();
        app.dispatch(AppCommand::AppLogClearConfirm, None);
        // The queued clear never runs; the window must stop retrying at the
        // bound instead of refreshing forever.
        app.app_log_poll_clear(start + Duration::from_millis(60));
        assert!(
            app.app_log_ui.clear.is_some(),
            "the retry is still in flight before the deadline"
        );
        app.app_log_poll_clear(start + Duration::from_millis(2500));
        assert!(app.app_log_ui.clear.is_none(), "the bounded retry stops");
        assert!(
            app.app_log_ui
                .notice
                .as_deref()
                .is_some_and(|notice| notice.contains("could not be cleared")),
            "the window explains the give-up: {:?}",
            app.app_log_ui.notice
        );
        assert_eq!(app.status(), "The app log could not be cleared");
        assert!(
            app.failure_budget
                .contains_key(&crate::app_log::FailureEvent::AppFailed),
            "the give-up is a fixed App action failed event"
        );
        drop(app);
    }

    #[test]
    fn a_queued_clear_reports_requested_until_the_empty_reload_confirms() {
        let dir = temp_dir("clear-requested");
        {
            let log = crate::app_log::AppLog::with_directory(dir.clone());
            log.info(crate::app_log::Area::App, "A line to clear");
            log.flush();
        }
        let mut app = PdfxiApp::new();
        app.set_app_log_for_test(crate::app_log::AppLog::queued_clear_for_test(dir.clone()));
        app.dispatch(AppCommand::OpenAppLog, None);
        assert_eq!(app.app_log_row_count(), 1);

        let start = Instant::now();
        app.dispatch(AppCommand::AppLogClearConfirm, None);
        assert_eq!(app.status(), "App log clear requested");
        assert_eq!(
            app.app_log_row_count(),
            0,
            "the optimistic row clear is not the confirmation"
        );
        assert!(app.app_log_ui.clear.is_some());

        std::fs::remove_file(dir.join(crate::app_log::LOG_FILE_NAME))
            .expect("remove the seed file");
        app.app_log_poll_clear(start + Duration::from_millis(100));
        assert!(app.app_log_ui.clear.is_none());
        assert_eq!(app.app_log_row_count(), 0);
        assert!(app.app_log_ui.notice.is_none());
        assert_eq!(app.status(), "App log cleared");
        drop(app);
    }

    #[test]
    fn a_failed_worker_clear_re_reads_the_rows_that_remain() {
        let dir = temp_dir("clear-reread");
        write_rotated_record(&dir, "Remaining line");
        // A directory at the current name makes the worker's removal fail
        // before the rotated row is touched, so a row really remains.
        std::fs::create_dir(dir.join(crate::app_log::LOG_FILE_NAME))
            .expect("block the current file");
        let mut app = PdfxiApp::new();
        app.set_app_log_for_test(crate::app_log::AppLog::with_directory(dir.clone()));
        app.dispatch(AppCommand::OpenAppLog, None);
        assert_eq!(app.app_log_row_count(), 1);

        app.dispatch(AppCommand::AppLogClearConfirm, None);
        assert_eq!(app.status(), "App log clear requested");
        // The Flush is acknowledged only after the queued Clear ran.
        app.flush_app_log();
        assert!(
            app.app_log.clear_failures() >= 1,
            "the worker observed the failed removal"
        );
        app.app_log_poll_clear(Instant::now());
        assert!(app.app_log_ui.clear.is_none());
        assert!(
            app.app_log_ui
                .notice
                .as_deref()
                .is_some_and(|notice| notice.contains("could not be cleared")),
            "the window explains the failure: {:?}",
            app.app_log_ui.notice
        );
        assert_eq!(
            app.app_log_row_count(),
            1,
            "the rows that remain are re-read after a failed clear"
        );
        assert_eq!(app.status(), "The app log could not be cleared");
        drop(app);
    }

    #[test]
    fn clear_cause_sentences_distinguish_disabled_failed_and_busy() {
        fn notice_for(log: crate::app_log::AppLog) -> (String, String) {
            let mut app = PdfxiApp::new();
            app.set_app_log_for_test(log);
            app.dispatch(AppCommand::OpenAppLog, None);
            app.dispatch(AppCommand::AppLogClearConfirm, None);
            let notice = app.app_log_ui.notice.clone().unwrap_or_default();
            (notice, app.status().to_owned())
        }

        let root = temp_dir("clear-causes");
        let (disabled_notice, disabled_status) =
            notice_for(crate::app_log::AppLog::disabled_for_test(root.join("off")));
        let (failed_notice, failed_status) = notice_for(
            crate::app_log::AppLog::dead_writer_for_test(root.join("dead")),
        );
        let (busy_notice, busy_status) =
            notice_for(crate::app_log::AppLog::stalled_for_test(root.join("busy")));

        assert!(
            disabled_notice.contains("not being written"),
            "Disabled must say the log is not being written: {disabled_notice}"
        );
        assert!(
            failed_notice.contains("writer stopped"),
            "Failed must say the writer stopped: {failed_notice}"
        );
        assert!(
            busy_notice.contains("busy"),
            "Busy must say the writer is busy: {busy_notice}"
        );
        assert_eq!(disabled_status, "Nothing to clear");
        assert_eq!(failed_status, "The app log could not be cleared");
        assert_eq!(busy_status, "The app log could not be cleared");
        assert_ne!(disabled_notice, failed_notice);
        assert_ne!(disabled_notice, busy_notice);
        assert_ne!(failed_notice, busy_notice);
        for notice in [&disabled_notice, &failed_notice, &busy_notice] {
            assert!(
                !notice.to_lowercase().contains("reading it"),
                "a cause sentence must not blame another reader: {notice}"
            );
        }
    }

    #[test]
    fn a_synchronous_clear_failure_names_the_locked_file_not_a_stopped_writer() {
        let dir = temp_dir("clear-sync-fail");
        write_rotated_record(&dir, "Held by another program");
        // A directory at the current name makes the synchronous removal fail
        // while the writer itself is still alive.
        std::fs::create_dir(dir.join(crate::app_log::LOG_FILE_NAME))
            .expect("block the synchronous removal");
        let mut app = PdfxiApp::new();
        app.set_app_log_for_test(crate::app_log::AppLog::sync_for_test(dir.clone()));
        app.dispatch(AppCommand::OpenAppLog, None);
        assert_eq!(app.app_log_row_count(), 1);

        app.dispatch(AppCommand::AppLogClearConfirm, None);
        let notice = app.app_log_ui.notice.clone().unwrap_or_default();
        assert!(
            notice.contains("holding the log files"),
            "a synchronous failure names the held file: {notice}"
        );
        assert!(
            !notice.contains("writer stopped") && !notice.contains("Close and reopen PDFXI"),
            "a live synchronous writer is not a dead worker: {notice}"
        );
        assert_eq!(app.status(), "The app log could not be cleared");
        assert_eq!(
            app.app_log_row_count(),
            1,
            "the remaining row is re-read after the synchronous failure"
        );
        drop(app);
    }

    #[test]
    fn a_second_confirm_keeps_the_first_clear_boundary() {
        let dir = temp_dir("clear-second-confirm");
        {
            let log = crate::app_log::AppLog::with_directory(dir.clone());
            log.info(crate::app_log::Area::App, "Old line still on disk");
            log.flush();
        }
        let mut app = PdfxiApp::new();
        app.set_app_log_for_test(crate::app_log::AppLog::queued_clear_for_test(dir.clone()));
        app.dispatch(AppCommand::OpenAppLog, None);
        assert_eq!(app.app_log_row_count(), 1);

        let start = Instant::now();
        app.dispatch(AppCommand::AppLogClearConfirm, None);
        assert_eq!(app.status(), "App log clear requested");
        assert!(app.app_log_ui.clear.is_some());

        // A second confirm while the first is pending must not replace the
        // boundary with an empty one.
        app.dispatch(AppCommand::AppLogClearConfirm, None);
        assert!(app.app_log_ui.clear.is_some());
        assert_eq!(app.status(), "App log clear requested");

        // The queued clear never runs, so the old row is still on disk. It must
        // be treated as a leftover, not as a new record that proves success.
        app.app_log_poll_clear(start + Duration::from_millis(100));
        assert!(
            app.app_log_ui.clear.is_some(),
            "the old row is still a leftover after a second confirm"
        );
        assert_eq!(app.status(), "App log clear requested");
        assert_eq!(app.app_log_row_count(), 1, "the old row is still on disk");
        assert!(app.app_log_ui.notice.is_none());
        drop(app);
    }

    #[test]
    fn a_record_written_during_the_clear_retry_is_kept_and_not_called_a_timeout() {
        let dir = temp_dir("clear-new-row");
        {
            let log = crate::app_log::AppLog::with_directory(dir.clone());
            log.info(crate::app_log::Area::App, "Old line");
            log.flush();
        }
        let mut app = PdfxiApp::new();
        app.set_app_log_for_test(crate::app_log::AppLog::queued_clear_for_test(dir.clone()));
        app.dispatch(AppCommand::OpenAppLog, None);
        assert_eq!(app.app_log_row_count(), 1);

        let start = Instant::now();
        app.dispatch(AppCommand::AppLogClearConfirm, None);
        assert_eq!(app.status(), "App log clear requested");

        // The queued clear lands, then the app writes a new line while the
        // window is still retrying its reload.
        std::fs::remove_file(dir.join(crate::app_log::LOG_FILE_NAME))
            .expect("remove the seed file");
        {
            let log = crate::app_log::AppLog::with_directory(dir.clone());
            log.info(crate::app_log::Area::App, "New line after the clear");
            log.flush();
        }

        // Poll past the bound: only a pre-clear row would be a timeout.
        app.app_log_poll_clear(start + Duration::from_millis(2500));
        assert!(
            app.app_log_ui.notice.is_none(),
            "a record written after the request is not a clear timeout: {:?}",
            app.app_log_ui.notice
        );
        assert_eq!(app.status(), "App log cleared");
        assert!(app.app_log_ui.clear.is_none());
        assert_eq!(app.app_log_row_count(), 1, "the new record is kept");
        assert_eq!(
            app.app_log_ui.rows[0].message, "New line after the clear",
            "the kept row is the new record"
        );
        drop(app);
    }

    #[test]
    fn a_worker_failure_after_the_window_closes_is_reported_on_the_next_open() {
        let dir = temp_dir("clear-after-close");
        write_rotated_record(&dir, "Remaining after close");
        std::fs::create_dir(dir.join(crate::app_log::LOG_FILE_NAME))
            .expect("block the current file");
        let mut app = PdfxiApp::new();
        app.set_app_log_for_test(crate::app_log::AppLog::with_directory(dir.clone()));
        app.dispatch(AppCommand::OpenAppLog, None);
        assert_eq!(app.app_log_row_count(), 1);

        app.dispatch(AppCommand::AppLogClearConfirm, None);
        assert_eq!(app.status(), "App log clear requested");
        app.dispatch(AppCommand::CloseAppLog, None);
        assert!(!app.app_log_open());

        // The failure is observed with the window closed.
        app.flush_app_log();
        assert!(
            app.app_log.clear_failures() >= 1,
            "the worker observed the failed removal"
        );

        app.dispatch(AppCommand::OpenAppLog, None);
        assert!(app.app_log_open());
        assert!(
            app.app_log_ui
                .notice
                .as_deref()
                .is_some_and(|notice| notice.contains("could not be cleared")),
            "the next open reports the closed-window failure: {:?}",
            app.app_log_ui.notice
        );
        assert_eq!(app.status(), "The app log could not be cleared");
        assert_eq!(app.app_log_row_count(), 1, "the remaining row is shown");
        drop(app);
    }

    #[test]
    fn the_filter_cap_tells_the_user_older_matches_are_hidden() {
        let dir = temp_dir("filter-cap");
        let mut app = PdfxiApp::new();
        app.set_app_log_directory(dir.clone());
        for index in 0..(DEFAULT_READ_LIMIT + 25) {
            app.log_app(
                Level::Info,
                crate::app_log::Area::App,
                &format!("filter line {index}"),
            );
        }
        app.flush_app_log();
        app.dispatch(AppCommand::OpenAppLog, None);

        let total = app.app_log_ui.loaded.len();
        assert!(
            total > DEFAULT_READ_LIMIT,
            "the test needs more matches than the display cap: {total}"
        );
        assert_eq!(
            app.app_log_row_count(),
            DEFAULT_READ_LIMIT,
            "the display keeps the newest {DEFAULT_READ_LIMIT} matches"
        );

        let mut harness = Harness::builder()
            .with_size(egui::vec2(1000.0, 760.0))
            .build_state(|ctx, app| app.app_log_window_ui(ctx), app);
        harness.run();
        harness.get_by_label_contains(&format!(
            "Showing the newest {DEFAULT_READ_LIMIT} of {total} matches"
        ));
        drop(harness);
    }

    #[test]
    fn a_generic_edit_error_after_an_ocr_failure_is_logged_as_edit() {
        let dir = temp_dir("sticky-ocr");
        let mut app = PdfxiApp::new();
        app.set_app_log_directory(dir.clone());
        // OCR failed and its status remains visible.
        app.edit.ocr_failed = true;
        app.sync_app_log_errors();
        // A later, unrelated edit error appears while the OCR flag is still set.
        app.edit.error = Some("could not place the text".to_owned());
        app.sync_app_log_errors();
        app.flush_app_log();

        let read = AppLogReader::new(&dir).read(&ReadOptions::with_limit(1000));
        let edit = read
            .records
            .iter()
            .filter(|record| {
                record.level == Level::Error && record.area == crate::app_log::Area::Edit
            })
            .count();
        let ocr = read
            .records
            .iter()
            .filter(|record| {
                record.level == Level::Error && record.area == crate::app_log::Area::Ocr
            })
            .count();
        assert_eq!(ocr, 1, "the OCR failure is logged once");
        assert_eq!(
            edit, 1,
            "the later generic edit error keeps the Edit identity"
        );
        drop(app);
    }
}
