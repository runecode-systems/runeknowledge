use super::{MAX_INPUT_BYTES, markdown, resolves_to};
use crate::resolve::{frontmatter, parse_id, read_header_id};
use crate::{Error, Notebook, regular_metadata, same_identity};
use std::ffi::OsStr;
use std::fs;
use std::io::ErrorKind;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

const RECORD: &str = "experimental-link.txt";
const INPUT_LIMIT: &str = "incomplete Notebook inspection (input limit)";

/// Read the disposable example binding and describe its backlink and repair preview.
#[doc(hidden)]
pub fn experimental_stable_link(root: &Path) -> Result<String, Error> {
    let notebook = Notebook::open(root)?;
    let mut record_budget = 4096;
    let (_, bytes) = notebook.snapshot_with_limit(
        &root.join(RECORD),
        Some(&mut record_budget),
        "experimental record is too large",
    )?;
    let record =
        str::from_utf8(&bytes).map_err(|_| Error::Invalid("invalid experimental record"))?;
    let mut fields = record.lines();
    let (Some(source_id), Some(label), Some(target_id), Some(old_path), None) = (
        fields.next(),
        fields.next(),
        fields.next(),
        fields.next(),
        fields.next(),
    ) else {
        return Err(Error::Invalid("expected a four-line experimental record"));
    };
    parse_id(OsStr::new(source_id))?;
    parse_id(OsStr::new(target_id))?;
    if source_id == target_id || !plain_label(label) {
        return Err(Error::Invalid("invalid experimental record IDs or anchor"));
    }
    if !safe_path(old_path) {
        return Err(Error::Invalid(
            "unsafe last-known path in experimental record",
        ));
    }

    let mut sources = Vec::new();
    let mut targets = Vec::new();
    let mut remaining = MAX_INPUT_BYTES;
    let diagnostics = notebook.inspect_with(
        |entry, path| {
            remaining = remaining
                .checked_sub(path.as_os_str().len())
                .ok_or(Error::Invalid(INPUT_LIMIT))?;
            Notebook::inspect_entry(entry, path, |name| {
                let path = root.join(path);
                let (file, opened) = notebook.open_note(&path)?;
                let id = read_header_id(file, &mut remaining, INPUT_LIMIT)?;
                notebook.check_parent(&path)?;
                let current = regular_metadata(&path)?;
                if !same_identity(&opened, &current)
                    || opened.len() != current.len()
                    || opened.mtime() != current.mtime()
                    || opened.mtime_nsec() != current.mtime_nsec()
                {
                    return Err(Error::Stale);
                }
                match id.as_deref() {
                    Some(id) if id == source_id => sources.push(name.to_owned()),
                    Some(id) if id == target_id => targets.push(name.to_owned()),
                    _ => {}
                }
                Ok(())
            })
        },
        |error| matches!(error, Error::Invalid(INPUT_LIMIT)),
    )?;
    notebook.check_inspection_root()?;
    if !diagnostics.is_empty() {
        return Err(Error::Invalid("incomplete Notebook inspection"));
    }
    let [source] = sources.as_slice() else {
        return Err(Error::Invalid(if sources.is_empty() {
            "missing source note ID"
        } else {
            "duplicate source note ID"
        }));
    };
    let [target] = targets.as_slice() else {
        return Err(Error::Invalid(if targets.is_empty() {
            "missing target note ID"
        } else {
            "duplicate target note ID"
        }));
    };

    let (_, bytes) =
        notebook.snapshot_with_limit(&root.join(source), Some(&mut remaining), INPUT_LIMIT)?;
    let text = str::from_utf8(&bytes).map_err(|_| Error::Invalid("source is not valid UTF-8"))?;
    let header = frontmatter(text)?;
    if header.id != Some(source_id) {
        return Err(Error::Stale);
    }
    let body = &text[header.body_start..];
    let old_destination = destination(source, old_path, label)?;
    let anchor = format!("[{label}]");
    let old_link = format!("{anchor}({old_destination})");
    let Some(index) = body.lines().position(|line| line == old_link) else {
        return Err(Error::Invalid(
            "source anchor changed, removed or unsupported",
        ));
    };
    let line = index + 1;
    if body.matches(&anchor).count() != 1
        || body.lines().any(|line| line.contains('\r'))
        || !markdown::incoming_lines(body, line, |value| value == old_destination).contains(&line)
    {
        return Err(Error::Invalid("source anchor changed or is ambiguous"));
    }

    let preview = if old_path == target {
        format!("current\t{old_destination}")
    } else {
        let former = root.join(old_path);
        // A filesystem lookup also catches reuse through a case-insensitive alias.
        match notebook
            .check_parent(&former)
            .and_then(|()| Ok(fs::symlink_metadata(&former)?))
        {
            Ok(_) => return Err(Error::Invalid("last-known path is occupied")),
            Err(Error::Io(error)) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        format!("{old_destination}\t{}", destination(source, target, label)?)
    };
    Ok(format!(
        "stable backlink\t{source}\t{}\t{target}\nrepair preview\t{preview}\n",
        line + header.header_lines
    ))
}

fn plain_label(label: &str) -> bool {
    !label.is_empty()
        && label == label.trim()
        && label
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b' ' | b'-'))
}

// shortcut: plain ASCII components and %20 for spaces, expand only with renderer round-trip evidence.
fn safe_path(path: &str) -> bool {
    path.ends_with(".md")
        && path.split('/').all(|part| {
            !part.is_empty()
                && !matches!(part, "." | "..")
                && part.bytes().all(|byte| {
                    byte.is_ascii_alphanumeric() || matches!(byte, b' ' | b'.' | b'_' | b'-')
                })
        })
}

fn destination(source: &str, target: &str, label: &str) -> Result<String, Error> {
    const UNSUPPORTED: Error = Error::Invalid("destination cannot round-trip in the prototype");
    if !safe_path(source) || !safe_path(target) {
        return Err(UNSUPPORTED);
    }
    let parent = source.rsplit_once('/').map_or("", |(parent, _)| parent);
    let mut base = parent.split('/').filter(|part| !part.is_empty()).peekable();
    let mut target_parts = target.split('/').peekable();
    while base.peek().is_some() && base.peek() == target_parts.peek() {
        base.next();
        target_parts.next();
    }
    let relative = "../".repeat(base.count())
        + &target_parts
            .collect::<Vec<_>>()
            .join("/")
            .replace(' ', "%20");
    let link = format!("[{label}]({relative})");
    if markdown::incoming_lines(&link, 1, |value| {
        value == relative && resolves_to(parent, value, target)
    }) != [1]
    {
        return Err(UNSUPPORTED);
    }
    Ok(relative)
}
