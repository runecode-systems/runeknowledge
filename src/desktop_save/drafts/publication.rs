//! Desktop-only publication of an acknowledged Markdown checkpoint.

use super::*;

mod receipt;
use receipt::evidence;

mod metadata;
#[cfg(all(test, any(target_os = "macos", target_os = "linux")))]
use receipt::{Evidence, Receipt};

#[cfg(all(test, any(target_os = "macos", target_os = "linux")))]
pub(crate) mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PublicationEvidence {
    Prepared,
    Exchanged,
    Superseded,
    Ambiguous,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct PublicationInspection {
    /// Operations whose scope identifies the requested note.
    pub scoped: Vec<(usize, PublicationEvidence)>,
    /// Evidence names that cannot be attributed to any note.
    pub unscoped: Vec<usize>,
}

#[cfg(all(test, any(target_os = "macos", target_os = "linux")))]
#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    BeforeExchange,
    BeforeDirectorySync,
    BeforeAcknowledgement,
}

impl DraftStore {
    /// Publication requires an exchange that cannot displace a directory.
    #[doc(hidden)]
    pub fn publish_checkpoint(
        &self,
        _note: &EditableSource,
        _token: &str,
        _source: &str,
    ) -> Result<Save, Error> {
        Err(io::Error::from(io::ErrorKind::Unsupported).into())
    }

    #[cfg(all(test, any(target_os = "macos", target_os = "linux")))]
    fn publish_with(
        &self,
        note: &EditableSource,
        token: &str,
        source: &str,
        mut checkpoint: impl FnMut(Phase) -> io::Result<()>,
        exchange: impl FnOnce(&File, &CStr, &File, &CStr) -> io::Result<()>,
        mut sync_directory: impl FnMut(&File) -> io::Result<()>,
    ) -> Result<Save, Error> {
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
        if device != parent.metadata()?.dev() || device != original.metadata()?.dev() {
            return Err(io::Error::from(io::ErrorKind::CrossesDevices).into());
        }
        if note.source == source {
            return Ok(Save::Unchanged);
        }

        let before = Evidence::new(
            &original,
            &original.metadata()?,
            note.source.as_bytes().to_vec(),
        )?;
        let record = Receipt::prepare(&directory, key, before, source.as_bytes(), &original)?;
        parent.sync_all()?;
        if evidence(&directory, &record.operation.slot, MAX_ENTRY)? != record.after {
            return Err(Error::Stale);
        }
        self.check_publication_directory(binding, &directory)?;
        validated_base(note)?;
        if binding_key(binding, false)? != record.key {
            return Err(Error::Stale);
        }
        record.validate(&directory)?;
        checkpoint(Phase::BeforeExchange)?;
        record.validate(&directory)?;
        // The synthetic exchange handles target type substitution itself.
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
            || binding_key(binding, false).as_deref().ok() != Some(record.key.as_slice())
            || record.validate(&directory).is_err()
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

    /// Inspect without replay, cleanup, or creating directories.
    #[doc(hidden)]
    pub fn inspect_publications(
        &self,
        root: &Path,
        directory: &File,
        path: &str,
    ) -> Result<PublicationInspection, Error> {
        self.inspect_publications_with(root, directory, path, || {})
    }

    /// Return only the retained bytes verified by this inspection.
    #[doc(hidden)]
    pub fn read_publication_slot(
        &self,
        root: &Path,
        directory: &File,
        path: &str,
        operation: usize,
    ) -> Result<Vec<u8>, Error> {
        let binding = NotePath::open(root, directory, path)?;
        let directory = self.publication_directory(&binding)?;
        let _lock = DirectoryLock::acquire(&directory)?;
        let key = binding_key(&binding, true)?;
        self.classify(&binding, &directory, &key, true, || {})?
            .0
            .into_iter()
            .find(|entry| entry.id == operation)
            .and_then(|entry| entry.bytes)
            .ok_or(Error::Stale)
    }

    /// Inspect both recovery layers under one store lock. A checkpoint database
    /// failure does not erase the independently verified publication result.
    #[doc(hidden)]
    pub fn inspect_recovery(
        &self,
        note: &EditableSource,
    ) -> Result<(PublicationInspection, Option<DraftVersion>), Error> {
        let directory = self.directory_for(note)?;
        let _lock = DirectoryLock::acquire(&directory)?;
        let key = binding_key(&note.binding, false)?;
        let (scoped, unscoped) = self.classify(&note.binding, &directory, &key, false, || {})?;
        let inspection = PublicationInspection {
            scoped: scoped
                .into_iter()
                .map(|entry| (entry.id, entry.layout))
                .collect(),
            unscoped,
        };
        let version = if inspection
            .scoped
            .iter()
            .any(|(_, evidence)| *evidence == PublicationEvidence::Ambiguous)
        {
            None
        } else {
            (|| {
                let (_, generation) = identity(note)?;
                let db = Database::read(&directory)?;
                db.require_exact_spelling(&note.binding, &key)?;
                Ok::<_, Error>(db.version(note, &key, &generation))
            })()
            .ok()
        };
        if !note.same_base(&note.reread_for_recovery()?) {
            return Err(Error::Stale);
        }
        self.check_publication_directory(&note.binding, &directory)?;
        Ok((inspection, version))
    }

    #[doc(hidden)]
    pub fn compare_retained(
        &self,
        note: &EditableSource,
        operation: usize,
    ) -> Result<super::RetainedComparison, Error> {
        let binding = &note.binding;
        let directory = self.publication_directory(binding)?;
        let _lock = DirectoryLock::acquire(&directory)?;
        let key = binding_key(binding, false)?;
        let entry = self
            .classify(binding, &directory, &key, false, || {})?
            .0
            .into_iter()
            .find(|entry| entry.id == operation)
            .ok_or(Error::Stale)?;
        let bytes = entry.bytes.ok_or(Error::Stale)?;
        let retained =
            String::from_utf8(bytes).map_err(|_| Error::Invalid("expected valid UTF-8"))?;
        let current = note.reread_for_recovery()?;
        if !note.same_base(&current) {
            return Err(Error::Stale);
        }
        // Tie the result to the same retained slot after verifying the current note.
        let verified = self
            .classify(binding, &directory, &key, false, || {})?
            .0
            .into_iter()
            .any(|latest| {
                latest.id == operation
                    && latest.layout == entry.layout
                    && latest.bytes.as_deref() == Some(retained.as_bytes())
            });
        if !verified || !current.same_base(&note.reread_for_recovery()?) {
            return Err(Error::Stale);
        }
        self.check_publication_directory(binding, &directory)?;
        Ok(super::RetainedComparison {
            current: current.source,
            retained,
            evidence: entry.layout,
        })
    }

    fn inspect_publications_with(
        &self,
        root: &Path,
        directory: &File,
        path: &str,
        before_classification: impl FnOnce(),
    ) -> Result<PublicationInspection, Error> {
        let binding = NotePath::open(root, directory, path)?;
        self.inspect_bound_publications(&binding, before_classification)
    }

    fn inspect_bound_publications(
        &self,
        binding: &NotePath,
        before_classification: impl FnOnce(),
    ) -> Result<PublicationInspection, Error> {
        let key = binding_key(binding, true)?;
        let directory = match self.publication_directory(binding) {
            Ok(directory) => directory,
            Err(Error::Io(error)) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(PublicationInspection::default());
            }
            Err(error) => return Err(error),
        };
        let _lock = DirectoryLock::acquire(&directory)?;
        let (scoped, unscoped) =
            self.classify(binding, &directory, &key, true, before_classification)?;
        Ok(PublicationInspection {
            scoped: scoped
                .into_iter()
                .map(|entry| (entry.id, entry.layout))
                .collect(),
            unscoped,
        })
    }

    pub(super) fn require_certain_publications(
        &self,
        binding: &NotePath,
        directory: &File,
        key: &[u8],
    ) -> Result<(), Error> {
        let (scoped, _) = self.classify(binding, directory, key, false, || {})?;
        if scoped
            .iter()
            .any(|entry| entry.layout == PublicationEvidence::Ambiguous)
        {
            return Err(Error::Unknown(io::Error::other(
                "ambiguous publication evidence",
            )));
        }
        Ok(())
    }

    pub(super) fn require_manual_save_safety(
        &self,
        binding: &NotePath,
        directory: &File,
        key: &[u8],
        replacing: bool,
        during_inspection: impl FnOnce(),
    ) -> Result<(), Error> {
        let (scoped, _) = self.classify(binding, directory, key, false, during_inspection)?;
        // A manual rename would detach verified receipts from the live inode.
        if scoped
            .iter()
            .any(|entry| replacing || entry.layout == PublicationEvidence::Ambiguous)
        {
            return Err(Error::Unknown(io::Error::other(
                "retained publication evidence prevents manual save",
            )));
        }
        Ok(())
    }

    fn classify(
        &self,
        binding: &NotePath,
        directory: &File,
        key: &[u8],
        allow_missing: bool,
        before_classification: impl FnOnce(),
    ) -> Result<(Vec<receipt::Classified>, Vec<usize>), Error> {
        let canonical = || evidence(binding.parent(), &binding.name, MAX_ENTRY).ok();
        let result = receipt::inspect(directory, binding, key, canonical, before_classification)?;
        self.check_publication_directory(binding, directory)?;
        if binding_key(binding, allow_missing)? != key {
            return Err(Error::Stale);
        }
        Ok(result)
    }

    pub(super) fn publication_directory(&self, binding: &NotePath) -> Result<File, Error> {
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

#[cfg(all(test, any(target_os = "macos", target_os = "linux")))]
fn validated_base(note: &EditableSource) -> Result<File, Error> {
    let mut remaining = MAX_ENTRY;
    let (file, metadata, bytes) = note.binding.snapshot(Some((
        &mut remaining,
        MAX_ENTRY,
        "publication base is too large",
    )))?;
    if !same_generation(&note.generation, &metadata) || bytes != note.source.as_bytes() {
        return Err(Error::Stale);
    }
    metadata::ordinary_permissions(&file, &metadata)?;
    Ok(file)
}
