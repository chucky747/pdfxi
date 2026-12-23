//! Local notifications (A-02): a bounded on-disk list of real app events.
//!
//! Every entry is written by an action that actually happened (open, save,
//! export, signature request, returned signed copy, print completion). The
//! list is a tab-separated file under the PDFXI configuration directory; a
//! missing or corrupt file loads empty. A failed write never breaks the action
//! that raised the event: the event stays in memory, the window says so, and the
//! next write tries again.

use std::collections::BTreeSet;
use std::io;
use std::path::PathBuf;

use crate::design::Palette;
use crate::design::typography::TypeRole;
use crate::ui::PdfxiApp;

/// Maximum notifications kept on disk; the oldest are dropped first.
pub(crate) const MAX_NOTIFICATIONS: usize = 100;

/// Shown by the window when the store has no entries.
pub(crate) const EMPTY_MESSAGE: &str = "No notifications yet.";

/// One recorded local event.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Notification {
    /// Monotonic id within the store file.
    pub(crate) id: u64,
    /// Short event title.
    pub(crate) title: String,
    /// Human-readable detail.
    pub(crate) detail: String,
    /// Unix seconds when the event was recorded.
    pub(crate) unix_time: u64,
    /// Whether the user has seen it.
    pub(crate) read: bool,
}

impl Notification {
    /// Recorded time formatted as `YYYY-MM-DD HH:MM UTC`.
    #[must_use]
    pub(crate) fn time_label(&self) -> String {
        format_unix_time(self.unix_time)
    }
}

/// The on-disk notification list plus its file path.
pub(crate) struct NotificationStore {
    /// File the list is saved to and loaded from.
    path: PathBuf,
    /// Notifications in insertion order.
    notifications: Vec<Notification>,
    /// Ids of entries that are not in the file yet.
    unsaved: BTreeSet<u64>,
    /// Whether entries were marked read and the file does not know it yet.
    unsaved_read: bool,
}

impl NotificationStore {
    /// Load the store at `path`.
    ///
    /// A missing, unreadable or corrupt file yields an empty store; this is a
    /// convenience list and never fails an app action. Files holding more than
    /// [`MAX_NOTIFICATIONS`] entries are truncated to the newest ones.
    pub(crate) fn load(path: PathBuf) -> Self {
        let mut notifications = std::fs::read(&path)
            .map(|bytes| parse_notifications(&String::from_utf8_lossy(&bytes)))
            .unwrap_or_default();
        keep_newest(&mut notifications);
        Self {
            path,
            notifications,
            unsaved: BTreeSet::new(),
            unsaved_read: false,
        }
    }

    /// Whether the store holds anything the file does not.
    #[must_use]
    pub(crate) fn has_unsaved(&self) -> bool {
        self.unsaved_read || !self.unsaved.is_empty()
    }

    /// The list to write: what is in the file now, another viewer may have
    /// added to it, plus what only this store knows.
    fn merged(&self) -> io::Result<Vec<Notification>> {
        let mut merged = match std::fs::read(&self.path) {
            Ok(bytes) => parse_notifications(&String::from_utf8_lossy(&bytes)),
            // Without a file this store is all there is.
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(self.notifications.clone());
            }
            Err(error) => return Err(error),
        };
        for own in &self.notifications {
            if self.unsaved.contains(&own.id) {
                let newest = merged.iter().map(|entry| entry.id).max().unwrap_or(0);
                merged.push(Notification {
                    id: own.id.max(newest.saturating_add(1)),
                    ..own.clone()
                });
            } else if own.read
                && let Some(entry) = merged.iter_mut().find(|entry| {
                    (entry.id, entry.unix_time, &entry.title) == (own.id, own.unix_time, &own.title)
                })
            {
                entry.read = true;
            }
        }
        keep_newest(&mut merged);
        Ok(merged)
    }

    /// Write the store, creating the parent directory when needed.
    ///
    /// # Errors
    ///
    /// Returns why the file could not be read or written. The entries stay
    /// unsaved, so the next call tries them again.
    pub(crate) fn save(&mut self) -> io::Result<()> {
        let merged = self.merged()?;
        if let Some(parent) = self
            .path
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
        {
            std::fs::create_dir_all(parent)?;
        }
        let mut text = String::new();
        for notification in &merged {
            text.push_str(&notification.id.to_string());
            text.push('\t');
            text.push_str(&escape_field(&notification.title));
            text.push('\t');
            text.push_str(&escape_field(&notification.detail));
            text.push('\t');
            text.push_str(&notification.unix_time.to_string());
            text.push('\t');
            text.push_str(if notification.read { "read" } else { "unread" });
            text.push('\n');
        }
        let mut temporary = self.path.clone().into_os_string();
        temporary.push(format!(".{}.tmp", std::process::id()));
        let written =
            std::fs::write(&temporary, text).and_then(|()| std::fs::rename(&temporary, &self.path));
        if let Err(error) = written {
            let _ = std::fs::remove_file(&temporary);
            return Err(error);
        }
        self.notifications = merged;
        self.unsaved.clear();
        self.unsaved_read = false;
        Ok(())
    }

    /// Record one unread notification and return its id.
    ///
    /// The store is not written until [`Self::save`] is called.
    pub(crate) fn record(&mut self, title: &str, detail: &str) -> u64 {
        let id = self
            .notifications
            .iter()
            .map(|notification| notification.id)
            .max()
            .unwrap_or(0)
            .saturating_add(1);
        self.notifications.push(Notification {
            id,
            title: title.to_owned(),
            detail: detail.to_owned(),
            unix_time: unix_now(),
            read: false,
        });
        self.unsaved.insert(id);
        keep_newest(&mut self.notifications);
        id
    }

    /// Mark every entry read.
    pub(crate) fn mark_all_read(&mut self) {
        for notification in &mut self.notifications {
            self.unsaved_read |= !notification.read;
            notification.read = true;
        }
    }

    /// Number of unread entries.
    #[must_use]
    pub(crate) fn unread_count(&self) -> usize {
        self.notifications
            .iter()
            .filter(|notification| !notification.read)
            .count()
    }

    /// Every entry, oldest first.
    #[must_use]
    pub(crate) fn all(&self) -> &[Notification] {
        &self.notifications
    }

    /// The per-user store file.
    ///
    /// Windows uses `%APPDATA%\PDFXI\notifications.tsv` (falling back to the
    /// home directory's roaming profile), other systems use
    /// `$XDG_CONFIG_HOME/PDFXI/notifications.tsv` or
    /// `~/.config/PDFXI/notifications.tsv`. The OS temporary directory is the
    /// last resort.
    pub(crate) fn platform_path() -> PathBuf {
        config_root().map_or_else(
            || std::env::temp_dir().join("PDFXI").join("notifications.tsv"),
            |root| root.join("PDFXI").join("notifications.tsv"),
        )
    }
}

/// The platform configuration root, or `None` when the environment exposes none.
#[cfg(windows)]
fn config_root() -> Option<PathBuf> {
    non_empty_env("APPDATA")
        .map(PathBuf::from)
        .or_else(|| crate::settings::home_dir().map(|home| home.join("AppData").join("Roaming")))
}

/// The platform configuration root, or `None` when the environment exposes none.
#[cfg(not(windows))]
fn config_root() -> Option<PathBuf> {
    non_empty_env("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| crate::settings::home_dir().map(|home| home.join(".config")))
}

/// Read an environment variable, treating an empty value as unset.
fn non_empty_env(name: &str) -> Option<String> {
    std::env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(|value| value.to_string_lossy().into_owned())
}

/// State of the Notifications window and its store.
#[derive(Default)]
pub(crate) struct NotificationsUiState {
    /// Whether the window is visible.
    pub(crate) open: bool,
    /// Loaded store.
    pub(crate) store: Option<NotificationStore>,
    /// Store path; tests and captures inject a temporary path.
    pub(crate) path: Option<PathBuf>,
    /// Typed load error, if any.
    pub(crate) error: Option<String>,
}

impl PdfxiApp {
    /// Point the notification store at `path`.
    ///
    /// Capture and test isolation use this; the next use reloads from the new
    /// path. The shipped shell keeps the platform path.
    pub fn set_notifications_path(&mut self, path: PathBuf) {
        self.notifications.path = Some(path);
        self.notifications.store = None;
        self.notifications.error = None;
    }

    /// Write the store and keep the reason when that fails (BUG-201).
    fn save_notifications(&mut self) {
        let saved = match self.notifications.store.as_mut() {
            Some(store) if store.has_unsaved() => store.save(),
            _ => Ok(()),
        };
        self.notifications.error = saved.err().map(|error| {
            format!(
                "Could not save notifications: {error}. They stay here until PDFXI closes. \
                 Mark all read tries again."
            )
        });
    }

    /// Load the store from the active path (platform path when none is set).
    ///
    /// Events that are not in the file yet are saved first, never dropped.
    pub(crate) fn load_notifications(&mut self) {
        if self
            .notifications
            .store
            .as_ref()
            .is_some_and(NotificationStore::has_unsaved)
        {
            self.save_notifications();
            return;
        }
        let path = self
            .notifications
            .path
            .clone()
            .unwrap_or_else(NotificationStore::platform_path);
        self.notifications.path = Some(path.clone());
        self.notifications.store = Some(NotificationStore::load(path));
        self.notifications.error = None;
    }

    /// Toggle the Notifications window. Loading happens on first draw.
    pub(crate) fn toggle_notifications(&mut self) {
        self.notifications.open = !self.notifications.open;
        if self.notifications.open {
            self.load_notifications();
            self.status = "Notifications".to_owned();
        } else {
            self.status = "Notifications closed".to_owned();
        }
    }

    /// Whether the Notifications window is open (harness accessor).
    #[must_use]
    pub fn notifications_open(&self) -> bool {
        self.notifications.open
    }

    /// Number of stored notifications (0 when nothing is loaded).
    #[must_use]
    pub fn notification_count(&self) -> usize {
        self.notifications
            .store
            .as_ref()
            .map_or(0, |store| store.all().len())
    }

    /// Number of unread notifications in the loaded store.
    #[must_use]
    pub fn unread_notification_count(&self) -> usize {
        self.notifications
            .store
            .as_ref()
            .map_or(0, NotificationStore::unread_count)
    }

    /// The empty-list message, when the open window has nothing to show.
    #[must_use]
    pub fn notifications_empty_label(&self) -> Option<&'static str> {
        let empty = self
            .notifications
            .store
            .as_ref()
            .is_none_or(|store| store.all().is_empty());
        (self.notifications.open && empty).then_some(EMPTY_MESSAGE)
    }

    /// Unread count for the title-bar badge, loading the store on first use.
    pub(crate) fn notification_badge_count(&mut self) -> usize {
        if self.notifications.store.is_none() {
            self.load_notifications();
        }
        self.unread_notification_count()
    }

    /// Record a real event and persist it. A failure never breaks the action
    /// that raised the event; the Notifications window shows it.
    pub(crate) fn notify_real_event(&mut self, title: &str, detail: &str) {
        if self.notifications.store.is_none() {
            self.load_notifications();
        }
        if let Some(store) = self.notifications.store.as_mut() {
            store.record(title, detail);
        }
        self.save_notifications();
    }

    /// Draw the Notifications window.
    pub(crate) fn notifications_ui(&mut self, ctx: &egui::Context) {
        if !self.notifications.open {
            return;
        }
        if self.notifications.store.is_none() {
            self.load_notifications();
        }
        // Opening the window clears the unread state once.
        if let Some(store) = self.notifications.store.as_mut()
            && store.unread_count() > 0
        {
            store.mark_all_read();
            self.save_notifications();
        }
        let mut open = true;
        // BUG-071: bound the window to the page and scroll the list.
        let page = super::widgets::page_card_area(ctx);
        let narrow = page.width() < 240.0;
        let window = egui::Window::new(if narrow { "Alerts" } else { "Notifications" })
            .id(egui::Id::new("Notifications"))
            .open(&mut open)
            .resizable(true)
            .default_pos(page.min)
            .default_width(340.0_f32.min(super::widgets::card_window_width(page)))
            .max_width(super::widgets::card_window_width(page))
            .max_height(page.height())
            .constrain_to(page)
            .show(ctx, |ui| {
                ui.set_max_width(ui.available_width());
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                super::widgets::card_scroll(
                    "notifications-body",
                    super::widgets::card_body_height(page, 50.0),
                )
                .show(ui, |ui| {
                    ui.heading("Notifications");
                    if let Some(error) = &self.notifications.error {
                        ui.colored_label(ui.visuals().error_fg_color, error);
                    }
                    let rows: Vec<(String, String, String, bool)> = self
                        .notifications
                        .store
                        .as_ref()
                        .map(|store| {
                            store
                                .all()
                                .iter()
                                .map(|notification| {
                                    (
                                        notification.title.clone(),
                                        notification.detail.clone(),
                                        notification.time_label(),
                                        notification.read,
                                    )
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    if rows.is_empty() {
                        ui.label(EMPTY_MESSAGE);
                    }
                    for (title, detail, time, read) in &rows {
                        ui.label(TypeRole::Body.strong_in(ui, title.as_str()));
                        ui.label(detail);
                        ui.label(
                            egui::RichText::new(time)
                                .font(TypeRole::MonoData.font_id_sized_in(ui, 10.0))
                                .weak(),
                        );
                        if !read {
                            ui.label("unread");
                        }
                        ui.separator();
                    }
                });
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    let palette = Palette::for_mode(self.theme);
                    if super::widgets::shell_button(
                        ui,
                        palette,
                        "Mark all read",
                        crate::design::ButtonKind::Normal,
                    )
                    .clicked()
                        && let Some(store) = self.notifications.store.as_mut()
                    {
                        store.mark_all_read();
                        self.save_notifications();
                    }
                });
            });
        if narrow && let Some(window) = &window {
            super::widgets::accessible_window_name(&window.response, "Notifications");
        }
        if !open {
            self.notifications.open = false;
        }
    }

    /// A path unique to this test app, used by [`Self::new`] so headless runs
    /// never touch the user's real notification file.
    #[cfg(test)]
    pub(crate) fn default_test_notifications_path() -> PathBuf {
        crate::test_scratch::file("notifications.tsv")
    }

    /// As above, for headless viewers made outside this crate's unit tests.
    #[cfg(not(test))]
    pub(crate) fn default_test_notifications_path() -> PathBuf {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir()
            .join("PDFXI")
            .join("notifications-tests")
            .join(format!("{}-{unique}.tsv", std::process::id()))
    }
}

/// Drop the oldest entries over [`MAX_NOTIFICATIONS`].
fn keep_newest(notifications: &mut Vec<Notification>) {
    let excess = notifications.len().saturating_sub(MAX_NOTIFICATIONS);
    notifications.drain(..excess);
}

/// Escape backslashes, tabs and line breaks so one field stays on one row.
fn escape_field(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '\\' => escaped.push_str("\\\\"),
            '\t' => escaped.push_str("\\t"),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            other => escaped.push(other),
        }
    }
    escaped
}

/// Reverse [`escape_field`]; unknown escapes are kept literally.
fn unescape_field(value: &str) -> String {
    let mut unescaped = String::with_capacity(value.len());
    let mut characters = value.chars();
    while let Some(character) = characters.next() {
        if character != '\\' {
            unescaped.push(character);
            continue;
        }
        match characters.next() {
            Some('t') => unescaped.push('\t'),
            Some('n') => unescaped.push('\n'),
            Some('r') => unescaped.push('\r'),
            Some('\\') => unescaped.push('\\'),
            Some(other) => {
                unescaped.push('\\');
                unescaped.push(other);
            }
            None => unescaped.push('\\'),
        }
    }
    unescaped
}

/// Parse a store file, skipping blank and corrupt rows.
fn parse_notifications(text: &str) -> Vec<Notification> {
    let mut notifications = Vec::new();
    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() != 5 {
            continue;
        }
        let (Ok(id), Ok(unix_time)) = (fields[0].parse::<u64>(), fields[3].parse::<u64>()) else {
            continue;
        };
        let read = match fields[4] {
            "read" => true,
            "unread" => false,
            _ => continue,
        };
        notifications.push(Notification {
            id,
            title: unescape_field(fields[1]),
            detail: unescape_field(fields[2]),
            unix_time,
            read,
        });
    }
    notifications
}

/// Current Unix seconds, or 0 when the clock is before the epoch.
fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs())
}

/// Format Unix seconds as `YYYY-MM-DD HH:MM UTC`.
fn format_unix_time(unix: u64) -> String {
    let days = (unix / 86_400) as i64;
    let seconds = unix % 86_400;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02} UTC",
        seconds / 3600,
        (seconds % 3600) / 60
    )
}

/// Convert days since 1970-01-01 to a civil date (Howard Hinnant's algorithm).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = month_prime + if month_prime < 10 { 3 } else { -9 };
    (year + i64::from(month <= 2), month as u32, day as u32)
}

/// A path in a private folder for unit tests.
#[cfg(test)]
fn temp_path(tag: &str) -> PathBuf {
    crate::test_scratch::file(format!("{tag}.tsv"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_save_load_round_trip_keeps_unread_count() {
        let path = temp_path("roundtrip");
        let mut store = NotificationStore::load(path.clone());
        let first = store.record("Document opened", "report.pdf");
        let second = store.record("Document saved", "report.pdf");
        assert_eq!((first, second), (1, 2));
        assert_eq!(store.unread_count(), 2);
        store.save().expect("save");

        let loaded = NotificationStore::load(path.clone());
        assert_eq!(loaded.all().len(), 2);
        assert_eq!(loaded.unread_count(), 2);
        assert_eq!(loaded.all()[0].title, "Document opened");
        assert_eq!(loaded.all()[0].detail, "report.pdf");
        assert!(!loaded.all()[0].read);
        assert!(loaded.all()[0].unix_time > 0);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn mark_all_read_persists() {
        let path = temp_path("read");
        let mut store = NotificationStore::load(path.clone());
        store.record("Document opened", "a.pdf");
        store.record("Export finished", "a.txt");
        store.mark_all_read();
        store.save().expect("save");

        let loaded = NotificationStore::load(path.clone());
        assert_eq!(loaded.unread_count(), 0);
        assert!(loaded.all().iter().all(|notification| notification.read));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn the_cap_drops_the_oldest_entries() {
        let path = temp_path("cap");
        let mut store = NotificationStore::load(path.clone());
        for index in 0..(MAX_NOTIFICATIONS + 5) {
            store.record("Event", &format!("item {index}"));
        }
        assert_eq!(store.all().len(), MAX_NOTIFICATIONS);
        assert_eq!(store.all()[0].detail, "item 5");
        assert_eq!(
            store.all()[MAX_NOTIFICATIONS - 1].detail,
            format!("item {}", MAX_NOTIFICATIONS + 4)
        );
        store.save().expect("save");
        let loaded = NotificationStore::load(path.clone());
        assert_eq!(loaded.all().len(), MAX_NOTIFICATIONS);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn escaping_round_trips_tabs_newlines_and_backslashes() {
        let path = temp_path("escape");
        let mut store = NotificationStore::load(path.clone());
        store.record("Tab\there", "line one\nline two\\end");
        store.save().expect("save");

        let loaded = NotificationStore::load(path.clone());
        assert_eq!(loaded.all()[0].title, "Tab\there");
        assert_eq!(loaded.all()[0].detail, "line one\nline two\\end");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_corrupt_file_loads_empty() {
        let path = temp_path("corrupt");
        std::fs::write(&path, "not-a-number\t\t\t\t\n\u{0}\u{0}\n1\tok\tbad\n")
            .expect("write a corrupt store");
        let store = NotificationStore::load(path.clone());
        assert!(store.all().is_empty());
        assert_eq!(store.unread_count(), 0);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn opening_a_real_fixture_records_document_opened() {
        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/realworld/microsoft-excel-2019-sample.pdf");
        let path = temp_path("open");
        let mut app = PdfxiApp::new();
        app.set_notifications_path(path.clone());
        app.open_document(&fixture);

        let loaded = NotificationStore::load(path.clone());
        let opened = loaded
            .all()
            .iter()
            .find(|notification| notification.title == "Document opened")
            .expect("opening a document records a notification");
        assert!(opened.detail.contains("microsoft-excel-2019-sample"));
        assert!(!opened.read);
        let _ = std::fs::remove_file(&path);
    }
}
