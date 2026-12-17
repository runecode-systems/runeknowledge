use super::{
    Fixture, OsStr, OsStrExt, Output, Path, PermissionsExt, Stdio, fs, inventory, read, rkn,
    symlink,
};

fn command(root: &Path, phrase: impl AsRef<OsStr>, cwd: &Path) -> std::process::Command {
    let mut command = rkn();
    command.arg("search").arg(root).arg(phrase).current_dir(cwd);
    command
}

fn search(fixture: &Fixture, phrase: impl AsRef<OsStr>) -> Output {
    command(&fixture.root, phrase, fixture.scratch())
        .output()
        .unwrap()
}

#[test]
fn searches_example_notebook_and_reads_both_paths_without_edits() {
    let fixture = Fixture::new();
    let examples =
        fs::canonicalize(Path::new(env!("CARGO_MANIFEST_DIR")).join("examples")).unwrap();
    let before = inventory(&examples);
    let output = command(&examples, "Friday", fixture.scratch())
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty());
    let rows = str::from_utf8(&output.stdout).unwrap();
    assert_eq!(
        rows,
        concat!(
            "Projects/Atlas/Meeting notes.md\t7\t…ill label both trays on Friday. Rowan will bring a measuring cup.\n",
            "Projects/Atlas/種.md\t3\tFriday: tray labels are ready. The first measurements are due Monday.\n",
        )
    );
    for row in rows.lines() {
        let (path, _) = row.split_once('\t').unwrap();
        let note = read(&examples, path, fixture.scratch());
        assert!(note.status.success(), "{note:?}");
        assert_eq!(note.stdout, fs::read(examples.join(path)).unwrap());
    }
    assert_eq!(inventory(&examples), before);
}

#[test]
fn searches_literal_source_lines_independent_of_frontmatter() {
    let fixture = Fixture::new();
    let note = fixture.root.join("sample.md");
    fs::write(
        &note,
        concat!(
            "---\r\nid: duplicate\r\ninvalid: [ café.* ]\r\n---\r\n\r\n```\n",
            " café.*  café.* \r\n CAFÉ.* \n cafe\u{301}.* \n caféX \n",
            "café.*\n café.\n* \n```\n café.* ",
        ),
    )
    .unwrap();
    fs::write(
        fixture.root.join("other.md"),
        "---\nid: duplicate\n---\n café.* ",
    )
    .unwrap();
    fs::write(fixture.root.join("ignored.txt"), " café.* ").unwrap();
    let before = inventory(&fixture.root);
    let output = search(&fixture, " café.* ");
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty());
    assert_eq!(
        str::from_utf8(&output.stdout).unwrap(),
        concat!(
            "other.md\t4\t café.* \n",
            "sample.md\t3\tinvalid: [ café.* ]\n",
            "sample.md\t7\t café.*  café.* \n",
            "sample.md\t15\t café.* \n",
        )
    );
    assert_eq!(inventory(&fixture.root), before);
}

#[test]
fn reports_absence_partial_coverage_and_truncation_independently() {
    let fixture = Fixture::new();
    let note = fixture.root.join("a.md");
    let invalid = fixture.root.join("z-invalid.md");
    for (count, skipped) in [
        (0, false),
        (49, false),
        (50, false),
        (51, false),
        (0, true),
        (1, true),
        (50, true),
        (51, true),
    ] {
        fs::write(&note, "hit hit\n".repeat(count)).unwrap();
        if skipped {
            fs::write(&invalid, b"hit\xff").unwrap();
        }
        let output = search(&fixture, "hit");
        let truncated = count > 50;
        assert_eq!(
            output.status.code(),
            Some(i32::from(skipped || truncated)),
            "{output:?}"
        );
        let expected: String = (1..=count.min(50))
            .map(|line| format!("a.md\t{line}\thit hit\n"))
            .collect();
        assert_eq!(output.stdout, expected.as_bytes());
        let stderr = str::from_utf8(&output.stderr).unwrap();
        if count == 0 && skipped {
            assert!(
                stderr.starts_with("rkn: no matches in inspected files\n"),
                "{stderr}"
            );
        } else if count == 0 {
            assert_eq!(stderr, "rkn: no matches\n");
        } else if !skipped && !truncated {
            assert!(stderr.is_empty(), "{stderr}");
        } else {
            assert!(!stderr.contains("no matches"), "{stderr}");
        }
        assert_eq!(
            stderr.contains("incomplete Notebook inspection"),
            skipped,
            "{stderr}"
        );
        assert_eq!(
            stderr.contains("\"z-invalid.md\": expected valid UTF-8"),
            skipped,
            "{stderr}"
        );
        assert_eq!(
            stderr.contains("results truncated to 50 matching lines"),
            truncated,
            "{stderr}"
        );
    }
}

#[test]
fn sanitizes_source_and_diagnoses_unsafe_path_entries() {
    let fixture = Fixture::new();
    fs::write(
        fixture.root.join("ok.md"),
        "\x1b[31m\0\ttarget\r\u{85}\u{2028}\u{2029}\u{202e}\u{2067}雪\r\n",
    )
    .unwrap();
    fs::write(fixture.root.join("bad\nname.md"), "target").unwrap();
    fs::write(fixture.root.join("bidi\u{202e}.md"), "target").unwrap();
    symlink("ok.md", fixture.root.join("symlink.md")).unwrap();
    let outside = fixture.scratch().join("outside.md");
    fs::write(&outside, "target").unwrap();
    fs::hard_link(outside, fixture.root.join("hardlink.md")).unwrap();
    assert!(
        std::process::Command::new("mkfifo")
            .arg(fixture.root.join("pipe.md"))
            .status()
            .unwrap()
            .success()
    );
    let output = search(&fixture, "target");
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert_eq!(
        str::from_utf8(&output.stdout).unwrap(),
        "ok.md\t1\t�[31m��target������雪\n"
    );
    let stderr = str::from_utf8(&output.stderr).unwrap();
    for path in [
        r"bad\nname.md",
        r"bidi\u{202e}.md",
        "symlink.md",
        "hardlink.md",
        "pipe.md",
    ] {
        assert!(stderr.contains(path), "{stderr}");
    }
    assert_eq!(stderr.lines().count(), 6, "{stderr}");
}

#[test]
fn unreadable_note_leaves_search_incomplete_when_permissions_are_enforced() {
    let fixture = Fixture::new();
    let note = fixture.root.join("locked.md");
    fs::write(&note, "hit").unwrap();
    fs::write(fixture.root.join("ok.md"), "hit").unwrap();
    fs::set_permissions(&note, fs::Permissions::from_mode(0o000)).unwrap();
    let readable = fs::File::open(&note).is_ok();
    let output = search(&fixture, "hit");
    fs::set_permissions(&note, fs::Permissions::from_mode(0o600)).unwrap();
    if readable {
        assert!(output.status.success(), "{output:?}");
        assert_eq!(output.stdout, b"locked.md\t1\thit\nok.md\t1\thit\n");
    } else {
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        assert_eq!(output.stdout, b"ok.md\t1\thit\n");
        assert!(
            str::from_utf8(&output.stderr)
                .unwrap()
                .contains("\"locked.md\"")
        );
    }
}

#[test]
fn validates_phrase_arity_and_root() {
    let fixture = Fixture::new();
    let oversized = "雪".repeat(33);
    for phrase in [
        "",
        " \u{3000}",
        "a\tb",
        "a\nb",
        "a\u{85}b",
        "a\u{2028}b",
        "a\u{202e}b",
        &oversized,
    ] {
        let output = search(&fixture, phrase);
        assert_eq!(output.status.code(), Some(2), "{phrase:?}: {output:?}");
        assert!(output.stdout.is_empty());
        assert!(
            str::from_utf8(&output.stderr)
                .unwrap()
                .contains("search phrase")
        );
    }
    let output = search(&fixture, OsStr::from_bytes(b"bad\xff"));
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert!(output.stdout.is_empty());
    let root = fixture.root.as_os_str();
    for args in [&[root][..], &[root, OsStr::new("hit"), OsStr::new("extra")]] {
        let output = rkn().arg("search").args(args).output().unwrap();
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
        let output = command(&root, "hit", fixture.scratch()).output().unwrap();
        assert_eq!(output.status.code(), Some(status), "{output:?}");
        assert!(output.stdout.is_empty());
    }
}

#[test]
fn reports_output_errors() {
    let fixture = Fixture::new();
    let note = fixture.root.join("note.md");
    fs::write(&note, "hit").unwrap();
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    for stdout in [
        Stdio::from(writer),
        Stdio::from(fs::File::open(&note).unwrap()),
    ] {
        let output = command(&fixture.root, "hit", fixture.scratch())
            .stdout(stdout)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(5), "{output:?}");
        assert!(!output.stderr.is_empty());
    }
    let output = command(&fixture.root, "absent", fixture.scratch())
        .stderr(fs::File::open(note).unwrap())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(5), "{output:?}");
    assert!(output.stdout.is_empty());
}
