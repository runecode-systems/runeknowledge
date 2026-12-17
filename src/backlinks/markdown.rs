// Recognize links only in simple top-level prose paragraphs. Validate a whole
// paragraph before reporting any lines, so unsupported enclosing syntax cannot
// make a nested link-shaped example into a hit.
const MAX_DESTINATION_BYTES: usize = 2048;

pub(super) fn incoming_lines(
    body: &str,
    limit: usize,
    matches: impl Fn(&str) -> bool,
) -> Vec<usize> {
    let mut hits = Vec::new();
    let mut fence = None;
    let mut container = false;
    let mut start = 0;
    let mut first_line = 1;
    let mut offset = 0;
    let mut prose = true;

    for (index, raw) in body.split_inclusive('\n').enumerate() {
        let line = raw.trim_end_matches(['\r', '\n']);
        let left = line.trim_start_matches([' ', '\t']);
        let indent = line.len() - left.len();
        let marker = fence_marker(line, left, indent);
        let end = offset + raw.len();
        let blank = left.is_empty();
        if let Some((kind, width)) = fence {
            if marker.is_some_and(|(c, n, rest)| {
                c == kind && n >= width && rest.trim_matches([' ', '\t']).is_empty()
            }) {
                fence = None;
            }
            start = end;
            first_line = index + 2;
        } else if blank || marker.is_some() || possible_html(left) {
            if prose {
                paragraph(&body[start..offset], first_line, limit, &matches, &mut hits);
            }
            if hits.len() == limit || possible_html(left) {
                break;
            }
            if let Some((kind, width, rest)) = marker {
                // An indented fence after a container could belong to that
                // container. Its closing boundary is outside this subset.
                if (indent != 0 && container) || (kind == b'`' && rest.contains('`')) {
                    break;
                }
                fence = Some((kind, width));
                container = false;
            }
            start = end;
            first_line = index + 2;
            prose = true;
        } else {
            let new_container = container_marker(left);
            if new_container || (start == offset && indent == 0) {
                container = new_container;
            }
            prose &=
                indent == 0 && !new_container && !left.starts_with(['#', '-', '=', '*', '_', '|']);
        }
        offset = end;
    }
    if offset == body.len() && prose && fence.is_none() && hits.len() < limit {
        paragraph(&body[start..], first_line, limit, &matches, &mut hits);
    }
    hits
}

fn fence_marker<'a>(line: &str, left: &'a str, indent: usize) -> Option<(u8, usize, &'a str)> {
    let kind = *left.as_bytes().first()?;
    if indent > 3 || line[..indent].contains('\t') || !matches!(kind, b'`' | b'~') {
        return None;
    }
    let width = left.bytes().take_while(|&byte| byte == kind).count();
    (width >= 3).then_some((kind, width, &left[width..]))
}

fn container_marker(line: &str) -> bool {
    if line.starts_with('>') {
        return true;
    }
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    let marker = if (1..=9).contains(&digits) {
        line[digits..].strip_prefix(['.', ')'])
    } else {
        line.strip_prefix(['-', '+', '*'])
    };
    marker.is_some_and(|rest| rest.is_empty() || rest.starts_with([' ', '\t']))
}

fn possible_html(line: &str) -> bool {
    line.strip_prefix('<')
        .and_then(|rest| rest.as_bytes().first())
        .is_some_and(|byte| byte.is_ascii_alphabetic() || matches!(byte, b'!' | b'?' | b'/'))
}

fn paragraph(
    text: &str,
    first_line: usize,
    limit: usize,
    matches: &impl Fn(&str) -> bool,
    hits: &mut Vec<usize>,
) {
    let previous_hits = hits.len();
    if scan_paragraph(text.as_bytes(), first_line, limit, matches, hits).is_none() {
        hits.truncate(previous_hits);
    }
}

fn scan_paragraph(
    mut bytes: &[u8],
    mut line: usize,
    limit: usize,
    matches: &impl Fn(&str) -> bool,
    hits: &mut Vec<usize>,
) -> Option<()> {
    while let Some((&byte, rest)) = bytes.split_first() {
        bytes = match byte {
            b'\\' if escaped(rest) => &rest[1..],
            b'`' => {
                let after = after_code(bytes)?;
                line += bytes[..bytes.len() - after.len()]
                    .iter()
                    .filter(|&&c| c == b'\n')
                    .count();
                after
            }
            b'[' | b'!' if byte == b'[' || rest.starts_with(b"[") => {
                let label = if byte == b'[' { rest } else { &rest[1..] };
                let (destination, after) = inline_link(label)?;
                if byte == b'['
                    && hits.len() < limit
                    && hits.last() != Some(&line)
                    && let Ok(destination) = str::from_utf8(&destination)
                    && matches(destination)
                {
                    hits.push(line);
                }
                after
            }
            b'<' => return None,
            b'\n' => {
                line += 1;
                rest
            }
            _ => rest,
        };
    }
    Some(())
}

fn escaped(rest: &[u8]) -> bool {
    rest.first().is_some_and(u8::is_ascii_punctuation)
}

fn after_code(bytes: &[u8]) -> Option<&[u8]> {
    let width = bytes.iter().take_while(|&&byte| byte == b'`').count();
    let mut rest = &bytes[width..];
    // Within a code span, backslashes have no escaping effect.
    while let Some(start) = rest.iter().position(|&byte| byte == b'`') {
        let run = rest[start..]
            .iter()
            .take_while(|&&byte| byte == b'`')
            .count();
        rest = &rest[start + run..];
        if run == width {
            return Some(rest);
        }
    }
    None
}

fn inline_link(mut label: &[u8]) -> Option<(Vec<u8>, &[u8])> {
    let mut rest = loop {
        let (&byte, tail) = label.split_first()?;
        label = match byte {
            b']' => break tail.strip_prefix(b"(")?,
            b'\\' if escaped(tail) => &tail[1..],
            b'[' | b'`' | b'<' | b'\r' | b'\n' => return None,
            _ => tail,
        };
    };
    rest = horizontal_space(rest);
    let angle = rest.starts_with(b"<");
    if angle {
        rest = &rest[1..];
    }
    let mut path = Vec::new();
    let mut depth = 0;
    let initial_len = rest.len();
    let after = loop {
        let (&byte, tail) = rest.split_first()?;
        match byte {
            b'>' if angle => break tail,
            b')' if !angle && depth == 0 => break rest,
            b' ' | b'\t' if !angle && depth == 0 => break rest,
            b'\r' | b'\n' | b'<' | b'>' => return None,
            b'\\' if escaped(tail) => {
                path.push(tail[0]);
                rest = &tail[1..];
            }
            byte if byte.is_ascii_control() || (!angle && byte.is_ascii_whitespace()) => {
                return None;
            }
            _ => {
                if !angle {
                    match byte {
                        b'(' => depth += 1,
                        b')' => depth -= 1,
                        _ => {}
                    }
                }
                path.push(byte);
                rest = tail;
            }
        }
        if initial_len - rest.len() > MAX_DESTINATION_BYTES {
            return None;
        }
    };
    Some((path, horizontal_space(after).strip_prefix(b")")?))
}

fn horizontal_space(bytes: &[u8]) -> &[u8] {
    &bytes[bytes
        .iter()
        .take_while(|&&b| matches!(b, b' ' | b'\t'))
        .count()..]
}
