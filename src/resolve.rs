use crate::{Error, ListDiagnostic, inspect};
use std::ffi::OsStr;
use std::path::Path;

const MAX_ID_BYTES: usize = 128;
const MAX_HEADER_BYTES: usize = 8 * 1024;

#[derive(Debug)]
pub enum Resolution {
    Found(String),
    Missing,
    Duplicate(Vec<String>),
    Incomplete(Vec<ListDiagnostic>),
}

/// Resolve an experimental frontmatter ID after a complete, read-only Notebook inspection.
pub fn resolve(root: &Path, id: &OsStr) -> Result<Resolution, Error> {
    let id = id
        .to_str()
        .filter(|id| valid_id(id))
        .ok_or(Error::Invalid("expected a valid experimental note ID"))?;
    let mut matches = Vec::new();
    let diagnostics = inspect(root, |path, contents| {
        if note_id(contents)? == Some(id) {
            matches.push(path.to_owned());
        }
        Ok(())
    })?;
    if !diagnostics.is_empty() {
        return Ok(Resolution::Incomplete(diagnostics));
    }
    Ok(match matches.len() {
        0 => Resolution::Missing,
        1 => Resolution::Found(matches.pop().unwrap()),
        _ => {
            matches.sort_unstable();
            Resolution::Duplicate(matches)
        }
    })
}

fn valid_id(id: &str) -> bool {
    id.len() <= MAX_ID_BYTES
        && id.starts_with(|c: char| c.is_ascii_alphanumeric())
        && id.bytes().all(token_byte)
}

fn token_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-')
}

fn note_id(contents: &str) -> Result<Option<&str>, Error> {
    let contents = contents.strip_prefix('\u{feff}').unwrap_or(contents);
    let (prefix, rest) = contents.split_at(contents.floor_char_boundary(MAX_HEADER_BYTES));
    // A delimiter cut off at the limit must not look like a complete line.
    let mut lines = prefix
        .split_inclusive('\n')
        .take_while(|line| rest.is_empty() || line.ends_with('\n'))
        .map(|line| {
            line.strip_suffix('\n')
                .map_or(line, |line| line.strip_suffix('\r').unwrap_or(line))
        });
    let Some(opening) = lines.next() else {
        return Ok(None);
    };
    if opening != "---" {
        if opening.trim_end_matches([' ', '\t', '\r']) == "---" {
            return Err(Error::Invalid(
                "expected an exact --- frontmatter delimiter",
            ));
        }
        return Ok(None);
    }

    const UNSUPPORTED_FIELD: Error = Error::Invalid("unsupported experimental frontmatter field");
    let mut id = None;
    for line in lines {
        if line == "---" {
            return Ok(id);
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
