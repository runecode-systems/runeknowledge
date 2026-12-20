use super::*;
use crate::fixture::Fixture;
use std::os::unix::fs::symlink;

const PATH: &str = "Folder/A.md";
const ORIGINAL: &str = "\u{feff}first\r\noriginal  ";
const DRAFT: &str = "\u{feff}first\r\nunsaved 🧭  ";

fn source(root: &Path, path: &str) -> EditableSource {
    EditableSource::capture_for_recovery(root, &File::open(root).unwrap(), path).unwrap()
}

fn setup() -> (Fixture, PathBuf) {
    let fixture = Fixture::new();
    fs::create_dir(fixture.root.join("Folder")).unwrap();
    fs::write(fixture.root.join(PATH), ORIGINAL).unwrap();
    let store = fixture.scratch().canonicalize().unwrap().join("private");
    (fixture, store)
}

#[test]
fn restart_recovers_exact_bytes_and_changed_original_for_comparison() {
    let (fixture, directory) = setup();
    let root = &fixture.root;
    let token = {
        let snapshot = source(root, PATH);
        let store = DraftStore::new(directory.clone());
        let empty = store.inspect(&snapshot).unwrap();
        store.checkpoint(&snapshot, &empty.token, DRAFT).unwrap()
    };

    let store = DraftStore::new(directory.clone());
    let snapshot = source(root, PATH);
    let reopened = store.inspect(&snapshot).unwrap();
    assert_eq!(reopened.token, token);
    let draft = reopened.draft.unwrap();
    assert!(draft.matches_base);
    assert_eq!(draft.original, ORIGINAL);
    assert_eq!(draft.source, DRAFT);
    assert_eq!(fs::read(root.join(PATH)).unwrap(), ORIGINAL.as_bytes());
    assert_eq!(fs::metadata(&directory).unwrap().mode() & 0o777, 0o700);
    assert_eq!(
        fs::metadata(directory.join("drafts")).unwrap().mode() & 0o777,
        0o600
    );

    fs::write(root.join(PATH), "changed but editable\n").unwrap();
    let changed = source(root, PATH);
    assert!(changed.is_editable());
    assert!(matches!(
        store.checkpoint(&changed, &token, "overwrite"),
        Err(Error::Stale)
    ));
    let preserved = store.inspect(&changed).unwrap();
    assert_eq!(preserved.token, token);
    let draft = preserved.draft.unwrap();
    assert_eq!(draft.original, ORIGINAL);
    assert_eq!(draft.source, DRAFT);
    assert!(!draft.matches_base);

    fs::write(root.join(PATH), "changed\r\nand mixed\n").unwrap();
    let changed = source(root, PATH);
    assert!(!changed.is_editable());
    let found = store.inspect(&changed).unwrap().draft.unwrap();
    assert!(!found.matches_base);
    assert_eq!(found.source, DRAFT);
    assert!(store.checkpoint(&changed, &token, "overwrite").is_err());
    store.discard(&changed, &token).unwrap();
    assert!(store.inspect(&changed).unwrap().draft.is_none());
}

#[test]
fn stale_writer_and_cleanup_cannot_overwrite_or_revive_entries() {
    let (fixture, directory) = setup();
    let snapshot = source(&fixture.root, PATH);
    let store = DraftStore::new(directory.clone());
    let other = DraftStore::new(directory);
    fs::write(fixture.root.join("Folder/B.md"), ORIGINAL).unwrap();
    let different = source(&fixture.root, "Folder/B.md");
    let independent = other.inspect(&different).unwrap().token;
    let empty = store.inspect(&snapshot).unwrap().token;
    let first = store.checkpoint(&snapshot, &empty, DRAFT).unwrap();
    assert!(matches!(
        other.checkpoint(&snapshot, &empty, "older"),
        Err(Error::Stale)
    ));
    let latest = other.checkpoint(&snapshot, &first, "newer").unwrap();
    assert!(matches!(
        store.discard(&snapshot, &first),
        Err(Error::Stale)
    ));
    assert_eq!(
        store.inspect(&snapshot).unwrap().draft.unwrap().source,
        "newer"
    );
    let absent = other.discard(&snapshot, &latest).unwrap();
    assert!(matches!(
        store.checkpoint(&snapshot, &empty, "delayed"),
        Err(Error::Stale)
    ));

    // A discard can also fence a worker whose first checkpoint is still in flight.
    store.discard(&snapshot, &absent).unwrap();
    assert!(matches!(
        other.checkpoint(&snapshot, &absent, "delayed"),
        Err(Error::Stale)
    ));

    assert!(matches!(
        other.discard(&different, &absent),
        Err(Error::Stale)
    ));
    other
        .checkpoint(&different, &independent, "independent")
        .unwrap();
}

#[test]
fn close_pins_exact_checkpoint_against_another_stores_discard() {
    let (fixture, directory) = setup();
    let snapshot = source(&fixture.root, PATH);
    let store = DraftStore::new(directory.clone());
    let other = DraftStore::new(directory);
    let empty = store.inspect(&snapshot).unwrap();
    let first = store.checkpoint(&snapshot, &empty.token, DRAFT).unwrap();
    let absent = other.discard(&snapshot, &first).unwrap();
    assert!(matches!(
        store.lock_checkpoint(&snapshot, &first, DRAFT),
        Err(Error::Stale)
    ));
    assert!(matches!(
        store.lock_checkpoint(&snapshot, &absent, DRAFT),
        Err(Error::Stale)
    ));

    let latest = other.checkpoint(&snapshot, &absent, DRAFT).unwrap();
    assert!(matches!(
        store.lock_checkpoint(&snapshot, &first, DRAFT),
        Err(Error::Stale)
    ));
    assert!(matches!(
        store.lock_checkpoint(&snapshot, &latest, ORIGINAL),
        Err(Error::Stale)
    ));
    let pinned = store.lock_checkpoint(&snapshot, &latest, DRAFT).unwrap();
    let also_pinned = other.lock_checkpoint(&snapshot, &latest, DRAFT).unwrap();
    assert!(matches!(
        other.discard(&snapshot, &latest),
        Err(Error::Busy)
    ));
    assert!(matches!(
        other.checkpoint(&snapshot, &latest, "replacement"),
        Err(Error::Busy)
    ));
    drop(pinned);
    assert!(matches!(
        other.discard(&snapshot, &latest),
        Err(Error::Busy)
    ));
    drop(also_pinned);
    assert_eq!(
        other.inspect(&snapshot).unwrap().draft.unwrap().source,
        DRAFT
    );
    other.discard(&snapshot, &latest).unwrap();
    assert_eq!(
        fs::read(fixture.root.join(PATH)).unwrap(),
        ORIGINAL.as_bytes()
    );
}

#[test]
fn same_path_in_replaced_notebook_or_ancestor_never_exposes_draft() {
    let (fixture, directory) = setup();
    let store = DraftStore::new(directory);
    let snapshot = source(&fixture.root, PATH);
    let empty = store.inspect(&snapshot).unwrap().token;
    store.checkpoint(&snapshot, &empty, DRAFT).unwrap();
    fs::write(fixture.root.join("Folder/B.md"), ORIGINAL).unwrap();
    assert!(
        store
            .inspect(&source(&fixture.root, "Folder/B.md"))
            .unwrap()
            .draft
            .is_none()
    );

    let other = Fixture::new();
    fs::create_dir(other.root.join("Folder")).unwrap();
    fs::write(other.root.join(PATH), ORIGINAL).unwrap();
    assert!(
        store
            .inspect(&source(&other.root, PATH))
            .unwrap()
            .draft
            .is_none()
    );

    fs::rename(fixture.root.join("Folder"), fixture.root.join("Old")).unwrap();
    fs::create_dir(fixture.root.join("Folder")).unwrap();
    fs::write(fixture.root.join(PATH), ORIGINAL).unwrap();
    assert!(store.inspect(&snapshot).is_err());
    assert!(
        store
            .inspect(&source(&fixture.root, PATH))
            .unwrap()
            .draft
            .is_none()
    );

    let old = fixture.scratch().join("retired-notebook");
    fs::rename(&fixture.root, old).unwrap();
    fs::create_dir_all(fixture.root.join("Folder")).unwrap();
    fs::write(fixture.root.join(PATH), ORIGINAL).unwrap();
    assert!(
        store
            .inspect(&source(&fixture.root, PATH))
            .unwrap()
            .draft
            .is_none()
    );
}

#[test]
fn corrupt_oversize_and_linked_storage_fail_closed() {
    let (fixture, directory) = setup();
    let snapshot = source(&fixture.root, PATH);
    let inside = fixture.root.join("private");
    assert!(DraftStore::new(inside.clone()).inspect(&snapshot).is_err());
    assert!(!inside.exists());

    let store = DraftStore::new(directory.clone());
    let empty = store.inspect(&snapshot).unwrap().token;
    assert!(
        store
            .checkpoint(&snapshot, &empty, &"x".repeat(MAX_ENTRY))
            .is_err()
    );
    assert!(store.inspect(&snapshot).unwrap().draft.is_none());
    let stored = store.checkpoint(&snapshot, &empty, DRAFT).unwrap();
    let database = directory.join("drafts");
    OpenOptions::new()
        .write(true)
        .open(&database)
        .unwrap()
        .set_len(12)
        .unwrap();
    assert!(store.inspect(&snapshot).is_err());
    assert!(store.discard(&snapshot, &stored).is_err());
    assert_eq!(fs::metadata(&database).unwrap().len(), 12);
    fs::remove_file(&database).unwrap();

    let note = fixture.root.join(PATH);
    symlink(&note, &database).unwrap();
    assert!(store.inspect(&snapshot).is_err());
    assert_eq!(fs::read(&note).unwrap(), ORIGINAL.as_bytes());

    let linked_directory = fixture.scratch().join("linked");
    symlink(&directory, &linked_directory).unwrap();
    assert!(
        DraftStore::new(linked_directory)
            .inspect(&snapshot)
            .is_err()
    );
}
