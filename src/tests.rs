use super::*;
use crate::fixture::Fixture;
use std::os::unix::process::ExitStatusExt;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

mod single_note_recovery;

const OLD: &[u8] = b"old";
const NEW: &[u8] = b"new";

fn fixture() -> Fixture {
    let fixture = Fixture::new();
    fs::write(fixture.root.join("note.md"), OLD).unwrap();
    fixture
}

fn name() -> &'static OsStr {
    OsStr::new("note.md")
}

#[test]
fn inspection_rejects_changed_root_identity() {
    let fixture = fixture();
    let notebook = Notebook::open(&fixture.root).unwrap();
    let original = fixture.scratch().join("original");
    fs::rename(&fixture.root, &original).unwrap();
    assert!(matches!(
        notebook.check_inspection_root(),
        Err(Error::Stale)
    ));
    fs::create_dir(&fixture.root).unwrap();
    assert!(matches!(
        notebook.check_inspection_root(),
        Err(Error::Stale)
    ));
    fs::remove_dir(&fixture.root).unwrap();
    std::os::unix::fs::symlink(original, &fixture.root).unwrap();
    assert!(matches!(
        notebook.check_inspection_root(),
        Err(Error::Stale)
    ));
}

#[test]
fn inspection_rechecks_root_after_visiting_a_note() {
    let fixture = fixture();
    let mut visited = false;
    let result = inspect(&fixture.root, |path, contents| {
        assert_eq!(path, "note.md");
        assert_eq!(contents, "old");
        visited = true;
        fs::rename(&fixture.root, fixture.scratch().join("original"))?;
        fs::create_dir(&fixture.root)?;
        Ok(())
    });
    assert!(visited);
    assert!(matches!(result, Err(Error::Stale)));
}

#[test]
fn preserves_mode_and_skips_identical_edits() {
    let fixture = fixture();
    let path = fixture.root.join(name());
    fs::set_permissions(&path, Permissions::from_mode(0o640)).unwrap();
    let original = fs::metadata(&path).unwrap();
    assert_eq!(
        splice(&fixture.root, name(), 0..3, OLD, OLD).unwrap(),
        Save::Unchanged
    );
    assert!(same_identity(&original, &fs::metadata(&path).unwrap()));

    assert_eq!(
        splice(&fixture.root, name(), 0..3, OLD, NEW).unwrap(),
        Save::Committed
    );
    let current = fs::metadata(&path).unwrap();
    assert!(!same_identity(&original, &current));
    assert_eq!(current.mode() & 0o777, 0o640);
    assert_eq!(read(&fixture.root, name()).unwrap(), NEW);
}

#[test]
fn skips_occupied_temp_name_and_keeps_its_contents() {
    let fixture = fixture();
    let occupied = fixture
        .root
        .join(format!(".rk-{}-0.tmp", std::process::id()));
    fs::write(&occupied, b"orphan").unwrap();
    assert_eq!(
        splice(&fixture.root, name(), 0..3, OLD, NEW).unwrap(),
        Save::Committed
    );
    assert_eq!(fs::read(occupied).unwrap(), b"orphan");
    assert_eq!(fs::read_dir(&fixture.root).unwrap().count(), 2);
}

#[test]
fn precommit_errors_keep_original_and_remove_owned_temp() {
    for step in [SaveStep::Write, SaveStep::TempSync, SaveStep::Rename] {
        let fixture = fixture();
        let error = splice_with(&fixture.root, name(), 1..3, OLD, NEW, |next| {
            if next == step {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
            Ok(())
        })
        .unwrap_err();
        assert!(
            matches!(error, Error::Io(error) if error.kind() == io::ErrorKind::PermissionDenied),
            "{step:?}"
        );
        assert_eq!(read(&fixture.root, name()).unwrap(), OLD, "{step:?}");
        assert_eq!(fs::read_dir(&fixture.root).unwrap().count(), 1, "{step:?}");
    }
}

#[test]
fn recheck_rejects_changed_bytes_or_replaced_inode() {
    for replace_inode in [false, true] {
        let fixture = fixture();
        let note = fixture.root.join(name());
        let result = splice_with(&fixture.root, name(), 0..3, OLD, NEW, |step| {
            if step == SaveStep::TempSync {
                if replace_inode {
                    let incoming = fixture.scratch().join("incoming");
                    fs::write(&incoming, OLD)?;
                    fs::rename(incoming, &note)?;
                } else {
                    fs::write(&note, b"outside edit")?;
                }
            }
            Ok(())
        });
        assert!(matches!(result, Err(Error::Stale)));
        let expected: &[u8] = if replace_inode { OLD } else { b"outside edit" };
        assert_eq!(read(&fixture.root, name()).unwrap(), expected);
        assert_eq!(fs::read_dir(&fixture.root).unwrap().count(), 1);
    }
}

#[test]
fn ambiguous_rename_requires_reread() {
    for renamed in [false, true] {
        let fixture = fixture();
        let result = splice_with(&fixture.root, name(), 0..3, OLD, NEW, |step| {
            if step == SaveStep::Rename {
                if renamed {
                    let staged = fixture
                        .root
                        .join(format!(".rk-{}-0.tmp", std::process::id()));
                    fs::rename(staged, fixture.root.join(name()))?;
                }
                return Err(io::Error::other("simulated ambiguous rename"));
            }
            Ok(())
        });
        assert!(matches!(result, Err(Error::Unknown(_))));
        assert_eq!(
            read(&fixture.root, name()).unwrap(),
            if renamed { NEW } else { OLD }
        );
        assert_eq!(fs::read_dir(&fixture.root).unwrap().count(), 1);
    }
}

#[test]
fn parent_sync_error_reports_committed_and_releases_lock() {
    let fixture = fixture();
    let result = splice_with(&fixture.root, name(), 0..3, OLD, NEW, |step| {
        if step == SaveStep::ParentSync {
            return Err(io::Error::other("simulated parent sync failure"));
        }
        Ok(())
    });
    assert!(matches!(
        result,
        Err(Error::CommittedDurabilityUnconfirmed(_))
    ));
    assert_eq!(read(&fixture.root, name()).unwrap(), NEW);
    assert_eq!(fs::read_dir(&fixture.root).unwrap().count(), 1);
    assert_eq!(
        splice(&fixture.root, name(), 0..3, NEW, OLD).unwrap(),
        Save::Committed
    );
}

// Launch only this test in a separate process so a real kill releases its lock.
#[test]
#[ignore = "invoked by the process-kill tests"]
fn child_pauses_at_save_barrier() {
    let Some(scratch) = std::env::var_os("RK_TEST_BARRIER_DIRECTORY").map(PathBuf::from) else {
        return;
    };
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    if let Ok(phase) = std::env::var("RK_TEST_PUBLICATION_PHASE") {
        desktop_save::publication_tests::child(&scratch, &phase);
        return;
    }
    let after = std::env::var_os("RK_TEST_AFTER_RENAME").is_some();
    let barrier = if after {
        SaveStep::ParentSync
    } else {
        SaveStep::Rename
    };
    if std::env::var_os("RK_TEST_RECOVERY_PROOF").is_some() {
        single_note_recovery::pause_at_barrier(&scratch, barrier);
        return;
    }
    splice_with(&scratch.join("notebook"), name(), 0..3, OLD, NEW, |step| {
        pause_if_ready(&scratch, step, barrier)
    })
    .unwrap();
}

fn pause_if_ready(scratch: &Path, step: SaveStep, barrier: SaveStep) -> io::Result<()> {
    if step == barrier {
        return pause_worker(scratch);
    }
    Ok(())
}

pub(crate) fn pause_worker(scratch: &Path) -> io::Result<()> {
    File::create(scratch.join("ready"))?;
    loop {
        std::thread::park();
    }
}

struct Worker(Child);

impl Drop for Worker {
    fn drop(&mut self) {
        if matches!(self.0.try_wait(), Ok(None)) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

fn kill_worker(scratch: &Path, after: bool, recovery: bool, locked: impl FnOnce()) {
    kill_worker_with(
        scratch,
        |command| {
            if after {
                command.env("RK_TEST_AFTER_RENAME", "1");
            }
            if recovery {
                command.env("RK_TEST_RECOVERY_PROOF", "1");
            }
        },
        locked,
    );
}

pub(crate) fn kill_worker_with(
    scratch: &Path,
    configure: impl FnOnce(&mut Command),
    locked: impl FnOnce(),
) {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args([
            "--ignored",
            "--exact",
            "tests::child_pauses_at_save_barrier",
        ])
        .env("RK_TEST_BARRIER_DIRECTORY", scratch)
        .env_remove("RK_TEST_AFTER_RENAME")
        .env_remove("RK_TEST_RECOVERY_PROOF")
        .env_remove("RK_TEST_PUBLICATION_PHASE");
    configure(&mut command);
    let mut child = Worker(command.spawn().unwrap());
    let ready = scratch.join("ready");
    let deadline = Instant::now() + Duration::from_secs(10);
    while !ready.exists() {
        assert!(
            child.0.try_wait().unwrap().is_none(),
            "child exited before the barrier"
        );
        assert!(Instant::now() < deadline, "child did not reach the barrier");
        std::thread::sleep(Duration::from_millis(5));
    }
    locked();
    child.0.kill().unwrap();
    assert_eq!(child.0.wait().unwrap().signal(), Some(9));
}

fn kill_at_barrier(after: bool) {
    let fixture = fixture();
    kill_worker(fixture.scratch(), after, false, || {
        assert!(matches!(
            splice(&fixture.root, name(), 0..3, OLD, NEW),
            Err(Error::Busy)
        ));
    });

    let expected = if after { NEW } else { OLD };
    let entries = if after { 1 } else { 2 };
    assert_eq!(read(&fixture.root, name()).unwrap(), expected);
    assert_eq!(fs::read_dir(&fixture.root).unwrap().count(), entries);
    assert_eq!(
        splice(&fixture.root, name(), 0..3, expected, b"recovered").unwrap(),
        Save::Committed
    );
    assert_eq!(read(&fixture.root, name()).unwrap(), b"recovered");
    assert_eq!(fs::read_dir(&fixture.root).unwrap().count(), entries);
}

#[test]
fn kill_before_rename_recovers_old_bytes() {
    kill_at_barrier(false);
}

#[test]
fn kill_after_rename_recovers_new_bytes() {
    kill_at_barrier(true);
}
