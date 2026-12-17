use crate::{Error, ListDiagnostic, inspect};
use std::ffi::OsStr;
use std::path::Path;

const MAX_ID_BYTES: usize = 128;
const MAX_HEADER_BYTES: usize = 8 * 1024;

#[derive(Debug)]
pub enum Resolution<T = String> {
    Found(T),
    Missing,
    Duplicate(Vec<String>),
    Incomplete(Vec<ListDiagnostic>),
}

/// Resolve an experimental frontmatter ID after a complete, read-only Notebook inspection.
pub fn resolve(root: &Path, id: &OsStr) -> Result<Resolution, Error> {
    let id = parse_id(id)?;
    let mut matches = Vec::new();
    let diagnostics = inspect(root, |path, contents| {
        if frontmatter(contents)?.id == Some(id) {
            matches.push(path.to_owned());
        }
        Ok(())
    })?;
    Ok(resolve_matches(matches, diagnostics, |path| path))
}

pub(super) fn resolve_matches<T>(
    mut matches: Vec<String>,
    diagnostics: Vec<ListDiagnostic>,
    found: impl FnOnce(String) -> T,
) -> Resolution<T> {
    if !diagnostics.is_empty() {
        return Resolution::Incomplete(diagnostics);
    }
    match matches.len() {
        0 => Resolution::Missing,
        1 => Resolution::Found(found(matches.pop().unwrap())),
        _ => {
            matches.sort_unstable();
            Resolution::Duplicate(matches)
        }
    }
}

pub(super) fn parse_id(id: &OsStr) -> Result<&str, Error> {
    id.to_str()
        .filter(|id| valid_id(id))
        .ok_or(Error::Invalid("expected a valid experimental note ID"))
}

fn valid_id(id: &str) -> bool {
    id.len() <= MAX_ID_BYTES
        && id.starts_with(|c: char| c.is_ascii_alphanumeric())
        && id.bytes().all(token_byte)
}

fn token_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-')
}

pub(super) struct Frontmatter<'a> {
    pub id: Option<&'a str>,
    pub body_start: usize,
    pub header_lines: usize,
}

pub(super) fn frontmatter(contents: &str) -> Result<Frontmatter<'_>, Error> {
    let text = contents.strip_prefix('\u{feff}').unwrap_or(contents);
    let mut body_start = contents.len() - text.len();
    let contents = text;
    let (prefix, rest) = contents.split_at(contents.floor_char_boundary(MAX_HEADER_BYTES));
    // A delimiter cut off at the limit must not look like a complete line.
    let mut lines = prefix
        .split_inclusive('\n')
        .take_while(|line| rest.is_empty() || line.ends_with('\n'));
    let Some(opening) = lines.next() else {
        return Ok(Frontmatter {
            id: None,
            body_start,
            header_lines: 0,
        });
    };
    if line_text(opening) != "---" {
        if line_text(opening).trim_end_matches([' ', '\t', '\r']) == "---" {
            return Err(Error::Invalid(
                "expected an exact --- frontmatter delimiter",
            ));
        }
        return Ok(Frontmatter {
            id: None,
            body_start,
            header_lines: 0,
        });
    }

    const UNSUPPORTED_FIELD: Error = Error::Invalid("unsupported experimental frontmatter field");
    let mut id = None;
    body_start += opening.len();
    for (index, raw_line) in lines.enumerate() {
        body_start += raw_line.len();
        let line = line_text(raw_line);
        if line == "---" {
            return Ok(Frontmatter {
                id,
                body_start,
                header_lines: index + 2,
            });
        }
        if line.is_empty() {
            continue;
        }

        let (key, value) = line.split_once(": ").ok_or(UNSUPPORTED_FIELD)?;
        let value = value.trim_matches(' ');
        if key == "id" {
            if id.is_some() {
                return Err(Error::Invalid("repeated frontmatter id"));
            }
            if !valid_id(value) {
                return Err(Error::Invalid("invalid frontmatter id"));
            }
            id = Some(value);
        } else if key.eq_ignore_ascii_case("id")
            || !key.starts_with(|c: char| c.is_ascii_alphabetic())
            || !key.bytes().all(token_byte)
            || !value.starts_with(|c: char| c.is_ascii_alphanumeric())
            || !value.bytes().all(|byte| token_byte(byte) || byte == b' ')
        {
            return Err(UNSUPPORTED_FIELD);
        }
    }
    Err(if rest.is_empty() {
        Error::Invalid("unterminated experimental frontmatter")
    } else {
        Error::Invalid("experimental frontmatter exceeds 8192 bytes")
    })
}

fn line_text(line: &str) -> &str {
    line.strip_suffix('\n')
        .map_or(line, |line| line.strip_suffix('\r').unwrap_or(line))
}
