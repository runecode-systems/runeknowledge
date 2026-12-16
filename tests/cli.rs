mod common;

use common::Fixture;
use std::fs;
use std::io::Write;
use std::os::unix::fs::{MetadataExt, symlink};
use std::path::Path;
use std::process::{Child, Command, Output, Stdio};

fn rkn() -> Command {
    Command::new(env!("CARGO_BIN_EXE_rkn"))
}

fn read(root: &Path, name: &str, cwd: &Path) -> Output {
    rkn().args(["read"])
        .arg(root)
        .arg(name)
        .current_dir(cwd)
        .output()
        .unwrap()
}

fn splice_child(root: &Path, cwd: &Path, fields: [&str; 3]) -> Child {
    rkn().arg("splice")
        .arg(root)
        .arg("note.md")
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
    let mut child = splice_child(&fixture.root, fixture.scratch(), fields);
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
    let mut first = splice_child(&fixture.root, fixture.scratch(), ["0", "3", "3"]);
    let mut second = splice_child(&fixture.root, fixture.scratch(), ["0", "3", "3"]);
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
