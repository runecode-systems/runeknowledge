//! Desktop-only publication of an acknowledged Markdown checkpoint.

use super::*;

mod receipt;
use receipt::{Evidence, Receipt, evidence};

#[cfg(all(test, any(target_os = "macos", target_os = "linux")))]
pub(crate) mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PublicationEvidence {
    Prepared,
    Exchanged,
    Superseded,
    Ambiguous,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    BeforeExchange,
    BeforeDirectorySync,
    BeforeAcknowledgement,
}

impl DraftStore {
    /// Publish an exact checkpoint using a native exchange. The checkpoint and
    /// publication evidence remain available regardless of the outcome.
    #[doc(hidden)]
    pub fn publish_checkpoint(
        &self,
        note: &EditableSource,
        token: &str,
        source: &str,
    ) -> Result<Save, Error> {
        self.publish_with(
            note,
            token,
            source,
            |_| Ok(()),
            exchange_entries,
            File::sync_all,
        )
    }

    fn publish_with(
        &self,
        note: &EditableSource,
        token: &str,
        source: &str,
        mut checkpoint: impl FnMut(Phase) -> io::Result<()>,
        exchange: impl FnOnce(&File, &CStr, &File, &CStr) -> io::Result<()>,
        mut sync_directory: impl FnMut(&File) -> io::Result<()>,
    ) -> Result<Save, Error> {
        if !cfg!(any(target_os = "macos", target_os = "linux")) {
            return Err(io::Error::from(io::ErrorKind::Unsupported).into());
        }
        check_line_endings(note.source())?;
        check_line_endings(source)?;
        if note.source.len().saturating_add(source.len()) > MAX_ENTRY {
            return Err(Error::Invalid("publication exceeds the draft entry limit"));
        }

        // Hold the existing store lock from token validation through acknowledgement.
        let directory = self.publication_directory(&note.binding)?;
        let _store_lock = DirectoryLock::acquire(&directory)?;
        let (key, generation) = identity(note)?;
        let db = Database::read(&directory)?;
        let entry = db.expect(&key, token)?.map(|index| &db.entries[index]);
        if !entry.is_some_and(|entry| {
            entry.generation == generation
                && entry.original == note.source
                && entry.source == source
        }) {
            return Err(Error::Stale);
        }
        private_file(&directory, DATABASE)?.sync_all()?;
        directory.sync_all()?;

        let binding = &note.binding;
        let root = binding.open_root_for_nested_write()?;
        let _root_lock = root.as_ref().map(DirectoryLock::acquire).transpose()?;
        let parent = open_child(binding.parent(), c".", Access::Read)?;
        let _parent_lock = DirectoryLock::acquire(&parent)?;
        let original = validated_base(note)?;
        let device = directory.metadata()?.dev();
        if device != parent.metadata()?.dev() || device != original.dev() {
            return Err(io::Error::from(io::ErrorKind::CrossesDevices).into());
        }
        if note.source == source {
            return Ok(Save::Unchanged);
        }

        let before = Evidence::new(&original, note.source.as_bytes().to_vec())?;
        let record = Receipt::prepare(&directory, key, before, source.as_bytes(), original.mode())?;
        parent.sync_all()?;
        if evidence(&directory, &record.operation.slot, MAX_ENTRY)? != record.after {
            return Err(Error::Stale);
        }
        self.check_publication_directory(binding, &directory)?;
        validated_base(note)?;
        // There are no filesystem checks between this barrier and the exchange.
        checkpoint(Phase::BeforeExchange)?;
        let exchange = exchange(&directory, &record.operation.slot, &parent, &binding.name);
        let paused = checkpoint(Phase::BeforeDirectorySync);
        let parent_sync = sync_directory(&parent);
        let slot_sync = sync_directory(&directory);
        exchange.map_err(|error| match error.kind() {
            io::ErrorKind::Unsupported | io::ErrorKind::StorageFull => Error::Io(error),
            _ => rename_error(error),
        })?;
        let acknowledgement = checkpoint(Phase::BeforeAcknowledgement);

        if self
            .check_publication_directory(binding, &directory)
            .is_err()
            || binding.check().is_err()
            || !record.after.matches(&parent, &binding.name)
            || !record.before.matches(&directory, &record.operation.slot)
            || binding.check().is_err()
        {
            return Err(Error::Unknown(io::Error::other(
                "publication conflict; inspect retained versions",
            )));
        }
        acknowledgement.map_err(Error::Unknown)?;
        paused
            .and(parent_sync)
            .and(slot_sync)
            .map_err(Error::CommittedDurabilityUnconfirmed)?;
        Ok(Save::Committed)
    }

    /// Inspect known publication slots without replay, cleanup, or creating
    /// directories. Layout alone cannot establish whether a dead worker synced.
    /// An unreadable or unscoped record is reported as ambiguous.
    #[doc(hidden)]
    pub fn inspect_publications(
        &self,
        root: &Path,
        directory: &File,
        path: &str,
    ) -> Result<Vec<(usize, PublicationEvidence)>, Error> {
        self.inspect_publications_with(root, directory, path, || {})
    }

    fn inspect_publications_with(
        &self,
        root: &Path,
        directory: &File,
        path: &str,
        before_classification: impl FnOnce(),
    ) -> Result<Vec<(usize, PublicationEvidence)>, Error> {
        let binding = NotePath::open(root, directory, path)?;
        let directory = match self.publication_directory(&binding) {
            Ok(directory) => directory,
            Err(Error::Io(error)) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(Vec::new());
            }
            Err(error) => return Err(error),
        };
        let _lock = DirectoryLock::acquire(&directory)?;
        let key = binding_key(&binding)?;
        let canonical = evidence(binding.parent(), &binding.name, MAX_ENTRY).ok();
        let mut result =
            receipt::inspect(&directory, &key, canonical.as_ref(), before_classification);
        // Two unavailable reads already yield only ambiguous layouts.
        if evidence(binding.parent(), &binding.name, MAX_ENTRY).ok() != canonical {
            for (_, layout) in &mut result {
                *layout = PublicationEvidence::Ambiguous;
            }
        }
        self.check_publication_directory(&binding, &directory)?;
        binding.check()?;
        Ok(result)
    }

    fn publication_directory(&self, binding: &NotePath) -> Result<File, Error> {
        binding.check()?;
        Ok(private_directory(
            &self.directory,
            &binding.root.directory.metadata()?,
            false,
        )?)
    }

    fn check_publication_directory(&self, binding: &NotePath, held: &File) -> Result<(), Error> {
        let current = self.publication_directory(binding)?;
        if !same_identity(&held.metadata()?, &current.metadata()?) {
            return Err(Error::Stale);
        }
        Ok(())
    }
}

fn validated_base(note: &EditableSource) -> Result<Metadata, Error> {
    let mut remaining = MAX_ENTRY;
    let (_, metadata, bytes) = note.binding.snapshot(Some((
        &mut remaining,
        MAX_ENTRY,
        "publication base is too large",
    )))?;
    if !same_generation(&note.generation, &metadata) || bytes != note.source.as_bytes() {
        return Err(Error::Stale);
    }
    Ok(metadata)
}

fn exchange_entries(from_dir: &File, from: &CStr, to_dir: &File, to: &CStr) -> io::Result<()> {
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    {
        use std::ffi::c_uint;

        unsafe extern "C" {
            #[cfg_attr(target_os = "macos", link_name = "renameatx_np")]
            #[cfg_attr(target_os = "linux", link_name = "renameat2")]
            fn native_exchange(
                from_dir: c_int,
                from: *const c_char,
                to_dir: c_int,
                to: *const c_char,
                flags: c_uint,
            ) -> c_int;
        }
        const EXCHANGE: c_uint = 2; // Darwin RENAME_SWAP and Linux RENAME_EXCHANGE
        // SAFETY: Both descriptors and C strings remain live for the call.
        status(unsafe {
            native_exchange(
                from_dir.as_raw_fd(),
                from.as_ptr(),
                to_dir.as_raw_fd(),
                to.as_ptr(),
                EXCHANGE,
            )
        })
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        let _ = (from_dir, from, to_dir, to);
        Err(io::ErrorKind::Unsupported.into())
    }
}
