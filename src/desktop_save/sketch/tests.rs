use super::*;
use crate::fixture::Fixture;
use std::os::unix::fs::symlink;

const NOTE: &str = "Field/Trip.md";
const SOURCE: &str = "\u{feff}field notes\r\n\toriginal  ";
const ASSET: &str = "rkn-sketch-0123456789abcdef0123456789abcdef.svg";
const EMPTY: &str = "</metadata>\n</svg>\n";
const DOT: &str = "M0.300 2.000A0.700 0.700 0 0 1 1.700 2.000A0.700 0.700 0 0 1 0.300 2.000Z";
const EDGE_DOT: &str =
    "M-3.700 600.000A3.700 3.700 0 0 1 3.700 600.000A3.700 3.700 0 0 1 -3.700 600.000Z";
const STRIP: &str = "M1.700 2.001L3.700 600.006L-3.700 599.994L0.300 1.999Z";

fn drawing() -> String {
    format!(
        "{}[[[10,20,14],[0,6000,74],[0,6000,74]]]</metadata>\n<path d=\"{DOT}{EDGE_DOT}{STRIP}{EDGE_DOT}\"/>\n</svg>\n",
        svg::OPEN
    )
}

fn fixture() -> (Fixture, EditableSource) {
    let fixture = Fixture::new();
    fs::create_dir(fixture.root.join("Field")).unwrap();
    fs::write(fixture.root.join(NOTE), SOURCE).unwrap();
    let directory = File::open(&fixture.root).unwrap();
    let snapshot = EditableSource::capture(&fixture.root, &directory, NOTE).unwrap();
    (fixture, snapshot)
}

#[test]
fn validates_prototype_svg_and_rejects_unsafe_or_out_of_bounds_content() {
    let valid = drawing();
    assert!(svg::valid(&valid));
    assert!(svg::valid(&format!("{}[]{EMPTY}", svg::OPEN)));
    for (from, to) in [
        ("<path d=", "<path onload=\"run()\" d="),
        (
            "<path d=",
            "<image href=\"https://example.invalid/\"/><path d=",
        ),
        ("</svg>", "<script/></svg>"),
        ("<metadata", "<!-- comment --><metadata"),
        ("#182525", "url(https://example.invalid/)"),
        ("[[[10", "[[[[10"),
        ("10,20,14", "10,20,014"),
        ("10,20,14", "10,20,13"),
        ("10,20,14", "9601,20,14"),
        ("10,20,14", "10,6001,14"),
        ("10,20,14", "10,20,15e0"),
        ("0.300 2.000", "999.300 2.000"),
        ("0.300 2.000", "0.3001 2.000"),
        ("0.300 2.000", "NaN 2.000"),
        ("0.700 0.700 0 0 1", "0.700 0.700 0 1 1"),
        (STRIP, ""),
        ("/>", "/><path d=\"\"/>"),
    ] {
        assert!(!svg::valid(&valid.replacen(from, to, 1)), "{to:?}");
    }
    assert!(!svg::valid(&format!(
        "{valid}{}",
        " ".repeat(svg::MAX_BYTES)
    )));
    let repeated_dots = |strokes: usize, points: usize| {
        let stroke = format!("[{}[10,20,14]]", "[10,20,14],".repeat(points - 1));
        let metadata = format!("[{}{stroke}]", format!("{stroke},").repeat(strokes - 1));
        let path = format!("<path d=\"{}\"/>\n", DOT.repeat(points));
        format!(
            "{}{metadata}</metadata>\n{}</svg>\n",
            svg::OPEN,
            path.repeat(strokes)
        )
    };
    assert!(svg::valid(&repeated_dots(8, 1024)));
    assert!(!svg::valid(&repeated_dots(9, 1024)));
    assert!(!svg::valid(&repeated_dots(1, 1025)));
    assert!(!svg::valid(&repeated_dots(129, 1)));
}

#[test]
fn publishes_exact_siblings_and_preserves_markdown_and_orphans() {
    let (fixture, note) = fixture();
    let svg = drawing();
    let asset = note.publish_sketch(&svg).unwrap();
    let second = note.publish_sketch(&svg).unwrap();
    assert_ne!(second, asset);
    assert!(asset_name(&asset).is_ok());
    assert_eq!(
        fs::read(fixture.root.join("Field").join(&asset)).unwrap(),
        svg.as_bytes()
    );
    assert_eq!(note.read_sketch(&asset).unwrap(), svg);
    assert_eq!(
        fs::read(fixture.root.join(NOTE)).unwrap(),
        SOURCE.as_bytes()
    );
    assert_eq!(fs::read_dir(fixture.root.join("Field")).unwrap().count(), 3);
}

#[test]
fn exclusive_collision_and_uncertain_sync_preserve_existing_entries() {
    let (fixture, note) = fixture();
    let path = fixture.root.join("Field").join(ASSET);
    let svg = drawing();
    let result = note.publish_sketch_as(&svg, ASSET, |_| Err(io::Error::other("sync failure")));
    assert!(matches!(
        result,
        Err(Error::CommittedDurabilityUnconfirmed(_))
    ));
    assert_eq!(fs::read(&path).unwrap(), svg.as_bytes());
    assert_eq!(note.read_sketch(ASSET).unwrap(), svg);

    let other = format!("{}[]{EMPTY}", svg::OPEN);
    let result = note.publish_sketch_as(&other, ASSET, |_| panic!("collision reached sync"));
    assert!(
        matches!(result, Err(Error::Io(error)) if error.kind() == io::ErrorKind::AlreadyExists)
    );
    assert_eq!(fs::read(&path).unwrap(), svg.as_bytes());
    assert_eq!(fs::read_dir(fixture.root.join("Field")).unwrap().count(), 2);
}

#[test]
fn rejects_a_substituted_publication_even_if_the_bytes_match() {
    let (fixture, note) = fixture();
    let folder = fixture.root.join("Field");
    let target = folder.join(ASSET);
    let moved = folder.join("moved.svg");
    let svg = drawing();
    let result = note.publish_sketch_as(&svg, ASSET, |parent| {
        fs::rename(&target, &moved)?;
        fs::write(&target, &svg)?;
        parent.sync_all()
    });
    assert!(matches!(result, Err(Error::Unknown(_))));
    assert_eq!(fs::read(&moved).unwrap(), svg.as_bytes());
    assert_eq!(fs::read(&target).unwrap(), svg.as_bytes());
}

#[test]
fn rejects_non_sibling_non_regular_and_oversized_assets() {
    let (fixture, note) = fixture();
    let svg = drawing();
    let outside = fixture.root.join(ASSET);
    let asset = fixture.root.join("Field").join(ASSET);
    fs::write(&outside, &svg).unwrap();
    for name in [
        "Trip.md",
        "../rkn-sketch-0123456789abcdef0123456789abcdef.svg",
        &ASSET.to_uppercase(),
        ASSET,
    ] {
        assert!(note.read_sketch(name).is_err(), "{name}");
    }
    symlink(&outside, &asset).unwrap();
    assert!(note.read_sketch(ASSET).is_err());
    fs::remove_file(&asset).unwrap();
    fs::hard_link(&outside, &asset).unwrap();
    assert!(note.read_sketch(ASSET).is_err());
    fs::remove_file(&asset).unwrap();
    fs::create_dir(&asset).unwrap();
    assert!(note.read_sketch(ASSET).is_err());
    fs::remove_dir(&asset).unwrap();
    File::create(&asset)
        .unwrap()
        .set_len(svg::MAX_BYTES as u64 + 1)
        .unwrap();
    assert!(note.read_sketch(ASSET).is_err());
    fs::write(&asset, [0xff]).unwrap();
    assert!(note.read_sketch(ASSET).is_err());
    fs::rename(&asset, asset.with_file_name(ASSET.to_uppercase())).unwrap();
    fs::write(asset.with_file_name(ASSET.to_uppercase()), svg).unwrap();
    assert!(note.read_sketch(ASSET).is_err());
}

#[test]
fn rejects_changed_bytes_replaced_note_and_detached_parent() {
    let (fixture, note) = fixture();
    let svg = drawing();
    let asset = note.publish_sketch(&svg).unwrap();
    let path = fixture.root.join(NOTE);
    fs::write(&path, SOURCE.replace("original", "replaced")).unwrap();
    assert!(matches!(note.publish_sketch(&svg), Err(Error::Stale)));
    assert!(matches!(note.read_sketch(&asset), Err(Error::Stale)));
    fs::remove_file(&path).unwrap();
    fs::write(&path, SOURCE).unwrap();
    assert!(matches!(note.publish_sketch(&svg), Err(Error::Stale)));

    let selected = File::open(&fixture.root).unwrap();
    let note = EditableSource::capture(&fixture.root, &selected, NOTE).unwrap();
    let folder = fixture.root.join("Field");
    fs::rename(&folder, fixture.root.join("Moved")).unwrap();
    fs::create_dir(&folder).unwrap();
    fs::write(&path, SOURCE).unwrap();
    assert!(matches!(note.publish_sketch(&svg), Err(Error::Stale)));
    assert!(matches!(note.read_sketch(&asset), Err(Error::Stale)));
    assert!(fixture.root.join("Moved").join(asset).exists());
    assert_eq!(fs::read_dir(folder).unwrap().count(), 1);
}

#[test]
fn validates_shared_painted_svg_and_publishes_it_byte_for_byte() {
    let ink = include_str!("../../../desktop/tests/fixtures/everyday-ink/mixed.svg");
    assert!(svg::valid(ink));
    assert!(svg::valid(include_str!(
        "../../../desktop/tests/fixtures/everyday-ink/legacy.svg"
    )));
    for (from, to) in [
        (
            "fill=\"#f5c744\"",
            "fill=\"url(https://example.invalid/paint)\"",
        ),
        ("opacity=\"0.32\"", "opacity=\"0.31\""),
        ("500,600,180", "500,600,181"),
        ("\"#f5c744\",180,32", "\"#F5C744\",180,32"),
        ("9600,6000,987", "9601,6000,987"),
        ("9600,6000,987", "9600,6000,988"),
        ("M41.000 60.000", "M42.000 60.000"),
        ("width=\"960\"", "width=\"961\""),
        (
            "clipPathUnits=\"userSpaceOnUse\"",
            "clipPathUnits=\"objectBoundingBox\"",
        ),
        (" clip-path=\"url(#runeknowledge-ink-paper)\"", ""),
        (
            "url(#runeknowledge-ink-paper)",
            "url(https://example.invalid/ink.svg#paper)",
        ),
        ("<path", "<path onclick=\"run()\""),
    ] {
        assert!(ink.contains(from));
        assert!(!svg::valid(&ink.replacen(from, to, 1)), "{to:?}");
    }
    let (fixture, note) = fixture();
    let asset = note.publish_sketch(ink).unwrap();
    assert_eq!(
        fs::read(fixture.root.join("Field").join(&asset)).unwrap(),
        ink.as_bytes()
    );
    assert_eq!(note.read_sketch(&asset).unwrap(), ink);
    assert_eq!(
        fs::read(fixture.root.join(NOTE)).unwrap(),
        SOURCE.as_bytes()
    );
}
