use crate::{Error, ListDiagnostic, inspect};
use std::ffi::OsStr;
use std::ops::Range;
use std::path::Path;

mod listed;
#[cfg(test)]
pub(crate) use listed::take_exact_entry_checks;
pub use listed::{ListedHit, ListedMatch, ListedSearch, SearchSource, search_listed};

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
