use super::{Fixture, inventory, list, read, rkn};
use runeknowledge::{EditableSource, Error, Save};
use std::fs::{self, File};
use std::path::Path;
use std::process::Output;

const FILES: [(&str, &str); 4] = [
    ("Signal.md.fixture", "Signal.md"),
    ("notes/Lookout.md.fixture", "notes/Lookout.md"),
    ("media/lookout.svg", "media/lookout.svg"),
    ("media/signal.wav", "media/signal.wav"),
];
const PROBE: &str = "low tone";
const HIT: &[u8] = "Signal.md\t6\t0.00–0.25 s: low tone\n".as_bytes();
const LOOKOUT: &str = "notes/Lookout.md";
const RENAMED: &str = "notes/Lantern.md";
const FIRST_INK: &str = include_str!("../../desktop/tests/fixtures/everyday-ink/legacy.svg");
const SECOND_INK: &str = include_str!("../../desktop/tests/fixtures/everyday-ink/mixed.svg");

#[test]
fn portable_notebook_fresh_copy() {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("examples")
        .canonicalize()
        .unwrap();
    let project_before = inventory(&examples);
    let fixture = examples.join("portable-notebook");
    let original = Fixture::new();
    let copy = Fixture::new();

    for directory in ["media", "notes"] {
        fs::create_dir(original.root.join(directory)).unwrap();
        fs::create_dir(copy.root.join(directory)).unwrap();
    }
    for (source, path) in FILES {
        fs::copy(fixture.join(source), original.root.join(path)).unwrap();
    }
    let base = fs::read_to_string(fixture.join("notes/Lookout.md.fixture")).unwrap();
    let (current, revisions) = save_and_recover_ink(&original, &base);
    fs::rename(original.root.join(LOOKOUT), original.root.join(RENAMED)).unwrap();

    let original_before = inventory(&original.root);
    check_notebook(&original, &fixture, &current, &revisions);
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    check_fresh_index(&original);

    // Copy only the expected portable files, including the earlier SVG.
    let assets = revisions
        .each_ref()
        .map(|(asset, _)| format!("notes/{asset}"));
    for path in [
        "Signal.md",
        "media/lookout.svg",
        "media/signal.wav",
        RENAMED,
    ]
    .into_iter()
    .chain(assets.iter().map(String::as_str))
    {
        fs::copy(original.root.join(path), copy.root.join(path)).unwrap();
    }
    let copy_before = inventory(&copy.root);
    check_notebook(&copy, &fixture, &current, &revisions);
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    check_fresh_index(&copy);

    assert_eq!(inventory(&original.root), original_before);
    assert_eq!(inventory(&copy.root), copy_before);
    assert_eq!(
        stdout(list(&examples, original.scratch())),
        "Inbox.md\nProjects/Atlas/Decisions.md\nProjects/Atlas/Meeting notes.md\nProjects/Atlas/種.md\nstylus-prototype/README.md\n"
            .as_bytes()
    );
    assert_eq!(inventory(&examples), project_before);
}

fn save_and_recover_ink(notebook: &Fixture, base: &str) -> (String, [(String, &'static str); 2]) {
    assert_ne!(FIRST_INK, SECOND_INK);
    let root = &notebook.root;
    let directory = File::open(root).unwrap();
    let capture = || EditableSource::capture(root, &directory, LOOKOUT).unwrap();
    let note = capture();
    assert_eq!(note.source(), base);
    let first = note.publish_sketch(FIRST_INK).unwrap();
    let committed = format!("{base}\n![Signal ink]({first})\n");
    assert_eq!(note.save(&committed).unwrap(), Save::Committed);

    let stale = capture();
    let second = stale.publish_sketch(SECOND_INK).unwrap();
    assert_ne!(first, second);
    let next = format!("{base}\n![Signal ink]({second})\n");
    assert_eq!(stale.source(), committed);
    assert_eq!(fs::read(root.join(LOOKOUT)).unwrap(), committed.as_bytes());
    assert_eq!(stale.read_sketch(&first).unwrap(), FIRST_INK);
    assert_eq!(stale.read_sketch(&second).unwrap(), SECOND_INK);

    // Replace the note with identical bytes between asset publication and
    // attachment save. The original capture is stale even though the text agrees.
    let replacement = root.join("notes/lookout-replacement.tmp");
    fs::write(&replacement, &committed).unwrap();
    fs::rename(replacement, root.join(LOOKOUT)).unwrap();
    let before_failed_save = inventory(root);
    assert!(matches!(stale.save(&next), Err(Error::Stale)));
    assert_eq!(inventory(root), before_failed_save);

    let recaptured = capture();
    assert_eq!(recaptured.source(), committed);
    assert_eq!(recaptured.read_sketch(&first).unwrap(), FIRST_INK);
    assert_eq!(recaptured.read_sketch(&second).unwrap(), SECOND_INK);
    assert_eq!(recaptured.save(&next).unwrap(), Save::Committed);
    (next, [(first, FIRST_INK), (second, SECOND_INK)])
}

fn check_notebook(
    notebook: &Fixture,
    fixture: &Path,
    current: &str,
    revisions: &[(String, &str); 2],
) {
    let root = &notebook.root;
    assert_eq!(
        stdout(list(root, notebook.scratch())),
        b"Signal.md\nnotes/Lantern.md\n"
    );
    for (source, path) in FILES {
        let (path, expected) = if path == LOOKOUT {
            (RENAMED, current.as_bytes().to_vec())
        } else {
            (path, fs::read(fixture.join(source)).unwrap())
        };
        assert_eq!(fs::read(root.join(path)).unwrap(), expected, "{path}");
        if path.ends_with(".md") {
            assert_eq!(stdout(read(root, path, notebook.scratch())), expected);
        }
    }
    // Two directories, four ordinary files, two separately published SVGs,
    // and the root itself.
    assert_eq!(inventory(root).len(), 9);
    let directory = File::open(root).unwrap();
    let reopened = EditableSource::capture(root, &directory, RENAMED).unwrap();
    assert_eq!(reopened.source(), current);
    for (asset, svg) in revisions {
        assert_eq!(reopened.read_sketch(asset).unwrap(), *svg);
    }
    let [(earlier, _), (attached, _)] = revisions;
    assert!(!reopened.source().contains(earlier.as_str()));
    let attached_path = format!("notes/{attached}");

    for (note, link, target) in [
        (RENAMED, "[Signal transcription]", "Signal.md"),
        (RENAMED, "![Lookout sketch]", "media/lookout.svg"),
        (RENAMED, "[Signal recording]", "media/signal.wav"),
        (RENAMED, "![Signal ink]", attached_path.as_str()),
        ("Signal.md", "[Source recording]", "media/signal.wav"),
    ] {
        let note = root.join(note);
        let text = fs::read_to_string(&note).unwrap();
        let destination = text
            .lines()
            .find_map(|line| {
                line.strip_prefix(link)?
                    .strip_prefix('(')?
                    .strip_suffix(')')
            })
            .unwrap_or_else(|| panic!("missing {link} in {}", note.display()));
        let destination = Path::new(destination);
        assert!(destination.is_relative());
        let resolved = note
            .parent()
            .unwrap()
            .join(destination)
            .canonicalize()
            .unwrap();
        assert_eq!(resolved, root.join(target));
    }

    let svg = fs::read_to_string(root.join("media/lookout.svg")).unwrap();
    assert!(svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox="));
    assert!(svg.contains("<title>Lantern on a hilltop lookout</title>"));
    assert!(svg.contains("<path d=\"M 8,88 Q 80,24 152,88\""));
    assert!(svg.ends_with("</svg>\n"));
    check_pcm_signal(&fs::read(root.join("media/signal.wav")).unwrap());
    let transcription = fs::read_to_string(root.join("Signal.md")).unwrap();
    for event in [
        "0.00–0.25 s: low tone",
        "0.25–0.50 s: silence",
        "0.50–0.75 s: high tone",
    ] {
        assert!(transcription.lines().any(|line| line == event));
    }

    let inspect = |action, argument| {
        stdout(
            rkn()
                .arg(action)
                .arg(root)
                .arg(argument)
                .current_dir(notebook.scratch())
                .output()
                .unwrap(),
        )
    };
    assert_eq!(inspect("resolve", "lookout-note"), b"notes/Lantern.md\n");
    assert_eq!(inspect("resolve", "lookout-signal"), b"Signal.md\n");
    assert_eq!(
        inspect("backlinks", "lookout-signal"),
        b"notes/Lantern.md\t8\n"
    );
    // This whole-token literal occurs once on a short line in either search mode.
    assert_eq!(inspect("search", PROBE), HIT);
}

fn check_pcm_signal(wav: &[u8]) {
    // RIFF PCM, mono, 8 kHz and 16-bit. The three quarters of a second
    // contain a 400 Hz square wave, silence, and an 800 Hz square wave.
    let (header, pcm) = wav.split_at(44);
    assert_eq!(
        header,
        b"RIFF\x04\x2f\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x80\x3e\0\0\x02\0\x10\0data\xe0\x2e\0\0"
    );
    assert_eq!(pcm.len(), 12_000);
    for (index, sample) in pcm.as_chunks::<2>().0.iter().enumerate() {
        let expected = match index {
            0..2000 => {
                if index % 20 < 10 {
                    8192
                } else {
                    -8192
                }
            }
            2000..4000 => 0,
            _ => {
                if index % 10 < 5 {
                    8192
                } else {
                    -8192
                }
            }
        };
        assert_eq!(i16::from_le_bytes(*sample), expected, "sample {index}");
    }
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn check_fresh_index(notebook: &Fixture) {
    let index = notebook.scratch().join("index.sqlite");
    assert!(!index.exists());
    for (action, args, expected) in [
        ("rebuild", &[][..], &b"rebuilt\n"[..]),
        ("verify", &[][..], &b"current\n"[..]),
        ("search", &[PROBE][..], HIT),
    ] {
        assert_eq!(
            stdout(
                rkn()
                    .args(["index", action])
                    .arg(&notebook.root)
                    .arg(&index)
                    .args(args)
                    .current_dir(notebook.scratch())
                    .output()
                    .unwrap()
            ),
            expected
        );
    }
    assert!(index.is_file());
}

fn stdout(output: Output) -> Vec<u8> {
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
    output.stdout
}
