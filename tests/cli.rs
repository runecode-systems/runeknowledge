mod common;
#[path = "cli/search.rs"]
mod search;

use common::Fixture;
use std::ffi::OsStr;
use std::fs;
use std::io::Write;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::Path;
use std::process::{Child, Command, Output, Stdio};

fn rkn() -> Command {
    Command::new(env!("CARGO_BIN_EXE_rkn"))
}

fn read(root: &Path, name: impl AsRef<OsStr>, cwd: &Path) -> Output {
    rkn()
        .args(["read"])
        .arg(root)
        .arg(name)
        .current_dir(cwd)
        .output()
        .unwrap()
}

fn list(root: &Path, cwd: &Path) -> Output {
    rkn()
        .arg("list")
        .arg(root)
        .current_dir(cwd)
        .output()
        .unwrap()
}

fn resolve(fixture: &Fixture, id: impl AsRef<OsStr>) -> Output {
    rkn()
        .arg("resolve")
        .arg(&fixture.root)
        .arg(id)
        .current_dir(fixture.scratch())
        .output()
        .unwrap()
}

fn splice_child(root: &Path, cwd: &Path, name: &str, fields: [&str; 3]) -> Child {
    rkn()
        .arg("splice")
        .arg(root)
        .arg(name)
        .args(fields)
        .current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

fn send(child: &mut Child, bytes: &[u8]) {
    child.stdin.take().unwrap().write_all(bytes).unwrap();
}

fn splice(fixture: &Fixture, fields: [&str; 3], bytes: &[u8]) -> Output {
    let mut child = splice_child(&fixture.root, fixture.scratch(), "note.md", fields);
    send(&mut child, bytes);
    child.wait_with_output().unwrap()
}

#[test]
fn read_is_exact_and_splice_preserves_bytes_outside_the_edit() {
    let fixture = Fixture::new();
    let note = fixture.root.join("note.md");
    let base = "\u{feff}Aé\r\nB  \r\n";
    fs::write(&note, base).unwrap();
    fs::write(fixture.root.join(".rk-orphan.tmp"), b"partial").unwrap();
    let before = fs::metadata(&note).unwrap();
    let directory_before = fs::metadata(&fixture.root).unwrap();
    let output = read(&fixture.root, "note.md", fixture.scratch());
    assert!(output.status.success(), "{output:?}");
    assert_eq!(output.stdout, base.as_bytes());
    assert_eq!(fs::metadata(&note).unwrap().ino(), before.ino());
    assert_eq!(
        fs::metadata(&fixture.root).unwrap().modified().unwrap(),
        directory_before.modified().unwrap()
    );
    assert_eq!(fs::read_dir(&fixture.root).unwrap().count(), 2);
    assert_eq!(
        fs::read(fixture.root.join(".rk-orphan.tmp")).unwrap(),
        b"partial"
    );

    let input = format!("{base}雪");
    let output = splice(
        &fixture,
        ["4", "6", &base.len().to_string()],
        input.as_bytes(),
    );
    assert!(output.status.success(), "{output:?}");
    assert!(output.stdout.is_empty());
    assert_eq!(
        read(&fixture.root, "note.md", fixture.scratch()).stdout,
        "\u{feff}A雪\r\nB  \r\n".as_bytes()
    );
    assert_eq!(fs::read_dir(&fixture.root).unwrap().count(), 2);
}

#[test]
fn direct_control_character_filename_can_be_read_and_spliced_but_is_skipped_by_list() {
    let fixture = Fixture::new();
    let name = "line\nbreak.md";
    fs::write(fixture.root.join(name), b"old\r\n").unwrap();
    fs::write(fixture.root.join("ok.md"), b"ok").unwrap();

    let output = read(&fixture.root, name, fixture.scratch());
    assert!(output.status.success(), "{output:?}");
    assert_eq!(output.stdout, b"old\r\n");

    let mut child = splice_child(&fixture.root, fixture.scratch(), name, ["0", "3", "5"]);
    send(&mut child, b"old\r\nnew");
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "{output:?}");

    let output = read(&fixture.root, name, fixture.scratch());
    assert!(output.status.success(), "{output:?}");
    assert_eq!(output.stdout, b"new\r\n");

    let output = list(&fixture.root, fixture.scratch());
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert_eq!(output.stdout, b"ok.md\n");
    assert_eq!(
        output.stderr,
        b"rkn: \"line\\nbreak.md\": expected an unambiguous relative path\n"
    );
}

#[test]
fn accepts_empty_inputs_and_preserves_absence_of_final_newline() {
    let fixture = Fixture::new();
    fs::write(fixture.root.join("note.md"), b"").unwrap();
    let insertion = splice(&fixture, ["0", "0", "0"], b"word");
    assert!(insertion.status.success(), "{insertion:?}");
    let output = read(&fixture.root, "note.md", fixture.scratch());
    assert!(output.status.success(), "{output:?}");
    assert_eq!(output.stdout, b"word");

    let deletion = splice(&fixture, ["0", "4", "4"], b"word");
    assert!(deletion.status.success(), "{deletion:?}");
    let output = read(&fixture.root, "note.md", fixture.scratch());
    assert!(output.status.success(), "{output:?}");
    assert!(output.stdout.is_empty());
}

#[test]
fn rejects_malformed_inputs_and_stale_full_snapshot() {
    let fixture = Fixture::new();
    let note = fixture.root.join("note.md");
    fs::write(&note, "éa").unwrap();

    for (fields, bytes) in [
        (["0", "2", "4"], b"abc".as_slice()),
        (["0", "2", "3"], b"\xffabX"),
        (["0", "2", "3"], b"\xc3\xa9a\xff"),
        (["1", "2", "3"], "éaX".as_bytes()),
        (["0", "1", "3"], "éaX".as_bytes()),
        (["2", "0", "3"], "éaX".as_bytes()),
        (["0", "4", "3"], "éaX".as_bytes()),
        (["-1", "2", "3"], "éaX".as_bytes()),
    ] {
        let output = splice(&fixture, fields, bytes);
        assert_eq!(output.status.code(), Some(2), "{fields:?}: {output:?}");
    }

    // The replaced range matches, but the unchanged suffix in the caller's base is stale.
    let output = splice(&fixture, ["0", "2", "3"], "ébX".as_bytes());
    assert_eq!(output.status.code(), Some(4), "{output:?}");
    assert_eq!(fs::read(&note).unwrap(), "éa".as_bytes());
    assert_eq!(fs::read_dir(&fixture.root).unwrap().count(), 1);

    fs::write(&note, b"\xff").unwrap();
    let output = read(&fixture.root, "note.md", fixture.scratch());
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert!(output.stdout.is_empty());
}

#[test]
fn rejects_invalid_root_and_target_paths() {
    let fixture = Fixture::new();
    let note = fixture.root.join("note.md");
    fs::write(&note, b"old").unwrap();
    for root in [
        Path::new("notebook").to_owned(),
        fixture.root.join("."),
        fixture.root.join("../notebook"),
        fixture.scratch().join("./notebook"),
        note.clone(),
    ] {
        assert_eq!(
            read(&root, "note.md", fixture.scratch()).status.code(),
            Some(2),
            "{root:?}"
        );
    }

    let alias = fixture.scratch().join("alias");
    symlink(fixture.scratch(), &alias).unwrap();
    let linked_root = fixture.scratch().join("linked-root");
    symlink(&fixture.root, &linked_root).unwrap();
    for root in [alias.join("notebook"), linked_root.join("")] {
        assert_eq!(
            read(&root, "note.md", fixture.scratch()).status.code(),
            Some(2),
            "{root:?}"
        );
    }

    fs::create_dir(fixture.root.join("folder.md")).unwrap();
    symlink(&note, fixture.root.join("symlink.md")).unwrap();
    for name in [
        "",
        "..",
        "note.txt",
        "../note.md",
        "./note.md",
        "/note.md",
        "note.md/",
        "a\\note.md",
        "folder.md",
        "symlink.md",
    ] {
        assert_eq!(
            read(&fixture.root, name, fixture.scratch()).status.code(),
            Some(2),
            "{name:?}"
        );
    }
    assert_eq!(
        read(&fixture.root, "missing.md", fixture.scratch())
            .status
            .code(),
        Some(5)
    );
    assert_eq!(
        read(
            &fixture.scratch().join("missing"),
            "note.md",
            fixture.scratch()
        )
        .status
        .code(),
        Some(5)
    );

    fs::hard_link(&note, fixture.root.join("hard.md")).unwrap();
    assert_eq!(
        read(&fixture.root, "note.md", fixture.scratch())
            .status
            .code(),
        Some(2)
    );
    assert_eq!(
        splice(&fixture, ["0", "3", "3"], b"oldnew").status.code(),
        Some(2)
    );
    assert_eq!(fs::read(note).unwrap(), b"old");
}

#[test]
fn competing_processes_have_one_winner() {
    let fixture = Fixture::new();
    fs::write(fixture.root.join("note.md"), b"old").unwrap();
    let mut first = splice_child(&fixture.root, fixture.scratch(), "note.md", ["0", "3", "3"]);
    let mut second = splice_child(&fixture.root, fixture.scratch(), "note.md", ["0", "3", "3"]);
    send(&mut first, b"oldfirst");
    send(&mut second, b"oldsecond");
    let first = first.wait_with_output().unwrap();
    let second = second.wait_with_output().unwrap();
    let (winner, loser) = match (first.status.code(), second.status.code()) {
        (Some(0), code) => (b"first".as_slice(), code),
        (code, Some(0)) => (b"second".as_slice(), code),
        _ => panic!("expected one winner: {first:?}, {second:?}"),
    };
    assert!(matches!(loser, Some(3 | 4)), "{first:?}, {second:?}");
    assert_eq!(
        read(&fixture.root, "note.md", fixture.scratch()).stdout,
        winner
    );
    assert_eq!(fs::read_dir(&fixture.root).unwrap().count(), 1);
}

#[test]
fn lists_example_notebook_and_reads_every_path_byte_exactly() {
    let fixture = Fixture::new();
    let examples =
        fs::canonicalize(Path::new(env!("CARGO_MANIFEST_DIR")).join("examples")).unwrap();
    let expected = "Inbox.md\nProjects/Atlas/Decisions.md\nProjects/Atlas/Meeting notes.md\nProjects/Atlas/種.md\n";
    let output = list(&examples, fixture.scratch());
    assert!(output.status.success(), "{output:?}");
    assert_eq!(output.stdout, expected.as_bytes());
    assert!(output.stderr.is_empty());
    for name in str::from_utf8(&output.stdout).unwrap().lines() {
        let output = read(&examples, name, fixture.scratch());
        assert!(output.status.success(), "{output:?}");
        assert_eq!(
            output.stdout,
            fs::read(examples.join(name)).unwrap(),
            "{name}"
        );
        assert!(output.stderr.is_empty());
    }
}

#[test]
fn listing_is_global_and_read_only_across_creation_orders_and_working_directories() {
    let paths = [
        "Alpha.md",
        "Projects.md",
        "Projects/Atlas/雪 notes.md",
        "z.md",
    ];
    let expected = paths.join("\n") + "\n";
    for order in [[0, 1, 2, 3], [3, 2, 1, 0]] {
        let fixture = Fixture::new();
        for index in order {
            let path = fixture.root.join(paths[index]);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, b"\xef\xbb\xbfcontent\r\n").unwrap();
        }
        fs::write(fixture.root.join(".rk-orphan.tmp"), b"partial").unwrap();
        fs::write(fixture.root.join("other.txt"), b"\xff").unwrap();

        let before = inventory(&fixture.root);
        for cwd in [&fixture.root, fixture.scratch()] {
            let output = list(&fixture.root, cwd);
            assert!(output.status.success(), "{output:?}");
            assert_eq!(output.stdout, expected.as_bytes());
            assert!(output.stderr.is_empty());
            let output = read(&fixture.root, paths[2], cwd);
            assert!(output.status.success(), "{output:?}");
            assert_eq!(output.stdout, b"\xef\xbb\xbfcontent\r\n");
        }
        assert_eq!(inventory(&fixture.root), before);
    }
}

#[derive(Debug, PartialEq, Eq)]
struct EntryState {
    path: std::path::PathBuf,
    inode: u64,
    mode: u32,
    links: u64,
    modified: (i64, i64),
    changed: (i64, i64),
    bytes: Vec<u8>,
}

fn inventory(root: &Path) -> Vec<EntryState> {
    let mut paths = vec![root.to_owned()];
    let mut states = Vec::new();
    while let Some(path) = paths.pop() {
        let metadata = fs::symlink_metadata(&path).unwrap();
        let bytes = if metadata.is_dir() {
            paths.extend(
                fs::read_dir(&path)
                    .unwrap()
                    .map(|entry| entry.unwrap().path()),
            );
            Vec::new()
        } else {
            fs::read(&path).unwrap()
        };
        states.push(EntryState {
            path,
            inode: metadata.ino(),
            mode: metadata.mode(),
            links: metadata.nlink(),
            modified: (metadata.mtime(), metadata.mtime_nsec()),
            changed: (metadata.ctime(), metadata.ctime_nsec()),
            bytes,
        });
    }
    states.sort_by(|a, b| a.path.cmp(&b.path));
    states
}

#[test]
fn lists_valid_siblings_and_diagnoses_unsafe_or_invalid_entries() {
    let fixture = Fixture::new();
    let outside = fixture.scratch().join("outside");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("secret.md"), b"external secret").unwrap();
    fs::write(fixture.root.join("ok.md"), b"ok").unwrap();
    fs::create_dir(fixture.root.join("sub")).unwrap();
    fs::write(fixture.root.join("sub/also.md"), b"also ok").unwrap();
    symlink(&outside, fixture.root.join("external")).unwrap();
    symlink("sub", fixture.root.join("internal")).unwrap();
    symlink("ok.md", fixture.root.join("linked.md")).unwrap();
    symlink("missing", fixture.root.join("dangling.txt")).unwrap();
    fs::hard_link(outside.join("secret.md"), fixture.root.join("hard.md")).unwrap();
    fs::write(fixture.root.join("invalid.md"), b"\xff").unwrap();
    fs::write(fixture.root.join("line\nbreak.md"), b"valid content").unwrap();
    fs::write(fixture.root.join("back\\slash.md"), b"valid content").unwrap();
    fs::create_dir(fixture.root.join("ambiguous\tparent")).unwrap();
    fs::write(
        fixture.root.join("ambiguous\tparent/child.md"),
        b"valid content",
    )
    .unwrap();
    assert!(
        Command::new("mkfifo")
            .arg(fixture.root.join("pipe.md"))
            .status()
            .unwrap()
            .success()
    );
    let invalid_name = fixture.root.join(OsStr::from_bytes(b"bad-\xff.md"));
    let has_invalid_name = match fs::write(&invalid_name, b"valid content") {
        Ok(()) => true,
        // APFS or its sandbox may reject the filename before it can be listed.
        Err(error)
            if cfg!(target_os = "macos")
                && (error.raw_os_error() == Some(92)
                    || error.kind() == std::io::ErrorKind::PermissionDenied) =>
        {
            false
        }
        Err(error) => panic!("could not create invalid filename: {error}"),
    };

    let output = list(&fixture.root, fixture.scratch());
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert_eq!(output.stdout, b"ok.md\nsub/also.md\n");
    let stderr = str::from_utf8(&output.stderr).unwrap();
    let diagnostics = [
        ("\"external\"", "symbolic link"),
        ("\"internal\"", "symbolic link"),
        ("\"linked.md\"", "symbolic link"),
        ("\"dangling.txt\"", "symbolic link"),
        ("\"hard.md\"", "one link"),
        ("\"invalid.md\"", "UTF-8"),
        (r#""line\nbreak.md""#, "relative path"),
        (r#""back\\slash.md""#, "relative path"),
        (r#""ambiguous\tparent""#, "relative path"),
        ("\"pipe.md\"", "regular file"),
    ];
    assert_eq!(
        stderr.lines().count(),
        diagnostics.len() + usize::from(has_invalid_name),
        "{stderr}"
    );
    for (name, reason) in diagnostics {
        assert!(
            stderr
                .lines()
                .any(|line| line.contains(name) && line.contains(reason)),
            "{stderr}"
        );
    }
    if has_invalid_name {
        assert!(
            stderr
                .lines()
                .any(|line| line.contains("bad-") && line.contains("UTF-8")),
            "{stderr}"
        );
    }
    assert!(!stderr.contains("external secret"));
    for name in [
        "external/secret.md",
        "internal/also.md",
        "linked.md",
        "hard.md",
        "invalid.md",
    ] {
        let output = read(&fixture.root, name, fixture.scratch());
        assert_eq!(output.status.code(), Some(2), "{name}: {output:?}");
        assert!(output.stdout.is_empty());
    }
}

#[test]
fn unreadable_notes_and_subdirectories_leave_valid_siblings_listed() {
    let fixture = Fixture::new();
    let note = fixture.root.join("locked.md");
    let dir = fixture.root.join("locked-dir");
    fs::write(fixture.root.join("ok.md"), b"ok").unwrap();
    fs::write(&note, b"private content").unwrap();
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("hidden.md"), b"private content").unwrap();
    for path in [&note, &dir] {
        fs::set_permissions(path, fs::Permissions::from_mode(0o000)).unwrap();
    }

    let can_open_note = fs::File::open(&note).is_ok();
    let can_enumerate_dir = fs::read_dir(&dir).is_ok();
    let output = list(&fixture.root, fixture.scratch());
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();

    // A privileged test runner can read mode-000 entries.
    if can_open_note && can_enumerate_dir {
        assert!(output.status.success(), "{output:?}");
        assert_eq!(output.stdout, b"locked-dir/hidden.md\nlocked.md\nok.md\n");
        return;
    }
    assert!(!can_open_note && !can_enumerate_dir);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert_eq!(output.stdout, b"ok.md\n");
    let stderr = str::from_utf8(&output.stderr).unwrap();
    for path in ["\"locked.md\"", "\"locked-dir\""] {
        assert!(
            stderr
                .lines()
                .any(|line| line.contains(path) && line.contains("Permission denied")),
            "{stderr}"
        );
    }
    assert!(!stderr.contains("private content"));
}

#[test]
fn validates_list_arguments_and_roots_and_keeps_splice_direct_child_only() {
    let fixture = Fixture::new();
    let output = list(&fixture.root, fixture.scratch());
    assert!(output.status.success(), "{output:?}");
    assert!(output.stdout.is_empty() && output.stderr.is_empty());

    for args in [
        vec![OsStr::new("list")],
        vec![
            OsStr::new("list"),
            fixture.root.as_os_str(),
            OsStr::new("extra"),
        ],
    ] {
        let output = rkn().args(args).output().unwrap();
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        assert!(output.stdout.is_empty());
        assert!(str::from_utf8(&output.stderr).unwrap().contains("usage"));
    }

    let alias = fixture.scratch().join("alias");
    symlink(fixture.scratch(), &alias).unwrap();
    let linked_root = fixture.scratch().join("linked-root");
    symlink(&fixture.root, &linked_root).unwrap();
    fs::write(fixture.root.join("plain.txt"), b"file").unwrap();
    for (root, status) in [
        (Path::new("notebook").to_owned(), 2),
        (fixture.root.join("."), 2),
        (fixture.root.join("../notebook"), 2),
        (linked_root, 2),
        (alias.join("notebook"), 2),
        (fixture.root.join("plain.txt"), 2),
        (fixture.scratch().join("absent"), 5),
    ] {
        let output = list(&root, fixture.scratch());
        assert_eq!(output.status.code(), Some(status), "{root:?}: {output:?}");
        assert!(output.stdout.is_empty());
        assert!(!output.stderr.is_empty());
    }

    let nested = "sub/note.md";
    fs::create_dir(fixture.root.join("sub")).unwrap();
    fs::write(fixture.root.join(nested), b"old").unwrap();
    for name in [
        OsStr::new("sub//note.md"),
        OsStr::new("sub/./note.md"),
        OsStr::new("sub/../note.md"),
        OsStr::new("sub/note.md/"),
        OsStr::new("sub/line\nbreak.md"),
        OsStr::from_bytes(b"sub/\xff.md"),
    ] {
        let output = read(&fixture.root, name, fixture.scratch());
        assert_eq!(output.status.code(), Some(2), "{name:?}: {output:?}");
        assert!(output.stdout.is_empty());
    }

    let before = inventory(&fixture.root);
    let mut child = rkn()
        .arg("splice")
        .arg(&fixture.root)
        .args([nested, "0", "3", "3"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    send(&mut child, b"oldnew");
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert!(output.stdout.is_empty());
    assert!(
        str::from_utf8(&output.stderr)
            .unwrap()
            .contains("direct .md filename")
    );
    assert_eq!(inventory(&fixture.root), before);
}

#[test]
fn listing_reports_fatal_stdout_errors() {
    let fixture = Fixture::new();
    let note = fixture.root.join("note.md");
    fs::write(&note, b"readable").unwrap();
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    for stdout in [
        Stdio::from(writer),
        Stdio::from(fs::File::open(&note).unwrap()),
    ] {
        let output = rkn()
            .arg("list")
            .arg(&fixture.root)
            .stdout(stdout)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(5), "{output:?}");
        assert!(!output.stderr.is_empty());
    }
}

#[test]
fn resolves_example_id_to_byte_exact_read_path() {
    let fixture = Fixture::new();
    let examples =
        fs::canonicalize(Path::new(env!("CARGO_MANIFEST_DIR")).join("examples")).unwrap();
    let before = inventory(&examples);
    let output = rkn()
        .arg("resolve")
        .arg(&examples)
        .arg("n42")
        .current_dir(fixture.scratch())
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty());
    assert_eq!(output.stdout, b"Projects/Atlas/Meeting notes.md\n");
    let path = str::from_utf8(&output.stdout)
        .unwrap()
        .strip_suffix('\n')
        .unwrap();
    let output = read(&examples, path, fixture.scratch());
    assert!(output.status.success(), "{output:?}");
    assert_eq!(output.stdout, fs::read(examples.join(path)).unwrap());
    assert_eq!(inventory(&examples), before);
}

#[test]
fn resolves_after_external_rename_without_writes() {
    let fixture = Fixture::new();
    let old = "Atlas old";
    let new = "Archive/雪 notes";
    for dir in [old, new] {
        fs::create_dir_all(fixture.root.join(dir)).unwrap();
    }
    let old = format!("{old}/Original.md");
    let new = format!("{new}/Renamed.md");
    let bytes = b"\xef\xbb\xbf---\r\nid: N42-a_b\r\ntype: setup meeting\r\n---\r\nold body\r\n";
    fs::write(fixture.root.join(&old), bytes).unwrap();
    for path in [&old, &new] {
        if path == &new {
            fs::rename(fixture.root.join(&old), fixture.root.join(&new)).unwrap();
        }
        let before = inventory(&fixture.root);
        let output = resolve(&fixture, "N42-a_b");
        assert!(output.status.success(), "{output:?}");
        assert_eq!(output.stdout, format!("{path}\n").as_bytes());
        assert!(output.stderr.is_empty());
        assert_eq!(inventory(&fixture.root), before);
    }
    let output = resolve(&fixture, "n42-a_b");
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(output.stdout.is_empty());
    assert!(
        str::from_utf8(&output.stderr)
            .unwrap()
            .contains("was not found")
    );
}

#[test]
fn reports_all_duplicate_paths_in_byte_order_without_writes() {
    let paths = ["a.md", "sub/Copy name.md", "雪.md"];
    for order in [[0, 1, 2], [2, 1, 0]] {
        let fixture = Fixture::new();
        fs::create_dir(fixture.root.join("sub")).unwrap();
        let source = fixture.root.join(paths[order[0]]);
        fs::write(&source, b"---\nid: n42\n---\n").unwrap();
        for index in &order[1..] {
            fs::copy(&source, fixture.root.join(paths[*index])).unwrap();
        }
        let before = inventory(&fixture.root);
        let output = resolve(&fixture, "n42");
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        assert!(output.stdout.is_empty());
        assert_eq!(
            str::from_utf8(&output.stderr).unwrap(),
            "rkn: duplicate note ID \"n42\"\nrkn: \"a.md\"\nrkn: \"sub/Copy name.md\"\nrkn: \"雪.md\"\n"
        );
        assert_eq!(inventory(&fixture.root), before);
    }
}

#[test]
fn incomplete_resolution_withholds_matches_and_absence() {
    let fixture = Fixture::new();
    fs::write(fixture.root.join("match.md"), b"---\nid: n42\n---\n").unwrap();
    fs::write(fixture.root.join("encoding.md"), b"\xff").unwrap();
    fs::write(
        fixture.root.join("metadata.md"),
        b"---\nid: n42\n'id': another\n---\n",
    )
    .unwrap();
    let outside = fixture.scratch().join("outside.md");
    fs::write(&outside, b"---\nid: n42\n---\nprivate content\n").unwrap();
    symlink(&outside, fixture.root.join("unsafe.md")).unwrap();

    let before = inventory(&fixture.root);
    for id in ["n42", "absent"] {
        let output = resolve(&fixture, id);
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        assert!(output.stdout.is_empty());
        let stderr = str::from_utf8(&output.stderr).unwrap();
        assert!(stderr.starts_with("rkn: incomplete Notebook inspection\n"));
        for (path, reason) in [
            ("encoding.md", "UTF-8"),
            ("metadata.md", "frontmatter"),
            ("unsafe.md", "symbolic link"),
        ] {
            assert!(
                stderr
                    .lines()
                    .any(|line| line.contains(path) && line.contains(reason)),
                "{stderr}"
            );
        }
        for undisclosed in [
            "was not found",
            "duplicate note",
            "match.md",
            "outside.md",
            "private content",
        ] {
            assert!(!stderr.contains(undisclosed), "{stderr}");
        }
    }
    assert_eq!(inventory(&fixture.root), before);
}

#[test]
fn denied_entries_prevent_resolution_when_permissions_are_enforced() {
    let fixture = Fixture::new();
    let note = fixture.root.join("locked.md");
    let dir = fixture.root.join("locked-dir");
    fs::write(fixture.root.join("match.md"), b"---\nid: n42\n---\n").unwrap();
    fs::write(&note, b"private content").unwrap();
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("hidden.md"), b"private content").unwrap();
    for path in [&note, &dir] {
        fs::set_permissions(path, fs::Permissions::from_mode(0o000)).unwrap();
    }

    let can_open = fs::File::open(&note).is_ok();
    let can_enumerate = fs::read_dir(&dir).is_ok();
    let output = resolve(&fixture, "n42");
    fs::set_permissions(&note, fs::Permissions::from_mode(0o600)).unwrap();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();

    if can_open && can_enumerate {
        eprintln!("mode-000 denial unavailable to this test runner");
        assert!(output.status.success(), "{output:?}");
        return;
    }
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(output.stdout.is_empty());
    let stderr = str::from_utf8(&output.stderr).unwrap();
    for (path, accessible) in [("locked.md", can_open), ("locked-dir", can_enumerate)] {
        if !accessible {
            assert!(
                stderr
                    .lines()
                    .any(|line| line.contains(path) && line.contains("Permission denied")),
                "{stderr}"
            );
        }
    }
    assert!(!stderr.contains("private content"));
}

#[test]
fn frontmatter_ignores_body_and_accepts_idless_headers() {
    let fixture = Fixture::new();
    for (name, contents) in [
        ("empty.md", ""),
        ("legacy.md", "# Note\nid: n42\n---\nid: n42\n---\n"),
        ("snippet.md", "```yaml\n---\nid: n42\n---\n```\n"),
        ("idless.md", "---\ntype: meeting notes\n\n---\n"),
        ("no-id.md", "---\n---"),
    ] {
        fs::write(fixture.root.join(name), contents).unwrap();
    }
    fs::write(fixture.root.join("skip.txt"), b"---\nid: n42\n---\n").unwrap();
    let output = resolve(&fixture, "n42");
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(output.stdout.is_empty());
    assert!(
        str::from_utf8(&output.stderr)
            .unwrap()
            .contains("was not found")
    );

    fs::write(fixture.root.join("only.md"), b"---\nid:  n42  \n---").unwrap();
    let output = resolve(&fixture, "n42");
    assert!(output.status.success(), "{output:?}");
    assert_eq!(output.stdout, b"only.md\n");
    assert!(output.stderr.is_empty());
}

#[test]
fn rejects_unsupported_frontmatter_without_affecting_list_read_or_splice() {
    let fixture = Fixture::new();
    let note = fixture.root.join("note.md");
    for contents in [
        "---\nid: n42\nid: n42\n---\n",
        "---\nid: n42\nid: other\n---\n",
        "---\nid: \n---\n",
        "---\nid:n42\n---\n",
        "---\nid: n42/other\n---\n",
        "---\nid: n42 # comment\n---\n",
        "---\nid: 雪\n---\n",
        "---\nid: 'n42'\n---\n",
        "---\n\"id\": n42\n---\n",
        "---\nID: n42\n---\n",
        "---\nid : n42\n---\n",
        "---\nmeta: nested\n  id: n42\n---\n",
        "---\nid: n42\ntags: [meeting]\n---\n",
        "---\n<<: *mapping\n---\n",
        "---\ntype: |\n  meeting\n---\n",
        "--- \nid: n42\n---\n",
        "---\nid: n42\n",
        "---\nid: n42\n...\n",
        "---\nid: n42\n--- \n",
    ] {
        fs::write(&note, contents).unwrap();
        let before = inventory(&fixture.root);
        let output = resolve(&fixture, "n42");
        assert_eq!(output.status.code(), Some(1), "{contents:?}: {output:?}");
        assert!(output.stdout.is_empty());
        assert!(
            str::from_utf8(&output.stderr)
                .unwrap()
                .contains("frontmatter")
        );
        assert_eq!(inventory(&fixture.root), before);

        let output = list(&fixture.root, fixture.scratch());
        assert!(output.status.success(), "{output:?}");
        assert_eq!(output.stdout, b"note.md\n");
        assert_eq!(
            read(&fixture.root, "note.md", fixture.scratch()).stdout,
            contents.as_bytes()
        );
    }
    let base = fs::read(&note).unwrap();
    let args = ["0", "3", &base.len().to_string()];
    let payload = [base.as_slice(), b"new"].concat();
    let output = splice(&fixture, args, &payload);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(fs::read(note).unwrap(), [b"new", &base[3..]].concat());
}

#[test]
fn bounds_id_and_header_and_validates_arguments_and_roots() {
    let fixture = Fixture::new();
    let id = "a".repeat(128);
    let note = fixture.root.join("note.md");
    let mut header = format!("---\nid: {id}\ntype: ");
    header.push_str(&"a".repeat(8192 - header.len() - "\n---\n".len()));
    header.push_str("\n---\n");
    assert_eq!(header.len(), 8192);
    fs::write(&note, format!("{header}# Body\n{}", "雪".repeat(8192))).unwrap();
    assert!(resolve(&fixture, &id).status.success());

    fs::write(&note, header.replacen("type: ", "type: a", 1)).unwrap();
    let output = resolve(&fixture, &id);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(output.stdout.is_empty());
    assert!(
        str::from_utf8(&output.stderr)
            .unwrap()
            .contains("exceeds 8192 bytes")
    );

    fs::write(&note, format!("---\nid: {id}a\n---\n")).unwrap();
    let output = resolve(&fixture, &id);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(output.stdout.is_empty());
    assert!(
        str::from_utf8(&output.stderr)
            .unwrap()
            .contains("invalid frontmatter id")
    );

    let oversized = format!("{id}a");
    for id in ["", "-a", "a b", "a/b", "a\nb", "雪", &oversized] {
        let output = resolve(&fixture, id);
        assert_eq!(output.status.code(), Some(2), "{id:?}: {output:?}");
        assert!(output.stdout.is_empty());
        assert!(str::from_utf8(&output.stderr).unwrap().contains("note ID"));
    }
    let output = resolve(&fixture, OsStr::from_bytes(b"id\xff"));
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert!(output.stdout.is_empty());

    let root = fixture.root.as_os_str();
    let id = OsStr::new("n42");
    for args in [vec![root], vec![root, id, id]] {
        let output = rkn().arg("resolve").args(args).output().unwrap();
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        assert!(output.stdout.is_empty());
        assert!(str::from_utf8(&output.stderr).unwrap().contains("usage"));
    }
    let alias = fixture.scratch().join("alias");
    symlink(&fixture.root, &alias).unwrap();
    for (root, status) in [
        (Path::new("notebook").to_owned(), 2),
        (alias, 2),
        (fixture.scratch().join("absent"), 5),
    ] {
        let output = rkn().arg("resolve").arg(root).arg(id).output().unwrap();
        assert_eq!(output.status.code(), Some(status), "{output:?}");
        assert!(output.stdout.is_empty());
        assert!(!output.stderr.is_empty());
    }
}

#[test]
fn resolution_reports_output_failures() {
    let fixture = Fixture::new();
    let note = fixture.root.join("note.md");
    fs::write(&note, b"---\nid: n42\n---\n").unwrap();
    let before = inventory(&fixture.root);

    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    for stdout in [
        Stdio::from(writer),
        Stdio::from(fs::File::open(&note).unwrap()),
    ] {
        let output = rkn()
            .arg("resolve")
            .arg(&fixture.root)
            .arg("n42")
            .stdout(stdout)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(5), "{output:?}");
        assert!(!output.stderr.is_empty());
    }
    let output = rkn()
        .arg("resolve")
        .arg(&fixture.root)
        .arg("absent")
        .stderr(fs::File::open(note).unwrap())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(5), "{output:?}");
    assert!(output.stdout.is_empty());
    assert_eq!(inventory(&fixture.root), before);
}
