use super::*;
use crate::fixture::{Fixture, inventory};
use crate::tests::{kill_worker_with, pause_worker};

mod reader;
mod scoping;

use reader::assert_slot_read;

const NOTE: &str = "Field/Tide log.md";
const ORIGINAL: &str = "# Tide log\r\n\tLow tide  \r\n";
const EDIT: &str = "# Tide log\r\n\tRising tide  \r\n";
const NEXT: &str = "# Tide log\r\n\tHigh tide  \r\n";

fn start() -> Fixture {
    let fixture = Fixture::new();
    fs::create_dir(fixture.root.join("Field")).unwrap();
    fs::write(fixture.root.join(NOTE), ORIGINAL).unwrap();
    fs::set_permissions(fixture.root.join(NOTE), Permissions::from_mode(0o640)).unwrap();
    fixture
}

fn draft(scratch: &Path, source: &str) -> (DraftStore, EditableSource, String) {
    let root = scratch.join("notebook");
    let note = EditableSource::capture(&root, &File::open(&root).unwrap(), NOTE).unwrap();
    let store = DraftStore::new(scratch.join("private"));
    let current = store.inspect(&note).unwrap();
    let token = store.checkpoint(&note, &current.token, source).unwrap();
    (store, note, token)
}

fn slot(fixture: &Fixture, id: usize) -> PathBuf {
    fixture
        .scratch()
        .join(format!("private/publication-{id}.slot"))
}

fn assert_version(path: &Path, held: &File, bytes: &[u8]) {
    assert!(same_identity(
        &held.metadata().unwrap(),
        &fs::metadata(path).unwrap()
    ));
    assert_eq!(fs::read(path).unwrap(), bytes);
}

fn assert_cold(fixture: &Fixture, expected: &[(usize, PublicationEvidence)]) {
    assert_report(fixture, expected, &[]);
}

fn assert_report(fixture: &Fixture, scoped: &[(usize, PublicationEvidence)], unscoped: &[usize]) {
    let before = inventory(fixture.scratch());
    let expected = PublicationInspection {
        scoped: scoped.to_vec(),
        unscoped: unscoped.to_vec(),
    };
    for _ in 0..2 {
        let store = DraftStore::new(fixture.scratch().join("private"));
        let directory = File::open(&fixture.root).unwrap();
        assert_eq!(
            store
                .inspect_publications(&fixture.root, &directory, NOTE)
                .unwrap(),
            expected
        );
        assert_eq!(inventory(fixture.scratch()), before);
    }
}

// Model the two post-exchange identities in a disposable fixture. Hard-linking
// the displaced regular file preserves its inode. No worker is killed inside
// this seam and its steps provide no production atomicity or durability claim.
fn synthetic_exchange(from_dir: &File, from: &CStr, to_dir: &File, to: &CStr) -> io::Result<()> {
    let from = sketch::opened_path(from_dir)?.join(OsStr::from_bytes(from.to_bytes()));
    let to = sketch::opened_path(to_dir)?.join(OsStr::from_bytes(to.to_bytes()));
    if !fs::symlink_metadata(&from)?.is_file() || !fs::symlink_metadata(&to)?.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let displaced = from.with_extension("fixture-displaced");
    fs::hard_link(&to, &displaced)?;
    fs::rename(&from, &to)?;
    fs::rename(&displaced, &from)
}

fn publish_fixture(
    store: &DraftStore,
    note: &EditableSource,
    token: &str,
    source: &str,
) -> Result<Save, Error> {
    store.publish_with(
        note,
        token,
        source,
        |_| Ok(()),
        synthetic_exchange,
        File::sync_all,
    )
}

pub(crate) fn child(scratch: &Path, barrier: &str) {
    let (store, note, token) = draft(scratch, EDIT);
    let target = scratch.join("notebook").join(NOTE);
    store
        .publish_with(
            &note,
            &token,
            EDIT,
            |phase| {
                if phase == Phase::BeforeExchange && barrier == "external" {
                    fs::rename(scratch.join("external"), &target)?;
                }
                if matches!(
                    (barrier, phase),
                    ("prepared", Phase::BeforeExchange)
                        | ("external" | "exchanged", Phase::BeforeDirectorySync)
                        | ("synced", Phase::BeforeAcknowledgement)
                ) {
                    return pause_worker(scratch);
                }
                Ok(())
            },
            synthetic_exchange,
            File::sync_all,
        )
        .unwrap();
}

fn kill_at(fixture: &Fixture, barrier: &str, paused: impl FnOnce()) {
    kill_worker_with(
        fixture.scratch(),
        |command| {
            command.env("RK_TEST_PUBLICATION_PHASE", barrier);
        },
        paused,
    );
}

#[test]
#[ignore = "requires a local filesystem with birth time and directory sync"]
fn publication_survives_worker_kill_at_each_boundary() {
    use PublicationEvidence::*;
    for (barrier, layout) in [
        ("prepared", Prepared),
        ("exchanged", Exchanged),
        ("synced", Exchanged),
    ] {
        let fixture = start();
        let note = fixture.root.join(NOTE);
        let original = File::open(&note).unwrap();
        let staged_at_barrier = if layout == Prepared {
            slot(&fixture, 0)
        } else {
            note.clone()
        };
        let mut staged = None;
        kill_at(&fixture, barrier, || {
            staged = Some(File::open(&staged_at_barrier).unwrap());
            let store = DraftStore::new(fixture.scratch().join("private"));
            let root = File::open(&fixture.root).unwrap();
            assert!(matches!(
                store.inspect_publications(&fixture.root, &root, NOTE),
                Err(Error::Busy)
            ));
        });
        let displaced = if layout == Prepared {
            note.clone()
        } else {
            slot(&fixture, 0)
        };
        assert_version(&displaced, &original, ORIGINAL.as_bytes());
        assert_version(&staged_at_barrier, &staged.unwrap(), EDIT.as_bytes());
        assert_eq!(
            fs::metadata(&staged_at_barrier).unwrap().mode() & 0o777,
            0o640
        );
        assert_cold(&fixture, &[(0, layout)]);
        let retained = if layout == Prepared { EDIT } else { ORIGINAL };
        assert_slot_read(&fixture, NOTE, 0, Some(retained));
        let directory = File::open(&fixture.root).unwrap();
        let note = EditableSource::capture(&fixture.root, &directory, NOTE).unwrap();
        let store = DraftStore::new(fixture.scratch().join("private"));
        let recovered = store.inspect(&note).unwrap();
        assert_eq!(recovered.token, "d1");
        let draft = recovered.draft.unwrap();
        assert_eq!(draft.original.as_bytes(), ORIGINAL.as_bytes());
        assert_eq!(draft.source.as_bytes(), EDIT.as_bytes());
        assert_eq!(draft.matches_base, layout == Prepared);
    }
}

#[test]
#[ignore = "requires a local filesystem with birth time and directory sync"]
fn publication_retains_binary_and_same_byte_gap_replacements_after_kill() {
    for bytes in [ORIGINAL.as_bytes(), b"external\0\xff\r\n"] {
        let fixture = start();
        let external = fixture.scratch().join("external");
        fs::write(&external, bytes).unwrap();
        let displaced = File::open(&external).unwrap();
        kill_at(&fixture, "external", || {
            assert_version(&slot(&fixture, 0), &displaced, bytes);
        });
        assert_version(&slot(&fixture, 0), &displaced, bytes);
        assert_eq!(fs::read(fixture.root.join(NOTE)).unwrap(), EDIT.as_bytes());
        assert_cold(&fixture, &[(0, PublicationEvidence::Ambiguous)]);
        assert_slot_read(&fixture, NOTE, 0, None);
    }
}

#[test]
#[ignore = "requires a local filesystem with birth time and directory sync"]
fn successive_publications_retain_prior_inodes_and_late_writes() {
    use PublicationEvidence::*;
    let fixture = start();
    let path = fixture.root.join(NOTE);
    let mut earlier_writer = OpenOptions::new().append(true).open(&path).unwrap();
    let (store, note, token) = draft(fixture.scratch(), EDIT);
    assert_eq!(
        publish_fixture(&store, &note, &token, EDIT).unwrap(),
        Save::Committed
    );
    let middle = File::open(&path).unwrap();
    // A later checkpoint starts from the new base and leaves the earlier receipt intact.
    store.discard(&note, &token).unwrap();
    let receipt_path = fixture.scratch().join("private/publication-0.receipt");
    let first_receipt = fs::read(&receipt_path).unwrap();
    let receipt_file = File::open(&receipt_path).unwrap();
    let (store, note, token) = draft(fixture.scratch(), NEXT);
    assert_eq!(
        publish_fixture(&store, &note, &token, NEXT).unwrap(),
        Save::Committed
    );
    assert_version(&receipt_path, &receipt_file, &first_receipt);
    assert_version(&slot(&fixture, 0), &earlier_writer, ORIGINAL.as_bytes());
    assert_version(&slot(&fixture, 1), &middle, EDIT.as_bytes());
    assert_eq!(fs::read(&path).unwrap(), NEXT.as_bytes());
    assert_cold(&fixture, &[(0, Superseded), (1, Exchanged)]);

    store.discard(&note, &token).unwrap();
    // Reusing the original text still creates a distinct canonical inode.
    let (store, note, token) = draft(fixture.scratch(), ORIGINAL);
    assert_eq!(
        publish_fixture(&store, &note, &token, ORIGINAL).unwrap(),
        Save::Committed
    );
    let intact = [(0, Superseded), (1, Superseded), (2, Exchanged)];
    let ambiguous = [(0, Ambiguous), (1, Ambiguous), (2, Ambiguous)];
    assert_cold(&fixture, &intact);
    assert_slot_read(&fixture, NOTE, 0, Some(ORIGINAL));
    assert_slot_read(&fixture, NOTE, 1, Some(EDIT));

    let parked = fixture.scratch().join("parked.md");
    fs::rename(&path, &parked).unwrap();
    assert_cold(&fixture, &ambiguous);
    fs::copy(&parked, &path).unwrap();
    assert_cold(&fixture, &ambiguous);
    fs::rename(&parked, &path).unwrap();

    let intermediate = slot(&fixture, 1);
    let broken_chain = [(0, Ambiguous), (1, Ambiguous), (2, Exchanged)];
    fs::rename(&intermediate, &parked).unwrap();
    assert_cold(&fixture, &broken_chain);
    fs::copy(&parked, &intermediate).unwrap();
    assert_cold(&fixture, &broken_chain);
    fs::rename(&parked, &intermediate).unwrap();
    assert_cold(&fixture, &intact);

    let append = "Late reading\r\n";
    earlier_writer.write_all(append.as_bytes()).unwrap();
    earlier_writer.sync_all().unwrap();
    assert_version(
        &slot(&fixture, 0),
        &earlier_writer,
        format!("{ORIGINAL}{append}").as_bytes(),
    );
    assert_version(&slot(&fixture, 1), &middle, EDIT.as_bytes());
    assert_cold(&fixture, &[(0, Ambiguous), (1, Superseded), (2, Exchanged)]);
    assert_slot_read(&fixture, NOTE, 0, None);
    assert_slot_read(&fixture, NOTE, 1, Some(EDIT));
    assert_slot_read(&fixture, NOTE, 2, Some(NEXT));
}

fn create_receipt(path: &Path, mode: u32) -> File {
    use std::os::unix::fs::OpenOptionsExt;
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .open(path)
        .unwrap();
    file.set_permissions(Permissions::from_mode(mode)).unwrap();
    file
}

#[test]
#[ignore = "requires a local filesystem with birth time and directory sync"]
fn publication_refuses_byte_budget_with_operation_names_available() {
    let fixture = start();
    let (store, note, token) = draft(fixture.scratch(), EDIT);
    File::create(slot(&fixture, 0))
        .unwrap()
        .set_len(MAX_TOTAL as u64)
        .unwrap();
    let before = inventory(fixture.scratch());
    assert!(matches!(
        publish_fixture(&store, &note, &token, EDIT),
        Err(Error::Invalid("publication evidence capacity exhausted"))
    ));
    assert_eq!(inventory(fixture.scratch()), before);
}

#[test]
#[ignore = "requires a local filesystem with birth time and directory sync"]
fn publication_refuses_an_unsafe_receipt_mode() {
    let fixture = start();
    let (store, note, token) = draft(fixture.scratch(), EDIT);
    create_receipt(
        &fixture.scratch().join("private/publication-0.receipt"),
        0o644,
    );
    let before = inventory(fixture.scratch());
    assert!(matches!(
        publish_fixture(&store, &note, &token, EDIT),
        Err(Error::Io(error)) if error.kind() == io::ErrorKind::InvalidData
    ));
    assert_report(&fixture, &[], &[0]);
    assert_eq!(inventory(fixture.scratch()), before);
}

#[test]
#[ignore = "requires a local filesystem with birth time and directory sync"]
fn publication_refuses_unsupported_exchange_and_exdev_without_fallback() {
    use io::ErrorKind::{CrossesDevices, Unsupported};
    for (injected, expected) in [
        (io::Error::from(Unsupported), Unsupported),
        (io::Error::from_raw_os_error(18), CrossesDevices), // EXDEV on macOS and Linux.
    ] {
        let fixture = start();
        let path = fixture.root.join(NOTE);
        let original = File::open(&path).unwrap();
        let (store, note, token) = draft(fixture.scratch(), EDIT);
        let result = store.publish_with(
            &note,
            &token,
            EDIT,
            |_| Ok(()),
            |_, _, _, _| Err(injected),
            File::sync_all,
        );
        assert!(matches!(result, Err(Error::Io(error)) if error.kind() == expected));
        assert_version(&path, &original, ORIGINAL.as_bytes());
        assert_eq!(fs::read(slot(&fixture, 0)).unwrap(), EDIT.as_bytes());
        assert_cold(&fixture, &[(0, PublicationEvidence::Prepared)]);
    }
}

#[test]
#[ignore = "requires a local filesystem with birth time and directory sync"]
fn publication_checks_both_exchange_sides_after_sync_failure() {
    for (failed_sync, conflict) in [
        (1, None),
        (1, Some(Phase::BeforeExchange)),
        (1, Some(Phase::BeforeDirectorySync)),
        (2, None),
    ] {
        let fixture = start();
        let path = fixture.root.join(NOTE);
        let external = fixture.scratch().join("external");
        let parked = fixture.scratch().join("parked.md");
        let replacement = if conflict == Some(Phase::BeforeExchange) {
            ORIGINAL
        } else {
            EDIT
        };
        fs::write(&external, replacement).unwrap();
        let replacement_file = File::open(&external).unwrap();
        let (store, note, token) = draft(fixture.scratch(), EDIT);
        let mut synced = Vec::new();
        let result = store.publish_with(
            &note,
            &token,
            EDIT,
            |phase| {
                if conflict == Some(phase) {
                    fs::rename(&path, &parked)?;
                    fs::rename(&external, &path)?;
                }
                Ok(())
            },
            synthetic_exchange,
            |directory| {
                synced.push(directory.metadata().unwrap().ino());
                if synced.len() == failed_sync {
                    return Err(io::Error::other("injected directory sync failure"));
                }
                directory.sync_all()
            },
        );
        assert_eq!(
            synced,
            [
                fs::metadata(fixture.root.join("Field")).unwrap().ino(),
                fs::metadata(fixture.scratch().join("private"))
                    .unwrap()
                    .ino(),
            ]
        );
        match conflict {
            None => {
                assert!(matches!(
                    result,
                    Err(Error::CommittedDurabilityUnconfirmed(_))
                ));
                assert_cold(&fixture, &[(0, PublicationEvidence::Exchanged)]);
            }
            Some(phase) => {
                assert!(matches!(result, Err(Error::Unknown(error))
                    if error.to_string() == "publication conflict; inspect retained versions"));
                let location = if phase == Phase::BeforeExchange {
                    slot(&fixture, 0)
                } else {
                    path
                };
                assert_version(&location, &replacement_file, replacement.as_bytes());
                assert_cold(&fixture, &[(0, PublicationEvidence::Ambiguous)]);
            }
        }
    }
}

#[test]
#[ignore = "requires a local filesystem with birth time and directory sync"]
fn publication_refuses_invalid_draft_stale_target_and_full_evidence() {
    let fixture = start();
    let path = fixture.root.join(NOTE);
    let (store, note, token) = draft(fixture.scratch(), EDIT);
    assert!(matches!(
        publish_fixture(&store, &note, &token, NEXT),
        Err(Error::Stale)
    ));
    let replacement = fixture.scratch().join("same-bytes");
    fs::write(&replacement, ORIGINAL).unwrap();
    let same_bytes = File::open(&replacement).unwrap();
    fs::rename(&replacement, &path).unwrap();
    assert!(matches!(
        publish_fixture(&store, &note, &token, EDIT),
        Err(Error::Stale)
    ));
    assert_version(&path, &same_bytes, ORIGINAL.as_bytes());

    store.discard(&note, &token).unwrap();
    let (store, note, token) = draft(fixture.scratch(), EDIT);
    fs::remove_file(&path).unwrap();
    std::os::unix::fs::symlink("missing.md", &path).unwrap();
    assert!(matches!(
        publish_fixture(&store, &note, &token, EDIT),
        Err(Error::Stale)
    ));
    assert!(fs::symlink_metadata(&path).unwrap().is_symlink());
    assert!(!slot(&fixture, 0).exists());

    let fixture = start();
    let (store, note, token) = draft(fixture.scratch(), EDIT);
    let private = fixture.scratch().join("private");
    for id in 0..MAX_COUNT {
        create_receipt(&private.join(format!("publication-{id}.receipt")), 0o600)
            .write_all(b"partial")
            .unwrap();
    }
    let before = inventory(fixture.scratch());
    assert!(matches!(
        publish_fixture(&store, &note, &token, EDIT),
        Err(Error::Invalid("publication evidence capacity exhausted"))
    ));
    assert_eq!(inventory(fixture.scratch()), before);
    assert_report(&fixture, &[], &(0..MAX_COUNT).collect::<Vec<_>>());
}

#[test]
#[ignore = "requires a local filesystem with birth time and directory sync"]
fn cold_inspection_rejects_wrong_operation_id_with_matching_slot() {
    use PublicationEvidence::*;
    let fixture = start();
    let (store, note, token) = draft(fixture.scratch(), EDIT);
    assert_eq!(
        publish_fixture(&store, &note, &token, EDIT).unwrap(),
        Save::Committed
    );
    let private = fixture.scratch().join("private");
    assert_cold(&fixture, &[(0, Exchanged)]);
    fs::rename(
        private.join("publication-0.receipt"),
        private.join("publication-1.receipt"),
    )
    .unwrap();
    fs::rename(slot(&fixture, 0), slot(&fixture, 1)).unwrap();
    assert_report(&fixture, &[], &[1]);
}

#[test]
#[ignore = "requires a local filesystem with birth time and directory sync"]
fn cold_inspection_rejects_same_bytes_on_a_new_inode_during_scan() {
    use PublicationEvidence::*;
    let fixture = start();
    let path = fixture.root.join(NOTE);
    let original = File::open(&path).unwrap();
    let (store, note, token) = draft(fixture.scratch(), EDIT);
    assert_eq!(
        publish_fixture(&store, &note, &token, EDIT).unwrap(),
        Save::Committed
    );
    assert_cold(&fixture, &[(0, Exchanged)]);

    let private = fixture.scratch().join("private");
    let retained = inventory(&private);
    let replacement = fixture.scratch().join("replacement");
    fs::copy(&path, &replacement).unwrap();
    let replacement_file = File::open(&replacement).unwrap();
    let published = File::open(&path).unwrap();
    assert!(!same_identity(
        &published.metadata().unwrap(),
        &replacement_file.metadata().unwrap()
    ));

    let root = File::open(&fixture.root).unwrap();
    let result = store
        .inspect_publications_with(&fixture.root, &root, NOTE, || {
            fs::rename(&replacement, &path).unwrap();
        })
        .unwrap();
    assert_eq!(result.scoped, [(0, Ambiguous)]);
    assert!(result.unscoped.is_empty());
    assert_eq!(inventory(&private), retained);
    assert_version(&slot(&fixture, 0), &original, ORIGINAL.as_bytes());
    assert_version(&path, &replacement_file, EDIT.as_bytes());
}

fn receipt_path(fixture: &Fixture, id: usize) -> PathBuf {
    fixture
        .scratch()
        .join(format!("private/publication-{id}.receipt"))
}

#[test]
fn production_publication_refuses_before_creating_the_store() {
    let fixture = start();
    let root = File::open(&fixture.root).unwrap();
    let note = EditableSource::capture(&fixture.root, &root, NOTE).unwrap();
    let store = DraftStore::new(fixture.scratch().join("absent-private"));
    let before = inventory(fixture.scratch());
    assert!(matches!(
        store.publish_checkpoint(&note, "unused", EDIT),
        Err(Error::Io(error)) if error.kind() == io::ErrorKind::Unsupported
    ));
    assert_eq!(inventory(fixture.scratch()), before);
}

#[test]
#[ignore = "requires a local filesystem with birth time and directory sync"]
fn publication_is_disabled_and_fixture_leaves_a_substituted_directory_in_place() {
    let fixture = start();
    let path = fixture.root.join(NOTE);
    let original = File::open(&path).unwrap();
    let (store, note, token) = draft(fixture.scratch(), EDIT);
    let before = inventory(fixture.scratch());
    assert!(matches!(
        store.publish_checkpoint(&note, &token, EDIT),
        Err(Error::Io(error)) if error.kind() == io::ErrorKind::Unsupported
    ));
    assert_eq!(inventory(fixture.scratch()), before);

    let parked = fixture.scratch().join("original");
    let mut directory_identity = None;
    let mut child = None;
    let result = store.publish_with(
        &note,
        &token,
        EDIT,
        |phase| {
            if phase == Phase::BeforeExchange {
                fs::rename(&path, &parked)?;
                fs::create_dir(&path)?;
                fs::write(path.join("child"), b"keep")?;
                directory_identity = Some(File::open(&path)?.metadata()?);
                child = Some(File::open(path.join("child"))?);
            }
            Ok(())
        },
        synthetic_exchange,
        File::sync_all,
    );
    assert!(matches!(result, Err(Error::Io(error)) if error.kind() == io::ErrorKind::InvalidInput));
    assert!(same_identity(
        &fs::metadata(&path).unwrap(),
        &directory_identity.unwrap()
    ));
    assert_version(&path.join("child"), &child.unwrap(), b"keep");
    assert_version(&parked, &original, ORIGINAL.as_bytes());
    assert_eq!(fs::read(slot(&fixture, 0)).unwrap(), EDIT.as_bytes());
    assert_cold(&fixture, &[(0, PublicationEvidence::Ambiguous)]);
}

#[derive(Clone, Copy)]
enum Damage {
    Delete,
    Truncate,
    Change,
    ReplaceIdentically,
}

fn damage(path: &Path, change: Damage) -> io::Result<()> {
    match change {
        Damage::Delete => fs::remove_file(path),
        Damage::Truncate => File::options().write(true).open(path)?.set_len(1),
        Damage::Change => {
            use std::os::unix::fs::FileExt;
            let end = fs::metadata(path)?.len() - 1;
            File::options()
                .write(true)
                .open(path)?
                .write_all_at(b"x", end)
        }
        Damage::ReplaceIdentically => {
            let replacement = path.with_extension("replacement");
            fs::copy(path, &replacement)?;
            fs::rename(replacement, path)
        }
    }
}

#[test]
#[ignore = "requires a local filesystem with birth time and directory sync"]
fn publication_revalidates_the_held_receipt_before_exchange_and_acknowledgement() {
    for barrier in [
        Phase::BeforeExchange,
        Phase::BeforeDirectorySync,
        Phase::BeforeAcknowledgement,
    ] {
        for change in [
            Damage::Delete,
            Damage::Truncate,
            Damage::Change,
            Damage::ReplaceIdentically,
        ] {
            let fixture = start();
            let path = fixture.root.join(NOTE);
            let original = File::open(&path).unwrap();
            let (store, note, token) = draft(fixture.scratch(), EDIT);
            let result = store.publish_with(
                &note,
                &token,
                EDIT,
                |phase| {
                    if phase == barrier {
                        damage(&receipt_path(&fixture, 0), change)?;
                    }
                    Ok(())
                },
                synthetic_exchange,
                |_| Err(io::Error::other("injected directory sync failure")),
            );
            if barrier == Phase::BeforeExchange {
                assert!(matches!(result, Err(Error::Stale | Error::Io(_))));
                assert_version(&path, &original, ORIGINAL.as_bytes());
                assert_eq!(fs::read(slot(&fixture, 0)).unwrap(), EDIT.as_bytes());
            } else {
                assert!(matches!(result, Err(Error::Unknown(_))));
                assert_version(&slot(&fixture, 0), &original, ORIGINAL.as_bytes());
                assert_eq!(fs::read(&path).unwrap(), EDIT.as_bytes());
            }
        }
    }
}

#[test]
#[ignore = "requires a local filesystem with birth time and directory sync"]
fn corrupt_payload_pauses_only_its_note_in_a_shared_store() {
    use PublicationEvidence::*;
    let fixture = start();
    let other = start();
    let (store, note, token) = draft(fixture.scratch(), EDIT);
    publish_fixture(&store, &note, &token, EDIT).unwrap();
    let other_root = File::open(&other.root).unwrap();
    let other_note = EditableSource::capture(&other.root, &other_root, NOTE).unwrap();
    let other_token = store.inspect(&other_note).unwrap().token;
    let other_token = store.checkpoint(&other_note, &other_token, NEXT).unwrap();
    publish_fixture(&store, &other_note, &other_token, NEXT).unwrap();
    assert_cold(&fixture, &[(0, Exchanged)]);

    let receipt = receipt_path(&fixture, 0);
    File::options()
        .write(true)
        .open(&receipt)
        .unwrap()
        .set_len((MAX_TOTAL + 1) as u64)
        .unwrap();
    assert_cold(&fixture, &[(0, Ambiguous)]);
    let root = File::open(&fixture.root).unwrap();
    let note = EditableSource::capture(&fixture.root, &root, NOTE).unwrap();
    assert!(matches!(store.inspect(&note), Err(Error::Unknown(_))));
    assert!(matches!(
        store.discard(&note, &token),
        Err(Error::Unknown(_))
    ));
    assert!(
        store
            .read_publication_slot(&fixture.root, &root, NOTE, 0)
            .is_err()
    );
    assert_eq!(
        store
            .inspect_publications(&other.root, &other_root, NOTE)
            .unwrap()
            .scoped,
        [(1, Exchanged)]
    );
    assert_eq!(
        store.inspect(&other_note).unwrap().draft.unwrap().source,
        NEXT
    );
    assert_eq!(
        store
            .read_publication_slot(&other.root, &other_root, NOTE, 1)
            .unwrap(),
        ORIGINAL.as_bytes()
    );

    damage(&receipt, Damage::Truncate).unwrap();
    assert_report(&fixture, &[], &[0]);
    let report = store
        .inspect_publications(&other.root, &other_root, NOTE)
        .unwrap();
    assert_eq!(report.scoped, [(1, Exchanged)]);
    assert_eq!(report.unscoped, [0]);
    assert_eq!(store.inspect(&other_note).unwrap().token, other_token);
}

#[test]
#[ignore = "requires a local filesystem with birth time and directory sync"]
fn changed_middle_evidence_invalidates_its_predecessor_only() {
    use PublicationEvidence::*;
    for change_receipt in [false, true] {
        for change in [
            Damage::Delete,
            Damage::Truncate,
            Damage::Change,
            Damage::ReplaceIdentically,
        ] {
            let fixture = start();
            for source in [EDIT, NEXT, ORIGINAL] {
                let (store, note, token) = draft(fixture.scratch(), source);
                publish_fixture(&store, &note, &token, source).unwrap();
                store.discard(&note, &token).unwrap();
            }
            let path = if change_receipt {
                receipt_path(&fixture, 1)
            } else {
                slot(&fixture, 1)
            };
            let store = DraftStore::new(fixture.scratch().join("private"));
            let root = File::open(&fixture.root).unwrap();
            let mut older_writer = OpenOptions::new().append(true).open(&path).unwrap();
            let report = store
                .inspect_publications_with(&fixture.root, &root, NOTE, || {
                    if matches!(change, Damage::Change) {
                        older_writer.write_all(b"late write").unwrap();
                    } else {
                        damage(&path, change).unwrap();
                    }
                })
                .unwrap();
            assert_eq!(
                report.scoped,
                [(0, Ambiguous), (1, Ambiguous), (2, Exchanged)]
            );
            assert_slot_read(&fixture, NOTE, 0, None);
            assert_slot_read(&fixture, NOTE, 1, None);
            assert_slot_read(&fixture, NOTE, 2, Some(NEXT));
        }
    }
}

#[test]
#[ignore = "requires a local filesystem with birth time and directory sync"]
fn recovery_keys_require_exact_ancestor_leaf_and_unicode_spelling() {
    let fixture = start();
    let (store, note, token) = draft(fixture.scratch(), EDIT);
    publish_fixture(&store, &note, &token, EDIT).unwrap();
    let root = File::open(&fixture.root).unwrap();
    for alias in ["field/Tide log.md", "Field/tide log.md"] {
        if fixture.root.join(alias).exists() {
            let note = EditableSource::capture(&fixture.root, &root, alias).unwrap();
            assert!(matches!(store.inspect(&note), Err(Error::Stale)));
            assert!(matches!(
                store.inspect_publications(&fixture.root, &root, alias),
                Err(Error::Stale)
            ));
            assert!(matches!(
                store.read_publication_slot(&fixture.root, &root, alias, 0),
                Err(Error::Stale)
            ));
            eprintln!("COVERED case alias rejection for {alias}");
            eprintln!("SKIP distinct entries for {alias}: fixture volume is case-insensitive");
        } else {
            let path = fixture.root.join(alias);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, ORIGINAL).unwrap();
            let note = EditableSource::capture(&fixture.root, &root, alias).unwrap();
            let empty = store.inspect(&note).unwrap();
            assert!(empty.draft.is_none());
            store.checkpoint(&note, &empty.token, NEXT).unwrap();
            assert_eq!(store.inspect(&note).unwrap().draft.unwrap().source, NEXT);
            assert!(
                store
                    .inspect_publications(&fixture.root, &root, alias)
                    .unwrap()
                    .scoped
                    .is_empty()
            );
            eprintln!("COVERED distinct case-sensitive entries for {alias}");
            eprintln!("SKIP case alias rejection for {alias}: fixture volume is case-sensitive");
        }
    }
    assert_cold(&fixture, &[(0, PublicationEvidence::Exchanged)]);

    let equivalents = ["Field/Caf\u{e9}.md", "Field/Cafe\u{301}.md"];
    fs::write(fixture.root.join(equivalents[0]), ORIGINAL).unwrap();
    if fixture.root.join(equivalents[1]).exists() {
        let spelling = fs::read_dir(fixture.root.join("Field"))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .find(|name| name.starts_with("Caf"))
            .unwrap();
        let exact = format!("Field/{spelling}");
        let alias = equivalents.into_iter().find(|path| *path != exact).unwrap();
        let exact = EditableSource::capture(&fixture.root, &root, &exact).unwrap();
        let empty = store.inspect(&exact).unwrap();
        store.checkpoint(&exact, &empty.token, NEXT).unwrap();
        let alias = EditableSource::capture(&fixture.root, &root, alias).unwrap();
        assert!(matches!(store.inspect(&alias), Err(Error::Stale)));
        eprintln!("COVERED Unicode equivalent spelling rejection");
    } else {
        eprintln!(
            "SKIP Unicode equivalent spelling rejection: fixture volume does not resolve equivalent spellings"
        );
    }
}

#[test]
#[ignore = "requires a local filesystem with birth time and directory sync"]
fn fixture_writer_requires_ordinary_permissions_and_preserves_owner_group_mode() {
    let fixture = start();
    let path = fixture.root.join(NOTE);
    let original = File::open(&path).unwrap();
    fs::set_permissions(&path, Permissions::from_mode(0o4640)).unwrap();
    let (store, note, token) = draft(fixture.scratch(), EDIT);
    let before = inventory(fixture.scratch());
    assert!(matches!(
        publish_fixture(&store, &note, &token, EDIT),
        Err(Error::Invalid(_))
    ));
    assert_eq!(inventory(fixture.scratch()), before);
    assert_version(&path, &original, ORIGINAL.as_bytes());

    fs::set_permissions(&path, Permissions::from_mode(0o640)).unwrap();
    let metadata = original.metadata().unwrap();
    store.discard(&note, &token).unwrap();
    let (store, note, token) = draft(fixture.scratch(), EDIT);
    publish_fixture(&store, &note, &token, EDIT).unwrap();
    let published = fs::metadata(&path).unwrap();
    assert_eq!(
        (published.uid(), published.gid(), published.mode()),
        (metadata.uid(), metadata.gid(), metadata.mode())
    );
}

#[test]
#[ignore = "requires local ACL support and chmod on macOS or setfacl on Linux"]
fn fixture_writer_refuses_explicit_and_inherited_acls() {
    use std::process::Command;

    for inherited in [false, true] {
        let fixture = start();
        let path = fixture.root.join(NOTE);
        let original = File::open(&path).unwrap();
        let (store, note, token) = draft(fixture.scratch(), EDIT);
        let private = fixture.scratch().join("private");
        let acl_target = if inherited { &private } else { &path };
        #[cfg(target_os = "macos")]
        let mut command = {
            let mut command = Command::new("chmod");
            let acl = if inherited {
                "everyone allow read,file_inherit,only_inherit"
            } else {
                "everyone deny write"
            };
            command.args(["+a", acl]);
            command
        };
        #[cfg(target_os = "linux")]
        let mut command = {
            let mut command = Command::new("setfacl");
            let acl = if inherited {
                "d:u:65534:r--"
            } else {
                "u:65534:r--"
            };
            command.args(["-m", acl]);
            command
        };
        let kind = if inherited { "inherited" } else { "explicit" };
        match command.arg(acl_target).output() {
            Ok(output) => assert!(
                output.status.success(),
                "UNRUN {kind} ACL rejection: fixture setup failed: {}",
                String::from_utf8_lossy(&output.stderr)
            ),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                eprintln!(
                    "SKIP {kind} ACL: {:?} is unavailable",
                    command.get_program()
                );
                continue;
            }
            Err(error) => panic!("ACL fixture setup failed: {error}"),
        }
        // Recapture the original generation after the ACL change. Seed the
        // checkpoint before adding an inheritable ACL to the evidence directory.
        let note = if inherited {
            note
        } else {
            store.discard(&note, &token).unwrap();
            let (_, note, _) = draft(fixture.scratch(), EDIT);
            note
        };
        let token = store.inspect(&note).unwrap().token;
        assert!(matches!(
            publish_fixture(&store, &note, &token, EDIT),
            Err(Error::Invalid(_))
        ));
        assert_version(&path, &original, ORIGINAL.as_bytes());
        assert_eq!(store.inspect(&note).unwrap().draft.unwrap().source, EDIT);
        eprintln!("COVERED {kind} ACL rejection");
    }
}

#[test]
#[ignore = "requires a local filesystem and permission to change fixture ownership or group"]
fn fixture_writer_refuses_a_stage_with_different_owner_or_group() {
    use std::{os::unix::fs::chown, process::Command};

    let fixture = start();
    let metadata = fs::metadata(fixture.root.join(NOTE)).unwrap();
    // Let a non-root test use any alternate group already granted to it.
    let groups = Command::new("id").arg("-G").output().unwrap();
    assert!(groups.status.success());
    let alternate_group = String::from_utf8(groups.stdout)
        .unwrap()
        .split_whitespace()
        .map(|value| value.parse::<u32>().unwrap())
        .find(|group| *group != metadata.gid());
    let cases = if metadata.uid() == 0 {
        vec![(Some(65534), None), (None, Some(65534))]
    } else {
        eprintln!("SKIP UID mismatch: changing fixture UID requires root");
        if let Some(group) = alternate_group {
            vec![(None, Some(group))]
        } else {
            eprintln!("SKIP GID mismatch: no alternate group is available");
            Vec::new()
        }
    };

    for (owner, group) in cases {
        let fixture = start();
        let path = fixture.root.join(NOTE);
        let original = File::open(&path).unwrap();
        let kind = if owner.is_some() { "UID" } else { "GID" };
        match chown(&path, owner, group) {
            Ok(()) => (),
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::PermissionDenied | io::ErrorKind::Unsupported
                ) =>
            {
                eprintln!("SKIP {kind} mismatch: chown failed: {error}");
                continue;
            }
            Err(error) => panic!("{kind} mismatch fixture setup failed: {error}"),
        }
        let changed = original.metadata().unwrap();
        if owner.is_some_and(|uid| changed.uid() != uid)
            || group.is_some_and(|gid| changed.gid() != gid)
        {
            eprintln!("SKIP {kind} mismatch: fixture volume did not apply chown");
            continue;
        }
        let (store, note, token) = draft(fixture.scratch(), EDIT);
        assert!(matches!(
            publish_fixture(&store, &note, &token, EDIT),
            Err(Error::Invalid("unsupported publication permissions"))
        ));
        assert_version(&path, &original, ORIGINAL.as_bytes());
        assert_eq!(store.inspect(&note).unwrap().draft.unwrap().source, EDIT);
        eprintln!("COVERED {kind} mismatch rejection");
    }
}
