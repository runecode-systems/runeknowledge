use super::{Fixture, fs, rkn};
use std::path::Path;
use std::process::Output;

const RECORD: &str = "experimental-collection.txt";
const HARBOR_NOTE: &str = "Tide log.md";

fn scoped(a: &Path, b: &Path, collection: &str, note: &str) -> Output {
    rkn()
        .arg("experimental-resolve")
        .arg(a)
        .arg(b)
        .args([collection, note])
        .output()
        .unwrap()
}

fn unavailable(output: Output, reason: &str) {
    assert!(!output.status.success(), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    let stderr = str::from_utf8(&output.stderr).unwrap();
    assert!(
        stderr.contains("unavailable") && stderr.contains(reason),
        "{stderr}"
    );
    for path in [HARBOR_NOTE, "private-harbor.md", "secret-root", RECORD] {
        assert!(!stderr.contains(path), "{stderr}");
    }
}

#[cfg(not(any(
    all(target_os = "macos", target_arch = "aarch64"),
    all(
        target_os = "linux",
        target_pointer_width = "64",
        any(target_arch = "x86_64", target_arch = "aarch64")
    )
)))]
#[test]
fn rejects_unqualified_target_without_disclosing_notes() {
    let a = Fixture::new();
    let b = Fixture::new();
    fs::write(a.root.join(RECORD), b"fen\n").unwrap();
    fs::write(b.root.join(RECORD), b"harbor\n").unwrap();
    fs::write(b.root.join(HARBOR_NOTE), b"---\nid: n42\n---\n").unwrap();
    fs::write(a.root.join("private-harbor.md"), b"---\nid: n42\n---\n").unwrap();
    unavailable(
        scoped(&a.root, &b.root, "fen", "n42"),
        "collection mount checking requires",
    );
}

#[cfg(any(
    all(target_os = "macos", target_arch = "aarch64"),
    all(
        target_os = "linux",
        target_pointer_width = "64",
        any(target_arch = "x86_64", target_arch = "aarch64")
    )
))]
mod supported {
    use super::*;
    use crate::{inventory, list, symlink};

    const FEN_NOTE: &str = "Field notes.md";

    fn fixture() -> Fixture {
        if cfg!(target_os = "macos") {
            Fixture::under(Path::new("/private/tmp"))
        } else {
            Fixture::new()
        }
    }

    fn copy_files(source: &Path, target: &Path, note: &str, suffix: &str) {
        fs::copy(source.join(RECORD), target.join(RECORD)).unwrap();
        fs::copy(source.join(format!("{note}{suffix}")), target.join(note)).unwrap();
    }

    fn found(output: Output, path: &str) {
        assert!(output.status.success(), "{output:?}");
        assert_eq!(output.stdout, format!("{path}\n").as_bytes());
        assert!(output.stderr.is_empty(), "{output:?}");
    }

    #[test]
    fn rename_copy_and_reopen_preserve_collection_scope_without_writes() {
        let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
        let source = examples.join("collection-scoped-resolve");
        let original = inventory(&source);
        let a = fixture();
        let b = fixture();
        copy_files(&source.join("fen"), &a.root, FEN_NOTE, ".fixture");
        copy_files(&source.join("harbor"), &b.root, HARBOR_NOTE, ".fixture");
        let a_initial = inventory(&a.root);
        let b_initial = inventory(&b.root);
        found(scoped(&a.root, &b.root, "fen", "n42"), FEN_NOTE);
        found(scoped(&a.root, &b.root, "harbor", "n42"), HARBOR_NOTE);
        assert_eq!(inventory(&a.root), a_initial);
        assert_eq!(inventory(&b.root), b_initial);

        let moved = "Revised field notes.md";
        fs::rename(a.root.join(FEN_NOTE), a.root.join(moved)).unwrap();
        let a_before_copy = inventory(&a.root);
        let fresh_a = fixture();
        let fresh_b = fixture();
        copy_files(&a.root, &fresh_a.root, moved, "");
        copy_files(&b.root, &fresh_b.root, HARBOR_NOTE, "");
        let fresh_a_before = inventory(fresh_a.scratch());
        let fresh_b_before = inventory(fresh_b.scratch());
        found(scoped(&fresh_a.root, &fresh_b.root, "fen", "n42"), moved);
        found(
            scoped(&fresh_a.root, &fresh_b.root, "harbor", "n42"),
            HARBOR_NOTE,
        );
        assert_eq!(inventory(fresh_a.scratch()), fresh_a_before);
        assert_eq!(inventory(fresh_b.scratch()), fresh_b_before);

        fs::remove_file(fresh_a.root.join(moved)).unwrap();
        let after_removal = inventory(fresh_a.scratch());
        unavailable(
            scoped(&fresh_a.root, &fresh_b.root, "fen", "n42"),
            "missing note",
        );
        assert_eq!(inventory(fresh_a.scratch()), after_removal);
        assert_eq!(inventory(fresh_b.scratch()), fresh_b_before);
        assert_eq!(inventory(&a.root), a_before_copy);
        assert_eq!(inventory(&b.root), b_initial);
        assert_eq!(inventory(&source), original);
        let listing = list(&examples, a.scratch());
        assert!(listing.status.success(), "{listing:?}");
        assert_eq!(listing.stdout, "Inbox.md\nProjects/Atlas/Decisions.md\nProjects/Atlas/Meeting notes.md\nProjects/Atlas/種.md\nstylus-prototype/README.md\n".as_bytes());
    }

    #[test]
    fn inspects_notes_only_in_the_selected_collection() {
        let a = fixture();
        let b = fixture();
        fs::write(a.root.join(RECORD), b"fen\n").unwrap();
        fs::write(b.root.join(RECORD), b"harbor\n").unwrap();
        let n42 = b"---\nid: n42\n---\n";
        let nested_note = "nested/Field notes.md";
        fs::create_dir(a.root.join("nested")).unwrap();
        fs::write(a.root.join(nested_note), n42).unwrap();
        fs::write(b.root.join(HARBOR_NOTE), n42).unwrap();
        fs::write(b.root.join("private-harbor.md"), [0xff]).unwrap();
        symlink(&a.root, b.root.join("private-directory")).unwrap();

        found(scoped(&b.root, &a.root, "fen", "n42"), nested_note);
        fs::write(a.root.join("copy.md"), n42).unwrap();
        unavailable(scoped(&a.root, &b.root, "fen", "n42"), "duplicate note");
        fs::write(a.root.join("invalid.md"), [0xff]).unwrap();
        unavailable(scoped(&a.root, &b.root, "fen", "n42"), "incomplete");
        fs::remove_file(a.root.join("copy.md")).unwrap();
        fs::remove_file(a.root.join("invalid.md")).unwrap();
        let linked = a.root.join("borrowed.md");
        symlink(b.root.join(HARBOR_NOTE), &linked).unwrap();
        unavailable(scoped(&a.root, &b.root, "fen", "n42"), "incomplete");
        fs::remove_file(&linked).unwrap();
        fs::hard_link(b.root.join(HARBOR_NOTE), &linked).unwrap();
        unavailable(scoped(&a.root, &b.root, "fen", "n42"), "incomplete");
    }

    #[test]
    fn requires_two_valid_distinct_collection_records_before_resolution() {
        let a = fixture();
        let b = fixture();
        let record = b.root.join(RECORD);
        fs::write(a.root.join(RECORD), b"fen\n").unwrap();
        fs::write(a.root.join(FEN_NOTE), b"---\nid: n42\n---\n").unwrap();
        fs::write(b.root.join(HARBOR_NOTE), b"---\nid: n42\n---\n").unwrap();
        fs::write(&record, b"harbor\n").unwrap();
        unavailable(
            scoped(&a.root, &b.root, "unknown", "n42"),
            "unknown collection",
        );
        for id in ["", "../fen", "bad id", "fen\nsecret-root", &"a".repeat(129)] {
            unavailable(scoped(&a.root, &b.root, id, "n42"), "collection ID");
        }
        unavailable(scoped(&a.root, &b.root, "fen", "../n42"), "note ID");

        fs::write(&record, b"fen\n").unwrap();
        for id in ["fen", "unknown"] {
            unavailable(scoped(&a.root, &b.root, id, "n42"), "duplicate collection");
        }
        for bytes in [
            b"harbor\nextra\n".as_slice(),
            b"../harbor\n",
            b" harbor\n",
            b"\xff\n",
            b"",
            &[b'x'; 4096],
        ] {
            fs::write(&record, bytes).unwrap();
            unavailable(scoped(&a.root, &b.root, "fen", "n42"), "identity record");
        }
        fs::remove_file(&record).unwrap();
        unavailable(scoped(&a.root, &b.root, "fen", "n42"), "identity record");
        symlink(a.root.join(RECORD), &record).unwrap();
        unavailable(scoped(&a.root, &b.root, "fen", "n42"), "identity record");
        fs::remove_file(&record).unwrap();
        fs::hard_link(a.root.join(RECORD), &record).unwrap();
        unavailable(scoped(&a.root, &b.root, "fen", "n42"), "identity record");
    }

    #[test]
    fn rejects_unsafe_aliased_and_overlapping_roots() {
        let a = fixture();
        fs::write(a.root.join(RECORD), b"fen\n").unwrap();
        let alias = a.scratch().join("secret-root");
        let nested = a.root.join("secret-root");
        symlink(&a.root, &alias).unwrap();
        fs::create_dir(&nested).unwrap();
        fs::write(nested.join(RECORD), b"harbor\n").unwrap();
        for (first, second) in [
            (a.root.as_path(), a.root.as_path()),
            (a.root.as_path(), nested.as_path()),
            (nested.as_path(), a.root.as_path()),
            (a.root.as_path(), alias.as_path()),
            (a.root.as_path(), Path::new("relative-secret-root")),
            (a.root.as_path(), &a.root.join("../notebook")),
            (a.root.as_path(), &a.scratch().join("absent-secret-root")),
        ] {
            unavailable(scoped(first, second, "fen", "n42"), "root");
        }
        // On case-insensitive volumes, different path spellings can name the same
        // directory or its ancestor without using a symlink.
        let case_alias = a.root.with_file_name("NOTEBOOK");
        if case_alias.is_dir() {
            unavailable(scoped(&a.root, &case_alias, "fen", "n42"), "root");
            unavailable(
                scoped(&a.root, &case_alias.join("secret-root"), "fen", "n42"),
                "root",
            );
        }
    }
}
