use super::{MAX_HITS, excerpt, inspect, search, unsafe_for_output};
use crate::fixture::{Fixture, inventory, write_literal_notes};
use crate::{Error, Resolution, resolve};
use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fmt::Write as _;
use std::fs::{self, File, Permissions};
use std::io::{self, Write};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const PUBLISHED: &str = "index.sqlite";
const SHADOW: &str = "index.next.sqlite";
const SCHEMA: &str = "CREATE VIRTUAL TABLE search_lines USING fts5(
    path UNINDEXED, line_no UNINDEXED, body, tokenize='unicode61'
);";

type Snapshot = BTreeMap<String, String>;
type Row = (String, usize, String);
type Proof<T> = Result<T, String>;

struct IndexProof {
    fixture: Fixture,
    sqlite: PathBuf,
}

impl IndexProof {
    fn new() -> Self {
        let sqlite = PathBuf::from(
            std::env::var_os("RKN_TEST_SQLITE")
                .expect("set RKN_TEST_SQLITE to an explicit SQLite CLI path with FTS5"),
        );
        assert!(sqlite.is_absolute(), "RKN_TEST_SQLITE must be absolute");
        Self {
            fixture: Fixture::new(),
            sqlite,
        }
    }

    fn root(&self) -> &Path {
        &self.fixture.root
    }

    fn copy_examples(&self) {
        for (path, bytes) in [
            (
                "Inbox.md",
                include_bytes!("../../examples/Inbox.md").as_slice(),
            ),
            (
                "Projects/Atlas/Decisions.md",
                include_bytes!("../../examples/Projects/Atlas/Decisions.md"),
            ),
            (
                "Projects/Atlas/Meeting notes.md",
                include_bytes!("../../examples/Projects/Atlas/Meeting notes.md"),
            ),
            (
                "Projects/Atlas/種.md",
                include_bytes!("../../examples/Projects/Atlas/種.md"),
            ),
        ] {
            let target = self.root().join(path);
            fs::create_dir_all(target.parent().unwrap()).unwrap();
            fs::write(target, bytes).unwrap();
        }
    }

    fn sql(&self, database: &str, readonly: bool, sql: &str) -> Proof<String> {
        assert!(matches!(database, PUBLISHED | SHADOW));
        let mut command = Command::new(&self.sqlite);
        command
            .env_clear()
            .current_dir(self.fixture.scratch())
            .args([
                "-init",
                "/dev/null",
                "-batch",
                "-bail",
                "-tabs",
                "-noheader",
            ]);
        if readonly {
            command.arg("-readonly");
        } else {
            assert_eq!(database, SHADOW);
        }
        let mut child = command
            .arg(database)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| format!("could not start {}: {error}", self.sqlite.display()))?;
        let sent = child.stdin.take().unwrap().write_all(sql.as_bytes());
        let output = child
            .wait_with_output()
            .map_err(|error| error.to_string())?;
        if !output.status.success() {
            return Err(format!(
                "SQLite/FTS5 ({database}) {}: {}",
                output.status,
                String::from_utf8_lossy(&output.stderr)
            ));
        }
        sent.map_err(|error| error.to_string())?;
        String::from_utf8(output.stdout).map_err(|error| error.to_string())
    }

    fn snapshot(&self) -> Proof<Snapshot> {
        let mut notes = Snapshot::new();
        let diagnostics = inspect(self.root(), |path, contents| {
            if path.chars().any(unsafe_for_output) {
                return Err(Error::Invalid("expected a terminal-safe relative path"));
            }
            notes.insert(path.to_owned(), contents.to_owned());
            Ok(())
        })
        .map_err(|error| error.to_string())?;
        if !diagnostics.is_empty() {
            return Err(format!("incomplete Notebook inspection: {diagnostics:?}"));
        }
        Ok(notes)
    }

    fn rows(&self, database: &str, filter: &str, limit: &str) -> Proof<Vec<Row>> {
        let sql = format!(
            "SELECT hex(path), line_no, hex(body) FROM search_lines {filter}
             ORDER BY path COLLATE BINARY, line_no {limit};"
        );
        let output = self.sql(database, true, &sql)?;
        Ok(output
            .lines()
            .map(|row| {
                let (path, rest) = row.split_once('\t').unwrap();
                let (line, body) = rest.split_once('\t').unwrap();
                (decode_hex(path), line.parse().unwrap(), decode_hex(body))
            })
            .collect())
    }

    fn prepare(&self, notes: &Snapshot) -> Proof<()> {
        match fs::remove_file(self.fixture.scratch().join(SHADOW)) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.to_string()),
        }
        let mut sql = format!("BEGIN;\n{SCHEMA}\n");
        let mut expected = Vec::new();
        for (path, contents) in notes {
            let sql_path = sql_text(path);
            for (offset, body) in contents.lines().enumerate() {
                let line = offset + 1;
                writeln!(
                    sql,
                    "INSERT INTO search_lines VALUES ({sql_path}, {line}, {});",
                    sql_text(body)
                )
                .unwrap();
                expected.push((path.clone(), line, body.to_owned()));
            }
        }
        sql.push_str(
            "INSERT INTO search_lines(search_lines) VALUES ('integrity-check');
             COMMIT;
             PRAGMA integrity_check;",
        );
        if self.sql(SHADOW, false, &sql)? != "ok\n" {
            return Err("SQLite integrity check failed".to_owned());
        }
        if self.rows(SHADOW, "", "")? != expected {
            return Err("shadow database rows differ from Markdown".to_owned());
        }
        Ok(())
    }

    fn publish(&self, notes: &Snapshot) -> Proof<()> {
        if self.snapshot()? != *notes {
            return Err("Markdown changed before publication".to_owned());
        }
        let scratch = self.fixture.scratch();
        fs::rename(scratch.join(SHADOW), scratch.join(PUBLISHED)).map_err(|error| error.to_string())
    }

    fn rebuild(&self) -> Proof<()> {
        let notes = self.snapshot()?;
        self.prepare(&notes)?;
        self.publish(&notes)
    }

    fn literal_parity(&self, phrase: &str) -> Vec<(String, usize)> {
        let mut rows = self
            .rows(
                PUBLISHED,
                &format!("WHERE instr(body, {}) > 0", sql_text(phrase)),
                &format!("LIMIT {}", MAX_HITS + 1),
            )
            .unwrap();
        let source = search(self.root(), OsStr::new(phrase)).unwrap();
        assert!(source.diagnostics.is_empty());
        assert_eq!(rows.len() > MAX_HITS, source.truncated, "{phrase:?}");
        rows.truncate(MAX_HITS);
        assert_eq!(rows.len(), source.hits.len(), "{phrase:?}");
        rows.into_iter()
            .zip(source.hits)
            .map(|((path, line, body), hit)| {
                let start = body.find(phrase).unwrap();
                assert_eq!(hit.excerpt, excerpt(&body, start..start + phrase.len()));
                assert_eq!((path.as_str(), line), hit.key());
                (path, line)
            })
            .collect()
    }

    fn fts(&self, expression: &str) -> Vec<(String, usize)> {
        self.rows(
            PUBLISHED,
            &format!("WHERE search_lines MATCH {}", sql_text(expression)),
            "",
        )
        .unwrap()
        .into_iter()
        .map(|(path, line, _)| (path, line))
        .collect()
    }
}

// SQL receives only hex digits from source text. Hex output also round-trips NUL and tabs.
fn sql_text(text: &str) -> String {
    let mut literal = "CAST(X'".to_owned();
    for byte in text.bytes() {
        write!(literal, "{byte:02x}").unwrap();
    }
    literal.push_str("' AS TEXT)");
    literal
}

fn decode_hex(hex: &str) -> String {
    let bytes = (0..hex.len())
        .step_by(2)
        .map(|offset| u8::from_str_radix(&hex[offset..offset + 2], 16).unwrap())
        .collect();
    String::from_utf8(bytes).unwrap()
}

#[test]
#[ignore = "requires an explicit FTS5-capable SQLite CLI via RKN_TEST_SQLITE"]
fn clean_rebuild_and_search_semantics() {
    let proof = IndexProof::new();
    proof.copy_examples();
    assert_eq!(proof.snapshot().unwrap().len(), 4);
    write_literal_notes(proof.root());
    let punctuation = "don't'); DROP TABLE search_lines; --";
    fs::write(
        proof.root().join("O'Brien.md"),
        format!("\0\t{punctuation}\r\n"),
    )
    .unwrap();
    let before = inventory(proof.root());
    let friday = [
        ("Projects/Atlas/Meeting notes.md".to_owned(), 7),
        ("Projects/Atlas/種.md".to_owned(), 3),
    ];

    proof.rebuild().unwrap();
    let initial = proof.rows(PUBLISHED, "", "").unwrap();
    fs::remove_file(proof.fixture.scratch().join(PUBLISHED)).unwrap();
    proof.rebuild().unwrap();
    assert_eq!(proof.rows(PUBLISHED, "", "").unwrap(), initial);
    assert_eq!(proof.literal_parity("Friday"), friday);
    assert_eq!(proof.fts("Friday"), friday);
    assert!(proof.literal_parity("friday").is_empty());
    assert_eq!(proof.fts("friday"), friday);
    assert_eq!(proof.literal_parity("rida"), friday);
    assert!(proof.fts("rida").is_empty());
    assert_eq!(proof.literal_parity(" café.* ").len(), 4);
    assert_eq!(proof.fts("\" café.* \"").len(), 8);
    assert_eq!(proof.literal_parity(" cafe\u{301}.* ").len(), 1);
    assert_eq!(
        proof.literal_parity(punctuation),
        [("O'Brien.md".to_owned(), 1)]
    );
    assert_eq!(inventory(proof.root()), before);

    for count in [MAX_HITS, MAX_HITS + 1] {
        fs::write(proof.root().join("a.md"), "hit hit\n".repeat(count - 1)).unwrap();
        fs::write(proof.root().join("b.md"), "hit").unwrap();
        let before = inventory(proof.root());
        proof.rebuild().unwrap();
        assert_eq!(proof.literal_parity("hit").len(), MAX_HITS);
        assert_eq!(inventory(proof.root()), before);
    }
}

#[test]
#[ignore = "requires an explicit FTS5-capable SQLite CLI via RKN_TEST_SQLITE"]
fn rebuild_after_external_edit_delete_and_rename() {
    let proof = IndexProof::new();
    proof.copy_examples();
    proof.rebuild().unwrap();
    let atlas = proof.root().join("Projects/Atlas");
    let meeting = atlas.join("Meeting notes.md");
    let edited = fs::read_to_string(&meeting)
        .unwrap()
        .replace("Friday", "Sunday");
    fs::write(&meeting, edited).unwrap();
    let before = inventory(proof.root());
    proof.rebuild().unwrap();
    assert_eq!(
        proof.literal_parity("Sunday"),
        [("Projects/Atlas/Meeting notes.md".to_owned(), 7)]
    );
    assert_eq!(
        proof.literal_parity("Friday"),
        [("Projects/Atlas/種.md".to_owned(), 3)]
    );
    assert_eq!(proof.fts("Sunday"), proof.literal_parity("Sunday"));
    assert_eq!(proof.fts("Friday"), proof.literal_parity("Friday"));
    assert_eq!(inventory(proof.root()), before);

    fs::remove_file(atlas.join("種.md")).unwrap();
    let before = inventory(proof.root());
    proof.rebuild().unwrap();
    assert!(proof.literal_parity("Friday").is_empty());
    assert!(proof.fts("Friday").is_empty());
    assert!(
        proof
            .rows(PUBLISHED, "", "")
            .unwrap()
            .iter()
            .all(|row| !row.0.ends_with("種.md"))
    );
    assert_eq!(inventory(proof.root()), before);

    fs::rename(meeting, atlas.join("Renamed.md")).unwrap();
    let before = inventory(proof.root());
    proof.rebuild().unwrap();
    let renamed = "Projects/Atlas/Renamed.md";
    assert_eq!(proof.literal_parity("Sunday"), [(renamed.to_owned(), 7)]);
    assert_eq!(proof.fts("Sunday"), proof.literal_parity("Sunday"));
    assert!(
        proof
            .rows(PUBLISHED, "", "")
            .unwrap()
            .iter()
            .all(|row| !row.0.ends_with("Meeting notes.md"))
    );
    assert!(
        matches!(resolve(proof.root(), OsStr::new("n42")).unwrap(), Resolution::Found(path) if path == renamed)
    );
    assert_eq!(inventory(proof.root()), before);
}

#[test]
#[ignore = "requires an explicit FTS5-capable SQLite CLI via RKN_TEST_SQLITE"]
fn refuses_partial_or_superseded_publication() {
    let proof = IndexProof::new();
    proof.copy_examples();
    proof.rebuild().unwrap();
    let published = proof.fixture.scratch().join(PUBLISHED);
    let good = fs::read(&published).unwrap();
    let good_rows = proof.rows(PUBLISHED, "", "").unwrap();
    let invalid = proof.root().join("invalid.md");
    let unsafe_path = proof.root().join("bidi\u{202e}.md");
    let link = proof.root().join("symlink.md");
    fs::write(&invalid, b"\xff").unwrap();
    fs::write(&unsafe_path, "unsafe path").unwrap();
    symlink("Inbox.md", &link).unwrap();
    let before = inventory(proof.root());
    let error = proof.rebuild().unwrap_err();
    for name in [
        "incomplete Notebook inspection",
        "invalid.md",
        "bidi",
        "symlink.md",
    ] {
        assert!(error.contains(name), "{error}");
    }
    assert!(!proof.fixture.scratch().join(SHADOW).exists());
    assert_eq!(fs::read(&published).unwrap(), good);
    assert_eq!(inventory(proof.root()), before);
    for path in [invalid, unsafe_path, link] {
        fs::remove_file(path).unwrap();
    }

    let inbox = proof.root().join("Inbox.md");
    let permissions = fs::metadata(&inbox).unwrap().permissions();
    fs::set_permissions(&inbox, Permissions::from_mode(0o000)).unwrap();
    if File::open(&inbox).is_err_and(|error| error.kind() == io::ErrorKind::PermissionDenied) {
        let error = proof.rebuild().unwrap_err();
        assert!(error.contains("incomplete Notebook inspection") && error.contains("Inbox.md"));
        assert_eq!(fs::read(&published).unwrap(), good);
    }
    fs::set_permissions(&inbox, permissions).unwrap();

    fs::write(&inbox, "staged edit").unwrap();
    let notes = proof.snapshot().unwrap();
    let before = inventory(proof.root());
    proof.prepare(&notes).unwrap();
    assert_eq!(inventory(proof.root()), before);
    assert_eq!(fs::read(&published).unwrap(), good);
    assert_eq!(proof.rows(PUBLISHED, "", "").unwrap(), good_rows);

    // Change bytes without changing the indexed lines. Publication rechecks the exact source.
    fs::write(&inbox, "staged edit\n").unwrap();
    let before = inventory(proof.root());
    assert_eq!(
        proof.publish(&notes).unwrap_err(),
        "Markdown changed before publication"
    );
    assert_eq!(fs::read(&published).unwrap(), good);
    assert_eq!(inventory(proof.root()), before);

    proof.rebuild().unwrap();
    assert_eq!(
        proof.literal_parity("staged edit"),
        [("Inbox.md".to_owned(), 1)]
    );
    assert_eq!(inventory(proof.root()), before);
}

#[test]
#[ignore = "requires an explicit FTS5-capable SQLite CLI via RKN_TEST_SQLITE"]
fn recovers_missing_corrupt_and_unfinished_databases() {
    let proof = IndexProof::new();
    proof.copy_examples();
    let before = inventory(proof.root());
    proof.rebuild().unwrap();
    let expected = proof.rows(PUBLISHED, "", "").unwrap();
    let published = proof.fixture.scratch().join(PUBLISHED);
    let good = fs::read(&published).unwrap();
    for bad_bytes in [&good[..100], b"not a SQLite database"] {
        fs::write(&published, bad_bytes).unwrap();
        assert!(proof.rows(PUBLISHED, "", "").is_err());
        proof.rebuild().unwrap();
        assert_eq!(proof.rows(PUBLISHED, "", "").unwrap(), expected);
        assert_eq!(inventory(proof.root()), before);
    }

    // Closing this CLI session with an open transaction leaves no committed index.
    let previous = fs::read(&published).unwrap();
    let unfinished =
        format!("BEGIN;\n{SCHEMA}\nINSERT INTO search_lines VALUES ('partial.md', 1, 'partial');");
    proof.sql(SHADOW, false, &unfinished).unwrap();
    assert!(proof.fixture.scratch().join(SHADOW).is_file());
    assert!(proof.rows(SHADOW, "", "").is_err());
    assert_eq!(fs::read(&published).unwrap(), previous);
    proof.rebuild().unwrap();
    assert_eq!(proof.rows(PUBLISHED, "", "").unwrap(), expected);
    assert!(!proof.fixture.scratch().join(SHADOW).exists());
    assert_eq!(inventory(proof.root()), before);

    fs::remove_file(&published).unwrap();
    assert!(proof.rows(PUBLISHED, "", "").is_err());
    proof.rebuild().unwrap();
    assert_eq!(proof.rows(PUBLISHED, "", "").unwrap(), expected);
    assert_eq!(inventory(proof.root()), before);
}
