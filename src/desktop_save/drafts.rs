//! Private, bounded recovery storage. The Notebook remains canonical.
use super::*;
use std::os::unix::fs::MetadataExt;
use std::time::UNIX_EPOCH;

mod files;
mod publication;
mod recovery;
use files::{exact_entry, private_directory, private_file, replace};
#[cfg(all(test, any(target_os = "macos", target_os = "linux")))]
pub(crate) use publication::tests as publication_tests;
pub use publication::{PublicationEvidence, PublicationInspection};
pub use recovery::RetainedComparison;

pub(super) fn verify_spelling(binding: &NotePath) -> Result<(), Error> {
    binding_key(binding, false).map(|_| ())
}

const MAGIC: &[u8] = b"RKN-DRAFT\x01";
const MAX_ENTRY: usize = 2 * 1024 * 1024;
const MAX_TOTAL: usize = 16 * 1024 * 1024;
const MAX_COUNT: usize = 64;
const MAX_KEY: usize = 16 * 1024;
const DATABASE: &CStr = c"drafts";
const STAGING: &CStr = c"drafts.tmp";

pub struct DraftStore {
    directory: PathBuf,
}

pub struct DraftVersion {
    pub token: String,
    pub draft: Option<RecoveredDraft>,
}

pub struct RecoveredDraft {
    pub original: String,
    pub source: String,
    pub matches_base: bool,
}

#[derive(Default)]
struct Database {
    sequence: u64,
    removal_floor: u64,
    entries: Vec<Entry>,
    removals: Vec<(Vec<u8>, u64)>,
}

struct Entry {
    key: Vec<u8>,
    generation: Vec<u8>,
    original: String,
    source: String,
    sequence: u64,
}

impl DraftStore {
    /// The caller supplies the app-local recovery directory.
    pub fn new(directory: PathBuf) -> Self {
        Self { directory }
    }

    pub fn inspect(&self, note: &EditableSource) -> Result<DraftVersion, Error> {
        self.access(note, |_, db, key, generation| {
            Ok(db.version(note, &key, &generation))
        })
    }

    pub fn checkpoint(
        &self,
        note: &EditableSource,
        expected: &str,
        source: &str,
    ) -> Result<String, Error> {
        check_line_endings(source)?;
        if !note.is_editable() || note.source().len().saturating_add(source.len()) > MAX_ENTRY {
            return Err(Error::Invalid("draft entry is too large or uneditable"));
        }
        self.access(note, |directory, db, key, generation| {
            let index = db.expect(&key, expected)?;
            let sequence = db.advance()?;
            let entry = Entry {
                key,
                generation,
                original: note.source().to_owned(),
                source: source.to_owned(),
                sequence,
            };
            if let Some(index) = index {
                // A checkpoint may only extend the exact editing base it observed.
                let old = &db.entries[index];
                if old.generation != entry.generation || old.original != entry.original {
                    return Err(Error::Stale);
                }
                db.entries[index] = entry;
            } else {
                db.entries.push(entry);
            }
            db.persist(directory)?;
            Ok(format!("d{sequence}"))
        })
    }

    pub fn discard(&self, note: &EditableSource, expected: &str) -> Result<String, Error> {
        self.access(note, |directory, db, key, _| {
            if let Some(index) = db.expect(&key, expected)? {
                db.entries.swap_remove(index);
            }
            // Fence even an absent entry: an unacknowledged worker may still
            // attempt its initial checkpoint using the same observed token.
            let sequence = db.advance()?;
            db.removals.retain(|(removed, _)| *removed != key);
            db.removals.push((key.clone(), sequence));
            if db.removals.len() > MAX_COUNT {
                db.removal_floor = db.removals.remove(0).1;
            }
            db.persist(directory)?;
            Ok(db.token(&key, None))
        })
    }

    /// Validate an exact recovery copy and pin it against concurrent store
    /// mutations for as long as the returned directory descriptor is held.
    #[doc(hidden)]
    pub fn lock_checkpoint(
        &self,
        note: &EditableSource,
        token: &str,
        source: &str,
    ) -> Result<File, Error> {
        let (key, _) = identity(note)?;
        let directory = self.directory_for(note)?;
        match directory.try_lock_shared() {
            Ok(()) => (),
            Err(TryLockError::WouldBlock) => return Err(Error::Busy),
            Err(TryLockError::Error(error)) => return Err(error.into()),
        }
        let db = Database::read(&directory)?;
        db.require_exact_spelling(&note.binding, &key)?;
        let entry = db.expect(&key, token)?.map(|index| &db.entries[index]);
        if !entry.is_some_and(|entry| entry.source == source) {
            return Err(Error::Stale);
        }
        // A visible rename may have come from a writer whose sync failed.
        private_file(&directory, DATABASE)?.sync_all()?;
        directory.sync_all()?;
        self.require_certain_publications(&note.binding, &directory, &key)?;
        Ok(directory)
    }

    fn directory_for(&self, note: &EditableSource) -> Result<File, Error> {
        note.binding.check()?;
        Ok(private_directory(
            &self.directory,
            &note.binding.root.directory.metadata()?,
            true,
        )?)
    }

    fn access<T>(
        &self,
        note: &EditableSource,
        action: impl FnOnce(&File, &mut Database, Vec<u8>, Vec<u8>) -> Result<T, Error>,
    ) -> Result<T, Error> {
        let (key, generation) = identity(note)?;
        let directory = self.directory_for(note)?;
        // Mutations must fail while shutdown pins a checkpoint. Waiting here
        // could let a secondary window discard it as soon as the owner exits.
        let _lock = DirectoryLock::acquire(&directory)?;
        let mut db = Database::read(&directory)?;
        db.require_exact_spelling(&note.binding, &key)?;
        self.require_certain_publications(&note.binding, &directory, &key)?;
        let result = action(&directory, &mut db, key, generation)?;
        note.binding.check()?;
        Ok(result)
    }
}

fn file_id(bytes: &mut Vec<u8>, metadata: &Metadata) -> Result<(), Error> {
    // Birth time guards against recycling a directory or note inode between sessions.
    let born = metadata
        .created()?
        .duration_since(UNIX_EPOCH)
        .map_err(|_| invalid())?;
    for value in [
        metadata.dev(),
        metadata.ino(),
        born.as_secs(),
        u64::from(born.subsec_nanos()),
    ] {
        bytes.extend(value.to_le_bytes());
    }
    Ok(())
}

fn binding_key(binding: &NotePath, allow_missing: bool) -> Result<Vec<u8>, Error> {
    let mut key = Vec::new();
    let canonical = sketch::opened_path(&binding.root.directory)?;
    if fs::canonicalize(&binding.root.root)? != canonical {
        return Err(Error::Stale);
    }
    field(&mut key, canonical.as_os_str().as_bytes())?;
    file_id(&mut key, &binding.root.directory.metadata()?)?;
    let mut parent = &binding.root.directory;
    for (name, file) in &binding.ancestors {
        let metadata = file.metadata()?;
        exact_entry(parent, name, &metadata)?;
        field(&mut key, name.to_bytes())?;
        file_id(&mut key, &metadata)?;
        parent = file;
    }
    match open_child(parent, &binding.name, Access::Read) {
        Ok(file) => exact_entry(parent, &binding.name, &file.metadata()?)?,
        Err(error) if allow_missing && error.kind() == io::ErrorKind::NotFound => {}
        _ => return Err(Error::Stale),
    }
    binding.check()?;
    field(&mut key, binding.name.to_bytes())?;
    if key.len() > MAX_KEY {
        return Err(invalid().into());
    }
    Ok(key)
}

fn identity(note: &EditableSource) -> Result<(Vec<u8>, Vec<u8>), Error> {
    let key = binding_key(&note.binding, false)?;
    let metadata = &note.generation;
    let mut generation = Vec::new();
    file_id(&mut generation, metadata)?;
    generation.extend(metadata.mode().to_le_bytes());
    for value in [
        metadata.ctime(),
        metadata.ctime_nsec(),
        metadata.mtime(),
        metadata.mtime_nsec(),
    ] {
        generation.extend(value.to_le_bytes());
    }
    Ok((key, generation))
}

fn conflicting_spelling(
    binding: &NotePath,
    mut key: &[u8],
    mut stored: &[u8],
) -> Result<bool, Error> {
    if stored == key
        || read_field(&mut stored)? != read_field(&mut key)?
        || take::<32>(&mut stored)? != take::<32>(&mut key)?
    {
        return Ok(false);
    }
    // Compare identities along the pinned chain. Only the filesystem decides
    // whether another spelling leads to the same entry.
    let mut parent = &binding.root.directory;
    for (name, directory) in &binding.ancestors {
        let old_name = read_field(&mut stored)?;
        read_field(&mut key)?;
        if stored.is_empty() || take::<32>(&mut stored)? != take::<32>(&mut key)? {
            return Ok(false);
        }
        if old_name != name.to_bytes()
            && !owns_child(parent, &key_component(old_name)?, &directory.metadata()?)
        {
            return Ok(false);
        }
        parent = directory;
    }
    let old_name = read_field(&mut stored)?;
    if !stored.is_empty() {
        return Ok(false);
    }
    if old_name == binding.name.to_bytes() {
        return Ok(true);
    }
    let leaf = match open_child(parent, &binding.name, Access::Read) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error.into()),
    };
    Ok(owns_child(
        parent,
        &key_component(old_name)?,
        &leaf.metadata()?,
    ))
}

fn key_component(bytes: &[u8]) -> Result<CString, Error> {
    if bytes.contains(&b'/') {
        return Err(invalid().into());
    }
    relative_path(OsStr::from_bytes(bytes))?;
    CString::new(bytes).map_err(|_| invalid().into())
}

impl Database {
    fn version(&self, note: &EditableSource, key: &[u8], generation: &[u8]) -> DraftVersion {
        let entry = self.find(key).map(|index| &self.entries[index]);
        DraftVersion {
            token: self.token(key, entry),
            draft: entry.map(|entry| RecoveredDraft {
                matches_base: entry.generation == generation && entry.original == note.source(),
                original: entry.original.clone(),
                source: entry.source.clone(),
            }),
        }
    }

    fn require_exact_spelling(&self, binding: &NotePath, key: &[u8]) -> Result<(), Error> {
        for entry in &self.entries {
            if conflicting_spelling(binding, key, &entry.key)? {
                return Err(Error::Unknown(io::Error::other(
                    "conflicting draft spelling",
                )));
            }
        }
        Ok(())
    }

    fn find(&self, key: &[u8]) -> Option<usize> {
        self.entries.iter().position(|entry| entry.key == key)
    }

    fn token(&self, key: &[u8], entry: Option<&Entry>) -> String {
        entry.map_or_else(
            || format!("a{}:{}", self.sequence, hex_key(key)),
            |entry| format!("d{}", entry.sequence),
        )
    }

    fn expect(&self, key: &[u8], expected: &str) -> Result<Option<usize>, Error> {
        let index = self.find(key);
        let matches = if let Some(index) = index {
            self.token(key, Some(&self.entries[index])) == expected
        } else {
            // Remember deletions per note so a delayed create cannot revive a
            // discarded draft. If history fills, older absent tokens expire.
            expected
                .strip_prefix('a')
                .and_then(|value| value.split_once(':'))
                .and_then(|(sequence, scope)| {
                    sequence.parse::<u64>().ok().map(|seen| (seen, scope))
                })
                .is_some_and(|(seen, scope)| {
                    seen >= self.removal_floor
                        && seen <= self.sequence
                        && scope == hex_key(key)
                        && !self
                            .removals
                            .iter()
                            .any(|(removed, at)| removed == key && *at > seen)
                })
        };
        if !matches {
            return Err(Error::Stale);
        }
        Ok(index)
    }

    fn advance(&mut self) -> Result<u64, Error> {
        self.sequence = self.sequence.checked_add(1).ok_or_else(invalid)?;
        Ok(self.sequence)
    }

    fn read(directory: &File) -> Result<Self, Error> {
        let mut bytes = Vec::new();
        match private_file(directory, DATABASE) {
            Ok(file) => file.take((MAX_TOTAL + 1) as u64).read_to_end(&mut bytes)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(error.into()),
        };
        Self::decode(&bytes)
    }

    fn decode(bytes: &[u8]) -> Result<Self, Error> {
        if bytes.len() > MAX_TOTAL {
            return Err(invalid().into());
        }
        let mut bytes = bytes.strip_prefix(MAGIC).ok_or_else(invalid)?;
        let sequence = u64::from_le_bytes(take(&mut bytes)?);
        let removal_floor = u64::from_le_bytes(take(&mut bytes)?);
        let count = u32::from_le_bytes(take(&mut bytes)?) as usize;
        let removal_count = u32::from_le_bytes(take(&mut bytes)?) as usize;
        if removal_floor > sequence || count > MAX_COUNT || removal_count > MAX_COUNT {
            return Err(invalid().into());
        }
        let mut db = Self {
            sequence,
            removal_floor,
            entries: Vec::with_capacity(count),
            removals: Vec::with_capacity(removal_count),
        };
        for _ in 0..count {
            let mut frame = read_field(&mut bytes)?;
            let sequence = u64::from_le_bytes(take(&mut frame)?);
            let key = read_field(&mut frame)?.to_vec();
            let generation = read_field(&mut frame)?.to_vec();
            let original =
                String::from_utf8(read_field(&mut frame)?.to_vec()).map_err(|_| invalid())?;
            let source =
                String::from_utf8(read_field(&mut frame)?.to_vec()).map_err(|_| invalid())?;
            if !frame.is_empty()
                || key.is_empty()
                || key.len() > MAX_KEY
                || generation.len() != 68
                || sequence == 0
                || sequence > db.sequence
                || db.find(&key).is_some()
                || db.entries.iter().any(|entry| entry.sequence == sequence)
            {
                return Err(invalid().into());
            }
            check_line_endings(&original)?;
            check_line_endings(&source)?;
            db.entries.push(Entry {
                key,
                generation,
                original,
                source,
                sequence,
            });
        }
        let mut prior = removal_floor;
        for _ in 0..removal_count {
            let at = u64::from_le_bytes(take(&mut bytes)?);
            let key = read_field(&mut bytes)?.to_vec();
            if key.is_empty()
                || key.len() > MAX_KEY
                || at <= prior
                || at > sequence
                || db.removals.iter().any(|(removed, _)| *removed == key)
                || db
                    .entries
                    .iter()
                    .any(|entry| entry.sequence == at || (entry.key == key && entry.sequence < at))
            {
                return Err(invalid().into());
            }
            db.removals.push((key, at));
            prior = at;
        }
        if !bytes.is_empty() {
            return Err(invalid().into());
        }
        Ok(db)
    }

    fn persist(&self, directory: &File) -> Result<(), Error> {
        if self.entries.len() > MAX_COUNT {
            return Err(Error::Invalid("draft store is full"));
        }
        let mut bytes = MAGIC.to_vec();
        bytes.extend(self.sequence.to_le_bytes());
        bytes.extend(self.removal_floor.to_le_bytes());
        bytes.extend((self.entries.len() as u32).to_le_bytes());
        bytes.extend((self.removals.len() as u32).to_le_bytes());
        for entry in &self.entries {
            let mut frame = entry.sequence.to_le_bytes().to_vec();
            field(&mut frame, &entry.key)?;
            field(&mut frame, &entry.generation)?;
            field(&mut frame, entry.original.as_bytes())?;
            field(&mut frame, entry.source.as_bytes())?;
            if bytes.len() + 4 + frame.len() > MAX_TOTAL {
                return Err(Error::Invalid("draft store is full"));
            }
            field(&mut bytes, &frame)?;
        }

        for (key, at) in &self.removals {
            bytes.extend(at.to_le_bytes());
            field(&mut bytes, key)?;
        }
        if bytes.len() > MAX_TOTAL {
            return Err(Error::Invalid("draft store is full"));
        }

        replace(directory, &bytes)?;
        Ok(())
    }
}

fn hex_key(key: &[u8]) -> String {
    const DIGITS: &[u8] = b"0123456789abcdef";
    let mut encoded = String::with_capacity(2 * key.len());
    for byte in key {
        encoded.push(char::from(DIGITS[usize::from(byte >> 4)]));
        encoded.push(char::from(DIGITS[usize::from(byte & 15)]));
    }
    encoded
}

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid draft recovery store")
}

fn take<const N: usize>(bytes: &mut &[u8]) -> io::Result<[u8; N]> {
    let (value, rest) = bytes.split_at_checked(N).ok_or_else(invalid)?;
    *bytes = rest;
    Ok(value.try_into().unwrap())
}

fn field(bytes: &mut Vec<u8>, value: &[u8]) -> io::Result<()> {
    if value.len() > MAX_ENTRY {
        return Err(invalid());
    }
    bytes.extend((value.len() as u32).to_le_bytes());
    bytes.extend(value);
    Ok(())
}

fn read_field<'a>(bytes: &mut &'a [u8]) -> io::Result<&'a [u8]> {
    let length = u32::from_le_bytes(take(bytes)?) as usize;
    if length > MAX_ENTRY {
        return Err(invalid());
    }
    let (value, rest) = bytes.split_at_checked(length).ok_or_else(invalid)?;
    *bytes = rest;
    Ok(value)
}

#[cfg(test)]
mod tests;
