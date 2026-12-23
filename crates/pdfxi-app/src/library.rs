//! Local PDF library, persisted recents, and stars.
//!
//! This module is window-free: it reads the library folder, sums storage, and
//! persists recents/stars in `library.toml` next to `settings.toml`. The shell
//! draws it, but every rule (dedupe, cap, missing detection, atomic save) is
//! testable without a window.

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread::JoinHandle;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// File name used inside the per-user configuration directory.
pub const LIBRARY_FILE_NAME: &str = "library.toml";

/// Maximum number of recent documents kept.
pub const MAX_RECENT: usize = 20;

/// One recently opened document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentEntry {
    /// Absolute path of the document.
    pub path: PathBuf,
    /// Display title captured when it was opened.
    pub title: String,
    /// RFC 3339 timestamp of the last open.
    pub last_opened: String,
    /// Page, counted from one, that was showing when the document was closed;
    /// zero when that is not known.
    pub last_page: usize,
}

impl RecentEntry {
    /// Whether the document file no longer exists.
    #[must_use]
    pub fn is_missing(&self) -> bool {
        !self.path.is_file()
    }
}

/// Persisted library data.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LibraryData {
    /// Recent documents, newest first.
    pub recent: Vec<RecentEntry>,
    /// Starred document paths.
    pub starred: BTreeSet<PathBuf>,
}

/// One PDF found in the library folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryEntry {
    /// Absolute path.
    pub path: PathBuf,
    /// File stem used as the display title.
    pub title: String,
    /// Last modification time, when the platform reports one.
    pub modified: Option<SystemTime>,
}

/// Error returned when library data cannot be written.
#[derive(Debug, thiserror::Error)]
pub enum LibraryError {
    /// The configuration directory could not be created.
    #[error("could not create the library directory: {0}")]
    CreateDir(#[source] io::Error),
    /// The temporary file could not be written.
    #[error("could not write the library file: {0}")]
    Write(#[source] io::Error),
    /// The temporary file could not replace the destination.
    #[error("could not replace the library file: {0}")]
    Rename(#[source] io::Error),
    /// The data could not be serialized.
    #[error("could not serialize library data: {0}")]
    Serialize(#[source] toml::ser::Error),
}

/// The in-memory library with its optional persistence path.
#[derive(Debug, Clone)]
pub struct Library {
    data: LibraryData,
    path: Option<PathBuf>,
}

impl Default for Library {
    /// An empty library with no persistence path.
    fn default() -> Self {
        Self::new(None)
    }
}

impl Library {
    /// Load the library from `path`, or start empty without persistence.
    ///
    /// A missing or corrupt file yields empty recents and stars.
    #[must_use]
    pub fn new(path: Option<PathBuf>) -> Self {
        let data = path.as_deref().map(load_data).unwrap_or_default();
        Self { data, path }
    }

    /// The default per-user `library.toml` path.
    #[must_use]
    pub fn default_path() -> Option<PathBuf> {
        crate::settings::default_path().map(|path| path.with_file_name(LIBRARY_FILE_NAME))
    }

    /// Borrow the persisted data.
    #[must_use]
    pub fn data(&self) -> &LibraryData {
        &self.data
    }

    /// Recent documents, newest first.
    #[must_use]
    pub fn recent(&self) -> &[RecentEntry] {
        &self.data.recent
    }

    /// Starred paths.
    #[must_use]
    pub fn starred(&self) -> &BTreeSet<PathBuf> {
        &self.data.starred
    }

    /// Whether `path` is starred.
    #[must_use]
    pub fn is_starred(&self, path: &Path) -> bool {
        self.data.starred.contains(&normalize_key(path))
    }

    /// Record a document open, moving it to the front and capping the list.
    ///
    /// `page` zero keeps the page that is already stored for the document.
    pub fn record_open(&mut self, path: &Path, title: &str, page: usize) {
        let key = normalize_key(path);
        let page = match self.data.recent.iter().find(|entry| entry.path == key) {
            Some(entry) if page == 0 => entry.last_page,
            _ => page,
        };
        self.data.recent.retain(|entry| entry.path != key);
        self.data.recent.insert(
            0,
            RecentEntry {
                path: key,
                title: title.to_owned(),
                last_opened: now_rfc3339(),
                last_page: page,
            },
        );
        self.data.recent.truncate(MAX_RECENT);
        let _ = self.save();
    }

    /// Toggle a star and return the new state.
    ///
    /// # Errors
    ///
    /// Returns why the library could not be saved; the star is then unchanged.
    pub fn toggle_star(&mut self, path: &Path) -> Result<bool, LibraryError> {
        let key = normalize_key(path);
        self.change(|data| {
            let starred = !data.starred.remove(&key);
            if starred {
                data.starred.insert(key);
            }
            starred
        })
    }

    /// Remove a recent entry by path.
    ///
    /// # Errors
    ///
    /// Returns why the library could not be saved; the entry then stays.
    pub fn remove_recent(&mut self, path: &Path) -> Result<(), LibraryError> {
        let key = normalize_key(path);
        self.change(|data| data.recent.retain(|entry| entry.path != key))
    }

    /// Make one change that only counts when it could be saved (BUG-178).
    fn change<T>(&mut self, edit: impl FnOnce(&mut LibraryData) -> T) -> Result<T, LibraryError> {
        let before = self.data.clone();
        let outcome = edit(&mut self.data);
        if let Err(error) = self.save() {
            self.data = before;
            return Err(error);
        }
        Ok(outcome)
    }

    /// Store the page, counted from one, of an already recent document.
    ///
    /// The file is written only when the page changed. A failed write is not
    /// reported: the page is a hint, and closing a document must not fail.
    pub fn set_last_page(&mut self, path: &Path, page: usize) {
        let key = normalize_key(path);
        if let Some(entry) = self.data.recent.iter_mut().find(|entry| entry.path == key)
            && entry.last_page != page
        {
            entry.last_page = page;
            let _ = self.save();
        }
    }

    /// Whether the library has a persistence path.
    #[must_use]
    pub fn is_persistent(&self) -> bool {
        self.path.is_some()
    }

    /// Write the current data atomically.
    pub fn save(&self) -> Result<(), LibraryError> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(LibraryError::CreateDir)?;
        }
        let text = toml::to_string(&self.data).map_err(LibraryError::Serialize)?;
        let temporary = path.with_extension("toml.tmp");
        fs::write(&temporary, text).map_err(LibraryError::Write)?;
        if let Err(error) = fs::rename(&temporary, path) {
            let _ = fs::remove_file(&temporary);
            return Err(LibraryError::Rename(error));
        }
        Ok(())
    }
}

/// Load library data, falling back to empty on any error.
fn load_data(path: &Path) -> LibraryData {
    match fs::read_to_string(path) {
        Ok(text) => toml::from_str(&text).unwrap_or_default(),
        Err(_) => LibraryData::default(),
    }
}

/// Normalize a path for comparison without requiring the file to exist.
fn normalize_key(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// List the `*.pdf` files directly inside `root`, newest first.
///
/// The listing is non-recursive. It takes regular files only: a folder named
/// `Archive.pdf` is no document, and links are left out as in the storage scan.
pub fn list_pdfs(root: &Path) -> io::Result<Vec<LibraryEntry>> {
    let mut entries = Vec::new();
    for entry in fs::read_dir(root)? {
        let Ok(entry) = entry else {
            continue;
        };
        let path = entry.path();
        if !is_pdf_path(&path) {
            continue;
        }
        // Describes a link itself, not its target.
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        if !metadata.is_file() || is_link_or_reparse(&metadata) {
            continue;
        }
        let modified = metadata.modified().ok();
        let title = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("Untitled")
            .to_owned();
        entries.push(LibraryEntry {
            path,
            title,
            modified,
        });
    }
    entries.sort_by(|left, right| {
        right
            .modified
            .cmp(&left.modified)
            .then_with(|| left.title.cmp(&right.title))
    });
    Ok(entries)
}

/// Whether a path carries a `.pdf` extension, ignoring ASCII case.
#[must_use]
pub fn is_pdf_path(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("pdf"))
}

/// Most filesystem entries one storage scan will visit.
///
/// The walk is depth-bounded; this budget also bounds a very wide tree, so a
/// hostile or enormous library cannot keep the background scan alive forever.
pub const MAX_STORAGE_ENTRIES: usize = 200_000;

/// Whether `metadata` describes a symlink or a Windows reparse point.
///
/// A directory junction is a reparse point that `FileType::is_symlink` does not
/// report on every Rust release. Following one can leave the library folder and
/// double-count the same PDF, so a scan never follows either kind.
fn is_link_or_reparse(metadata: &fs::Metadata) -> bool {
    if metadata.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // FILE_ATTRIBUTE_REPARSE_POINT. `FileType::is_symlink` already reports
        // the directory junction on this toolchain; this explicit check keeps
        // the edge covered if a future release changes that classification.
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Sum the sizes of the PDF files under `root`, stopping when `cancel` is set.
///
/// The meter is recursive: it counts `.pdf` files in subfolders, while the
/// Files list is the shallow, top-folder-only listing. Non-PDF files and the
/// shared folder are not included (BUG-076 review). The walk is depth-bounded
/// to 16 levels and [`MAX_STORAGE_ENTRIES`] entries; a cancelled scan reports
/// `None` instead of a stale total.
#[must_use]
pub fn storage_used_cancellable(root: &Path, cancel: &AtomicBool) -> Option<u64> {
    storage_used_with_budget(root, cancel, MAX_STORAGE_ENTRIES)
}

/// [`storage_used_cancellable`] with an explicit entry budget, so a test can
/// prove the limit returns a partial total instead of walking forever.
fn storage_used_with_budget(root: &Path, cancel: &AtomicBool, budget: usize) -> Option<u64> {
    let mut total = 0;
    let mut budget = budget;
    let completed = walk_storage(root, 0, &mut total, &mut budget, cancel);
    (completed && !cancel.load(Ordering::Relaxed)).then_some(total)
}

/// One bounded directory walk; `false` means the scan was cancelled.
fn walk_storage(
    directory: &Path,
    depth: usize,
    total: &mut u64,
    budget: &mut usize,
    cancel: &AtomicBool,
) -> bool {
    if depth > 16 {
        return true;
    }
    let Ok(entries) = fs::read_dir(directory) else {
        return true;
    };
    for entry in entries.flatten() {
        if cancel.load(Ordering::Relaxed) {
            return false;
        }
        if *budget == 0 {
            // Bounded: return the partial total rather than walking a
            // hostile tree without limit.
            return true;
        }
        *budget -= 1;
        let Ok(metadata) = fs::symlink_metadata(entry.path()) else {
            continue;
        };
        if is_link_or_reparse(&metadata) {
            continue;
        }
        if metadata.is_dir() {
            if !walk_storage(&entry.path(), depth + 1, total, budget, cancel) {
                return false;
            }
        } else if metadata.is_file() && is_pdf_path(&entry.path()) {
            *total = total.saturating_add(metadata.len());
        }
    }
    true
}

/// Sum the sizes of the PDF files under `root`, bounded and skipping links.
///
/// A synchronous convenience wrapper around [`storage_used_cancellable`] for
/// tests and headless callers. The viewer starts the scan on a worker through
/// [`spawn_storage_scan`] so a large library never blocks a frame.
#[must_use]
pub fn storage_used(root: &Path) -> u64 {
    static NEVER_CANCEL: AtomicBool = AtomicBool::new(false);
    storage_used_cancellable(root, &NEVER_CANCEL).unwrap_or(0)
}

/// A function that measures one library folder, honouring a cancel flag.
///
/// The viewer injects a slow scanner in tests; production uses
/// [`default_storage_scanner`].
pub type StorageScanner = Arc<dyn Fn(&Path, &AtomicBool) -> Option<u64> + Send + Sync>;

/// The production scanner: the bounded recursive PDF walk.
#[must_use]
pub fn default_storage_scanner() -> StorageScanner {
    Arc::new(storage_used_cancellable)
}

/// One in-flight background storage scan.
///
/// Dropping the job sets the cancel flag; the worker checks it between entries.
pub struct StorageScanJob {
    /// Folder this scan measures.
    root: PathBuf,
    /// Result channel from the worker.
    receiver: Receiver<u64>,
    /// Cooperative stop flag.
    cancel: Arc<AtomicBool>,
    /// The worker, kept so the caller can tell a cancelled job from a running
    /// one.
    handle: Option<JoinHandle<()>>,
}

impl StorageScanJob {
    /// The folder this scan measures.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Take a finished result without blocking.
    pub fn try_recv(&self) -> Result<u64, TryRecvError> {
        self.receiver.try_recv()
    }

    /// Whether the worker thread has exited.
    #[must_use]
    pub fn is_finished(&self) -> bool {
        self.handle
            .as_ref()
            .is_some_and(std::thread::JoinHandle::is_finished)
    }
}

impl Drop for StorageScanJob {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

/// Start one background storage scan and wake the UI when it reports.
///
/// `notify` is called after the worker sends a result or observes a
/// cancellation, so the shell can `request_repaint` instead of polling. At most
/// one job exists at a time because the caller keeps it until it reports or its
/// thread exits.
pub fn spawn_storage_scan(
    root: PathBuf,
    notify: Box<dyn Fn() + Send>,
    scanner: StorageScanner,
) -> Option<StorageScanJob> {
    let (sender, receiver) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let worker_cancel = Arc::clone(&cancel);
    let job_root = root.clone();
    let spawned = std::thread::Builder::new()
        .name("pdfxi-library-storage".to_owned())
        .spawn(move || {
            let total = scanner(&root, &worker_cancel);
            if !worker_cancel.load(Ordering::Relaxed)
                && let Some(total) = total
            {
                let _ = sender.send(total);
            }
            notify();
        });
    match spawned {
        Ok(handle) => Some(StorageScanJob {
            root: job_root,
            receiver,
            cancel,
            handle: Some(handle),
        }),
        Err(_) => None,
    }
}

/// Format a byte count as MB or GB for the storage meter.
#[must_use]
pub fn format_bytes(bytes: u64) -> String {
    const MB: u64 = 1024 * 1024;
    const GB: u64 = 1024 * MB;
    if bytes >= GB {
        format!("{:.1} GB", bytes as f64 / GB as f64)
    } else {
        format!("{:.1} MB", bytes as f64 / MB as f64)
    }
}

/// Avatar initials: first letters of up to two words, fallback `P`.
#[must_use]
pub fn initials(name: &str) -> String {
    let mut initials: String = name
        .split_whitespace()
        .filter_map(|word| word.chars().next())
        .take(2)
        .flat_map(char::to_uppercase)
        .collect();
    if initials.is_empty() {
        initials.push('P');
    }
    initials
}

/// Current UTC time as an RFC 3339 timestamp.
fn now_rfc3339() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    rfc3339_from_unix(seconds)
}

/// Convert Unix seconds to an RFC 3339 UTC timestamp.
fn rfc3339_from_unix(seconds: u64) -> String {
    let days = (seconds / 86_400) as i64;
    let day_seconds = seconds % 86_400;
    let (year, month, day) = civil_from_days(days);
    let hour = day_seconds / 3_600;
    let minute = (day_seconds % 3_600) / 60;
    let second = day_seconds % 60;
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// Convert days since 1970-01-01 to a civil date (Howard Hinnant's algorithm).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { year + 1 } else { year };
    (year, month as u32, day as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    fn temp_dir(tag: &str) -> PathBuf {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "pdfxi-library-{}-{tag}-{unique}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create the temporary library directory");
        dir
    }

    #[test]
    fn recents_dedupe_move_to_front_and_cap() {
        let mut library = Library::new(None);
        for index in 0..25 {
            library.record_open(
                Path::new(&format!("doc-{index}.pdf")),
                &format!("Doc {index}"),
                index,
            );
        }
        assert_eq!(library.recent().len(), MAX_RECENT);
        assert_eq!(library.recent()[0].title, "Doc 24");

        library.record_open(Path::new("doc-10.pdf"), "Doc 10 again", 3);
        assert_eq!(library.recent().len(), MAX_RECENT);
        assert_eq!(library.recent()[0].title, "Doc 10 again");
        assert_eq!(
            library
                .recent()
                .iter()
                .filter(|entry| entry.path == Path::new("doc-10.pdf"))
                .count(),
            1,
            "the opened document appears exactly once"
        );
    }

    #[test]
    fn missing_recent_entry_is_marked() {
        let mut library = Library::new(None);
        let missing = Path::new("definitely-not-there.pdf");
        library.record_open(missing, "Missing", 0);
        assert!(library.recent()[0].is_missing());
    }

    #[test]
    fn stars_round_trip_through_the_file() {
        let dir = temp_dir("stars");
        let path = dir.join("library.toml");
        let document = dir.join("starred.pdf");
        fs::write(&document, b"pdf").expect("write a placeholder document");

        let mut library = Library::new(Some(path.clone()));
        assert!(library.toggle_star(&document).expect("saved"));
        assert!(library.is_starred(&document));
        let loaded = Library::new(Some(path.clone()));
        assert!(loaded.is_starred(&document), "stars persist");

        let mut loaded = loaded;
        assert!(!loaded.toggle_star(&document).expect("saved"));
        let reloaded = Library::new(Some(path));
        assert!(!reloaded.is_starred(&document), "unstar persists");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_library_falls_back_to_empty() {
        let dir = temp_dir("corrupt");
        let path = dir.join("library.toml");
        fs::write(&path, b"\x00not = [valid").expect("write a corrupt library");
        let library = Library::new(Some(path));
        assert!(library.recent().is_empty());
        assert!(library.starred().is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    /// BUG-076 review: the meter promised the size of the PDFs, so non-PDF
    /// files must not be counted. It also walks subfolders.
    #[test]
    fn storage_sum_counts_only_pdf_files() {
        let dir = temp_dir("storage");
        fs::write(dir.join("a.pdf"), vec![0u8; 100]).expect("write a");
        fs::write(dir.join("b.pdf"), vec![0u8; 200]).expect("write b");
        fs::write(dir.join("notes.txt"), vec![0u8; 50]).expect("write notes");
        let nested = dir.join("nested");
        fs::create_dir_all(&nested).expect("create nested");
        fs::write(nested.join("c.pdf"), vec![0u8; 300]).expect("write c");
        fs::write(nested.join("image.png"), vec![0u8; 70]).expect("write png");
        assert_eq!(storage_used(&dir), 600);
        let _ = fs::remove_dir_all(&dir);
    }

    /// BUG-115: an uppercase `.PDF` is a PDF in both the shallow Files listing
    /// and the recursive storage total. The extension check is ASCII
    /// case-insensitive, so this pins that it stays that way.
    #[test]
    fn storage_and_listing_accept_an_uppercase_pdf_extension() {
        let dir = temp_dir("uppercase");
        fs::write(dir.join("REPORT.PDF"), vec![0u8; 11]).expect("write uppercase PDF");
        fs::write(dir.join("Notes.Pdf"), vec![0u8; 22]).expect("write mixed-case PDF");
        fs::write(dir.join("readme.txt"), vec![0u8; 100]).expect("write text");
        assert_eq!(storage_used(&dir), 33);

        let titles: Vec<String> = list_pdfs(&dir)
            .expect("list the library")
            .into_iter()
            .map(|entry| entry.title)
            .collect();
        assert_eq!(titles.len(), 2, "both PDF spellings are listed: {titles:?}");
        let _ = fs::remove_dir_all(&dir);
    }

    /// BUG-159: the extension alone made a folder look like a document.
    #[test]
    fn a_folder_named_like_a_pdf_is_not_listed() {
        let dir = temp_dir("folder-pdf");
        fs::create_dir(dir.join("Archive.pdf")).expect("folder");
        fs::write(dir.join("one.pdf"), b"x").expect("write one");
        fs::write(dir.join("two.PDF"), b"x").expect("write two");
        let mut titles: Vec<String> = list_pdfs(&dir)
            .expect("list")
            .into_iter()
            .map(|entry| entry.title)
            .collect();
        titles.sort();
        assert_eq!(titles, ["one", "two"]);
        let _ = fs::remove_dir_all(&dir);
    }

    /// BUG-115: a directory junction (or symlink) can point outside the library.
    /// The walk must not follow it, or it would count the same PDF twice and
    /// expose files the library folder does not contain.
    #[test]
    fn storage_does_not_follow_a_link_or_junction_out_of_the_library() {
        let dir = temp_dir("links");
        let outside = temp_dir("links-outside");
        fs::write(dir.join("inside.pdf"), vec![0u8; 100]).expect("write inside PDF");
        fs::write(outside.join("outside.pdf"), vec![0u8; 200]).expect("write outside PDF");

        #[cfg(windows)]
        {
            let status = std::process::Command::new("cmd")
                .arg("/C")
                .arg("mklink")
                .arg("/J")
                .arg(dir.join("junction"))
                .arg(&outside)
                .status()
                .expect("run mklink");
            assert!(status.success(), "create the directory junction");
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink(&outside, dir.join("link")).expect("create the symlink");
        #[cfg(not(any(windows, unix)))]
        return;

        assert_eq!(
            storage_used(&dir),
            100,
            "only the PDF inside the library counts"
        );
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&outside);
    }

    /// BUG-115 review: the entry budget and the depth limit are bounds, not
    /// hangs. Both return the partial total they measured, and the bounded walk
    /// returns promptly. The viewer runs this walk on the storage worker
    /// (`ui::tests::storage_scan_runs_off_the_ui_thread_in_one_job` proves the
    /// frame never blocks on it).
    #[test]
    fn storage_walk_is_bounded_by_its_entry_budget_and_depth() {
        use std::time::{Duration, Instant};

        // Entry budget: five 10-byte PDFs, a budget of three entries.
        let dir = temp_dir("budget");
        for index in 0..5 {
            fs::write(dir.join(format!("{index}.pdf")), vec![0u8; 10]).expect("write a PDF");
        }
        let cancel = AtomicBool::new(false);
        let started = Instant::now();
        let partial = storage_used_with_budget(&dir, &cancel, 3);
        let elapsed = started.elapsed();
        assert_eq!(partial, Some(30), "three of five files fit the budget");
        assert!(
            partial.unwrap() < storage_used(&dir),
            "the budget must stop before the full total"
        );
        assert!(
            elapsed < Duration::from_secs(1),
            "the bounded walk took {elapsed:?}"
        );

        // Depth: a PDF at depth 16 is counted; one below the limit is not.
        let deep = temp_dir("budget-depth");
        fs::write(deep.join("shallow.pdf"), vec![0u8; 7]).expect("write shallow");
        let mut cursor = deep.clone();
        for level in 0..18 {
            cursor = cursor.join(format!("d{level}"));
            fs::create_dir_all(&cursor).expect("create a level");
            if level == 15 {
                fs::write(cursor.join("edge.pdf"), vec![0u8; 5]).expect("write at depth 16");
            }
        }
        fs::write(cursor.join("deep.pdf"), vec![0u8; 9]).expect("write below the depth limit");
        assert_eq!(
            storage_used(&deep),
            7 + 5,
            "the depth-16 folder counts and the deeper one is skipped"
        );
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&deep);
    }

    /// BUG-115: a cancelled scan reports nothing instead of a partial total.
    #[test]
    fn storage_scan_reports_nothing_when_cancelled() {
        let cancel = AtomicBool::new(true);
        assert_eq!(
            storage_used_cancellable(Path::new("."), &cancel),
            None,
            "a cancelled walk must not claim a total"
        );
    }

    /// BUG-115: dropping a job asks its worker to stop and still wakes the UI.
    #[test]
    fn storage_job_cancels_and_notifies_when_dropped() {
        use std::sync::atomic::AtomicUsize;
        use std::time::{Duration, Instant};

        let observed = Arc::new(AtomicBool::new(false));
        let notified = Arc::new(AtomicUsize::new(0));
        let worker_observed = Arc::clone(&observed);
        let scanner: StorageScanner = Arc::new(move |_root, cancel| {
            for _ in 0..400 {
                if cancel.load(Ordering::Relaxed) {
                    worker_observed.store(true, Ordering::SeqCst);
                    return None;
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            Some(7)
        });
        let worker_notified = Arc::clone(&notified);
        let job = spawn_storage_scan(
            PathBuf::from("."),
            Box::new(move || {
                worker_notified.fetch_add(1, Ordering::SeqCst);
            }),
            scanner,
        )
        .expect("spawn the storage worker");
        drop(job);

        let deadline = Instant::now() + Duration::from_secs(2);
        while (!observed.load(Ordering::SeqCst) || notified.load(Ordering::SeqCst) == 0)
            && Instant::now() < deadline
        {
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(
            observed.load(Ordering::SeqCst),
            "the worker must observe the drop's cancel flag"
        );
        assert!(
            notified.load(Ordering::SeqCst) >= 1,
            "the worker must wake the UI even when it was cancelled"
        );
    }

    #[test]
    fn rfc3339_timestamp_is_well_formed() {
        assert_eq!(rfc3339_from_unix(0), "1970-01-01T00:00:00Z");
        assert_eq!(rfc3339_from_unix(86_400), "1970-01-02T00:00:00Z");
    }
}
