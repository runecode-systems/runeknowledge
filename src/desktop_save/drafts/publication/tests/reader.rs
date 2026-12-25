use super::{
    EDIT, NEXT, NOTE, ORIGINAL, assert_version, draft, inventory, publish_fixture, slot, start,
};
use crate::fixture::Fixture;
use crate::{DraftStore, EditableSource, Error, PublicationEvidence, Save};
use std::fs::{self, File, OpenOptions};
use std::io::Write;

const OTHER: &str = "Field/Other.md";
const OTHER_SOURCE: &str = "# Other note\nPrivate reading\n";

pub(super) fn assert_slot_read(
    fixture: &Fixture,
    note: &str,
    operation: usize,
    expected: Option<&str>,
) {
    let before = inventory(fixture.scratch());
    let store = DraftStore::new(fixture.scratch().join("private"));
    let root = File::open(&fixture.root).unwrap();
    let result = store.read_publication_slot(&fixture.root, &root, note, operation);
    assert_eq!(inventory(fixture.scratch()), before);
    match expected {
        Some(bytes) => assert_eq!(
            result.unwrap(),
            bytes.as_bytes(),
            "{note} operation {operation}"
        ),
        None => assert!(
            matches!(result, Err(Error::Stale)),
            "{note} operation {operation}: {result:?}"
        ),
    }
}

#[test]
#[ignore = "requires a local filesystem with birth time and directory sync"]
fn reader_rejects_wrong_note_substitution_and_unrecognized_operations() {
    let fixture = start();
    let other = fixture.root.join(OTHER);
    // Even identical bytes from another note cannot stand in for the recorded inode.
    fs::write(&other, ORIGINAL).unwrap();
    let other_inode = File::open(&other).unwrap();
    let original = File::open(fixture.root.join(NOTE)).unwrap();
    let (store, note, token) = draft(fixture.scratch(), EDIT);
    assert_eq!(
        publish_fixture(&store, &note, &token, EDIT).unwrap(),
        Save::Committed
    );

    assert_slot_read(&fixture, NOTE, 0, Some(ORIGINAL));
    assert_slot_read(&fixture, OTHER, 0, None);
    assert_slot_read(&fixture, NOTE, 1, None);
    assert_slot_read(&fixture, NOTE, super::MAX_COUNT, None);

    let retained = slot(&fixture, 0);
    let parked = fixture.scratch().join("original");
    fs::rename(&retained, &parked).unwrap();
    fs::rename(&other, &retained).unwrap();
    assert_slot_read(&fixture, NOTE, 0, None);
    assert_version(&parked, &original, ORIGINAL.as_bytes());
    assert_version(&retained, &other_inode, ORIGINAL.as_bytes());
}

#[test]
#[ignore = "requires a local filesystem with birth time and directory sync"]
fn ambiguous_publication_pauses_only_its_note_across_reopen() {
    const OTHER_EDIT: &str = "# Other note\nSecond reading\n";
    let fixture = start();
    let path = fixture.root.join(NOTE);
    let other = fixture.root.join(OTHER);
    fs::write(&other, OTHER_SOURCE).unwrap();
    let other_inode = File::open(&other).unwrap();
    let mut original = OpenOptions::new().append(true).open(&path).unwrap();
    let (store, note, token) = draft(fixture.scratch(), EDIT);
    assert_eq!(
        publish_fixture(&store, &note, &token, EDIT).unwrap(),
        Save::Committed
    );
    store.discard(&note, &token).unwrap();
    let published = File::open(&path).unwrap();
    // Put a valid checkpoint on the published base before making its history ambiguous.
    let (store, note, token) = draft(fixture.scratch(), NEXT);
    drop(store.lock_checkpoint(&note, &token, NEXT).unwrap());
    let late = "Late reading\r\n";
    original.write_all(late.as_bytes()).unwrap();

    for _ in 0..2 {
        let store = DraftStore::new(fixture.scratch().join("private"));
        let root = File::open(&fixture.root).unwrap();
        let note = EditableSource::capture(&fixture.root, &root, NOTE).unwrap();
        let other_note = EditableSource::capture(&fixture.root, &root, OTHER).unwrap();
        let before = inventory(fixture.scratch());
        assert_eq!(
            store
                .inspect_publications(&fixture.root, &root, NOTE)
                .unwrap()
                .scoped,
            [(0, PublicationEvidence::Ambiguous)]
        );
        assert_slot_read(&fixture, NOTE, 0, None);
        assert!(matches!(store.inspect(&note), Err(Error::Unknown(_))));
        assert!(matches!(
            store.checkpoint(&note, &token, NEXT),
            Err(Error::Unknown(_))
        ));
        assert!(matches!(
            store.lock_checkpoint(&note, &token, NEXT),
            Err(Error::Unknown(_))
        ));
        assert!(matches!(
            store.discard(&note, &token),
            Err(Error::Unknown(_))
        ));
        assert_eq!(inventory(fixture.scratch()), before);

        let empty = store.inspect(&other_note).unwrap();
        assert!(empty.draft.is_none());
        let other_token = store
            .checkpoint(&other_note, &empty.token, OTHER_EDIT)
            .unwrap();
        let recovered = store.inspect(&other_note).unwrap();
        assert_eq!(recovered.token, other_token);
        let recovered = recovered.draft.unwrap();
        assert!(recovered.matches_base);
        assert_eq!(recovered.original, OTHER_SOURCE);
        assert_eq!(recovered.source, OTHER_EDIT);
        drop(
            store
                .lock_checkpoint(&other_note, &other_token, OTHER_EDIT)
                .unwrap(),
        );
        let discarded = store.discard(&other_note, &other_token).unwrap();
        let empty = store.inspect(&other_note).unwrap();
        assert_eq!(empty.token, discarded);
        assert!(empty.draft.is_none());
        assert_version(&path, &published, EDIT.as_bytes());
        assert_version(
            &slot(&fixture, 0),
            &original,
            format!("{ORIGINAL}{late}").as_bytes(),
        );
        assert_version(&other, &other_inode, OTHER_SOURCE.as_bytes());
    }
}
