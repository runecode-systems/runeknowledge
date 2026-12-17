use super::{Fixture, inventory, rkn};
use rusqlite::Connection;
use std::ffi::OsStr;
use std::fs;
use std::os::unix::{
    ffi::OsStrExt,
    fs::{PermissionsExt, symlink},
};
use std::path::Path;
use std::process::{Output, Stdio};

fn index(root: &Path, target: &Path, action: &str) -> Output {
    rkn()
        .args(["index", action])
        .arg(root)
        .arg(target)
        .output()
        .unwrap()
}

fn indexed_search(root: &Path, target: &Path, phrase: impl AsRef<OsStr>) -> Output {
    rkn()
        .args(["index", "search"])
        .arg(root)
        .arg(target)
        .arg(phrase)
        .output()
        .unwrap()
}

fn assert_unusable_search(root: &Path, target: &Path) {
    let output = indexed_search(root, target, "Friday");
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    assert_eq!(output.stderr, b"rkn: unusable cache\n");
}

fn assert_search_miss(output: Output) {
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    assert_eq!(output.stderr, b"rkn: no matches\n");
}

fn status(output: Output, code: i32, stdout: &[u8]) {
    assert_eq!(output.status.code(), Some(code), "{output:?}");
    assert_eq!(output.stdout, stdout, "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
}

fn verify(fixture: &Fixture, target: &Path, code: i32, stdout: &[u8]) {
    let before = inventory(fixture.scratch());
    status(index(&fixture.root, target, "verify"), code, stdout);
    assert_eq!(inventory(fixture.scratch()), before);
}

#[test]
fn complete_lifecycle_with_exact_manifest_and_direct_literal_search() {
    let fixture = Fixture::new();
    let target = fixture.scratch().join("explicit index");
    let note = fixture.root.join("a'雪.md");
    let empty = fixture.root.join("empty.md");

    verify(&fixture, &target, 1, b"unusable\n");
    status(index(&fixture.root, &target, "rebuild"), 0, b"rebuilt\n");
    verify(&fixture, &target, 0, b"current\n");
    fs::write(&empty, "").unwrap();
    verify(&fixture, &target, 4, b"stale\n");
    fs::write(
        &note,
        "Friday\0Monday\r\nquotes ' \" ; -- DROP TABLE owner; café",
    )
    .unwrap();
    let notebook = inventory(&fixture.root);
    let search = || {
        rkn()
            .arg("search")
            .arg(&fixture.root)
            .arg("Friday")
            .output()
            .unwrap()
    };
    let before = search();
    assert!(before.status.success());
    for _ in 0..2 {
        status(index(&fixture.root, &target, "rebuild"), 0, b"rebuilt\n");
        verify(&fixture, &target, 0, b"current\n");
    }
    let after = search();
    assert_eq!(
        (after.status, after.stdout, after.stderr),
        (before.status, before.stdout, before.stderr)
    );
    assert_eq!(inventory(&fixture.root), notebook);
    assert_eq!(
        fs::metadata(&target).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(fs::read_dir(fixture.scratch()).unwrap().count(), 2);

    // Identical FTS lines can represent different original Markdown bytes.
    for contents in [
        "Friday\0Monday\nquotes ' \" ; -- DROP TABLE owner; café",
        "Friday\0Monday\r\nquotes ' \" ; -- DROP TABLE owner; café\n",
    ] {
        fs::write(&note, contents).unwrap();
        verify(&fixture, &target, 4, b"stale\n");
    }
    fs::write(
        &note,
        "Friday\0Monday\r\nquotes ' \" ; -- DROP TABLE owner; café",
    )
    .unwrap();
    verify(&fixture, &target, 0, b"current\n");
    fs::rename(&note, fixture.root.join("moved.md")).unwrap();
    verify(&fixture, &target, 4, b"stale\n");
    fs::rename(fixture.root.join("moved.md"), &note).unwrap();
    fs::remove_file(empty).unwrap();
    verify(&fixture, &target, 4, b"stale\n");
}

#[test]
fn foreign_and_tampered_caches_fail_closed_without_leaking_data() {
    let fixture = Fixture::new();
    let target = fixture.scratch().join("index.sqlite");
    let note = fixture.root.join("note.md");
    fs::write(&note, "secretNotebookBody Friday").unwrap();
    status(index(&fixture.root, &target, "rebuild"), 0, b"rebuilt\n");
    let good = fs::read(&target).unwrap();

    for sql in [
        "PRAGMA application_id=0;",
        "PRAGMA user_version=92;",
        "CREATE TABLE secretForeignTable(value);",
        "CREATE VIEW secretForeignView AS SELECT contents FROM manifest;",
        "CREATE TRIGGER secretForeignTrigger AFTER INSERT ON owner BEGIN SELECT 1; END;",
        "UPDATE owner SET marker='secretForeignMarker';",
        "UPDATE owner SET device=zeroblob(8);",
        "UPDATE manifest SET contents=x'FF';",
        "UPDATE manifest SET contents=CAST('secretForeignSource' AS BLOB);",
        "UPDATE search_lines SET body='secretForeignIndex';",
        "UPDATE search_lines_config SET v=999 WHERE k='version';",
        "DELETE FROM search_lines_data WHERE id > 10;",
    ] {
        fs::write(&target, &good).unwrap();
        let db = Connection::open(&target).unwrap();
        db.execute_batch(sql)
            .unwrap_or_else(|error| panic!("{sql}: {error}"));
        drop(db);
        refuses_without_changes(&fixture, &target);
    }

    for bytes in [
        b"".as_slice(),
        b"secretForeignBytes",
        &good[..good.len() - 1],
    ] {
        fs::write(&target, bytes).unwrap();
        refuses_without_changes(&fixture, &target);
    }
    fs::remove_file(&target).unwrap();
    let db = Connection::open(&target).unwrap();
    db.execute_batch(
        "CREATE TABLE foreign_notes(body); INSERT INTO foreign_notes VALUES ('secretForeignBody');",
    )
    .unwrap();
    drop(db);
    refuses_without_changes(&fixture, &target);
}

fn refuses_without_changes(fixture: &Fixture, target: &Path) {
    verify(fixture, target, 1, b"unusable\n");
    let before = inventory(fixture.scratch());
    status(index(&fixture.root, target, "rebuild"), 1, b"unusable\n");
    assert_unusable_search(&fixture.root, target);
    assert_eq!(inventory(fixture.scratch()), before);
}

#[test]
fn schema_limits_reject_foreign_images_without_writes() {
    let fixture = Fixture::new();
    let target = fixture.scratch().join("index.sqlite");
    fs::write(fixture.root.join("note.md"), "A plain note").unwrap();
    status(index(&fixture.root, &target, "rebuild"), 0, b"rebuilt\n");
    let good = fs::read(&target).unwrap();
    let tables: String = (0..40)
        .map(|i| format!("CREATE TABLE extra{i}(value);"))
        .collect();
    let columns = (0..40)
        .map(|i| format!("col{i}"))
        .collect::<Vec<_>>()
        .join(", ");
    for sql in [
        tables,
        format!("CREATE TABLE wide({columns});"),
        format!(
            "CREATE TABLE verbose(value DEFAULT '{}');",
            "x".repeat(4500)
        ),
    ] {
        fs::write(&target, &good).unwrap();
        let db = Connection::open(&target).unwrap();
        db.execute_batch(&sql).unwrap();
        drop(db);
        refuses_without_changes(&fixture, &target);
    }
}

#[test]
fn a_failed_rebuild_acknowledgement_reports_the_published_generation() {
    let fixture = Fixture::new();
    let target = fixture.scratch().join("index.sqlite");
    let note = fixture.root.join("note.md");
    fs::write(&note, "A plain note").unwrap();
    let notebook = inventory(&fixture.root);

    let output = rkn()
        .args(["index", "rebuild"])
        .arg(&fixture.root)
        .arg(&target)
        .stdout(Stdio::from(fs::File::open(&note).unwrap()))
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(5), "{output:?}");
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(
        stderr.starts_with("rkn: index published, but acknowledgement failed: "),
        "{stderr}"
    );
    assert_eq!(inventory(&fixture.root), notebook);
    assert_eq!(fs::read_dir(fixture.scratch()).unwrap().count(), 2);
    verify(&fixture, &target, 0, b"current\n");
}

#[test]
fn root_binding_requires_path_and_inode() {
    let fixture = Fixture::new();
    let target = fixture.scratch().join("index");
    status(index(&fixture.root, &target, "rebuild"), 0, b"rebuilt\n");
    let displaced = fixture.scratch().join("renamed");
    fs::rename(&fixture.root, &displaced).unwrap();
    let before = inventory(fixture.scratch());
    for action in ["verify", "rebuild"] {
        status(index(&displaced, &target, action), 1, b"unusable\n");
    }
    assert_unusable_search(&displaced, &target);
    assert_eq!(inventory(fixture.scratch()), before);
    fs::create_dir(&fixture.root).unwrap();
    refuses_without_changes(&fixture, &target);
}

#[test]
fn unsafe_paths_sidecars_and_incomplete_source_preserve_inventories() {
    let fixture = Fixture::new();
    let target = fixture.scratch().join("index");
    let alias = fixture.scratch().join("alias");
    symlink(&fixture.root, &alias).unwrap();
    let dangling = fixture.scratch().join("dangling");
    symlink("absent", &dangling).unwrap();
    let notebook_target = fixture.root.join("inside");
    status(index(&fixture.root, &target, "rebuild"), 0, b"rebuilt\n");
    let hard_link = fixture.scratch().join("hard-link");
    fs::hard_link(&target, &hard_link).unwrap();
    let before = inventory(fixture.scratch());
    for path in [
        &notebook_target,
        &alias.join("index"),
        &dangling,
        &hard_link,
    ] {
        for action in ["verify", "rebuild"] {
            let output = index(&fixture.root, path, action);
            assert_eq!(output.status.code(), Some(2), "{output:?}");
            assert!(output.stdout.is_empty());
            assert_eq!(inventory(fixture.scratch()), before);
        }
        let output = indexed_search(&fixture.root, path, "Friday");
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        assert!(output.stdout.is_empty());
        assert_eq!(inventory(fixture.scratch()), before);
    }
    fs::remove_file(hard_link).unwrap();

    for suffix in ["-shm", "-wal", "-journal"] {
        let sidecar = fixture.scratch().join(format!("index{suffix}"));
        symlink("absent", &sidecar).unwrap();
        refuses_without_changes(&fixture, &target);
        fs::remove_file(sidecar).unwrap();
    }

    let bad_note = fixture.root.join("escape\u{202e}.md");
    fs::write(&bad_note, "secretNotebookBody").unwrap();
    let before = inventory(fixture.scratch());
    for action in ["verify", "rebuild"] {
        let output = index(&fixture.root, &target, action);
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        assert!(output.stdout.is_empty());
        assert_eq!(
            output.stderr,
            b"rkn: incomplete Notebook inspection\nrkn: \"escape\\u{202e}.md\": expected a terminal-safe relative path\n"
        );
        assert_eq!(inventory(fixture.scratch()), before);
    }
}

#[test]
fn indexed_search_uses_a_unicode_token_phrase() {
    let fixture = Fixture::new();
    let target = fixture.scratch().join("index.sqlite");
    fs::write(
        fixture.root.join("sample.md"),
        "# Fictional seed log\n\nA seed: 種 today\nFriday\nalpha\nbeta\nalphabet\nsay \"hello\" world\n",
    ).unwrap();
    status(index(&fixture.root, &target, "rebuild"), 0, b"rebuilt\n");
    let before = inventory(fixture.scratch());
    for (phrase, expected) in [
        ("種", "sample.md\t3\tA seed: 種 today\n"),
        ("Friday", "sample.md\t4\tFriday\n"),
        ("friday", "sample.md\t4\tFriday\n"),
        ("say \"hello\" world", "sample.md\t8\tsay \"hello\" world\n"),
    ] {
        status(
            indexed_search(&fixture.root, &target, phrase),
            0,
            expected.as_bytes(),
        );
    }
    for phrase in [
        "rida",
        "alpha OR beta",
        "alpha\" OR \"beta",
        "alpha*",
        "\"*",
    ] {
        let output = indexed_search(&fixture.root, &target, phrase);
        if phrase == "alpha*" {
            status(output, 0, b"sample.md\t5\talpha\n");
        } else {
            assert_search_miss(output);
        }
    }
    for phrase in [b"  ".as_slice(), b"bad\tphrase", b"\xff", &[b'x'; 97]] {
        let output = indexed_search(&fixture.root, &target, OsStr::from_bytes(phrase));
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        assert!(output.stdout.is_empty());
    }
    let output = index(&fixture.root, &target, "search");
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert!(output.stdout.is_empty());
    assert_eq!(inventory(fixture.scratch()), before);
}

#[test]
fn indexed_search_keeps_the_saved_snapshot_until_rebuild() {
    let fixture = Fixture::new();
    let target = fixture.scratch().join("index.sqlite");
    let name = "Meeting notes.md";
    let note = fixture.root.join(name);
    let original = include_str!("../../examples/Projects/Atlas/Meeting notes.md");
    fs::write(&note, original).unwrap();
    let live = |phrase| {
        rkn()
            .arg("search")
            .arg(&fixture.root)
            .arg(phrase)
            .output()
            .unwrap()
    };
    assert!(live("Friday").stdout.starts_with(b"Meeting notes.md\t7\t"));
    let before = inventory(fixture.scratch());
    assert_unusable_search(&fixture.root, &target);
    assert_eq!(inventory(fixture.scratch()), before);

    status(index(&fixture.root, &target, "rebuild"), 0, b"rebuilt\n");
    let indexed_friday = indexed_search(&fixture.root, &target, "Friday");
    assert!(indexed_friday.status.success(), "{indexed_friday:?}");
    assert!(indexed_friday.stdout.starts_with(b"Meeting notes.md\t7\t"));
    fs::write(&note, original.replace("Friday", "Sunday")).unwrap();
    assert_search_miss(live("Friday"));
    assert!(live("Sunday").stdout.starts_with(b"Meeting notes.md\t7\t"));
    // A newly invalid source file prevents verification from completing.
    // The cached snapshot is still searchable.
    let invalid = fixture.root.join("invalid.md");
    fs::write(&invalid, b"\xff").unwrap();
    let before = inventory(fixture.scratch());
    status(
        indexed_search(&fixture.root, &target, "Friday"),
        0,
        &indexed_friday.stdout,
    );
    assert_search_miss(indexed_search(&fixture.root, &target, "Sunday"));
    assert_eq!(inventory(fixture.scratch()), before);

    fs::remove_file(invalid).unwrap();
    verify(&fixture, &target, 4, b"stale\n");
    status(index(&fixture.root, &target, "rebuild"), 0, b"rebuilt\n");
    let before = inventory(fixture.scratch());
    assert_search_miss(indexed_search(&fixture.root, &target, "Friday"));
    status(
        indexed_search(&fixture.root, &target, "Sunday"),
        0,
        String::from_utf8(indexed_friday.stdout)
            .unwrap()
            .replace("Friday", "Sunday")
            .as_bytes(),
    );
    assert_eq!(inventory(fixture.scratch()), before);
}

#[test]
fn indexed_search_orders_caps_and_sanitizes_results() {
    let fixture = Fixture::new();
    let target = fixture.scratch().join("index.sqlite");
    let last = fixture.root.join("z.md");
    let long_line = format!("hit\t\u{1b}\u{2028}\u{202e} {}", "é".repeat(300));
    fs::write(&last, &long_line).unwrap();
    fs::write(fixture.root.join("a.md"), "hit hit\n".repeat(49)).unwrap();
    for extra in [false, true] {
        if extra {
            fs::write(&last, format!("{long_line}\nhit")).unwrap();
        }
        status(index(&fixture.root, &target, "rebuild"), 0, b"rebuilt\n");
        let before = inventory(fixture.scratch());
        for _ in 0..2 {
            let output = indexed_search(&fixture.root, &target, "hit");
            assert_eq!(output.status.code(), Some(i32::from(extra)), "{output:?}");
            if extra {
                assert_eq!(
                    output.stderr,
                    b"rkn: results truncated to 50 matching lines\n"
                );
            } else {
                assert!(output.stderr.is_empty());
            }
            let stdout = std::str::from_utf8(&output.stdout).unwrap();
            let rows: Vec<_> = stdout.lines().collect();
            assert_eq!(rows.len(), 50);
            for (line, row) in rows[..49].iter().enumerate() {
                assert_eq!(*row, format!("a.md\t{}\thit hit", line + 1));
            }
            let snippet = rows[49].strip_prefix("z.md\t1\t").unwrap();
            assert!(snippet.starts_with("hit���� "));
            assert!(snippet.ends_with('…'));
            assert!(snippet.len() <= 160);
            assert!(
                snippet["hit���� ".len()..]
                    .trim_end_matches('…')
                    .chars()
                    .all(|c| c == 'é')
            );
        }
        assert_eq!(inventory(fixture.scratch()), before);
    }
}

#[test]
fn oversized_note_preserves_a_valid_existing_generation() {
    let fixture = Fixture::new();
    let target = fixture.scratch().join("index");
    status(index(&fixture.root, &target, "rebuild"), 0, b"rebuilt\n");
    let original = fs::read(&target).unwrap();
    let large = fixture.root.join("large.md");
    fs::File::create(&large)
        .unwrap()
        .set_len(16 * 1024 * 1024 + 1)
        .unwrap();
    for action in ["verify", "rebuild"] {
        let output = index(&fixture.root, &target, action);
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        assert!(output.stdout.is_empty());
        assert!(
            String::from_utf8(output.stderr)
                .unwrap()
                .contains("cache input size limit")
        );
        assert_eq!(fs::read(&target).unwrap(), original);
        assert_eq!(fs::read_dir(fixture.scratch()).unwrap().count(), 2);
        assert_eq!(fs::metadata(&large).unwrap().len(), 16 * 1024 * 1024 + 1);
    }
}

#[test]
fn aggregate_scan_limit_preserves_notebook_and_existing_generation() {
    let fixture = Fixture::new();
    let target = fixture.scratch().join("index");
    status(index(&fixture.root, &target, "rebuild"), 0, b"rebuilt\n");
    for name in ["first.md", "second.md"] {
        fs::File::create(fixture.root.join(name))
            .unwrap()
            .set_len(8 * 1024 * 1024)
            .unwrap();
    }
    let before = inventory(fixture.scratch());
    for action in ["verify", "rebuild"] {
        let output = index(&fixture.root, &target, action);
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        assert!(output.stdout.is_empty());
        assert!(
            String::from_utf8(output.stderr)
                .unwrap()
                .contains("cache input size limit")
        );
        assert_eq!(inventory(fixture.scratch()), before);
    }
}
