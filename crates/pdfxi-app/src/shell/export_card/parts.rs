//! Publish already-rendered page buffers only to a fully reserved set of names.

use std::fs::{File, OpenOptions};
use std::io;
use std::path::PathBuf;

pub(super) fn write_pages(
    pages: &[(PathBuf, &[u8])],
    mut write: impl FnMut(&mut File, &[u8]) -> io::Result<()>,
) -> io::Result<()> {
    for (path, _) in pages {
        if path.try_exists()? {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
    }
    // The picker approved only the stem. Exclusive creation, not preflight,
    // guards against another export claiming a name in the meantime.
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::share_mode(&mut options, 0);
    let mut reserved = Vec::with_capacity(pages.len());
    let result = (|| {
        for (path, _) in pages {
            reserved.push(options.open(path)?);
        }
        for (file, (_, bytes)) in reserved.iter_mut().zip(pages) {
            write(file, bytes)?;
            file.sync_all()?;
        }
        Ok(())
    })();
    if let Err(error) = result {
        let mut cleanup = None;
        for (file, (path, _)) in reserved.into_iter().zip(pages) {
            drop(file);
            if let Err(failure) = std::fs::remove_file(path) {
                cleanup = Some(failure);
            }
        }
        if let Some(failure) = cleanup {
            return Err(io::Error::other(format!(
                "{error}; rollback failed: {failure}"
            )));
        }
        return Err(error);
    }
    Ok(())
}
