//! Disposable SQLite indexes in trusted, stable local directories on macOS arm64.

use crate::{
    DirectoryLock, Error, INDEX_INPUT_LIMIT, ListDiagnostic, Notebook, SaveStep, SearchResults,
    Staged, directory_metadata, rename_error, same_identity, search::validate_phrase,
};
use std::collections::BTreeMap;
use std::ffi::{CString, OsStr, c_char, c_int, c_uint};
use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

type Snapshot = BTreeMap<String, String>;
type Binding = (PathBuf, u64, u64);

const MAX_IMAGE_BYTES: u64 = 64 * 1024 * 1024;
const MAX_SOURCE_BYTES: usize = 16 * 1024 * 1024;

mod image;

#[derive(Debug)]
pub enum IndexError {
    Filesystem(Error),
    Incomplete(Vec<ListDiagnostic>),
    Unusable,
}

/// The relationship of a usable cache to a complete Notebook inspection.
#[derive(Debug, PartialEq, Eq)]
pub enum Freshness {
    Current,
    Stale,
}

impl From<Error> for IndexError {
    fn from(error: Error) -> Self {
        Self::Filesystem(error)
    }
}

impl From<io::Error> for IndexError {
    fn from(error: io::Error) -> Self {
        Self::Filesystem(error.into())
    }
}

struct Cache<'a> {
    target: &'a Path,
    parent: Notebook,
}

impl<'a> Cache<'a> {
    fn open(notebook: &Notebook, target: &'a Path) -> Result<Self, Error> {
        let bytes = target.as_os_str().as_bytes();
        let name = target
            .file_name()
            .filter(|_| {
                target.is_absolute()
                    && !bytes.ends_with(b"/")
                    && !bytes
                        .split(|&byte| byte == b'/')
                        .any(|part| part == b"." || part == b".." || part.contains(&0))
            })
            .ok_or(Error::Invalid(
                "expected an absolute cache file path without dot components",
            ))?;
        let name = name.as_bytes();
        if name
            .get(..4)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case(b".rk-"))
            || [b"-journal".as_slice(), b"-wal", b"-shm"]
                .iter()
                .any(|suffix| {
                    name.get(name.len().saturating_sub(suffix.len())..)
                        .is_some_and(|tail| tail.eq_ignore_ascii_case(suffix))
                })
        {
            return Err(Error::Invalid("cache file name is reserved"));
        }

        let parent = Notebook::open(target.parent().expect("absolute file path has a parent"))?;
        let cache = Self { target, parent };
        cache.check_external(notebook)?;
        Ok(cache)
    }

    fn check_external(&self, notebook: &Notebook) -> Result<(), Error> {
        notebook.check_inspection_root()?;
        self.parent.check_inspection_root()?;
        let root = notebook.directory.metadata()?;
        for directory in self.parent.root.ancestors() {
            if same_identity(&root, &directory_metadata(directory)?) {
                return Err(Error::Invalid("cache parent must be outside the Notebook"));
            }
        }
        Ok(())
    }

    fn check_sidecars(&self) -> Result<(), IndexError> {
        for suffix in ["-journal", "-wal", "-shm"] {
            let mut name = self.target.as_os_str().to_owned();
            name.push(suffix);
            if metadata(Path::new(&name))?.is_some() {
                return Err(IndexError::Unusable);
            }
        }
        Ok(())
    }

    fn generation(&self) -> Result<Option<Metadata>, IndexError> {
        self.check_sidecars()?;
        let current = metadata(self.target)?;
        if current
            .as_ref()
            .is_some_and(|info| !info.is_file() || info.nlink() != 1)
        {
            return Err(Error::Invalid("cache must be a regular file with one link").into());
        }
        Ok(current)
    }

    fn recheck_generation(
        &self,
        original: Option<&Metadata>,
        notebook: &Notebook,
    ) -> Result<(), IndexError> {
        self.check_external(notebook)?;
        let current = self.generation().map_err(|error| match error {
            IndexError::Unusable | IndexError::Filesystem(Error::Invalid(_)) => {
                IndexError::from(Error::Stale)
            }
            other => other,
        })?;
        match (original, current) {
            (None, None) => Ok(()),
            (Some(before), Some(after)) if same_generation(before, &after) => Ok(()),
            _ => Err(Error::Stale.into()),
        }
    }

    fn read<T>(
        &self,
        notebook: &Notebook,
        read: impl FnOnce(&[u8], &Binding) -> rusqlite::Result<T>,
    ) -> Result<(File, Metadata, T), IndexError> {
        let binding = binding(notebook)?;
        let Some(before) = self.generation()? else {
            self.recheck_generation(None, notebook)?;
            return Err(IndexError::Unusable);
        };
        let (file, bytes) = read_image(self.target, &before)?;
        let result = read(&bytes, &binding);
        drop(bytes);
        self.recheck_generation(Some(&before), notebook)?;
        Ok((file, before, result.map_err(|_| IndexError::Unusable)?))
    }

    fn publish(
        &self,
        staged: &mut Staged,
        staged_before: &Metadata,
        original: Option<&Metadata>,
        notebook: &Notebook,
        checkpoint: &mut impl FnMut(SaveStep) -> io::Result<()>,
    ) -> Result<(), IndexError> {
        self.recheck_generation(original, notebook)?;
        let staged_path = metadata(&staged.path)?.ok_or(Error::Stale)?;
        if !same_generation(staged_before, &staged_path) || staged_path.nlink() != 1 {
            return Err(Error::Stale.into());
        }

        checkpoint(SaveStep::Rename).map_err(rename_error)?;
        if original.is_some() {
            fs::rename(&staged.path, self.target).map_err(rename_error)?;
        } else {
            rename_exclusive(&staged.path, self.target).map_err(|error| {
                if error.kind() == io::ErrorKind::AlreadyExists {
                    Error::Stale
                } else {
                    rename_error(error)
                }
            })?;
        }
        staged.renamed = true;
        checkpoint(SaveStep::ParentSync)
            .and_then(|()| self.parent.directory.sync_all())
            .map_err(Error::CommittedDurabilityUnconfirmed)?;
        Ok(())
    }
}

fn metadata(path: &Path) -> io::Result<Option<Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(info) => Ok(Some(info)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn same_generation(before: &Metadata, after: &Metadata) -> bool {
    same_identity(before, after)
        && before.nlink() == after.nlink()
        && before.mode() == after.mode()
        && before.len() == after.len()
        && (before.ctime(), before.ctime_nsec()) == (after.ctime(), after.ctime_nsec())
        && (before.mtime(), before.mtime_nsec()) == (after.mtime(), after.mtime_nsec())
}

fn read_image(path: &Path, before: &Metadata) -> Result<(File, Vec<u8>), IndexError> {
    // Darwin O_NOFOLLOW | O_NONBLOCK. A swapped symlink must never be followed,
    // and opening a swapped FIFO must never block before the descriptor check.
    let opened = OpenOptions::new()
        .read(true)
        .custom_flags(0x0100 | 0x0004)
        .open(path);
    let mut file = match opened {
        Ok(file) => file,
        Err(error) => {
            if !metadata(path)?.is_some_and(|current| same_generation(before, &current)) {
                return Err(Error::Stale.into());
            }
            return Err(error.into());
        }
    };
    if !same_generation(before, &file.metadata()?) {
        return Err(Error::Stale.into());
    }
    if before.len() > MAX_IMAGE_BYTES {
        return Err(IndexError::Unusable);
    }
    let mut bytes = Vec::new();
    (&mut file)
        .take(MAX_IMAGE_BYTES + 1)
        .read_to_end(&mut bytes)?;
    let current = metadata(path)?.ok_or(Error::Stale)?;
    if bytes.len() as u64 != before.len() || !same_generation(before, &current) {
        return Err(Error::Stale.into());
    }
    Ok((file, bytes))
}

fn snapshot(notebook: &Notebook) -> Result<Snapshot, IndexError> {
    snapshot_with(notebook, MAX_SOURCE_BYTES, |path, remaining| {
        let (_, contents) =
            notebook.snapshot_with_budget(&notebook.root.join(path), Some(remaining))?;
        Ok(contents)
    })
}

fn snapshot_with(
    notebook: &Notebook,
    mut remaining: usize,
    mut read: impl FnMut(&Path, &mut usize) -> Result<Vec<u8>, Error>,
) -> Result<Snapshot, IndexError> {
    notebook.check_inspection_root()?;
    let mut notes = Snapshot::new();
    let diagnostics = notebook.inspect_with(
        |entry, path| {
            // Charge every inspected path, even directories and non-Markdown entries.
            remaining = remaining
                .checked_sub(path.as_os_str().as_bytes().len())
                .ok_or(Error::Invalid(INDEX_INPUT_LIMIT))?;
            Notebook::inspect_entry(entry, path, |name| {
                if !terminal_safe_path(name) {
                    return Err(Error::Invalid("expected a terminal-safe relative path"));
                }
                let contents = read(path, &mut remaining)?;
                let contents = String::from_utf8(contents)
                    .map_err(|_| Error::Invalid("expected valid UTF-8"))?;
                notes.insert(name.to_owned(), contents);
                Ok(())
            })
        },
        |error| matches!(error, Error::Stale | Error::Invalid(INDEX_INPUT_LIMIT)),
    );
    notebook.check_inspection_root()?;
    let diagnostics = diagnostics?;
    if diagnostics
        .iter()
        .any(|item| matches!(item.error, Error::Stale))
    {
        return Err(Error::Stale.into());
    }
    if !diagnostics.is_empty() {
        return Err(IndexError::Incomplete(diagnostics));
    }
    Ok(notes)
}

fn terminal_safe_path(path: &str) -> bool {
    !path.chars().any(|c| {
        c.is_control()
            || matches!(
                c, '\u{061c}' | '\u{200e}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{206f}'
            )
    })
}

fn binding(notebook: &Notebook) -> Result<Binding, Error> {
    let root = fs::canonicalize(&notebook.root)?;
    notebook.check_inspection_root()?;
    let root_info = notebook.directory.metadata()?;
    Ok((root, root_info.dev(), root_info.ino()))
}

/// Rebuild an external cache, replacing an existing generation only after validation.
pub fn rebuild(root: &Path, target: &Path) -> Result<(), IndexError> {
    rebuild_with(
        root,
        target,
        |bytes, binding| image::decode(bytes, binding).is_ok(),
        image::build,
        |_| Ok(()),
    )
}

/// Validate an external cache and compare its manifest without writing any files.
pub fn verify(root: &Path, target: &Path) -> Result<Freshness, IndexError> {
    let notebook = Notebook::open(root)?;
    let cache = Cache::open(&notebook, target)?;
    let (_file, before, cached) = cache.read(&notebook, image::decode)?;

    let notes = snapshot(&notebook)?;
    if snapshot(&notebook)? != notes {
        return Err(Error::Stale.into());
    }
    cache.recheck_generation(Some(&before), &notebook)?;
    Ok(if notes == cached {
        Freshness::Current
    } else {
        Freshness::Stale
    })
}

/// Search the last rebuilt cache snapshot without reading live Markdown.
pub fn search(root: &Path, target: &Path, phrase: &OsStr) -> Result<SearchResults, IndexError> {
    let phrase = validate_phrase(phrase)?;
    let notebook = Notebook::open(root)?;
    let cache = Cache::open(&notebook, target)?;
    let (_file, _, results) = cache.read(&notebook, |bytes, binding| {
        image::search(bytes, binding, phrase)
    })?;
    Ok(results)
}

fn rebuild_with(
    root: &Path,
    target: &Path,
    validate_owned: impl FnOnce(&[u8], &Binding) -> bool,
    prepare: impl FnOnce(&Snapshot, &Binding) -> Result<Vec<u8>, IndexError>,
    mut checkpoint: impl FnMut(SaveStep) -> io::Result<()>,
) -> Result<(), IndexError> {
    let notebook = Notebook::open(root)?;
    let cache = Cache::open(&notebook, target)?;
    let _lock = DirectoryLock::acquire(&cache.parent.directory)?;
    cache.check_external(&notebook)?;
    let binding = binding(&notebook)?;

    let original = cache.generation()?;
    let mut original_file = None;
    if let Some(before) = &original {
        let (file, bytes) = read_image(target, before)?;
        if !validate_owned(&bytes, &binding) {
            return Err(IndexError::Unusable);
        }
        // Keep the validated inode alive until the final generation check.
        original_file = Some(file);
    }

    let notes = snapshot(&notebook)?;
    let image = prepare(&notes, &binding)?;
    if image.len() as u64 > MAX_IMAGE_BYTES {
        return Err(IndexError::Unusable);
    }
    cache.check_external(&notebook)?;
    let mut staged = Staged::create(&cache.parent.root)?;
    checkpoint(SaveStep::Write)?;
    staged.file.write_all(&image)?;
    checkpoint(SaveStep::TempSync)?;
    staged.file.sync_all()?;
    let staged_before = staged.file.metadata()?;
    // The codec has already reopened and checked this exact image read-only.
    if read_image(&staged.path, &staged_before)?.1 != image {
        return Err(Error::Stale.into());
    }
    drop(image);

    if snapshot(&notebook)? != notes {
        return Err(Error::Stale.into());
    }
    cache.publish(
        &mut staged,
        &staged_before,
        original.as_ref(),
        &notebook,
        &mut checkpoint,
    )?;
    drop(original_file);
    Ok(())
}

fn rename_exclusive(source: &Path, destination: &Path) -> io::Result<()> {
    unsafe extern "C" {
        fn renamex_np(from: *const c_char, to: *const c_char, flags: c_uint) -> c_int;
    }
    const RENAME_EXCL: c_uint = 0x00000004;
    let source = CString::new(source.as_os_str().as_bytes())?;
    let destination = CString::new(destination.as_os_str().as_bytes())?;
    // Both pointers remain valid NUL-terminated strings for the duration of the call.
    let code = unsafe { renamex_np(source.as_ptr(), destination.as_ptr(), RENAME_EXCL) };
    if code == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[path = "index/tests.rs"]
#[cfg(test)]
mod tests;
