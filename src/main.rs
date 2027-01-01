#[path = "cli/read_json.rs"]
mod read_json;
#[path = "cli/retrieval_json.rs"]
mod retrieval_json;

use runeknowledge::{
    Error, ListDiagnostic, Resolution, SearchResults, backlinks, experimental_resolve,
    experimental_stable_link, list, read, resolve, search, splice,
};
use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::AsFd;
use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => {
            let _ = writeln!(io::stderr().lock(), "rkn: {error}");
            ExitCode::from(match error {
                Error::Invalid(_) => 2,
                Error::Busy => 3,
                Error::Stale => 4,
                Error::Io(_) => 5,
                Error::Unknown(_) => 6,
                Error::CommittedDurabilityUnconfirmed(_) => 7,
            })
        }
    }
}

fn run() -> Result<ExitCode, Error> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    match args.as_slice() {
        [flag] if flag == "--version" => {
            let mut stdout = File::from(io::stdout().as_fd().try_clone_to_owned()?);
            writeln!(stdout, "rkn {}", env!("CARGO_PKG_VERSION"))?;
        }
        [command, root] if command == "list" => {
            let listing = list(Path::new(root))?;
            // Standard streams can suppress bad-descriptor errors. Use the
            // underlying descriptors so a failed write yields exit code 5.
            let mut stdout =
                io::BufWriter::new(File::from(io::stdout().as_fd().try_clone_to_owned()?));
            for path in listing.paths {
                writeln!(stdout, "{path}")?;
            }
            stdout.flush()?;

            if !listing.diagnostics.is_empty() {
                let mut stderr = File::from(io::stderr().as_fd().try_clone_to_owned()?);
                write_diagnostics(&mut stderr, listing.diagnostics)?;
                return Ok(ExitCode::from(1));
            }
        }
        [command, root, id] if command == "resolve" => return resolve_command(Path::new(root), id),
        [command, a, b, collection, id] if command == "experimental-resolve" => {
            return experimental_resolve_command(Path::new(a), Path::new(b), collection, id);
        }
        [command, root, id] if command == "backlinks" => {
            return backlinks_command(Path::new(root), id);
        }
        [command, root, id, flag] if command == "backlinks" && flag == "--json" => {
            return Ok(retrieval_json::backlinks(Path::new(root), id));
        }
        [command, root] if command == "experimental-stable-link" => {
            match experimental_stable_link(Path::new(root)) {
                Ok(preview) => {
                    let mut stdout = File::from(io::stdout().as_fd().try_clone_to_owned()?);
                    stdout.write_all(preview.as_bytes())?;
                }
                Err(error) => {
                    writeln!(io::stderr().lock(), "rkn: stable link unavailable: {error}")?;
                    return Ok(ExitCode::from(1));
                }
            }
        }
        [command, root, phrase] if command == "search" => {
            return search_command(Path::new(root), phrase);
        }
        [command, root, phrase, flag] if command == "search" && flag == "--json" => {
            return Ok(retrieval_json::literal(Path::new(root), phrase));
        }
        [command, action, root, target] if command == "index" => {
            return index_command(action, Path::new(root), Path::new(target));
        }
        [command, action, root, target, phrase] if command == "index" && action == "search" => {
            return index_search_command(Path::new(root), Path::new(target), phrase);
        }
        [command, action, root, target, phrase, flag]
            if command == "index" && action == "search" && flag == "--json" =>
        {
            return Ok(retrieval_json::indexed(
                Path::new(root),
                Path::new(target),
                phrase,
            ));
        }
        [command, root, name] if command == "read" => {
            let bytes = read(Path::new(root), name)?;
            let mut stdout = io::stdout().lock();
            stdout.write_all(&bytes)?;
            stdout.flush()?;
        }
        [command, root, name, flag] if command == "read" && flag == "--json" => {
            return Ok(read_json::command(Path::new(root), name));
        }
        [command, root, name, start, end, base_len] if command == "splice" => {
            let range = number(start)?..number(end)?;
            let base_len = number(base_len)?;
            let mut stdin = io::stdin().lock();
            let mut base = Vec::new();
            stdin
                .by_ref()
                .take(base_len as u64)
                .read_to_end(&mut base)?;
            if base.len() != base_len {
                return Err(Error::Invalid("stdin ended before BASE_LEN bytes"));
            }
            let mut replacement = Vec::new();
            stdin.read_to_end(&mut replacement)?;
            splice(Path::new(root), name, range, &base, &replacement)?;
        }
        _ => {
            return Err(Error::Invalid(
                "usage: rkn --version | rkn list ROOT | rkn read ROOT PATH.md | rkn resolve ROOT NOTE_ID | rkn experimental-resolve ROOT_A ROOT_B COLLECTION_ID NOTE_ID | rkn backlinks ROOT NOTE_ID | rkn search ROOT PHRASE | rkn splice ROOT NAME.md START END BASE_LEN | rkn index (rebuild|verify) ROOT INDEX_FILE | rkn index search ROOT INDEX_FILE PHRASE",
            ));
        }
    }
    Ok(ExitCode::SUCCESS)
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn index_command(action: &OsStr, root: &Path, target: &Path) -> Result<ExitCode, Error> {
    use runeknowledge::index::{self, Freshness, IndexError};

    let result = match action.to_str() {
        Some("rebuild") => index::rebuild(root, target).map(|()| ("rebuilt", 0)),
        Some("verify") => index::verify(root, target).map(|status| match status {
            Freshness::Current => ("current", 0),
            Freshness::Stale => ("stale", 4),
        }),
        _ => {
            return Err(Error::Invalid(
                "usage: rkn index (rebuild|verify) ROOT INDEX_FILE | rkn index search ROOT INDEX_FILE PHRASE",
            ));
        }
    };
    let (status, code) = match result {
        Ok(success) => success,
        Err(IndexError::Unusable) => ("unusable", 1),
        Err(IndexError::Incomplete(diagnostics)) => return incomplete_index(diagnostics),
        Err(IndexError::Filesystem(Error::Busy)) => {
            let mut stderr = File::from(io::stderr().as_fd().try_clone_to_owned()?);
            writeln!(stderr, "rkn: cache directory is busy")?;
            return Ok(ExitCode::from(3));
        }
        Err(IndexError::Filesystem(error)) => return Err(error),
    };
    let output = io::stdout()
        .as_fd()
        .try_clone_to_owned()
        .and_then(|fd| writeln!(File::from(fd), "{status}"));
    if let Err(error) = output {
        let mut stderr = io::stderr().lock();
        let _ = if status == "rebuilt" {
            writeln!(
                stderr,
                "rkn: index published, but acknowledgement failed: {error}"
            )
        } else {
            writeln!(stderr, "rkn: index status output failed: {error}")
        };
        return Ok(ExitCode::from(5));
    }
    Ok(ExitCode::from(code))
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn index_search_command(root: &Path, target: &Path, phrase: &OsStr) -> Result<ExitCode, Error> {
    use runeknowledge::index::{self, IndexError};

    match index::search(root, target, phrase) {
        Ok(results) => write_search_results(results),
        Err(IndexError::Unusable) => {
            let mut stderr = File::from(io::stderr().as_fd().try_clone_to_owned()?);
            writeln!(stderr, "rkn: unusable cache")?;
            Ok(ExitCode::from(1))
        }
        Err(IndexError::Incomplete(diagnostics)) => incomplete_index(diagnostics),
        Err(IndexError::Filesystem(error)) => Err(error),
    }
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn incomplete_index(diagnostics: Vec<ListDiagnostic>) -> Result<ExitCode, Error> {
    let mut stderr = File::from(io::stderr().as_fd().try_clone_to_owned()?);
    writeln!(stderr, "rkn: incomplete Notebook inspection")?;
    write_diagnostics(&mut stderr, diagnostics)?;
    Ok(ExitCode::from(1))
}

#[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
fn index_command(_action: &OsStr, _root: &Path, _target: &Path) -> Result<ExitCode, Error> {
    Err(Error::Invalid(
        "index commands are available on macOS arm64",
    ))
}

#[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
fn index_search_command(root: &Path, target: &Path, _phrase: &OsStr) -> Result<ExitCode, Error> {
    index_command(OsStr::new("search"), root, target)
}

fn resolve_command(root: &Path, id: &OsStr) -> Result<ExitCode, Error> {
    write_resolution(resolve(root, id)?, id, write_resolved_path)
}

fn write_resolved_path(path: String) -> Result<ExitCode, Error> {
    let mut stdout = File::from(io::stdout().as_fd().try_clone_to_owned()?);
    writeln!(stdout, "{path}")?;
    Ok(ExitCode::SUCCESS)
}

fn experimental_resolve_command(
    a: &Path,
    b: &Path,
    collection: &OsStr,
    id: &OsStr,
) -> Result<ExitCode, Error> {
    let (reason, code) = match experimental_resolve(a, b, collection, id) {
        Ok(Resolution::Found(path)) => return write_resolved_path(path),
        Ok(Resolution::Missing) => ("missing note ID", 1),
        Ok(Resolution::Duplicate(_)) => ("duplicate note ID", 1),
        Ok(Resolution::Incomplete(_)) => ("incomplete Notebook inspection", 1),
        Err(Error::Invalid(reason)) => (reason, 2),
        Err(Error::Stale) => ("stale snapshot or changed path", 4),
        Err(_) => ("filesystem inspection failed", 5),
    };
    let mut stderr = File::from(io::stderr().as_fd().try_clone_to_owned()?);
    writeln!(
        stderr,
        "rkn: collection-scoped resolution unavailable: {reason}"
    )?;
    Ok(ExitCode::from(code))
}

fn backlinks_command(root: &Path, id: &OsStr) -> Result<ExitCode, Error> {
    write_resolution(backlinks(root, id)?, id, |results| {
        if results.hits.is_empty() {
            let mut stderr = File::from(io::stderr().as_fd().try_clone_to_owned()?);
            writeln!(stderr, "rkn: no backlinks in the supported Markdown subset")?;
            return Ok(ExitCode::SUCCESS);
        }
        let mut stdout = io::BufWriter::new(File::from(io::stdout().as_fd().try_clone_to_owned()?));
        for hit in &results.hits {
            writeln!(stdout, "{}\t{}", hit.path, hit.line)?;
        }
        stdout.flush()?;
        if results.truncated {
            let mut stderr = File::from(io::stderr().as_fd().try_clone_to_owned()?);
            writeln!(
                stderr,
                "rkn: results truncated to {} backlink lines",
                results.hits.len()
            )?;
        }
        Ok(ExitCode::from(u8::from(results.truncated)))
    })
}

fn write_resolution<T>(
    resolution: Resolution<T>,
    id: &OsStr,
    found: impl FnOnce(T) -> Result<ExitCode, Error>,
) -> Result<ExitCode, Error> {
    if let Resolution::Found(value) = resolution {
        return found(value);
    }
    let mut stderr = File::from(io::stderr().as_fd().try_clone_to_owned()?);
    match resolution {
        Resolution::Missing => writeln!(stderr, "rkn: note ID {id:?} was not found")?,
        Resolution::Duplicate(paths) => {
            writeln!(stderr, "rkn: duplicate note ID {id:?}")?;
            for path in paths {
                writeln!(stderr, "rkn: {path:?}")?;
            }
        }
        Resolution::Incomplete(diagnostics) => {
            writeln!(stderr, "rkn: incomplete Notebook inspection")?;
            write_diagnostics(&mut stderr, diagnostics)?;
        }
        Resolution::Found(_) => unreachable!(),
    }
    Ok(ExitCode::from(1))
}

fn search_command(root: &Path, phrase: &OsStr) -> Result<ExitCode, Error> {
    write_search_results(search(root, phrase)?)
}

fn write_search_results(results: SearchResults) -> Result<ExitCode, Error> {
    let mut stdout = io::BufWriter::new(File::from(io::stdout().as_fd().try_clone_to_owned()?));
    for hit in &results.hits {
        writeln!(stdout, "{}\t{}\t{}", hit.path, hit.line, hit.excerpt)?;
    }
    stdout.flush()?;

    let incomplete = !results.diagnostics.is_empty();
    if results.hits.is_empty() || incomplete || results.truncated {
        let mut stderr = File::from(io::stderr().as_fd().try_clone_to_owned()?);
        if results.hits.is_empty() {
            if incomplete {
                writeln!(stderr, "rkn: no matches in inspected files")?;
            } else {
                writeln!(stderr, "rkn: no matches")?;
            }
        }
        if incomplete {
            writeln!(stderr, "rkn: incomplete Notebook inspection")?;
            write_diagnostics(&mut stderr, results.diagnostics)?;
        }
        if results.truncated {
            writeln!(
                stderr,
                "rkn: results truncated to {} matching lines",
                results.hits.len()
            )?;
        }
    }
    Ok(ExitCode::from(u8::from(incomplete || results.truncated)))
}

fn write_diagnostics(stderr: &mut File, diagnostics: Vec<ListDiagnostic>) -> io::Result<()> {
    for diagnostic in diagnostics {
        let path = if diagnostic.path.as_os_str().is_empty() {
            Path::new(".")
        } else {
            &diagnostic.path
        };
        writeln!(stderr, "rkn: {path:?}: {}", diagnostic.error)?;
    }
    Ok(())
}

fn number(arg: &OsStr) -> Result<usize, Error> {
    arg.to_str()
        .and_then(|value| value.parse().ok())
        .ok_or(Error::Invalid(
            "expected nonnegative byte offsets and length",
        ))
}
