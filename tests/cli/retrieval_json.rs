use super::{Fixture, rkn};
use std::ffi::OsStr;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::process::{Output, Stdio};

fn retrieval(fixture: &Fixture, command: &str, query: impl AsRef<OsStr>, json: bool) -> Output {
    let mut cmd = rkn();
    cmd.arg(command).arg(&fixture.root).arg(query);
    if json {
        cmd.arg("--json");
    }
    cmd.output().unwrap()
}

fn response(output: Output, status: i32) -> String {
    assert_eq!(output.status.code(), Some(status), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
    String::from_utf8(output.stdout).unwrap()
}

fn assert_hits(output: Output, mode: &str, partial: bool, truncated: bool, hits: &str) {
    assert_eq!(
        response(output, i32::from(partial || truncated)),
        format!(
            "{{\"schema\":1,\"mode\":\"{mode}\",\"ok\":true,\"partial\":{partial},\"truncated\":{truncated},\"hits\":[{hits}]}}\n"
        )
    );
}

fn assert_error(output: Output, status: i32, mode: &str, code: &str) {
    assert_eq!(
        response(output, status),
        format!(
            "{{\"schema\":1,\"mode\":\"{mode}\",\"ok\":false,\"error\":{{\"code\":\"{code}\"}}}}\n"
        )
    );
}

#[test]
fn literal_search_escapes_hits_and_preserves_plain_output() {
    let fixture = Fixture::new();
    fs::write(fixture.root.join("\"雪\".md"), "雪\"\t\0\\tail\n").unwrap();
    assert_eq!(
        response(retrieval(&fixture, "search", "雪\"", false), 0),
        "\"雪\".md\t1\t雪\"��\\tail\n"
    );
    assert_hits(
        retrieval(&fixture, "search", "雪\"", true),
        "literal",
        false,
        false,
        r#"{"path":"\"雪\".md","line":1,"excerpt":"雪\"��\\tail"}"#,
    );
    // A phrase equal to the flag still uses the old positional form.
    let plain = retrieval(&fixture, "search", "--json", false);
    assert_eq!(plain.status.code(), Some(0));
    assert!(plain.stdout.is_empty());
    assert_eq!(plain.stderr, b"rkn: no matches\n");
}

#[test]
fn json_retrieval_reports_stdout_errors() {
    let fixture = Fixture::new();
    let note = fixture.root.join("note.md");
    fs::write(&note, "hit\n").unwrap();
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    for stdout in [
        Stdio::from(writer),
        Stdio::from(fs::File::open(&note).unwrap()),
    ] {
        let output = rkn()
            .arg("search")
            .arg(&fixture.root)
            .args(["hit", "--json"])
            .stdout(stdout)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(5), "{output:?}");
        assert_eq!(output.stderr, b"rkn: JSON response output failed\n");
    }
}

#[test]
fn literal_search_distinguishes_empty_partial_and_truncated() {
    let fixture = Fixture::new();
    let search = |phrase| retrieval(&fixture, "search", phrase, true);
    assert_hits(search("absent"), "literal", false, false, "");

    fs::write(fixture.root.join("private\npath.md"), "hit\n").unwrap();
    assert_hits(search("hit"), "literal", true, false, "");

    for lines in [50, 51] {
        fs::write(fixture.root.join("note.md"), "hit\n".repeat(lines)).unwrap();
        let hits = (1..=50)
            .map(|line| format!(r#"{{"path":"note.md","line":{line},"excerpt":"hit"}}"#))
            .collect::<Vec<_>>()
            .join(",");
        assert_hits(search("hit"), "literal", true, lines > 50, &hits);
    }
}

#[test]
fn backlinks_preserve_plain_rows_and_hide_failure_details() {
    let fixture = Fixture::new();
    let links = || retrieval(&fixture, "backlinks", "target", true);
    let target = "---\nid: target\n---\n";
    assert_error(links(), 1, "backlinks", "missing_id");
    fs::write(fixture.root.join("target.md"), target).unwrap();
    assert_hits(links(), "backlinks", false, false, "");

    let source = fixture.root.join("\"雪\".md");
    fs::write(&source, "[link](target.md)\n").unwrap();
    assert_eq!(
        response(retrieval(&fixture, "backlinks", "target", false), 0),
        "\"雪\".md\t1\n"
    );
    assert_hits(
        links(),
        "backlinks",
        false,
        false,
        r#"{"path":"\"雪\".md","line":1}"#,
    );
    fs::write(&source, "[link](target.md)\n".repeat(51)).unwrap();
    let hits = (1..=50)
        .map(|line| format!(r#"{{"path":"\"雪\".md","line":{line}}}"#))
        .collect::<Vec<_>>()
        .join(",");
    assert_hits(links(), "backlinks", false, true, &hits);

    fs::write(fixture.root.join("duplicate-private.md"), target).unwrap();
    assert_error(links(), 1, "backlinks", "duplicate_id");
    fs::write(fixture.root.join("unreadable-private.md"), b"\xff").unwrap();
    assert_error(links(), 1, "backlinks", "incomplete");
}

#[test]
fn invalid_retrieval_arguments_get_fixed_codes() {
    let fixture = Fixture::new();
    for query in [
        OsStr::new(""),
        OsStr::new("private\tquery"),
        OsStr::from_bytes(b"private-\xff"),
    ] {
        assert_error(
            retrieval(&fixture, "search", query, true),
            2,
            "literal",
            "invalid_input",
        );
        assert_error(
            retrieval(&fixture, "backlinks", query, true),
            2,
            "backlinks",
            "invalid_input",
        );
    }
}

#[test]
fn indexed_search_reports_its_mode_and_never_falls_back() {
    let fixture = Fixture::new();
    let cache = fixture.scratch().join("private.sqlite");
    let note = fixture.root.join("note.md");
    fs::write(&note, "Café\n").unwrap();
    let indexed = |query| {
        rkn()
            .args(["index", "search"])
            .arg(&fixture.root)
            .arg(&cache)
            .args([query, "--json"])
            .output()
            .unwrap()
    };
    #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
    assert_error(indexed("Café"), 2, "indexed", "index_unavailable");
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        assert_error(indexed("Café"), 1, "indexed", "unusable_index");
        assert_error(indexed(""), 2, "indexed", "invalid_input");
        let rebuild = rkn()
            .args(["index", "rebuild"])
            .arg(&fixture.root)
            .arg(&cache)
            .output()
            .unwrap();
        assert_eq!(response(rebuild, 0), "rebuilt\n");
        fs::write(note, "changed\n").unwrap();
        assert_hits(
            indexed("CAFE"),
            "indexed",
            false,
            false,
            r#"{"path":"note.md","line":1,"excerpt":"Café"}"#,
        );
        assert_hits(indexed("changed"), "indexed", false, false, "");
        assert_hits(
            retrieval(&fixture, "search", "CAFE", true),
            "literal",
            false,
            false,
            "",
        );
        fs::write(&cache, "private corrupt image").unwrap();
        assert_error(indexed("changed"), 1, "indexed", "unusable_index");
    }
}
