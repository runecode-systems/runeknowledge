use super::{Fixture, fs, inventory, rkn, symlink};
use std::process::Output;

const SOURCE: &str = include_str!("../../examples/stable-link-rename/Source.md.fixture");
const TARGET: &str = include_str!("../../examples/stable-link-rename/Draft.md.fixture");
const RECORD: &str = include_str!("../../examples/stable-link-rename/experimental-link.txt");

fn notebook() -> Fixture {
    let fixture = Fixture::new();
    for (path, text) in [
        ("Source.md", SOURCE),
        ("Draft.md", TARGET),
        ("experimental-link.txt", RECORD),
    ] {
        fs::write(fixture.root.join(path), text).unwrap();
    }
    fixture
}

fn preview(fixture: &Fixture) -> Output {
    let before = inventory(fixture.scratch());
    let output = rkn()
        .arg("experimental-stable-link")
        .arg(&fixture.root)
        .current_dir(fixture.scratch())
        .output()
        .unwrap();
    assert_eq!(inventory(fixture.scratch()), before);
    output
}

fn unavailable(fixture: &Fixture, reason: &str) {
    let output = preview(fixture);
    assert!(!output.status.success(), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    let error = String::from_utf8(output.stderr).unwrap();
    assert!(
        error.contains("unavailable") && error.contains(reason),
        "{error}"
    );
}

#[test]
fn reopens_after_external_rename_from_the_copied_record_alone() {
    let fixture = notebook();
    let before = preview(&fixture);
    assert!(before.status.success(), "{before:?}");
    assert_eq!(
        before.stdout,
        b"stable backlink\tSource.md\t5\tDraft.md\nrepair preview\tcurrent\tDraft.md\n"
    );
    let ordinary_before = rkn()
        .arg("backlinks")
        .arg(&fixture.root)
        .arg("prototype-target")
        .output()
        .unwrap();
    assert!(ordinary_before.status.success(), "{ordinary_before:?}");
    assert_eq!(ordinary_before.stdout, b"Source.md\t5\n");

    let dest = "Archive/Final decision.md";
    fs::create_dir(fixture.root.join("Archive")).unwrap();
    fs::rename(fixture.root.join("Draft.md"), fixture.root.join(dest)).unwrap();

    let after = preview(&fixture);
    assert!(after.status.success(), "{after:?}");
    assert_eq!(
        after.stdout,
        b"stable backlink\tSource.md\t5\tArchive/Final decision.md\nrepair preview\tDraft.md\tArchive/Final%20decision.md\n"
    );
    assert_eq!(
        fs::read_to_string(fixture.root.join("Source.md")).unwrap(),
        SOURCE
    );
    assert_eq!(
        fs::read_to_string(fixture.root.join("experimental-link.txt")).unwrap(),
        RECORD
    );

    let ordinary = rkn()
        .arg("backlinks")
        .arg(&fixture.root)
        .arg("prototype-target")
        .output()
        .unwrap();
    assert!(ordinary.status.success(), "{ordinary:?}");
    assert!(ordinary.stdout.is_empty(), "{ordinary:?}");
}

#[test]
fn rejects_duplicate_and_missing_identities() {
    for (path, text, owner) in [
        ("Source.md", SOURCE, "source"),
        ("Draft.md", TARGET, "target"),
    ] {
        let fixture = notebook();
        fs::write(fixture.root.join("Copy.md"), text).unwrap();
        unavailable(&fixture, &format!("duplicate {owner}"));
        fs::remove_file(fixture.root.join("Copy.md")).unwrap();
        fs::remove_file(fixture.root.join(path)).unwrap();
        unavailable(&fixture, &format!("missing {owner}"));
    }
}

#[test]
fn rejects_changed_removed_ambiguous_and_inactive_anchors() {
    let link = "[Atlas decision](Draft.md)";
    for change in [
        "[Atlas choice](Draft.md)",
        "[Atlas decision](Elsewhere.md)",
        "The reference was removed.",
        "[Atlas decision](Draft.md)\n\n[Atlas decision](Draft.md)",
        "[Atlas decision](Draft.md)\n\n[Atlas decision](Elsewhere.md)",
        "```md\n[Atlas decision](Draft.md)\n```",
        "> [Atlas decision](Draft.md)",
        "![Atlas decision](Draft.md)",
    ] {
        let fixture = notebook();
        fs::write(fixture.root.join("Source.md"), SOURCE.replace(link, change)).unwrap();
        unavailable(&fixture, "anchor");
    }
}

#[test]
fn rejects_incomplete_inspections_and_outside_targets() {
    let fixture = notebook();
    let invalid = fixture.root.join("Unreadable.md");
    fs::write(&invalid, [0xff]).unwrap();
    unavailable(&fixture, "incomplete");
    fs::remove_file(invalid).unwrap();

    let outside = fixture.scratch().join("Outside.md");
    fs::rename(fixture.root.join("Draft.md"), &outside).unwrap();
    symlink(&outside, fixture.root.join("Moved.md")).unwrap();
    unavailable(&fixture, "incomplete");
}

#[test]
fn rejects_old_path_reuse_and_unsupported_rendering() {
    let fixture = notebook();
    fs::rename(fixture.root.join("Draft.md"), fixture.root.join("Final.md")).unwrap();
    fs::write(fixture.root.join("Draft.md"), "Another owner's note.").unwrap();
    unavailable(&fixture, "last-known path is occupied");
    fs::remove_file(fixture.root.join("Draft.md")).unwrap();
    fs::rename(
        fixture.root.join("Final.md"),
        fixture.root.join("Final#name.md"),
    )
    .unwrap();
    unavailable(&fixture, "destination");
}

#[test]
fn validates_the_portable_record() {
    let fixture = notebook();
    let path = fixture.root.join("experimental-link.txt");
    fs::write(&path, RECORD.replace("Draft.md", "../Draft.md")).unwrap();
    unavailable(&fixture, "last-known path");
    fs::write(path, format!("{RECORD}surplus\n")).unwrap();
    unavailable(&fixture, "record");
}

#[test]
fn uses_the_unique_anchor_instead_of_an_earlier_link_to_the_same_path() {
    let fixture = notebook();
    let source = SOURCE.replace(
        "[Atlas decision]",
        "[Another link](Draft.md)\n\n[Atlas decision]",
    );
    fs::write(fixture.root.join("Source.md"), source).unwrap();
    let output = preview(&fixture);
    assert!(output.status.success(), "{output:?}");
    assert!(
        output
            .stdout
            .starts_with(b"stable backlink\tSource.md\t7\tDraft.md\n")
    );
}

#[test]
fn validates_target_identity_without_parsing_its_body() {
    let fixture = notebook();
    fs::write(
        fixture.root.join("Draft.md"),
        b"---\nid: prototype-target\n---\n\xff",
    )
    .unwrap();
    let output = preview(&fixture);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        output.stdout,
        b"stable backlink\tSource.md\t5\tDraft.md\nrepair preview\tcurrent\tDraft.md\n"
    );
}

#[test]
fn previews_relative_to_the_source_directory() {
    let fixture = notebook();
    for folder in ["Project", "Project/Notes", "Project/Archive"] {
        fs::create_dir(fixture.root.join(folder)).unwrap();
    }
    fs::rename(
        fixture.root.join("Source.md"),
        fixture.root.join("Project/Notes/Source.md"),
    )
    .unwrap();
    fs::write(
        fixture.root.join("Project/Notes/Source.md"),
        SOURCE.replace("(Draft.md)", "(../Draft.md)"),
    )
    .unwrap();
    fs::write(
        fixture.root.join("experimental-link.txt"),
        RECORD.replace("Draft.md", "Project/Draft.md"),
    )
    .unwrap();
    fs::rename(
        fixture.root.join("Draft.md"),
        fixture.root.join("Project/Archive/Final decision.md"),
    )
    .unwrap();

    let output = preview(&fixture);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(output.stdout, b"stable backlink\tProject/Notes/Source.md\t5\tProject/Archive/Final decision.md\nrepair preview\t../Draft.md\t../Archive/Final%20decision.md\n");
}
