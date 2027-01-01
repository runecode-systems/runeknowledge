use crate::read_json::{filesystem_error, write_stdout, write_string};
use runeknowledge::{Resolution, SearchResults, search};
use std::ffi::OsStr;
use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

const LITERAL: &str = "literal";
const INDEXED: &str = "indexed";
const BACKLINKS: &str = "backlinks";

pub(super) fn literal(root: &Path, phrase: &OsStr) -> ExitCode {
    match search(root, phrase) {
        Ok(results) => search_results(LITERAL, results),
        Err(error) => failure(LITERAL, filesystem_error(error)),
    }
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
pub(super) fn indexed(root: &Path, target: &Path, phrase: &OsStr) -> ExitCode {
    use runeknowledge::index::{self, IndexError};

    let problem = match index::search(root, target, phrase) {
        Ok(results) => return search_results(INDEXED, results),
        Err(IndexError::Unusable) => ("unusable_index", 1),
        Err(IndexError::Incomplete(_)) => ("incomplete", 1),
        Err(IndexError::Filesystem(error)) => filesystem_error(error),
    };
    failure(INDEXED, problem)
}

#[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
pub(super) fn indexed(_root: &Path, _target: &Path, _phrase: &OsStr) -> ExitCode {
    failure(INDEXED, ("index_unavailable", 2))
}

pub(super) fn backlinks(root: &Path, id: &OsStr) -> ExitCode {
    let problem = match runeknowledge::backlinks(root, id) {
        Ok(Resolution::Found(results)) => {
            return write_stdout(|out| {
                rows(
                    out,
                    BACKLINKS,
                    false,
                    results.truncated,
                    results
                        .hits
                        .iter()
                        .map(|hit| (hit.path.as_str(), hit.line, None)),
                )
            });
        }
        Ok(Resolution::Missing) => ("missing_id", 1),
        Ok(Resolution::Duplicate(_)) => ("duplicate_id", 1),
        Ok(Resolution::Incomplete(_)) => ("incomplete", 1),
        Err(error) => filesystem_error(error),
    };
    failure(BACKLINKS, problem)
}

fn search_results(mode: &str, results: SearchResults) -> ExitCode {
    write_stdout(|out| {
        rows(
            out,
            mode,
            !results.diagnostics.is_empty(),
            results.truncated,
            results
                .hits
                .iter()
                .map(|hit| (hit.path.as_str(), hit.line, Some(hit.excerpt.as_str()))),
        )
    })
}

fn rows<'a>(
    out: &mut impl Write,
    mode: &str,
    partial: bool,
    truncated: bool,
    hits: impl Iterator<Item = (&'a str, usize, Option<&'a str>)>,
) -> io::Result<u8> {
    write!(
        out,
        r#"{{"schema":1,"mode":"{mode}","ok":true,"partial":{partial},"truncated":{truncated},"hits":["#
    )?;
    for (index, (path, line, excerpt)) in hits.enumerate() {
        if index != 0 {
            out.write_all(b",")?;
        }
        out.write_all(br#"{"path":"#)?;
        write_string(out, path)?;
        write!(out, r#","line":{line}"#)?;
        if let Some(excerpt) = excerpt {
            out.write_all(br#","excerpt":"#)?;
            write_string(out, excerpt)?;
        }
        out.write_all(b"}")?;
    }
    out.write_all(b"]}\n")?;
    Ok(u8::from(partial || truncated))
}

fn failure(mode: &str, (code, status): (&str, u8)) -> ExitCode {
    write_stdout(|out| {
        writeln!(
            out,
            r#"{{"schema":1,"mode":"{mode}","ok":false,"error":{{"code":"{code}"}}}}"#
        )?;
        Ok(status)
    })
}
