//! Write-once receipts bind exact bytes to the two inodes and the operation.

use super::*;
use std::io::{Seek, SeekFrom};

const MAGIC: &[u8] = b"RKN-PUBLICATION\x01";
const INVALID: &str = "invalid publication evidence";
#[cfg(all(test, any(target_os = "macos", target_os = "linux")))]
const CAPACITY: &str = "publication evidence capacity exhausted";
const MAX_RECEIPT: usize = MAX_ENTRY + MAX_KEY + 256;
const STAMP_LEN: usize = 60;
// Keep the discovery header readable for the original format. The payload
// version requires a bound receipt inode and ownership-bearing stamps.
const PAYLOAD_VERSION: &[u8] = b"\x02";

#[derive(PartialEq, Eq)]
pub(super) struct Evidence {
    stamp: Vec<u8>,
    bytes: Vec<u8>,
}

impl Evidence {
    pub(super) fn new(file: &File, metadata: &Metadata, bytes: Vec<u8>) -> Result<Self, Error> {
        metadata::ordinary_permissions(file, metadata)?;
        if !same_generation(metadata, &file.metadata()?) {
            return Err(Error::Stale);
        }
        Ok(Self {
            stamp: Self::stamp(metadata)?,
            bytes,
        })
    }

    fn stamp(metadata: &Metadata) -> Result<Vec<u8>, Error> {
        let mut stamp = Vec::new();
        file_id(&mut stamp, metadata)?;
        stamp.extend(metadata.mode().to_le_bytes());
        stamp.extend(metadata.uid().to_le_bytes());
        stamp.extend(metadata.gid().to_le_bytes());
        // Exchange can change ctime. Identity, mode, mtime and bytes survive it.
        stamp.extend(metadata.mtime().to_le_bytes());
        stamp.extend(metadata.mtime_nsec().to_le_bytes());
        Ok(stamp)
    }

    #[cfg(all(test, any(target_os = "macos", target_os = "linux")))]
    pub(super) fn matches(&self, directory: &File, name: &CStr) -> bool {
        evidence(directory, name, self.bytes.len()).is_ok_and(|actual| actual == *self)
    }
}

pub(super) fn evidence(directory: &File, name: &CStr, limit: usize) -> Result<Evidence, Error> {
    let mut budget = limit;
    bounded_evidence(directory, name, &mut budget, limit, None)
}

pub(super) fn bounded_evidence(
    directory: &File,
    name: &CStr,
    budget: &mut usize,
    limit: usize,
    permitted: Option<[&Evidence; 2]>,
) -> Result<Evidence, Error> {
    let file = open_child(directory, name, Access::Read)?;
    let opened = file.metadata()?;
    check_target(&opened).map_err(|_| Error::Stale)?;
    if let Some(permitted) = permitted {
        // Check the descriptor we will read, even if the slot name has been
        // substituted with another Notebook's retained file.
        let stamp = Evidence::stamp(&opened)?;
        if !permitted.iter().any(|version| version.stamp == stamp) {
            return Err(Error::Stale);
        }
    }
    let (file, metadata, bytes) =
        snapshot_opened(directory, name, file, Some((budget, limit, INVALID)))?;
    let evidence = Evidence::new(&file, &metadata, bytes)?;
    if !same_generation(&opened, &metadata) || !owns_child(directory, name, &metadata) {
        return Err(Error::Stale);
    }
    Ok(evidence)
}

pub(super) struct Operation {
    id: usize,
    receipt: CString,
    pub(super) slot: CString,
}

impl Operation {
    fn new(id: usize) -> Self {
        Self {
            id,
            receipt: CString::new(format!("publication-{id}.receipt")).unwrap(),
            slot: CString::new(format!("publication-{id}.slot")).unwrap(),
        }
    }

    fn prefix(&self, directory: &File) -> Result<Vec<u8>, Error> {
        let mut bytes = MAGIC.to_vec();
        file_id(&mut bytes, &directory.metadata()?)?;
        bytes.extend((self.id as u32).to_le_bytes());
        Ok(bytes)
    }

    #[cfg(all(test, any(target_os = "macos", target_os = "linux")))]
    fn sizes(&self, directory: &File) -> io::Result<(Option<u64>, Option<u64>)> {
        fn size(file: io::Result<File>) -> io::Result<Option<u64>> {
            match file {
                Ok(file) => {
                    let metadata = file.metadata()?;
                    check_target(&metadata).map_err(io::Error::other)?;
                    Ok(Some(metadata.len()))
                }
                Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
                Err(error) => Err(error),
            }
        }
        Ok((
            size(private_file(directory, &self.receipt))?,
            size(open_child(directory, &self.slot, Access::Read))?,
        ))
    }
}

pub(super) struct Receipt {
    pub(super) operation: Operation,
    #[cfg(all(test, any(target_os = "macos", target_os = "linux")))]
    pub(super) key: Vec<u8>,
    sealed: SealedReceipt,
    pub(super) before: Evidence,
    pub(super) after: Evidence,
}

impl Receipt {
    fn slot_evidence(&self, directory: &File, budget: &mut usize) -> Result<Evidence, Error> {
        bounded_evidence(
            directory,
            &self.operation.slot,
            budget,
            MAX_ENTRY,
            Some([&self.before, &self.after]),
        )
    }

    #[cfg(all(test, any(target_os = "macos", target_os = "linux")))]
    pub(super) fn prepare(
        directory: &File,
        key: Vec<u8>,
        before: Evidence,
        source: &[u8],
        original: &File,
    ) -> Result<Self, Error> {
        // Fixed names bound discovery and make abandoned records consume capacity.
        // Reserve space for the larger file either side of the exchange.
        let mut total = (key.len()
            + before.bytes.len()
            + source.len()
            + 256
            + before.bytes.len().max(source.len())) as u64;
        let mut available = None;
        for id in 0..MAX_COUNT {
            let operation = Operation::new(id);
            let (receipt, slot) = operation.sizes(directory)?;
            if receipt.is_none() && slot.is_none() && available.is_none() {
                available = Some(operation);
            }
            total = total
                .saturating_add(receipt.unwrap_or(0))
                .saturating_add(slot.unwrap_or(0));
        }
        let operation = available
            .filter(|_| total <= MAX_TOTAL as u64)
            .ok_or(Error::Invalid(CAPACITY))?;
        // Reserve the receipt name first. No failed attempt deletes either entry.
        let mut receipt = open_child(directory, &operation.receipt, Access::Create)?;
        receipt.set_permissions(Permissions::from_mode(0o600))?;
        check_private_receipt(&receipt, &receipt.metadata()?)?;
        let mut staged = open_child(directory, &operation.slot, Access::Create)?;
        let original = original.metadata()?;
        let initial = staged.metadata()?;
        metadata::ordinary_permissions(&staged, &initial)?;
        metadata::same_owner(&original, &initial)?;
        staged.write_all(source)?;
        staged.set_permissions(Permissions::from_mode(original.mode() & 0o777))?;
        staged.sync_all()?;
        let final_metadata = staged.metadata()?;
        metadata::same_owner(&original, &final_metadata)?;
        if final_metadata.mode() != original.mode() {
            return Err(Error::Stale);
        }
        let after = Evidence::new(&staged, &final_metadata, source.to_vec())?;
        let mut record = operation.prefix(directory)?;
        field(&mut record, &key)?;
        record.extend(PAYLOAD_VERSION);
        file_id(&mut record, &receipt.metadata()?)?;
        for version in [&before, &after] {
            field(&mut record, &version.stamp)?;
            field(&mut record, &version.bytes)?;
        }
        receipt.write_all(&record)?;
        receipt.sync_all()?;
        let metadata = receipt.metadata()?;
        let prepared = Self {
            operation,
            key,
            sealed: SealedReceipt {
                held: receipt,
                metadata,
                bytes: record,
            },
            before,
            after,
        };
        prepared.validate(directory)?;
        directory.sync_all()?;
        Ok(prepared)
    }

    #[cfg(all(test, any(target_os = "macos", target_os = "linux")))]
    pub(super) fn validate(&self, directory: &File) -> Result<(), Error> {
        let mut budget = MAX_RECEIPT;
        self.sealed
            .validate(directory, &self.operation, &mut budget)
    }

    fn read(
        directory: &File,
        operation: Operation,
        mut header: Scope,
        budget: &mut usize,
    ) -> Result<Self, Error> {
        header.file.seek(SeekFrom::Start(0))?;
        let sealed = SealedReceipt::read(directory, &operation, header.file, budget)?;
        if !same_generation(&header.metadata, &sealed.metadata) {
            return Err(Error::Stale);
        }
        let mut payload = sealed
            .bytes
            .strip_prefix(header.bytes.as_slice())
            .and_then(|payload| payload.strip_prefix(PAYLOAD_VERSION))
            .ok_or(Error::Invalid(INVALID))?;
        let mut receipt_id = Vec::new();
        file_id(&mut receipt_id, &sealed.metadata)?;
        payload = payload
            .strip_prefix(receipt_id.as_slice())
            .ok_or(Error::Invalid(INVALID))?;
        fn version(payload: &mut &[u8]) -> Result<Evidence, Error> {
            let stamp = read_field(payload)?.to_vec();
            let bytes = read_field(payload)?.to_vec();
            if stamp.len() != STAMP_LEN {
                return Err(Error::Invalid(INVALID));
            }
            Ok(Evidence { stamp, bytes })
        }
        let before = version(&mut payload)?;
        let after = version(&mut payload)?;
        if !payload.is_empty()
            || before.stamp[..32] == after.stamp[..32]
            || before.bytes.len() + after.bytes.len() > MAX_ENTRY
        {
            return Err(Error::Invalid(INVALID));
        }
        Ok(Self {
            operation,
            #[cfg(all(test, any(target_os = "macos", target_os = "linux")))]
            key: header.key,
            sealed,
            before,
            after,
        })
    }
}

struct SealedReceipt {
    held: File,
    metadata: Metadata,
    bytes: Vec<u8>,
}

impl SealedReceipt {
    fn read(
        directory: &File,
        op: &Operation,
        file: File,
        budget: &mut usize,
    ) -> Result<Self, Error> {
        let (held, metadata, bytes) = snapshot_opened(
            directory,
            &op.receipt,
            file,
            Some((budget, MAX_RECEIPT, INVALID)),
        )?;
        check_private_receipt(&held, &metadata)?;
        Ok(Self {
            held,
            metadata,
            bytes,
        })
    }

    fn validate(&self, directory: &File, op: &Operation, budget: &mut usize) -> Result<(), Error> {
        let file = private_file(directory, &op.receipt)?;
        if !same_generation(&self.metadata, &file.metadata()?) {
            return Err(Error::Stale);
        }
        let current = Self::read(directory, op, file, budget)?;
        if !same_generation(&self.metadata, &current.metadata)
            || current.bytes != self.bytes
            || !same_generation(&self.metadata, &self.held.metadata()?)
        {
            return Err(Error::Stale);
        }
        Ok(())
    }
}

fn check_private_receipt(file: &File, metadata: &Metadata) -> Result<(), Error> {
    if !files::is_private_file(metadata) {
        return Err(Error::Invalid(INVALID));
    }
    metadata::ordinary_permissions(file, metadata)
}

struct Scope {
    file: File,
    metadata: Metadata,
    bytes: Vec<u8>,
    key: Vec<u8>,
}

impl Scope {
    fn read(directory: &File, op: &Operation, mut file: File) -> Result<Self, Error> {
        let metadata = file.metadata()?;
        check_private_receipt(&file, &metadata)?;
        let prefix = op.prefix(directory)?;
        let mut bytes = vec![0; prefix.len()];
        file.read_exact(&mut bytes)?;
        if bytes != prefix {
            return Err(Error::Invalid(INVALID));
        }
        let mut length = [0; 4];
        file.read_exact(&mut length)?;
        let size = u32::from_le_bytes(length) as usize;
        if size == 0 || size > MAX_KEY {
            return Err(Error::Invalid(INVALID));
        }
        let mut key = vec![0; size];
        file.read_exact(&mut key)?;
        validate_key(&key)?;
        if !same_generation(&metadata, &file.metadata()?)
            || !owns_child(directory, &op.receipt, &metadata)
        {
            return Err(Error::Stale);
        }
        bytes.extend(length);
        bytes.extend(&key);
        Ok(Self {
            file,
            metadata,
            bytes,
            key,
        })
    }
}

fn validate_key(mut key: &[u8]) -> Result<(), Error> {
    let root = read_field(&mut key)?;
    if !root.starts_with(b"/") || root.contains(&0) {
        return Err(Error::Invalid(INVALID));
    }
    take::<32>(&mut key)?;
    loop {
        let name = read_field(&mut key)?;
        let component = OsStr::from_bytes(name);
        if name.contains(&b'/') {
            return Err(Error::Invalid(INVALID));
        }
        relative_path(component)?;
        if key.is_empty() {
            direct_markdown_name(component)?;
            return Ok(());
        }
        take::<32>(&mut key)?;
    }
}

pub(super) struct Classified {
    pub(super) id: usize,
    pub(super) layout: PublicationEvidence,
    pub(super) bytes: Option<Vec<u8>>,
}

impl Classified {
    fn ambiguous(id: usize) -> Self {
        Self {
            id,
            layout: PublicationEvidence::Ambiguous,
            bytes: None,
        }
    }
}

pub(super) fn inspect(
    directory: &File,
    binding: &NotePath,
    key: &[u8],
    canonical: impl Fn() -> Option<Evidence>,
    before_classification: impl FnOnce(),
) -> Result<(Vec<Classified>, Vec<usize>), Error> {
    use PublicationEvidence::*;

    let mut records = Vec::new();
    let mut scoped = Vec::new();
    let mut unscoped = Vec::new();
    let mut budget = MAX_TOTAL;
    let mut slot_budget = MAX_TOTAL;
    for id in 0..MAX_COUNT {
        let operation = Operation::new(id);
        let file = match private_file(directory, &operation.receipt) {
            Ok(file) => file,
            Err(error) => {
                // Only probe the name to diagnose an orphan slot. Never read it.
                if error.kind() != io::ErrorKind::NotFound
                    || !matches!(
                        open_child(directory, &operation.slot, Access::Read),
                        Err(error) if error.kind() == io::ErrorKind::NotFound
                    )
                {
                    unscoped.push(id);
                }
                continue;
            }
        };
        let header = match Scope::read(directory, &operation, file) {
            Ok(header) => header,
            Err(_) => {
                unscoped.push(id);
                continue;
            }
        };
        if header.key != key {
            if conflicting_spelling(binding, key, &header.key)? {
                scoped.push(Classified::ambiguous(id));
            }
            continue;
        }
        match Receipt::read(directory, operation, header, &mut budget) {
            Ok(record) => {
                let slot = record.slot_evidence(directory, &mut slot_budget).ok();
                records.push((record, slot));
            }
            Err(_) => scoped.push(Classified::ambiguous(id)),
        }
    }
    let initial = if records.is_empty() {
        None
    } else {
        canonical()
    };
    before_classification();

    let mut budget = MAX_TOTAL;
    let mut slot_budget = MAX_TOTAL;
    for (record, slot) in &mut records {
        if slot.is_none()
            || record
                .sealed
                .validate(directory, &record.operation, &mut budget)
                .is_err()
            || record
                .slot_evidence(directory, &mut slot_budget)
                .ok()
                .as_ref()
                != slot.as_ref()
        {
            *slot = None;
        }
    }
    let canonical = initial.filter(|first| canonical().as_ref() == Some(first));

    // Walk back through the revalidated displaced slots. A broken link
    // invalidates predecessors without invalidating a newer verified exchange.
    let mut verified = Vec::new();
    let mut current = canonical.as_ref();
    while let Some((record, _)) = records.iter().find(|(record, slot)| {
        current == Some(&record.after)
            && slot.as_ref() == Some(&record.before)
            && !verified.contains(&record.operation.id)
    }) {
        verified.push(record.operation.id);
        current = Some(&record.before);
    }
    for (record, slot) in records {
        let layout =
            if canonical.as_ref() == Some(&record.before) && slot.as_ref() == Some(&record.after) {
                Prepared
            } else if slot.as_ref() != Some(&record.before) {
                Ambiguous
            } else if canonical.as_ref() == Some(&record.after) {
                Exchanged
            } else if verified.contains(&record.operation.id) {
                Superseded
            } else {
                Ambiguous
            };
        scoped.push(Classified {
            id: record.operation.id,
            layout,
            bytes: slot.filter(|_| layout != Ambiguous).map(|slot| slot.bytes),
        });
    }
    scoped.sort_unstable_by_key(|entry| entry.id);
    Ok((scoped, unscoped))
}
