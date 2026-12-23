//! Sharing review comments through `<stem>.xfdf` without losing anyone's.
//!
//! The review file belongs to every reviewer. It is replaced only when it holds
//! nothing this document lacks, or when the user replaces the exact version
//! they were warned about (BUG-202).

use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use pdfxi_edit::document_annotations::{export_xfdf, xfdf_difference};
use pdfxi_security::crypto::sha::sha256;

use crate::TabId;
use crate::ui::PdfxiApp;

/// Review-file versions this run has read or written, and any open conflict.
#[derive(Default)]
pub(crate) struct SharedReviewState {
    /// Digest of the version each tab last imported or shared.
    known: HashMap<TabId, [u8; 32]>,
    /// The version that stopped the last share.
    conflict: Option<ReviewConflict>,
}

/// One refused share: the user may import, or replace exactly this version.
struct ReviewConflict {
    /// Tab whose comments were being shared.
    tab: TabId,
    /// Digest of the version that would be lost.
    digest: [u8; 32],
    /// What to tell the user.
    message: String,
}

impl PdfxiApp {
    /// Share the active document's comments, unless that would lose others'.
    pub(crate) fn sync_review_to_shared_folder(&mut self) -> Result<PathBuf, String> {
        self.share_review(None)
    }

    /// Replace the version the user was just warned about, and only that one.
    pub(crate) fn replace_shared_review(&mut self) -> Result<PathBuf, String> {
        let approved = self
            .shared_review
            .conflict
            .as_ref()
            .map(|c| (c.tab, c.digest));
        self.share_review(approved)
    }

    /// The conflict text for the active tab, if its last share was refused.
    pub(crate) fn shared_review_conflict(&self) -> Option<&str> {
        let conflict = self.shared_review.conflict.as_ref()?;
        (self.state.active_tab_id() == Some(conflict.tab)).then_some(conflict.message.as_str())
    }

    /// Remember that `tab` has taken in this version of its review file.
    pub(super) fn note_review_imported(&mut self, tab: TabId, version: &[u8]) {
        self.shared_review.known.insert(tab, sha256(version));
        self.shared_review.conflict = None;
    }

    fn share_review(&mut self, approved: Option<(TabId, [u8; 32])>) -> Result<PathBuf, String> {
        let (id, document_path, sidecar) = self.shared_review_target()?;
        self.shared_review.conflict = None;
        let session = self
            .sessions
            .get(&id)
            .ok_or_else(|| "The document has no open session".to_owned())?;
        let xml = export_xfdf(session.document()).map_err(|error| error.to_string())?;

        // Held until the new version is in place, so two viewers cannot both
        // check the same version and then overwrite each other.
        let _lock = ReviewLock::acquire(&sidecar)?;
        if let Some(current) = read_optional(&sidecar)?
            && current != xml.as_bytes()
        {
            let digest = sha256(&current);
            let known = self.shared_review.known.get(&id) == Some(&digest);
            if approved != Some((id, digest))
                && let Some(message) = review_loss(session.document(), &current, known)
            {
                self.shared_review.conflict = Some(ReviewConflict {
                    tab: id,
                    digest,
                    message: message.clone(),
                });
                self.status = "Review comments were not shared".to_owned();
                return Err(message);
            }
        }
        write_review(&sidecar, xml.as_bytes())
            .map_err(|error| format!("Could not write {}: {error}", sidecar.display()))?;

        self.shared_review.known.insert(id, sha256(xml.as_bytes()));
        let name = document_path.file_name().map_or_else(
            || document_path.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        );
        self.notify_real_event("Review comments shared", &name);
        self.status = format!("Shared review comments to {}", sidecar.display());
        Ok(sidecar)
    }
}

/// Why replacing `current` would lose something, or `None` when it is safe.
///
/// A changed comment in a version this tab already knows is the user's own
/// later edit. A missing comment is always worth asking about: the import may
/// have been undone or closed without saving.
fn review_loss(document: &pdfxi_core::Document, current: &[u8], known: bool) -> Option<String> {
    let difference = std::str::from_utf8(current)
        .ok()
        .and_then(|xml| xfdf_difference(document, xml).ok());
    let Some(difference) = difference else {
        return Some("The review file could not be read. Check it before replacing it.".to_owned());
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
fn read_optional(path: &Path) -> Result<Option<Vec<u8>>, String> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("Could not read {}: {error}", path.display())),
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
        let file = options.open(&path).map_err(|error| {
            format!("Another viewer may be sharing this review. Try again. ({error})")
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
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
            "../../target/tmp/shared-review/{tag}-{}",
            std::process::id()
        ));
        // The shared folder refuses paths containing "..".
        let dir = std::path::absolute(dir).expect("absolute path");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("shared folder");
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
        assert!(ann.sync_review_to_shared_folder().is_err());
        assert!(!dir.join("review.xfdf").exists());
        drop(lock);
        ann.sync_review_to_shared_folder().expect("free again");
        assert!(!dir.join("review.xfdf.lock").exists(), "no lock is left");
        assert!(!dir.join("review.xfdf.tmp").exists(), "no scratch is left");
        drop(ann);
        std::fs::remove_dir_all(dir).expect("cleanup");
    }

    /// Offscreen pictures for the BUG-202 visual review.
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
                for state in ["conflict", "shared"] {
                    let dir = shared_dir("pictures");
                    let (mut ann, mut ben) = (reviewer(&dir), reviewer(&dir));
                    note(&mut ann, "ann", "Keep this");
                    ann.sync_review_to_shared_folder().expect("share");
                    ben.sync_review_to_shared_folder().expect_err("conflict");
                    if state == "shared" {
                        ben.import_review_from_shared_folder().expect("import");
                        ben.sync_review_to_shared_folder().expect("share");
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
