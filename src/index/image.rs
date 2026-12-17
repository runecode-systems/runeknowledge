use super::{Binding, IndexError, MAX_IMAGE_BYTES, MAX_SOURCE_BYTES, Snapshot, terminal_safe_path};
use crate::{
    Error, SearchHit, SearchResults, relative_path,
    search::{MAX_HITS, excerpt},
};
use rusqlite::{
    Connection, MAIN_DB, OpenFlags, config::DbConfig, limits::Limit, params, types::ValueRef,
};
use std::ffi::OsStr;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

const APPLICATION_ID: u32 = 0x524b4e49;
const VERSION: u32 = 1;
const MARKER: &str = "RuneKnowledge index";
const PAGE_BYTES: usize = 4096;
const CATALOG: &str = "SELECT type, name, tbl_name, sql FROM main.sqlite_schema ORDER BY rowid";
const FTS_CONFIG: &str = "SELECT k, v FROM main.search_lines_config ORDER BY k";

fn connection() -> rusqlite::Result<Connection> {
    let db = Connection::open_in_memory_with_flags(
        OpenFlags::SQLITE_OPEN_READ_WRITE
            | OpenFlags::SQLITE_OPEN_CREATE
            | OpenFlags::SQLITE_OPEN_NO_MUTEX
            | OpenFlags::SQLITE_OPEN_PRIVATE_CACHE
            | OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )?;
    for (flag, enabled) in [
        (DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true),
        (DbConfig::SQLITE_DBCONFIG_TRUSTED_SCHEMA, false),
        (DbConfig::SQLITE_DBCONFIG_WRITABLE_SCHEMA, false),
        (DbConfig::SQLITE_DBCONFIG_ENABLE_TRIGGER, false),
        (DbConfig::SQLITE_DBCONFIG_ENABLE_VIEW, false),
        (DbConfig::SQLITE_DBCONFIG_ENABLE_FTS3_TOKENIZER, false),
        (DbConfig::SQLITE_DBCONFIG_DQS_DML, false),
        (DbConfig::SQLITE_DBCONFIG_DQS_DDL, false),
        (DbConfig::SQLITE_DBCONFIG_ENABLE_ATTACH_CREATE, false),
        (DbConfig::SQLITE_DBCONFIG_ENABLE_ATTACH_WRITE, false),
    ] {
        require(db.set_db_config(flag, enabled)? == enabled)?;
    }
    // Extension loading starts disabled and is never enabled. SQLite only sees
    // in-memory databases and statements supplied by this module.
    db.execute_batch("PRAGMA temp_store = MEMORY;")?;
    Ok(db)
}

fn empty_database() -> rusqlite::Result<Connection> {
    let db = connection()?;
    db.pragma_update(Some("main"), "page_size", PAGE_BYTES as u32)?;
    db.pragma_update(
        Some("main"),
        "max_page_count",
        (MAX_IMAGE_BYTES / PAGE_BYTES as u64) as u32,
    )?;
    db.pragma_update(Some("main"), "application_id", APPLICATION_ID)?;
    db.pragma_update(Some("main"), "user_version", VERSION)?;
    db.execute_batch(
        "CREATE TABLE owner (
             id INTEGER PRIMARY KEY CHECK(id = 1), marker TEXT NOT NULL, root BLOB NOT NULL,
             device BLOB NOT NULL, inode BLOB NOT NULL
         ) STRICT;
         CREATE TABLE manifest (
             path TEXT PRIMARY KEY, contents BLOB NOT NULL
         ) STRICT, WITHOUT ROWID;
         CREATE VIRTUAL TABLE search_lines USING
             fts5(path UNINDEXED, line_no UNINDEXED, body, tokenize='unicode61');",
    )?;
    Ok(db)
}

pub(super) fn build(notes: &Snapshot, binding: &Binding) -> Result<Vec<u8>, IndexError> {
    encode(notes, binding).map_err(|error| {
        if error.sqlite_error_code() == Some(rusqlite::ErrorCode::DiskFull) {
            Error::Invalid("Notebook exceeds the cache image size limit").into()
        } else {
            io::Error::other("unable to build and validate the cache image").into()
        }
    })
}

fn encode(notes: &Snapshot, binding: &Binding) -> rusqlite::Result<Vec<u8>> {
    let (root, device, inode) = binding;
    let mut db = empty_database()?;
    let transaction = db.transaction()?;
    transaction.execute(
        "INSERT INTO owner VALUES (1, ?1, ?2, ?3, ?4)",
        params![
            MARKER,
            root.as_os_str().as_bytes(),
            &device.to_be_bytes(),
            &inode.to_be_bytes()
        ],
    )?;
    {
        let mut manifest = transaction.prepare("INSERT INTO manifest VALUES (?1, ?2)")?;
        let mut index = transaction.prepare("INSERT INTO search_lines VALUES (?1, ?2, ?3)")?;
        for (path, contents) in notes {
            manifest.execute(params![path, contents.as_bytes()])?;
            for (number, line) in contents.lines().enumerate() {
                index.execute(params![path, number as i64 + 1, line])?;
            }
        }
    }
    transaction.commit()?;
    let bytes = db.serialize(MAIN_DB)?.to_vec();
    drop(db);
    require(&decode(&bytes, binding)? == notes)?;
    Ok(bytes)
}

pub(super) fn decode(bytes: &[u8], binding: &Binding) -> rusqlite::Result<Snapshot> {
    validated_connection(bytes, binding).map(|(_, notes)| notes)
}

pub(super) fn search(
    bytes: &[u8],
    binding: &Binding,
    phrase: &str,
) -> rusqlite::Result<SearchResults> {
    let (db, _) = validated_connection(bytes, binding)?;
    let phrase = format!("\"{}\"", phrase.replace('"', "\"\""));
    let mut query = db.prepare(
        "SELECT path, line_no, snippet(search_lines, 2, '', '', '…', 16)
         FROM search_lines WHERE search_lines MATCH ?1 ORDER BY rowid LIMIT ?2",
    )?;
    let mut rows = query.query(params![phrase, (MAX_HITS + 1) as i64])?;
    let mut results = SearchResults::default();
    while let Some(row) = rows.next()? {
        if results.hits.len() == MAX_HITS {
            results.truncated = true;
            break;
        }
        let snippet = row
            .get_ref(2)?
            .as_str()
            .map_err(|_| rusqlite::Error::InvalidQuery)?;
        results.hits.push(SearchHit {
            path: row.get(0)?,
            line: row.get::<_, u32>(1)? as usize,
            excerpt: excerpt(snippet, 0..0),
        });
    }
    Ok(results)
}

fn validated_connection(
    bytes: &[u8],
    binding: &Binding,
) -> rusqlite::Result<(Connection, Snapshot)> {
    // The format fixes UTF-8, ordinary rollback-mode headers and 4 KiB pages.
    // Validate the envelope before passing external bytes to SQLite.
    require(
        bytes.len() >= PAGE_BYTES
            && bytes.len() as u64 <= MAX_IMAGE_BYTES
            && bytes.starts_with(b"SQLite format 3\0\x10\0\x01\x01\0")
            && bytes.len().is_multiple_of(PAGE_BYTES)
            && bytes[28..32] == ((bytes.len() / PAGE_BYTES) as u32).to_be_bytes()
            && bytes[56..60] == 1u32.to_be_bytes()
            && bytes[60..64] == VERSION.to_be_bytes()
            && bytes[68..72] == APPLICATION_ID.to_be_bytes(),
    )?;
    let mut db = connection()?;
    // SQLite parses the schema before the exact catalog comparison can run.
    // Leave room for the maximum source record plus SQLite record overhead.
    for (limit, ceiling) in [
        (
            Limit::SQLITE_LIMIT_LENGTH,
            (MAX_SOURCE_BYTES + PAGE_BYTES) as i32,
        ),
        (Limit::SQLITE_LIMIT_SCHEMA, 32),
        (Limit::SQLITE_LIMIT_SQL_LENGTH, 4096),
        (Limit::SQLITE_LIMIT_COLUMN, 32),
        (Limit::SQLITE_LIMIT_EXPR_DEPTH, 32),
        (Limit::SQLITE_LIMIT_PARSER_DEPTH, 64),
    ] {
        db.set_limit(limit, ceiling)?;
    }
    db.deserialize_read_exact(MAIN_DB, bytes, bytes.len(), true)?;
    db.execute_batch("PRAGMA query_only=ON;")?;

    // Compare the whole catalog, including shadow tables, before querying any
    // application objects or asking SQLite to run the FTS5 integrity callback.
    let expected = empty_database()?;
    same_rows(&db, &expected, CATALOG, 4)?;
    same_rows(&db, &expected, FTS_CONFIG, 2)?;
    check_owner(&db, binding)?;
    require(db.query_row("PRAGMA main.integrity_check(1)", [], |row| {
        Ok(row.get_ref(0)? == ValueRef::Text(b"ok"))
    })?)?;
    let notes = read_manifest(&db)?;
    check_lines(&db, &notes)?;
    Ok((db, notes))
}

fn same_rows(
    db: &Connection,
    expected: &Connection,
    query: &str,
    columns: usize,
) -> rusqlite::Result<()> {
    let mut actual_query = db.prepare(query)?;
    let mut expected_query = expected.prepare(query)?;
    let mut actual_rows = actual_query.query([])?;
    let mut expected_rows = expected_query.query([])?;
    while let Some(expected) = expected_rows.next()? {
        let actual = actual_rows.next()?.ok_or(rusqlite::Error::InvalidQuery)?;
        for column in 0..columns {
            require(actual.get_ref(column)? == expected.get_ref(column)?)?;
        }
    }
    require(actual_rows.next()?.is_none())
}

fn check_owner(db: &Connection, (root, device, inode): &Binding) -> rusqlite::Result<()> {
    let mut query = db.prepare("SELECT id, marker, root, device, inode FROM main.owner")?;
    let mut rows = query.query([])?;
    let row = rows.next()?.ok_or(rusqlite::Error::InvalidQuery)?;
    require(
        row.get_ref(0)? == ValueRef::Integer(1)
            && row.get_ref(1)? == ValueRef::Text(MARKER.as_bytes())
            && row.get_ref(2)? == ValueRef::Blob(root.as_os_str().as_bytes())
            && row.get_ref(3)? == ValueRef::Blob(&device.to_be_bytes())
            && row.get_ref(4)? == ValueRef::Blob(&inode.to_be_bytes()),
    )?;
    require(rows.next()?.is_none())
}

fn read_manifest(db: &Connection) -> rusqlite::Result<Snapshot> {
    let mut notes = Snapshot::new();
    let mut size = 0;
    let mut query = db.prepare("SELECT path, contents FROM main.manifest")?;
    let mut rows = query.query([])?;
    while let Some(row) = rows.next()? {
        let ValueRef::Text(path) = row.get_ref(0)? else {
            return Err(rusqlite::Error::InvalidQuery);
        };
        let ValueRef::Blob(contents) = row.get_ref(1)? else {
            return Err(rusqlite::Error::InvalidQuery);
        };
        size += path.len() + contents.len();
        require(size <= MAX_SOURCE_BYTES)?;
        let path = std::str::from_utf8(path).map_err(|_| rusqlite::Error::InvalidQuery)?;
        let contents = std::str::from_utf8(contents).map_err(|_| rusqlite::Error::InvalidQuery)?;
        require(
            relative_path(OsStr::new(path)).is_ok()
                && terminal_safe_path(path)
                && Path::new(path).extension() == Some(OsStr::new("md")),
        )?;
        require(notes.insert(path.to_owned(), contents.to_owned()).is_none())?;
    }
    Ok(notes)
}

fn check_lines(db: &Connection, notes: &Snapshot) -> rusqlite::Result<()> {
    let mut query =
        db.prepare("SELECT rowid, path, line_no, body FROM main.search_lines ORDER BY rowid")?;
    let mut rows = query.query([])?;
    let mut rowid = 0;
    for (path, contents) in notes {
        for (number, body) in contents.lines().enumerate() {
            rowid += 1;
            let row = rows.next()?.ok_or(rusqlite::Error::InvalidQuery)?;
            require(
                row.get_ref(0)? == ValueRef::Integer(rowid)
                    && row.get_ref(1)? == ValueRef::Text(path.as_bytes())
                    && row.get_ref(2)? == ValueRef::Integer(number as i64 + 1)
                    && row.get_ref(3)? == ValueRef::Text(body.as_bytes()),
            )?;
        }
    }
    require(rows.next()?.is_none())
}

fn require(condition: bool) -> rusqlite::Result<()> {
    if condition {
        Ok(())
    } else {
        Err(rusqlite::Error::InvalidQuery)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;

    #[test]
    fn bundled_fts_tokenizes_and_deserialization_is_read_only() {
        let fixture = Fixture::new();
        let binding = (fixture.root.clone(), 2, u64::MAX);
        let notes = Snapshot::from([
            ("empty.md".into(), String::new()),
            ("quoted'.md".into(), "Friday\0Monday\r\ncafé\n".into()),
        ]);
        let bytes = encode(&notes, &binding).unwrap();
        assert_eq!(decode(&bytes, &binding).unwrap(), notes);

        let mut db = connection().unwrap();
        db.deserialize_read_exact(MAIN_DB, bytes.as_slice(), bytes.len(), true)
            .unwrap();
        assert_eq!(
            db.execute("DELETE FROM manifest", [])
                .unwrap_err()
                .sqlite_error_code(),
            Some(rusqlite::ErrorCode::ReadOnly)
        );
        assert!(
            db.query_row("SELECT load_extension('disabled')", [], |_| Ok(()))
                .is_err()
        );
        for (term, expected) in [("friday", 1), ("monday", 1), ("cafe", 1), ("rida", 0)] {
            let matches: i64 = db
                .query_row(
                    "SELECT count(*) FROM search_lines WHERE search_lines MATCH ?1",
                    [term],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(matches, expected, "{term}");
        }
    }

    #[test]
    fn sqlite_rejects_an_overwide_schema_before_catalog_comparison() {
        let fixture = Fixture::new();
        let binding = (fixture.root.clone(), 1, 2);
        let mut db = empty_database().unwrap();
        let columns = (0..40)
            .map(|i| format!("col{i}"))
            .collect::<Vec<_>>()
            .join(", ");
        db.execute_batch(&format!("CREATE TABLE wide({columns});"))
            .unwrap();
        let bytes = db.serialize(MAIN_DB).unwrap();
        let error = decode(&bytes, &binding).unwrap_err();
        assert!(
            matches!(error, rusqlite::Error::SqliteFailure(..)),
            "expected SQLite to reject the schema while loading it, got {error:?}"
        );
    }

    #[test]
    fn in_memory_database_enforces_the_image_page_limit() {
        let db = empty_database().unwrap();
        assert_eq!(
            db.pragma_query_value(Some("main"), "max_page_count", |row| row.get::<_, i64>(0))
                .unwrap(),
            MAX_IMAGE_BYTES as i64 / PAGE_BYTES as i64
        );
    }
}
