use super::*;

#[test]
#[ignore = "requires a case-insensitive local filesystem with birth time and directory sync"]
fn renamed_leaf_conflicts_with_its_old_recovery_spelling() {
    assert_rename_conflict(NOTE, "Field/tide log.md", "Field/tide log.md");
}

#[test]
#[ignore = "requires a case-insensitive local filesystem with birth time and directory sync"]
fn renamed_ancestor_conflicts_with_its_old_recovery_spelling() {
    assert_rename_conflict("Field", "field", "field/Tide log.md");
}

fn assert_rename_conflict(from: &str, to: &str, renamed_note: &str) {
    for receipts_only in [false, true] {
        let fixture = start();
        let old = fixture.root.join(from);
        let new = fixture.root.join(to);
        if !new.exists() {
            eprintln!("SKIP case-only rename {from} to {to}: fixture volume is case-sensitive");
            return;
        }
        let (store, note, token) = draft(fixture.scratch(), EDIT);
        if receipts_only {
            publish_fixture(&store, &note, &token, EDIT).unwrap();
            store.discard(&note, &token).unwrap();
        }
        let before_rename = File::open(&old).unwrap();
        fs::rename(&old, &new).unwrap();
        assert!(same_identity(
            &before_rename.metadata().unwrap(),
            &fs::metadata(&new).unwrap()
        ));
        assert!(
            fs::read_dir(new.parent().unwrap()).unwrap().any(|entry| {
                entry.unwrap().file_name().as_os_str() == new.file_name().unwrap()
            })
        );
        let before = inventory(fixture.scratch());
        let root = File::open(&fixture.root).unwrap();
        let renamed = EditableSource::capture(&fixture.root, &root, renamed_note).unwrap();
        let report = store
            .inspect_publications(&fixture.root, &root, renamed_note)
            .unwrap();
        if receipts_only {
            assert_eq!(report.scoped, [(0, PublicationEvidence::Ambiguous)]);
            assert!(matches!(
                store.read_publication_slot(&fixture.root, &root, renamed_note, 0),
                Err(Error::Stale)
            ));
            assert_eq!(fs::read(slot(&fixture, 0)).unwrap(), ORIGINAL.as_bytes());
        } else {
            assert!(report.scoped.is_empty());
            assert!(matches!(
                store.lock_checkpoint(&renamed, &token, EDIT),
                Err(Error::Unknown(_))
            ));
        }
        assert!(report.unscoped.is_empty());
        assert!(matches!(store.inspect(&renamed), Err(Error::Unknown(_))));
        assert!(matches!(
            store.checkpoint(&renamed, &token, NEXT),
            Err(Error::Unknown(_))
        ));
        assert!(matches!(
            store.discard(&renamed, &token),
            Err(Error::Unknown(_))
        ));
        assert_eq!(inventory(fixture.scratch()), before);
        eprintln!(
            "COVERED case-only rename {from} to {to} with {}",
            if receipts_only {
                "receipt only"
            } else {
                "draft only"
            }
        );
    }
}

#[test]
#[ignore = "requires a local filesystem with birth time and directory sync"]
fn shared_store_swapped_slots_are_rejected_before_reading() {
    let fixture = start();
    let other = start();
    fs::write(other.root.join(NOTE), NEXT).unwrap();
    let (store, note, token) = draft(fixture.scratch(), EDIT);
    publish_fixture(&store, &note, &token, EDIT).unwrap();
    let other_root = File::open(&other.root).unwrap();
    let other_note = EditableSource::capture(&other.root, &other_root, NOTE).unwrap();
    let token = store.inspect(&other_note).unwrap().token;
    let token = store.checkpoint(&other_note, &token, EDIT).unwrap();
    publish_fixture(&store, &other_note, &token, EDIT).unwrap();

    let private = File::open(fixture.scratch().join("private")).unwrap();
    let pinned = &note.binding;
    let after = evidence(pinned.parent(), &pinned.name, MAX_ENTRY).unwrap();
    let before = evidence(&private, c"publication-0.slot", MAX_ENTRY).unwrap();
    let mut budget = MAX_ENTRY;
    let read_slot = |budget: &mut usize| {
        receipt::bounded_evidence(
            &private,
            c"publication-0.slot",
            budget,
            MAX_ENTRY,
            Some([&before, &after]),
        )
    };
    assert!(read_slot(&mut budget).is_ok());
    assert_eq!(budget, MAX_ENTRY - ORIGINAL.len());

    let held = fixture.scratch().join("swap");
    fs::rename(slot(&fixture, 0), &held).unwrap();
    fs::rename(slot(&fixture, 1), slot(&fixture, 0)).unwrap();
    fs::rename(&held, slot(&fixture, 1)).unwrap();
    let mut budget = MAX_ENTRY;
    assert!(matches!(read_slot(&mut budget), Err(Error::Stale)));
    // The bounded snapshot debits the nonempty payload before its first read.
    assert_eq!(budget, MAX_ENTRY);

    assert_cold(&fixture, &[(0, PublicationEvidence::Ambiguous)]);
    assert_eq!(
        store
            .inspect_publications(&other.root, &other_root, NOTE)
            .unwrap()
            .scoped,
        [(1, PublicationEvidence::Ambiguous)]
    );
    let root = File::open(&fixture.root).unwrap();
    assert!(matches!(
        store.read_publication_slot(&fixture.root, &root, NOTE, 0),
        Err(Error::Stale)
    ));
    assert!(matches!(
        store.read_publication_slot(&other.root, &other_root, NOTE, 1),
        Err(Error::Stale)
    ));
    assert_eq!(fs::read(slot(&fixture, 0)).unwrap(), NEXT.as_bytes());
    assert_eq!(fs::read(slot(&fixture, 1)).unwrap(), ORIGINAL.as_bytes());
}
