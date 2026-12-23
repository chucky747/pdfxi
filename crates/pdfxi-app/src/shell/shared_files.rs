//! The shared folder's PDF list, read on a worker thread.
//!
//! The folder can be a slow or disconnected network share. The panel therefore
//! draws the last finished listing and never touches the folder itself
//! (BUG-145). The state of the active document's review file comes from the same
//! worker, because it lives in that folder too.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};

use crate::shared_folder::SharedFolderSource;

/// Most PDFs the panel lists.
const MAX_LISTED: usize = 200;
/// Most folder entries one scan looks at, whatever they are.
const MAX_VISITED: usize = 20_000;
/// How old a listing may get, in seconds of frame time, before a drawn panel
/// asks for a new one.
const REFRESH_SECONDS: f64 = 5.0;

/// One PDF listed from the shared folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SharedEntry {
    /// File name shown in the panel.
    pub(crate) name: String,
    /// Absolute path opened on click.
    pub(crate) path: PathBuf,
    /// File size in bytes.
    pub(crate) size: u64,
}

/// What one listing describes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ListingRequest {
    /// The configured shared folder.
    pub(crate) root: PathBuf,
    /// The active document, when it has a file.
    pub(crate) document: Option<PathBuf>,
}

/// One finished listing.
#[derive(Clone, Debug)]
pub(crate) struct Listing {
    request: ListingRequest,
    /// The PDFs sorted by name, or why the folder cannot be read.
    pub(crate) entries: Result<Vec<SharedEntry>, String>,
    /// Whether the folder has more than is listed.
    pub(crate) partial: bool,
    /// The active document's review file and whether it exists.
    review: Option<(PathBuf, bool)>,
}

impl Listing {
    /// The review file of `request`'s document, unless this listing was made
    /// for another one.
    pub(crate) fn review_for(&self, request: &ListingRequest) -> Option<&(PathBuf, bool)> {
        (self.request == *request)
            .then_some(self.review.as_ref())
            .flatten()
    }
}

/// Reads one folder; `None` when it was asked to stop.
type Scanner = Arc<dyn Fn(&ListingRequest, &AtomicBool) -> Option<Listing> + Send + Sync>;

struct Job {
    request: ListingRequest,
    receiver: Receiver<Listing>,
    cancel: Arc<AtomicBool>,
}

impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

/// The last listing and the one being made.
pub(crate) struct SharedFiles {
    shown: Option<Arc<Listing>>,
    refreshed_at: f64,
    stale: bool,
    job: Option<Job>,
    scanner: Scanner,
    /// Tests of the panel's content wait for the worker; tests of the waiting
    /// itself turn this off.
    #[cfg(test)]
    wait: bool,
}

impl Default for SharedFiles {
    fn default() -> Self {
        Self {
            shown: None,
            refreshed_at: 0.0,
            stale: false,
            job: None,
            scanner: Arc::new(scan),
            #[cfg(test)]
            wait: true,
        }
    }
}

impl SharedFiles {
    /// Ask for a new listing the next time the panel is drawn.
    pub(crate) fn mark_stale(&mut self) {
        self.stale = true;
    }

    /// The last listing of `request`'s folder, starting a new one when it is
    /// missing or old. Never waits for the folder.
    pub(crate) fn listing(
        &mut self,
        ctx: &egui::Context,
        request: &ListingRequest,
    ) -> Option<Arc<Listing>> {
        let now = ctx.input(|input| input.time);
        self.take_result(now);
        let current = self
            .shown
            .as_ref()
            .is_some_and(|listing| listing.request == *request);
        let old = self.stale || now - self.refreshed_at >= REFRESH_SECONDS;
        let start = match &self.job {
            // A job for another folder or document is dropped, which cancels it.
            // Waiting for it could take as long as a dead network path does.
            Some(job) => job.request != *request,
            None => !current || old,
        };
        if start {
            self.start(ctx, request.clone(), now);
        }
        // Never another folder's files, whatever is still running.
        self.shown
            .clone()
            .filter(|listing| listing.request.root == request.root)
    }

    /// Every later scan gives no answer, for a picture of the waiting panel.
    #[cfg(test)]
    pub(crate) fn hang_for_test(&mut self) {
        *self = Self {
            wait: false,
            scanner: Arc::new(|_, _| {
                std::thread::sleep(std::time::Duration::from_secs(30));
                None
            }),
            ..Self::default()
        };
    }

    fn take_result(&mut self, now: f64) {
        let Some(job) = &self.job else {
            return;
        };
        match job.receiver.try_recv() {
            Ok(listing) => self.finish(listing, now),
            Err(TryRecvError::Empty) => {}
            // The worker is gone without an answer. The next refresh tries again.
            Err(TryRecvError::Disconnected) => {
                self.job = None;
                self.refreshed_at = now;
            }
        }
    }

    fn finish(&mut self, listing: Listing, now: f64) {
        self.shown = Some(Arc::new(listing));
        self.refreshed_at = now;
        self.job = None;
    }

    fn start(&mut self, ctx: &egui::Context, request: ListingRequest, now: f64) {
        self.stale = false;
        let (sender, receiver) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let (stop, scanner) = (Arc::clone(&cancel), Arc::clone(&self.scanner));
        let (wake, asked) = (ctx.clone(), request.clone());
        let spawned = std::thread::Builder::new()
            .name("pdfxi-shared-folder".to_owned())
            .spawn(move || {
                if let Some(listing) = scanner(&asked, &stop) {
                    let _ = sender.send(listing);
                    wake.request_repaint();
                }
            });
        if spawned.is_err() {
            let listing = Listing {
                request,
                entries: Err("Could not read the folder. Close other programs.".to_owned()),
                partial: false,
                review: None,
            };
            return self.finish(listing, now);
        }
        self.job = Some(Job {
            request,
            receiver,
            cancel,
        });
        #[cfg(test)]
        if self.wait
            && let Some(job) = &self.job
            && let Ok(listing) = job.receiver.recv()
        {
            self.finish(listing, now);
        }
    }
}

/// Read the folder and look for the document's review file.
fn scan(request: &ListingRequest, cancel: &AtomicBool) -> Option<Listing> {
    let (entries, partial) = match list(&request.root, cancel, MAX_VISITED) {
        Ok(listed) => (Ok(listed.0), listed.1),
        Err(error) => (Err(error), false),
    };
    let review = request
        .document
        .as_ref()
        .and_then(|document| review_file(&request.root, document))
        .map(|(_, sidecar)| {
            let exists = sidecar.is_file();
            (sidecar, exists)
        });
    (!cancel.load(Ordering::Relaxed)).then(|| Listing {
        request: request.clone(),
        entries,
        partial,
        review,
    })
}

/// The canonical document and its review file, when it is inside `root`.
pub(super) fn review_file(root: &Path, document: &Path) -> Option<(PathBuf, PathBuf)> {
    let document = std::fs::canonicalize(document).unwrap_or_else(|_| document.to_path_buf());
    let root = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let sidecar = document.with_extension("xfdf");
    document.starts_with(&root).then_some((document, sidecar))
}

/// The PDFs directly in `root`, sorted by name, and whether some are left out.
pub(super) fn list(
    root: &Path,
    cancel: &AtomicBool,
    visit: usize,
) -> Result<(Vec<SharedEntry>, bool), String> {
    let source = SharedFolderSource::new(root.to_string_lossy().into_owned())
        .map_err(|error| error.to_string())?
        .with_recursive(false)
        .with_max_entries(MAX_LISTED)
        .with_extension("pdf");
    let read = std::fs::read_dir(root)
        .map_err(|error| format!("Could not read {}: {error}", root.display()))?;
    let mut entries = Vec::new();
    let mut partial = false;
    for (visited, item) in read.enumerate() {
        if visited == visit {
            partial = true;
            break;
        }
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let item = item.map_err(|error| error.to_string())?;
        let path = item.path();
        let name = item.file_name().to_string_lossy().into_owned();
        if !name.to_ascii_lowercase().ends_with(".pdf") || source.validate_child(&name).is_err() {
            continue;
        }
        // Follows a link, as before: a team may link a file into its folder.
        let Ok(metadata) = std::fs::metadata(&path) else {
            continue;
        };
        if metadata.is_file() {
            let size = metadata.len();
            entries.push(SharedEntry { name, path, size });
        }
    }
    entries.sort_by_cached_key(|entry| (entry.name.to_ascii_lowercase(), entry.name.clone()));
    partial |= entries.len() > source.max_entries();
    entries.truncate(source.max_entries());
    Ok((entries, partial))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use std::sync::atomic::AtomicUsize;

    fn request(root: &str) -> ListingRequest {
        ListingRequest {
            root: PathBuf::from(root),
            document: None,
        }
    }

    fn listing(request: &ListingRequest) -> Listing {
        let name = format!("{}.pdf", request.root.display());
        Listing {
            request: request.clone(),
            entries: Ok(vec![SharedEntry {
                path: request.root.join(&name),
                name,
                size: 1,
            }]),
            partial: false,
            review: None,
        }
    }

    fn names(listing: Option<Arc<Listing>>) -> Vec<String> {
        listing.map_or_else(Vec::new, |listing| {
            let entries = listing.entries.as_ref().expect("readable");
            entries.iter().map(|entry| entry.name.clone()).collect()
        })
    }

    /// One frame at `time` seconds.
    fn frame(
        ctx: &egui::Context,
        files: &mut SharedFiles,
        request: &ListingRequest,
        time: f64,
    ) -> Vec<String> {
        let mut shown = Vec::new();
        let input = egui::RawInput {
            time: Some(time),
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| shown = names(files.listing(ctx, request)));
        shown
    }

    fn until_shown(ctx: &egui::Context, files: &mut SharedFiles, request: &ListingRequest) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while frame(ctx, files, request, 1.0).is_empty() {
            assert!(std::time::Instant::now() < deadline, "the worker answers");
            std::thread::yield_now();
        }
    }

    /// BUG-145: a folder that does not answer holds up its worker, not the
    /// frame, and frames do not add scans.
    #[test]
    fn frames_do_not_wait_for_a_slow_folder_or_repeat_its_scan() {
        let gate = Arc::new(Mutex::new(()));
        let scans = Arc::new(AtomicUsize::new(0));
        let (held, counted) = (Arc::clone(&gate), Arc::clone(&scans));
        let mut files = SharedFiles {
            wait: false,
            scanner: Arc::new(move |request, _| {
                counted.fetch_add(1, Ordering::SeqCst);
                if request.root == Path::new("slow") {
                    drop(held.lock());
                }
                Some(listing(request))
            }),
            ..SharedFiles::default()
        };
        let ctx = egui::Context::default();
        let blocked = gate.lock().expect("gate");
        // These frames return while the scan cannot: the test holds its gate.
        for _ in 0..50 {
            assert!(frame(&ctx, &mut files, &request("slow"), 1.0).is_empty());
        }
        // On a busy machine the slow worker may not have started yet; dropping
        // its job now would leave its scan out of the count.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while scans.load(Ordering::SeqCst) == 0 {
            assert!(std::time::Instant::now() < deadline, "the worker starts");
            std::thread::yield_now();
        }
        // Another folder does not wait for the slow one, and never shows it.
        until_shown(&ctx, &mut files, &request("other"));
        assert_eq!(scans.load(Ordering::SeqCst), 2);
        drop(blocked);
        for _ in 0..50 {
            let shown = frame(&ctx, &mut files, &request("other"), 2.0);
            assert_eq!(shown, ["other.pdf"], "a late answer is not shown");
        }
        assert_eq!(scans.load(Ordering::SeqCst), 2, "one scan for each folder");

        // Later the listing is made again; the old one stays until it is ready.
        assert_eq!(
            frame(&ctx, &mut files, &request("other"), 60.0),
            ["other.pdf"]
        );
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while files.job.is_some() {
            assert!(std::time::Instant::now() < deadline, "the worker answers");
            frame(&ctx, &mut files, &request("other"), 60.0);
        }
        assert_eq!(scans.load(Ordering::SeqCst), 3);
        // Back to the first folder: the second one's files are gone at once.
        let blocked = gate.lock().expect("gate");
        assert!(frame(&ctx, &mut files, &request("slow"), 60.0).is_empty());
        drop(blocked);
    }

    #[test]
    fn a_listing_is_bounded_and_says_when_it_is_partial() {
        let dir = crate::test_scratch::folder("shared-bounds");
        for number in 0..210 {
            std::fs::write(dir.join(format!("{number:03}.PDF")), b"x").expect("file");
        }
        std::fs::create_dir(dir.join("000-folder.pdf")).expect("folder");
        let go = AtomicBool::new(false);
        let (entries, partial) = list(&dir, &go, MAX_VISITED).expect("list");
        assert_eq!((entries.len(), partial), (MAX_LISTED, true));
        assert_eq!(entries[0].name, "000.PDF", "a folder is not a document");
        let (entries, partial) = list(&dir, &go, 20).expect("list");
        assert!(entries.len() <= 20 && partial, "stops after its limit");
        let missing = list(&dir.join("gone"), &go, 20).expect_err("missing");
        assert!(missing.starts_with("Could not read"), "{missing}");
        std::fs::remove_dir_all(dir).expect("cleanup");
    }
}
