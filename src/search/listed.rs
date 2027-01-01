use super::{MAX_HITS, excerpt, lowercase_match, unsafe_for_output, validate_phrase};
use crate::desktop_save::NotePath;
use crate::{EditableSource, Error, Notebook, same_generation};
use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs::{File, Metadata};
use std::path::Path;
use std::sync::Arc;

mod exact_path;
#[cfg(test)]
pub(crate) use exact_path::take_exact_entry_checks;

// Bound each read, total input and the bytes kept for verified source navigation.
const NOTE_BYTES: usize = 8 * 1024 * 1024;
const INPUT_BYTES: usize = 128 * 1024 * 1024;
const RETAINED_BYTES: usize = 16 * 1024 * 1024;
const INPUT_LIMIT: &str = "desktop search input limit exceeded";

#[derive(Debug, PartialEq, Eq)]
pub struct ListedHit {
    pub path: String,
    pub matched: ListedMatch,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ListedMatch {
    Body { line: usize, excerpt: String },
    Filename,
    Folder,
}

impl ListedMatch {
    pub fn line(&self) -> Option<usize> {
        match self {
            Self::Body { line, .. } => Some(*line),
            Self::Filename | Self::Folder => None,
        }
    }
}

pub struct ListedSearch {
    pub hits: Vec<ListedHit>,
    pub truncated: bool,
    pub incomplete: bool,
    pub sources: BTreeMap<String, Arc<SearchSource>>,
}

pub struct SearchSource {
    // Keep the inode pinned even if the note is deleted or replaced.
    file: File,
    binding: NotePath,
    metadata: Metadata,
    contents: String,
    exact_path: bool,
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
    let mut hits = Vec::new();
    let mut truncated = false;
    let mut incomplete = false;
    let mut sources = BTreeMap::new();
    let lowercase: Vec<_> = phrase.chars().map(char::to_lowercase).collect();
    for path in paths {
        let Ok(source) = SearchSource::capture_bounded(
            &notebook.root,
            &notebook.directory,
            path,
            (&mut input, NOTE_BYTES, INPUT_LIMIT),
            false,
        ) else {
            incomplete = true;
            continue;
        };
        if truncated {
            continue;
        }
        let mut body = source
            .contents
            .lines()
            .enumerate()
            .filter_map(|(index, line)| {
                let matched = lowercase_match(line, &lowercase)?;
                Some(ListedMatch::Body {
                    line: index + 1,
                    excerpt: excerpt(line, matched),
                })
            })
            .peekable();
        // Prefer the more specific body rows. A path-only hit opens the note once.
        let path_match = if body.peek().is_none() {
            match_path(path, &lowercase)
        } else {
            None
        };
        let previous = hits.len();
        for matched in body.chain(path_match) {
            if hits.len() == MAX_HITS {
                truncated = true;
                break;
            }
            hits.push(ListedHit {
                path: path.clone(),
                matched,
            });
        }
        if hits.len() > previous {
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
    hits.retain(|hit| sources.contains_key(&hit.path));
    Ok(ListedSearch {
        hits,
        truncated,
        incomplete,
        sources,
    })
}

fn match_path(path: &str, lowercase: &[std::char::ToLowercase]) -> Option<ListedMatch> {
    let mut components = path.rsplit('/');
    if lowercase_match(components.next()?, lowercase).is_some() {
        Some(ListedMatch::Filename)
    } else if components.any(|folder| lowercase_match(folder, lowercase).is_some()) {
        Some(ListedMatch::Folder)
    } else {
        None
    }
}

impl SearchSource {
    pub(crate) fn capture_bounded(
        root: &Path,
        directory: &File,
        path: &str,
        budget: (&mut usize, usize, &'static str),
        exact_path: bool,
    ) -> Result<Self, Error> {
        if path.chars().any(unsafe_for_output) {
            return Err(Error::Invalid(
                "expected a terminal-safe relative Markdown path",
            ));
        }
        let binding = NotePath::open(root, directory, path)?;
        let snapshot = || binding.snapshot(Some(budget));
        let (file, metadata, bytes) = if exact_path {
            exact_path::inspect(directory, path, snapshot)?
        } else {
            snapshot()?
        };
        let contents =
            String::from_utf8(bytes).map_err(|_| Error::Invalid("expected valid UTF-8"))?;
        Ok(Self {
            file,
            binding,
            metadata,
            contents,
            exact_path,
        })
    }

    pub(crate) fn contents(&self) -> &str {
        &self.contents
    }

    pub(crate) fn confirm_exact_path(
        self,
        root: &Path,
        directory: &File,
        path: &str,
        limit_error: &'static str,
    ) -> Result<Self, Error> {
        // Keep the first snapshot pinned while proving exact spelling for
        // the same binding, generation and bytes that produced the rows.
        let size = self.contents.len();
        let mut remaining = size;
        let exact = Self::capture_bounded(
            root,
            directory,
            path,
            (&mut remaining, size, limit_error),
            true,
        )?;
        if !self.same_snapshot(&exact) {
            return Err(Error::Stale);
        }
        Ok(exact)
    }

    fn same_snapshot(&self, other: &Self) -> bool {
        self.binding.same_binding(&other.binding)
            && same_generation(&self.metadata, &other.metadata)
            && self.contents == other.contents
    }

    /// Reread the exact result path and compare the pinned file generation and full UTF-8 source.
    pub fn verify(
        &self,
        root: &Path,
        directory: &File,
        path: &str,
        line: Option<usize>,
        editable: bool,
    ) -> Result<(String, Option<EditableSource>), Error> {
        self.verify_bounded(
            root,
            directory,
            path,
            line,
            editable,
            (NOTE_BYTES, INPUT_LIMIT),
        )
    }

    pub(crate) fn verify_bounded(
        &self,
        root: &Path,
        directory: &File,
        path: &str,
        line: Option<usize>,
        editable: bool,
        (max_bytes, limit_error): (usize, &'static str),
    ) -> Result<(String, Option<EditableSource>), Error> {
        let mut remaining = max_bytes;
        let latest = Self::capture_bounded(
            root,
            directory,
            path,
            (&mut remaining, max_bytes, limit_error),
            self.exact_path,
        )?;
        if !self.same_snapshot(&latest)
            || line.is_some_and(|line| {
                line.checked_sub(1)
                    .and_then(|index| latest.contents.lines().nth(index))
                    .is_none()
            })
        {
            return Err(Error::Stale);
        }
        if editable {
            let source = EditableSource::from_verified(
                latest.binding,
                latest.file,
                latest.metadata,
                &latest.contents,
            );
            return Ok((latest.contents, Some(source)));
        }
        Ok((latest.contents, None))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::{MAX_PHRASE_BYTES, SearchHit, search};

    fn body_rows(hits: Vec<SearchHit>) -> Vec<ListedHit> {
        hits.into_iter()
            .map(|hit| ListedHit {
                path: hit.path,
                matched: ListedMatch::Body {
                    line: hit.line,
                    excerpt: hit.excerpt,
                },
            })
            .collect()
    }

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
            body_rows(expected)
        );
    }

    #[test]
    fn listed_paths_match_literal_components_with_body_then_filename_precedence() {
        use crate::fixture::Fixture;
        use std::fs;
        let fixture = Fixture::new();
        let root = &fixture.root;
        let directory = File::open(root).unwrap();
        let folder = "Nested/É.[X]";
        fs::create_dir_all(root.join(format!("{folder}/Deep"))).unwrap();
        let folder_only = format!("{folder}/Deep/Note.md");
        let both = format!("{folder}/É.[X].md");
        let body = format!("{folder}/Body.md");
        let filename = "É.[X].md";
        for path in [&folder_only, &both, &body, filename] {
            fs::write(
                root.join(path),
                if path == body {
                    "É.[X] body\né.[x] again"
                } else {
                    ""
                },
            )
            .unwrap();
        }
        fs::write(root.join("Unlisted É.[X].md"), "").unwrap();
        fs::write(root.join("Unreadable É.[X].md"), [0xff]).unwrap();
        let paths = vec![
            body.clone(),
            folder_only.clone(),
            both.clone(),
            "Unreadable É.[X].md".into(),
            filename.into(),
        ];
        let result = search_listed(root, &directory, &paths, "é.[x]").unwrap();
        assert!(result.incomplete);
        assert!(!result.truncated);
        assert_eq!(
            result
                .hits
                .iter()
                .map(|hit| (hit.path.as_str(), hit.matched.line()))
                .collect::<Vec<_>>(),
            [
                (body.as_str(), Some(1)),
                (&body, Some(2)),
                (&folder_only, None),
                (&both, None),
                (filename, None)
            ]
        );
        assert_eq!(result.hits[2].matched, ListedMatch::Folder);
        assert_eq!(result.hits[3].matched, ListedMatch::Filename);
        assert_eq!(result.hits[4].matched, ListedMatch::Filename);
        assert!(
            search_listed(root, &directory, &paths, "Nested/É")
                .unwrap()
                .hits
                .is_empty()
        );
        let source = &result.sources[&folder_only];
        assert_eq!(
            source
                .verify(root, &directory, &folder_only, None, false)
                .unwrap()
                .0,
            ""
        );
        assert!(
            source
                .verify(root, &directory, filename, None, true)
                .is_err()
        );
        fs::write(root.join(&folder_only), "new").unwrap();
        assert!(matches!(
            source.verify(root, &directory, &folder_only, None, true),
            Err(Error::Stale)
        ));
    }

    #[test]
    fn path_hits_share_the_result_and_snapshot_limits() {
        use crate::fixture::Fixture;
        use std::fs;
        let fixture = Fixture::new();
        let root = &fixture.root;
        let directory = File::open(root).unwrap();
        let paths: Vec<_> = (0..=MAX_HITS)
            .map(|index| format!("Hit {index:02}.md"))
            .collect();
        for path in &paths {
            fs::write(root.join(path), "note").unwrap();
        }
        let result = search_listed(root, &directory, &paths, "hit").unwrap();
        assert_eq!(result.hits.len(), MAX_HITS);
        assert_eq!(result.hits.last().unwrap().path, paths[MAX_HITS - 1]);
        assert!(result.truncated);
        assert!(!result.incomplete);

        let limited = search_paths(root, &directory, &paths, "hit", 4).unwrap();
        assert_eq!(limited.hits.len(), 1);
        assert_eq!(limited.hits[0].path, paths[0]);
        assert!(limited.truncated && limited.incomplete);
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
        assert_eq!(
            results.hits[0].matched,
            ListedMatch::Body {
                line: 1,
                excerpt: "🧭 É.K FRIDAY  é.k friday ".into(),
            }
        );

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
            assert_eq!(desktop.hits, body_rows(cli.hits));
            assert_eq!(desktop.hits.len(), 50);
            assert_eq!(desktop.truncated, lines == 2);
            assert_eq!(desktop.truncated, cli.truncated);
            assert!(desktop.incomplete);
            assert_eq!(cli.diagnostics.len(), 1);
            assert_eq!(desktop.sources.len(), 2);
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
}
