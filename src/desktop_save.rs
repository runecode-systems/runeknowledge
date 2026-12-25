//! A whole-source edit bound to the selected directory and original note.

mod new_note;
mod sketch;
pub use new_note::NewNote;
pub use sketch::is_sketch_asset_name;

use super::*;

mod drafts;
#[cfg(all(test, any(target_os = "macos", target_os = "linux")))]
pub(crate) use drafts::publication_tests;
pub use drafts::{
    DraftStore, DraftVersion, PublicationEvidence, PublicationInspection, RecoveredDraft,
    RetainedComparison,
};
use std::ffi::{CStr, CString, c_char, c_int};
use std::os::fd::AsRawFd;
use std::os::fd::FromRawFd;

// Keep every directory inode alive and validate each edge from the selected
// Notebook. No component below the root is opened by an ambient pathname.
pub(crate) struct NotePath {
    root: Notebook,
    ancestors: Vec<(CString, File)>,
    name: CString,
}

impl NotePath {
    pub(crate) fn open(root: &Path, directory: &File, path: &str) -> Result<Self, Error> {
        let path = relative_path(OsStr::new(path))?;
        let (parent, name) = path.rsplit_once('/').unwrap_or(("", path));
        direct_markdown_name(OsStr::new(name))?;
        Self::in_folder(root, directory, parent, name)
    }

    fn in_folder(root: &Path, directory: &File, parent: &str, name: &str) -> Result<Self, Error> {
        if !parent.is_empty() {
            relative_path(OsStr::new(parent))?;
        }
        let cstring =
            |name: &str| CString::new(name).map_err(|_| Error::Invalid("invalid Markdown path"));
        let root = Notebook {
            root: root.to_owned(),
            directory: directory.try_clone()?,
        };
        check_root(&root)?;
        let mut binding = Self {
            root,
            ancestors: Vec::new(),
            name: cstring(name)?,
        };
        for part in parent.split('/').filter(|part| !part.is_empty()) {
            let name = cstring(part)?;
            let child = open_child(binding.parent(), &name, Access::Read)?;
            if !child.metadata()?.is_dir() {
                return Err(Error::Stale);
            }
            binding.ancestors.push((name, child));
        }
        binding.check()?;
        Ok(binding)
    }

    fn open_root_for_nested_write(&self) -> io::Result<Option<File>> {
        // Nested writes coordinate with Notebook writers before locking the parent.
        if self.ancestors.is_empty() {
            Ok(None)
        } else {
            open_child(&self.root.directory, c".", Access::Read).map(Some)
        }
    }

    fn parent(&self) -> &File {
        self.ancestors
            .last()
            .map_or(&self.root.directory, |(_, file)| file)
    }

    fn check(&self) -> Result<(), Error> {
        check_root(&self.root)?;
        let mut parent = &self.root.directory;
        for (name, child) in &self.ancestors {
            if !owns_child(parent, name, &child.metadata()?) {
                return Err(Error::Stale);
            }
            parent = child;
        }
        check_root(&self.root)
    }

    pub(crate) fn snapshot(
        &self,
        budget: Option<(&mut usize, usize, &'static str)>,
    ) -> Result<(File, Metadata, Vec<u8>), Error> {
        self.check()?;
        let snapshot = snapshot_at(self.parent(), &self.name, budget)?;
        self.check()?;
        Ok(snapshot)
    }

    pub(crate) fn same_binding(&self, other: &Self) -> bool {
        fn same_file(left: &File, right: &File) -> bool {
            left.metadata()
                .ok()
                .zip(right.metadata().ok())
                .is_some_and(|(left, right)| same_identity(&left, &right))
        }

        self.root.root == other.root.root
            && same_file(&self.root.directory, &other.root.directory)
            && self.name == other.name
            && self.ancestors.len() == other.ancestors.len()
            && self.ancestors.iter().zip(&other.ancestors).all(
                |((name, file), (other_name, other_file))| {
                    name == other_name && same_file(file, other_file)
                },
            )
    }
}

/// A verified, existing note bound to the selected Notebook and ancestor chain.
pub struct EditableSource {
    binding: NotePath,
    _original: File,
    generation: Metadata,
    source: String,
}

impl EditableSource {
    pub fn capture(root: &Path, directory: &File, path: &str) -> Result<Self, Error> {
        let source = Self::capture_for_recovery(root, directory, path)?;
        check_line_endings(source.source())?;
        Ok(source)
    }

    /// Capture the same binding for a recovery comparison, even for read-only text.
    pub fn capture_for_recovery(root: &Path, directory: &File, path: &str) -> Result<Self, Error> {
        let binding = NotePath::open(root, directory, path)?;
        let (original, generation, bytes) = binding.snapshot(None)?;
        let source =
            String::from_utf8(bytes).map_err(|_| Error::Invalid("expected valid UTF-8"))?;
        Ok(Self {
            binding,
            _original: original,
            generation,
            source,
        })
    }

    pub(super) fn from_verified(
        binding: NotePath,
        original: File,
        generation: Metadata,
        source: &str,
    ) -> Self {
        Self {
            binding,
            _original: original,
            generation,
            source: source.to_owned(),
        }
    }

    pub fn is_editable(&self) -> bool {
        check_line_endings(&self.source).is_ok()
    }

    pub fn source(&self) -> &str {
        &self.source
    }

    pub fn same_base(&self, other: &Self) -> bool {
        self.binding.same_binding(&other.binding)
            && same_generation(&self.generation, &other.generation)
            && self.source == other.source
    }

    /// Reread the pinned path without replacing the caller's edit snapshot.
    #[doc(hidden)]
    pub fn reread_for_recovery(&self) -> Result<Self, Error> {
        let (original, generation, bytes) = self.binding.snapshot(None)?;
        let source =
            String::from_utf8(bytes).map_err(|_| Error::Invalid("expected valid UTF-8"))?;
        drafts::verify_spelling(&self.binding)?;
        if !same_generation(&generation, &original.metadata()?)
            || !owns_child(self.binding.parent(), &self.binding.name, &generation)
        {
            return Err(Error::Stale);
        }
        let binding = NotePath {
            root: Notebook {
                root: self.binding.root.root.clone(),
                directory: self.binding.root.directory.try_clone()?,
            },
            ancestors: self
                .binding
                .ancestors
                .iter()
                .map(|(name, file)| Ok((name.clone(), file.try_clone()?)))
                .collect::<io::Result<_>>()?,
            name: self.binding.name.clone(),
        };
        Ok(Self::from_verified(binding, original, generation, &source))
    }

    pub fn save(&self, source: &str) -> Result<Save, Error> {
        self.save_with(source, |_| Ok(()))
    }

    fn save_with(
        &self,
        source: &str,
        checkpoint: impl FnMut(SaveStep) -> io::Result<()>,
    ) -> Result<Save, Error> {
        self.save_validated(source, checkpoint, || Ok(()))
    }

    fn save_validated(
        &self,
        source: &str,
        checkpoint: impl FnMut(SaveStep) -> io::Result<()>,
        mut validate_recovery: impl FnMut() -> Result<(), Error>,
    ) -> Result<Save, Error> {
        check_line_endings(self.source())?;
        check_line_endings(source)?;
        // Each save needs its own open file description for flock contention,
        // even when concurrent callers share this snapshot.
        self.binding.check()?;
        let root = self.binding.open_root_for_nested_write()?;
        let _root_lock = root.as_ref().map(DirectoryLock::acquire).transpose()?;
        let notebook = Notebook {
            root: self.binding.root.root.clone(),
            directory: open_child(self.binding.parent(), c".", Access::Read)?,
        };
        let result = commit(
            &notebook,
            &Child::At(
                &notebook.directory,
                self.binding.name.clone(),
                &self.binding,
            ),
            0..self.source.len(),
            self.source.as_bytes(),
            source.as_bytes(),
            checkpoint,
            |_, step| {
                let latest = match step {
                    ValidationStep::Inspect => return validate_recovery(),
                    ValidationStep::Prepared(latest)
                    | ValidationStep::BeforeWrite(latest, _)
                    | ValidationStep::BeforeRename(latest) => latest,
                };
                self.binding.check()?;
                if !same_generation(&self.generation, latest) {
                    return Err(Error::Stale);
                }
                Ok(())
            },
        )?;
        // An external move can race the final check and rename. The rename
        // uses the pinned parent, and a detected detachment requires recovery.
        if result == Save::Committed && self.binding.check().is_err() {
            return Err(Error::Unknown(io::Error::other(
                "note parent changed during save",
            )));
        }
        Ok(result)
    }
}

fn check_line_endings(source: &str) -> Result<(), Error> {
    let mut bytes = source.bytes();
    let mut previous = None;
    while let Some(byte) = bytes.next() {
        let crlf = match byte {
            b'\r' if bytes.next() == Some(b'\n') => true,
            b'\n' => false,
            b'\r' => return Err(Error::Invalid("standalone carriage return")),
            _ => continue,
        };
        if previous.is_some_and(|ending| ending != crlf) {
            return Err(Error::Invalid("mixed line endings"));
        }
        previous = Some(crlf);
    }
    Ok(())
}

fn check_root(notebook: &Notebook) -> Result<(), Error> {
    // Even a permission failure prevents proving this pathname still refers
    // to the selected directory.
    notebook.check_root().map_err(|_| Error::Stale)
}

/// Read exact UTF-8 bytes through the selected Notebook directory binding.
pub fn read_bound_note(root: &Path, directory: &File, path: &str) -> Result<Vec<u8>, Error> {
    let (_, _, bytes) = NotePath::open(root, directory, path)?.snapshot(None)?;
    utf8(&bytes)?;
    Ok(bytes)
}

fn snapshot_at(
    directory: &File,
    name: &CStr,
    budget: Option<(&mut usize, usize, &'static str)>,
) -> Result<(File, Metadata, Vec<u8>), Error> {
    let file = open_child(directory, name, Access::Read).map_err(|error| match error.kind() {
        io::ErrorKind::NotFound => Error::Stale,
        _ if error
            .raw_os_error()
            .zip(FLAGS)
            .is_some_and(|(code, flags)| code == flags.symlink_loop) =>
        {
            Error::Stale
        }
        _ => Error::Io(error),
    })?;
    snapshot_opened(directory, name, file, budget)
}

fn snapshot_opened(
    directory: &File,
    name: &CStr,
    mut file: File,
    budget: Option<(&mut usize, usize, &'static str)>,
) -> Result<(File, Metadata, Vec<u8>), Error> {
    let before = file.metadata()?;
    check_target(&before).map_err(|_| Error::Stale)?;
    let mut bytes = Vec::new();
    if let Some((remaining, per_note, limit_error)) = budget {
        let size = usize::try_from(before.len())
            .ok()
            .filter(|size| *size <= per_note && *size <= *remaining)
            .ok_or(Error::Invalid(limit_error))?;
        *remaining -= size;
        (&mut file).take(before.len()).read_to_end(&mut bytes)?;
    } else {
        file.read_to_end(&mut bytes)?;
    }
    let after = file.metadata()?;
    if !same_generation(&before, &after)
        || bytes.len() as u64 != after.len()
        || !owns_child(directory, name, &after)
    {
        return Err(Error::Stale);
    }
    Ok((file, after, bytes))
}

pub(super) enum Child<'a> {
    Path(PathBuf),
    At(&'a File, CString, &'a NotePath),
}

impl<'a> Child<'a> {
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    pub(super) fn as_path(&self) -> &Path {
        match self {
            Self::Path(path) => path,
            Self::At(..) => unreachable!("the index uses path-based staging"),
        }
    }

    pub(super) fn is_pinned(&self) -> bool {
        matches!(self, Self::At(..))
    }

    pub(super) fn sibling(&self, root: &Path, name: &str) -> Self {
        match self {
            Self::Path(_) => Self::Path(root.join(name)),
            Self::At(directory, _, binding) => {
                Self::At(directory, CString::new(name).unwrap(), binding)
            }
        }
    }

    pub(super) fn snapshot(&self, notebook: &Notebook) -> Result<(Metadata, Vec<u8>), Error> {
        match self {
            Self::Path(path) => notebook.snapshot(path),
            Self::At(directory, name, binding) => {
                binding.check()?;
                let (_, metadata, bytes) = snapshot_at(directory, name, None)?;
                binding.check()?;
                Ok((metadata, bytes))
            }
        }
    }

    pub(super) fn create(&self) -> io::Result<File> {
        match self {
            Self::Path(path) => OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(path),
            Self::At(directory, name, _) => open_child(directory, name, Access::Create),
        }
    }

    pub(super) fn owns(&self, file: &File) -> bool {
        let Ok(opened) = file.metadata() else {
            return false;
        };
        match self {
            Self::Path(path) => {
                fs::symlink_metadata(path).is_ok_and(|entry| same_identity(&opened, &entry))
            }
            Self::At(directory, name, _) => owns_child(directory, name, &opened),
        }
    }

    pub(super) fn rename(&self, target: &Self) -> io::Result<()> {
        match (self, target) {
            (Self::Path(from), Self::Path(to)) => fs::rename(from, to),
            (Self::At(directory, from, _), Self::At(destination, to, _)) => {
                // SAFETY: Both descriptors are live and names are NUL-terminated.
                status(unsafe {
                    renameat(
                        directory.as_raw_fd(),
                        from.as_ptr(),
                        destination.as_raw_fd(),
                        to.as_ptr(),
                    )
                })
            }
            _ => unreachable!("staging always uses the target's addressing mode"),
        }
    }

    pub(super) fn remove(&self) -> io::Result<()> {
        match self {
            Self::Path(path) => fs::remove_file(path),
            Self::At(directory, name, _) => {
                // SAFETY: The descriptor is live and the name is NUL-terminated.
                status(unsafe { unlinkat(directory.as_raw_fd(), name.as_ptr(), 0) })
            }
        }
    }
}

// Darwin sys/fcntl.h and Linux fcntl headers. The arm64 Linux ABI
// overrides O_NOFOLLOW from asm-generic.
struct Flags {
    create_exclusive: c_int,
    nofollow: c_int,
    nonblock: c_int,
    cloexec: c_int,
    symlink_loop: c_int,
}

#[cfg(target_os = "macos")]
const FLAGS: Option<Flags> = Some(Flags {
    create_exclusive: 0x200 | 0x800,
    nofollow: 0x100,
    nonblock: 0x4,
    cloexec: 0x1000000,
    symlink_loop: 62,
});

#[cfg(all(
    target_os = "linux",
    any(target_arch = "aarch64", target_arch = "x86_64")
))]
const FLAGS: Option<Flags> = Some(Flags {
    create_exclusive: 0o100 | 0o200,
    nofollow: if cfg!(target_arch = "aarch64") {
        0x8000
    } else {
        0x20000
    },
    nonblock: 0o4000,
    cloexec: 0o2000000,
    symlink_loop: 40,
});

#[cfg(not(any(
    target_os = "macos",
    all(
        target_os = "linux",
        any(target_arch = "aarch64", target_arch = "x86_64")
    )
)))]
const FLAGS: Option<Flags> = None;

enum Access {
    Read,
    Directory,
    Create,
    #[cfg(target_os = "linux")]
    Identity,
}

unsafe extern "C" {
    fn openat(directory: c_int, name: *const c_char, flags: c_int, ...) -> c_int;
    fn renameat(from_dir: c_int, from: *const c_char, to_dir: c_int, to: *const c_char) -> c_int;
    fn unlinkat(directory: c_int, name: *const c_char, flags: c_int) -> c_int;
}

fn open_child(directory: &File, name: &CStr, access: Access) -> io::Result<File> {
    let flags = FLAGS.ok_or(io::ErrorKind::Unsupported)?;
    const WRITE_ONLY: c_int = 1;
    #[cfg(target_os = "linux")]
    const O_PATH: c_int = 0o10000000;
    let (access_flags, mode): (c_int, c_int) = match access {
        Access::Read => (flags.nonblock, 0),
        Access::Directory => {
            #[cfg(target_os = "macos")]
            let directory = 0x100000;
            #[cfg(target_os = "linux")]
            let directory = if cfg!(target_arch = "aarch64") {
                0x4000
            } else {
                0x10000
            };
            #[cfg(not(any(target_os = "macos", target_os = "linux")))]
            let directory = return Err(io::ErrorKind::Unsupported.into());
            (directory, 0)
        }
        Access::Create => (WRITE_ONLY | flags.create_exclusive, 0o600),
        #[cfg(target_os = "linux")]
        Access::Identity => (O_PATH, 0),
    };
    // SAFETY: The descriptor and C string remain live. mode is promoted to int.
    let fd = unsafe {
        openat(
            directory.as_raw_fd(),
            name.as_ptr(),
            access_flags | flags.nofollow | flags.cloexec,
            mode,
        )
    };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: openat returned a new owned descriptor.
    Ok(unsafe { File::from_raw_fd(fd) })
}

fn status(result: c_int) -> io::Result<()> {
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(target_os = "linux")]
fn owns_child(directory: &File, name: &CStr, expected: &Metadata) -> bool {
    open_child(directory, name, Access::Identity)
        .and_then(|file| file.metadata())
        .is_ok_and(|entry| same_identity(expected, &entry))
}

#[cfg(target_os = "macos")]
fn owns_child(directory: &File, name: &CStr, expected: &Metadata) -> bool {
    use std::ffi::{c_ulong, c_void};

    #[repr(C)]
    struct AttrList {
        count: u16,
        reserved: u16,
        groups: [u32; 5],
    }

    unsafe extern "C" {
        fn getattrlistat(
            dir: c_int,
            name: *const c_char,
            attrs: *mut AttrList,
            buffer: *mut c_void,
            size: usize,
            options: c_ulong,
        ) -> c_int;
    }

    // sys/attr.h packs result fields on 4-byte boundaries. Query identity
    // without reopening a possibly unreadable temp file or following symlinks.
    const ATTR_CMN_DEVID: u32 = 0x2;
    const ATTR_CMN_FILEID: u32 = 0x02000000;
    const FSOPT_NOFOLLOW: c_ulong = 1;
    let mut attrs = AttrList {
        count: 5,
        reserved: 0,
        groups: [ATTR_CMN_DEVID | ATTR_CMN_FILEID, 0, 0, 0, 0],
    };
    let mut result = [0_u32; 4];
    // SAFETY: The descriptor, C string, attribute list and buffer are live and
    // the provided buffer length is its exact byte size.
    let code = unsafe {
        getattrlistat(
            directory.as_raw_fd(),
            name.as_ptr(),
            &mut attrs,
            result.as_mut_ptr().cast(),
            size_of_val(&result),
            FSOPT_NOFOLLOW,
        )
    };
    code == 0
        && result[0] == 16
        && u64::from(result[1]) == expected.dev()
        && (u64::from(result[2]) | (u64::from(result[3]) << 32)) == expected.ino()
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn owns_child(_: &File, _: &CStr, _: &Metadata) -> bool {
    false
}

#[cfg(all(
    test,
    any(
        target_os = "macos",
        all(
            target_os = "linux",
            any(target_arch = "aarch64", target_arch = "x86_64")
        )
    )
))]
mod tests {
    use super::*;
    use crate::fixture::Fixture;
    use std::os::unix::fs::symlink;

    const SOURCE: &str = "\u{feff}first\r\n\t種 🧭  ";
    const EDIT: &str = "\u{feff}first\r\n\t新 🧭  ";
    const NAME: &str = "Note.md";

    fn fixture() -> (Fixture, EditableSource) {
        let fixture = Fixture::new();
        fs::write(fixture.root.join(NAME), SOURCE).unwrap();
        let selected = File::open(&fixture.root).unwrap();
        let snapshot = EditableSource::capture(&fixture.root, &selected, NAME).unwrap();
        (fixture, snapshot)
    }

    #[test]
    fn exact_source_unchanged_permissions_and_cli_lock() {
        let fixture = Fixture::new();
        let note = fixture.root.join(NAME);
        fs::write(&note, SOURCE).unwrap();
        fs::set_permissions(&note, Permissions::from_mode(0o640)).unwrap();
        let directory = File::open(&fixture.root).unwrap();
        let snapshot = EditableSource::capture(&fixture.root, &directory, NAME).unwrap();
        let same_directory = File::open(&fixture.root).unwrap();
        let lock = DirectoryLock::acquire(&same_directory).unwrap();
        assert!(matches!(snapshot.save(EDIT), Err(Error::Busy)));
        drop(lock);

        let inode = fs::metadata(&note).unwrap().ino();
        assert_eq!(snapshot.save(SOURCE).unwrap(), Save::Unchanged);
        assert_eq!(fs::metadata(&note).unwrap().ino(), inode);
        assert_eq!(snapshot.save(EDIT).unwrap(), Save::Committed);
        assert_ne!(fs::metadata(&note).unwrap().ino(), inode);
        assert_eq!(fs::metadata(&note).unwrap().mode() & 0o777, 0o640);
        assert_eq!(
            read(&fixture.root, OsStr::new(NAME)).unwrap(),
            EDIT.as_bytes()
        );
    }

    #[test]
    fn overlapping_saves_from_same_snapshot_are_busy_then_stale() {
        let (fixture, snapshot) = fixture();
        let target = fixture.root.join(NAME);
        const OTHER_EDIT: &str = "another edit";
        let mut contender = None;

        let winner = snapshot.save_with(EDIT, |step| {
            if matches!(step, SaveStep::Stage) {
                // Stage runs with the directory locked and before any write.
                contender = Some(std::thread::scope(|scope| {
                    scope.spawn(|| snapshot.save(OTHER_EDIT)).join().unwrap()
                }));
                assert_eq!(fs::read(&target).unwrap(), SOURCE.as_bytes());
            }
            Ok(())
        });

        assert!(matches!(contender, Some(Err(Error::Busy))), "{contender:?}");
        assert_eq!(winner.unwrap(), Save::Committed);
        assert!(matches!(snapshot.save(OTHER_EDIT), Err(Error::Stale)));
        assert_eq!(fs::read(&target).unwrap(), EDIT.as_bytes());
    }

    #[test]
    fn rejects_missing_changed_replaced_and_unsafe_targets_even_for_noop() {
        for replacement in [
            "missing",
            "same",
            "changed",
            "symlink",
            "hardlink",
            "invalid UTF-8",
        ] {
            let (fixture, snapshot) = fixture();
            let target = fixture.root.join(NAME);
            let outside = fixture.scratch().join("outside.md");
            fs::write(&outside, SOURCE).unwrap();
            fs::remove_file(&target).unwrap();
            match replacement {
                "missing" => {}
                "same" => fs::write(&target, SOURCE).unwrap(),
                "changed" => fs::write(&target, "external").unwrap(),
                "symlink" => symlink(&outside, &target).unwrap(),
                "hardlink" => fs::hard_link(&outside, &target).unwrap(),
                _ => fs::write(&target, [0xff]).unwrap(),
            }
            let external = fs::read(&target).ok();
            assert!(
                matches!(snapshot.save(SOURCE), Err(Error::Stale)),
                "{replacement}"
            );
            assert_eq!(fs::read(&target).ok(), external);
            assert_eq!(fs::read(&outside).unwrap(), SOURCE.as_bytes());
            assert_eq!(
                fs::read_dir(&fixture.root).unwrap().count(),
                usize::from(external.is_some())
            );
        }
    }

    #[test]
    fn root_replacement_never_redirects_commit_or_cleanup() {
        for step in [
            None,
            Some(SaveStep::Stage),
            Some(SaveStep::Write),
            Some(SaveStep::Rename),
        ] {
            for alias in [false, true] {
                let (fixture, snapshot) = fixture();
                let moved = fixture.scratch().join("moved");
                let outside = fixture.scratch().join("outside");
                let replace = || -> io::Result<()> {
                    fs::rename(&fixture.root, &moved)?;
                    fs::create_dir(&outside)?;
                    fs::write(outside.join(NAME), SOURCE)?;
                    if alias {
                        symlink(&outside, &fixture.root)?;
                    } else {
                        fs::rename(&outside, &fixture.root)?;
                    }
                    Ok(())
                };
                if step.is_none() {
                    replace().unwrap();
                }
                let result = snapshot.save_with(EDIT, |at| {
                    if step == Some(at) {
                        replace()?;
                    }
                    Ok(())
                });
                assert!(matches!(result, Err(Error::Stale)), "{step:?}, {alias}");
                for root in [&moved, &fixture.root] {
                    assert_eq!(fs::read(root.join(NAME)).unwrap(), SOURCE.as_bytes());
                    assert_eq!(fs::read_dir(root).unwrap().count(), 1);
                }
            }
        }
    }

    #[test]
    fn nested_save_locks_both_notebook_and_parent() {
        let fixture = Fixture::new();
        let parent = fixture.root.join("A");
        fs::create_dir(&parent).unwrap();
        let target = parent.join(NAME);
        fs::write(&target, SOURCE).unwrap();
        let directory = File::open(&fixture.root).unwrap();
        let snapshot = EditableSource::capture(&fixture.root, &directory, "A/Note.md").unwrap();

        for lock_path in [&fixture.root, &parent] {
            let lock_file = File::open(lock_path).unwrap();
            let _lock = DirectoryLock::acquire(&lock_file).unwrap();
            assert!(matches!(snapshot.save(EDIT), Err(Error::Busy)));
            assert_eq!(fs::read(&target).unwrap(), SOURCE.as_bytes());
        }
        let inode = fs::metadata(&target).unwrap().ino();
        assert_eq!(snapshot.save(SOURCE).unwrap(), Save::Unchanged);
        assert_eq!(fs::metadata(&target).unwrap().ino(), inode);
        assert_eq!(snapshot.save(EDIT).unwrap(), Save::Committed);
        assert_eq!(fs::read(&target).unwrap(), EDIT.as_bytes());
    }

    #[test]
    fn nested_ancestor_replacement_keeps_original_and_replacement_bytes() {
        for step in [
            SaveStep::Stage,
            SaveStep::Write,
            SaveStep::TempSync,
            SaveStep::Rename,
        ] {
            for alias in [false, true] {
                let fixture = Fixture::new();
                let ancestor = fixture.root.join("A");
                let path = "A/deep/Note.md";
                fs::create_dir_all(ancestor.join("deep")).unwrap();
                fs::write(fixture.root.join(path), SOURCE).unwrap();
                fs::write(fixture.root.join(NAME), "duplicate basename").unwrap();
                let directory = File::open(&fixture.root).unwrap();
                let snapshot = EditableSource::capture(&fixture.root, &directory, path).unwrap();
                let moved = fixture.scratch().join("moved");
                let outside = fixture.scratch().join("outside");
                fs::create_dir_all(outside.join("deep")).unwrap();
                fs::write(outside.join("deep").join(NAME), SOURCE).unwrap();
                let result = snapshot.save_with(EDIT, |at| {
                    if at == step {
                        fs::rename(&ancestor, &moved)?;
                        if alias {
                            symlink(&outside, &ancestor)?;
                        } else {
                            fs::rename(&outside, &ancestor)?;
                        }
                    }
                    Ok(())
                });
                assert!(matches!(result, Err(Error::Stale)), "{step:?}, {alias}");
                for parent in [moved, ancestor] {
                    let deep = parent.join("deep");
                    assert_eq!(fs::read(deep.join(NAME)).unwrap(), SOURCE.as_bytes());
                    assert_eq!(fs::read_dir(deep).unwrap().count(), 1);
                }
                if alias {
                    assert!(read_bound_note(&fixture.root, &directory, path).is_err());
                    assert!(EditableSource::capture(&fixture.root, &directory, path).is_err());
                }
                assert_eq!(
                    fs::read_to_string(fixture.root.join(NAME)).unwrap(),
                    "duplicate basename"
                );
            }
        }
    }

    #[test]
    fn replaced_ancestor_is_stale_even_when_the_original_leaf_is_reused() {
        let fixture = Fixture::new();
        let root = &fixture.root;
        let path = "A/deep/Note.md";
        fs::create_dir_all(root.join("A/deep")).unwrap();
        fs::write(root.join(path), SOURCE).unwrap();
        let directory = File::open(root).unwrap();
        let snapshot = EditableSource::capture(root, &directory, path).unwrap();

        fs::rename(root.join("A"), root.join("moved")).unwrap();
        fs::create_dir(root.join("A")).unwrap();
        fs::rename(root.join("moved/deep"), root.join("A/deep")).unwrap();

        let reopened = EditableSource::capture(root, &directory, path).unwrap();
        assert!(!snapshot.same_base(&reopened));
        assert!(matches!(snapshot.save(EDIT), Err(Error::Stale)));
        assert_eq!(fs::read(root.join(path)).unwrap(), SOURCE.as_bytes());
        assert_eq!(reopened.save(EDIT).unwrap(), Save::Committed);
    }

    #[test]
    fn leaves_a_substituted_temp_file_alone() {
        let (fixture, snapshot) = fixture();
        let temp = fixture
            .root
            .join(format!(".rk-{}-0.tmp", std::process::id()));
        let result = snapshot.save_with(EDIT, |step| {
            if step == SaveStep::Rename {
                fs::remove_file(&temp)?;
                fs::write(&temp, "someone else's file")?;
            }
            Ok(())
        });
        assert!(matches!(result, Err(Error::Stale)));
        assert_eq!(fs::read_to_string(&temp).unwrap(), "someone else's file");
        assert_eq!(fs::read_to_string(fixture.root.join(NAME)).unwrap(), SOURCE);
    }
    #[test]
    fn rejects_in_place_staged_changes_before_sync() {
        let (fixture, snapshot) = fixture();
        let temp = fixture
            .root
            .join(format!(".rk-{}-0.tmp", std::process::id()));
        let result = snapshot.save_with(EDIT, |step| {
            if step == SaveStep::TempSync {
                fs::write(&temp, "external bytes")?;
            }
            Ok(())
        });
        assert!(matches!(result, Err(Error::Stale)));
        assert!(!temp.exists());
        assert_eq!(fs::read_to_string(fixture.root.join(NAME)).unwrap(), SOURCE);
    }

    #[test]
    fn ancestor_alias_cannot_redirect_save() {
        let fixture = Fixture::new();
        let parent = fixture.root.join("parent");
        let root = parent.join("notes");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join(NAME), SOURCE).unwrap();
        let snapshot = EditableSource::capture(&root, &File::open(&root).unwrap(), NAME).unwrap();
        let other = fixture.root.join("other");
        fs::create_dir_all(other.join("notes")).unwrap();
        fs::write(other.join("notes").join(NAME), SOURCE).unwrap();
        let moved = fixture.root.join("moved");
        let result = snapshot.save_with(EDIT, |step| {
            if step == SaveStep::Rename {
                fs::rename(&parent, &moved)?;
                symlink(&other, &parent)?;
            }
            Ok(())
        });
        assert!(matches!(result, Err(Error::Stale)));
        for parent in [other, moved] {
            assert_eq!(
                fs::read(parent.join("notes").join(NAME)).unwrap(),
                SOURCE.as_bytes()
            );
            assert_eq!(fs::read_dir(parent.join("notes")).unwrap().count(), 1);
        }
    }

    #[test]
    fn invalid_replacements_and_known_rename_failure_preserve_original() {
        let (fixture, snapshot) = fixture();
        let note = fixture.root.join(NAME);
        for source in ["one\r\ntwo\n", "one\rtwo"] {
            assert!(matches!(snapshot.save(source), Err(Error::Invalid(_))));
        }
        let result = snapshot.save_with(EDIT, |step| {
            if step == SaveStep::Rename {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
            Ok(())
        });
        assert!(
            matches!(result, Err(Error::Io(error)) if error.kind() == io::ErrorKind::PermissionDenied)
        );
        assert_eq!(fs::read(&note).unwrap(), SOURCE.as_bytes());
        assert_eq!(fs::read_dir(&fixture.root).unwrap().count(), 1);
    }

    #[test]
    fn rejects_an_in_place_original_edit_before_rename() {
        let (fixture, snapshot) = fixture();
        let note = fixture.root.join(NAME);
        let original_inode = fs::metadata(&note).unwrap().ino();
        let result = snapshot.save_with(EDIT, |step| {
            if step == SaveStep::Rename {
                fs::write(&note, b"external")?;
            }
            Ok(())
        });
        assert!(matches!(result, Err(Error::Stale)));
        assert_eq!(fs::read(&note).unwrap(), b"external");
        assert_eq!(fs::metadata(&note).unwrap().ino(), original_inode);
        assert_eq!(fs::read_dir(&fixture.root).unwrap().count(), 1);
    }

    #[test]
    fn faults_classify_precommit_ambiguous_and_durability_outcomes() {
        for fail in [
            SaveStep::Write,
            SaveStep::TempSync,
            SaveStep::Rename,
            SaveStep::ParentSync,
        ] {
            for renamed in [false, true] {
                if renamed && fail != SaveStep::Rename {
                    continue;
                }
                let (fixture, snapshot) = fixture();
                let note = fixture.root.join(NAME);
                let result = snapshot.save_with(EDIT, |step| {
                    if step != fail {
                        return Ok(());
                    }
                    if renamed {
                        fs::rename(
                            fixture
                                .root
                                .join(format!(".rk-{}-0.tmp", std::process::id())),
                            &note,
                        )?;
                    }
                    if step == SaveStep::Rename || step == SaveStep::ParentSync {
                        Err(io::Error::other("injected uncertain outcome"))
                    } else {
                        Err(io::ErrorKind::PermissionDenied.into())
                    }
                });
                assert!(match fail {
                    SaveStep::Rename => matches!(result, Err(Error::Unknown(_))),
                    SaveStep::ParentSync =>
                        matches!(result, Err(Error::CommittedDurabilityUnconfirmed(_))),
                    _ => matches!(result, Err(Error::Io(_))),
                });
                let expected = if renamed || fail == SaveStep::ParentSync {
                    EDIT
                } else {
                    SOURCE
                };
                assert_eq!(fs::read(&note).unwrap(), expected.as_bytes());
                assert_eq!(fs::read_dir(&fixture.root).unwrap().count(), 1);
            }
        }
    }
}
