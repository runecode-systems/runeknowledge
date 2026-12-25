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

#[test]
#[ignore = "requires a local filesystem with birth time and directory sync"]
fn desktop_comparison_revalidates_current_and_keeps_ambiguous_evidence() {
    let fixture = start();
    let root = File::open(&fixture.root).unwrap();
    let (store, old, token) = draft(fixture.scratch(), EDIT);
    publish_fixture(&store, &old, &token, EDIT).unwrap();
    let note = EditableSource::capture(&fixture.root, &root, NOTE).unwrap();
    let version = store.compare_retained(&note, 0).unwrap();
    assert_eq!(version.current, EDIT);
    assert_eq!(version.retained, ORIGINAL);
    assert_eq!(version.evidence, PublicationEvidence::Exchanged);
    assert!(matches!(store.compare_retained(&old, 0), Err(Error::Stale)));

    fs::write(slot(&fixture, 0), b"unverified bytes").unwrap();
    fs::write(fixture.root.join(OTHER), OTHER_SOURCE).unwrap();
    let other = EditableSource::capture(&fixture.root, &root, OTHER).unwrap();
    let before = inventory(fixture.scratch());
    assert_eq!(store.save_manual(&note, NEXT).unwrap(), None);
    assert_eq!(store.save_manual(&note, note.source()).unwrap(), None);
    assert!(matches!(
        store.compare_retained(&note, 0),
        Err(Error::Stale)
    ));
    assert!(matches!(
        store.compare_retained(&other, 0),
        Err(Error::Stale)
    ));
    let (report, draft) = store.inspect_recovery(&note).unwrap();
    assert_eq!(report.scoped, [(0, PublicationEvidence::Ambiguous)]);
    assert!(draft.is_none());
    assert_eq!(inventory(fixture.scratch()), before);
    assert_eq!(
        store.save_manual(&other, NEXT).unwrap(),
        Some(Save::Committed)
    );
    assert_eq!(fs::read(fixture.root.join(NOTE)).unwrap(), EDIT.as_bytes());
    assert_eq!(fs::read(slot(&fixture, 0)).unwrap(), b"unverified bytes");
}

#[test]
#[ignore = "requires a local filesystem with birth time and directory sync"]
fn manual_save_preserves_prepared_exchanged_and_superseded_history() {
    use PublicationEvidence::*;

    for evidence in [Prepared, Exchanged, Superseded] {
        let fixture = start();
        let path = fixture.root.join(NOTE);
        let expected = match evidence {
            Prepared => {
                super::kill_at(&fixture, "prepared", || {});
                vec![(0, Prepared, EDIT)]
            }
            Exchanged | Superseded => {
                let (store, note, token) = draft(fixture.scratch(), EDIT);
                assert_eq!(
                    publish_fixture(&store, &note, &token, EDIT).unwrap(),
                    Save::Committed
                );
                if evidence == Superseded {
                    store.discard(&note, &token).unwrap();
                    let (store, note, token) = draft(fixture.scratch(), NEXT);
                    assert_eq!(
                        publish_fixture(&store, &note, &token, NEXT).unwrap(),
                        Save::Committed
                    );
                    vec![(0, Superseded, ORIGINAL), (1, Exchanged, EDIT)]
                } else {
                    vec![(0, Exchanged, ORIGINAL)]
                }
            }
            Ambiguous => unreachable!(),
        };
        let store = DraftStore::new(fixture.scratch().join("private"));
        let root = File::open(&fixture.root).unwrap();
        let note = EditableSource::capture(&fixture.root, &root, NOTE).unwrap();
        let canonical = File::open(&path).unwrap();
        let before = inventory(fixture.scratch());
        assert_eq!(store.save_manual(&note, "# Manual edit\n").unwrap(), None);
        assert_eq!(
            store.save_manual(&note, note.source()).unwrap(),
            Some(Save::Unchanged)
        );
        assert_eq!(inventory(fixture.scratch()), before);
        assert_version(&path, &canonical, note.source().as_bytes());

        let reopened = DraftStore::new(fixture.scratch().join("private"));
        let note = EditableSource::capture(&fixture.root, &root, NOTE).unwrap();
        for (operation, layout, bytes) in expected {
            assert_slot_read(&fixture, NOTE, operation, Some(bytes));
            let comparison = reopened.compare_retained(&note, operation).unwrap();
            assert_eq!(comparison.evidence, layout);
            assert_eq!(comparison.current, note.source());
            assert_eq!(comparison.retained, bytes);
        }
        assert_eq!(inventory(fixture.scratch()), before);
    }
}

#[test]
fn manual_save_rechecks_canonical_after_final_publication_scan() {
    for replace in [false, true] {
        let fixture = start();
        let path = fixture.root.join(NOTE);
        let (store, note, _) = draft(fixture.scratch(), EDIT);
        let original = File::open(&path).unwrap();
        let outside = fixture.scratch().join("notebook/Field/outside.tmp");
        let bytes = if replace {
            ORIGINAL
        } else {
            "# Outside editor changed the note\n"
        };
        fs::write(&outside, bytes).unwrap();
        let replacement = File::open(&outside).unwrap();
        let mut inspections = 0;
        let result = store.save_manual_with(&note, NEXT, || {
            inspections += 1;
            if inspections == 2 {
                if replace {
                    fs::rename(&outside, &path).unwrap();
                } else {
                    fs::write(&path, bytes).unwrap();
                }
            }
        });
        assert_eq!(inspections, 2);
        assert!(matches!(result, Err(Error::Stale)), "{result:?}");
        let expected = if replace { &replacement } else { &original };
        assert_version(&path, expected, bytes.as_bytes());
    }
}
