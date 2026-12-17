use super::{Fixture, fs, inventory, rkn};

#[test]
fn literal_search_ignores_external_cache_files() {
    let fixture = Fixture::new();
    fs::write(fixture.root.join("a.md"), "literal.* hit\r\n".repeat(55)).unwrap();
    fs::write(fixture.root.join("z.md"), b"literal.*\xff").unwrap();
    let target = fixture.scratch().join("index.sqlite");
    let before = inventory(&fixture.root);
    let search = || {
        rkn()
            .arg("search")
            .arg(&fixture.root)
            .arg("literal.*")
            .current_dir(fixture.scratch())
            .output()
            .unwrap()
    };
    let baseline = search();
    assert_eq!(baseline.status.code(), Some(1));
    assert_eq!(
        baseline
            .stdout
            .iter()
            .filter(|&&byte| byte == b'\n')
            .count(),
        50
    );
    let stderr = std::str::from_utf8(&baseline.stderr).unwrap();
    assert!(stderr.contains("incomplete Notebook inspection"));
    assert!(stderr.contains("results truncated"));

    for bytes in [
        b"".as_slice(),
        b"SQLite format 3\0incomplete header",
        b"unrelated content",
    ] {
        fs::write(&target, bytes).unwrap();
        let current = search();
        assert_eq!(current.status, baseline.status);
        assert_eq!(current.stdout, baseline.stdout);
        assert_eq!(current.stderr, baseline.stderr);
        assert_eq!(fs::read(&target).unwrap(), bytes);
    }
    assert_eq!(inventory(&fixture.root), before);
}
