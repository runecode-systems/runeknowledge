//! Canonical v2 paths are checked against bounded stroke metadata before publication or read.

use super::{Cursor, MAX_POINTS, MAX_STROKES, MAX_TOTAL_POINTS};
use std::fmt::Write;

pub(super) const OPEN: &str = concat!(
    "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 960 600\">\n",
    "<metadata id=\"runeknowledge-ink-v2\">",
);
const PAPER_CLIP: &str = concat!(
    "<defs><clipPath id=\"runeknowledge-ink-paper\" clipPathUnits=\"userSpaceOnUse\">",
    "<rect x=\"0\" y=\"0\" width=\"960\" height=\"600\"/></clipPath></defs>\n",
);
const CLIP_REFERENCE: &str = "\" clip-path=\"url(#runeknowledge-ink-paper)\"";

pub(super) fn parse(source: &str) -> Option<()> {
    let (metadata, paths) = source.strip_prefix(OPEN)?.split_once("</metadata>\n")?;
    if metadata.len() > MAX_TOTAL_POINTS * 18 + MAX_STROKES * 24 + 2 {
        return None;
    }
    let mut metadata = Cursor(metadata);
    let mut paths = Cursor(paths.strip_prefix(PAPER_CLIP)?.strip_suffix("</svg>\n")?);
    let mut total = 0;
    let mut foreground = false;
    let mut painted = false;

    metadata.take("[")?;
    for _ in 0..MAX_STROKES {
        metadata.take("[")?;
        let is_painted = metadata.take("\"").is_some();
        let (color, width, opacity) = if is_painted {
            let color = color(&mut metadata)?;
            metadata.take("\",")?;
            let width = metadata.integer(10, 400)?;
            metadata.take(",")?;
            let opacity = metadata.integer(32, 100)?;
            metadata.take(",[")?;
            painted = true;
            (color, width, opacity)
        } else {
            ("#182525", 0, 100)
        };

        let alpha = match opacity {
            32 if !foreground => "0.32",
            100 => {
                foreground = true;
                "1"
            }
            _ => return None,
        };

        paths.take("<path fill=\"")?;
        paths.take(color)?;
        paths.take("\" opacity=\"")?;
        paths.take(alpha)?;
        paths.take(CLIP_REFERENCE)?;
        paths.take(" d=\"")?;
        let mut count = 0;
        loop {
            if is_painted {
                metadata.take("[")?;
            }
            parse_run(
                &mut metadata,
                &mut paths,
                if is_painted { (5, 987) } else { (14, 74) },
                (opacity == 32).then_some(width),
                &mut count,
                &mut total,
            )?;
            if !is_painted || metadata.take("]").is_some() {
                break;
            }
            metadata.take(",")?;
        }
        if is_painted {
            metadata.take("]")?;
        }
        paths.take("\"/>\n")?;
        if metadata.take("]").is_some() {
            return (painted && metadata.0.is_empty() && paths.0.is_empty()).then_some(());
        }
        metadata.take(",")?;
    }
    None
}

fn color<'a>(metadata: &mut Cursor<'a>) -> Option<&'a str> {
    let value = metadata.0.get(..7)?;
    if !value.starts_with('#')
        || !value.as_bytes()[1..]
            .iter()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
    {
        return None;
    }
    metadata.take(value)?;
    Some(value)
}

fn parse_run(
    metadata: &mut Cursor<'_>,
    paths: &mut Cursor<'_>,
    (min_width, max_width): (i32, i32),
    fixed_width: Option<i32>,
    count: &mut usize,
    total: &mut usize,
) -> Option<()> {
    let mut previous = None;
    let mut geometry = String::with_capacity(220);
    loop {
        *count += 1;
        *total += 1;
        if *count > MAX_POINTS || *total > MAX_TOTAL_POINTS {
            return None;
        }
        metadata.take("[")?;
        let x = metadata.integer(0, 9600)?;
        metadata.take(",")?;
        let y = metadata.integer(0, 6000)?;
        metadata.take(",")?;
        let width = metadata.integer(min_width, max_width)?;
        metadata.take("]")?;
        if fixed_width.is_some_and(|fixed| width != fixed) {
            return None;
        }
        let point = (f64::from(x), f64::from(y), f64::from(width) / 2.0);
        geometry.clear();
        sample_path(&mut geometry, point, previous);
        paths.take(&geometry)?;
        previous = Some(point);

        if metadata.take("]").is_some() {
            return Some(());
        }
        metadata.take(",")?;
    }
}

fn sample_path(path: &mut String, (x, y, r): (f64, f64, f64), previous: Option<(f64, f64, f64)>) {
    xy(path, "M", x - r, y);
    for end in [x + r, x - r] {
        xy(path, "A", r, r);
        xy(path, " 0 0 1 ", end, y);
    }
    path.push('Z');

    let Some((ax, ay, ar)) = previous else { return };
    let (dx, dy) = (x - ax, y - ay);
    let length = (dx * dx + dy * dy).sqrt();
    if length == 0.0 {
        return;
    }
    let (nx, ny) = (-dy / length, dx / length);
    xy(path, "M", ax - nx * ar, ay - ny * ar);
    xy(path, "L", x - nx * r, y - ny * r);
    xy(path, "L", x + nx * r, y + ny * r);
    xy(path, "L", ax + nx * ar, ay + ny * ar);
    path.push('Z');
}

fn xy(path: &mut String, command: &str, x: f64, y: f64) {
    // Match the renderer's toFixed(3), which rounds exact ties away from zero.
    // At this precision the only binary-exact decimal ties are odd sixteenths.
    fn fixed(value: f64) -> f64 {
        let value = value / 10.0;
        if value == 0.0 {
            0.0
        } else if value.abs() % 0.125 == 0.0625 {
            value.abs().next_up().copysign(value)
        } else {
            value
        }
    }
    write!(path, "{command}{:.3} {:.3}", fixed(x), fixed(y)).expect("writing to a String");
}
