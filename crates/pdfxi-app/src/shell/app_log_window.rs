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

use crate::app_log::{AppLogReader, AppLogRecord, DEFAULT_READ_LIMIT, Level, ReadOptions};
use crate::ui::{AppCommand, PdfxiApp};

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
    /// When an asynchronous Clear should be followed by a reload.
    ///
    /// The UI thread never waits for the writer; the window refreshes after a
    /// short delay so the cleared files are visible without a blocking ack.
    pub(crate) refresh_after: Option<std::time::Instant>,
    /// Whether the delayed reload already asked for one repaint.
    pub(crate) refresh_repaint_scheduled: bool,
}

impl PdfxiApp {
    /// Open the App log window and load the newest rows.
    pub(crate) fn open_app_log(&mut self) {
        self.app_log_ui.open = true;
        self.app_log_ui.clear_pending = false;
        self.app_log_ui.refresh_after = None;
        self.app_log_ui.refresh_repaint_scheduled = false;
        self.refresh_app_log();
        self.status = "App log".to_owned();
    }

    /// Close the App log window.
    pub(crate) fn close_app_log(&mut self) {
        self.app_log_ui.open = false;
        self.app_log_ui.clear_pending = false;
        self.app_log_ui.refresh_after = None;
        self.app_log_ui.refresh_repaint_scheduled = false;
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
        self.app_log_ui.rows = self
            .app_log_ui
            .loaded
            .iter()
            .filter(|record| {
                self.app_log_ui
                    .level
                    .is_none_or(|level| record.level == level)
                    && (search.is_empty() || record.message.to_lowercase().contains(&search))
            })
            .take(DEFAULT_READ_LIMIT)
            .cloned()
            .collect();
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
            self.status = "Could not open the app log folder".to_owned();
            self.note_failure(crate::app_log::FailureEvent::AppFailed);
            return;
        }
        if self.reveal_path(&directory) {
            self.status = "Opened the app log folder".to_owned();
        } else {
            self.status = "Could not open the app log folder".to_owned();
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

    /// Delete both log files without waiting, then reload on a later frame.
    ///
    /// A full writer channel reports the failure immediately and is also
    /// written as a fixed `App action failed` event by the dispatcher.
    pub(crate) fn app_log_clear_confirm(&mut self) {
        self.app_log_ui.clear_pending = false;
        if self.app_log.request_clear() {
            self.app_log_ui.loaded.clear();
            self.app_log_ui.rows.clear();
            self.app_log_ui.selected.clear();
            self.app_log_ui.notice = None;
            self.app_log_ui.refresh_after =
                Some(std::time::Instant::now() + std::time::Duration::from_millis(50));
            self.app_log_ui.refresh_repaint_scheduled = false;
            self.status = "App log cleared".to_owned();
        } else {
            self.app_log_ui.notice = Some("The app log could not be cleared".to_owned());
            self.status = "The app log could not be cleared".to_owned();
            self.note_failure(crate::app_log::FailureEvent::AppFailed);
        }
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
        if let Some(at) = self.app_log_ui.refresh_after {
            let now = std::time::Instant::now();
            if now >= at {
                self.app_log_ui.refresh_after = None;
                self.app_log_ui.refresh_repaint_scheduled = false;
                self.refresh_app_log();
            } else if !self.app_log_ui.refresh_repaint_scheduled {
                self.app_log_ui.refresh_repaint_scheduled = true;
                ctx.request_repaint_after(at - now);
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
                // The footer is one row on a wide page and two on the narrow
                // assistant+tools page. Reserving its real height leaves the
                // first filter row fully inside the body instead of half cut.
                let footer_space = if self.app_log_ui.clear_pending {
                    100.0
                } else if narrow {
                    84.0
                } else {
                    50.0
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

                    if narrow && ui.button("Open folder").clicked() {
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
                    if narrow {
                        // A five-column grid needs ~280 points. The narrow page
                        // has ~150, so each row becomes one wrapped line: no
                        // horizontal clipping and no window wider than the page.
                        for row in &rows {
                            let color = level_color(row.level, &palette, ui);
                            let text =
                                format!("{} {} {}", row.time, level_badge(row.level), row.message);
                            let label = ui.add(
                                egui::Label::new(egui::RichText::new(text).small().color(color))
                                    .wrap()
                                    .sense(egui::Sense::click()),
                            );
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
                            .spacing([14.0, 6.0])
                            .show(ui, |ui| {
                                for heading in ["Time", "Level", "Area", "Message", "Action"] {
                                    ui.label(egui::RichText::new(heading).strong().small());
                                }
                                ui.end_row();
                                for row in &rows {
                                    let is_selected = self.app_log_ui.selected.contains(&row.index);
                                    let color = level_color(row.level, &palette, ui);
                                    let time = ui
                                        .selectable_label(is_selected, &row.time)
                                        .on_hover_text("Local time; the file and Copy use UTC");
                                    let level = ui.selectable_label(
                                        is_selected,
                                        egui::RichText::new(level_badge(row.level))
                                            .small()
                                            .strong()
                                            .color(color),
                                    );
                                    let area = ui.selectable_label(is_selected, &row.area);
                                    let message = ui.selectable_label(is_selected, &row.message);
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
                ui.horizontal_wrapped(|ui| {
                    if !narrow && ui.button("Open folder").clicked() {
                        self.dispatch(AppCommand::AppLogOpenFolder, Some(ui.ctx()));
                    }
                    let refresh = if narrow { "Reload" } else { "Refresh" };
                    let refresh_button = ui.button(refresh);
                    if narrow {
                        super::widgets::accessible_name(&refresh_button, "Refresh");
                    }
                    if refresh_button.clicked() {
                        self.dispatch(AppCommand::AppLogRefresh, Some(ui.ctx()));
                    }
                    if ui.button("Copy").clicked() {
                        self.dispatch(AppCommand::AppLogCopy, Some(ui.ctx()));
                    }
                    if ui.button("Close").clicked() {
                        self.dispatch(AppCommand::CloseAppLog, Some(ui.ctx()));
                    }
                    let clear = egui::Button::new(
                        egui::RichText::new("Clear").color(palette.accent).strong(),
                    )
                    .fill(palette.accent_soft)
                    .stroke(egui::Stroke::new(1.0_f32, palette.accent_border));
                    if ui.add(clear).clicked() {
                        self.dispatch(AppCommand::AppLogClearRequest, Some(ui.ctx()));
                    }
                });
                if self.app_log_ui.clear_pending {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            "Clear the app log? This removes both log files and cannot be undone.",
                        );
                        if ui.button("Clear the log").clicked() {
                            self.dispatch(AppCommand::AppLogClearConfirm, Some(ui.ctx()));
                        }
                        if ui.button("Keep the log").clicked() {
                            self.dispatch(AppCommand::AppLogClearCancel, Some(ui.ctx()));
                        }
                    });
                }
            });
        if !open {
            self.close_app_log();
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

/// Short badge text for a level.
fn level_badge(level: Level) -> &'static str {
    match level {
        Level::Error => "ERROR",
        Level::Warn => "WARN",
        Level::Info => "INFO",
    }
}

/// Badge colour: accent red for errors, the theme warning colour for warnings
/// and muted text for information.
fn level_color(level: Level, palette: &crate::design::Palette, ui: &egui::Ui) -> egui::Color32 {
    match level {
        Level::Error => palette.accent,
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
    use std::sync::atomic::{AtomicU32, Ordering};

    fn temp_dir(tag: &str) -> PathBuf {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp/app-log-window")
            .join(format!("{}-{tag}-{unique}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create the log directory");
        dir
    }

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
        let _ = std::fs::remove_dir_all(&dir);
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
        let _ = std::fs::remove_dir_all(&dir);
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
            let _ = std::fs::remove_dir_all(&dir);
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
        let _ = std::fs::remove_dir_all(&dir);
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
        let _ = std::fs::remove_dir_all(&dir);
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
        harness.run();
        assert_eq!(
            harness.state().app_log_row_count(),
            0,
            "confirmed clear wins"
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
}
