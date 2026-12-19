use std::ffi::OsStr;
use std::fs::{self, File, Metadata};
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use crate::notebook::{Error, NotebookFs};

pub(crate) struct LocalFs;

impl NotebookFs for LocalFs {
    type Identity = File;

    fn identify(&self, root: &Path) -> Result<File, Error> {
        let before = directory_metadata(root).map_err(|_| Error::CannotOpen)?;
        let directory = File::open(root).map_err(|_| Error::CannotOpen)?;
        let opened = directory.metadata().map_err(|_| Error::CannotOpen)?;
        if !same_directory(&before, &opened) || !self.matches(root, &directory) {
            return Err(Error::NotebookChanged);
        }
        // Keep the directory open so a removed root's inode cannot be recycled
        // while the session (or an in-flight read) still refers to it.
        Ok(directory)
    }

    fn matches(&self, root: &Path, identity: &File) -> bool {
        directory_metadata(root)
            .and_then(|current| Ok(same_directory(&identity.metadata()?, &current)))
            .unwrap_or(false)
    }

    fn list(&self, root: &Path) -> Result<runeknowledge::Listing, Error> {
        runeknowledge::list(root).map_err(|error| match error {
            runeknowledge::Error::Stale => Error::NotebookChanged,
            _ => Error::CannotOpen,
        })
    }

    fn editable(
        &self,
        root: &Path,
        identity: &File,
        path: &str,
    ) -> Option<runeknowledge::EditableSource> {
        runeknowledge::EditableSource::capture_for_recovery(root, identity, path).ok()
    }

    fn read(&self, root: &Path, identity: &File, path: &OsStr) -> Result<Vec<u8>, Error> {
        runeknowledge::read_bound_note(root, identity, path.to_str().ok_or(Error::CannotRead)?)
            .map_err(|_| Error::CannotRead)
    }
}

fn directory_metadata(root: &Path) -> io::Result<Metadata> {
    let invalid = || io::Error::from(io::ErrorKind::InvalidInput);
    if !root.is_absolute() {
        return Err(invalid());
    }
    let parents: Vec<_> = root.ancestors().skip(1).collect();
    for parent in parents.into_iter().rev() {
        if !fs::symlink_metadata(parent)?.is_dir() {
            return Err(invalid());
        }
    }
    let metadata = fs::symlink_metadata(root)?;
    if !metadata.is_dir() {
        return Err(invalid());
    }
    Ok(metadata)
}

fn same_directory(left: &Metadata, right: &Metadata) -> bool {
    left.is_dir() && right.is_dir() && left.dev() == right.dev() && left.ino() == right.ino()
}
