use super::*;
use crate::local_fs::LocalFs;
use std::fs::{self, File};
use std::os::unix::fs::symlink;
use std::sync::Barrier;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

struct Pick(Option<PathBuf>);

impl FolderPicker for Pick {
    fn pick_folder(&self) -> Option<PathBuf> {
        self.0.clone()
    }
}

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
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

fn select(browser: &Browser<impl NotebookFs>, root: &Path) -> Selection {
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

    fn read(&self, root: &Path, path: &OsStr) -> Result<Vec<u8>, Error> {
        let result = LocalFs.read(root, path);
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
