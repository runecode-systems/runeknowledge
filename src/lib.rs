//! Read and splice a direct Markdown child of a trusted local directory.

use std::ffi::OsStr;
use std::fmt;
use std::fs::{self, File, Metadata, OpenOptions, Permissions, TryLockError};
use std::io::{self, Read, Write};
use std::ops::Range;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub enum Error {
    Invalid(&'static str),
    Busy,
    Stale,
    Io(io::Error),
    Unknown(io::Error),
    CommittedDurabilityUnconfirmed(io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(reason) => f.write_str(reason),
            Self::Busy => f.write_str("Notebook is busy"),
            Self::Stale => f.write_str("stale snapshot or changed path; reread before retrying"),
            Self::Io(error) => write!(f, "I/O error before commit: {error}"),
            Self::Unknown(error) => {
                write!(f, "commit outcome unknown; reread before retrying: {error}")
            }
            Self::CommittedDurabilityUnconfirmed(error) => {
                write!(
                    f,
                    "committed, durability unconfirmed; reread before retrying: {error}"
                )
            }
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error)
            | Self::Unknown(error)
            | Self::CommittedDurabilityUnconfirmed(error) => Some(error),
            _ => None,
        }
    }
}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Save {
    Unchanged,
    Committed,
}

struct Notebook {
    root: PathBuf,
    directory: File,
    target: PathBuf,
}

impl Notebook {
    fn open(root: &Path, name: &OsStr) -> Result<Self, Error> {
        let name_bytes = name.as_bytes();
        if name_bytes.contains(&b'/')
            || name_bytes.contains(&b'\\')
            || Path::new(name).extension() != Some(OsStr::new("md"))
        {
            return Err(Error::Invalid("expected one direct .md filename"));
        }
        let root_metadata = directory_metadata(root)?;
        let directory = File::open(root)?;
        if !same_identity(&root_metadata, &directory.metadata()?) {
            return Err(Error::Stale);
        }

        Ok(Self {
            root: root.to_owned(),
            directory,
            target: root.join(name),
        })
    }

    fn check_root(&self) -> Result<(), Error> {
        let current = directory_metadata(&self.root)?;
        if !same_identity(&self.directory.metadata()?, &current) {
            return Err(Error::Stale);
        }
        Ok(())
    }

    fn snapshot(&self) -> Result<(Metadata, Vec<u8>), Error> {
        self.check_root()?;
        let before = regular_metadata(&self.target)?;
        let mut target = File::open(&self.target)?;
        let opened = target.metadata()?;
        check_target(&opened)?;
        if !same_identity(&before, &opened) {
            return Err(Error::Stale);
        }

        let mut bytes = Vec::new();
        target.read_to_end(&mut bytes)?;
        self.check_root()?;
        let current = regular_metadata(&self.target)?;
        if !same_identity(&opened, &current) {
            return Err(Error::Stale);
        }
        Ok((current, bytes))
    }
}

fn directory_metadata(root: &Path) -> Result<Metadata, Error> {
    // Inspect the raw components before Path can normalize away embedded dots.
    let bytes = root.as_os_str().as_bytes();
    if !root.is_absolute()
        || bytes
            .split(|&byte| byte == b'/')
            .any(|part| part == b"." || part == b"..")
    {
        return Err(Error::Invalid(
            "expected an absolute Notebook path without dot components",
        ));
    }

    let mut prefix = PathBuf::from("/");
    let mut metadata = fs::symlink_metadata(&prefix)?;
    for part in bytes
        .split(|&byte| byte == b'/')
        .filter(|part| !part.is_empty())
    {
        prefix.push(OsStr::from_bytes(part));
        metadata = fs::symlink_metadata(&prefix)?;
        if !metadata.is_dir() {
            return Err(Error::Invalid(
                "Notebook path must contain only real directories",
            ));
        }
    }
    Ok(metadata)
}

fn regular_metadata(path: &Path) -> Result<Metadata, Error> {
    let metadata = fs::symlink_metadata(path)?;
    check_target(&metadata)?;
    Ok(metadata)
}

fn check_target(metadata: &Metadata) -> Result<(), Error> {
    if !metadata.is_file() || metadata.nlink() != 1 {
        return Err(Error::Invalid(
            "Markdown target must be a regular file with one link",
        ));
    }
    Ok(())
}

fn same_identity(left: &Metadata, right: &Metadata) -> bool {
    left.dev() == right.dev() && left.ino() == right.ino()
}

/// Read the existing UTF-8 file exactly as stored.
pub fn read(root: &Path, name: &OsStr) -> Result<Vec<u8>, Error> {
    let (_, bytes) = Notebook::open(root, name)?.snapshot()?;
    utf8(&bytes)?;
    Ok(bytes)
}

fn utf8(bytes: &[u8]) -> Result<&str, Error> {
    str::from_utf8(bytes).map_err(|_| Error::Invalid("expected valid UTF-8"))
}

/// Compare the full caller snapshot and replace the specified half-open byte range.
pub fn splice(
    root: &Path,
    name: &OsStr,
    range: Range<usize>,
    base: &[u8],
    replacement: &[u8],
) -> Result<Save, Error> {
    splice_with(root, name, range, base, replacement, |_| Ok(()))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SaveStep {
    Write,
    TempSync,
    Rename,
    ParentSync,
}

fn splice_with(
    root: &Path,
    name: &OsStr,
    range: Range<usize>,
    base: &[u8],
    replacement: &[u8],
    mut checkpoint: impl FnMut(SaveStep) -> io::Result<()>,
) -> Result<Save, Error> {
    let prior = utf8(base)?;
    utf8(replacement)?;
    if prior.get(range.clone()).is_none() {
        return Err(Error::Invalid(
            "expected an ordered byte range on UTF-8 boundaries",
        ));
    }

    let notebook = Notebook::open(root, name)?;
    let _lock = DirectoryLock::acquire(&notebook.directory)?;

    let (original, current) = notebook.snapshot()?;
    if current != base {
        return Err(Error::Stale);
    }
    if base[range.clone()] == *replacement {
        return Ok(Save::Unchanged);
    }

    let mut staged = Staged::create(&notebook.root)?;
    staged.file.write_all(&base[..range.start])?;
    checkpoint(SaveStep::Write)?;
    staged.file.write_all(replacement)?;
    staged.file.write_all(&base[range.end..])?;
    let mode = original.mode() & 0o777;
    staged.file.set_permissions(Permissions::from_mode(mode))?;
    checkpoint(SaveStep::TempSync)?;
    staged.file.sync_all()?;

    let (latest, contents) = notebook.snapshot().map_err(|error| match error {
        Error::Invalid(_) => Error::Stale,
        Error::Io(ref io_error) if io_error.kind() == io::ErrorKind::NotFound => Error::Stale,
        other => other,
    })?;
    if !same_identity(&original, &latest) || latest.mode() & 0o777 != mode || contents != base {
        return Err(Error::Stale);
    }

    checkpoint(SaveStep::Rename)
        .and_then(|()| fs::rename(&staged.path, &notebook.target))
        .map_err(rename_error)?;
    staged.renamed = true;

    checkpoint(SaveStep::ParentSync)
        .and_then(|()| notebook.directory.sync_all())
        .map_err(Error::CommittedDurabilityUnconfirmed)?;
    Ok(Save::Committed)
}

struct DirectoryLock<'a>(&'a File);

impl<'a> DirectoryLock<'a> {
    fn acquire(directory: &'a File) -> Result<Self, Error> {
        match directory.try_lock() {
            Ok(()) => Ok(Self(directory)),
            Err(TryLockError::WouldBlock) => Err(Error::Busy),
            Err(TryLockError::Error(error)) => Err(error.into()),
        }
    }
}

impl Drop for DirectoryLock<'_> {
    fn drop(&mut self) {
        // A concurrently forked process may briefly retain the descriptor before exec.
        // Explicitly unlock here; closing the directory is the fallback.
        let _ = self.0.unlock();
    }
}

fn rename_error(error: io::Error) -> Error {
    use io::ErrorKind::*;
    match error.kind() {
        PermissionDenied | NotFound | AlreadyExists | IsADirectory | NotADirectory
        | DirectoryNotEmpty | InvalidInput | ReadOnlyFilesystem | CrossesDevices => {
            Error::Io(error)
        }
        // In particular, an I/O failure can leave the rename outcome ambiguous.
        _ => Error::Unknown(error),
    }
}

struct Staged {
    path: PathBuf,
    file: File,
    renamed: bool,
}

impl Staged {
    fn create(root: &Path) -> io::Result<Self> {
        for attempt in 0..128 {
            let path = root.join(format!(".rk-{}-{attempt}.tmp", std::process::id()));
            match OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&path)
            {
                Ok(file) => {
                    return Ok(Self {
                        path,
                        file,
                        renamed: false,
                    });
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
        }
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "all temporary names are occupied",
        ))
    }
}

impl Drop for Staged {
    fn drop(&mut self) {
        if !self.renamed
            && let (Ok(opened), Ok(current)) =
                (self.file.metadata(), fs::symlink_metadata(&self.path))
            && same_identity(&opened, &current)
        {
            let _ = fs::remove_file(&self.path);
        }
    }
}

#[cfg(test)]
#[path = "../tests/common/mod.rs"]
mod fixture;

#[cfg(test)]
mod tests;
