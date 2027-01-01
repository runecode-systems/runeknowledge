use super::*;
use crate::fixture::Fixture;
use std::fs;
use std::os::unix::fs::symlink;

const SOURCE: &str = "Nested/Source.md";
const TARGET: &str = "Target.md";
const ORIGINAL: &str = "---\r\nid: source\r\n---\r\n[source](../Target.md)\r\nplain text\r\n";

fn notebook(root: &Path) -> File {
    fs::create_dir_all(root.join("Nested")).unwrap();
    fs::write(root.join(SOURCE), ORIGINAL).unwrap();
    fs::write(root.join(TARGET), "---\nid: target\n---\n").unwrap();
    File::open(root).unwrap()
}

fn scan(root: &Path, directory: &File) -> ListedBacklinks {
    backlinks_listed_with_sources(root, directory, &[SOURCE.into(), TARGET.into()], TARGET).unwrap()
}

#[test]
fn snapshot_authorizes_only_the_scanned_hit_and_preserves_the_original_rows() {
    let fixture = Fixture::new();
    let root = &fixture.root;
    let directory = notebook(root);
    let result = scan(root, &directory);
    let legacy =
        backlinks_listed(root, &directory, &[SOURCE.into(), TARGET.into()], TARGET).unwrap();
    for rows in [result.results(), &legacy] {
        assert_eq!(rows.hits.len(), 1);
        assert!(!rows.truncated);
        assert_eq!((rows.hits[0].path.as_str(), rows.hits[0].line), (SOURCE, 4));
    }
    let (contents, editable) = result
        .verify_source(root, &directory, SOURCE, 4, true)
        .unwrap();
    assert_eq!(contents, ORIGINAL);
    assert_eq!(editable.unwrap().source(), ORIGINAL);
    let (contents, editable) = result
        .verify_source(root, &directory, SOURCE, 4, false)
        .unwrap();
    assert_eq!(contents, ORIGINAL);
    assert!(editable.is_none());
    assert!(matches!(
        result.verify_source(root, &directory, SOURCE, 5, false),
        Err(Error::Stale)
    ));
}

#[test]
fn snapshot_rejects_mutation_even_when_a_link_still_matches() {
    let fixture = Fixture::new();
    let root = &fixture.root;
    let directory = notebook(root);
    let result = scan(root, &directory);
    fs::write(
        root.join(SOURCE),
        ORIGINAL.replace("plain text", "other text"),
    )
    .unwrap();
    assert!(matches!(
        result.verify_source(root, &directory, SOURCE, 4, false),
        Err(Error::Stale)
    ));

    let result = scan(root, &directory);
    fs::write(
        root.join(SOURCE),
        ORIGINAL.replace("[source]", "\r\n[source]"),
    )
    .unwrap();
    assert!(matches!(
        result.verify_source(root, &directory, SOURCE, 4, false),
        Err(Error::Stale)
    ));
    assert_eq!(scan(root, &directory).results().hits[0].line, 5);
}

#[test]
fn snapshot_rejects_identical_source_at_another_path_or_root_and_unsafe_substitution() {
    let fixture = Fixture::new();
    let root = &fixture.root;
    let directory = notebook(root);
    let result = scan(root, &directory);
    fs::write(root.join("Nested/Twin.md"), ORIGINAL).unwrap();
    assert!(
        result
            .verify_source(root, &directory, "Nested/Twin.md", 4, false)
            .is_err()
    );
    let other = Fixture::new();
    let other_directory = notebook(&other.root);
    assert!(matches!(
        result.verify_source(&other.root, &other_directory, SOURCE, 4, false),
        Err(Error::Stale)
    ));

    fs::rename(root.join(SOURCE), root.join("Nested/Original.md")).unwrap();
    fs::write(root.join(SOURCE), ORIGINAL).unwrap();
    assert!(matches!(
        result.verify_source(root, &directory, SOURCE, 4, false),
        Err(Error::Stale)
    ));
    fs::remove_file(root.join(SOURCE)).unwrap();
    symlink("Original.md", root.join(SOURCE)).unwrap();
    assert!(
        result
            .verify_source(root, &directory, SOURCE, 4, false)
            .is_err()
    );

    fs::rename(root, fixture.scratch().join("original-notebook")).unwrap();
    let replacement_directory = notebook(root);
    for directory in [&directory, &replacement_directory] {
        assert!(matches!(
            result.verify_source(root, directory, SOURCE, 4, false),
            Err(Error::Stale)
        ));
    }
}

fn rejects_case_only_rename(original: &str, renamed: &str, renamed_source: &str) {
    use std::os::unix::fs::MetadataExt;

    let fixture = Fixture::new();
    let root = &fixture.root;
    let directory = notebook(root);
    let original = root.join(original);
    let renamed = root.join(renamed);
    let inode = fs::metadata(&original).unwrap().ino();
    match fs::metadata(&renamed) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            eprintln!("skipped: fixture volume does not resolve case aliases");
            return;
        }
        alias => assert_eq!(alias.unwrap().ino(), inode),
    }

    let result = scan(root, &directory);
    // A two-step rename works even where renaming directly to an alias is a no-op.
    let temporary = root.join("rename-stage");
    fs::rename(&original, &temporary).unwrap();
    fs::rename(&temporary, &renamed).unwrap();
    let entries: Vec<_> = fs::read_dir(renamed.parent().unwrap())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert!(
        entries
            .iter()
            .any(|entry| entry == renamed.file_name().unwrap())
    );
    assert!(
        !entries
            .iter()
            .any(|entry| entry == original.file_name().unwrap())
    );
    assert_eq!(fs::metadata(&original).unwrap().ino(), inode);
    assert_eq!(fs::read_to_string(root.join(SOURCE)).unwrap(), ORIGINAL);

    let stale_paths = [SOURCE.into(), TARGET.into()];
    assert!(matches!(
        backlinks_listed_with_sources(root, &directory, &stale_paths, TARGET),
        Err(Error::Stale)
    ));
    let mut current_paths = [renamed_source.into(), TARGET.into()];
    current_paths.sort();
    let current = backlinks_listed_with_sources(root, &directory, &current_paths, TARGET).unwrap();
    for editable in [false, true] {
        assert!(matches!(
            result.verify_source(root, &directory, SOURCE, 4, editable),
            Err(Error::Stale)
        ));
        let (contents, source) = current
            .verify_source(root, &directory, renamed_source, 4, editable)
            .unwrap();
        assert_eq!(contents, ORIGINAL);
        assert_eq!(source.is_some(), editable);
    }
}

#[test]
fn snapshot_rejects_case_only_ancestor_rename() {
    rejects_case_only_rename("Nested", "nested", "nested/Source.md");
}

#[test]
fn snapshot_rejects_case_only_leaf_rename() {
    rejects_case_only_rename("Nested/Source.md", "Nested/source.md", "Nested/source.md");
}

#[test]
fn invalid_later_note_withholds_snapshots_even_after_truncation() {
    let fixture = Fixture::new();
    let root = &fixture.root;
    let directory = notebook(root);
    fs::write(
        root.join(SOURCE),
        "[source](../Target.md)\n".repeat(MAX_HITS + 1),
    )
    .unwrap();
    let result = scan(root, &directory);
    assert!(result.results().truncated);
    assert_eq!(result.results().hits.len(), MAX_HITS);
    assert!(
        result
            .verify_source(root, &directory, SOURCE, MAX_HITS + 1, false)
            .is_err()
    );
    fs::write(root.join("Z.md"), [0xff]).unwrap();
    let paths = [SOURCE.into(), TARGET.into(), "Z.md".into()];
    assert!(matches!(
        backlinks_listed_with_sources(root, &directory, &paths, TARGET),
        Err(Error::Invalid("expected valid UTF-8"))
    ));
}

#[test]
fn flat_scan_enumerates_only_returned_sources_and_reopen_checks_again() {
    use crate::search::take_exact_entry_checks;

    let fixture = Fixture::new();
    let root = &fixture.root;
    let directory = File::open(root).unwrap();
    let mut paths: Vec<_> = (0..1024)
        .map(|index| format!("Note{index:04}.md"))
        .collect();
    let link = "[target](Target.md)\n";
    for (index, path) in paths.iter().enumerate() {
        fs::write(root.join(path), if index % 2 == 0 { link } else { "" }).unwrap();
    }
    fs::write(root.join(TARGET), "").unwrap();
    paths.push(TARGET.into());
    // Enumeration can encounter unrelated names, but the scan must not open them.
    fs::write(root.join("Unlisted.md"), [0xff]).unwrap();

    take_exact_entry_checks();
    let result = backlinks_listed_with_sources(root, &directory, &paths, TARGET).unwrap();
    assert!(result.results.truncated);
    assert_eq!(result.results.hits.len(), MAX_HITS);
    assert_eq!(result.sources.len(), MAX_HITS);
    assert_eq!(take_exact_entry_checks(), MAX_HITS);
    assert_eq!(
        result
            .verify_source(root, &directory, &paths[0], 1, false)
            .unwrap()
            .0,
        link
    );
    assert_eq!(take_exact_entry_checks(), 1);
    assert!(matches!(
        result.verify_source(root, &directory, &paths[MAX_HITS * 2], 1, true),
        Err(Error::Stale)
    ));

    assert!(
        backlinks_listed(root, &directory, &paths, TARGET)
            .unwrap()
            .truncated
    );
    assert!(
        crate::search_listed(root, &directory, &paths, "target")
            .unwrap()
            .truncated
    );
    assert_eq!(take_exact_entry_checks(), 0);

    let result = backlinks_listed_with_sources(root, &directory, &paths, &paths[1]).unwrap();
    assert!(result.results.hits.is_empty());
    assert_eq!(take_exact_entry_checks(), 0);
}

#[test]
fn exact_confirmation_rejects_a_replacement_between_snapshots() {
    let fixture = Fixture::new();
    let root = &fixture.root;
    let directory = notebook(root);
    let mut remaining = MAX_INPUT_BYTES;
    let source = SearchSource::capture_bounded(
        root,
        &directory,
        SOURCE,
        (&mut remaining, MAX_INPUT_BYTES, INPUT_LIMIT),
        false,
    )
    .unwrap();
    fs::rename(root.join(SOURCE), root.join("Nested/Original.md")).unwrap();
    fs::write(root.join(SOURCE), ORIGINAL).unwrap();
    assert!(matches!(
        source.confirm_exact_path(root, &directory, SOURCE, INPUT_LIMIT),
        Err(Error::Stale)
    ));
}

#[test]
fn backlink_sources_use_the_full_scan_budget_instead_of_the_search_note_limit() {
    let fixture = Fixture::new();
    let root = &fixture.root;
    let directory = notebook(root);
    let target_bytes = fs::metadata(root.join(TARGET)).unwrap().len() as usize;
    let source_bytes = 16 * 1024 * 1024 - SOURCE.len() - TARGET.len() - target_bytes;
    let original = format!("{ORIGINAL}\n# Padding ");
    let mut padded = vec![b'x'; source_bytes];
    padded[..original.len()].copy_from_slice(original.as_bytes());
    fs::write(root.join(SOURCE), padded).unwrap();
    let source = File::options().write(true).open(root.join(SOURCE)).unwrap();

    let paths = [SOURCE.into(), TARGET.into()];
    let result = scan(root, &directory);
    let (contents, _) = result
        .verify_source(root, &directory, SOURCE, 4, false)
        .unwrap();
    assert_eq!(contents.len(), source_bytes);
    assert!(contents.starts_with(&original));
    let search = crate::search_listed(root, &directory, &paths, "source").unwrap();
    assert!(search.incomplete && search.hits.is_empty());

    source.set_len(source_bytes as u64 + 1).unwrap();
    assert!(matches!(
        backlinks_listed_with_sources(root, &directory, &paths, TARGET),
        Err(Error::Invalid(INPUT_LIMIT))
    ));
}
