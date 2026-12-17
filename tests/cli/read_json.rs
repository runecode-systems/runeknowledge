use super::{Fixture, inventory, read, rkn};
use std::ffi::OsStr;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::symlink;
use std::path::Path;
use std::process::Output;

fn json(root: &Path, name: &OsStr) -> Output {
    rkn()
        .arg("read")
        .arg(root)
        .arg(name)
        .arg("--json")
        .output()
        .unwrap()
}

#[test]
fn json_read_preserves_content_and_requested_path() {
    let fixture = Fixture::new();
    fs::create_dir(fixture.root.join("nested")).unwrap();
    for (path, content, encoded_path, encoded_content) in [
        (
            "nested/\"雪\".md",
            "\u{feff}A\\\r\n☃\0\t ",
            r#"nested/\"雪\".md"#,
            "\u{feff}A\\\\\\u000d\\u000a☃\\u0000\\u0009 ",
        ),
        ("line\nbreak.md", "", r"line\u000abreak.md", ""),
    ] {
        fs::write(fixture.root.join(path), content).unwrap();
        let before = inventory(&fixture.root);
        let plain = read(&fixture.root, path, fixture.scratch());
        let output = json(&fixture.root, OsStr::new(path));
        assert_eq!(plain.status.code(), Some(0), "{plain:?}");
        assert_eq!(output.status, plain.status, "{output:?}");
        assert_eq!(plain.stdout, content.as_bytes());
        assert!(output.stderr.is_empty());
        assert_eq!(
            String::from_utf8(output.stdout).unwrap(),
            format!(
                "{{\"schema\":1,\"ok\":true,\"path\":\"{encoded_path}\",\"content\":\"{encoded_content}\"}}\n"
            )
        );
        assert_eq!(inventory(&fixture.root), before);
    }
}

#[test]
fn json_read_keeps_containment_and_reports_sanitized_errors() {
    let fixture = Fixture::new();
    let outside = fixture.scratch().join("outside.md");
    fs::write(&outside, "outside data").unwrap();
    symlink(&outside, fixture.root.join("linked.md")).unwrap();
    symlink(fixture.scratch(), fixture.root.join("linked-dir")).unwrap();
    fs::hard_link(&outside, fixture.root.join("hard.md")).unwrap();
    fs::write(fixture.root.join("bad.md"), b"\xff").unwrap();

    for (path, status, code) in [
        ("../outside.md", 2, "invalid_input"),
        (outside.to_str().unwrap(), 2, "invalid_input"),
        ("linked.md", 2, "invalid_input"),
        ("linked-dir/outside.md", 2, "invalid_input"),
        ("hard.md", 2, "invalid_input"),
        ("bad.md", 2, "invalid_input"),
        ("missing.md", 5, "unavailable"),
    ] {
        let plain = read(&fixture.root, path, fixture.scratch());
        let output = json(&fixture.root, OsStr::new(path));
        assert_eq!(plain.status.code(), Some(status), "{plain:?}");
        assert_eq!(output.status, plain.status, "{output:?}");
        assert!(plain.stdout.is_empty());
        assert!(output.stderr.is_empty());
        assert_eq!(
            String::from_utf8(output.stdout).unwrap(),
            format!("{{\"schema\":1,\"ok\":false,\"error\":{{\"code\":\"{code}\"}}}}\n")
        );
    }

    let output = json(&fixture.root, OsStr::from_bytes(b"private-\xff.md"));
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert!(output.stderr.is_empty());
    assert_eq!(
        output.stdout,
        b"{\"schema\":1,\"ok\":false,\"error\":{\"code\":\"invalid_input\"}}\n"
    );
}
