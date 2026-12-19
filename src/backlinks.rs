use crate::desktop_save::NotePath;
use crate::resolve::{frontmatter, parse_id, resolve_matches};
use crate::search::{MAX_HITS, unsafe_for_output};
use crate::{Error, Notebook, Resolution};
use std::ffi::OsStr;
use std::fs::File;
use std::path::Path;

pub(super) mod experimental;
mod markdown;

const MAX_INPUT_BYTES: usize = 16 * 1024 * 1024;
const INPUT_LIMIT: &str = "Notebook exceeds the backlinks input size limit";

#[derive(Debug)]
pub struct Backlink {
    pub path: String,
    pub line: usize,
}

#[derive(Debug)]
pub struct BacklinkResults {
    pub hits: Vec<Backlink>,
    pub truncated: bool,
}

/// Return incoming link lines from the supported Markdown subset of one Notebook.
pub fn backlinks(root: &Path, id: &OsStr) -> Result<Resolution<BacklinkResults>, Error> {
    let id = parse_id(id)?;
    let notebook = Notebook::open(root)?;
    notebook.check_inspection_root()?;
    let mut remaining = MAX_INPUT_BYTES;
    let mut matches = Vec::new();
    let mut notes = Vec::new();
    let diagnostics = notebook.inspect_with(
        |entry, path| {
            remaining = remaining
                .checked_sub(path.as_os_str().len())
                .ok_or(Error::Invalid(INPUT_LIMIT))?;
            Notebook::inspect_entry(entry, path, |name| {
                if name.chars().any(unsafe_for_output) {
                    return Err(Error::Invalid("expected a terminal-safe relative path"));
                }
                let (_, bytes) = notebook.snapshot_with_limit(
                    &root.join(path),
                    Some(&mut remaining),
                    INPUT_LIMIT,
                )?;
                let text =
                    String::from_utf8(bytes).map_err(|_| Error::Invalid("expected valid UTF-8"))?;
                let header = frontmatter(&text)?;
                if header.id == Some(id) {
                    matches.push(name.to_owned());
                }
                check_body(&text[header.body_start..])?;
                notes.push((
                    name.to_owned(),
                    header.header_lines,
                    header.body_start,
                    text,
                ));
                Ok(())
            })
        },
        |error| matches!(error, Error::Invalid(INPUT_LIMIT)),
    );
    notebook.check_inspection_root()?;
    Ok(resolve_matches(matches, diagnostics?, |target| {
        // The target is an eligible scanned path. Destinations compare only
        // against that exact path and never initiate filesystem operations.
        notes.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        let mut results = BacklinkResults {
            hits: Vec::new(),
            truncated: false,
        };
        for (path, header_lines, body_start, text) in notes {
            append_hits(
                &mut results,
                &path,
                &text[body_start..],
                header_lines,
                &target,
            );
        }
        results
    }))
}

/// Inspect the selected Notebook's listed paths for links to an exact listed
/// path. A failed inspection returns no rows, even after reaching the hit cap.
pub fn backlinks_listed(
    root: &Path,
    directory: &File,
    paths: &[String],
    target: &str,
) -> Result<BacklinkResults, Error> {
    if paths
        .binary_search_by(|path| path.as_str().cmp(target))
        .is_err()
    {
        return Err(Error::Invalid("expected a listed backlink target"));
    }
    let mut remaining = MAX_INPUT_BYTES;
    let mut results = BacklinkResults {
        hits: Vec::new(),
        truncated: false,
    };
    for path in paths {
        remaining = remaining
            .checked_sub(path.len())
            .ok_or(Error::Invalid(INPUT_LIMIT))?;
        if path.chars().any(unsafe_for_output) {
            return Err(Error::Invalid("expected a terminal-safe relative path"));
        }
        let binding = NotePath::open(root, directory, path)?;
        let (_, _, bytes) =
            binding.snapshot(Some((&mut remaining, MAX_INPUT_BYTES, INPUT_LIMIT)))?;
        let text = String::from_utf8(bytes).map_err(|_| Error::Invalid("expected valid UTF-8"))?;
        let header = frontmatter(&text)?;
        let body = &text[header.body_start..];
        check_body(body)?;
        append_hits(&mut results, path, body, header.header_lines, target);
    }
    Ok(results)
}

fn check_body(body: &str) -> Result<(), Error> {
    if body
        .split_inclusive('\n')
        .any(|line| line.strip_suffix("\r\n").unwrap_or(line).contains('\r'))
    {
        return Err(Error::Invalid("backlinks expects LF or CRLF line endings"));
    }
    Ok(())
}

fn append_hits(
    results: &mut BacklinkResults,
    path: &str,
    body: &str,
    header_lines: usize,
    target: &str,
) {
    if results.truncated {
        return;
    }
    // Matched destinations never initiate filesystem operations.
    let parent = path.rsplit_once('/').map_or("", |(parent, _)| parent);
    for line in markdown::incoming_lines(body, MAX_HITS + 1 - results.hits.len(), |destination| {
        resolves_to(parent, destination, target)
    }) {
        if results.hits.len() == MAX_HITS {
            results.truncated = true;
            break;
        }
        results.hits.push(Backlink {
            path: path.to_owned(),
            line: line + header_lines,
        });
    }
}

fn resolves_to(parent: &str, destination: &str, target: &str) -> bool {
    normalize(parent, destination).is_some_and(|path| path.join("/") == target)
}

fn normalize(parent: &str, destination: &str) -> Option<Vec<String>> {
    let (path, _) = destination.split_once('#').unwrap_or((destination, ""));
    if path.contains(['?', '&']) || matches!(path.rsplit('/').next(), Some("." | "..")) {
        return None;
    }
    let mut components: Vec<_> = parent
        .split('/')
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect();
    for raw in path.split('/') {
        match raw {
            "" => return None,
            "." => continue,
            ".." => {
                components.pop()?;
            }
            _ => {
                let part = decode_component(raw)?;
                if matches!(part.as_str(), "." | "..")
                    || part.contains(['/', '\\', ':'])
                    || part.chars().any(unsafe_for_output)
                {
                    return None;
                }
                components.push(part);
            }
        }
    }
    Some(components)
}

fn decode_component(raw: &str) -> Option<String> {
    let mut output = Vec::new();
    let mut bytes = raw.bytes();
    while let Some(byte) = bytes.next() {
        output.push(if byte == b'%' {
            let high = char::from(bytes.next()?).to_digit(16)? as u8;
            let low = char::from(bytes.next()?).to_digit(16)? as u8;
            high * 16 + low
        } else {
            byte
        });
    }
    String::from_utf8(output).ok()
}
