//! New PDF outputs are never implicit replacements. Suggestions are advisory;
//! exclusive creation protects the destination even if it appears mid-job.

use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::tabs::normalize_path_key;
use crate::ui::PdfxiApp;

fn output_key(path: &Path) -> String {
    // Resolve aliases of the directory even when a tab's file was removed.
    let parent = path.parent().filter(|p| !p.as_os_str().is_empty());
    if let Some(name) = path.file_name()
        && let Ok(directory) = parent.unwrap_or(Path::new(".")).canonicalize()
    {
        return normalize_path_key(&directory.join(name));
    }
    normalize_path_key(path)
}

impl PdfxiApp {
    /// Suggest an unoccupied sibling without reserving it or truncating a file.
    pub(super) fn suggest_new_pdf(&self, preferred: &Path) -> Option<PathBuf> {
        self.suggest_new_pdfs(&[preferred.to_path_buf()])?.pop()
    }

    /// Suggest one unoccupied name per entry, all sharing the same number.
    pub(super) fn suggest_new_pdfs(&self, preferred: &[PathBuf]) -> Option<Vec<PathBuf>> {
        let open: Vec<_> = self
            .state
            .tabs()
            .filter_map(|tab| tab.path())
            .map(output_key)
            .collect();
        'number: for number in 1..=100 {
            let mut names = Vec::with_capacity(preferred.len());
            for path in preferred {
                let mut name = path.file_stem()?.to_owned();
                if number > 1 {
                    name.push(format!(" ({number})"));
                }
                name.push(".pdf");
                let candidate = path.with_file_name(name);
                match candidate.symlink_metadata() {
                    Ok(_) => continue 'number,
                    Err(error) if error.kind() == io::ErrorKind::NotFound => {
                        if open.contains(&output_key(&candidate)) {
                            continue 'number;
                        }
                    }
                    Err(_) => return None,
                }
                names.push(candidate);
            }
            return Some(names);
        }
        None
    }

    /// Publish only to a new file. An existing name requires another selection,
    /// even if the native save dialog previously offered to replace it.
    pub(super) fn write_new_pdf(&self, path: &Path, bytes: &[u8]) -> Result<(), String> {
        let key = output_key(path);
        if self
            .state
            .tabs()
            .filter_map(|tab| tab.path())
            .any(|p| output_key(p) == key)
        {
            return Err("That document is open. Choose a new PDF name.".into());
        }
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("Could not create {}: {error}", parent.display()))?;
        }
        let mut file = std::fs::File::create_new(path).map_err(|error| {
            if error.kind() == io::ErrorKind::AlreadyExists {
                "That file already exists. Choose a new PDF name.".to_owned()
            } else {
                format!("Could not create {}: {error}", path.display())
            }
        })?;
        file.write_all(bytes)
            .and_then(|()| file.sync_all())
            .map_err(|error| {
                format!(
                    "Could not finish {}: {error}. Check for an incomplete file before retrying.",
                    path.display()
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_late_collision_or_alias_never_truncates_the_destination() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("pdfxi-output-{}-{nonce}", std::process::id()));
        std::fs::create_dir(&dir).expect("private test directory");
        let path = dir.join("report.pdf");
        let alias = dir.join("alias.pdf");
        let app = PdfxiApp::new();
        let suggestion = app.suggest_new_pdf(&path).expect("free sibling");
        assert_eq!(suggestion, path);
        std::fs::write(&path, b"another writer").expect("concurrent writer");
        std::fs::hard_link(&path, &alias).expect("hard link");
        for candidate in [&suggestion, &alias] {
            assert!(app.write_new_pdf(candidate, b"replacement").is_err());
            assert_eq!(
                std::fs::read(candidate).expect("original"),
                b"another writer"
            );
        }
        assert_eq!(app.suggest_new_pdf(&path), Some(dir.join("report (2).pdf")));
        std::fs::remove_dir_all(dir).expect("remove synthetic outputs");
    }
}
