use super::*;
use crate::fixture::{Fixture, inventory};
use crate::tests::{kill_worker_with, pause_worker};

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
    let before = inventory(fixture.scratch());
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
            exchange_entries,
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
#[ignore = "requires native exchange and directory sync on a local filesystem"]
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
#[ignore = "requires native exchange and directory sync on a local filesystem"]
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
    }
}

#[test]
#[ignore = "requires native exchange and directory sync on a local filesystem"]
fn successive_publications_retain_prior_inodes_and_late_writes() {
    use PublicationEvidence::*;
    let fixture = start();
    let path = fixture.root.join(NOTE);
    let mut earlier_writer = OpenOptions::new().append(true).open(&path).unwrap();
    let (store, note, token) = draft(fixture.scratch(), EDIT);
    assert_eq!(
        store.publish_checkpoint(&note, &token, EDIT).unwrap(),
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
        store.publish_checkpoint(&note, &token, NEXT).unwrap(),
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
        store.publish_checkpoint(&note, &token, ORIGINAL).unwrap(),
        Save::Committed
    );
    let intact = [(0, Superseded), (1, Superseded), (2, Exchanged)];
    let ambiguous = [(0, Ambiguous), (1, Ambiguous), (2, Ambiguous)];
    assert_cold(&fixture, &intact);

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
        store.publish_checkpoint(&note, &token, EDIT),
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
        store.publish_checkpoint(&note, &token, EDIT),
        Err(Error::Io(error)) if error.kind() == io::ErrorKind::InvalidData
    ));
    assert_cold(&fixture, &[(0, PublicationEvidence::Ambiguous)]);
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
#[ignore = "requires native exchange and directory sync on a local filesystem"]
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
            exchange_entries,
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
        store.publish_checkpoint(&note, &token, NEXT),
        Err(Error::Stale)
    ));
    let replacement = fixture.scratch().join("same-bytes");
    fs::write(&replacement, ORIGINAL).unwrap();
    let same_bytes = File::open(&replacement).unwrap();
    fs::rename(&replacement, &path).unwrap();
    assert!(matches!(
        store.publish_checkpoint(&note, &token, EDIT),
        Err(Error::Stale)
    ));
    assert_version(&path, &same_bytes, ORIGINAL.as_bytes());

    store.discard(&note, &token).unwrap();
    let (store, note, token) = draft(fixture.scratch(), EDIT);
    fs::remove_file(&path).unwrap();
    std::os::unix::fs::symlink("missing.md", &path).unwrap();
    assert!(matches!(
        store.publish_checkpoint(&note, &token, EDIT),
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
        store.publish_checkpoint(&note, &token, EDIT),
        Err(Error::Invalid("publication evidence capacity exhausted"))
    ));
    assert_eq!(inventory(fixture.scratch()), before);
    let expected = (0..MAX_COUNT)
        .map(|id| (id, PublicationEvidence::Ambiguous))
        .collect::<Vec<_>>();
    assert_cold(&fixture, &expected);
}

#[test]
#[ignore = "requires native exchange and directory sync on a local filesystem"]
fn cold_inspection_rejects_wrong_operation_id_with_matching_slot() {
    use PublicationEvidence::*;
    let fixture = start();
    let (store, note, token) = draft(fixture.scratch(), EDIT);
    assert_eq!(
        store.publish_checkpoint(&note, &token, EDIT).unwrap(),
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
    assert_cold(&fixture, &[(1, Ambiguous)]);
}

#[test]
#[ignore = "requires native exchange and directory sync on a local filesystem"]
fn cold_inspection_rejects_same_bytes_on_a_new_inode_during_scan() {
    use PublicationEvidence::*;
    let fixture = start();
    let path = fixture.root.join(NOTE);
    let original = File::open(&path).unwrap();
    let (store, note, token) = draft(fixture.scratch(), EDIT);
    assert_eq!(
        store.publish_checkpoint(&note, &token, EDIT).unwrap(),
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
    assert_eq!(result, [(0, Ambiguous)]);
    assert_eq!(inventory(&private), retained);
    assert_version(&slot(&fixture, 0), &original, ORIGINAL.as_bytes());
    assert_version(&path, &replacement_file, EDIT.as_bytes());
}
