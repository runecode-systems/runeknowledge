use super::*;
use crate::local_fs::LocalFs;
use crate::notebook::tests::{Scratch, select};
use std::fs;

const SVG: &str = concat!(
    "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 960 600\" fill=\"#182525\">\n",
    "<metadata id=\"runeknowledge-stylus-v1\">[]</metadata>\n</svg>\n",
);

#[test]
fn saved_reference_requires_a_bare_sibling_link_with_even_escape_parity() {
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
        (format!("![Other]({asset})"), true),
    ] {
        assert_eq!(links_ink(&source, asset), expected, "{source}");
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

    let source = format!("original\n\n![Network diagram – 上]({asset})\n");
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

#[test]
fn titled_ink_reference_is_bounded_and_only_allows_a_bare_sibling() {
    let asset = "rkn-sketch-0123456789abcdef0123456789abcdef.svg";
    assert!(links_ink(&format!("![Sketch]({asset})"), asset));
    assert!(links_ink(
        &format!("before ![Meeting notes – 午後]({asset}) after"),
        asset
    ));
    for text in [
        format!("![Title](./{asset})"),
        format!("![Title](subdir/{asset})"),
        format!("![Title](../{asset})"),
        format!("[Title]({asset})"),
        format!("\\![Title]({asset})"),
        format!("![ ]({asset})"),
        format!("![New\nline]({asset})"),
        format!("![{}]({asset})", "x".repeat(121)),
        format!("![{}]({asset})", "𐐀".repeat(61)),
    ] {
        assert!(!links_ink(&text, asset), "{text}");
    }
}

#[test]
fn anchored_ink_uses_the_original_words_and_rejects_code_and_untrusted_links() {
    let asset = "rkn-sketch-0123456789abcdef0123456789abcdef.svg";
    let linked = format!("echo [echo café]({asset} \"Network &amp; &quot;hosts&quot;\") done");
    assert!(links_ink(&linked, asset));
    assert!(!links_ink(&format!("```md\n{linked}\n```"), asset));
    assert!(!links_ink(&format!("`{linked}`"), asset));
    assert!(!links_ink(&format!("    {linked}"), asset));
    assert!(!links_ink(&format!("---\n{linked}\n---"), asset));
    for text in [
        format!("![echo]({asset} \"Ink\")"),
        format!("\\[echo]({asset} \"Ink\")"),
        format!("[echo **styled**]({asset} \"Ink\")"),
        format!("[echo](../{asset} \"Ink\")"),
        format!("[echo]({asset} \"\")"),
        format!("[echo]({asset} \"Bad\"title\")"),
    ] {
        assert!(!links_ink(&text, asset), "{text}");
    }
}

#[test]
fn quoted_fences_are_literal_but_real_links_after_the_fence_are_eligible() {
    let asset = "rkn-sketch-0123456789abcdef0123456789abcdef.svg";
    let link = format!("[visible]({asset} \"Ink\")");
    for text in [
        format!("> ```md\n> {link}\n> ```"),
        format!("  > > ~~~~md\r\n >   > {link}\r\n  >> ~~~~"),
        format!("> ```\n>> ```\n> {link}\n> ```"),
        format!("> ```md\n> {link}\noutside"),
        format!("before ``unmatched ` {link} inside``"),
    ] {
        assert!(!links_ink(&text, asset), "{text}");
        assert!(links_ink(&format!("{text}\n> {link}"), asset), "{text}");
    }
}

#[test]
fn inline_code_continuations_and_quoted_list_fences_never_authorize_ink() {
    let asset = "rkn-sketch-0123456789abcdef0123456789abcdef.svg";
    let link = format!("[marker]({asset} \"Ink\")");
    for source in [
        format!("before ``one\n{link}\ntwo`` after"),
        format!("before ``one\r\n{link}\r\ntwo`` after"),
        format!("> - ```md\n>   {link}\n>   ```"),
        format!(">> 12. ~~~~md\n>>     {link}\n>>     ~~~~"),
    ] {
        assert!(!links_ink(&source, asset), "{source}");
        assert!(links_ink(&format!("{source}\n\n{link}"), asset), "{source}");
    }
    assert!(links_ink(&format!("unmatched ``\n\n{link}"), asset));
    assert!(links_ink(
        &format!("unmatched ``\nmismatched `\n{link}"),
        asset
    ));
}
