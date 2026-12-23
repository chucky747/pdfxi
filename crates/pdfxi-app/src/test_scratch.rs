//! Scratch folders for unit tests that clean up after themselves.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Folders this test made. The test runner gives each test its own thread, so
/// they are removed when the test ends, also when it fails.
struct Folders(Vec<PathBuf>);

impl Drop for Folders {
    fn drop(&mut self) {
        for folder in &self.0 {
            // A worker the test started may still be closing its file.
            for _ in 0..50 {
                if std::fs::remove_dir_all(folder).is_ok() || !folder.exists() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        }
    }
}

thread_local! {
    static FOLDERS: RefCell<Folders> = const { RefCell::new(Folders(Vec::new())) };
}

/// A new private folder under the lane's temporary directory.
pub(crate) fn folder(tag: &str) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let unique = NEXT.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("pdfxi-{}-{unique}-{tag}", std::process::id()));
    std::fs::create_dir(&path).expect("create a private test folder");
    FOLDERS.with(|folders| folders.borrow_mut().0.push(path.clone()));
    path
}

/// A path for `name` inside a new private folder.
pub(crate) fn file(name: impl AsRef<Path>) -> PathBuf {
    folder("file").join(name)
}

#[test]
fn a_test_folder_is_removed_when_its_test_ends_or_fails() {
    let mine = folder("kept");
    for fails in [false, true] {
        let test = std::thread::spawn(move || {
            let path = file("generated.pdf");
            std::fs::write(&path, b"synthetic").expect("write");
            if fails {
                std::panic::resume_unwind(Box::new(path));
            }
            path
        });
        let path = match test.join() {
            Ok(path) => path,
            Err(failure) => *failure.downcast::<PathBuf>().expect("the path"),
        };
        assert!(!path.parent().expect("folder").exists(), "fails: {fails}");
    }
    assert!(mine.is_dir(), "another test's end does not touch this one");
}
