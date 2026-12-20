use super::*;

impl<F: NotebookFs> Browser<F> {
    pub(crate) fn publish_sketch(
        &self,
        session: &str,
        path: &str,
        revision: &str,
        svg: &str,
    ) -> Result<String, &'static str> {
        self.with_sketch_snapshot(session, path, revision, |note| {
            note.publish_sketch(svg).map_err(sketch_error)
        })
    }

    pub(crate) fn read_sketch(
        &self,
        session: &str,
        path: &str,
        revision: &str,
        asset: &str,
    ) -> Result<String, &'static str> {
        self.with_sketch_snapshot(session, path, revision, |note| {
            if !runeknowledge::is_sketch_asset_name(asset) {
                return Err("invalid_sketch");
            }
            if !links_ink(note.source(), asset) {
                return Err("sketch_not_linked");
            }
            note.read_sketch(asset).map_err(sketch_error)
        })
    }

    fn with_sketch_snapshot<T>(
        &self,
        session: &str,
        path: &str,
        revision: &str,
        action: impl FnOnce(&EditableSource) -> Result<T, &'static str>,
    ) -> Result<T, &'static str> {
        let _operation = self.operation().map_err(crate::error_code)?;
        let active = self
            .state()
            .map_err(crate::error_code)?
            .active
            .clone()
            .filter(|active| active.session == session)
            .ok_or("inactive_session")?;
        self.check_identity(&active).map_err(crate::error_code)?;
        if active
            .paths
            .binary_search_by(|listed| listed.as_str().cmp(path))
            .is_err()
        {
            return Err("unlisted_path");
        }

        // Keep this revision current through the operation. Ordered readers
        // may capture concurrently but cannot replace the authorized snapshot.
        let state = self.state().map_err(crate::error_code)?;
        let snapshot = state
            .snapshots
            .get(path)
            .filter(|snapshot| {
                !snapshot.consumed && snapshot.revision == revision && snapshot.source.is_editable()
            })
            .ok_or("stale_sketch_snapshot")?;
        action(&snapshot.source)
    }
}

fn links_ink(source: &str, asset: &str) -> bool {
    let image_end = format!("]({asset})");
    let text_end = format!("]({asset} \"");
    let mut fence: Option<(u8, usize, usize, usize)> = None;
    let mut frontmatter = None;
    let mut paragraph_start = None;
    let mut paragraph_end = 0;
    for (index, line) in source.lines().flat_map(|line| line.split('\r')).enumerate() {
        let trimmed = line.trim();
        if index == 0 && matches!(trimmed.trim_start_matches('\u{feff}'), "---" | "+++") {
            frontmatter = Some(trimmed.trim_start_matches('\u{feff}'));
            continue;
        }
        if let Some(marker) = frontmatter {
            if trimmed == marker {
                frontmatter = None;
            }
            continue;
        }
        let (depth, body) = quoted_body(line);
        let indentation = body.bytes().take_while(|&byte| byte == b' ').count();
        if fence.is_some_and(|(_, _, opened_depth, list_indent)| {
            depth < opened_depth
                || (depth == opened_depth && indentation < list_indent && !body.trim().is_empty())
        }) {
            fence = None;
        }
        let literal = if let Some((kind, min, opened_depth, list_indent)) = fence {
            if depth == opened_depth
                && indentation <= list_indent + 3
                && let Some((marker, run)) = fence_run(&body[indentation..])
                && marker == kind
                && run >= min
                && run + indentation == body.trim_end().len()
            {
                fence = None;
            }
            true
        } else {
            let list_indent = list_prefix(body);
            let after_list = &body[list_indent..];
            let spaces = after_list.bytes().take_while(|&byte| byte == b' ').count();
            if spaces <= 3
                && let Some((marker, run)) = fence_run(&after_list[spaces..])
            {
                fence = Some((marker, run, depth, list_indent));
                true
            } else {
                indentation >= 4 || body.starts_with('\t')
            }
        };
        if literal || body.trim().is_empty() {
            if paragraph_start.take().is_some_and(|start| {
                linked_prose(&source[start..paragraph_end], &image_end, &text_end)
            }) {
                return true;
            }
        } else {
            // line is a subslice of source. This preserves CR, LF and CRLF offsets.
            let start = line.as_ptr() as usize - source.as_ptr() as usize;
            paragraph_start.get_or_insert(start);
            paragraph_end = start + line.len();
        }
    }
    paragraph_start
        .is_some_and(|start| linked_prose(&source[start..paragraph_end], &image_end, &text_end))
}

fn fence_run(body: &str) -> Option<(u8, usize)> {
    let marker = body.as_bytes().first().copied()?;
    let run = body.bytes().take_while(|&byte| byte == marker).count();
    (matches!(marker, 0x60 | b'~') && run >= 3).then_some((marker, run))
}

fn list_prefix(body: &str) -> usize {
    let bytes = body.as_bytes();
    let spaces = bytes.iter().take(4).take_while(|&&b| b == b' ').count();
    if spaces > 3 {
        return 0;
    }
    let item = &bytes[spaces..];
    let marker_len = if matches!(item.first(), Some(b'-' | b'+' | b'*')) {
        1
    } else {
        let digits = item
            .iter()
            .take(10)
            .take_while(|b| b.is_ascii_digit())
            .count();
        if !(1..=9).contains(&digits) || !matches!(item.get(digits), Some(b'.' | b')')) {
            return 0;
        }
        digits + 1
    };
    let padding = item[marker_len..]
        .iter()
        .take_while(|&&b| matches!(b, b' ' | b'\t'))
        .count();
    if padding == 0 {
        0
    } else {
        spaces + marker_len + padding
    }
}

fn linked_prose(paragraph: &str, image_end: &str, text_end: &str) -> bool {
    if !paragraph.contains(image_end) && !paragraph.contains(text_end) {
        return false;
    }
    let code = inline_code_ranges(paragraph);
    for line in paragraph.lines().flat_map(|line| line.split('\r')) {
        let base = line.as_ptr() as usize - paragraph.as_ptr() as usize;
        if line
            .match_indices(image_end)
            .any(|(end, _)| plain_label(line, end, "![", 120, base, &code).is_some_and(valid_title))
            || line.match_indices(text_end).any(|(end, _)| {
                let Some(anchor) = plain_label(line, end, "[", 320, base, &code) else {
                    return false;
                };
                let Some((title, _)) = line[end + text_end.len()..].split_once("\")") else {
                    return false;
                };
                let decoded = title.replace("&quot;", "\"").replace("&amp;", "&");
                anchor == anchor.trim()
                    && !anchor
                        .chars()
                        .any(|c| matches!(c, '\u{60}' | '*' | '_' | '~' | '<' | '>'))
                    && !title.contains('\"')
                    && valid_title(&decoded)
            })
        {
            return true;
        }
    }
    false
}

// Keep the original line for link offsets; only the fence belongs to the
// content after the blockquote prefix (which can have several levels).
fn quoted_body(mut line: &str) -> (usize, &str) {
    let mut depth = 0;
    loop {
        let spaces = line
            .bytes()
            .take(4)
            .take_while(|&byte| byte == b' ')
            .count();
        if spaces > 3 || line.as_bytes().get(spaces) != Some(&b'>') {
            return (depth, line);
        }
        depth += 1;
        line = &line[spaces + 1..];
        if line.starts_with([' ', '\t']) {
            line = &line[1..];
        }
    }
}

fn valid_title(title: &str) -> bool {
    !title.trim().is_empty()
        && title.encode_utf16().count() <= 120
        && !title
            .chars()
            .any(|c| c <= '\u{1f}' || matches!(c, '[' | ']' | '\\' | '\u{7f}'))
}

fn plain_label<'a>(
    line: &'a str,
    end: usize,
    marker: &str,
    limit: usize,
    base: usize,
    code: &[std::ops::Range<usize>],
) -> Option<&'a str> {
    let before = &line[..end];
    let candidate = before.floor_char_boundary(end.saturating_sub(limit * 4 + marker.len()));
    let opener = candidate + before[candidate..].rfind(marker)?;
    let label = &before[opener + marker.len()..];
    if marker == "[" && opener > 0 && before.as_bytes()[opener - 1] == b'!' {
        return None;
    }
    if label.trim().is_empty()
        || label.encode_utf16().count() > limit
        || label
            .chars()
            .any(|c| c <= '\u{1f}' || matches!(c, '[' | ']' | '\\' | '\u{7f}'))
        || escaped(line, opener)
        || code
            .get(code.partition_point(|range| range.end <= base + opener))
            .is_some_and(|range| range.contains(&(base + opener)))
    {
        return None;
    }
    Some(label)
}

fn escaped(line: &str, offset: usize) -> bool {
    line.as_bytes()[..offset]
        .iter()
        .rev()
        .take_while(|&&byte| byte == b'\\')
        .count()
        % 2
        != 0
}

fn inline_code_ranges(line: &str) -> Vec<std::ops::Range<usize>> {
    let mut pairs = std::collections::HashMap::new();
    let mut runs = Vec::new();
    let mut i = line.len();
    let bytes = line.as_bytes();
    while i > 0 {
        if bytes[i - 1] != b'`' {
            i -= 1;
            continue;
        }
        let end = i;
        while i > 0 && bytes[i - 1] == b'`' {
            i -= 1;
        }
        runs.push((i, pairs.insert(end - i, (i, end - i))));
    }
    let mut ranges: Vec<std::ops::Range<usize>> = Vec::new();
    for (start, end) in runs.into_iter().rev() {
        if escaped(line, start) || ranges.last().is_some_and(|active| start < active.end) {
            continue;
        }
        if let Some((end, width)) = end {
            ranges.push(start..end + width);
        }
    }
    ranges
}

fn sketch_error(error: runeknowledge::Error) -> &'static str {
    use runeknowledge::Error::*;
    match error {
        Stale => "source_changed",
        Busy => "sketch_busy",
        Invalid(_) => "invalid_sketch",
        Io(error) if error.kind() == std::io::ErrorKind::AlreadyExists => "sketch_name_exists",
        Io(_) => "sketch_unavailable",
        Unknown(_) | CommittedDurabilityUnconfirmed(_) => "sketch_publication_uncertain",
    }
}

#[cfg(test)]
mod tests;
