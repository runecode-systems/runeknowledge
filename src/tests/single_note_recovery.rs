use super::*;
use crate::fixture::inventory;
use crate::resolve::frontmatter;
use std::mem::ManuallyDrop;

const NOTE: &str = "Tide log.md";
const COLLECTION: &str = "experimental-collection.txt";
const COLLECTION_BYTES: &[u8] =
    include_bytes!("../../examples/collection-scoped-resolve/harbor/experimental-collection.txt");
const BASE: &[u8] =
    include_bytes!("../../examples/collection-scoped-resolve/harbor/Tide log.md.fixture");
const MARKER: &str = "\nRecovery proof: ";
const ADDITION: &[u8] = b"\nRecovery proof: western pier\n";
const OTHER: &[u8] = b"\nRecovery proof: eastern pier\n";
const ID: u128 = 42;
const NOTE_LIMIT: usize = 4096;
const ROOT_LIMIT: usize = 4096;
const MAGIC: &[u8] = b"RKF2\x01harbor\0n42\0Tide log.md\0";
const RECORD_LIMIT: usize = MAGIC.len() + 4 * 16 + 3 * 2 + ROOT_LIMIT + 2 * NOTE_LIMIT;
const INVALID: Error = Error::Invalid("invalid single-note proof intent");

type Identity = [u8; 16];

fn identity(metadata: &Metadata) -> Identity {
    let mut bytes = [0; 16];
    bytes[..8].copy_from_slice(&metadata.dev().to_le_bytes());
    bytes[8..].copy_from_slice(&metadata.ino().to_le_bytes());
    bytes
}

struct Intent<'a> {
    id: u128,
    root: &'a [u8],
    directory: Identity,
    original: Identity,
    staged: Identity,
    base: &'a [u8],
    result: &'a [u8],
}

impl<'a> Intent<'a> {
    fn addition(&self) -> Option<&'a [u8]> {
        let root = self.root.strip_prefix(b"/")?;
        let addition = self.result.strip_prefix(self.base)?;
        let line = str::from_utf8(addition)
            .ok()?
            .strip_prefix(MARKER)?
            .strip_suffix('\n')?;
        let base = frontmatter(str::from_utf8(self.base).ok()?).ok()?;
        let result = frontmatter(str::from_utf8(self.result).ok()?).ok()?;
        (self.id != 0
            && self.root.len() <= ROOT_LIMIT
            && root.split(|&byte| byte == b'/').all(|part| {
                !part.is_empty() && part != b"." && part != b".." && !part.contains(&0)
            })
            && self.base.len() <= NOTE_LIMIT
            && self.result.len() <= NOTE_LIMIT
            && base.id == Some("n42")
            && result.id == base.id
            && result.body_start == base.body_start
            && self.base.len() > base.body_start
            && self.base.ends_with(b"\n")
            && !line.is_empty()
            && !line.chars().any(char::is_control)
            && self.original != self.staged
            && [self.original, self.staged]
                .iter()
                .all(|file| file[..8] == self.directory[..8] && file[8..] != [0; 8])
            && self.directory[8..] != [0; 8])
            .then_some(addition)
    }

    fn encode(&self) -> Result<Vec<u8>, Error> {
        self.addition().ok_or(INVALID)?;
        let mut bytes = MAGIC.to_vec();
        bytes.extend(self.id.to_le_bytes());
        for field in [self.directory, self.original, self.staged] {
            bytes.extend(field);
        }
        for field in [self.root, self.base, self.result] {
            bytes.extend(
                u16::try_from(field.len())
                    .map_err(|_| INVALID)?
                    .to_le_bytes(),
            );
            bytes.extend(field);
        }
        Ok(bytes)
    }

    fn decode(bytes: &'a [u8]) -> Option<Self> {
        fn take<'a>(bytes: &mut &'a [u8], len: usize) -> Option<&'a [u8]> {
            let (head, tail) = bytes.split_at_checked(len)?;
            *bytes = tail;
            Some(head)
        }

        fn field<'a>(bytes: &mut &'a [u8], limit: usize) -> Option<&'a [u8]> {
            let len = usize::from(u16::from_le_bytes(take(bytes, 2)?.try_into().ok()?));
            (len <= limit).then_some(())?;
            take(bytes, len)
        }

        let mut bytes = bytes.strip_prefix(MAGIC)?;
        let intent = Self {
            id: u128::from_le_bytes(take(&mut bytes, 16)?.try_into().ok()?),
            directory: take(&mut bytes, 16)?.try_into().ok()?,
            original: take(&mut bytes, 16)?.try_into().ok()?,
            staged: take(&mut bytes, 16)?.try_into().ok()?,
            root: field(&mut bytes, ROOT_LIMIT)?,
            base: field(&mut bytes, NOTE_LIMIT)?,
            result: field(&mut bytes, NOTE_LIMIT)?,
        };
        intent.addition()?;
        bytes.is_empty().then_some(intent)
    }
}

fn record_path(scratch: &Path, id: u128) -> PathBuf {
    scratch.join(format!("{id:032x}.op"))
}

fn persist(scratch: &Path, intent: &Intent<'_>, partial: bool) -> Result<(), Error> {
    let bytes = intent.encode()?;
    let parent = File::open(scratch)?;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(record_path(scratch, intent.id))?;
    file.set_permissions(Permissions::from_mode(0o600))?;
    if partial {
        file.write_all(&bytes[..bytes.len() / 2])?;
        return Err(io::Error::from(io::ErrorKind::StorageFull).into());
    }
    file.write_all(&bytes)?;
    file.sync_all()?;
    parent.sync_all()?;
    Ok(())
}

fn read_record(path: &Path) -> Option<Vec<u8>> {
    let before = regular_metadata(path).ok()?;
    let mut file = File::open(path).ok()?.take((RECORD_LIMIT + 1) as u64);
    if before.mode() & 0o7777 != 0o600
        || !same_generation(&before, &file.get_ref().metadata().ok()?)
    {
        return None;
    }
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).ok()?;
    (bytes.len() <= RECORD_LIMIT
        && bytes.len() as u64 == before.len()
        && same_generation(&before, &regular_metadata(path).ok()?))
    .then_some(bytes)
}

fn check_collection(notebook: &Notebook) -> Result<(), Error> {
    let (_, bytes) = snapshot(notebook, COLLECTION, COLLECTION_BYTES.len())?;
    if bytes != COLLECTION_BYTES {
        return Err(Error::Stale);
    }
    Ok(())
}

struct Request {
    root: PathBuf,
    directory: Identity,
    original: Identity,
    base: Vec<u8>,
}

impl Request {
    fn capture(scratch: &Path) -> Self {
        let root = scratch.join("notebook");
        let notebook = Notebook::open(&root).unwrap();
        let (original, base) = snapshot(&notebook, NOTE, NOTE_LIMIT).unwrap();
        Self {
            root,
            directory: identity(&notebook.directory.metadata().unwrap()),
            original: identity(&original),
            base,
        }
    }

    fn save(
        &self,
        id: u128,
        addition: &[u8],
        partial: bool,
        checkpoint: impl FnMut(SaveStep) -> io::Result<()>,
    ) -> Result<Save, Error> {
        if id == 0 || addition.is_empty() || addition.len() > NOTE_LIMIT - self.base.len() {
            return Err(INVALID);
        }
        let end = self.base.len();
        let result = [self.base.as_slice(), addition].concat();
        splice_with_validation(
            &self.root,
            OsStr::new(NOTE),
            end..end,
            &self.base,
            addition,
            checkpoint,
            |notebook, step| {
                let (original, staged) = match step {
                    ValidationStep::BeforeWrite(original, staged) => (original, Some(staged)),
                    ValidationStep::BeforeRename(original) => (original, None),
                    _ => unreachable!("only pinned saves inspect publications"),
                };
                if self.directory != identity(&notebook.directory.metadata()?)
                    || self.original != identity(original)
                {
                    return Err(Error::Stale);
                }
                check_collection(notebook)?;
                if let Some(staged) = staged {
                    persist(
                        self.root.parent().unwrap(),
                        &Intent {
                            id,
                            root: self.root.as_os_str().as_bytes(),
                            directory: self.directory,
                            original: self.original,
                            staged: identity(&staged.metadata()?),
                            base: &self.base,
                            result: &result,
                        },
                        partial,
                    )?;
                }
                Ok(())
            },
        )
    }
}

fn snapshot(
    notebook: &Notebook,
    name: &str,
    mut limit: usize,
) -> Result<(Metadata, Vec<u8>), Error> {
    let path = notebook.root.join(name);
    let before = regular_metadata(&path)?;
    let (after, bytes) = notebook.snapshot_with_budget(&path, Some(&mut limit))?;
    if !same_generation(&before, &after) {
        return Err(Error::Stale);
    }
    Ok((after, bytes))
}

#[derive(Debug, PartialEq, Eq)]
enum Recovery {
    Applied,
    Pending,
    Conflict,
    Unavailable,
}

fn reopen(scratch: &Path, id: u128) -> Recovery {
    let record = read_record(&record_path(scratch, id));
    let Some(intent) = record
        .as_deref()
        .and_then(Intent::decode)
        .filter(|intent| intent.id == id)
    else {
        return Recovery::Unavailable;
    };
    let observe = || {
        let root = scratch.join("notebook");
        if root.as_os_str().as_bytes() != intent.root {
            return Ok(Recovery::Conflict);
        }
        let notebook = Notebook::open(&root)?;
        let _lock = DirectoryLock::acquire(&notebook.directory)?;
        if identity(&notebook.directory.metadata()?) != intent.directory {
            return Ok(Recovery::Conflict);
        }
        check_collection(&notebook)?;
        let (note, bytes) = snapshot(&notebook, NOTE, NOTE_LIMIT)?;
        check_collection(&notebook)?;
        notebook.check_root()?;
        if !same_generation(&note, &regular_metadata(&root.join(NOTE))?) {
            return Err(Error::Stale);
        }
        Ok(match (identity(&note), bytes.as_slice()) {
            (file, bytes) if file == intent.staged && bytes == intent.result => Recovery::Applied,
            (file, bytes) if file == intent.original && bytes == intent.base => Recovery::Pending,
            _ => Recovery::Conflict,
        })
    };
    match observe() {
        Ok(state) => state,
        Err(Error::Invalid(_) | Error::Stale) => Recovery::Conflict,
        Err(Error::Io(error)) if error.kind() == io::ErrorKind::NotFound => Recovery::Conflict,
        Err(_) => Recovery::Unavailable,
    }
}

fn harbor() -> ManuallyDrop<Fixture> {
    let fixture = ManuallyDrop::new(Fixture::new());
    eprintln!("Retained proof evidence at {}", fixture.scratch().display());
    fs::write(fixture.root.join(NOTE), BASE).unwrap();
    fs::write(fixture.root.join(COLLECTION), COLLECTION_BYTES).unwrap();
    fixture
}

pub(super) fn pause_at_barrier(scratch: &Path, barrier: SaveStep) {
    Request::capture(scratch)
        .save(ID, ADDITION, false, |step| {
            pause_if_ready(scratch, step, barrier)
        })
        .unwrap();
}

fn assert_read_only(scratch: &Path, expected: Recovery) {
    let before = inventory(scratch);
    for _ in 0..2 {
        assert_eq!(reopen(scratch, ID), expected);
        assert_eq!(inventory(scratch), before);
    }
}

#[test]
#[ignore = "opt-in partial F2 proof with retained scratch evidence"]
fn interrupted_rename() {
    for after in [false, true] {
        let fixture = harbor();
        let request = Request::capture(fixture.scratch());
        kill_worker(fixture.scratch(), after, true, || {
            assert!(matches!(
                request.save(ID + 1, ADDITION, false, |_| Ok(())),
                Err(Error::Busy)
            ));
            assert!(!record_path(fixture.scratch(), ID + 1).exists());
        });
        assert_read_only(
            fixture.scratch(),
            if after {
                Recovery::Applied
            } else {
                Recovery::Pending
            },
        );
        assert_eq!(
            fs::read_dir(&fixture.root).unwrap().count(),
            if after { 2 } else { 3 }
        );
    }
}

#[test]
#[ignore = "opt-in partial F2 proof with retained scratch evidence"]
fn lost_acknowledgement_and_operation_id_reuse() {
    let unacknowledged = harbor();
    let scratch = unacknowledged.scratch();
    // Simulate a caller that never receives the successful return value.
    let _ = Request::capture(scratch).save(ID, ADDITION, false, |_| Ok(()));
    assert_read_only(scratch, Recovery::Applied);

    let fixture = harbor();
    let scratch = fixture.scratch();
    let request = Request::capture(scratch);
    let result = request.save(ID, ADDITION, false, |step| {
        if step == SaveStep::ParentSync {
            return Err(io::Error::other("simulated directory sync failure"));
        }
        Ok(())
    });
    assert!(matches!(
        result,
        Err(Error::CommittedDurabilityUnconfirmed(_))
    ));
    assert_read_only(scratch, Recovery::Applied);

    // Use the current canonical snapshot so create_new, rather than a stale base, rejects reuse.
    let next = Request::capture(scratch);
    let before = fs::read(record_path(scratch, ID)).unwrap();
    assert!(matches!(
        next.save(ID, OTHER, false, |_| Ok(())),
        Err(Error::Io(error)) if error.kind() == io::ErrorKind::AlreadyExists
    ));
    assert_eq!(fs::read(record_path(scratch, ID)).unwrap(), before);
    assert_read_only(scratch, Recovery::Applied);

    // Matching bytes on a different inode are insufficient evidence of application.
    let note = fixture.root.join(NOTE);
    let copy = scratch.join("copy");
    fs::copy(&note, &copy).unwrap();
    fs::rename(copy, note).unwrap();
    assert_read_only(scratch, Recovery::Conflict);
}

#[test]
#[ignore = "opt-in partial F2 proof with retained scratch evidence"]
fn stale_and_conflicting_destination() {
    for fault in ["edit", "move", "inode", "collection", "note-id", "root"] {
        let fixture = harbor();
        let scratch = fixture.scratch();
        let request = Request::capture(scratch);
        let note = fixture.root.join(NOTE);
        let result = request.save(ID, ADDITION, false, |step| {
            if step == SaveStep::TempSync {
                match fault {
                    "edit" => fs::write(&note, [BASE, b"outside edit\n"].concat())?,
                    "move" => fs::rename(&note, fixture.root.join("Moved.md"))?,
                    "inode" => {
                        let incoming = scratch.join("incoming");
                        fs::write(&incoming, BASE)?;
                        fs::rename(incoming, &note)?;
                    }
                    "collection" => fs::write(fixture.root.join(COLLECTION), b"fen\n")?,
                    "note-id" => {
                        fs::write(&note, str::from_utf8(BASE).unwrap().replace("n42", "n43"))?;
                    }
                    "root" => {
                        fs::rename(&fixture.root, scratch.join("moved-root"))?;
                        fs::create_dir(&fixture.root)?;
                        fs::write(fixture.root.join(COLLECTION), COLLECTION_BYTES)?;
                        fs::write(&note, BASE)?;
                    }
                    _ => unreachable!(),
                }
            }
            Ok(())
        });
        assert!(matches!(result, Err(Error::Stale)), "{fault}: {result:?}");
        assert_read_only(scratch, Recovery::Conflict);
    }

    let fixture = harbor();
    let request = Request::capture(fixture.scratch());
    fs::write(fixture.root.join(NOTE), b"---\nid: n43\n---\n").unwrap();
    assert!(matches!(
        request.save(ID, ADDITION, false, |_| Ok(())),
        Err(Error::Stale)
    ));
    assert_read_only(fixture.scratch(), Recovery::Unavailable);
}

#[test]
#[ignore = "opt-in partial F2 proof with retained scratch evidence"]
fn storage_full_and_malformed_record() {
    for partial in [false, true] {
        let fixture = harbor();
        let scratch = fixture.scratch();
        let request = Request::capture(scratch);
        let result = request.save(ID, ADDITION, partial, |step| {
            if step == SaveStep::Write {
                return Err(io::ErrorKind::StorageFull.into());
            }
            Ok(())
        });
        assert!(
            matches!(result, Err(Error::Io(error)) if error.kind() == io::ErrorKind::StorageFull)
        );
        assert_eq!(fs::read(fixture.root.join(NOTE)).unwrap(), BASE);
        assert_eq!(fs::read_dir(&fixture.root).unwrap().count(), 2);
        assert_read_only(
            scratch,
            if partial {
                Recovery::Unavailable
            } else {
                Recovery::Pending
            },
        );
        let path = record_path(scratch, ID);
        let bytes = fs::read(&path).unwrap();
        assert!(matches!(
            request.save(ID, OTHER, false, |_| Ok(())),
            Err(Error::Io(error)) if error.kind() == io::ErrorKind::AlreadyExists
        ));
        assert_eq!(fs::read(&path).unwrap(), bytes);
        if partial {
            continue;
        }
        // Exercise the decoder without mutating the original operation evidence.
        for len in 0..bytes.len() {
            assert!(
                Intent::decode(&bytes[..len]).is_none(),
                "prefix length {len}"
            );
        }
        let mut trailing = bytes.clone();
        trailing.push(0);
        assert!(Intent::decode(&trailing).is_none());
        let mut wrong_version = bytes.clone();
        wrong_version[4] += 1;
        assert!(Intent::decode(&wrong_version).is_none());
        let mut wrong_length = bytes.clone();
        wrong_length[MAGIC.len() + 64..MAGIC.len() + 66].copy_from_slice(&u16::MAX.to_le_bytes());
        assert!(Intent::decode(&wrong_length).is_none());
        let mut wrong_intent = bytes.clone();
        let last = wrong_intent.len() - 1;
        wrong_intent[last] = b'!';
        assert!(Intent::decode(&wrong_intent).is_none());
        let wrong_id = record_path(scratch, ID + 1);
        fs::copy(path, wrong_id).unwrap();
        let before = inventory(scratch);
        assert_eq!(reopen(scratch, ID + 1), Recovery::Unavailable);
        assert_eq!(inventory(scratch), before);
    }
}
