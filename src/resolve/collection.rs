use super::{Resolution, frontmatter, parse_id, resolve_matches, valid_id};
use crate::{
    Error, Notebook, directory_metadata, regular_metadata, same_generation, same_identity, utf8,
};
use std::ffi::OsStr;
use std::fs::Metadata;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

mod mount;

const RECORD: &str = "experimental-collection.txt";
const RECORD_LIMIT: &str = "experimental collection identity record is too large";
const INVALID_RECORD: Error =
    Error::Invalid("invalid or missing experimental collection identity record");
const BOUNDARY: &str = "incomplete inspection at the collection filesystem boundary";

/// Resolve a note in one of two explicitly supplied experimental collections.
pub fn experimental_resolve(
    root_a: &Path,
    root_b: &Path,
    collection_id: &OsStr,
    note_id: &OsStr,
) -> Result<Resolution, Error> {
    let collection_id = collection_id
        .to_str()
        .filter(|id| valid_id(id))
        .ok_or(Error::Invalid(
            "expected a valid experimental collection ID",
        ))?;
    let note_id = parse_id(note_id)?;
    let a = Notebook::open(root_a).map_err(root_error)?;
    let b = Notebook::open(root_b).map_err(root_error)?;
    let a_identity = mount::metadata(&a, Path::new("."))?;
    let b_identity = b.directory.metadata()?;

    // Compare directory identities along both paths to catch spelling aliases
    // and containment even on case-insensitive filesystems.
    for (identity, other) in [(&a_identity, &b), (&b_identity, &a)] {
        for ancestor in other.root.ancestors() {
            if same_identity(identity, &directory_metadata(ancestor).map_err(root_error)?) {
                return Err(Error::Invalid("collection roots alias or overlap"));
            }
        }
    }

    let (id_a, record_a) = identity_record(&a, mount::metadata)?;
    let (id_b, record_b) = identity_record(&b, mount::metadata)?;
    if id_a == id_b {
        return Err(Error::Invalid("duplicate collection ID"));
    }
    let (selected, selected_identity, other_identity) = if collection_id == id_a {
        (&a, a_identity, b_identity)
    } else if collection_id == id_b {
        (&b, b_identity, a_identity)
    } else {
        return Err(Error::Invalid("unknown collection ID"));
    };

    let records = [(&a, &record_a), (&b, &record_b)];
    check_records(records, mount::metadata)?;
    let resolution = inspect_selected(
        selected,
        note_id,
        &selected_identity,
        &other_identity,
        |relative| mount::metadata(selected, relative),
    )?;
    check_records(records, mount::metadata)?;
    Ok(resolution)
}

fn check_records(
    records: [(&Notebook, &Metadata); 2],
    entry_metadata: impl Fn(&Notebook, &Path) -> Result<Metadata, Error>,
) -> Result<(), Error> {
    for (notebook, before) in records {
        notebook.check_inspection_root()?;
        let guarded = entry_metadata(notebook, Path::new(RECORD)).map_err(|_| Error::Stale)?;
        let current = regular_metadata(&notebook.root.join(RECORD)).map_err(|_| Error::Stale)?;
        check_snapshot(&guarded, &current)?;
        check_snapshot(before, &current)?;
    }
    Ok(())
}

fn root_error(error: Error) -> Error {
    match error {
        Error::Stale => error,
        _ => Error::Invalid("unsafe or unavailable collection root"),
    }
}

fn identity_record(
    notebook: &Notebook,
    entry_metadata: impl Fn(&Notebook, &Path) -> Result<Metadata, Error>,
) -> Result<(String, Metadata), Error> {
    let guarded = entry_metadata(notebook, Path::new(RECORD)).map_err(|_| INVALID_RECORD)?;
    let path = notebook.root.join(RECORD);
    let before = regular_metadata(&path).map_err(|_| INVALID_RECORD)?;
    check_snapshot(&guarded, &before)?;
    let mut remaining = super::MAX_ID_BYTES + 1;
    let (after, bytes) = notebook
        .snapshot_with_limit(&path, Some(&mut remaining), RECORD_LIMIT)
        .map_err(|error| match error {
            Error::Stale | Error::Invalid(RECORD_LIMIT) => error,
            _ => INVALID_RECORD,
        })?;
    check_snapshot(&before, &after)?;
    let id = utf8(&bytes)
        .map_err(|_| INVALID_RECORD)?
        .strip_suffix('\n')
        .filter(|id| valid_id(id))
        .ok_or(INVALID_RECORD)?;
    Ok((id.to_owned(), after))
}

fn inspect_selected(
    notebook: &Notebook,
    note_id: &str,
    selected: &Metadata,
    other: &Metadata,
    mount_metadata: impl Fn(&Path) -> Result<Metadata, Error>,
) -> Result<Resolution, Error> {
    notebook.check_inspection_root()?;
    let mut snapshots = vec![(Path::new(".").to_owned(), selected.clone())];
    let mut matches = Vec::new();
    let diagnostics = notebook.inspect_with(
        |entry, relative| {
            // Guard every entry before DirEntry::file_type can fall back to stat.
            let metadata = mount_metadata(relative)?;
            check_boundary(&metadata, selected.dev(), (other.dev(), other.ino()))?;
            let path = notebook.root.join(relative);
            let is_dir = Notebook::inspect_entry(entry, relative, |name| {
                notebook.check_parent(&path)?;
                let before = regular_metadata(&path)?;
                let (after, bytes) = notebook.snapshot(&path)?;
                check_snapshot(&before, &after)?;
                if frontmatter(utf8(&bytes)?)?.id == Some(note_id) {
                    matches.push(name.to_owned());
                }
                snapshots.push((relative.to_owned(), after));
                Ok(())
            })?;
            if is_dir {
                snapshots.push((relative.to_owned(), metadata));
            }
            Ok(is_dir)
        },
        is_boundary_error,
    )?;
    if diagnostics
        .iter()
        .any(|item| is_boundary_error(&item.error))
    {
        return Err(Error::Invalid(BOUNDARY));
    }
    notebook.check_inspection_root()?;
    if diagnostics.is_empty() {
        // Directory changes can introduce or remove matches after enumeration.
        // Recheck both the directories and the notes used to infer uniqueness.
        for (relative, before) in snapshots.into_iter().rev() {
            let after = mount_metadata(&relative)?;
            check_snapshot(&before, &after)?;
        }
    }
    Ok(resolve_matches(matches, diagnostics, |path| path))
}

fn is_boundary_error(error: &Error) -> bool {
    matches!(error, Error::Invalid(BOUNDARY))
}

fn check_boundary(entry: &Metadata, device: u64, other: (u64, u64)) -> Result<(), Error> {
    if entry.dev() != device || (entry.is_dir() && (entry.dev(), entry.ino()) == other) {
        return Err(Error::Invalid(BOUNDARY));
    }
    Ok(())
}

fn check_snapshot(before: &Metadata, after: &Metadata) -> Result<(), Error> {
    if !same_generation(before, after) {
        return Err(Error::Stale);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;
    use std::fs;
    use std::time::Duration;

    fn fixture_metadata(notebook: &Notebook, relative: &Path) -> Result<Metadata, Error> {
        Ok(fs::symlink_metadata(notebook.root.join(relative))?)
    }

    #[test]
    fn rejects_foreign_directory_identity_and_device() {
        let selected = Fixture::new();
        let foreign = Fixture::new();
        let selected = fs::metadata(selected.root.as_path()).unwrap();
        let foreign = fs::metadata(foreign.root.as_path()).unwrap();
        assert_eq!(selected.dev(), foreign.dev());
        let other = (foreign.dev(), foreign.ino());
        assert!(check_boundary(&selected, selected.dev(), other).is_ok());
        assert!(is_boundary_error(
            &check_boundary(&foreign, selected.dev(), other).unwrap_err()
        ));
        assert!(is_boundary_error(
            &check_boundary(&selected, selected.dev() ^ 1, other).unwrap_err()
        ));
    }

    #[test]
    fn rejects_synthetic_mount_and_root_alias_before_descending() {
        let selected = Fixture::new();
        let foreign = Fixture::new();
        let nested = Path::new("private-root");
        let file = Path::new("private-file.md");
        let private_note = nested.join("private-harbor.md");
        fs::create_dir(selected.root.join(nested)).unwrap();
        for note in [file, &private_note] {
            fs::write(selected.root.join(note), b"---\nid: private\n---\n").unwrap();
        }
        fs::write(selected.root.join("public.md"), b"---\nid: public\n---\n").unwrap();
        let notebook = Notebook::open(&selected.root).unwrap();
        let selected = notebook.directory.metadata().unwrap();
        let foreign = fs::metadata(&foreign.root).unwrap();
        let inspect = |probe: &dyn Fn(&Path) -> Result<Metadata, Error>| {
            inspect_selected(&notebook, "private", &selected, &foreign, probe)
        };
        let valid = inspect(&|path| fixture_metadata(&notebook, path));
        assert!(matches!(valid, Ok(Resolution::Duplicate(paths)) if paths.len() == 2));

        // The same-device directory mount can expose a subtree with a different
        // inode from the foreign root. A file mount can also share the device.
        for crossing in [nested, file] {
            let result = inspect(&|path: &Path| {
                assert!(crossing != nested || path != private_note);
                if path == crossing {
                    return Err(Error::Invalid(BOUNDARY));
                }
                fixture_metadata(&notebook, path)
            });
            assert!(matches!(result, Err(Error::Invalid(BOUNDARY))));
        }

        let alias = inspect(&|path: &Path| {
            assert_ne!(path, private_note);
            if path == nested {
                return Ok(foreign.clone());
            }
            fixture_metadata(&notebook, path)
        });
        assert!(matches!(alias, Err(Error::Invalid(BOUNDARY))));
    }

    #[test]
    fn rechecking_records_rejects_an_in_place_change_in_the_other_root() {
        let a = Fixture::new();
        let b = Fixture::new();
        let changed_record = b.root.join(RECORD);
        fs::write(a.root.join(RECORD), b"fen\n").unwrap();
        fs::write(&changed_record, b"bay\n").unwrap();
        let a = Notebook::open(&a.root).unwrap();
        let b = Notebook::open(&b.root).unwrap();
        let (_, before_a) = identity_record(&a, fixture_metadata).unwrap();
        let (_, before_b) = identity_record(&b, fixture_metadata).unwrap();
        let records = [(&a, &before_a), (&b, &before_b)];
        check_records(records, fixture_metadata).unwrap();

        fs::write(&changed_record, b"fen\n").unwrap();
        let file = fs::File::options()
            .write(true)
            .open(changed_record)
            .unwrap();
        file.set_modified(before_b.modified().unwrap() - Duration::from_secs(2))
            .unwrap();
        let after = file.metadata().unwrap();
        assert!(same_identity(&before_b, &after));
        assert_eq!(before_b.len(), after.len());
        assert!(matches!(
            check_records(records, fixture_metadata),
            Err(Error::Stale)
        ));
    }

    #[test]
    fn guards_each_identity_record_before_reading_and_during_recheck() {
        let a = Fixture::new();
        let b = Fixture::new();
        fs::write(a.root.join(RECORD), b"fen\n").unwrap();
        fs::write(b.root.join(RECORD), b"harbor\n").unwrap();
        let a = Notebook::open(&a.root).unwrap();
        let b = Notebook::open(&b.root).unwrap();
        for blocked in [&a, &b] {
            let (_, before_a) = identity_record(&a, fixture_metadata).unwrap();
            let (_, before_b) = identity_record(&b, fixture_metadata).unwrap();
            let records = [(&a, &before_a), (&b, &before_b)];
            check_records(records, fixture_metadata).unwrap();
            let guard = |notebook: &Notebook, relative: &Path| {
                assert_eq!(relative, Path::new(RECORD));
                if notebook.root == blocked.root {
                    return Err(Error::Invalid(BOUNDARY));
                }
                fixture_metadata(notebook, relative)
            };
            assert!(matches!(check_records(records, guard), Err(Error::Stale)));

            // An accepted oversized file would reach the distinct read limit.
            let path = blocked.root.join(RECORD);
            let original = fs::read(&path).unwrap();
            fs::write(&path, [b'x'; 4096]).unwrap();
            assert!(matches!(
                identity_record(blocked, fixture_metadata),
                Err(Error::Invalid(RECORD_LIMIT))
            ));
            assert_eq!(
                identity_record(blocked, guard).unwrap_err().to_string(),
                INVALID_RECORD.to_string()
            );
            fs::write(path, original).unwrap();
        }
    }
}
