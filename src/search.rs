use crate::{
    EditableSource, Error, ListDiagnostic, Notebook, inspect, relative_path, same_generation,
};
use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs::{File, Metadata};
use std::io::Read;
use std::ops::Range;
use std::path::Path;
use std::sync::Arc;

const MAX_PHRASE_BYTES: usize = 96;
pub(crate) const MAX_HITS: usize = 50;
const MAX_EXCERPT_BYTES: usize = 160;
const BEFORE_BYTES: usize = 24;
const OMISSION: char = '…';

#[derive(Debug, PartialEq, Eq)]
pub struct SearchHit {
    pub path: String,
    pub line: usize,
    pub excerpt: String,
}

#[derive(Debug, Default)]
pub struct SearchResults {
    pub hits: Vec<SearchHit>,
    pub diagnostics: Vec<ListDiagnostic>,
    pub truncated: bool,
}

/// Search the Markdown source of an existing Notebook, returning up to 50 lines.
pub fn search(root: &Path, phrase: &OsStr) -> Result<SearchResults, Error> {
    let phrase = validate_phrase(phrase)?;
    let mut results = SearchResults::default();
    results.diagnostics = inspect(root, |path, contents| {
        // Preserve exact read paths without emitting formatting controls in a row.
        if path.chars().any(unsafe_for_output) {
            return Err(Error::Invalid("expected a terminal-safe relative path"));
        }
        results.scan(path, contents, |line| literal_match(line, phrase));
        Ok(())
    })?;
    Ok(results)
}

// Bound each read, total input and the bytes kept for verified source navigation.
const NOTE_BYTES: usize = 8 * 1024 * 1024;
const INPUT_BYTES: usize = 128 * 1024 * 1024;
const RETAINED_BYTES: usize = 16 * 1024 * 1024;

pub struct ListedSearch {
    pub hits: Vec<SearchHit>,
    pub truncated: bool,
    pub incomplete: bool,
    pub sources: BTreeMap<String, Arc<SearchSource>>,
}

pub struct SearchSource {
    // Keep the inode pinned even if the note is deleted or replaced.
    file: File,
    metadata: Metadata,
    contents: String,
}

/// Search the pinned Notebook's listed paths with scalar-by-scalar lowercase matching.
pub fn search_listed(
    root: &Path,
    directory: &File,
    paths: &[String],
    phrase: &str,
) -> Result<ListedSearch, Error> {
    let phrase = validate_phrase(OsStr::new(phrase))?;
    search_paths(root, directory, paths, phrase, RETAINED_BYTES)
}

fn search_paths(
    root: &Path,
    directory: &File,
    paths: &[String],
    phrase: &str,
    mut retained: usize,
) -> Result<ListedSearch, Error> {
    if paths.windows(2).any(|pair| pair[0] >= pair[1]) {
        return Err(Error::Invalid("expected sorted, unique Notebook paths"));
    }
    let notebook = Notebook {
        root: root.to_owned(),
        directory: directory.try_clone()?,
    };
    notebook.check_inspection_root()?;
    let mut input = INPUT_BYTES;
    let mut results = SearchResults::default();
    let mut incomplete = false;
    let mut sources = BTreeMap::new();
    let lowercase: Vec<_> = phrase.chars().map(char::to_lowercase).collect();
    for path in paths {
        let Ok(source) = SearchSource::capture(&notebook, path, &mut input) else {
            incomplete = true;
            continue;
        };
        let previous = results.hits.len();
        results.scan(path, &source.contents, |line| {
            lowercase_match(line, &lowercase)
        });
        if results.hits.len() > previous {
            if let Some(remaining) = retained.checked_sub(source.contents.len()) {
                retained = remaining;
                sources.insert(path.clone(), Arc::new(source));
            } else {
                incomplete = true;
            }
        }
    }
    notebook.check_inspection_root()?;
    // Rows without a verification snapshot cannot authorize source navigation.
    results.hits.retain(|hit| sources.contains_key(&hit.path));
    Ok(ListedSearch {
        hits: results.hits,
        truncated: results.truncated,
        incomplete,
        sources,
    })
}

impl SearchSource {
    fn capture(notebook: &Notebook, path: &str, input: &mut usize) -> Result<Self, Error> {
        relative_path(OsStr::new(path))?;
        let name = Path::new(path);
        if name.extension() != Some(OsStr::new("md")) || path.chars().any(unsafe_for_output) {
            return Err(Error::Invalid(
                "expected a terminal-safe relative Markdown path",
            ));
        }
        let target = notebook.root.join(name);
        let (mut file, metadata) = notebook.open_note(&target)?;
        let size = usize::try_from(metadata.len())
            .ok()
            .filter(|size| *size <= NOTE_BYTES && *size <= *input)
            .ok_or(Error::Invalid("desktop search input limit exceeded"))?;
        *input -= size;
        let mut bytes = Vec::with_capacity(size);
        (&mut file).take(metadata.len()).read_to_end(&mut bytes)?;
        notebook.check_parent(&target)?;
        if bytes.len() != size || !same_generation(&metadata, &crate::regular_metadata(&target)?) {
            return Err(Error::Stale);
        }
        let contents =
            String::from_utf8(bytes).map_err(|_| Error::Invalid("expected valid UTF-8"))?;
        Ok(Self {
            file,
            metadata,
            contents,
        })
    }

    /// Reread the exact result path and compare the pinned file generation and full UTF-8 source.
    pub fn verify(
        &self,
        root: &Path,
        directory: &File,
        path: &str,
        line: usize,
        editable: bool,
    ) -> Result<(String, Option<EditableSource>), Error> {
        let notebook = Notebook {
            root: root.to_owned(),
            directory: directory.try_clone()?,
        };
        let mut budget = NOTE_BYTES;
        let latest = Self::capture(&notebook, path, &mut budget)?;
        if !same_generation(&self.metadata, &latest.metadata)
            || self.contents != latest.contents
            || line
                .checked_sub(1)
                .and_then(|index| latest.contents.lines().nth(index))
                .is_none()
        {
            return Err(Error::Stale);
        }
        if editable
            && let Some(source) = EditableSource::from_verified(
                notebook,
                path,
                latest.file,
                latest.metadata,
                &latest.contents,
            )
        {
            return Ok((latest.contents, Some(source)));
        }
        Ok((latest.contents, None))
    }
}

pub(crate) fn validate_phrase(phrase: &OsStr) -> Result<&str, Error> {
    phrase
        .to_str()
        .filter(|phrase| {
            phrase.len() <= MAX_PHRASE_BYTES
                && !phrase.trim().is_empty()
                && !phrase.chars().any(unsafe_for_output)
        })
        .ok_or(Error::Invalid(
            "expected a UTF-8 search phrase of 1–96 bytes with non-whitespace text and no control characters",
        ))
}

impl SearchHit {
    fn key(&self) -> (&str, usize) {
        (&self.path, self.line)
    }
}

impl SearchResults {
    fn scan(&mut self, path: &str, contents: &str, matcher: impl Fn(&str) -> Option<Range<usize>>) {
        let mut lines = contents.lines();
        for number in 1.. {
            let key = (path, number);
            // Until a 51st hit is found, even a later-sorting line can prove truncation.
            if self.truncated && self.hits.last().is_some_and(|hit| key >= hit.key()) {
                break;
            }
            let Some(line) = lines.next() else { break };
            let Some(matched) = matcher(line) else {
                continue;
            };
            let index = self.hits.partition_point(|hit| hit.key() < key);
            if self.hits.len() == MAX_HITS {
                self.truncated = true;
                if index == MAX_HITS {
                    break;
                }
                self.hits.pop();
            }
            self.hits.insert(
                index,
                SearchHit {
                    path: path.to_owned(),
                    line: number,
                    excerpt: excerpt(line, matched),
                },
            );
        }
    }
}

fn literal_match(line: &str, phrase: &str) -> Option<Range<usize>> {
    line.find(phrase).map(|start| start..start + phrase.len())
}

fn lowercase_match(line: &str, phrase: &[std::char::ToLowercase]) -> Option<Range<usize>> {
    line.char_indices().find_map(|(start, _)| {
        let mut source = line[start..].chars();
        for expected in phrase {
            // Compare the whole lowercase mapping of each scalar as a unit.
            if !source.next()?.to_lowercase().eq(expected.clone()) {
                return None;
            }
        }
        Some(start..line.len() - source.as_str().len())
    })
}

pub(crate) fn unsafe_for_output(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{061c}' | '\u{200e}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{206f}')
}

fn visible(c: char) -> char {
    if unsafe_for_output(c) { '�' } else { c }
}

pub(crate) fn excerpt(line: &str, matched: Range<usize>) -> String {
    let mut excerpt = String::new();
    let mut before = String::new();
    for c in line[..matched.start].chars().rev().map(visible) {
        if before.len() + c.len_utf8() > BEFORE_BYTES {
            excerpt.push(OMISSION);
            break;
        }
        before.push(c);
    }
    excerpt.extend(before.chars().rev());
    excerpt.push_str(&line[matched.clone()]);

    for c in line[matched.end..].chars().map(visible) {
        if excerpt.len() > MAX_EXCERPT_BYTES {
            break;
        }
        excerpt.push(c);
    }
    // The original matched scalars can exceed the byte budget on their own.
    if excerpt.len() > MAX_EXCERPT_BYTES {
        excerpt.truncate(excerpt.floor_char_boundary(MAX_EXCERPT_BYTES - OMISSION.len_utf8()));
        excerpt.push(OMISSION);
    }
    excerpt
}

#[cfg(test)]
mod index_proof;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_finds_both_friday_fixture_lines_with_original_excerpts() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
        let directory = File::open(&root).unwrap();
        let listing = crate::list(&root).unwrap();
        let expected = search(&root, OsStr::new("Friday")).unwrap().hits;
        assert_eq!(expected.len(), 2);
        assert!(search(&root, OsStr::new("friday")).unwrap().hits.is_empty());
        assert_eq!(
            search_listed(&root, &directory, &listing.paths, "friday")
                .unwrap()
                .hits,
            expected
        );
    }

    #[test]
    fn desktop_matches_literal_scalars_at_original_byte_boundaries() {
        let fixture = crate::fixture::Fixture::new();
        let root = &fixture.root;
        let directory = File::open(root).unwrap();
        let original =
            "🧭 É.K FRIDAY  é.k friday \r\nÉ.K Friday\r\n🧭 E\u{301}.K Friday \r\n🧭 ÉxK Friday ";
        std::fs::write(root.join("A.md"), original).unwrap();
        let results = search_listed(root, &directory, &["A.md".into()], " é.k friday ").unwrap();
        assert_eq!(results.hits.len(), 1);
        assert_eq!(results.hits[0].line, 1);
        assert_eq!(results.hits[0].excerpt, "🧭 É.K FRIDAY  é.k friday ");

        for (line, query, matched) in [
            ("🧭ÉK.", "ék", Some(4..9)),
            ("🧭k", "K", Some(4..5)),
            ("ß", "ss", None),
            ("İ", "i\u{307}", None),
            ("E\u{301}", "é", None),
        ] {
            let lowercase: Vec<_> = query.chars().map(char::to_lowercase).collect();
            assert_eq!(lowercase_match(line, &lowercase), matched);
        }
    }

    #[test]
    fn desktop_clips_a_match_that_exceeds_the_excerpt_budget() {
        let phrase = "k".repeat(MAX_PHRASE_BYTES);
        let line = "K".repeat(MAX_PHRASE_BYTES);
        let lowercase: Vec<_> = phrase.chars().map(char::to_lowercase).collect();
        let matched = lowercase_match(&line, &lowercase).unwrap();
        assert_eq!(matched, 0..line.len());
        assert_eq!(excerpt(&line, matched), format!("{}…", "K".repeat(52)));
    }

    #[test]
    fn listed_search_shares_cli_order_validation_excerpts_and_hit_limit() {
        use crate::fixture::Fixture;
        use std::fs;
        let fixture = Fixture::new();
        let root = &fixture.root;
        let directory = File::open(root).unwrap();
        let phrase = " 雪 ";
        let first = format!("{}{}{}\r\n", "é".repeat(30), phrase, "🪴".repeat(100));
        fs::write(root.join("A.md"), first.repeat(49)).unwrap();
        fs::write(root.join("bad\u{202e}.md"), phrase).unwrap();
        for lines in [1, 2] {
            fs::write(root.join("種.md"), format!("{phrase}\n").repeat(lines)).unwrap();
            let listing = crate::list(root).unwrap();
            let cli = search(root, OsStr::new(phrase)).unwrap();
            let desktop = search_listed(root, &directory, &listing.paths, phrase).unwrap();
            assert_eq!(desktop.hits, cli.hits);
            assert_eq!(desktop.hits.len(), 50);
            assert_eq!(desktop.truncated, lines == 2);
            assert_eq!(desktop.truncated, cli.truncated);
            assert!(desktop.incomplete);
            assert_eq!(cli.diagnostics.len(), 1);
            assert_eq!(desktop.sources.len(), 2);
            assert!(desktop.hits[0].excerpt.len() <= MAX_EXCERPT_BYTES);
        }
        for invalid in [" ", "hit\n", &"雪".repeat(33)] {
            assert!(search(root, OsStr::new(invalid)).is_err());
            assert!(search_listed(root, &directory, &[], invalid).is_err());
        }
    }

    #[test]
    fn search_snapshot_limit_withholds_unverifiable_rows_and_reports_truncation() {
        use crate::fixture::Fixture;
        use std::fs;
        let fixture = Fixture::new();
        let root = &fixture.root;
        let directory = File::open(root).unwrap();
        fs::write(root.join("A.md"), "hit\n".repeat(51)).unwrap();
        let results = search_paths(root, &directory, &["A.md".into()], "hit", 3).unwrap();
        assert!(results.hits.is_empty());
        assert!(results.sources.is_empty());
        assert!(results.incomplete);
        assert!(results.truncated);
    }

    #[test]
    fn keeps_the_earliest_keys_even_when_visited_last() {
        let many = "hit\n".repeat(55);
        let earlier = "hit\n".repeat(48);
        let candidates = [
            ("a/種.md", many.as_str()),
            ("a.md", earlier.as_str()),
            ("z.md", &many),
        ];
        let expected = (1..=48)
            .map(|line| ("a.md", line))
            .chain([("a/種.md", 1), ("a/種.md", 2)])
            .collect::<Vec<_>>();
        for reverse in [false, true] {
            let mut order = candidates;
            if reverse {
                order.reverse();
            }
            let mut results = SearchResults::default();
            for (path, contents) in order {
                results.scan(path, contents, |line| literal_match(line, "hit"));
                assert!(results.hits.len() <= MAX_HITS);
            }
            assert!(results.truncated);
            assert_eq!(
                results.hits.iter().map(SearchHit::key).collect::<Vec<_>>(),
                expected
            );
        }
    }

    #[test]
    fn clips_multibyte_context_and_keeps_the_full_maximum_phrase() {
        let phrase = "雪".repeat(32);
        let before = "é".repeat(4096);
        let after = "🪴".repeat(4096);
        for (left, right) in [("", &after[..]), (&before[..], ""), (&before, &after)] {
            let mut results = SearchResults::default();
            results.scan("note.md", &format!("{left}{phrase}{right}"), |line| {
                literal_match(line, &phrase)
            });
            let snippet = &results.hits[0].excerpt;
            assert!(snippet.contains(&phrase));
            assert_eq!(snippet.starts_with(OMISSION), !left.is_empty());
            assert_eq!(snippet.ends_with(OMISSION), !right.is_empty());
            assert!(snippet.len() <= MAX_EXCERPT_BYTES);
        }
    }

    #[test]
    fn excerpt_budget_counts_rendered_bytes() {
        let line = format!("{}hit{}", "\t".repeat(32), "\u{85}".repeat(160));
        let snippet = excerpt(&line, 32..35);
        assert_eq!(snippet, format!("…{}hit{}…", "�".repeat(8), "�".repeat(42)));
        let exact = "a".repeat(MAX_EXCERPT_BYTES);
        assert_eq!(excerpt(&exact, 0..1), exact);
    }
}
