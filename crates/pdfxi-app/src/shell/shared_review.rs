//! Sharing review comments through `<stem>.xfdf` without losing anyone's.
//!
//! The review file belongs to every reviewer. It is replaced only when it holds
//! nothing this document lacks, or when the user replaces the exact version
//! they were warned about (BUG-202). Importing merges it, so the same file can
//! be imported again after every update (BUG-207).
//!
//! Other people write the review file, so it is read with a size limit and on a
//! worker thread (BUG-210). Every failure is shown in the panel (BUG-144).

use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};

use pdfxi_core::Document;
use pdfxi_edit::document_annotations::{
    MAX_XFDF_COMMENTS, XfdfMerge, export_xfdf, merge_xfdf, xfdf_difference,
};

use crate::TabId;
use crate::design::{ButtonKind, Palette};
use crate::ui::PdfxiApp;

use super::widgets::{shell_button, shell_tooltip, tooltip_text};

/// The largest review file read, in bytes. A comment is a few hundred bytes.
const MAX_REVIEW_BYTES: u64 = 8 * 1024 * 1024;

/// Review-file versions this run has read or written, and the last result.
#[derive(Default)]
pub(crate) struct SharedReviewState {
    /// The version each tab last merged or shared.
    known: HashMap<TabId, Vec<u8>>,
    /// The share or import that is running.
    job: Option<ReviewJob>,
    /// What the last share or import has to tell its tab.
    notice: Option<ReviewNotice>,
}

/// A message kept in the panel until the next share or import.
struct ReviewNotice {
    tab: TabId,
    text: String,
    offer: Offer,
}

/// The way out a notice offers besides trying again.
enum Offer {
    /// Nothing more to choose.
    None,
    /// Replace exactly this version of the review file.
    Replace(Vec<u8>),
    /// Take the shared text for comments both reviewers changed.
    UseShared,
}

/// One running share or import, pinned to the document it started from.
struct ReviewJob {
    tab: TabId,
    revision: u64,
    sidecar: PathBuf,
    importing: bool,
    receiver: Receiver<ReviewOutcome>,
}

/// Everything the worker needs, owned, so it never touches the live document.
struct ReviewRequest {
    document: Document,
    sidecar: PathBuf,
    known: Option<Vec<u8>>,
    task: ReviewTask,
}

enum ReviewTask {
    /// Write this document's comments, optionally over an approved version.
    Share { approved: Option<Vec<u8>> },
    /// Merge the review file into the document.
    Import { author: String, use_shared: bool },
}

enum ReviewOutcome {
    Shared {
        version: Vec<u8>,
    },
    /// Sharing `version` over would lose other comments.
    WouldLose {
        version: Vec<u8>,
        message: String,
    },
    Merged {
        document: Box<Document>,
        merge: XfdfMerge,
        version: Vec<u8>,
    },
    Failed(String),
}

impl PdfxiApp {
    /// The share, import and follow-up buttons with the last result.
    pub(super) fn shared_review_actions_ui(
        &mut self,
        ui: &mut egui::Ui,
        palette: Palette,
        exists: bool,
    ) {
        let active = self.state.active_tab_id();
        let busy = self.shared_review.job.as_ref().map(|job| job.importing);
        let mut start = None;
        // One button per row: both labels do not fit the panel side by side,
        // and the second was squeezed to one letter per line.
        ui.vertical(|ui| {
            let share = ui.add_enabled_ui(busy.is_none(), |ui| {
                shell_button(ui, palette, "Share review comments", ButtonKind::Normal)
            });
            if share.inner.clicked() {
                start = Some(ReviewTask::Share { approved: None });
            }
            let import = ui
                .add_enabled_ui(exists && busy.is_none(), |ui| {
                    shell_button(ui, palette, "Import review comments", ButtonKind::Normal)
                })
                .inner;
            let import = if exists {
                import
            } else {
                import
                    .on_disabled_hover_text(tooltip_text(ui, "Share this document's review first"))
            };
            if import.clicked() {
                start = Some(self.import_task(false));
            }
        });
        if let Some(importing) = busy {
            let text = if importing {
                "Importing comments..."
            } else {
                "Sharing comments..."
            };
            ui.label(egui::RichText::new(text).color(palette.text_muted));
        } else if let Some(notice) = &self.shared_review.notice
            && Some(notice.tab) == active
        {
            ui.colored_label(ui.visuals().error_fg_color, &notice.text);
            match &notice.offer {
                Offer::None => {}
                Offer::Replace(version) => {
                    let button =
                        shell_button(ui, palette, "Replace review file", ButtonKind::Danger);
                    let hint = "Removes the comments you have not imported from the shared file";
                    if shell_tooltip(button, ui, hint).clicked() {
                        start = Some(ReviewTask::Share {
                            approved: Some(version.clone()),
                        });
                    }
                }
                Offer::UseShared => {
                    let button =
                        shell_button(ui, palette, "Use shared versions", ButtonKind::Normal);
                    let hint = "Takes the shared text for comments changed on both sides. You can undo this.";
                    if shell_tooltip(button, ui, hint).clicked() {
                        start = Some(self.import_task(true));
                    }
                }
            }
        }
        if let Some(task) = start {
            self.start_review(task, ui.ctx());
        }
    }

    fn import_task(&self, use_shared: bool) -> ReviewTask {
        let name = self.settings.display_name.trim();
        ReviewTask::Import {
            author: if name.is_empty() {
                "PDFXI reviewer"
            } else {
                name
            }
            .to_owned(),
            use_shared,
        }
    }

    /// Start one share or import on a worker, or say why it cannot start.
    fn start_review(&mut self, task: ReviewTask, ctx: &egui::Context) {
        if self.shared_review.job.is_some() {
            return;
        }
        self.shared_review.notice = None;
        let importing = matches!(task, ReviewTask::Import { .. });
        let (tab, sidecar) = match self.shared_review_target() {
            Ok((tab, _, sidecar)) => (tab, sidecar),
            Err(error) => {
                self.status = format!("Could not use the shared review: {error}");
                return;
            }
        };
        if importing && self.read_only_tabs.contains(&tab) {
            let text = "Could not import: this document does not allow changes.";
            return self.review_failed(tab, text.to_owned(), Offer::None);
        }
        let Some(session) = self.sessions.get(&tab) else {
            return;
        };
        let revision = session.revision_id();
        let request = ReviewRequest {
            document: session.document().clone(),
            sidecar: sidecar.clone(),
            known: self.shared_review.known.get(&tab).cloned(),
            task,
        };
        let (sender, receiver) = mpsc::channel();
        let wake = ctx.clone();
        let spawned = std::thread::Builder::new()
            .name("pdfxi-shared-review".to_owned())
            .spawn(move || {
                let _ = sender.send(run(request));
                wake.request_repaint();
            });
        if spawned.is_err() {
            let text = "Could not start. Close other programs and try again.";
            return self.review_failed(tab, text.to_owned(), Offer::None);
        }
        self.shared_review.job = Some(ReviewJob {
            tab,
            revision,
            sidecar,
            importing,
            receiver,
        });
    }

    /// Apply a finished share or import. Never waits.
    pub(crate) fn poll_shared_review(&mut self) {
        let Some(job) = &self.shared_review.job else {
            return;
        };
        let outcome = match job.receiver.try_recv() {
            Ok(outcome) => outcome,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                ReviewOutcome::Failed("Could not finish the review. Try again.".to_owned())
            }
        };
        self.apply_review(outcome);
    }

    fn apply_review(&mut self, outcome: ReviewOutcome) {
        let Some(job) = self.shared_review.job.take() else {
            return;
        };
        match outcome {
            ReviewOutcome::Failed(text) => self.review_failed(job.tab, text, Offer::None),
            ReviewOutcome::WouldLose { version, message } => {
                self.review_failed(job.tab, message, Offer::Replace(version));
            }
            ReviewOutcome::Shared { version } => {
                self.shared_review.known.insert(job.tab, version);
                self.shared_files.mark_stale();
                let name = job.sidecar.with_extension("pdf");
                let name = name.file_name().unwrap_or_default().to_string_lossy();
                self.notify_real_event("Review comments shared", &name);
                let sidecar = job.sidecar.file_name().unwrap_or_default();
                self.status = format!("Shared review comments to {}", sidecar.to_string_lossy());
            }
            ReviewOutcome::Merged {
                document,
                merge,
                version,
            } => self.apply_merge(&job, *document, merge, version),
        }
    }

    fn apply_merge(
        &mut self,
        job: &ReviewJob,
        merged: Document,
        merge: XfdfMerge,
        version: Vec<u8>,
    ) {
        let taken = merge.added + merge.updated;
        if taken > 0 {
            let Some(session) = self.sessions.get_mut(&job.tab) else {
                return;
            };
            // The merge started from one exact state of the document.
            if session.revision_id() != job.revision {
                let text = "Could not import: the document changed meanwhile. Import again.";
                return self.review_failed(job.tab, text.to_owned(), Offer::None);
            }
            let committed = session.edit(|document| {
                *document = merged;
                Ok(())
            });
            if committed.is_err() {
                let text = "Could not add the comments to this document.";
                return self.review_failed(job.tab, text.to_owned(), Offer::None);
            }
            self.after_session_edit(job.tab);
        }
        let imported = match taken {
            0 => "No new review comments".to_owned(),
            1 => "Imported 1 review comment".to_owned(),
            _ => format!("Imported {taken} review comments"),
        };
        if merge.conflicts == 0 {
            self.shared_review.known.insert(job.tab, version);
        }
        let mut text = String::new();
        if merge.conflicts > 0 {
            text = format!(
                "{} changed here and in the review file. Yours kept.",
                comments(merge.conflicts)
            );
        }
        if merge.skipped > 0 {
            if !text.is_empty() {
                text.push(' ');
            }
            text.push_str(&format!(
                "{} could not be imported, such as a drawing.",
                comments(merge.skipped)
            ));
        }
        // "No new comments" would hide that some need a decision.
        self.status = if taken == 0 && !text.is_empty() {
            text.clone()
        } else {
            imported
        };
        if !text.is_empty() {
            self.shared_review.notice = Some(ReviewNotice {
                tab: job.tab,
                text,
                offer: if merge.conflicts > 0 {
                    Offer::UseShared
                } else {
                    Offer::None
                },
            });
        }
    }

    fn review_failed(&mut self, tab: TabId, text: String, offer: Offer) {
        self.status.clone_from(&text);
        self.shared_review.notice = Some(ReviewNotice { tab, text, offer });
    }
}

fn comments(count: usize) -> String {
    if count == 1 {
        "1 comment".to_owned()
    } else {
        format!("{count} comments")
    }
}

/// Do one share or import. Runs on the worker.
fn run(request: ReviewRequest) -> ReviewOutcome {
    let known = request.known;
    let result = match request.task {
        ReviewTask::Share { approved } => {
            share(&request.document, &request.sidecar, known, approved)
        }
        ReviewTask::Import { author, use_shared } => import(
            request.document,
            &request.sidecar,
            known,
            &author,
            use_shared,
        ),
    };
    result.unwrap_or_else(ReviewOutcome::Failed)
}

fn share(
    document: &Document,
    sidecar: &Path,
    known: Option<Vec<u8>>,
    approved: Option<Vec<u8>>,
) -> Result<ReviewOutcome, String> {
    let xml = export_xfdf(document)
        .map_err(|_| "Could not read the comments in this document.".to_owned())?;
    if !importable(&xml) {
        return Err(TOO_LARGE.to_owned());
    }
    // Held until the new version is in place, so two viewers cannot both check
    // the same version and then overwrite each other.
    let _lock = ReviewLock::acquire(sidecar)?;
    if let Some(current) = read_review(sidecar)?
        && current != xml.as_bytes()
        && approved.as_ref() != Some(&current)
        && let Some(message) = review_loss(document, &current, known.as_ref() == Some(&current))
    {
        return Ok(ReviewOutcome::WouldLose {
            version: current,
            message,
        });
    }
    write_review(sidecar, xml.as_bytes())
        .map_err(|error| format!("Could not write the review file: {}.", reason(&error)))?;
    Ok(ReviewOutcome::Shared {
        version: xml.into_bytes(),
    })
}

/// Why a document with this many comments is not shared.
const TOO_LARGE: &str =
    "Could not share: a review file holds up to 20,000 comments and 8 MB. This document has more.";

/// Whether every viewer, this one included, could import `xml` again.
fn importable(xml: &str) -> bool {
    xml.len() as u64 <= MAX_REVIEW_BYTES && xml.matches("<annot ").count() <= MAX_XFDF_COMMENTS
}

fn import(
    mut document: Document,
    sidecar: &Path,
    known: Option<Vec<u8>>,
    author: &str,
    use_shared: bool,
) -> Result<ReviewOutcome, String> {
    let version = read_review(sidecar)?.ok_or("Could not find the review file.")?;
    let unreadable = || "Could not read the review file. It is damaged or not a review.".to_owned();
    let xml = std::str::from_utf8(&version).map_err(|_| unreadable())?;
    // An empty document is valid XFDF; anything else must have the element.
    if !xml.contains("<annots") {
        return Err(unreadable());
    }
    let base = known
        .as_deref()
        .and_then(|bytes| std::str::from_utf8(bytes).ok());
    let merge =
        merge_xfdf(&mut document, xml, base, author, use_shared).map_err(|_| unreadable())?;
    Ok(ReviewOutcome::Merged {
        document: Box::new(document),
        merge,
        version,
    })
}

/// Why replacing `current` would lose something, or `None` when it is safe.
///
/// A changed comment in a version this tab already knows is the user's own
/// later edit. A missing comment is always worth asking about: the import may
/// have been undone or closed without saving.
fn review_loss(document: &Document, current: &[u8], known: bool) -> Option<String> {
    let difference = std::str::from_utf8(current)
        .ok()
        .and_then(|xml| xfdf_difference(document, xml).ok());
    let Some(difference) = difference else {
        return Some("Could not read the review file. Check it before replacing it.".to_owned());
    };
    let lost = difference.missing + if known { 0 } else { difference.changed };
    match lost {
        0 => None,
        1 => {
            Some("Not shared: the review file has a comment you do not have. Import first.".into())
        }
        _ => Some(format!(
            "Not shared: the review file has {lost} comments you do not have. Import first."
        )),
    }
}

/// Read the review file; `None` when nobody has shared one yet.
///
/// The limit is applied while reading, so a file that grows is refused too.
fn read_review(path: &Path) -> Result<Option<Vec<u8>>, String> {
    let failed = |error: &io::Error| format!("Could not read the review file: {}.", reason(error));
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(failed(&error)),
    };
    let mut bytes = Vec::new();
    file.take(MAX_REVIEW_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| failed(&error))?;
    if bytes.len() as u64 > MAX_REVIEW_BYTES {
        return Err("Could not read the review file: it is larger than 8 MB.".to_owned());
    }
    Ok(Some(bytes))
}

/// A short cause without paths or system codes.
fn reason(error: &io::Error) -> &'static str {
    match error.kind() {
        io::ErrorKind::PermissionDenied => "access was denied",
        io::ErrorKind::NotFound => "the folder is not available",
        io::ErrorKind::StorageFull => "the disk is full",
        _ => "the folder did not respond as expected",
    }
}

/// Write a complete sibling first, then rename it over the review file.
fn write_review(sidecar: &Path, bytes: &[u8]) -> io::Result<()> {
    let temporary = sidecar.with_extension("xfdf.tmp");
    let written = File::create(&temporary)
        .and_then(|mut file| file.write_all(bytes).and_then(|()| file.sync_all()))
        .and_then(|()| std::fs::rename(&temporary, sidecar));
    if written.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    written
}

/// An exclusive claim on one review file, shared by every running viewer.
struct ReviewLock {
    _file: File,
    #[cfg(not(windows))]
    path: PathBuf,
}

impl ReviewLock {
    fn acquire(sidecar: &Path) -> Result<Self, String> {
        let path = sidecar.with_extension("xfdf.lock");
        let mut options = OpenOptions::new();
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            /// `GENERIC_WRITE | DELETE`: the second is needed to delete on close.
            const WRITE_AND_DELETE: u32 = 0x4000_0000 | 0x0001_0000;
            /// Windows removes the lock even if this process is killed.
            const FILE_FLAG_DELETE_ON_CLOSE: u32 = 0x0400_0000;
            options
                .write(true)
                .create(true)
                .truncate(false)
                .access_mode(WRITE_AND_DELETE)
                .share_mode(0)
                .custom_flags(FILE_FLAG_DELETE_ON_CLOSE);
        }
        #[cfg(not(windows))]
        options.write(true).create_new(true);
        let file = options.open(&path).map_err(|error| match error.kind() {
            // Not somebody else's lock: this user may not write here.
            io::ErrorKind::PermissionDenied | io::ErrorKind::NotFound => {
                format!("Could not write the review file: {}.", reason(&error))
            }
            _ => "Another viewer may be sharing this review. Try again.".to_owned(),
        })?;
        Ok(Self {
            _file: file,
            #[cfg(not(windows))]
            path,
        })
    }
}

#[cfg(not(windows))]
impl Drop for ReviewLock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Run one share or import to its end, for tests that need the result now.
#[cfg(test)]
impl PdfxiApp {
    pub(crate) fn finish_review(&mut self) {
        if let Some(job) = &self.shared_review.job {
            let outcome = job.receiver.recv().expect("the worker answers");
            self.apply_review(outcome);
        }
    }

    pub(crate) fn sync_review_to_shared_folder(&mut self) -> Result<PathBuf, String> {
        self.share_now(None)
    }

    fn replace_shared_review(&mut self) -> Result<PathBuf, String> {
        let approved = match self.shared_review.notice.take().map(|notice| notice.offer) {
            Some(Offer::Replace(version)) => Some(version),
            _ => None,
        };
        self.share_now(approved)
    }

    fn share_now(&mut self, approved: Option<Vec<u8>>) -> Result<PathBuf, String> {
        self.start_review(ReviewTask::Share { approved }, &egui::Context::default());
        self.finish_review();
        if self.status.starts_with("Shared review comments") {
            Ok(self.shared_review_target()?.2)
        } else {
            Err(self.status.clone())
        }
    }

    /// How many comments were added or updated.
    pub(crate) fn import_review_from_shared_folder(&mut self) -> Result<usize, String> {
        self.start_review(self.import_task(false), &egui::Context::default());
        self.finish_review();
        if self.status == "No new review comments" {
            return Ok(0);
        }
        self.status
            .strip_prefix("Imported ")
            .and_then(|rest| rest.split(' ').next()?.parse().ok())
            .ok_or_else(|| self.status.clone())
    }

    fn shared_review_conflict(&self) -> Option<&str> {
        let notice = self.shared_review.notice.as_ref()?;
        matches!(notice.offer, Offer::Replace(_)).then_some(&notice.text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdfxi_edit::document_annotations::{delete_annotation, update_contents};
    use pdfxi_edit::{Point, add_text_note};

    /// A reviewer with their own viewer on the shared `review.pdf`.
    fn reviewer(dir: &Path) -> PdfxiApp {
        let mut app = PdfxiApp::new();
        app.set_shared_folder(Some(dir.to_path_buf()));
        app.open_document(&dir.join("review.pdf"));
        assert!(app.state.active_tab_id().is_some());
        app
    }

    fn shared_dir(tag: &str) -> PathBuf {
        let dir = crate::test_scratch::folder(tag);
        std::fs::write(
            dir.join("review.pdf"),
            include_bytes!("../../../../fixtures/minimal.pdf"),
        )
        .expect("shared document");
        dir
    }

    fn edit(app: &mut PdfxiApp, change: impl FnOnce(&mut pdfxi_core::Document)) {
        let id = app.state.active_tab_id().expect("tab");
        let session = app.sessions.get_mut(&id).expect("session");
        let mut candidate = session.document().clone();
        change(&mut candidate);
        session
            .edit(|document| {
                *document = candidate;
                Ok(())
            })
            .expect("commit");
        app.after_session_edit(id);
    }

    fn note(app: &mut PdfxiApp, id: &str, text: &str) {
        edit(app, |document| {
            add_text_note(document, 0, Point::new(40.0, 40.0), text, id, id).expect("note");
        });
    }

    fn read(dir: &Path) -> String {
        std::fs::read_to_string(dir.join("review.xfdf")).expect("review file")
    }

    /// The reported loss: B shares with no comments and erases A's only note.
    #[test]
    fn sharing_never_erases_comments_this_document_lacks() {
        let dir = shared_dir("two-reviewers");
        let (mut ann, mut ben) = (reviewer(&dir), reviewer(&dir));
        note(&mut ann, "ann", "Keep this");
        ann.sync_review_to_shared_folder().expect("first share");
        let first = read(&dir);

        assert!(ben.sync_review_to_shared_folder().is_err());
        assert!(ben.shared_review_conflict().is_some());
        assert_eq!(read(&dir), first, "a refused share changes nothing");

        // Importing takes the note in, so sharing keeps both reviewers' work.
        ben.import_review_from_shared_folder().expect("import");
        assert!(ben.shared_review_conflict().is_none());
        note(&mut ben, "ben", "Also this");
        ben.sync_review_to_shared_folder().expect("second share");
        assert!(read(&dir).contains("Keep this") && read(&dir).contains("Also this"));

        // Ann has not seen Ben's note; editing her own later is still fine.
        assert!(ann.sync_review_to_shared_folder().is_err());
        edit(&mut ben, |document| {
            update_contents(document, 0, "ben", "Edited").expect("edit");
        });
        ben.sync_review_to_shared_folder().expect("own edit");
        assert!(read(&dir).contains("Edited"));

        // Losing a comment after the import, by undo or deletion, asks again.
        edit(&mut ben, |document| {
            delete_annotation(document, 0, "ann").expect("delete");
        });
        assert!(ben.sync_review_to_shared_folder().is_err());
        assert!(read(&dir).contains("Keep this"));
        drop((ann, ben));
        std::fs::remove_dir_all(dir).expect("cleanup");
    }

    #[test]
    fn replacing_is_explicit_and_only_for_the_version_shown() {
        let dir = shared_dir("replace");
        let (mut ann, mut ben) = (reviewer(&dir), reviewer(&dir));
        note(&mut ann, "one", "First");
        ann.sync_review_to_shared_folder().expect("share");
        assert!(ben.replace_shared_review().is_err(), "no warning was shown");

        // Ann writes again between Ben's warning and his click.
        note(&mut ann, "two", "Second");
        ann.sync_review_to_shared_folder().expect("share again");
        assert!(ben.replace_shared_review().is_err());
        assert!(read(&dir).contains("Second"));
        ben.replace_shared_review().expect("replace this version");
        assert!(!read(&dir).contains("First"));

        // A file that is not a review is never replaced silently.
        std::fs::write(dir.join("review.xfdf"), b"<xfdf><annots><annot").expect("damage");
        assert!(ben.sync_review_to_shared_folder().is_err());
        assert_eq!(read(&dir), "<xfdf><annots><annot");
        drop((ann, ben));
        std::fs::remove_dir_all(dir).expect("cleanup");
    }

    #[test]
    fn a_share_in_progress_elsewhere_blocks_this_one() {
        let dir = shared_dir("lock");
        let mut ann = reviewer(&dir);
        note(&mut ann, "ann", "Waiting");
        let lock = ReviewLock::acquire(&dir.join("review.xfdf")).expect("lock");
        let refused = ann.sync_review_to_shared_folder().expect_err("locked");
        assert!(refused.starts_with("Another viewer may be"), "{refused}");
        assert!(!dir.join("review.xfdf").exists());
        drop(lock);
        // A folder with the lock's name cannot be opened for writing.
        #[cfg(windows)]
        {
            std::fs::create_dir(dir.join("review.xfdf.lock")).expect("blocker");
            let refused = ann.sync_review_to_shared_folder().expect_err("denied");
            assert!(refused.contains("access was denied"), "{refused}");
            std::fs::remove_dir(dir.join("review.xfdf.lock")).expect("unblock");
        }
        ann.sync_review_to_shared_folder().expect("free again");
        assert!(!dir.join("review.xfdf.lock").exists(), "no lock is left");
        assert!(!dir.join("review.xfdf.tmp").exists(), "no scratch is left");
        drop(ann);
        std::fs::remove_dir_all(dir).expect("cleanup");
    }

    fn texts(app: &PdfxiApp) -> Vec<String> {
        let mut texts: Vec<_> = app
            .annotations()
            .iter()
            .map(|entry| entry.view.contents.clone())
            .collect();
        texts.sort();
        texts
    }

    /// BUG-207: the second import used to fail on the first comment.
    #[test]
    fn two_viewers_keep_importing_each_others_updates() {
        let dir = shared_dir("updates");
        let (mut ann, mut ben) = (reviewer(&dir), reviewer(&dir));
        ann.add_note(0, 40.0, 40.0, "One").expect("note");
        ann.sync_review_to_shared_folder().expect("share");
        assert_eq!(ben.import_review_from_shared_folder(), Ok(1));
        let session = |app: &PdfxiApp| {
            let id = app.state.active_tab_id().expect("tab");
            app.sessions[&id].revision_id()
        };
        let before = session(&ben);
        assert_eq!(ben.import_review_from_shared_folder(), Ok(0));
        assert_eq!(session(&ben), before, "nothing new, so nothing to undo");

        ann.add_note(0, 60.0, 60.0, "Two").expect("note");
        ann.sync_review_to_shared_folder().expect("share again");
        ben.add_note(0, 80.0, 80.0, "Three").expect("note");
        assert_eq!(ben.import_review_from_shared_folder(), Ok(1));
        ben.sync_review_to_shared_folder().expect("share all three");
        assert_eq!(ann.import_review_from_shared_folder(), Ok(1));
        assert_eq!(texts(&ann), ["One", "Three", "Two"]);
        assert_eq!(texts(&ben), ["One", "Three", "Two"]);

        // Both change one comment: Ben is asked, and sharing would warn too.
        for (app, text) in [(&mut ann, "Ann's"), (&mut ben, "Ben's")] {
            let id = app
                .annotations()
                .iter()
                .find(|entry| entry.view.contents == "One")
                .map(|entry| entry.view.id.clone())
                .expect("note one");
            edit(app, |document| {
                update_contents(document, 0, &id, text).expect("edit");
            });
        }
        ann.sync_review_to_shared_folder().expect("share");
        let asked = ben.import_review_from_shared_folder().expect_err("asked");
        assert!(asked.starts_with("1 comment changed here"), "{asked}");
        assert!(texts(&ben).contains(&"Ben's".to_owned()));
        assert!(ben.sync_review_to_shared_folder().is_err());
        assert!(read(&dir).contains("Ann&apos;s") || read(&dir).contains("Ann's"));
        ben.start_review(ben.import_task(true), &egui::Context::default());
        ben.finish_review();
        assert!(texts(&ben).contains(&"Ann's".to_owned()));
        ben.sync_review_to_shared_folder().expect("in step again");
        drop((ann, ben));
        std::fs::remove_dir_all(dir).expect("cleanup");
    }

    /// BUG-221: the choice is about comments both changed. One that only this
    /// user changed used to go back to the file's text.
    #[test]
    fn use_shared_versions_keeps_a_comment_only_this_user_changed() {
        let dir = shared_dir("only-mine");
        let (mut ann, mut ben) = (reviewer(&dir), reviewer(&dir));
        note(&mut ann, "both", "Both");
        note(&mut ann, "mine", "Old");
        ann.sync_review_to_shared_folder().expect("share");
        assert_eq!(ben.import_review_from_shared_folder(), Ok(2));
        let set = |app: &mut PdfxiApp, id: &str, text: &str| {
            edit(app, |document| {
                update_contents(document, 0, id, text).expect("edit");
            });
        };
        set(&mut ann, "both", "Ann's");
        ann.sync_review_to_shared_folder().expect("share");
        set(&mut ben, "both", "Ben's");
        set(&mut ben, "mine", "Only Ben's");
        let asked = ben.import_review_from_shared_folder().expect_err("asked");
        assert!(asked.starts_with("1 comment changed here"), "{asked}");
        ben.start_review(ben.import_task(true), &egui::Context::default());
        ben.finish_review();
        assert_eq!(texts(&ben), ["Ann's", "Only Ben's"]);
        assert!(ben.shared_review.notice.is_none(), "nothing left to decide");
        ben.sync_review_to_shared_folder().expect("in step");
        assert!(read(&dir).contains("Only Ben"));
        drop((ann, ben));
        std::fs::remove_dir_all(dir).expect("cleanup");
    }

    /// BUG-221: a file nobody can import must not replace a good one.
    #[test]
    fn sharing_refuses_what_import_would_refuse() {
        let dir = shared_dir("too-large");
        let mut ann = reviewer(&dir);
        note(&mut ann, "small", "Small");
        ann.sync_review_to_shared_folder().expect("share");
        let good = read(&dir);
        let long = "x".repeat(usize::try_from(MAX_REVIEW_BYTES).expect("size"));
        note(&mut ann, "large", &long);
        let refused = ann.sync_review_to_shared_folder().expect_err("too large");
        assert_eq!(refused, TOO_LARGE);
        assert_eq!(read(&dir), good, "the good file stays");
        assert!(super::super::bottom_bar::status_is_error(&refused));

        assert!(importable(&"<annot />".repeat(MAX_XFDF_COMMENTS)));
        assert!(!importable(&"<annot />".repeat(MAX_XFDF_COMMENTS + 1)));
        drop(ann);
        std::fs::remove_dir_all(dir).expect("cleanup");
    }

    /// BUG-144: through the real buttons, a failure is shown and nothing else
    /// changes; an earlier success message does not stay.
    #[test]
    fn failed_shares_and_imports_are_shown_in_the_panel() {
        use egui_kittest::Harness;
        use egui_kittest::kittest::Queryable;
        let dir = shared_dir("failures");
        let mut app = reviewer(&dir);
        note(&mut app, "mine", "Mine");
        app.sync_review_to_shared_folder().expect("share");
        app.active_rail = crate::ui::shell::capabilities::RailItem::Shared;
        let alerts = app.unread_notification_count();
        let mut harness = Harness::builder()
            .with_size(egui::vec2(1280.0, 800.0))
            .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), app);
        harness.run_steps(4);
        let press = |harness: &mut Harness<'_, PdfxiApp>, label: &str| {
            harness.get_by_label(label).click();
            harness.run_steps(2);
            harness.state_mut().finish_review();
            harness.run_steps(2);
        };

        let growing = "x".repeat(usize::try_from(MAX_REVIEW_BYTES).expect("size") + 1);
        for (content, reason) in [
            ("<annots><annot".to_owned(), "damaged"),
            ("not a review".to_owned(), "damaged"),
            (growing, "larger than 8 MB"),
        ] {
            std::fs::write(dir.join("review.xfdf"), content).expect("bad file");
            harness.state_mut().status = "Shared review comments".to_owned();
            press(&mut harness, "Import review comments");
            let shown = harness.query_all_by(|node| {
                node.value().is_some_and(|text| text.contains(reason))
                    && node.role() == egui::accesskit::Role::Label
            });
            assert_eq!(shown.count(), 2, "in the panel and the status line");
            let app = harness.state();
            assert!(super::super::bottom_bar::status_is_error(&app.status));
            assert!(!app.status.contains("review.xfdf"), "no paths");
            assert_eq!(texts(app), ["Mine"]);
        }

        // Writing fails: the temporary name is taken by a folder.
        std::fs::remove_file(dir.join("review.xfdf")).expect("remove");
        std::fs::create_dir(dir.join("review.xfdf.tmp")).expect("blocker");
        press(&mut harness, "Share review comments");
        assert!(harness.state().status.starts_with("Could not write"));
        assert_eq!(harness.state().unread_notification_count(), alerts);

        std::fs::remove_dir(dir.join("review.xfdf.tmp")).expect("unblock");
        press(&mut harness, "Share review comments");
        assert!(harness.state().shared_review.notice.is_none(), "cleared");
        assert_eq!(harness.state().unread_notification_count(), alerts + 1);
        drop(harness);
        std::fs::remove_dir_all(dir).expect("cleanup");
    }

    /// BUG-210: the frame never waits, and a result only lands on the exact
    /// document it was made for.
    #[test]
    fn a_running_import_is_pinned_and_does_not_block_the_frame() {
        let dir = shared_dir("worker");
        let (mut ann, mut ben) = (reviewer(&dir), reviewer(&dir));
        note(&mut ann, "ann", "Shared");
        ann.sync_review_to_shared_folder().expect("share");
        ben.start_review(ben.import_task(false), &egui::Context::default());
        assert!(ben.shared_review.job.is_some(), "only started");
        ben.start_review(
            ReviewTask::Share { approved: None },
            &egui::Context::default(),
        );

        note(&mut ben, "ben", "Written meanwhile");
        ben.finish_review();
        assert!(ben.status.contains("changed meanwhile"), "{}", ben.status);
        assert_eq!(
            read(&dir).matches("<annot ").count(),
            1,
            "one job at a time"
        );
        assert_eq!(ben.import_review_from_shared_folder(), Ok(1));
        assert_eq!(texts(&ben), ["Shared", "Written meanwhile"]);

        // Closing the tab first leaves the late result with nowhere to go.
        ben.start_review(ben.import_task(false), &egui::Context::default());
        let tab = ben.state.active_tab_id().expect("tab");
        ben.sessions.remove(&tab);
        ben.finish_review();
        drop((ann, ben));
        std::fs::remove_dir_all(dir).expect("cleanup");
    }

    /// Offscreen pictures for the BUG-144 and BUG-207 visual review.
    #[test]
    fn review_conflict_pictures() {
        use crate::settings::ThemePreference;
        use crate::ui::shell::capabilities::RailItem;
        use crate::ui::shell::shots::{draw_with_scale, write_bmp};
        let Some(folder) = std::env::var_os("PDFXI_REVIEW_SHOTS").map(PathBuf::from) else {
            return;
        };
        std::fs::create_dir_all(&folder).expect("pictures");
        for (theme, label) in [
            (ThemePreference::Light, "light"),
            (ThemePreference::Dark, "dark"),
        ] {
            for width in [1200, 640] {
                for state in ["conflict", "both", "failed", "shared"] {
                    let dir = shared_dir("pictures");
                    let (mut ann, mut ben) = (reviewer(&dir), reviewer(&dir));
                    note(&mut ann, "ann", "Keep this");
                    ann.sync_review_to_shared_folder().expect("share");
                    ben.sync_review_to_shared_folder().expect_err("conflict");
                    if state != "conflict" {
                        ben.import_review_from_shared_folder().expect("import");
                        ben.sync_review_to_shared_folder().expect("share");
                    }
                    if state == "both" {
                        for (app, text) in [(&mut ann, "Hers"), (&mut ben, "His")] {
                            edit(app, |document| {
                                update_contents(document, 0, "ann", text).expect("edit");
                            });
                        }
                        ann.sync_review_to_shared_folder().expect("share");
                        ben.import_review_from_shared_folder().expect_err("asked");
                    }
                    if state == "failed" {
                        std::fs::write(dir.join("review.xfdf"), b"damaged").expect("damage");
                        ben.import_review_from_shared_folder().expect_err("damaged");
                    }
                    ben.set_theme_for_picture(theme);
                    ben.active_rail = RailItem::Shared;
                    let frame = draw_with_scale(
                        &mut ben,
                        egui::vec2(width as f32, 760.0),
                        None,
                        1.0,
                        &mut |app, ctx| app.frame_ui(ctx),
                    );
                    write_bmp(&folder.join(format!("{label}-{width}-{state}.bmp")), &frame);
                    drop((ann, ben));
                    std::fs::remove_dir_all(dir).expect("cleanup");
                }
            }
        }
    }
}
