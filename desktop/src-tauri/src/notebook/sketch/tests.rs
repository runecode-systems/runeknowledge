use super::*;
use crate::local_fs::LocalFs;
use crate::notebook::tests::{Scratch, select};
use std::fs;

const SVG: &str = concat!(
    "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 960 600\" fill=\"#182525\">\n",
    "<metadata id=\"runeknowledge-stylus-v1\">[]</metadata>\n</svg>\n",
);

#[test]
fn saved_reference_requires_the_exact_link_with_even_escape_parity() {
    let asset = "rkn-sketch-0123456789abcdef0123456789abcdef.svg";
    let link = format!("![Sketch]({asset})");
    for (source, expected) in [
        (link.clone(), true),
        (format!("before {link} after"), true),
        (format!(r"\\{link}"), true),
        (format!(r"\{link}"), false),
        (format!(r"\\\{link}"), false),
        (format!(r"\{link} and {link}"), true),
        (format!("![Sketch](./{asset})"), false),
        (format!("![Sketch]({asset} \"title\")"), false),
        (format!("![Sketch]({asset}.svg)"), false),
        (format!("![Other]({asset})"), false),
    ] {
        assert_eq!(has_saved_reference(&source, asset), expected, "{source}");
    }
}

#[test]
fn sketch_io_requires_a_current_revision_and_an_exact_saved_link_for_readback() {
    let scratch = Scratch::new();
    let path = "Sample.md";
    let other = "Other.md";
    fs::write(scratch.0.join(path), "original").unwrap();
    fs::write(scratch.0.join(other), "other").unwrap();
    let browser = Browser::new(LocalFs);
    let session = select(&browser, &scratch.0).session;
    let read_revision = |path: &str| {
        browser
            .read_note(&session, path, None)
            .unwrap()
            .revision
            .unwrap()
    };
    let revision = read_revision(path);

    assert_eq!(
        browser.publish_sketch("old", path, &revision, SVG),
        Err("inactive_session")
    );
    assert_eq!(
        browser.publish_sketch(&session, "./Sample.md", &revision, SVG),
        Err("unlisted_path")
    );
    assert_eq!(
        browser.publish_sketch(&session, path, "old", SVG),
        Err("stale_sketch_snapshot")
    );
    let guard = browser.operation().unwrap();
    assert_eq!(
        browser.publish_sketch(&session, path, &revision, SVG),
        Err("picker_busy")
    );
    drop(guard);

    let asset = browser
        .publish_sketch(&session, path, &revision, SVG)
        .unwrap();
    assert_eq!(
        browser.read_sketch(&session, path, &revision, &asset),
        Err("sketch_not_linked")
    );
    assert_eq!(
        browser.read_sketch(&session, path, &revision, &format!("./{asset}")),
        Err("invalid_sketch")
    );
    assert_eq!(fs::read(scratch.0.join(path)).unwrap(), b"original");

    // A missing sibling receives the same authorization decision before any open.
    let missing = "rkn-sketch-0123456789abcdef0123456789abcdef.svg";
    assert_eq!(
        browser.read_sketch(&session, path, &revision, missing),
        Err("sketch_not_linked")
    );
    let other_revision = read_revision(other);
    assert_eq!(
        browser.save(
            &session,
            other,
            &other_revision,
            &format!("![Sketch](./{asset})")
        ),
        SaveOutcome::Committed
    );
    let other_revision = read_revision(other);
    assert_eq!(
        browser.read_sketch(&session, other, &other_revision, &asset),
        Err("sketch_not_linked")
    );

    let source = format!("original\n\n![Sketch]({asset})\n");
    assert_eq!(
        browser.save(&session, path, &revision, &source),
        SaveOutcome::Committed
    );
    assert_eq!(
        browser.read_sketch(&session, path, &revision, &asset),
        Err("stale_sketch_snapshot")
    );
    let linked_revision = read_revision(path);
    assert_eq!(
        browser.read_sketch(&session, path, &linked_revision, &asset),
        Ok(SVG.to_owned())
    );
    assert_eq!(
        browser.read_sketch(&session, path, &revision, &asset),
        Err("stale_sketch_snapshot")
    );

    assert_eq!(
        browser.save(&session, other, &other_revision, &source),
        SaveOutcome::Committed
    );
    assert_eq!(
        browser.read_sketch(&session, other, &read_revision(other), &asset),
        Ok(SVG.to_owned())
    );
    fs::write(scratch.0.join(path), "external edit").unwrap();
    assert_eq!(
        browser.read_sketch(&session, path, &linked_revision, &asset),
        Err("source_changed")
    );
    assert!(scratch.0.join(asset).exists());
}
