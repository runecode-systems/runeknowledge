use super::*;
use crate::local_fs::LocalFs;
use std::fs::{self, File};
use std::os::unix::fs::{MetadataExt, symlink};
use std::sync::Barrier;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

pub(super) struct Pick(pub(super) Option<PathBuf>);

impl FolderPicker for Pick {
    fn pick_folder(&self) -> Option<PathBuf> {
        self.0.clone()
    }
}

pub(super) struct Scratch(pub(super) PathBuf);

impl Scratch {
    pub(super) fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().canonicalize().unwrap().join(format!(
            "rkn-desktop-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub(super) fn select(browser: &Browser<impl NotebookFs>, root: &Path) -> Selection {
    browser
        .choose(&Pick(Some(root.to_owned())))
        .unwrap()
        .unwrap()
}

#[test]
fn matches_core_list_order_and_exact_fixture_bytes() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples")
        .canonicalize()
        .unwrap();
    let browser = Browser::new(LocalFs);
    let selected = select(&browser, &root);

    assert_eq!(selected.label, "examples");
    assert_eq!(selected.diagnostic_count, 0);
    assert_eq!(
        selected.paths,
        [
            "Inbox.md",
            "Projects/Atlas/Decisions.md",
            "Projects/Atlas/Meeting notes.md",
            "Projects/Atlas/種.md",
            "stylus-prototype/README.md",
        ]
    );
    assert_eq!(selected.paths, runeknowledge::list(&root).unwrap().paths);
    for path in selected.paths {
        let actual = browser.read(&selected.session, &path).unwrap();
        assert_eq!(
            actual.as_bytes(),
            runeknowledge::read(&root, OsStr::new(&path)).unwrap()
        );
        assert_eq!(actual.as_bytes(), fs::read(root.join(path)).unwrap());
    }
}

#[test]
fn selection_preserves_a_trailing_space_in_the_notebook_root() {
    let scratch = Scratch::new();
    let root = scratch.0.join("Notes ");
    let sibling = scratch.0.join("Notes");
    fs::create_dir(&root).unwrap();
    fs::create_dir(&sibling).unwrap();
    fs::write(root.join("Shared.md"), "selected notebook").unwrap();
    fs::write(sibling.join("Shared.md"), "sibling notebook").unwrap();
    fs::write(sibling.join("Sibling.md"), "outside the selection").unwrap();

    let browser = Browser::new(LocalFs);
    let selected = select(&browser, &root);
    assert_eq!(selected.label, "Notes ");
    assert_eq!(selected.paths, ["Shared.md"]);
    assert_eq!(
        browser.read(&selected.session, "Shared.md").unwrap(),
        "selected notebook"
    );
    assert_eq!(
        browser.read(&selected.session, "Sibling.md"),
        Err(Error::UnlistedPath)
    );
}

#[test]
fn cancellation_keeps_session_and_only_exact_listed_paths_are_readable() {
    let scratch = Scratch::new();
    let root = scratch.0.join("notebook");
    fs::create_dir(&root).unwrap();
    let exact = "\u{feff}  <b>種</b>\r\n\tlast line";
    fs::write(root.join("A.md"), exact).unwrap();
    fs::write(root.join("unlisted\t.md"), "direct read accepts this").unwrap();
    let browser = Browser::new(LocalFs);
    let selected = select(&browser, &root);
    assert!(browser.choose(&Pick(None)).unwrap().is_none());
    assert_eq!(browser.read(&selected.session, "A.md").unwrap(), exact);
    assert_eq!(browser.read("forged", "A.md"), Err(Error::InactiveSession));
    assert!(runeknowledge::read(&root, OsStr::new("unlisted\t.md")).is_ok());

    // Removing the root makes any accidental identity check observable.
    fs::rename(&root, scratch.0.join("moved")).unwrap();
    for path in ["a.md", "./A.md", "../A.md", "/A.md", "unlisted\t.md"] {
        assert_eq!(
            browser.read(&selected.session, path),
            Err(Error::UnlistedPath)
        );
    }
}

#[test]
fn empty_and_partial_lists_remain_usable() {
    let scratch = Scratch::new();
    let browser = Browser::new(LocalFs);
    let empty = select(&browser, &scratch.0);
    assert!(empty.paths.is_empty());
    assert_eq!(empty.diagnostic_count, 0);

    fs::write(scratch.0.join("Good.md"), "good").unwrap();
    fs::write(scratch.0.join("Hard.md"), "hard").unwrap();
    fs::hard_link(scratch.0.join("Hard.md"), scratch.0.join("Hard-copy")).unwrap();
    symlink("Good.md", scratch.0.join("Link.md")).unwrap();
    fs::write(scratch.0.join("Bad.md"), [0xff]).unwrap();
    let partial = select(&browser, &scratch.0);
    assert_eq!(partial.paths, ["Good.md"]);
    assert_eq!(partial.diagnostic_count, 3);
    assert_eq!(browser.read(&partial.session, "Good.md").unwrap(), "good");
    assert_eq!(
        browser.read(&empty.session, "Good.md"),
        Err(Error::InactiveSession)
    );
}

#[test]
fn failed_confirmation_revokes_the_previous_session() {
    let scratch = Scratch::new();
    fs::write(scratch.0.join("A.md"), "old").unwrap();
    symlink(&scratch.0, scratch.0.join("alias")).unwrap();
    let browser = Browser::new(LocalFs);
    let selected = select(&browser, &scratch.0);

    assert!(matches!(
        browser.choose(&Pick(Some(scratch.0.join("alias")))),
        Err(Error::CannotOpen)
    ));
    assert_eq!(
        browser.read(&selected.session, "A.md"),
        Err(Error::InactiveSession)
    );
}

#[test]
fn replacement_root_revokes_session_before_reading() {
    let scratch = Scratch::new();
    let root = scratch.0.join("notebook");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("A.md"), "old").unwrap();
    let browser = Browser::new(LocalFs);
    let selected = select(&browser, &root);

    fs::rename(&root, scratch.0.join("old")).unwrap();
    fs::create_dir(&root).unwrap();
    fs::write(root.join("A.md"), "replacement").unwrap();
    assert_eq!(
        browser.read(&selected.session, "A.md"),
        Err(Error::NotebookChanged)
    );
    assert_eq!(
        browser.read(&selected.session, "A.md"),
        Err(Error::InactiveSession)
    );
}

struct AfterRead<F>(F);

impl<F: Fn()> NotebookFs for AfterRead<F> {
    type Identity = File;

    fn identify(&self, root: &Path) -> Result<File, Error> {
        LocalFs.identify(root)
    }

    fn matches(&self, root: &Path, identity: &File) -> bool {
        LocalFs.matches(root, identity)
    }

    fn list(&self, root: &Path) -> Result<runeknowledge::Listing, Error> {
        LocalFs.list(root)
    }

    fn read(&self, root: &Path, identity: &File, path: &OsStr) -> Result<Vec<u8>, Error> {
        let result = LocalFs.read(root, identity, path);
        self.0();
        result
    }
}

#[test]
fn detects_root_replacement_after_core_read() {
    let scratch = Scratch::new();
    let root = scratch.0.join("notebook");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("A.md"), "old").unwrap();
    let browser = Browser::new(AfterRead(|| {
        fs::rename(&root, scratch.0.join("old")).unwrap();
        fs::create_dir(&root).unwrap();
    }));
    let selected = select(&browser, &root);
    assert_eq!(
        browser.read(&selected.session, "A.md"),
        Err(Error::NotebookChanged)
    );
}

#[test]
fn discards_an_old_read_that_finishes_after_a_new_selection() {
    let first = Scratch::new();
    let second = Scratch::new();
    fs::write(first.0.join("A.md"), "old").unwrap();
    fs::write(second.0.join("A.md"), "new").unwrap();
    let started = Barrier::new(2);
    let resume = Barrier::new(2);
    let browser = Browser::new(AfterRead(|| {
        started.wait();
        resume.wait();
    }));
    let original = select(&browser, &first.0);

    thread::scope(|scope| {
        let worker = scope.spawn(|| browser.read(&original.session, "A.md"));
        started.wait();
        let replacement = browser.choose(&Pick(Some(second.0.clone())));
        resume.wait();
        assert_ne!(replacement.unwrap().unwrap().session, original.session);
        assert_eq!(worker.join().unwrap(), Err(Error::InactiveSession));
    });
}

#[test]
fn saves_only_the_bound_snapshot_and_rejects_replay() {
    use SaveOutcome::*;
    let scratch = Scratch::new();
    fs::write(scratch.0.join("A.md"), "original").unwrap();
    fs::write(scratch.0.join("B.md"), "other").unwrap();
    fs::create_dir(scratch.0.join("nested")).unwrap();
    fs::write(scratch.0.join("nested/C.md"), "nested").unwrap();
    let browser = Browser::new(LocalFs);
    let selected = select(&browser, &scratch.0);
    let session = &selected.session;
    let nested = browser.read_note(session, "nested/C.md", None).unwrap();
    let nested_revision = nested.revision.unwrap();
    assert_eq!(
        browser.save(session, "C.md", &nested_revision, "draft"),
        Stale
    );
    assert_eq!(
        browser.save(session, "nested/C.md", &nested_revision, "nested edit"),
        Committed
    );
    assert_eq!(browser.read(session, "nested/C.md").unwrap(), "nested edit");
    let revision = browser
        .read_note(session, "A.md", None)
        .unwrap()
        .revision
        .unwrap();
    for path in ["A.MD", "B.md", "./A.md", "nested/C.md", "unlisted.md"] {
        assert_eq!(browser.save(session, path, &revision, "draft"), Stale);
    }
    assert_eq!(
        browser.save("forged", "A.md", &revision, "draft"),
        Invalidated
    );
    assert_eq!(browser.save(session, "A.md", "wrong", "draft"), Stale);

    let locked = File::open(&scratch.0).unwrap();
    locked.try_lock().unwrap();
    assert_eq!(browser.save(session, "A.md", &revision, "draft"), Busy);
    locked.unlock().unwrap();
    assert!(browser.choose(&Pick(None)).unwrap().is_none());
    assert_eq!(browser.save(session, "A.md", &revision, "draft"), Committed);
    assert_eq!(browser.save(session, "A.md", &revision, "replay"), Stale);
    assert_eq!(fs::read(scratch.0.join("A.md")).unwrap(), b"draft");
    assert_eq!(fs::read(scratch.0.join("B.md")).unwrap(), b"other");
    assert_eq!(
        fs::read(scratch.0.join("nested/C.md")).unwrap(),
        b"nested edit"
    );

    fs::write(scratch.0.join("bad.md"), [0xff]).unwrap();
    let partial = select(&browser, &scratch.0);
    assert_eq!(partial.diagnostic_count, 1);
    assert!(
        browser
            .read_note(&partial.session, "A.md", None)
            .unwrap()
            .revision
            .is_none()
    );
    assert_eq!(
        browser.save(&partial.session, "A.md", &revision, "partial"),
        Stale
    );
}

#[test]
fn unchanged_save_retains_the_revision_for_the_next_edit() {
    use SaveOutcome::*;
    let scratch = Scratch::new();
    let path = "A.md";
    let file = scratch.0.join(path);
    let original = "\u{feff}first 🧭\r\n\tlast line  ";
    let modified = "\u{feff}first 🧭\r\n\tlast entry  ";
    fs::write(&file, original).unwrap();
    let inode = fs::metadata(&file).unwrap().ino();
    let browser = Browser::new(LocalFs);
    let selected = select(&browser, &scratch.0);
    let session = &selected.session;
    let read = browser.read_note(session, path, None).unwrap();
    let revision = read.revision.unwrap();
    assert_eq!(read.content, original);

    assert_eq!(
        browser.save(session, path, &revision, &read.content),
        Unchanged
    );
    assert_eq!(fs::metadata(&file).unwrap().ino(), inode);
    assert_eq!(fs::read(&file).unwrap(), original.as_bytes());

    assert_eq!(browser.save(session, path, &revision, modified), Committed);
    assert_eq!(fs::read(&file).unwrap(), modified.as_bytes());
    assert_eq!(browser.save(session, path, &revision, original), Stale);
}

#[test]
fn only_latest_read_publishes_and_recovery_checks_generation() {
    let scratch = Scratch::new();
    let path = "A.md";
    fs::write(scratch.0.join(path), "original").unwrap();
    let browser = Browser::new(LocalFs);
    let selected = select(&browser, &scratch.0);
    let session = &selected.session;
    let older = browser.begin_read(session, path.to_owned(), 2).unwrap();
    let first = browser
        .read_note(session, path, None)
        .unwrap()
        .revision
        .unwrap();
    assert!(matches!(
        browser.finish_read(older, None),
        Err(Error::CannotRead)
    ));

    assert!(matches!(
        browser.read_ordered(session, path.to_owned(), 1, None),
        Err(Error::CannotRead)
    ));
    let refreshed = browser.read_note(session, path, Some(&first)).unwrap();
    assert!(refreshed.same_base);
    let revision = refreshed.revision.unwrap();
    fs::rename(scratch.0.join(path), scratch.0.join("held")).unwrap();
    fs::write(scratch.0.join(path), "original").unwrap();
    assert_eq!(
        browser.save(session, path, &revision, "draft"),
        SaveOutcome::Stale
    );
    let recovered = browser.read_note(session, path, Some(&revision)).unwrap();
    assert!(!recovered.same_base);
    assert_eq!(recovered.content, "original");

    let reselected = select(&browser, &scratch.0);
    let fresh = browser
        .read_ordered(&reselected.session, path.to_owned(), 1, None)
        .unwrap();
    assert!(fresh.revision.is_some());
}

struct WaitingPicker<'a>(&'a Barrier, &'a Barrier, PathBuf);

impl FolderPicker for WaitingPicker<'_> {
    fn pick_folder(&self) -> Option<PathBuf> {
        self.0.wait();
        self.1.wait();
        Some(self.2.clone())
    }
}

#[test]
fn picker_excludes_save_and_supersedes_its_original_session() {
    let first = Scratch::new();
    let second = Scratch::new();
    fs::write(first.0.join("A.md"), "original").unwrap();
    fs::write(second.0.join("A.md"), "other").unwrap();
    let browser = Browser::new(LocalFs);
    let selected = select(&browser, &first.0);
    let session = &selected.session;
    let revision = browser
        .read_note(session, "A.md", None)
        .unwrap()
        .revision
        .unwrap();
    let entered = Barrier::new(2);
    let release = Barrier::new(2);
    thread::scope(|scope| {
        let picker =
            scope.spawn(|| browser.choose(&WaitingPicker(&entered, &release, second.0.clone())));
        entered.wait();
        let outcome = browser.save(session, "A.md", &revision, "draft");
        release.wait();
        picker.join().unwrap().unwrap();
        assert_eq!(outcome, SaveOutcome::Busy);
    });
    assert_eq!(
        browser.save(session, "A.md", &revision, "draft"),
        SaveOutcome::Invalidated
    );
    assert_eq!(fs::read(first.0.join("A.md")).unwrap(), b"original");
    assert_eq!(fs::read(second.0.join("A.md")).unwrap(), b"other");
}

#[test]
fn recovery_is_busy_during_save_and_an_inflight_read_can_revoke_authorization() {
    use std::sync::mpsc::{self, Receiver, Sender};
    use std::time::Duration;

    const WAIT: Duration = Duration::from_secs(5);
    struct PauseSave {
        saving: Sender<()>,
        release: Mutex<Receiver<()>>,
        revoking: Sender<()>,
        checks: AtomicUsize,
    }

    impl NotebookFs for PauseSave {
        type Identity = File;

        fn identify(&self, root: &Path) -> Result<File, Error> {
            LocalFs.identify(root)
        }

        fn matches(&self, root: &Path, identity: &File) -> bool {
            // One selection check followed by two initial read checks.
            match self.checks.fetch_add(1, Ordering::Relaxed) {
                3 => {
                    self.saving.send(()).unwrap();
                    self.release.lock().unwrap().recv_timeout(WAIT).unwrap();
                }
                4 => {
                    // Simulate a failed identity check in an already admitted read.
                    self.revoking.send(()).unwrap();
                    return false;
                }
                _ => {}
            }
            LocalFs.matches(root, identity)
        }

        fn list(&self, root: &Path) -> Result<runeknowledge::Listing, Error> {
            LocalFs.list(root)
        }

        fn read(&self, root: &Path, identity: &File, name: &OsStr) -> Result<Vec<u8>, Error> {
            LocalFs.read(root, identity, name)
        }

        fn editable(&self, root: &Path, identity: &File, path: &str) -> Option<EditableSource> {
            LocalFs.editable(root, identity, path)
        }
    }

    let scratch = Scratch::new();
    fs::write(scratch.0.join("A.md"), "original").unwrap();
    let (saving, entered) = mpsc::channel();
    let (release, resume) = mpsc::channel();
    let (revoking, checking) = mpsc::channel();
    let browser = Browser::new(PauseSave {
        saving,
        release: Mutex::new(resume),
        revoking,
        checks: AtomicUsize::new(0),
    });
    let selection = select(&browser, &scratch.0);
    let session = &selection.session;
    let revision = browser
        .read_note(session, "A.md", None)
        .unwrap()
        .revision
        .unwrap();
    let request = browser.begin_read(session, "A.md".to_owned(), 2).unwrap();
    thread::scope(|scope| {
        let saving = scope.spawn(|| browser.save(session, "A.md", &revision, "draft"));
        entered.recv_timeout(WAIT).unwrap();
        let reread = browser.read_ordered(session, "A.md".to_owned(), 3, Some(&revision));
        let picker = browser.choose(&Pick(None));
        let duplicate = browser.save(session, "A.md", &revision, "duplicate");
        let reading = scope.spawn(|| browser.finish_read(request, None));
        checking.recv_timeout(WAIT).unwrap();
        assert!(matches!(
            reading.join().unwrap(),
            Err(Error::NotebookChanged)
        ));
        release.send(()).unwrap();
        assert_eq!(saving.join().unwrap(), SaveOutcome::Invalidated);
        assert!(matches!(reread, Err(Error::PickerBusy)));
        assert!(matches!(picker, Err(Error::PickerBusy)));
        assert_eq!(duplicate, SaveOutcome::Busy);
    });
    assert_eq!(browser.read(session, "A.md"), Err(Error::InactiveSession));
    assert_eq!(fs::read(scratch.0.join("A.md")).unwrap(), b"original");
}

#[test]
fn recovery_retires_the_revision_of_a_delayed_save() {
    let scratch = Scratch::new();
    let path = "A.md";
    fs::write(scratch.0.join(path), "original").unwrap();
    let browser = Browser::new(LocalFs);
    let selected = select(&browser, &scratch.0);
    let session = &selected.session;
    let original = browser
        .read_note(session, path, None)
        .unwrap()
        .revision
        .unwrap();
    let reread = browser.read_note(session, path, Some(&original)).unwrap();
    assert!(reread.same_base);
    assert_eq!(
        browser.save(session, path, &original, "delayed"),
        SaveOutcome::Stale
    );
    assert_eq!(fs::read(scratch.0.join(path)).unwrap(), b"original");
    assert_eq!(
        browser.save(session, path, &reread.revision.unwrap(), "draft"),
        SaveOutcome::Committed
    );
}

#[test]
fn unsupported_line_endings_are_readable_without_save_authorization() {
    let scratch = Scratch::new();
    let unsupported = ["one\r\ntwo\n", "one\rtwo"];
    for (path, content) in ["A.md", "B.md"].into_iter().zip(unsupported) {
        fs::write(scratch.0.join(path), content).unwrap();
    }
    let browser = Browser::new(LocalFs);
    let selected = select(&browser, &scratch.0);
    for (path, content) in ["A.md", "B.md"].into_iter().zip(unsupported) {
        let read = browser.read_note(&selected.session, path, None).unwrap();
        assert_eq!(read.content, content);
        assert!(read.revision.is_none());
    }
}

#[test]
fn replacement_root_invalidates_a_ready_save() {
    let scratch = Scratch::new();
    let root = scratch.0.join("notebook");
    let moved = scratch.0.join("original");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("A.md"), "original").unwrap();
    let browser = Browser::new(LocalFs);
    let selected = select(&browser, &root);
    let session = &selected.session;
    let revision = browser
        .read_note(session, "A.md", None)
        .unwrap()
        .revision
        .unwrap();
    fs::rename(&root, &moved).unwrap();
    fs::create_dir(&root).unwrap();
    fs::write(root.join("A.md"), "original").unwrap();
    assert_eq!(
        browser.save(session, "A.md", &revision, "draft"),
        SaveOutcome::Invalidated
    );
    assert_eq!(browser.read(session, "A.md"), Err(Error::InactiveSession));
    for root in [root, moved] {
        assert_eq!(fs::read(root.join("A.md")).unwrap(), b"original");
        assert_eq!(fs::read_dir(root).unwrap().count(), 1);
    }
}

#[test]
fn different_paths_publish_in_reverse_order_and_keep_independent_revisions() {
    use SaveOutcome::*;
    let scratch = Scratch::new();
    fs::create_dir(scratch.0.join("A")).unwrap();
    // Use a distinct ordinary name on filesystems that trim trailing spaces.
    let other = match fs::create_dir(scratch.0.join("A ")) {
        Ok(()) => "A ",
        Err(error)
            if matches!(
                error.kind(),
                std::io::ErrorKind::AlreadyExists | std::io::ErrorKind::InvalidInput
            ) =>
        {
            fs::create_dir(scratch.0.join("B")).unwrap();
            "B"
        }
        Err(error) => panic!("could not prepare second fixture directory: {error}"),
    };
    let a = "A/Shared.md";
    let b = format!("{other}/Shared.md");
    let b = b.as_str();
    let original = "\u{feff}# Same 🧭\r\n\tKeep  ";
    let saved_a_source = "\u{feff}# 第一 🧭\r\n\tKeep  ";
    let saved_b_source = "\u{feff}# 第二 🧭\r\n\tKeep  ";
    fs::write(scratch.0.join(a), original).unwrap();
    fs::write(scratch.0.join(b), original).unwrap();
    let browser = Browser::new(LocalFs);
    let session = &select(&browser, &scratch.0).session;
    let pending_a = browser.begin_read(session, a.into(), 1).unwrap();
    let read_b = browser
        .read_ordered(session, b.to_owned(), 2, None)
        .unwrap();
    let read_a = browser.finish_read(pending_a, None).unwrap();
    let a_revision = read_a.revision.unwrap();
    let b_revision = read_b.revision.unwrap();
    assert_eq!(browser.save(session, b, &a_revision, "wrong"), Stale);
    assert_eq!(fs::read(scratch.0.join(b)).unwrap(), original.as_bytes());
    assert_eq!(
        browser.save(session, a, &a_revision, saved_a_source),
        Committed
    );
    let saved_a = browser.read_note(session, a, Some(&a_revision)).unwrap();
    assert_eq!(saved_a.content, saved_a_source);
    assert_eq!(
        fs::read(scratch.0.join(a)).unwrap(),
        saved_a_source.as_bytes()
    );
    assert_eq!(fs::read(scratch.0.join(b)).unwrap(), original.as_bytes());
    assert_eq!(
        browser.save(session, b, &b_revision, saved_b_source),
        Committed
    );
    assert_eq!(browser.save(session, a, &a_revision, "replay"), Stale);
    assert_eq!(
        fs::read(scratch.0.join(a)).unwrap(),
        saved_a_source.as_bytes()
    );
    assert_eq!(
        fs::read(scratch.0.join(b)).unwrap(),
        saved_b_source.as_bytes()
    );
}
