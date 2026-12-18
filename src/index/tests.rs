use super::*;
use crate::fixture::{Fixture, inventory};
use std::os::unix::fs::symlink;

const OWNED: &[u8] = b"synthetic old image";
const REBUILT: &[u8] = b"synthetic new image";

fn owned(bytes: &[u8], _: &Binding) -> bool {
    bytes == OWNED
}

fn rebuild_synthetic(
    root: &Path,
    target: &Path,
    ownership: impl FnOnce(&[u8], &Binding) -> bool,
    prepare: impl FnOnce(&Snapshot, &Binding) -> Result<Vec<u8>, IndexError>,
) -> Result<(), IndexError> {
    rebuild_with(root, target, ownership, prepare, |_| Ok(()))
}

fn rebuild_fixture(fixture: &Fixture, target: &Path) -> Result<(), IndexError> {
    rebuild_synthetic(&fixture.root, target, owned, |_, _| Ok(REBUILT.to_vec()))
}

#[test]
fn scan_preserves_exact_bytes_and_publishes_a_private_external_file() {
    let fixture = Fixture::new();
    let path = fixture.scratch().join("cache");
    fs::write(fixture.root.join("空.md"), b"").unwrap();
    fs::write(fixture.root.join("a.md"), b"one\r\n\0two").unwrap();
    let before = inventory(&fixture.root);

    rebuild_synthetic(
        &fixture.root,
        &path,
        |_, _| unreachable!(),
        |notes, binding| {
            assert_eq!(
                notes.keys().map(String::as_str).collect::<Vec<_>>(),
                ["a.md", "空.md"]
            );
            assert_eq!(notes["a.md"].as_bytes(), b"one\r\n\0two");
            assert_eq!(notes["空.md"], "");
            let current = fs::metadata(&fixture.root).unwrap();
            assert_eq!(
                binding,
                &(fixture.root.clone(), current.dev(), current.ino())
            );
            Ok(OWNED.to_vec())
        },
    )
    .unwrap();

    let info = fs::symlink_metadata(&path).unwrap();
    assert_eq!(info.mode() & 0o777, 0o600);
    assert_eq!(info.nlink(), 1);
    rebuild_fixture(&fixture, &path).unwrap();
    assert_eq!(fs::read(path).unwrap(), REBUILT);
    assert_eq!(inventory(&fixture.root), before);
    assert_eq!(fs::read_dir(fixture.scratch()).unwrap().count(), 2);
}

#[test]
fn rejects_foreign_linked_and_special_targets_without_writes() {
    let fixture = Fixture::new();
    let target = fixture.scratch().join("cache");
    let unknown = fixture.scratch().join("unknown");
    fs::write(&unknown, b"foreign").unwrap();
    fs::write(&target, b"").unwrap();
    for contents in [b"".as_slice(), b"other data"] {
        fs::write(&target, contents).unwrap();
        let before = inventory(fixture.scratch());
        assert!(matches!(
            rebuild_fixture(&fixture, &target),
            Err(IndexError::Unusable)
        ));
        assert_eq!(inventory(fixture.scratch()), before);
    }
    fs::remove_file(&target).unwrap();

    assert!(
        std::process::Command::new("/usr/bin/mkfifo")
            .arg(&target)
            .status()
            .unwrap()
            .success()
    );
    assert!(matches!(
        rebuild_fixture(&fixture, &target),
        Err(IndexError::Filesystem(Error::Invalid(_)))
    ));
    assert!(fs::symlink_metadata(&target).is_ok());
    fs::remove_file(&target).unwrap();

    for link in [&unknown, &fixture.scratch().join("absent")] {
        symlink(link, &target).unwrap();
        let before = inventory(fixture.scratch());
        assert!(matches!(
            rebuild_fixture(&fixture, &target),
            Err(IndexError::Filesystem(Error::Invalid(_)))
        ));
        assert_eq!(inventory(fixture.scratch()), before);
        fs::remove_file(&target).unwrap();
    }
    fs::hard_link(&unknown, &target).unwrap();
    let before = inventory(fixture.scratch());
    assert!(matches!(
        rebuild_fixture(&fixture, &target),
        Err(IndexError::Filesystem(Error::Invalid(_)))
    ));
    assert_eq!(inventory(fixture.scratch()), before);
}

#[test]
fn refuses_notebook_cache_parents_aliases_and_sidecars() {
    let fixture = Fixture::new();
    let alias = fixture.scratch().join("alias");
    symlink(&fixture.root, &alias).unwrap();
    let descendant = fixture.root.join("nested");
    fs::create_dir(&descendant).unwrap();
    let original = inventory(fixture.scratch());

    for target in [
        PathBuf::from("cache"),
        fixture.scratch().join("./cache"),
        fixture.scratch().join(".RK-cache"),
        fixture.scratch().join("cache-WAL"),
        fixture.root.join("cache"),
        descendant.join("cache"),
        alias.join("cache"),
        fixture.root.join("missing/cache"),
    ] {
        assert!(matches!(
            rebuild_fixture(&fixture, &target),
            Err(IndexError::Filesystem(Error::Invalid(_) | Error::Io(_)))
        ));
        assert_eq!(inventory(fixture.scratch()), original);
    }
    let case_alias = fixture.scratch().join("NOTEBOOK");
    if case_alias.is_dir() {
        assert!(matches!(
            rebuild_fixture(&fixture, &case_alias.join("cache")),
            Err(IndexError::Filesystem(Error::Invalid(_)))
        ));
    }

    let target = fixture.scratch().join("cache");
    let sidecar = fixture.scratch().join("cache-wal");
    symlink("absent", &sidecar).unwrap();
    let before = inventory(fixture.scratch());
    assert!(matches!(
        rebuild_fixture(&fixture, &target),
        Err(IndexError::Unusable)
    ));
    assert_eq!(inventory(fixture.scratch()), before);
}

#[test]
fn preserves_last_good_on_incomplete_source_and_aborted_preparation() {
    let fixture = Fixture::new();
    let target = fixture.scratch().join("cache");
    fs::write(&target, OWNED).unwrap();
    let bad = fixture.root.join("bad\u{202e}.md");
    fs::write(&bad, b"source").unwrap();
    let before = inventory(fixture.scratch());
    let Err(IndexError::Incomplete(diagnostics)) = rebuild_fixture(&fixture, &target) else {
        panic!("expected incomplete inspection");
    };
    assert_eq!(diagnostics[0].path, Path::new("bad\u{202e}.md"));
    assert_eq!(inventory(fixture.scratch()), before);
    fs::remove_file(&bad).unwrap();
    let before = inventory(fixture.scratch());
    let result = rebuild_synthetic(&fixture.root, &target, owned, |_, _| {
        Err(io::Error::other("injected preparation error").into())
    });
    assert!(matches!(result, Err(IndexError::Filesystem(Error::Io(_)))));
    assert_eq!(inventory(fixture.scratch()), before);
}

#[test]
fn detects_source_change_and_preserves_last_good() {
    let fixture = Fixture::new();
    let target = fixture.scratch().join("cache");
    let note = fixture.root.join("note.md");
    fs::write(&note, b"without newline").unwrap();
    fs::write(&target, OWNED).unwrap();
    let result = rebuild_synthetic(&fixture.root, &target, owned, |_, _| {
        fs::write(&note, b"without newline\n").unwrap();
        Ok(REBUILT.to_vec())
    });
    assert!(matches!(result, Err(IndexError::Filesystem(Error::Stale))));
    assert_eq!(fs::read(target).unwrap(), OWNED);
    assert_eq!(fs::read_dir(fixture.scratch()).unwrap().count(), 2);
}

#[test]
fn scan_charges_paths_before_reads_and_stops_on_the_remaining_limit() {
    let fixture = Fixture::new();
    for name in ["one.md", "two.md", "end.md"] {
        fs::write(fixture.root.join(name), b"data").unwrap();
    }
    let notebook = Notebook::open(&fixture.root).unwrap();
    let before = inventory(fixture.scratch());
    let mut allowances = Vec::new();
    let result = snapshot_with(&notebook, 18, |path, remaining| {
        allowances.push(*remaining);
        notebook
            .snapshot_with_budget(&fixture.root.join(path), Some(remaining))
            .map(|(_, bytes)| bytes)
    });
    let Err(IndexError::Incomplete(diagnostics)) = result else {
        panic!("expected aggregate scan limit");
    };
    assert_eq!(allowances, [12, 2]);
    assert_eq!(diagnostics.len(), 1);
    assert!(matches!(
        diagnostics[0].error,
        Error::Invalid(INDEX_INPUT_LIMIT)
    ));
    assert_eq!(inventory(fixture.scratch()), before);
}

#[test]
fn an_observed_note_race_is_a_stale_result() {
    let fixture = Fixture::new();
    fs::write(fixture.root.join("note.md"), b"data").unwrap();
    let notebook = Notebook::open(&fixture.root).unwrap();
    let before = inventory(fixture.scratch());
    let result = snapshot_with(&notebook, MAX_SOURCE_BYTES, |_, _| Err(Error::Stale));
    assert!(matches!(result, Err(IndexError::Filesystem(Error::Stale))));
    assert_eq!(inventory(fixture.scratch()), before);
}

#[test]
fn refuses_destination_races_and_competing_writers() {
    let fixture = Fixture::new();
    let target = fixture.scratch().join("cache");
    let directory = File::open(fixture.scratch()).unwrap();
    let lock = DirectoryLock::acquire(&directory).unwrap();
    assert!(matches!(
        rebuild_fixture(&fixture, &target),
        Err(IndexError::Filesystem(Error::Busy))
    ));
    drop(lock);

    for existing in [false, true] {
        if existing {
            fs::write(&target, OWNED).unwrap();
        }
        let result = rebuild_synthetic(&fixture.root, &target, owned, |_, _| {
            if existing {
                fs::rename(&target, fixture.scratch().join("displaced")).unwrap();
            }
            fs::write(&target, b"foreign arrival").unwrap();
            Ok(REBUILT.to_vec())
        });
        assert!(matches!(result, Err(IndexError::Filesystem(Error::Stale))));
        assert_eq!(fs::read(&target).unwrap(), b"foreign arrival");
        fs::remove_file(&target).unwrap();
    }
    assert_eq!(fs::read_dir(fixture.scratch()).unwrap().count(), 2);
}

#[test]
fn detects_in_place_destination_changes_and_preserves_foreign_bytes() {
    let fixture = Fixture::new();
    let target = fixture.scratch().join("cache");
    fs::write(&target, OWNED).unwrap();
    let result = rebuild_synthetic(&fixture.root, &target, owned, |_, _| {
        fs::write(&target, b"new foreign bytes").unwrap();
        Ok(REBUILT.to_vec())
    });
    assert!(matches!(result, Err(IndexError::Filesystem(Error::Stale))));
    assert_eq!(fs::read(&target).unwrap(), b"new foreign bytes");
    assert_eq!(fs::read_dir(fixture.scratch()).unwrap().count(), 2);
}

#[test]
fn occupied_scratch_names_are_left_alone() {
    let fixture = Fixture::new();
    let target = fixture.scratch().join("cache");
    fs::write(&target, OWNED).unwrap();
    for attempt in 0..128 {
        let name = format!(".rk-{}-{attempt}.tmp", std::process::id());
        fs::write(fixture.scratch().join(name), b"existing").unwrap();
    }
    let before = inventory(fixture.scratch());
    assert!(matches!(
        rebuild_fixture(&fixture, &target),
        Err(IndexError::Filesystem(Error::Io(error)))
            if error.kind() == io::ErrorKind::AlreadyExists
    ));
    assert_eq!(inventory(fixture.scratch()), before);
}

#[test]
fn exclusive_rename_does_not_replace_a_last_instant_arrival() {
    let fixture = Fixture::new();
    let source = fixture.scratch().join("staged");
    let target = fixture.scratch().join("target");
    fs::write(&source, REBUILT).unwrap();
    fs::write(&target, b"foreign").unwrap();
    assert_eq!(
        rename_exclusive(&source, &target).unwrap_err().kind(),
        io::ErrorKind::AlreadyExists
    );
    assert_eq!(fs::read(&source).unwrap(), REBUILT);
    assert_eq!(fs::read(&target).unwrap(), b"foreign");
}

fn rebuild_checked(
    root: &Path,
    target: &Path,
    checkpoint: impl FnMut(SaveStep) -> io::Result<()>,
) -> Result<(), IndexError> {
    rebuild_with(
        root,
        target,
        |bytes, binding| image::decode(bytes, binding).is_ok(),
        image::build,
        checkpoint,
    )
}

#[test]
fn publication_faults_preserve_prior_or_report_commit_state() {
    for (step, simulated_commit) in [
        (SaveStep::Write, false),
        (SaveStep::TempSync, false),
        (SaveStep::Rename, false),
        (SaveStep::Rename, true),
        (SaveStep::ParentSync, true),
    ] {
        let fixture = Fixture::new();
        let target = fixture.scratch().join("cache");
        let note = fixture.root.join("note.md");
        fs::write(&note, "old").unwrap();
        rebuild(&fixture.root, &target).unwrap();
        let original = fs::read(&target).unwrap();
        fs::write(&note, "new").unwrap();
        let notebook = inventory(&fixture.root);
        let error = rebuild_checked(&fixture.root, &target, |at| {
            if at == step {
                if at == SaveStep::Rename && simulated_commit {
                    let stage = fixture
                        .scratch()
                        .join(format!(".rk-{}-0.tmp", std::process::id()));
                    fs::rename(stage, &target)?;
                }
                return Err(io::Error::other("injected failure"));
            }
            Ok(())
        })
        .unwrap_err();
        match step {
            SaveStep::Stage => unreachable!("only pinned saves use this checkpoint"),
            SaveStep::Write | SaveStep::TempSync => {
                assert!(matches!(error, IndexError::Filesystem(Error::Io(_))))
            }
            SaveStep::Rename => assert!(matches!(error, IndexError::Filesystem(Error::Unknown(_)))),
            SaveStep::ParentSync => assert!(matches!(
                error,
                IndexError::Filesystem(Error::CommittedDurabilityUnconfirmed(_))
            )),
        }
        assert_eq!(fs::read(&target).unwrap() == original, !simulated_commit);
        assert_eq!(
            verify(&fixture.root, &target).unwrap(),
            if simulated_commit {
                Freshness::Current
            } else {
                Freshness::Stale
            }
        );
        assert_eq!(inventory(&fixture.root), notebook);
        assert_eq!(fs::read_dir(fixture.scratch()).unwrap().count(), 2);
    }
}

#[test]
#[ignore = "invoked by cache process-kill test"]
fn child_pauses_at_cache_barrier() {
    let Some(scratch) = std::env::var_os("RK_TEST_CACHE_BARRIER_DIRECTORY").map(PathBuf::from)
    else {
        return;
    };
    let barrier = if std::env::var_os("RK_TEST_CACHE_AFTER_RENAME").is_some() {
        SaveStep::ParentSync
    } else {
        SaveStep::Rename
    };
    rebuild_checked(&scratch.join("notebook"), &scratch.join("cache"), |at| {
        if at == barrier {
            File::create(scratch.join("ready"))?;
            loop {
                std::thread::park();
            }
        }
        Ok(())
    })
    .unwrap();
}

#[test]
fn process_kill_leaves_complete_generation_and_recovers_lock() {
    use std::process::Command;
    use std::time::{Duration, Instant};

    for after in [false, true] {
        let fixture = Fixture::new();
        let target = fixture.scratch().join("cache");
        rebuild(&fixture.root, &target).unwrap();
        let original = fs::read(&target).unwrap();
        fs::write(fixture.root.join("note.md"), "new note").unwrap();
        let ready = fixture.scratch().join("ready");
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .args([
                "--ignored",
                "--exact",
                "index::tests::child_pauses_at_cache_barrier",
            ])
            .env("RK_TEST_CACHE_BARRIER_DIRECTORY", fixture.scratch())
            .env_remove("RK_TEST_CACHE_AFTER_RENAME");
        if after {
            command.env("RK_TEST_CACHE_AFTER_RENAME", "1");
        }
        let mut child = command.spawn().unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        while !ready.exists() && Instant::now() < deadline && child.try_wait().unwrap().is_none() {
            std::thread::sleep(Duration::from_millis(5));
        }
        let busy = rebuild(&fixture.root, &target);
        let killed = child.kill();
        let status = child.wait().unwrap();
        assert!(
            ready.exists(),
            "child failed to reach its publication barrier"
        );
        killed.unwrap();
        assert!(!status.success());
        assert!(matches!(busy, Err(IndexError::Filesystem(Error::Busy))));
        assert_eq!(fs::read(&target).unwrap() == original, !after);
        let staged = fixture.scratch().join(format!(".rk-{}-0.tmp", child.id()));
        assert_eq!(staged.exists(), !after);
        let orphan = fs::read(&staged).ok();
        assert_eq!(
            verify(&fixture.root, &target).unwrap(),
            if after {
                Freshness::Current
            } else {
                Freshness::Stale
            }
        );
        rebuild(&fixture.root, &target).unwrap();
        assert_eq!(fs::read(&staged).ok(), orphan);
        assert_eq!(verify(&fixture.root, &target).unwrap(), Freshness::Current);
    }
}
