//! Write-once receipts bind exact bytes to the two inodes and the operation.

use super::*;

const MAGIC: &[u8] = b"RKN-PUBLICATION\x01";
const INVALID: &str = "invalid publication evidence";
const CAPACITY: &str = "publication evidence capacity exhausted";
const MAX_RECEIPT: usize = MAX_ENTRY + MAX_KEY + 256;

#[derive(PartialEq, Eq)]
pub(super) struct Evidence {
    stamp: Vec<u8>,
    bytes: Vec<u8>,
}

impl Evidence {
    pub(super) fn new(metadata: &Metadata, bytes: Vec<u8>) -> Result<Self, Error> {
        let mut stamp = Vec::new();
        file_id(&mut stamp, metadata)?;
        stamp.extend(metadata.mode().to_le_bytes());
        // Exchange can change ctime. Identity, mode, mtime and bytes survive it.
        stamp.extend(metadata.mtime().to_le_bytes());
        stamp.extend(metadata.mtime_nsec().to_le_bytes());
        Ok(Self { stamp, bytes })
    }

    pub(super) fn matches(&self, directory: &File, name: &CStr) -> bool {
        evidence(directory, name, self.bytes.len()).is_ok_and(|actual| actual == *self)
    }
}

pub(super) fn evidence(directory: &File, name: &CStr, limit: usize) -> Result<Evidence, Error> {
    let mut budget = limit;
    bounded_evidence(directory, name, &mut budget, limit)
}

fn bounded_evidence(
    directory: &File,
    name: &CStr,
    budget: &mut usize,
    limit: usize,
) -> Result<Evidence, Error> {
    let (_, metadata, bytes) = snapshot_at(directory, name, Some((budget, limit, INVALID)))?;
    Evidence::new(&metadata, bytes)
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
    key: Vec<u8>,
    pub(super) before: Evidence,
    pub(super) after: Evidence,
}

impl Receipt {
    pub(super) fn prepare(
        directory: &File,
        key: Vec<u8>,
        before: Evidence,
        source: &[u8],
        mode: u32,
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
        let mut staged = open_child(directory, &operation.slot, Access::Create)?;
        staged.write_all(source)?;
        staged.set_permissions(Permissions::from_mode(mode & 0o777))?;
        staged.sync_all()?;
        let after = Evidence::new(&staged.metadata()?, source.to_vec())?;
        let mut record = operation.prefix(directory)?;
        field(&mut record, &key)?;
        for version in [&before, &after] {
            field(&mut record, &version.stamp)?;
            field(&mut record, &version.bytes)?;
        }
        receipt.write_all(&record)?;
        receipt.sync_all()?;
        if !owns_child(directory, &operation.receipt, &receipt.metadata()?) {
            return Err(Error::Stale);
        }
        directory.sync_all()?;
        Ok(Self {
            operation,
            key,
            before,
            after,
        })
    }

    fn read(directory: &File, operation: Operation, budget: &mut usize) -> Result<Self, Error> {
        let file = private_file(directory, &operation.receipt)?;
        let (_, _, record) = snapshot_opened(
            directory,
            &operation.receipt,
            file,
            Some((budget, MAX_RECEIPT, INVALID)),
        )?;
        let prefix = operation.prefix(directory)?;
        let mut payload = record
            .strip_prefix(prefix.as_slice())
            .ok_or(Error::Invalid(INVALID))?;
        let key = read_field(&mut payload)?.to_vec();
        fn version(payload: &mut &[u8]) -> Result<Evidence, Error> {
            let stamp = read_field(payload)?.to_vec();
            let bytes = read_field(payload)?.to_vec();
            if stamp.len() != 52 {
                return Err(Error::Invalid(INVALID));
            }
            Ok(Evidence { stamp, bytes })
        }
        let before = version(&mut payload)?;
        let after = version(&mut payload)?;
        if !payload.is_empty()
            || key.len() > MAX_KEY
            || before.stamp[..32] == after.stamp[..32]
            || before.bytes.len() + after.bytes.len() > MAX_ENTRY
        {
            return Err(Error::Invalid(INVALID));
        }
        Ok(Self {
            operation,
            key,
            before,
            after,
        })
    }
}

pub(super) fn inspect(
    directory: &File,
    key: &[u8],
    canonical: Option<&Evidence>,
    before_classification: impl FnOnce(),
) -> Vec<(usize, PublicationEvidence)> {
    use PublicationEvidence::*;

    let mut records = Vec::new();
    let mut result = Vec::new();
    let mut budget = MAX_TOTAL;
    let mut slot_budget = MAX_TOTAL;
    for id in 0..MAX_COUNT {
        let operation = Operation::new(id);
        if matches!(operation.sizes(directory), Ok((None, None))) {
            continue;
        }
        match Receipt::read(directory, operation, &mut budget) {
            Ok(record) if record.key == key => {
                let slot = bounded_evidence(
                    directory,
                    &record.operation.slot,
                    &mut slot_budget,
                    MAX_ENTRY,
                )
                .ok();
                records.push((record, slot));
            }
            Ok(_) => (),
            Err(_) => result.push((id, Ambiguous)),
        }
    }
    before_classification();
    // Walk back from the live canonical evidence through verified displaced slots.
    let mut verified = Vec::new();
    let mut current = canonical;
    while let Some((record, _)) = records.iter().find(|(record, slot)| {
        current == Some(&record.after)
            && slot.as_ref() == Some(&record.before)
            && !verified.contains(&record.operation.id)
    }) {
        verified.push(record.operation.id);
        current = Some(&record.before);
    }
    for (record, slot) in &records {
        let layout = if canonical == Some(&record.before) && slot.as_ref() == Some(&record.after) {
            Prepared
        } else if slot.as_ref() != Some(&record.before) {
            Ambiguous
        } else if canonical == Some(&record.after) {
            Exchanged
        } else if verified.contains(&record.operation.id) {
            Superseded
        } else {
            Ambiguous
        };
        result.push((record.operation.id, layout));
    }
    result.sort_unstable_by_key(|(id, _)| *id);
    result
}
