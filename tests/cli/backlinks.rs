use super::{Fixture, inventory, rkn};
use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;
use std::process::Output;

fn backlinks(root: &Path, id: &str) -> Output {
    rkn().arg("backlinks").arg(root).arg(id).output().unwrap()
}

fn assert_output(out: Output, code: i32, stdout: &str, stderr: &str) {
    assert_eq!(out.status.code(), Some(code));
    assert_eq!(out.stdout, stdout.as_bytes());
    assert_eq!(out.stderr, stderr.as_bytes());
}

#[test]
fn finds_the_fictional_example_without_mutating_it() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
    let before = inventory(&root);
    assert_output(
        backlinks(&root, "n42"),
        0,
        "Projects/Atlas/Decisions.md\t5\n",
        "",
    );
    assert_eq!(inventory(&root), before);
}

#[test]
fn resolves_nested_escaped_and_unicode_destinations_with_original_lines() {
    let fixture = Fixture::new();
    let root = &fixture.root;
    fs::create_dir_all(root.join("Notes/Sub")).unwrap();
    fs::write(root.join("Notes/種 (#1).md"), "---\nid: target\n---\n").unwrap();
    fs::write(
        root.join("Notes/Sub/source.md"),
        concat!(
            "\u{feff}---\r\ntype: test\r\n---\r\n",
            "See [encoded](../%E7%A8%AE%20%28%231%29.md#heading) twice [again](../種%20(%231).md).\r\n",
            "\r\n",
            "[angle](<../種 (#1).md>) is a different destination.\r\n",
            "See [escaped \\] label](.././種%20\\(%231\\).md).\r\n",
            "See [angle](<../種 (%231).md>).\r\n",
            "\r\n",
            "[scheme](https://example.invalid/Notes/種%20(%231).md)\n",
            "[absolute](/Notes/種%20(%231).md) [network](//Notes/種%20(%231).md)\n",
            "[escape](../../../Notes/種%20(%231).md) [wrong case](../種%20(%231).MD)\n",
            "[separator](..%2F種%20(%231).md) [backslash](..%5C種%20(%231).md)\n",
            "[encoded traversal](%2e%2e/種%20(%231).md) [invalid percent](../種%20(%231).md%ZZ)\n",
            "[invalid UTF-8](../種%20(%231).md%FF) [query](../種%20(%231).md?x)\n",
            "[one decode](../%25E7%25A8%25AE%20(%231).md) [control](../種%20(%231).md%00)\n",
            "[directory](../種%20(%231).md/.) [fragment only](#section)\n",
        ),
    ).unwrap();
    fs::write(root.join("A.md"), "See [target](Notes/種%20(%231).md).\n").unwrap();
    fs::write(root.join("other.txt"), "[ignored](Notes/種%20(%231).md)\n").unwrap();
    let before = inventory(root);
    assert_output(
        backlinks(root, "target"),
        0,
        "A.md\t1\nNotes/Sub/source.md\t4\nNotes/Sub/source.md\t7\nNotes/Sub/source.md\t8\n",
        "",
    );
    assert_eq!(inventory(root), before);
}

#[test]
fn suppresses_markdown_literals_and_unsupported_constructs() {
    let fixture = Fixture::new();
    let root = &fixture.root;
    fs::write(root.join("T.md"), "---\nid: t\n---\n").unwrap();
    let source = [
        "`[inline](T.md)` and `` ` [different width](T.md) `` then [real](T.md)",
        "Across a `span",
        "[multiline code](T.md)` and [real](T.md)",
        "",
        "````rust",
        "[fenced](T.md)",
        "```",
        "[still fenced](T.md)",
        "```` trailing text",
        "[still fenced](T.md)",
        "`````",
        "[real](T.md)",
        "",
        "   ~~~ example",
        "[tilde fenced](T.md)",
        "  ~~~",
        "[real](T.md)",
        "",
        "    [indented](T.md)",
        "",
        "\t[tab indented](T.md)",
        "",
        r"\[escaped](T.md) ![image](T.md) [real](T.md)",
        "",
        "> ```",
        "> [quoted fence](T.md)",
        "> ```",
        "",
        "- opaque list",
        "[lazy continuation](T.md)",
        "",
        "![nested [fake](T.md)](image.png)",
        "",
        "![multiline image",
        "[hidden label link](T.md)](image.png)",
        "",
        "[reference]: T.md",
        "[reference]",
        "",
        "[title](T.md \"unsupported\")",
        "",
        "[real](T.md)",
        "",
        "<!--",
        "",
        "[HTML comment](T.md)",
        "-->",
    ];
    let expected: String = source
        .iter()
        .enumerate()
        .filter(|(_, line)| line.contains("[real]"))
        .map(|(line, _)| format!("source.md\t{}\n", line + 1))
        .collect();
    fs::write(root.join("source.md"), source.join("\n")).unwrap();
    fs::write(root.join("html.md"), "<pre>\n\n[raw](T.md)\n</pre>\n").unwrap();
    fs::write(
        root.join("nested.md"),
        "- list\n  ~~~\n\n  ~~~\n~~~\n[fenced](T.md)\n~~~\n",
    )
    .unwrap();
    fs::write(root.join("unclosed.md"), "~~~\n\n[fenced](T.md)\n").unwrap();
    assert_output(backlinks(root, "t"), 0, &expected, "");
}

#[test]
fn reflects_external_rename_edits_and_removal() {
    let fixture = Fixture::new();
    let root = &fixture.root;
    let target = root.join("target.md");
    let moved = root.join("moved.md");
    let source = root.join("source.md");
    fs::write(&target, "---\nid: move\n---\n").unwrap();
    fs::write(&source, "[target](target.md)\n").unwrap();
    assert_output(backlinks(root, "move"), 0, "source.md\t1\n", "");
    fs::rename(target, &moved).unwrap();
    let empty = "rkn: no backlinks in the supported Markdown subset\n";
    assert_output(backlinks(root, "move"), 0, "", empty);
    fs::write(&source, "[target](moved.md)\n").unwrap();
    assert_output(backlinks(root, "move"), 0, "source.md\t1\n", "");
    fs::write(source, "Removed the link.\n").unwrap();
    assert_output(backlinks(root, "move"), 0, "", empty);
    fs::remove_file(moved).unwrap();
    assert_output(
        backlinks(root, "move"),
        1,
        "",
        "rkn: note ID \"move\" was not found\n",
    );
}

#[test]
fn withholds_results_on_ambiguity_or_incomplete_inspection() {
    let fixture = Fixture::new();
    let root = &fixture.root;
    fs::write(root.join("source.md"), "[target](T.md)\n").unwrap();
    fs::write(root.join("T.md"), "---\nid: t\n---\n").unwrap();
    fs::write(root.join("A.md"), "---\nid: t\n---\n").unwrap();
    assert_output(
        backlinks(root, "t"),
        1,
        "",
        "rkn: duplicate note ID \"t\"\nrkn: \"A.md\"\nrkn: \"T.md\"\n",
    );
    let outside = fixture.scratch().join("outside.md");
    fs::write(&outside, "---\nid: t\n---\n").unwrap();
    symlink(&outside, root.join("link.md")).unwrap();
    fs::write(root.join("bad.md"), "---\nid: [bad]\n---\n").unwrap();
    fs::write(root.join("bad\u{202e}.md"), "[private text](T.md)\n").unwrap();
    let before = inventory(root);
    assert_output(
        backlinks(root, "t"),
        1,
        "",
        concat!(
            "rkn: incomplete Notebook inspection\n",
            "rkn: \"bad.md\": invalid frontmatter id\n",
            "rkn: \"bad\\u{202e}.md\": expected a terminal-safe relative path\n",
            "rkn: \"link.md\": symbolic links are unsafe\n",
        ),
    );
    assert_eq!(inventory(root), before);
    assert_output(
        backlinks(root, "bad/name"),
        2,
        "",
        "rkn: expected a valid experimental note ID\n",
    );
}

#[test]
fn bounds_scan_input_and_sorted_output() {
    let fixture = Fixture::new();
    let root = &fixture.root;
    fs::write(root.join("T.md"), "---\nid: t\n---\n").unwrap();
    fs::write(root.join("z.md"), "[last](T.md)\n").unwrap();
    fs::write(root.join("a.md"), "[first](T.md)\n".repeat(50)).unwrap();
    let expected: String = (1..=50).map(|line| format!("a.md\t{line}\n")).collect();
    assert_output(
        backlinks(root, "t"),
        1,
        &expected,
        "rkn: results truncated to 50 backlink lines\n",
    );
    fs::remove_file(root.join("z.md")).unwrap();
    assert_output(backlinks(root, "t"), 0, &expected, "");
    fs::File::create(root.join("huge.md"))
        .unwrap()
        .set_len(16 * 1024 * 1024 + 1)
        .unwrap();
    assert_output(
        backlinks(root, "t"),
        1,
        "",
        concat!(
            "rkn: incomplete Notebook inspection\n",
            "rkn: \"huge.md\": Notebook exceeds the backlinks input size limit\n",
        ),
    );
}
