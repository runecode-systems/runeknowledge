//! Inspect and edit Markdown in a trusted local directory.

use std::ffi::OsStr;
use std::fmt;
use std::fs::{self, File, Metadata, OpenOptions, Permissions, TryLockError};
use std::io::{self, Read, Write};
use std::ops::Range;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

mod backlinks;
mod desktop_save;
use desktop_save::Child;
pub use desktop_save::{
    DraftStore, DraftVersion, EditableSource, NewNote, PublicationEvidence, PublicationInspection,
    RecoveredDraft, RetainedComparison, is_sketch_asset_name, read_bound_note,
};
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
pub mod index;
mod resolve;
mod search;
#[doc(hidden)]
pub use backlinks::experimental::experimental_stable_link;
pub use backlinks::{Backlink, BacklinkResults, backlinks, backlinks_listed};
#[doc(hidden)]
pub use resolve::collection::experimental_resolve;
pub use resolve::{Resolution, resolve};
pub use search::{
    ListedHit, ListedMatch, ListedSearch, SearchHit, SearchResults, SearchSource, search,
    search_listed,
};

const INDEX_INPUT_LIMIT: &str = "Notebook exceeds the cache input size limit";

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

#[derive(Debug)]
pub struct Listing {
    pub paths: Vec<String>,
    pub diagnostics: Vec<ListDiagnostic>,
}

#[derive(Debug)]
pub struct ListDiagnostic {
    pub path: PathBuf,
    pub error: Error,
}

struct Notebook {
    root: PathBuf,
    directory: File,
}

impl Notebook {
    fn open(root: &Path) -> Result<Self, Error> {
        let root_metadata = directory_metadata(root)?;
        let directory = File::open(root)?;
        if !same_identity(&root_metadata, &directory.metadata()?) {
            return Err(Error::Stale);
        }

        Ok(Self {
            root: root.to_owned(),
            directory,
        })
    }

    fn check_root(&self) -> Result<(), Error> {
        let current = directory_metadata(&self.root)?;
        if !same_identity(&self.directory.metadata()?, &current) {
            return Err(Error::Stale);
        }
        Ok(())
    }

    fn check_parent(&self, target: &Path) -> Result<(), Error> {
        self.check_root()?;
        if let Some(parent) = target.parent().filter(|&parent| parent != self.root) {
            directory_metadata(parent)?;
        }
        Ok(())
    }

    fn snapshot(&self, target: &Path) -> Result<(Metadata, Vec<u8>), Error> {
        self.snapshot_with_budget(target, None)
    }

    fn snapshot_with_budget(
        &self,
        target: &Path,
        remaining: Option<&mut usize>,
    ) -> Result<(Metadata, Vec<u8>), Error> {
        self.snapshot_with_limit(target, remaining, INDEX_INPUT_LIMIT)
    }

    fn snapshot_with_limit(
        &self,
        target: &Path,
        remaining: Option<&mut usize>,
        limit_error: &'static str,
    ) -> Result<(Metadata, Vec<u8>), Error> {
        let (mut file, opened) = self.open_note(target)?;
        let mut bytes = Vec::new();
        let bounded = remaining.is_some();
        if let Some(remaining) = remaining {
            // Reserve the read allowance even if a partial read fails.
            let size = usize::try_from(opened.len()).map_err(|_| Error::Invalid(limit_error))?;
            *remaining = remaining
                .checked_sub(size)
                .ok_or(Error::Invalid(limit_error))?;
            file.take(opened.len()).read_to_end(&mut bytes)?;
        } else {
            file.read_to_end(&mut bytes)?;
        }
        self.check_parent(target)?;
        let current = regular_metadata(target)?;
        if !same_identity(&opened, &current)
            || (bounded && (bytes.len() as u64 != opened.len() || current.len() != opened.len()))
        {
            return Err(Error::Stale);
        }
        Ok((current, bytes))
    }

    fn open_note(&self, target: &Path) -> Result<(File, Metadata), Error> {
        self.check_parent(target)?;
        let before = regular_metadata(target)?;
        let file = File::open(target)?;
        let opened = file.metadata()?;
        check_target(&opened)?;
        if !same_identity(&before, &opened) {
            return Err(Error::Stale);
        }
        Ok((file, opened))
    }

    fn read(&self, name: &Path) -> Result<String, Error> {
        let (_, bytes) = self.snapshot(&self.root.join(name))?;
        String::from_utf8(bytes).map_err(|_| Error::Invalid("expected valid UTF-8"))
    }

    fn check_inspection_root(&self) -> Result<(), Error> {
        self.check_root().map_err(|error| match error {
            Error::Invalid(_) => Error::Stale,
            Error::Io(ref cause) if cause.kind() == io::ErrorKind::NotFound => Error::Stale,
            other => other,
        })
    }

    fn inspect(
        &self,
        mut visit: impl FnMut(&str, &str) -> Result<(), Error>,
    ) -> Result<Vec<ListDiagnostic>, Error> {
        self.inspect_with(
            |entry, path| Self::inspect_entry(entry, path, |name| visit(name, &self.read(path)?)),
            |_| false,
        )
    }

    fn inspect_with(
        &self,
        mut inspect_entry: impl FnMut(&fs::DirEntry, &Path) -> Result<bool, Error>,
        stop: impl Fn(&Error) -> bool,
    ) -> Result<Vec<ListDiagnostic>, Error> {
        let mut diagnostics = Vec::new();
        let mut directories = vec![PathBuf::new()];
        'scan: while let Some(relative) = directories.pop() {
            let directory = self.root.join(&relative);
            let entries = match directory_metadata(&directory)
                .and_then(|_| fs::read_dir(directory).map_err(Error::from))
            {
                Ok(entries) => entries,
                Err(error) if relative.as_os_str().is_empty() => return Err(error),
                Err(error) => {
                    diagnostics.push(ListDiagnostic {
                        path: relative,
                        error,
                    });
                    continue;
                }
            };
            for entry in entries {
                let entry = match entry {
                    Ok(entry) => entry,
                    Err(error) => {
                        diagnostics.push(ListDiagnostic {
                            path: relative.clone(),
                            error: error.into(),
                        });
                        continue;
                    }
                };
                let path = relative.join(entry.file_name());
                match inspect_entry(&entry, &path) {
                    Ok(true) => directories.push(path),
                    Ok(false) => {}
                    Err(error) => {
                        let stop_scan = stop(&error);
                        diagnostics.push(ListDiagnostic { path, error });
                        if stop_scan {
                            break 'scan;
                        }
                    }
                }
            }
        }
        diagnostics.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(diagnostics)
    }

    fn inspect_entry(
        entry: &fs::DirEntry,
        path: &Path,
        visit: impl FnOnce(&str) -> Result<(), Error>,
    ) -> Result<bool, Error> {
        let kind = entry.file_type()?;
        if kind.is_symlink() {
            return Err(Error::Invalid("symbolic links are unsafe"));
        }
        if !kind.is_dir() && !kind.is_file() {
            return Err(Error::Invalid("expected a real directory or regular file"));
        }
        let name = relative_path(path.as_os_str())?;
        if kind.is_file() && path.extension() == Some(OsStr::new("md")) {
            visit(name)?;
        }
        Ok(kind.is_dir())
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

fn same_generation(before: &Metadata, after: &Metadata) -> bool {
    same_identity(before, after)
        && before.nlink() == after.nlink()
        && before.mode() == after.mode()
        && before.len() == after.len()
        && (before.ctime(), before.ctime_nsec()) == (after.ctime(), after.ctime_nsec())
        && (before.mtime(), before.mtime_nsec()) == (after.mtime(), after.mtime_nsec())
}

fn direct_markdown_name(name: &OsStr) -> Result<&Path, Error> {
    let name_bytes = name.as_bytes();
    let path = Path::new(name);
    if name_bytes.contains(&b'/')
        || name_bytes.contains(&b'\\')
        || path.extension() != Some(OsStr::new("md"))
    {
        return Err(Error::Invalid("expected one direct .md filename"));
    }
    Ok(path)
}

fn relative_path(name: &OsStr) -> Result<&str, Error> {
    let name = name
        .to_str()
        .ok_or(Error::Invalid("expected a valid UTF-8 relative path"))?;
    if name.split('/').any(|part| {
        matches!(part, "" | "." | "..") || part.chars().any(|c| c == '\\' || c.is_control())
    }) {
        return Err(Error::Invalid("expected an unambiguous relative path"));
    }
    Ok(name)
}

/// Inspect a stable local Notebook without writing. Paths are sorted by UTF-8 bytes.
pub fn list(root: &Path) -> Result<Listing, Error> {
    let mut paths = Vec::new();
    let diagnostics = inspect(root, |path, _| {
        paths.push(path.to_owned());
        Ok(())
    })?;
    paths.sort_unstable();
    Ok(Listing { paths, diagnostics })
}

fn inspect(
    root: &Path,
    visit: impl FnMut(&str, &str) -> Result<(), Error>,
) -> Result<Vec<ListDiagnostic>, Error> {
    let notebook = Notebook::open(root)?;
    notebook.check_inspection_root()?;
    let result = notebook.inspect(visit);
    notebook.check_inspection_root()?;
    result
}

/// Read the existing UTF-8 file at a relative Markdown path exactly as stored.
pub fn read(root: &Path, name: &OsStr) -> Result<Vec<u8>, Error> {
    let path = if name.as_bytes().contains(&b'/') {
        let path = Path::new(relative_path(name)?);
        if path.extension() != Some(OsStr::new("md")) {
            return Err(Error::Invalid("expected a relative .md path"));
        }
        path
    } else {
        direct_markdown_name(name)?
    };
    Notebook::open(root)?.read(path).map(String::into_bytes)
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
    Stage,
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
    checkpoint: impl FnMut(SaveStep) -> io::Result<()>,
) -> Result<Save, Error> {
    splice_with_validation(root, name, range, base, replacement, checkpoint, |_, _| {
        Ok(())
    })
}

enum ValidationStep<'a> {
    Inspect,
    Prepared(&'a Metadata),
    BeforeWrite(
        &'a Metadata,
        #[cfg_attr(not(test), allow(dead_code))] &'a File,
    ),
    BeforeRename(&'a Metadata),
}

fn splice_with_validation(
    root: &Path,
    name: &OsStr,
    range: Range<usize>,
    base: &[u8],
    replacement: &[u8],
    checkpoint: impl FnMut(SaveStep) -> io::Result<()>,
    validate: impl FnMut(&Notebook, ValidationStep<'_>) -> Result<(), Error>,
) -> Result<Save, Error> {
    validate_splice(&range, base, replacement)?;
    let name = direct_markdown_name(name)?;
    let notebook = Notebook::open(root)?;
    let target = Child::Path(root.join(name));
    commit(
        &notebook,
        &target,
        range,
        base,
        replacement,
        checkpoint,
        validate,
    )
}

fn validate_splice(range: &Range<usize>, base: &[u8], replacement: &[u8]) -> Result<(), Error> {
    let prior = utf8(base)?;
    utf8(replacement)?;
    if prior.get(range.clone()).is_none() {
        return Err(Error::Invalid(
            "expected an ordered byte range on UTF-8 boundaries",
        ));
    }

    Ok(())
}

fn commit(
    notebook: &Notebook,
    target: &Child<'_>,
    range: Range<usize>,
    base: &[u8],
    replacement: &[u8],
    mut checkpoint: impl FnMut(SaveStep) -> io::Result<()>,
    mut validate: impl FnMut(&Notebook, ValidationStep<'_>) -> Result<(), Error>,
) -> Result<Save, Error> {
    let _lock = DirectoryLock::acquire(&notebook.directory)?;
    if target.is_pinned() {
        checkpoint(SaveStep::Stage)?;
        validate(notebook, ValidationStep::Inspect)?;
    }
    let (original, current) = target.snapshot(notebook)?;
    if target.is_pinned() {
        validate(notebook, ValidationStep::Prepared(&original))?;
    }
    if current != base {
        return Err(Error::Stale);
    }
    if base[range.clone()] == *replacement {
        return Ok(Save::Unchanged);
    }

    let mut staged = Staged::create(&notebook.root, target)?;
    // The proof can bind the reserved inode before any replacement bytes are written.
    validate(
        notebook,
        ValidationStep::BeforeWrite(&original, &staged.file),
    )?;
    if target.is_pinned() {
        checkpoint(SaveStep::Write)?;
        validate(
            notebook,
            ValidationStep::BeforeWrite(&original, &staged.file),
        )?;
    }
    staged.file.write_all(&base[..range.start])?;
    if !target.is_pinned() {
        checkpoint(SaveStep::Write)?;
    }
    staged.file.write_all(replacement)?;
    staged.file.write_all(&base[range.end..])?;
    let mode = original.mode() & 0o777;
    staged.file.set_permissions(Permissions::from_mode(mode))?;
    let staged_generation = target
        .is_pinned()
        .then(|| staged.file.metadata())
        .transpose()?;
    checkpoint(SaveStep::TempSync)?;
    if target.is_pinned() {
        validate(
            notebook,
            ValidationStep::BeforeWrite(&original, &staged.file),
        )?;
    }
    staged.file.sync_all()?;

    if let Some(staged_generation) = staged_generation {
        checkpoint(SaveStep::Rename).map_err(rename_error)?;
        validate(notebook, ValidationStep::Inspect)?;
        let (latest, contents) = target.snapshot(notebook)?;
        validate(notebook, ValidationStep::BeforeRename(&latest))?;
        if contents != base
            || staged_generation.nlink() != 1
            || !same_generation(&staged_generation, &staged.file.metadata()?)
            || !staged.path.owns(&staged.file)
        {
            return Err(Error::Stale);
        }
    } else {
        validate(notebook, ValidationStep::BeforeRename(&original))?;
        let (latest, contents) = target.snapshot(notebook).map_err(|error| match error {
            Error::Invalid(_) => Error::Stale,
            Error::Io(ref io_error) if io_error.kind() == io::ErrorKind::NotFound => Error::Stale,
            other => other,
        })?;
        if !same_identity(&original, &latest) || latest.mode() & 0o777 != mode || contents != base {
            return Err(Error::Stale);
        }
        checkpoint(SaveStep::Rename).map_err(rename_error)?;
    }
    staged.path.rename(target).map_err(rename_error)?;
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

struct Staged<'a> {
    path: Child<'a>,
    file: File,
    renamed: bool,
}

impl<'a> Staged<'a> {
    fn create(root: &Path, target: &Child<'a>) -> io::Result<Self> {
        for attempt in 0..128 {
            let name = format!(".rk-{}-{attempt}.tmp", std::process::id());
            let path = target.sibling(root, &name);
            match path.create() {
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

impl Drop for Staged<'_> {
    fn drop(&mut self) {
        if !self.renamed && self.path.owns(&self.file) {
            let _ = self.path.remove();
        }
    }
}

#[cfg(test)]
#[path = "../tests/common/mod.rs"]
mod fixture;

#[cfg(test)]
mod tests;
